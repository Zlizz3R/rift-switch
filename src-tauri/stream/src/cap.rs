//! Capture and encode: the game window → NV12 on the GPU → the GPU's hardware encoder → encoded frames.
//!
//! Windows Graphics Capture takes only the game window (`RiotWindowClass`), so Discord, the desktop and Rift Switch's
//! own overlays (windows of their own) are never in the picture. The GPU's video processor turns each frame into NV12
//! (BT.709, TV range) without it leaving the GPU, and Media Foundation's hardware encoder – asynchronous, low latency,
//! constant bit rate – encodes it. An AV1 key frame carries the sequence header, so a viewer can join there.
//!
//! [`Pipeline::run`] feeds the newest frame whenever the encoder asks for one, at most `fps` a second, and hands each
//! encoded frame to a [`Sink`]. It ends when told to, when the window is gone (the game ended) or when its size
//! changed (the caller starts a new pipeline).
//!
//! Measured on an RTX 5090 (tools/stream-probe, 2026-12-17): 5120×1440 AV1 4.5–6 ms a frame in the encoder, the
//! video encoder ~25 % busy, 2–3 % of one CPU core.

use std::mem::ManuallyDrop;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

use windows::core::{factory, w, Error, Interface, Result, GUID, PCWSTR, PWSTR};
use windows::Foundation::{TimeSpan, TypedEventHandler};
use windows::Graphics::Capture::{
    Direct3D11CaptureFrame, Direct3D11CaptureFramePool, GraphicsCaptureItem, GraphicsCaptureSession,
};
use windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
use windows::Graphics::DirectX::DirectXPixelFormat;
use windows::Win32::Foundation::{E_FAIL, HMODULE, HWND, LUID, POINT, VARIANT_TRUE};
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_UNKNOWN;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory1, IDXGIAdapter1, IDXGIDevice, IDXGIFactory1,
};
use windows::Win32::Graphics::Gdi::{MonitorFromPoint, MONITOR_DEFAULTTOPRIMARY};
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::Variant::{VARIANT, VT_BOOL, VT_UI4};
use windows::Win32::System::WinRT::Direct3D11::{
    CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess,
};
use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;
use windows::Win32::System::WinRT::{RoInitialize, RO_INIT_MULTITHREADED};
use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, IsWindow};

use crate::Shared;

/// NV12 surfaces handed to the encoder in turn. The encoder holds one for a frame or two; eight leave a wide margin.
const RING: usize = 8;
/// H.264 encoders often stop at 4096 pixels wide (NVIDIA's does): wider pictures are scaled down.
pub const H264_MAX_WIDTH: u32 = 3840;

fn fail(msg: &str) -> Error {
    Error::new(E_FAIL, msg)
}

/// COM and Media Foundation for this thread (each capture thread calls it once).
pub fn init() -> Result<()> {
    unsafe {
        let _ = RoInitialize(RO_INIT_MULTITHREADED);
        MFStartup(MF_VERSION, MFSTARTUP_FULL)
    }
}

/// League's game window, if one is open.
pub fn game_window() -> Option<isize> {
    unsafe { FindWindowW(w!("RiotWindowClass"), PCWSTR::null()) }
        .ok()
        .map(|h| h.0 as isize)
}

fn alive(h: isize) -> bool {
    unsafe { IsWindow(Some(HWND(h as _))) }.as_bool()
}

// ---------------------------------------------------------------------------------------------------------------------
// Encoders and the GPU they sit on

pub struct Enc {
    act: IMFActivate,
    pub name: String,
    luid: Option<LUID>,
}

fn subtype(av1: bool) -> GUID {
    if av1 {
        MFVideoFormat_AV1
    } else {
        MFVideoFormat_H264
    }
}

/// Hardware encoders from NV12 to AV1 (or H.264), the best first (Media Foundation's own order).
pub fn encoders(av1: bool) -> Result<Vec<Enc>> {
    unsafe { encoders_of(subtype(av1)) }
}

/// Hardware encoders from NV12 to H.265 – only listed by the probe (WebView2 doesn't decode it over WebRTC).
pub fn hevc_encoders() -> Result<Vec<Enc>> {
    unsafe { encoders_of(MFVideoFormat_HEVC) }
}

