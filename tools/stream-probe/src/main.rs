//! Stream probe – step 1 of peer-to-peer streaming: what does it cost to capture the game and encode it in hardware,
//! before any network is built?
//!
//! Windows Graphics Capture takes only the game window (the same capture OBS offers; the game is only looked at), the
//! GPU's video processor turns each frame into NV12 without it leaving the GPU, and Media Foundation's hardware encoder
//! (AV1, or H.264 as the fallback for older cards) encodes it, tuned for low latency. The encoded bytes go to a file –
//! IVF for AV1, Annex B for H.264 – so the picture can be checked with any player. At the end it reports frames,
//! latency, bit rate and the cost: CPU of this process and the GPU's engines.
//!
//! `--phases S` switches the stream on and off every S seconds (one beep: on, two beeps: off), so the game's own FPS
//! counter (Ctrl+F in League) can be compared with and without it.
//!
//! `serve` (step 2, net.rs) opens a room instead: the frames go to up to three viewers' browsers over WebRTC, and
//! viewer.html (served on http://127.0.0.1:PORT) is the viewer.
//!
//!   stream-probe list
//!   stream-probe run [--monitor] [--wait] [--delay S] [--codec av1|h264] [--mbps 20] [--fps 60] [--secs 60]
//!                    [--size WxH] [--gop N] [--phases S] [--no-gpu] [--out FILE]
//!   stream-probe serve [the same, --secs defaults to 1800] [--http PORT] [--bwe]

mod net;

use std::sync::atomic::Ordering;
use std::sync::Arc;

use std::collections::VecDeque;
use std::fs::File;
use std::io::{BufWriter, Seek, SeekFrom, Write};
use std::mem::ManuallyDrop;
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

use windows::core::{factory, w, Error, Interface, Result, GUID, PCWSTR, PWSTR};
use windows::Foundation::{TimeSpan, TypedEventHandler};
use windows::Graphics::Capture::{
    Direct3D11CaptureFrame, Direct3D11CaptureFramePool, GraphicsCaptureItem, GraphicsCaptureSession,
};
use windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
use windows::Graphics::DirectX::DirectXPixelFormat;
use windows::Win32::Foundation::{E_FAIL, FILETIME, HMODULE, LUID, POINT, VARIANT_TRUE};
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_UNKNOWN;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory1, IDXGIAdapter1, IDXGIDevice, IDXGIFactory1,
};
use windows::Win32::Graphics::Gdi::{MonitorFromPoint, MONITOR_DEFAULTTOPRIMARY};
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::Diagnostics::Debug::MessageBeep;
use windows::Win32::System::Performance::*;
use windows::Win32::System::Threading::{GetCurrentProcess, GetCurrentProcessId, GetProcessTimes};
use windows::Win32::System::Variant::{VARIANT, VT_BOOL, VT_UI4};
use windows::Win32::System::WinRT::Direct3D11::{
    CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess,
};
use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;
use windows::Win32::System::WinRT::{RoInitialize, RO_INIT_MULTITHREADED};
use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, MB_ICONHAND, MB_OK};

/// NV12 surfaces handed to the encoder in turn. The encoder holds one for a frame or two; eight leave a wide margin.
const RING: usize = 8;

struct Opt {
    monitor: bool,
    wait: bool,
    delay: u64,
    av1: bool,
    mbps: u32,
    fps: u32,
    secs: u64,
    size: Option<(u32, u32)>,
    gop: u32,
    phases: u64,
    gpu: bool,
    out: Option<String>,
    http: u16,
    bwe: bool,
}

const USAGE: &str = "stream-probe list | run|serve [--monitor] [--wait] [--delay S] [--codec av1|h264] [--mbps 20] [--fps 60] [--secs 60] [--size WxH] [--gop N] [--phases S] [--no-gpu] [--out FILE] [--http PORT] [--bwe]";

