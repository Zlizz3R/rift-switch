//! The game's sound for the viewers: League's own process only, encoded with Opus.
//!
//! **Capture.** WASAPI's process loopback (Windows 10 2004 and newer) hands over what one process tree plays – the
//! game's – before it is mixed with the rest, so Discord, music and the microphone never get in. Asked for as 48 kHz
//! stereo 16 bit; Windows converts whatever the game plays.
//!
//! **Encoder.** libopus (vendored, `opus-head-sys`), 20 ms frames at 128 kbit/s, "audio" mode (game sound is more
//! music than speech). One Opus packet is one RTP packet; [`Clock`] gives the stamps.
//!
//! Silence still goes out as tiny packets, so the viewer's clock keeps running; when the game sends nothing at all
//! (minimised, loading), the stamps jump on with the wall clock once it comes back.

use std::mem::ManuallyDrop;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use windows::core::{implement, Interface, Ref, Result, HRESULT};
use windows::Win32::Foundation::{CloseHandle, E_FAIL, HANDLE, HWND, WAIT_OBJECT_0};
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::StructuredStorage::{
    PROPVARIANT, PROPVARIANT_0, PROPVARIANT_0_0, PROPVARIANT_0_0_0,
};
use windows::Win32::System::Com::BLOB;
use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject};
use windows::Win32::System::Variant::VT_BLOB;
use windows::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId;

pub const RATE: u32 = 48_000;
pub const CHANNELS: usize = 2;
/// 20 ms at 48 kHz, per channel.
pub const FRAME: usize = 960;
pub const BITRATE: i32 = 128_000;

/// The process that owns a window (the game's).
pub fn window_pid(h: isize) -> Option<u32> {
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(HWND(h as _), Some(&mut pid)) };
    (pid != 0).then_some(pid)
}

// ---------------------------------------------------------------------------------------------------------------------
// Opus

/// A libopus encoder: 48 kHz stereo, 20 ms frames.
pub struct Opus(*mut opus_head_sys::OpusEncoder);

// the encoder is only ever used by the thread that owns it
unsafe impl Send for Opus {}

impl Opus {
    pub fn new(bitrate: i32) -> Option<Opus> {
        use opus_head_sys::*;
        let mut err = 0;
        let e = unsafe {
            opus_encoder_create(
                RATE as i32,
                CHANNELS as i32,
                OPUS_APPLICATION_AUDIO as i32,
                &mut err,
            )
        };
        if e.is_null() || err != OPUS_OK as i32 {
            return None;
        }
        unsafe { opus_encoder_ctl(e, OPUS_SET_BITRATE_REQUEST as i32, bitrate) };
        Some(Opus(e))
    }

    /// One frame ([`FRAME`] samples a channel, interleaved) → one Opus packet.
    pub fn encode(&mut self, pcm: &[i16]) -> Option<Vec<u8>> {
        if pcm.len() != FRAME * CHANNELS {
            return None;
        }
        let mut out = vec![0u8; 1500];
        let n = unsafe {
            opus_head_sys::opus_encode(
                self.0,
                pcm.as_ptr(),
                FRAME as i32,
                out.as_mut_ptr(),
                out.len() as i32,
            )
        };
        (n > 0).then(|| {
            out.truncate(n as usize);
            out
        })
    }
}