unsafe fn encoders_of(sub: GUID) -> Result<Vec<Enc>> {
    let inp = MFT_REGISTER_TYPE_INFO {
        guidMajorType: MFMediaType_Video,
        guidSubtype: MFVideoFormat_NV12,
    };
    let out = MFT_REGISTER_TYPE_INFO {
        guidMajorType: MFMediaType_Video,
        guidSubtype: sub,
    };
    let mut arr: *mut Option<IMFActivate> = std::ptr::null_mut();
    let mut n = 0u32;
    MFTEnumEx(
        MFT_CATEGORY_VIDEO_ENCODER,
        MFT_ENUM_FLAG(MFT_ENUM_FLAG_HARDWARE.0 | MFT_ENUM_FLAG_SORTANDFILTER.0),
        Some(&inp as *const _),
        Some(&out as *const _),
        &mut arr,
        &mut n,
    )?;
    let mut v = Vec::new();
    if !arr.is_null() {
        for a in std::slice::from_raw_parts_mut(arr, n as usize) {
            let Some(a) = a.take() else { continue };
            let mut p = PWSTR::null();
            let mut len = 0u32;
            let name = if a
                .GetAllocatedString(&MFT_FRIENDLY_NAME_Attribute, &mut p, &mut len)
                .is_ok()
            {
                let s = p.to_string().unwrap_or_default();
                CoTaskMemFree(Some(p.0 as _));
                s
            } else {
                "?".into()
            };
            let mut b = [0u8; 8];
            let luid = a
                .GetBlob(&MFT_ENUM_ADAPTER_LUID, &mut b, None)
                .ok()
                .map(|_| LUID {
                    LowPart: u32::from_le_bytes([b[0], b[1], b[2], b[3]]),
                    HighPart: i32::from_le_bytes([b[4], b[5], b[6], b[7]]),
                });
            v.push(Enc { act: a, name, luid });
        }
        CoTaskMemFree(Some(arr as _));
    }
    Ok(v)
}

impl Enc {
    /// The name of the GPU the encoder sits on.
    pub fn gpu(&self) -> String {
        unsafe { adapter(self.luid) }
            .map(|a| a.1)
            .unwrap_or_default()
    }
}

/// The GPU with this LUID (else the first one), its name.
unsafe fn adapter(luid: Option<LUID>) -> Result<(IDXGIAdapter1, String)> {
    let f: IDXGIFactory1 = CreateDXGIFactory1()?;
    let mut i = 0;
    let mut first = None;
    while let Ok(a) = f.EnumAdapters1(i) {
        i += 1;
        let d = a.GetDesc1()?;
        let name = String::from_utf16_lossy(&d.Description)
            .trim_end_matches('\0')
            .to_string();
        if luid.is_some_and(|l| {
            l.LowPart == d.AdapterLuid.LowPart && l.HighPart == d.AdapterLuid.HighPart
        }) {
            return Ok((a, name));
        }
        first.get_or_insert((a, name));
    }
    first.ok_or_else(|| fail("no GPU"))
}

fn ui4(v: u32) -> VARIANT {
    let mut x = VARIANT::default();
    unsafe {
        let i = &mut *x.Anonymous.Anonymous;
        i.vt = VT_UI4;
        i.Anonymous.ulVal = v;
    }
    x
}

fn yes() -> VARIANT {
    let mut x = VARIANT::default();
    unsafe {
        let i = &mut *x.Anonymous.Anonymous;
        i.vt = VT_BOOL;
        i.Anonymous.boolVal = VARIANT_TRUE;
    }
    x
}

/// A progressive video type; BT.709 in TV range, as the video processor writes it, so the viewer's decoder doesn't guess.
unsafe fn video_type(sub: GUID, size: u64, rate: u64) -> Result<IMFMediaType> {
    let t = MFCreateMediaType()?;
    t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
    t.SetGUID(&MF_MT_SUBTYPE, &sub)?;
    t.SetUINT64(&MF_MT_FRAME_SIZE, size)?;
    t.SetUINT64(&MF_MT_FRAME_RATE, rate)?;
    t.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, (1 << 32) | 1)?;
    t.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
    t.SetUINT32(&MF_MT_YUV_MATRIX, MFVideoTransferMatrix_BT709.0 as u32)?;
    t.SetUINT32(&MF_MT_VIDEO_PRIMARIES, MFVideoPrimaries_BT709.0 as u32)?;
    t.SetUINT32(&MF_MT_TRANSFER_FUNCTION, MFVideoTransFunc_709.0 as u32)?;
    t.SetUINT32(&MF_MT_VIDEO_NOMINAL_RANGE, MFNominalRange_16_235.0 as u32)?;
    Ok(t)
}