fn fail(msg: &str) -> Error {
    Error::new(E_FAIL, msg)
}

fn parse() -> std::result::Result<(String, Opt), String> {
    let mut a = std::env::args().skip(1);
    let cmd = a.next().unwrap_or_default();
    let mut o = Opt {
        monitor: false,
        wait: false,
        delay: 45,
        av1: true,
        mbps: 20,
        fps: 60,
        secs: 60,
        size: None,
        gop: 600,
        phases: 0,
        gpu: true,
        out: None,
        http: 8787,
        bwe: false,
    };
    if cmd == "serve" {
        o.secs = 1800;
    }
    let num = |v: Option<String>, name: &str| -> std::result::Result<u64, String> {
        v.and_then(|v| v.parse().ok())
            .ok_or(format!("{name} needs a number"))
    };
    while let Some(k) = a.next() {
        match k.as_str() {
            "--monitor" => o.monitor = true,
            "--wait" => o.wait = true,
            "--no-gpu" => o.gpu = false,
            // str0m's bandwidth estimate paces the sending; it stuck at ~2 Mbit/s even on this PC (2026-12-17), so off
            // until the encoder's rate follows it
            "--bwe" => o.bwe = true,
            "--delay" => o.delay = num(a.next(), &k)?,
            "--mbps" => o.mbps = num(a.next(), &k)? as u32,
            "--fps" => o.fps = num(a.next(), &k)?.max(1) as u32,
            "--secs" => o.secs = num(a.next(), &k)?,
            "--gop" => o.gop = num(a.next(), &k)? as u32,
            "--phases" => o.phases = num(a.next(), &k)?,
            "--out" => o.out = a.next(),
            "--http" => o.http = num(a.next(), &k)? as u16,
            "--codec" => match a.next().as_deref() {
                Some("av1") => o.av1 = true,
                Some("h264") => o.av1 = false,
                _ => return Err("--codec is av1 or h264".into()),
            },
            "--size" => {
                let v = a.next().unwrap_or_default();
                let (w, h) = v.split_once('x').ok_or("--size is WxH")?;
                let (w, h) = (
                    w.parse::<u32>().map_err(|_| "--size is WxH")?,
                    h.parse::<u32>().map_err(|_| "--size is WxH")?,
                );
                o.size = Some((w & !1, h & !1));
            }
            _ => return Err(format!("unknown option {k}")),
        }
    }
    Ok((cmd, o))
}