impl Drop for Opus {
    fn drop(&mut self) {
        unsafe { opus_head_sys::opus_encoder_destroy(self.0) };
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// RTP stamps

/// The stamps of the sound's packets, in 48 kHz ticks since the room opened: one frame further each packet, so the
/// viewer hears no wobble from when the capture thread happened to run – and back to the wall clock after a gap
/// (no sound from the game for a while, or a new game).
#[derive(Default)]
pub struct Clock {
    pos: Option<u64>,
}

/// How far the counted stamps may drift from the wall clock before they follow it.
const SLACK: u64 = RATE as u64 / 10;

impl Clock {
    /// The stamp for a packet finished `since` after the room opened.
    pub fn next(&mut self, since: Duration) -> u64 {
        let wall =
            (since.as_micros() as u64 * RATE as u64 / 1_000_000).saturating_sub(FRAME as u64);
        let ts = match self.pos {
            Some(p) if p + SLACK >= wall && p <= wall + SLACK => p,
            _ => wall,
        };
        self.pos = Some(ts + FRAME as u64);
        ts
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// Process loopback

#[implement(IActivateAudioInterfaceCompletionHandler)]
struct Activated(mpsc::SyncSender<()>);

impl IActivateAudioInterfaceCompletionHandler_Impl for Activated_Impl {
    fn ActivateCompleted(&self, _op: Ref<IActivateAudioInterfaceAsyncOperation>) -> Result<()> {
        let _ = self.0.try_send(());
        Ok(())
    }
}

/// What one process tree plays, as 48 kHz stereo 16 bit.
pub struct Loopback {
    client: IAudioClient,
    capture: IAudioCaptureClient,
    event: HANDLE,
}

// COM objects of a multithreaded apartment, used by the one thread that owns this
unsafe impl Send for Loopback {}

impl Loopback {
    /// Opens the loopback of process `pid` and its children (COM must be initialised on this thread).
    pub fn open(pid: u32) -> Result<Loopback> {
        let fail = |m: &str| windows::core::Error::new(E_FAIL, m);
        let mut params = AUDIOCLIENT_ACTIVATION_PARAMS {
            ActivationType: AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
            Anonymous: AUDIOCLIENT_ACTIVATION_PARAMS_0 {
                ProcessLoopbackParams: AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS {
                    TargetProcessId: pid,
                    ProcessLoopbackMode: PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE,
                },
            },
        };
        // never dropped: PROPVARIANT's drop would hand the blob (on this stack) to CoTaskMemFree
        let pv = ManuallyDrop::new(PROPVARIANT {
            Anonymous: PROPVARIANT_0 {
                Anonymous: ManuallyDrop::new(PROPVARIANT_0_0 {
                    vt: VT_BLOB,
                    wReserved1: 0,
                    wReserved2: 0,
                    wReserved3: 0,
                    Anonymous: PROPVARIANT_0_0_0 {
                        blob: BLOB {
                            cbSize: std::mem::size_of::<AUDIOCLIENT_ACTIVATION_PARAMS>() as u32,
                            pBlobData: &mut params as *mut _ as *mut u8,
                        },
                    },
                }),
            },
        });
        let (tx, rx) = mpsc::sync_channel(1);
        let done: IActivateAudioInterfaceCompletionHandler = Activated(tx).into();
        let op = unsafe {
            ActivateAudioInterfaceAsync(
                VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK,
                &IAudioClient::IID,
                Some(&*pv),
                &done,
            )
        }?;
        rx.recv_timeout(Duration::from_secs(5))
            .map_err(|_| fail("audio activation timed out"))?;
        let mut hr = HRESULT(0);
        let mut unk = None;
        unsafe { op.GetActivateResult(&mut hr, &mut unk) }?;
        hr.ok()?;
        let client: IAudioClient = unk.ok_or_else(|| fail("no audio client"))?.cast()?;
        let block = (CHANNELS * 2) as u16;
        let fmt = WAVEFORMATEX {
            wFormatTag: WAVE_FORMAT_PCM as u16,
            nChannels: CHANNELS as u16,
            nSamplesPerSec: RATE,
            nAvgBytesPerSec: RATE * block as u32,
            nBlockAlign: block,
            wBitsPerSample: 16,
            cbSize: 0,
        };
        unsafe {
            client.Initialize(
                AUDCLNT_SHAREMODE_SHARED,
                AUDCLNT_STREAMFLAGS_LOOPBACK
                    | AUDCLNT_STREAMFLAGS_EVENTCALLBACK
                    | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM
                    | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY,
                2_000_000, // 200 ms
                0,
                &fmt,
                None,
            )
        }?;
        let event = unsafe { CreateEventW(None, false, false, None) }?;
        let open = (|| unsafe {
            client.SetEventHandle(event)?;
            let capture: IAudioCaptureClient = client.GetService()?;
            client.Start()?;
            Ok(capture)
        })();
        match open {
            Ok(capture) => Ok(Loopback {
                client,
                capture,
                event,
            }),
            Err(e) => {
                unsafe {
                    let _ = CloseHandle(event);
                }
                Err(e)
            }
        }
    }

    /// Waits up to `wait` for sound and appends what came (interleaved). Ok(false): nothing came.
    pub fn read(&mut self, out: &mut Vec<i16>, wait: Duration) -> Result<bool> {
        if unsafe { WaitForSingleObject(self.event, wait.as_millis() as u32) } != WAIT_OBJECT_0 {
            return Ok(false);
        }
        let mut got = false;
        loop {
            let n = unsafe { self.capture.GetNextPacketSize() }?;
            if n == 0 {
                return Ok(got);
            }
            let mut data = std::ptr::null_mut();
            let mut frames = 0u32;
            let mut flags = 0u32;
            unsafe {
                self.capture
                    .GetBuffer(&mut data, &mut frames, &mut flags, None, None)
            }?;
            let len = frames as usize * CHANNELS;
            if flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 || data.is_null() {
                out.resize(out.len() + len, 0);
            } else {
                out.extend_from_slice(unsafe {
                    std::slice::from_raw_parts(data as *const i16, len)
                });
            }
            unsafe { self.capture.ReleaseBuffer(frames) }?;
            got = true;
        }
    }
}

impl Drop for Loopback {
    fn drop(&mut self) {
        unsafe {
            let _ = self.client.Stop();
            let _ = CloseHandle(self.event);
        }
    }
}

/// Captures process `pid` and hands each encoded 20 ms packet to `send` with the moment it was finished, until
/// `go` says no or an error. COM must be initialised on this thread.
pub fn run(pid: u32, go: &dyn Fn() -> bool, send: &mut dyn FnMut(Vec<u8>, Instant)) -> Result<()> {
    let mut lb = Loopback::open(pid)?;
    let mut enc =
        Opus::new(BITRATE).ok_or_else(|| windows::core::Error::new(E_FAIL, "opus encoder"))?;
    let mut pcm: Vec<i16> = Vec::with_capacity(FRAME * CHANNELS * 4);
    while go() {
        lb.read(&mut pcm, Duration::from_millis(100))?;
        let mut used = 0;
        while pcm.len() - used >= FRAME * CHANNELS {
            if let Some(p) = enc.encode(&pcm[used..used + FRAME * CHANNELS]) {
                send(p, Instant::now());
            }
            used += FRAME * CHANNELS;
        }
        pcm.drain(..used);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opus_packets() {
        let mut e = Opus::new(BITRATE).expect("encoder");
        // a 440 Hz tone, then silence: both give a packet, silence a small one
        let tone: Vec<i16> = (0..FRAME)
            .flat_map(|i| {
                let v = ((i as f32 * 440.0 * std::f32::consts::TAU / RATE as f32).sin() * 8000.0)
                    as i16;
                [v, v]
            })
            .collect();
        let a = e.encode(&tone).expect("tone packet");
        let b = e
            .encode(&vec![0; FRAME * CHANNELS])
            .expect("silence packet");
        assert!(a.len() > 20 && a.len() < 1500, "tone: {} bytes", a.len());
        assert!(b.len() < a.len());
        // a frame of the wrong length is refused
        assert!(e.encode(&tone[..100]).is_none());
    }

    /// A process that plays sound (`RS_SOUND_PID`): 3 s of its loopback must come, and not be all silence.
    #[test]
    #[ignore]
    fn loopback_live() {
        let pid: u32 = std::env::var("RS_SOUND_PID").unwrap().parse().unwrap();
        crate::cap::init().unwrap();
        let mut lb = Loopback::open(pid).expect("loopback");
        let mut pcm = Vec::new();
        let t = Instant::now();
        while t.elapsed() < Duration::from_secs(3) {
            lb.read(&mut pcm, Duration::from_millis(100)).unwrap();
        }
        let secs = pcm.len() as f64 / (RATE as usize * CHANNELS) as f64;
        let peak = pcm.iter().map(|s| s.unsigned_abs()).max().unwrap_or(0);
        println!("{secs:.2} s of sound, peak {peak}");
        assert!(secs > 2.0, "only {secs:.2} s");
        assert!(peak > 500, "silent");
        let mut packets = 0;
        let mut e = Opus::new(BITRATE).unwrap();
        for f in pcm.as_chunks::<{ FRAME * CHANNELS }>().0 {
            packets += e.encode(f).is_some() as usize;
        }
        println!("{packets} Opus packets");
    }

    #[test]
    fn stamps() {
        let ms = Duration::from_millis;
        let mut c = Clock::default();
        let f = FRAME as u64;
        // the first packet: the wall clock, one frame back (the packet's start)
        let t0 = c.next(ms(1000));
        assert_eq!(t0, 48_000 - f);
        // a late or early thread changes nothing: one frame on each packet
        assert_eq!(c.next(ms(1035)), t0 + f);
        assert_eq!(c.next(ms(1030)), t0 + 2 * f);
        // after a second without sound: back to the wall clock
        let t = c.next(ms(2500));
        assert_eq!(t, 120_000 - f);
        assert_eq!(c.next(ms(2520)), t + f);
    }
}