/// One frame out of the encoder: its bytes (an AV1 key frame starts with the sequence header, as a decoder that joins
/// there needs), whether it is a key frame, its time stamp. None after a format change or without a sample.
unsafe fn take_output(
    mft: &IMFTransform,
    seq: Option<&[u8]>,
) -> Result<Option<(Vec<u8>, bool, i64)>> {
    let mut bufs = [MFT_OUTPUT_DATA_BUFFER {
        dwStreamID: 0,
        pSample: ManuallyDrop::new(None),
        dwStatus: 0,
        pEvents: ManuallyDrop::new(None),
    }];
    let mut status = 0u32;
    let r = mft.ProcessOutput(0, &mut bufs, &mut status);
    let sample = ManuallyDrop::take(&mut bufs[0].pSample);
    ManuallyDrop::drop(&mut bufs[0].pEvents);
    match r {
        Err(e) if e.code() == MF_E_TRANSFORM_STREAM_CHANGE => {
            let t = mft.GetOutputAvailableType(0, 0)?;
            mft.SetOutputType(0, &t, 0)?;
            return Ok(None);
        }
        Err(e) => return Err(e),
        Ok(()) => {}
    }
    let Some(s) = sample else { return Ok(None) };
    let ts = s.GetSampleTime().unwrap_or(0);
    let key = s.GetUINT32(&MFSampleExtension_CleanPoint).unwrap_or(0) != 0;
    let b = s.ConvertToContiguousBuffer()?;
    let mut p = std::ptr::null_mut();
    let mut len = 0u32;
    b.Lock(&mut p, None, Some(&mut len))?;
    let data = std::slice::from_raw_parts(p, len as usize);
    let mut v = Vec::with_capacity(data.len() + 32);
    if let Some(h) = seq.filter(|_| key && !has_seq_header(data)) {
        v.extend_from_slice(h);
    }
    v.extend_from_slice(data);
    b.Unlock()?;
    Ok(Some((v, key, ts)))
}

/// The AV1 sequence header if the encoder keeps it out of the stream (in its output type; NVIDIA's does).
unsafe fn seq_header(mft: &IMFTransform) -> Option<Vec<u8>> {
    let t = mft.GetOutputCurrentType(0).ok()?;
    let n = t.GetBlobSize(&MF_MT_MPEG_SEQUENCE_HEADER).ok()?;
    let mut b = vec![0u8; n as usize];
    t.GetBlob(&MF_MT_MPEG_SEQUENCE_HEADER, &mut b, None).ok()?;
    Some(b)
}

/// Whether an AV1 temporal unit (low-overhead OBUs) carries a sequence header.
pub fn has_seq_header(mut d: &[u8]) -> bool {
    while let Some(&h) = d.first() {
        let kind = (h >> 3) & 15;
        if kind == 1 {
            return true;
        }
        let mut i = 1 + ((h >> 2) & 1) as usize;
        if h & 2 == 0 {
            return false;
        }
        let (mut len, mut shift) = (0usize, 0);
        loop {
            let Some(&b) = d.get(i) else { return false };
            i += 1;
            len |= ((b & 127) as usize) << shift;
            shift += 7;
            if b & 128 == 0 || shift > 56 {
                break;
            }
        }
        d = d.get(i + len..).unwrap_or(&[]);
    }
    false
}

