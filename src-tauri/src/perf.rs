//! A stopwatch for each job the overlays do in a game, to see where the CPU goes before anything is
//! changed. Off unless a file `perf.on` lies in the data folder when the game starts: then `perf.log`
//! there gets a line for each job every minute. Counts and times only. Windows' text recognition works
//! in a thread of its own: its time shows as "took", not as the job's own CPU.
use super::*;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use windows::Win32::System::Threading::{GetCurrentProcess, GetCurrentThread, GetProcessTimes};
use windows::Win32::System::WindowsProgramming::{QueryProcessCycleTime, QueryThreadCycleTime};

static ON: AtomicBool = AtomicBool::new(false);
static RUNNING: AtomicBool = AtomicBool::new(false);

/// How often a job ran, the thread's cycles and the time it took (ms).
#[derive(Default, Clone, Copy)]
struct Sum {
    n: u32,
    cycles: u64,
    ms: f64,
}
static SUMS: Mutex<BTreeMap<&'static str, Sum>> = Mutex::new(BTreeMap::new());

fn thread_cycles() -> u64 {
    let mut c = 0;
    // SAFETY: plain Win32 call, the handle is a constant
    unsafe {
        let _ = QueryThreadCycleTime(GetCurrentThread(), &mut c);
    }
    c
}

/// Runs a job and counts what it used; nothing but the job while the stopwatch is off.
pub(crate) fn timed<T>(job: &'static str, f: impl FnOnce() -> T) -> T {
    if !ON.load(SeqCst) {
        return f();
    }
    let (from, at) = (thread_cycles(), std::time::Instant::now());
    let v = f();
    let used = thread_cycles().saturating_sub(from);
    let mut s = SUMS.lock().unwrap_or_else(|e| e.into_inner());
    let s = s.entry(job).or_default();
    s.n += 1;
    s.cycles += used;
    s.ms += at.elapsed().as_secs_f64() * 1000.0;
    v
}

/// The whole app's cycles and CPU time (seconds) so far.
fn whole() -> (u64, f64) {
    let mut c = 0;
    let (mut made, mut gone, mut kernel, mut user) = Default::default();
    // SAFETY: plain Win32 calls, the handle is a constant
    unsafe {
        let _ = QueryProcessCycleTime(GetCurrentProcess(), &mut c);
        let _ = GetProcessTimes(
            GetCurrentProcess(),
            &mut made,
            &mut gone,
            &mut kernel,
            &mut user,
        );
    }
    let secs = |t: windows::Win32::Foundation::FILETIME| {
        ((u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime)) as f64 / 1e7
    };
    (c, secs(kernel) + secs(user))
}

pub(crate) fn on_phase(p: &str) {
    if watcher::IN_GAME.contains(&p)
        && data().join("perf.on").exists()
        && !RUNNING.swap(true, SeqCst)
    {
        tauri::async_runtime::spawn(run());
    }
}