fn main() {
    let (cmd, o) = match parse() {
        Ok(x) => x,
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(2);
        }
    };
    let r = unsafe {
        RoInitialize(RO_INIT_MULTITHREADED)
            .and_then(|_| MFStartup(MF_VERSION, MFSTARTUP_FULL))
            .and_then(|_| match cmd.as_str() {
                "list" => list(),
                "run" => run(&o, None).map(|(lines, path)| report(&lines, path.as_deref())),
                "serve" => serve(&o),
                _ => {
                    println!("{USAGE}");
                    Ok(())
                }
            })
    };
    if let Err(e) = r {
        eprintln!("error: {e}");
        std::process::exit(1);
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// Encoders and the GPU they sit on

struct Enc {
    act: IMFActivate,
    name: String,
    luid: Option<LUID>,
}

/// Hardware encoders from NV12 to `sub`, the best first (Media Foundation's own order).
unsafe fn encoders(sub: GUID) -> Result<Vec<Enc>> {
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

unsafe fn list() -> Result<()> {
    for (label, sub) in [
        ("AV1", MFVideoFormat_AV1),
        ("H.264", MFVideoFormat_H264),
        ("H.265", MFVideoFormat_HEVC),
    ] {
        let e = encoders(sub)?;
        if e.is_empty() {
            println!("{label}: no hardware encoder");
        }
        for e in e {
            let gpu = adapter(e.luid).map(|a| a.1).unwrap_or_default();
            println!("{label}: {} - {gpu}", e.name);
        }
    }
    Ok(())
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

/// An asynchronous hardware encoder, set up for low latency and a constant bit rate, fed from the GPU.
unsafe fn encoder(
    e: &Enc,
    mgr: &IMFDXGIDeviceManager,
    sub: GUID,
    (w, h): (u32, u32),
    o: &Opt,
    notes: &mut Vec<String>,
) -> Result<IMFTransform> {
    let mft: IMFTransform = e.act.ActivateObject()?;
    let attrs = mft.GetAttributes()?;
    attrs.SetUINT32(&MF_TRANSFORM_ASYNC_UNLOCK, 1)?;
    if attrs.SetUINT32(&MF_LOW_LATENCY, 1).is_err() {
        notes.push("MF_LOW_LATENCY refused".into());
    }
    mft.ProcessMessage(MFT_MESSAGE_SET_D3D_MANAGER, mgr.as_raw() as usize)?;
    let bps = o.mbps * 1_000_000;
    match mft.cast::<ICodecAPI>() {
        Ok(api) => {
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
        Err(_) => notes.push("no ICodecAPI".into()),
    }
    let size = ((w as u64) << 32) | h as u64;
    let rate = ((o.fps as u64) << 32) | 1;
    let out = video_type(sub, size, rate)?;
    out.SetUINT32(&MF_MT_AVG_BITRATE, bps)?;
    mft.SetOutputType(0, &out, 0)?;
    mft.SetInputType(0, &video_type(MFVideoFormat_NV12, size, rate)?, 0)?;
    mft.ProcessMessage(MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, 0)?;
    mft.ProcessMessage(MFT_MESSAGE_NOTIFY_START_OF_STREAM, 0)?;
    Ok(mft)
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

/// The AV1 sequence header if the encoder keeps it out of the stream (in its output type).
unsafe fn seq_header(mft: &IMFTransform) -> Option<Vec<u8>> {
    let t = mft.GetOutputCurrentType(0).ok()?;
    let n = t.GetBlobSize(&MF_MT_MPEG_SEQUENCE_HEADER).ok()?;
    let mut b = vec![0u8; n as usize];
    t.GetBlob(&MF_MT_MPEG_SEQUENCE_HEADER, &mut b, None).ok()?;
    Some(b)
}

/// Whether an AV1 temporal unit (low-overhead OBUs) carries a sequence header.
fn has_seq_header(mut d: &[u8]) -> bool {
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

// ---------------------------------------------------------------------------------------------------------------------
// The file the encoded frames go to

struct Out {
    f: BufWriter<File>,
    ivf: bool,
    frames: u32,
}

impl Out {
    fn new(path: &str, ivf: bool, (w, h): (u32, u32)) -> std::io::Result<Out> {
        let mut f = BufWriter::new(File::create(path)?);
        if ivf {
            f.write_all(b"DKIF")?;
            f.write_all(&0u16.to_le_bytes())?;
            f.write_all(&32u16.to_le_bytes())?;
            f.write_all(b"AV01")?;
            f.write_all(&(w as u16).to_le_bytes())?;
            f.write_all(&(h as u16).to_le_bytes())?;
            f.write_all(&1000u32.to_le_bytes())?; // time base 1/1000: timestamps in ms
            f.write_all(&1u32.to_le_bytes())?;
            f.write_all(&0u32.to_le_bytes())?; // frame count, set at the end
            f.write_all(&0u32.to_le_bytes())?;
        }
        Ok(Out { f, ivf, frames: 0 })
    }

    fn frame(&mut self, parts: &[&[u8]], ms: u64) -> std::io::Result<()> {
        if self.ivf {
            let n: usize = parts.iter().map(|p| p.len()).sum();
            self.f.write_all(&(n as u32).to_le_bytes())?;
            self.f.write_all(&ms.to_le_bytes())?;
        }
        for p in parts {
            self.f.write_all(p)?;
        }
        self.frames += 1;
        Ok(())
    }

    fn finish(mut self) -> std::io::Result<()> {
        if self.ivf {
            self.f.seek(SeekFrom::Start(24))?;
            self.f.write_all(&self.frames.to_le_bytes())?;
        }
        self.f.flush()
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// What it costs: GPU engines (performance counters) and this process's CPU

struct Gpu {
    q: PDH_HQUERY,
    c: PDH_HCOUNTER,
    pid: String,
    n: u32,
    encode: f64,
    encode_max: f64,
    own: f64,
    all3d: f64,
    spent: Duration,
}

impl Gpu {
    unsafe fn new() -> Option<Gpu> {
        let mut q = PDH_HQUERY::default();
        if PdhOpenQueryW(PCWSTR::null(), 0, &mut q) != 0 {
            return None;
        }
        let mut c = PDH_HCOUNTER::default();
        if PdhAddEnglishCounterW(q, w!("\\GPU Engine(*)\\Utilization Percentage"), 0, &mut c) != 0 {
            return None;
        }
        PdhCollectQueryData(q);
        let pid = format!("pid_{}_", GetCurrentProcessId());
        Some(Gpu {
            q,
            c,
            pid,
            n: 0,
            encode: 0.0,
            encode_max: 0.0,
            own: 0.0,
            all3d: 0.0,
            spent: Duration::ZERO,
        })
    }

    unsafe fn sample(&mut self) {
        let t = Instant::now();
        if PdhCollectQueryData(self.q) != 0 {
            return;
        }
        let (mut size, mut count) = (0u32, 0u32);
        PdhGetFormattedCounterArrayW(self.c, PDH_FMT_DOUBLE, &mut size, &mut count, None);
        if size == 0 {
            return;
        }
        let mut buf = vec![0u64; (size as usize).div_ceil(8)];
        let items = buf.as_mut_ptr() as *mut PDH_FMT_COUNTERVALUE_ITEM_W;
        if PdhGetFormattedCounterArrayW(self.c, PDH_FMT_DOUBLE, &mut size, &mut count, Some(items))
            != 0
        {
            return;
        }
        let (mut enc, mut own, mut all3d) = (0.0, 0.0, 0.0);
        for it in std::slice::from_raw_parts(items, count as usize) {
            let name = it.szName.to_string().unwrap_or_default();
            let v = it.FmtValue.Anonymous.doubleValue;
            if name.contains("engtype_VideoEncode") {
                enc += v;
            }
            if name.contains("engtype_3D") {
                all3d += v;
            }
            if name.contains(&self.pid) {
                own += v;
            }
        }
        self.n += 1;
        self.encode += enc;
        self.encode_max = self.encode_max.max(enc);
        self.own += own;
        self.all3d += all3d;
        self.spent += t.elapsed();
    }
}

fn cpu_100ns() -> i64 {
    let (mut c, mut e, mut k, mut u) = (
        FILETIME::default(),
        FILETIME::default(),
        FILETIME::default(),
        FILETIME::default(),
    );
    unsafe {
        let _ = GetProcessTimes(GetCurrentProcess(), &mut c, &mut e, &mut k, &mut u);
    }
    let ft = |f: FILETIME| ((f.dwHighDateTime as i64) << 32) | f.dwLowDateTime as i64;
    ft(k) + ft(u)
}

/// Now on the clock capture frames are stamped with (QPC, in 100 ns).
fn qpc_100ns() -> i64 {
    let (mut c, mut f) = (0i64, 0i64);
    unsafe {
        let _ = QueryPerformanceCounter(&mut c);
        let _ = QueryPerformanceFrequency(&mut f);
    }
    (c as i128 * 10_000_000 / f.max(1) as i128) as i64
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

/// The game window (League's class), waiting for it with `--wait`; the primary screen with `--monitor`.
unsafe fn target(o: &Opt) -> Result<(GraphicsCaptureItem, String)> {
    let interop = factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()?;
    if o.monitor {
        let m = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
        return Ok((interop.CreateForMonitor(m)?, "primary screen".into()));
    }
    let mut said = false;
    loop {
        if let Ok(h) = FindWindowW(w!("RiotWindowClass"), PCWSTR::null()) {
            if said && o.delay > 0 {
                println!(
                    "game window found, waiting {} s for the loading screen",
                    o.delay
                );
                std::thread::sleep(Duration::from_secs(o.delay));
            }
            return Ok((interop.CreateForWindow(h)?, "game window".into()));
        }
        if !o.wait {
            return Err(fail(
                "no game window (start a game, or use --wait or --monitor)",
            ));
        }
        if !said {
            println!("waiting for a game...");
            said = true;
        }
        std::thread::sleep(Duration::from_secs(1));
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// The run

#[derive(Default)]
struct Stats {
    arrived: u64,
    skipped: u64,
    fed: u64,
    encoded: u64,
    keys: u64,
    bytes: u64,
    enc_ms: Vec<f64>,
    total_ms: Vec<f64>,
    reordered: u64,
    on_secs: f64,
}

fn pct(v: &mut [f64], p: f64) -> f64 {
    if v.is_empty() {
        return 0.0;
    }
    v.sort_by(|a, b| a.total_cmp(b));
    v[((v.len() - 1) as f64 * p).round() as usize]
}

/// Captures and encodes for `o.secs`; the frames go to the file (`run`, or `serve` with `--out`) and to the room
/// (`serve`). Returns the report's lines and the file.
unsafe fn run(o: &Opt, link: Option<&net::Link>) -> Result<(Vec<String>, Option<String>)> {
    let sub = if o.av1 {
        MFVideoFormat_AV1
    } else {
        MFVideoFormat_H264
    };
    let codec = if o.av1 { "AV1" } else { "H.264" };
    let enc = encoders(sub)?
        .into_iter()
        .next()
        .ok_or_else(|| fail(&format!("no hardware encoder for {codec}")))?;
    let (adapter, gpu_name) = adapter(enc.luid)?;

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

    let (item, what) = target(o)?;
    let sz = item.Size()?;
    let (cw, ch) = (sz.Width as u32, sz.Height as u32);
    let (ow, oh) = o.size.unwrap_or((cw & !1, ch & !1));
    if !o.av1 && ow > 4096 {
        println!("note: H.264 encoders often stop at 4096 px wide - try --size 3840x1080");
    }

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

    // the encoder, sharing the device
    let mut token = 0u32;
    let mut mgr = None;
    MFCreateDXGIDeviceManager(&mut token, &mut mgr)?;
    let mgr = mgr.ok_or_else(|| fail("no DXGI device manager"))?;
    mgr.ResetDevice(&dev, token)?;
    let mut notes = Vec::new();
    let mft = encoder(&enc, &mgr, sub, (ow, oh), o, &mut notes)?;
    let provides =
        mft.GetOutputStreamInfo(0)?.dwFlags & MFT_OUTPUT_STREAM_PROVIDES_SAMPLES.0 as u32 != 0;
    if !provides {
        return Err(fail(
            "encoder wants output samples from us (not a hardware encoder?)",
        ));
    }
    let seq = if o.av1 { seq_header(&mft) } else { None };

    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let path = o.out.clone().or_else(|| {
        link.is_none().then(|| {
            format!(
                "stream-probe-{stamp}.{}",
                if o.av1 { "ivf" } else { "h264" }
            )
        })
    });
    let mut out = match &path {
        Some(p) => Some(Out::new(p, o.av1, (ow, oh)).map_err(|e| fail(&e.to_string()))?),
        None => None,
    };
    let api = mft.cast::<ICodecAPI>().ok();
    let mut forced = 0u64;

    // the encoder's events (need input, have output) and the frames meet in one queue
    let (tx, rx) = mpsc::channel::<Msg>();
    {
        struct Gen(IMFMediaEventGenerator);
        unsafe impl Send for Gen {}
        let g = Gen(mft.cast()?);
        let tx = tx.clone();
        std::thread::spawn(move || {
            let g = g;
            loop {
                let Ok(ev) = (unsafe { g.0.GetEvent(MEDIA_EVENT_GENERATOR_GET_EVENT_FLAGS(0)) })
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

    println!(
        "{codec} on {} ({gpu_name}), {what} {cw}x{ch} -> {ow}x{oh}, {} Mbit/s, {} fps, {} s -> {}",
        enc.name,
        o.mbps,
        o.fps,
        o.secs,
        path.as_deref().unwrap_or("the room")
    );
    for n in &notes {
        println!("note: {n}");
    }

    let mut gpu = if o.gpu { Gpu::new() } else { None };
    let mut st = Stats::default();
    // fed frames in order: low-latency encoders keep the order (no B-frames)
    let mut inflight: VecDeque<(i64, Instant, i64)> = VecDeque::new();
    let mut first_ts: Option<i64> = None;
    let mut need = 0u32;
    let mut waiting = false;
    let mut last_fed: Option<Instant> = None;
    let min_gap = Duration::from_secs_f64(0.9 / o.fps as f64);
    let mut cap: Option<Cap> = None;
    let mut on_since: Option<Instant> = None;
    let cpu0 = cpu_100ns();
    let t0 = Instant::now();
    let end = t0 + Duration::from_secs(o.secs);
    let mut next_gpu = t0 + Duration::from_secs(1);

    loop {
        let now = Instant::now();
        if now >= end || link.is_some_and(|l| l.stop.load(Ordering::Relaxed)) {
            break;
        }
        // on or off (phases: on first)
        let want_on = o.phases == 0 || ((now - t0).as_secs() / o.phases).is_multiple_of(2);
        if want_on && cap.is_none() {
            cap = Some(Cap::start(&item, &rt_dev, o.fps, &tx)?);
            on_since = Some(now);
            if o.phases > 0 {
                let _ = MessageBeep(MB_OK);
            }
        } else if !want_on && cap.is_some() {
            if let Some(c) = cap.take() {
                c.stop();
            }
            if let Some(s) = on_since.take() {
                st.on_secs += s.elapsed().as_secs_f64();
            }
            let _ = MessageBeep(MB_ICONHAND);
            waiting = false;
        }
        if now >= next_gpu {
            if let Some(g) = gpu.as_mut() {
                g.sample();
            }
            next_gpu += Duration::from_secs(1);
        }

        let wait = match (waiting && need > 0, last_fed) {
            (true, Some(t)) => (t + min_gap).saturating_duration_since(now),
            _ => Duration::from_millis(50),
        };
        match rx.recv_timeout(wait) {
            Ok(Msg::Frame) => {
                st.arrived += 1;
                waiting = cap.is_some();
            }
            Ok(Msg::Need) => need += 1,
            Ok(Msg::Have) => {
                if let Some((data, key, ts)) = take_output(&mft, seq.as_deref())? {
                    if let Some(f) = out.as_mut() {
                        f.frame(&[&data], (ts / 10_000) as u64)
                            .map_err(|e| fail(&e.to_string()))?;
                    }
                    st.encoded += 1;
                    st.keys += key as u64;
                    st.bytes += data.len() as u64;
                    if let Some((fed_ts, fed_at, captured)) = inflight.pop_front() {
                        st.reordered += (fed_ts != ts) as u64;
                        st.enc_ms.push(fed_at.elapsed().as_secs_f64() * 1000.0);
                        st.total_ms.push((qpc_100ns() - captured) as f64 / 10_000.0);
                    }
                    if let Some(l) = link {
                        let _ = l.tx.send(net::Cmd::Frame(net::Frame {
                            data: data.into(),
                            key,
                            ts,
                        }));
                    }
                }
            }
            Ok(Msg::Other) => {}
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }

        if waiting && need > 0 {
            let now = Instant::now();
            if last_fed.is_some_and(|t| now - t < min_gap) {
                continue;
            }
            waiting = false;
            let Some(c) = cap.as_ref() else { continue };
            let Some(frame) = c.latest(&mut st.skipped) else {
                continue;
            };
            let captured = frame.SystemRelativeTime()?.Duration;
            let tex: ID3D11Texture2D = frame
                .Surface()?
                .cast::<IDirect3DDxgiInterfaceAccess>()?
                .GetInterface()?;
            let (slot, view) = &ring[(st.fed % RING as u64) as usize];
            let mut iv = None;
            vdev.CreateVideoProcessorInputView(&tex, &venum, &in_desc, Some(&mut iv))?;
            let mut streams = [D3D11_VIDEO_PROCESSOR_STREAM {
                Enable: true.into(),
                pInputSurface: ManuallyDrop::new(iv),
                ..Default::default()
            }];
            let r = vctx.VideoProcessorBlt(&vp, view, 0, &streams);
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
            s.SetSampleDuration(10_000_000 / o.fps as i64)?;
            if link.is_some_and(|l| l.want_key.swap(false, Ordering::Relaxed)) {
                if let Some(api) = &api {
                    if api
                        .SetValue(&CODECAPI_AVEncVideoForceKeyFrame, &ui4(1))
                        .is_ok()
                    {
                        forced += 1;
                    }
                }
            }
            mft.ProcessInput(0, &s, 0)?;
            inflight.push_back((ts, Instant::now(), captured));
            need -= 1;
            st.fed += 1;
            last_fed = Some(now);
        }
        // a frame without a NeedInput waits in the pool; the next NeedInput takes the newest
    }
    if let Some(c) = cap.take() {
        c.stop();
    }
    if let Some(s) = on_since.take() {
        st.on_secs += s.elapsed().as_secs_f64();
    }
    // the last frames out of the encoder
    let _ = mft.ProcessMessage(MFT_MESSAGE_NOTIFY_END_OF_STREAM, 0);
    let _ = mft.ProcessMessage(MFT_MESSAGE_COMMAND_DRAIN, 0);
    let drain_end = Instant::now() + Duration::from_millis(500);
    while let Ok(m) = rx.recv_timeout(drain_end.saturating_duration_since(Instant::now())) {
        if let Msg::Have = m {
            if let Some((data, _, ts)) = take_output(&mft, seq.as_deref())? {
                if let Some(f) = out.as_mut() {
                    f.frame(&[&data], (ts / 10_000) as u64)
                        .map_err(|e| fail(&e.to_string()))?;
                }
                st.encoded += 1;
                st.bytes += data.len() as u64;
            }
        }
    }
    let secs = t0.elapsed().as_secs_f64();
    let cpu = (cpu_100ns() - cpu0) as f64 / 10_000_000.0;
    if let Some(f) = out {
        f.finish().map_err(|e| fail(&e.to_string()))?;
    }

    let on = st.on_secs.max(0.001);
    let mut r = vec![
        format!("{codec} | {} | {gpu_name}", enc.name),
        format!("{what} {cw}x{ch} -> {ow}x{oh}, target {} Mbit/s, {} fps, GOP {}", o.mbps, o.fps, o.gop),
        format!("ran {secs:.1} s, streaming {on:.1} s{}", if o.phases > 0 { format!(" (phases of {} s, on first)", o.phases) } else { String::new() }),
        format!(
            "frames: {} arrived, {} encoded ({:.1}/s while on), {} older ones skipped, {} key frames",
            st.arrived,
            st.encoded,
            st.encoded as f64 / on,
            st.skipped,
            st.keys
        ),
        format!("bit rate: {:.1} Mbit/s while on, {:.0} KB a frame", st.bytes as f64 * 8.0 / on / 1e6, st.bytes as f64 / st.encoded.max(1) as f64 / 1024.0),
        format!(
            "encoder: median {:.1} ms, 95 % {:.1} ms, max {:.1} ms (frame in -> bytes out)",
            pct(&mut st.enc_ms, 0.5),
            pct(&mut st.enc_ms, 0.95),
            pct(&mut st.enc_ms, 1.0)
        ),
        format!(
            "on screen -> bytes: median {:.1} ms, 95 % {:.1} ms, max {:.1} ms (Windows stamps a frame with the coming refresh, so below 0 is possible)",
            pct(&mut st.total_ms, 0.5),
            pct(&mut st.total_ms, 0.95),
            pct(&mut st.total_ms, 1.0)
        ),
        format!("CPU of this process: {:.2} % of one core ({cpu:.2} s)", cpu / secs * 100.0),
        if st.reordered > 0 {
            format!("{} frames came out with another time stamp than fed", st.reordered)
        } else {
            "frames came out in the order fed".into()
        },
    ];
    if let Some(g) = gpu.filter(|g| g.n > 0) {
        let n = g.n as f64;
        r.push(format!(
            "GPU: video encoder {:.1} % (max {:.1} %), this process all engines {:.1} %, 3D of all processes {:.1} % (over the whole run; counters took {:.0} ms)",
            g.encode / n,
            g.encode_max,
            g.own / n,
            g.all3d / n,
            g.spent.as_secs_f64() * 1000.0
        ));
    }
    if let Some(h) = &seq {
        r.push(format!(
            "AV1 sequence header in the output type: {} bytes",
            h.len()
        ));
    }
    if link.is_some() {
        r.push(format!("key frames forced for viewers: {forced}"));
    }
    for n in &notes {
        r.push(format!("note: {n}"));
    }
    Ok((r, path))
}

fn report(lines: &[String], path: Option<&str>) {
    let text = lines.join("\n");
    println!("\n{text}");
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let file = path
        .map(|p| format!("{p}.txt"))
        .unwrap_or_else(|| format!("stream-probe-serve-{stamp}.txt"));
    let _ = std::fs::write(file, format!("{text}\n"));
}

/// Step 2: opens a room, serves the viewer page on 127.0.0.1, and streams until `--secs` are over.
unsafe fn serve(o: &Opt) -> Result<()> {
    let host = net::Host::start(o.av1, o.mbps, o.bwe).map_err(|e| fail(&format!("room: {e}")))?;
    let code = net::show_code(&host.code);
    http_viewer(o.http);
    println!("ROOM CODE: {code}");
    println!(
        "viewer on this PC: http://127.0.0.1:{}/#{}",
        o.http, host.code
    );
    let r = run(o, Some(&host.link));
    let viewers = host.link.viewers.load(Ordering::Relaxed);
    let st = host.finish();
    let (mut lines, path) = r?;
    lines.insert(0, format!("room {code}, {viewers} viewers at the end"));
    lines.extend(st.lines);
    report(&lines, path.as_deref());
    Ok(())
}

/// viewer.html on http://127.0.0.1:port – only this PC (no firewall question while a game runs).
fn http_viewer(port: u16) {
    use std::io::Read;
    let page: Arc<str> = Arc::from(include_str!("../viewer.html"));
    let Ok(l) = std::net::TcpListener::bind(("127.0.0.1", port)) else {
        println!("note: port {port} is taken, open viewer.html as a file instead");
        return;
    };
    std::thread::spawn(move || {
        for s in l.incoming().flatten() {
            let mut s = s;
            let mut buf = [0u8; 2048];
            let _ = s.read(&mut buf);
            let head = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
                page.len()
            );
            let _ = s.write_all(head.as_bytes());
            let _ = s.write_all(page.as_bytes());
        }
    });
}