/// The size the encoder gets: `want` if given, else the window's own size, scaled down to `max_w` wide; even numbers.
pub fn out_size((w, h): (u32, u32), want: Option<(u32, u32)>, max_w: Option<u32>) -> (u32, u32) {
    if let Some(s) = want {
        return (s.0 & !1, s.1 & !1);
    }
    match max_w {
        Some(m) if w > m => (
            m & !1,
            ((h as u64 * m as u64 / w.max(1) as u64) as u32) & !1,
        ),
        _ => (w & !1, h & !1),
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// Capture

enum Msg {
    Frame,
    Need,
    Have,
    Other,
}

struct Cap {
    pool: Direct3D11CaptureFramePool,
    session: GraphicsCaptureSession,
}

impl Cap {
    fn start(
        item: &GraphicsCaptureItem,
        dev: &IDirect3DDevice,
        fps: u32,
        tx: &Sender<Msg>,
    ) -> Result<Cap> {
        let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(
            dev,
            DirectXPixelFormat::B8G8R8A8UIntNormalized,
            2,
            item.Size()?,
        )?;
        let tx = tx.clone();
        pool.FrameArrived(&TypedEventHandler::new(move |_, _| {
            let _ = tx.send(Msg::Frame);
            Ok(())
        }))?;
        let session = pool.CreateCaptureSession(item)?;
        let _ = session.SetIsCursorCaptureEnabled(false);
        let _ = session.SetIsBorderRequired(false);
        // Windows 11 24H2: no more frames than wanted (a tenth less, so 60 of a 240 Hz screen stay 60)
        let _ = session.SetMinUpdateInterval(TimeSpan {
            Duration: 9_000_000 / fps as i64,
        });
        session.StartCapture()?;
        Ok(Cap { pool, session })
    }

    fn stop(self) {
        let _ = self.session.Close();
        let _ = self.pool.Close();
    }

    /// The newest frame waiting, the older ones given back (counted in `skipped`).
    fn latest(&self, skipped: &mut u64) -> Option<Direct3D11CaptureFrame> {
        let mut last: Option<Direct3D11CaptureFrame> = None;
        while let Ok(f) = self.pool.TryGetNextFrame() {
            if let Some(old) = last.replace(f) {
                let _ = old.Close();
                *skipped += 1;
            }
        }
        last
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// The pipeline

/// What to capture.
#[derive(Clone, Copy)]
pub enum Target {
    /// A window (League's game window: [`game_window`]).
    Window(isize),
    /// The primary screen (the probe's tests without a game).
    Monitor,
}

#[derive(Clone)]
pub struct Opts {
    pub av1: bool,
    /// The bit rate to start with, in Mbit/s; [`Shared::bitrate`] changes it while running.
    pub mbps: u32,
    pub fps: u32,
    /// Encode at this size; else the window's own, scaled down to `max_width`.
    pub size: Option<(u32, u32)>,
    pub max_width: Option<u32>,
    /// Frames between key frames (viewers ask for more when they need one).
    pub gop: u32,
}

impl Default for Opts {
    fn default() -> Self {
        Opts {
            av1: true,
            mbps: 20,
            fps: 60,
            size: None,
            max_width: None,
            gop: 600,
        }
    }
}

/// Where the encoded frames go, and the probe's hooks.
pub trait Sink {
    /// An encoded frame: AV1 temporal unit or H.264 Annex B, its time stamp in 100 ns from the first frame.
    fn frame(&mut self, data: Vec<u8>, key: bool, ts: i64);
    /// A frame went into the encoder (`captured`: Windows' stamp, QPC in 100 ns).
    fn fed(&mut self, _ts: i64, _captured: i64) {}
    /// Whether to capture now (the probe switches it on and off; the encoder stays).
    fn capturing(&mut self) -> bool {
        true
    }
    /// Called at least every 50 ms.
    fn tick(&mut self) {}
}

/// Why [`Pipeline::run`] ended.
#[derive(Debug, PartialEq, Eq)]
pub enum End {
    Stopped,
    /// The window is gone (the game ended).
    WindowGone,
    /// The window's size changed: start a new pipeline.
    Resized,
}

#[derive(Default, Debug)]
pub struct Counts {
    pub arrived: u64,
    pub skipped: u64,
    pub fed: u64,
    pub encoded: u64,
    pub keys: u64,
    pub bytes: u64,
    /// Key frames forced for viewers.
    pub forced: u64,
    /// Bit rate changes the encoder took / refused.
    pub rate_changes: u64,
    pub rate_refused: u64,
}

pub struct Info {
    pub codec: &'static str,
    pub encoder: String,
    pub gpu: String,
    pub what: &'static str,
    pub src: (u32, u32),
    pub out: (u32, u32),
    pub notes: Vec<String>,
    pub seq_header: Option<usize>,
}

pub struct Pipeline {
    pub info: Info,
    pub counts: Counts,
    opts: Opts,
    window: Option<isize>,
    item: GraphicsCaptureItem,
    rt_dev: IDirect3DDevice,
    vdev: ID3D11VideoDevice,
    vctx: ID3D11VideoContext1,
    venum: ID3D11VideoProcessorEnumerator,
    vp: ID3D11VideoProcessor,
    ring: Vec<(ID3D11Texture2D, ID3D11VideoProcessorOutputView)>,
    mft: IMFTransform,
    api: Option<ICodecAPI>,
    seq: Option<Vec<u8>>,
    bps: u32,
}

impl Pipeline {
    /// The GPU device, the capture item, the video processor and the encoder. Call [`init`] on this thread first.
    pub fn new(target: Target, o: &Opts) -> Result<Pipeline> {
        unsafe { Self::build(target, o) }
    }

    unsafe fn build(target: Target, o: &Opts) -> Result<Pipeline> {
        let codec = if o.av1 { "AV1" } else { "H.264" };
        let sub = subtype(o.av1);
        let enc = encoders_of(sub)?
            .into_iter()
            .next()
            .ok_or_else(|| fail(&format!("no hardware encoder for {codec}")))?;
        let (adapter, gpu) = adapter(enc.luid)?;

        let mut dev = None;
        let mut ctx = None;
        D3D11CreateDevice(
            &adapter,
            D3D_DRIVER_TYPE_UNKNOWN,
            HMODULE::default(),
            D3D11_CREATE_DEVICE_FLAG(
                D3D11_CREATE_DEVICE_BGRA_SUPPORT.0 | D3D11_CREATE_DEVICE_VIDEO_SUPPORT.0,
            ),
            None,
            D3D11_SDK_VERSION,
            Some(&mut dev),
            None,
            Some(&mut ctx),
        )?;
        let dev = dev.ok_or_else(|| fail("no D3D11 device"))?;
        let ctx = ctx.ok_or_else(|| fail("no D3D11 context"))?;
        // Media Foundation's threads use the same device
        let _ = dev
            .cast::<ID3D11Multithread>()?
            .SetMultithreadProtected(true);
        let rt_dev: IDirect3DDevice =
            CreateDirect3D11DeviceFromDXGIDevice(&dev.cast::<IDXGIDevice>()?)?.cast()?;

        let interop = factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()?;
        let (item, what, window) = match target {
            Target::Monitor => {
                let m = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
                (
                    interop.CreateForMonitor::<GraphicsCaptureItem>(m)?,
                    "primary screen",
                    None,
                )
            }
            Target::Window(h) => (
                interop.CreateForWindow::<GraphicsCaptureItem>(HWND(h as _))?,
                "game window",
                Some(h),
            ),
        };
        let sz = item.Size()?;
        let (cw, ch) = (sz.Width as u32, sz.Height as u32);
        if cw < 16 || ch < 16 {
            return Err(fail("the window is too small (minimized?)"));
        }
        let (ow, oh) = out_size(
            (cw, ch),
            o.size,
            o.max_width.or((!o.av1).then_some(H264_MAX_WIDTH)),
        );

        // BGRA -> NV12 (and scaling) on the GPU's video processor
        let vdev: ID3D11VideoDevice = dev.cast()?;
        let vctx: ID3D11VideoContext1 = ctx.cast()?;
        let rate = DXGI_RATIONAL {
            Numerator: o.fps,
            Denominator: 1,
        };
        let cdesc = D3D11_VIDEO_PROCESSOR_CONTENT_DESC {
            InputFrameFormat: D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE,
            InputFrameRate: rate,
            InputWidth: cw,
            InputHeight: ch,
            OutputFrameRate: rate,
            OutputWidth: ow,
            OutputHeight: oh,
            Usage: D3D11_VIDEO_USAGE_OPTIMAL_SPEED,
        };
        let venum = vdev.CreateVideoProcessorEnumerator(&cdesc)?;
        let vp = vdev.CreateVideoProcessor(&venum, 0)?;
        vctx.VideoProcessorSetStreamFrameFormat(&vp, 0, D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE);
        vctx.VideoProcessorSetStreamAutoProcessingMode(&vp, 0, false);
        vctx.VideoProcessorSetStreamColorSpace1(&vp, 0, DXGI_COLOR_SPACE_RGB_FULL_G22_NONE_P709);
        vctx.VideoProcessorSetOutputColorSpace1(&vp, DXGI_COLOR_SPACE_YCBCR_STUDIO_G22_LEFT_P709);
        let mut ring = Vec::new();
        for _ in 0..RING {
            let mut td = D3D11_TEXTURE2D_DESC {
                Width: ow,
                Height: oh,
                MipLevels: 1,
                ArraySize: 1,
                Format: DXGI_FORMAT_NV12,
                SampleDesc: DXGI_SAMPLE_DESC {
                    Count: 1,
                    Quality: 0,
                },
                Usage: D3D11_USAGE_DEFAULT,
                BindFlags: (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_VIDEO_ENCODER.0) as u32,
                CPUAccessFlags: 0,
                MiscFlags: 0,
            };
            let mut tex = None;
            if dev.CreateTexture2D(&td, None, Some(&mut tex)).is_err() {
                td.BindFlags = D3D11_BIND_RENDER_TARGET.0 as u32;
                dev.CreateTexture2D(&td, None, Some(&mut tex))?;
            }
            let tex = tex.ok_or_else(|| fail("no NV12 texture"))?;
            let vd = D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC {
                ViewDimension: D3D11_VPOV_DIMENSION_TEXTURE2D,
                Anonymous: D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC_0 {
                    Texture2D: D3D11_TEX2D_VPOV { MipSlice: 0 },
                },
            };
            let mut view = None;
            vdev.CreateVideoProcessorOutputView(&tex, &venum, &vd, Some(&mut view))?;
            ring.push((tex, view.ok_or_else(|| fail("no output view"))?));
        }

        // the encoder, sharing the device
        let mut token = 0u32;
        let mut mgr = None;
        MFCreateDXGIDeviceManager(&mut token, &mut mgr)?;
        let mgr = mgr.ok_or_else(|| fail("no DXGI device manager"))?;
        mgr.ResetDevice(&dev, token)?;
        let mut notes = Vec::new();
        let mft: IMFTransform = enc.act.ActivateObject()?;
        let attrs = mft.GetAttributes()?;
        attrs.SetUINT32(&MF_TRANSFORM_ASYNC_UNLOCK, 1)?;
        if attrs.SetUINT32(&MF_LOW_LATENCY, 1).is_err() {
            notes.push("MF_LOW_LATENCY refused".into());
        }
        mft.ProcessMessage(MFT_MESSAGE_SET_D3D_MANAGER, mgr.as_raw() as usize)?;
        let bps = o.mbps * 1_000_000;
        let api = mft.cast::<ICodecAPI>().ok();
        match &api {
            Some(api) => {
                for (name, key, v) in [
                    (
                        "rate control CBR",
                        CODECAPI_AVEncCommonRateControlMode,
                        ui4(eAVEncCommonRateControlMode_CBR.0 as u32),
                    ),
                    ("mean bit rate", CODECAPI_AVEncCommonMeanBitRate, ui4(bps)),
                    ("GOP size", CODECAPI_AVEncMPVGOPSize, ui4(o.gop)),
                    ("low latency", CODECAPI_AVLowLatencyMode, yes()),
                ] {
                    if let Err(err) = api.SetValue(&key, &v) {
                        notes.push(format!("{name} refused: {err}"));
                    }
                }
            }
            None => notes.push("no ICodecAPI".into()),
        }
        let size = ((ow as u64) << 32) | oh as u64;
        let fr = ((o.fps as u64) << 32) | 1;
        let out = video_type(sub, size, fr)?;
        out.SetUINT32(&MF_MT_AVG_BITRATE, bps)?;
        mft.SetOutputType(0, &out, 0)?;
        mft.SetInputType(0, &video_type(MFVideoFormat_NV12, size, fr)?, 0)?;
        mft.ProcessMessage(MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, 0)?;
        mft.ProcessMessage(MFT_MESSAGE_NOTIFY_START_OF_STREAM, 0)?;
        if mft.GetOutputStreamInfo(0)?.dwFlags & MFT_OUTPUT_STREAM_PROVIDES_SAMPLES.0 as u32 == 0 {
            return Err(fail(
                "encoder wants output samples from us (not a hardware encoder?)",
            ));
        }
        let seq = if o.av1 { seq_header(&mft) } else { None };
        let gpu_name = gpu;
        Ok(Pipeline {
            info: Info {
                codec,
                encoder: enc.name.clone(),
                gpu: gpu_name,
                what,
                src: (cw, ch),
                out: (ow, oh),
                notes,
                seq_header: seq.as_ref().map(Vec::len),
            },
            counts: Counts::default(),
            opts: o.clone(),
            window,
            item,
            rt_dev,
            vdev,
            vctx,
            venum,
            vp,
            ring,
            mft,
            api,
            seq,
            bps,
        })
    }

    /// Captures and encodes until `shared.stop`, the window is gone or its size changed.
    pub fn run(&mut self, sink: &mut dyn Sink, shared: &Shared) -> Result<End> {
        unsafe { self.pump(sink, shared) }
    }

    unsafe fn pump(&mut self, sink: &mut dyn Sink, shared: &Shared) -> Result<End> {
        // the encoder's events (need input, have output) and the frames meet in one queue
        let (tx, rx) = mpsc::channel::<Msg>();
        {
            struct Gen(IMFMediaEventGenerator);
            unsafe impl Send for Gen {}
            let g = Gen(self.mft.cast()?);
            let tx = tx.clone();
            std::thread::spawn(move || {
                let g = g;
                loop {
                    let Ok(ev) =
                        (unsafe { g.0.GetEvent(MEDIA_EVENT_GENERATOR_GET_EVENT_FLAGS(0)) })
                    else {
                        break;
                    };
                    let t = unsafe { ev.GetType() }.unwrap_or(0);
                    let m = if t == METransformNeedInput.0 as u32 {
                        Msg::Need
                    } else if t == METransformHaveOutput.0 as u32 {
                        Msg::Have
                    } else {
                        Msg::Other
                    };
                    if tx.send(m).is_err() {
                        break;
                    }
                }
            });
        }
        let in_desc = D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC {
            FourCC: 0,
            ViewDimension: D3D11_VPIV_DIMENSION_TEXTURE2D,
            Anonymous: D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC_0 {
                Texture2D: D3D11_TEX2D_VPIV {
                    MipSlice: 0,
                    ArraySlice: 0,
                },
            },
        };
        let fps = self.opts.fps.max(1);
        let min_gap = Duration::from_secs_f64(0.9 / fps as f64);
        let mut first_ts: Option<i64> = None;
        let mut need = 0u32;
        let mut waiting = false;
        let mut last_fed: Option<Instant> = None;
        let mut cap: Option<Cap> = None;
        let mut next_check = Instant::now();
        let src = self.info.src;
        let end = loop {
            let now = Instant::now();
            if shared.stop.load(Ordering::Relaxed) {
                break End::Stopped;
            }
            if now >= next_check {
                next_check = now + Duration::from_millis(500);
                if self.window.is_some_and(|h| !alive(h)) {
                    break End::WindowGone;
                }
                // the viewers' connections decide the bit rate
                let want = shared.bitrate.load(Ordering::Relaxed);
                if want > 0 && want != self.bps {
                    let took = self.api.as_ref().is_some_and(|a| {
                        a.SetValue(&CODECAPI_AVEncCommonMeanBitRate, &ui4(want))
                            .is_ok()
                    });
                    if took {
                        self.counts.rate_changes += 1;
                    } else {
                        self.counts.rate_refused += 1;
                    }
                    self.bps = want;
                }
            }
            sink.tick();
            let want_on = sink.capturing();
            if want_on && cap.is_none() {
                cap = Some(Cap::start(&self.item, &self.rt_dev, fps, &tx)?);
            } else if !want_on && cap.is_some() {
                if let Some(c) = cap.take() {
                    c.stop();
                }
                waiting = false;
            }

            let wait = match (waiting && need > 0, last_fed) {
                (true, Some(t)) => (t + min_gap).saturating_duration_since(now),
                _ => Duration::from_millis(50),
            };
            match rx.recv_timeout(wait) {
                Ok(Msg::Frame) => {
                    self.counts.arrived += 1;
                    waiting = cap.is_some();
                }
                Ok(Msg::Need) => need += 1,
                Ok(Msg::Have) => {
                    if let Some((data, key, ts)) = take_output(&self.mft, self.seq.as_deref())? {
                        self.counts.encoded += 1;
                        self.counts.keys += key as u64;
                        self.counts.bytes += data.len() as u64;
                        sink.frame(data, key, ts);
                    }
                }
                Ok(Msg::Other) => {}
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => break End::Stopped,
            }

            if waiting && need > 0 {
                let now = Instant::now();
                if last_fed.is_some_and(|t| now - t < min_gap) {
                    continue;
                }
                waiting = false;
                let Some(c) = cap.as_ref() else { continue };
                let Some(frame) = c.latest(&mut self.counts.skipped) else {
                    continue;
                };
                let cs = frame.ContentSize()?;
                if (cs.Width as u32, cs.Height as u32) != src {
                    let _ = frame.Close();
                    break End::Resized;
                }
                let captured = frame.SystemRelativeTime()?.Duration;
                let tex: ID3D11Texture2D = frame
                    .Surface()?
                    .cast::<IDirect3DDxgiInterfaceAccess>()?
                    .GetInterface()?;
                let (slot, view) = &self.ring[(self.counts.fed % RING as u64) as usize];
                let mut iv = None;
                self.vdev.CreateVideoProcessorInputView(
                    &tex,
                    &self.venum,
                    &in_desc,
                    Some(&mut iv),
                )?;
                let mut streams = [D3D11_VIDEO_PROCESSOR_STREAM {
                    Enable: true.into(),
                    pInputSurface: ManuallyDrop::new(iv),
                    ..Default::default()
                }];
                let r = self.vctx.VideoProcessorBlt(&self.vp, view, 0, &streams);
                ManuallyDrop::drop(&mut streams[0].pInputSurface);
                drop(tex);
                let _ = frame.Close();
                r?;
                let buf = MFCreateDXGISurfaceBuffer(&ID3D11Texture2D::IID, slot, 0, false)?;
                if let Ok(b2) = buf.cast::<IMF2DBuffer>() {
                    buf.SetCurrentLength(b2.GetContiguousLength()?)?;
                }
                let s = MFCreateSample()?;
                s.AddBuffer(&buf)?;
                let ts = captured - *first_ts.get_or_insert(captured);
                s.SetSampleTime(ts)?;
                s.SetSampleDuration(10_000_000 / fps as i64)?;
                if shared.want_key.swap(false, Ordering::Relaxed)
                    && self.api.as_ref().is_some_and(|a| {
                        a.SetValue(&CODECAPI_AVEncVideoForceKeyFrame, &ui4(1))
                            .is_ok()
                    })
                {
                    self.counts.forced += 1;
                }
                self.mft.ProcessInput(0, &s, 0)?;
                sink.fed(ts, captured);
                need -= 1;
                self.counts.fed += 1;
                last_fed = Some(now);
            }
            // a frame without a NeedInput waits in the pool; the next NeedInput takes the newest
        };
        if let Some(c) = cap.take() {
            c.stop();
        }
        // the last frames out of the encoder
        let _ = self.mft.ProcessMessage(MFT_MESSAGE_NOTIFY_END_OF_STREAM, 0);
        let _ = self.mft.ProcessMessage(MFT_MESSAGE_COMMAND_DRAIN, 0);
        let drain_end = Instant::now() + Duration::from_millis(500);
        while let Ok(m) = rx.recv_timeout(drain_end.saturating_duration_since(Instant::now())) {
            if let Msg::Have = m {
                if let Some((data, key, ts)) = take_output(&self.mft, self.seq.as_deref())? {
                    self.counts.encoded += 1;
                    self.counts.bytes += data.len() as u64;
                    sink.frame(data, key, ts);
                }
            }
        }
        let _ = self.mft.ProcessMessage(MFT_MESSAGE_NOTIFY_END_STREAMING, 0);
        Ok(end)
    }
}

impl Drop for Pipeline {
    fn drop(&mut self) {
        // the event thread ends when the encoder goes: shut it down so GetEvent returns
        if let Ok(s) = self.mft.cast::<IMFShutdown>() {
            let _ = unsafe { s.Shutdown() };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes() {
        assert_eq!(out_size((5120, 1440), None, None), (5120, 1440));
        assert_eq!(out_size((5120, 1440), None, Some(3840)), (3840, 1080));
        assert_eq!(out_size((2560, 1440), None, Some(3840)), (2560, 1440));
        assert_eq!(out_size((1921, 1081), None, None), (1920, 1080));
        assert_eq!(
            out_size((5120, 1440), Some((2561, 721)), Some(3840)),
            (2560, 720)
        );
    }

    #[test]
    fn sequence_header() {
        // OBU temporal delimiter (type 2, has size, 0 bytes), then a sequence header (type 1)
        assert!(has_seq_header(&[0x12, 0x00, 0x0A, 0x01, 0x00]));
        // a temporal delimiter, then a frame (type 6)
        assert!(!has_seq_header(&[0x12, 0x00, 0x32, 0x01, 0x00]));
        assert!(!has_seq_header(&[]));
    }
}