async fn run() {
    SUMS.lock().unwrap_or_else(|e| e.into_inner()).clear();
    ON.store(true, SeqCst);
    let (mut last, mut at) = (whole(), now_ms());
    while watcher::game_on() {
        sleep(1000).await;
        if now_ms() - at < 60_000 {
            continue;
        }
        let sums = std::mem::take(&mut *SUMS.lock().unwrap_or_else(|e| e.into_inner()));
        let (now, secs) = (whole(), (now_ms() - at) as f64 / 1000.0);
        let cpu = 100.0 * (now.1 - last.1) / secs;
        let cycles = now.0.saturating_sub(last.0).max(1) as f64;
        let mut out = format!("{} all {cpu:.1} % of a core\n", now_ms());
        for (job, s) in sums {
            out += &format!(
                "  {job:<14} {:>5.2} %  {:>5} times, took {:>6.1} ms each, {:>5.1} % of the time\n",
                cpu * s.cycles as f64 / cycles,
                s.n,
                s.ms / f64::from(s.n.max(1)),
                s.ms / 10.0 / secs,
            );
        }
        let file = data().join("perf.log");
        trim_log(&file, 1_000_000);
        use std::io::Write;
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&file)
        {
            let _ = f.write_all(out.as_bytes());
        }
        (last, at) = (now, now_ms());
    }
    ON.store(false, SeqCst);
    RUNNING.store(false, SeqCst);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screen::read_words;

    /// What the jobs cost without a game, on a screenshot and a recording:
    /// RS_SHOT = the game's picture (BGRA rows), RS_SHOT_W × RS_SHOT_H, RS_REC = an ARAM recording
    /// (relic-rec): cargo test --release cost_offline -- --ignored --nocapture
    #[test]
    #[ignore]
    fn cost_offline() {
        // the whole process: the text recognition works in threads of its own
        let cost = |name: &str, n: u32, f: &mut dyn FnMut()| {
            f();
            let (from, at) = (whole().1, std::time::Instant::now());
            for _ in 0..n {
                f();
            }
            println!(
                "{name:<26} {:>7.2} ms CPU, took {:>7.2} ms",
                (whole().1 - from) * 1000.0 / f64::from(n),
                at.elapsed().as_secs_f64() * 1000.0 / f64::from(n)
            );
        };
        let num = |k: &str| std::env::var(k).ok().and_then(|v| v.parse::<i32>().ok());
        if let (Some(f), Some(w), Some(h)) = (
            std::env::var_os("RS_SHOT"),
            num("RS_SHOT_W"),
            num("RS_SHOT_H"),
        ) {
            let all = std::fs::read(f).unwrap();
            // a part of it, in heights: from the left edge or around the middle
            let part = |x0: i32, pw: i32, y: (f64, f64)| {
                let (y0, y1) = ((y.0 * f64::from(h)) as i32, (y.1 * f64::from(h)) as i32);
                let mut out = vec![];
                for row in y0..y1 {
                    let s = ((row * w + x0) * 4) as usize;
                    out.extend_from_slice(&all[s..s + (pw * 4) as usize]);
                }
                (out, pw, y1 - y0)
            };
            let wide = (1.8 * f64::from(h)) as i32;
            let mid = (w - wide) / 2;
            let parts = [
                ("augments, whole band", part(mid, wide, (0.30, 0.52)), 30),
                (
                    "augments, titles' line",
                    part(mid, wide, (0.375, 0.445)),
                    30,
                ),
                (
                    "chat text",
                    part(0, (0.75 * f64::from(h)) as i32, (0.28, 0.90)),
                    30,
                ),
            ];
            for (name, (px, pw, ph), n) in &parts {
                cost(name, *n, &mut || {
                    std::hint::black_box(read_words(px.clone(), *pw, *ph));
                });
            }
            let (px, pw, _) = &parts[2].1;
            cost("chat look", 100, &mut || {
                std::hint::black_box(crate::spells::ping_rows(px, *pw as usize, 21));
            });
        }
        // the screen's pixels (no screenshot needed: the desktop as it is)
        for (name, pw, ph) in [
            ("grab 1080 x 893", 1080, 893),
            ("grab 510 x 510", 510, 510),
            ("grab 560 x 140 (ults)", 560, 140),
        ] {
            cost(name, 60, &mut || {
                std::hint::black_box(crate::screen::grab_rect(0, 0, pw, ph));
            });
        }
        if let Some(f) = std::env::var_os("RS_REC") {
            use std::io::Read;
            let mut data = vec![];
            let _ = flate2::read::GzDecoder::new(std::fs::File::open(f).unwrap())
                .take(40_000_000)
                .read_to_end(&mut data);
            let u16_at = |i: usize| u16::from_le_bytes([data[i], data[i + 1]]) as usize;
            let mut at = 4;
            let mut maps = vec![];
            while at + 16 < data.len() && maps.len() < 40 {
                let i = at + 1;
                at = match data[at] {
                    b'M' => i + 2 + u16_at(i),
                    b'C' => i + 6 + u16_at(i + 4),
                    b'H' => i + 8 + u16_at(i + 4) * u16_at(i + 6) * 4,
                    b'T' => i + 9,
                    b'P' => i + 9 + u16_at(i + 6).pow(2) * usize::from(data[i + 8]) * 4,
                    b'F' => {
                        let size = u16_at(i + 4);
                        let end = i + 6 + size * size * 4;
                        if end > data.len() {
                            break;
                        }
                        maps.push((data[i + 6..end].to_vec(), size));
                        end
                    }
                    _ => break,
                };
            }
            let mut r = crate::relics::Relics::new(12, "ARAM");
            let mut k = 0;
            println!("{} maps of {} px", maps.len(), maps[0].1);
            cost("relics", 400, &mut || {
                let (px, size) = &maps[(k / 10) % maps.len()];
                k += 1;
                r.look(
                    100.0 + k as f64 * 0.33,
                    Some(&crate::relic_eye::Map { px, size: *size }),
                );
            });
        }
    }
}
