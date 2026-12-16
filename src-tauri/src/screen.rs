//! Reading the screen: its pixels (GDI) and the words on them (Windows' own text recognition,
//! Windows.Media.Ocr). Used by the overlays that go by what the game shows: the augment cards, the
//! loading screen's names, the relic times on the Tab screen. Nothing is sent to the game.
use super::*;

/// Letters and digits, lower case: "Mind to Matter" → "mindtomatter".
pub fn norm(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

pub(crate) fn edits(a: &str, b: &str) -> usize {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for i in 1..=a.len() {
        let mut prev = row[0];
        row[0] = i;
        for j in 1..=b.len() {
            let cur = row[j];
            row[j] = (row[j] + 1)
                .min(row[j - 1] + 1)
                .min(prev + usize::from(a[i - 1] != b[j - 1]));
            prev = cur;
        }
    }
    row[b.len()]
}

/// A word read off the screen: its box in the picture (pixels) and its text.
#[derive(Clone, Debug)]
pub struct Word {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub text: String,
    /// which line of the reader's answer it is in
    pub line: usize,
}

/// The words in a picture (BGRA rows). Windows' reader takes pictures up to MaxImageDimension
/// (2600 px) a side: a wider one (a 5120 px screen) is read in overlapping strips.
pub(crate) fn read_words(mut px: Vec<u8>, w: i32, h: i32) -> Option<Vec<Word>> {
    use windows::Media::Ocr::OcrEngine;
    unsafe {
        let _ = windows::Win32::System::WinRT::RoInitialize(
            windows::Win32::System::WinRT::RO_INIT_MULTITHREADED,
        );
    }
    // GDI leaves the alpha at 0: opaque, or the picture reads as empty
    for a in px.iter_mut().skip(3).step_by(4) {
        *a = 255;
    }
    let max = OcrEngine::MaxImageDimension().map_or(2600, |m| m as i32);
    if h > max {
        return None;
    }
    if w <= max {
        return read_part(&px, w, h, 0);
    }
    let over = 300;
    let step = max - over;
    let mut out = vec![];
    let mut x0 = 0;
    let mut part = 0;
    while x0 < w {
        let pw = max.min(w - x0);
        let mut strip = Vec::with_capacity((pw * h * 4) as usize);
        for row in 0..h {
            let s = ((row * w + x0) * 4) as usize;
            strip.extend_from_slice(&px[s..s + (pw * 4) as usize]);
        }
        // a word in the overlap belongs to the strip its middle is in
        let (own0, own1) = (
            if x0 == 0 { 0 } else { over / 2 },
            if x0 + pw >= w { pw } else { pw - over / 2 },
        );
        for mut word in read_part(&strip, pw, h, part * 100_000)? {
            let mid = word.x + word.w / 2.0;
            if mid >= f64::from(own0) && mid < f64::from(own1) {
                word.x += f64::from(x0);
                out.push(word);
            }
        }
        if x0 + pw >= w {
            break;
        }
        x0 += step;
        part += 1;
    }
    Some(out)
}

/// A picture (BGRA rows) `k` times bigger, smoothed (bilinear): small text – the Tab strip's times
/// on a 1080 px screen, ~12 px high – reads only bigger.
pub(crate) fn upscale(px: &[u8], w: i32, h: i32, k: i32) -> Vec<u8> {
    let (w, h, k) = (w as usize, h as usize, k.max(1) as usize);
    let (nw, nh) = (w * k, h * k);
    let mut out = vec![0u8; nw * nh * 4];
    for y in 0..nh {
        let fy = ((y as f64 + 0.5) / k as f64 - 0.5).clamp(0.0, (h - 1) as f64);
        let (y0, ty) = (fy.floor() as usize, fy.fract());
        let y1 = (y0 + 1).min(h - 1);
        for x in 0..nw {
            let fx = ((x as f64 + 0.5) / k as f64 - 0.5).clamp(0.0, (w - 1) as f64);
            let (x0, tx) = (fx.floor() as usize, fx.fract());
            let x1 = (x0 + 1).min(w - 1);
            for c in 0..4 {
                let p = |xx: usize, yy: usize| f64::from(px[(yy * w + xx) * 4 + c]);
                let top = p(x0, y0) * (1.0 - tx) + p(x1, y0) * tx;
                let bot = p(x0, y1) * (1.0 - tx) + p(x1, y1) * tx;
                out[(y * nw + x) * 4 + c] = (top * (1.0 - ty) + bot * ty).round() as u8;
            }
        }
    }
    out
}

/// `read_words` on the picture `k` times bigger; the words' places back in the picture's pixels.
pub(crate) fn read_words_scaled(px: Vec<u8>, w: i32, h: i32, k: i32) -> Option<Vec<Word>> {
    if k <= 1 {
        return read_words(px, w, h);
    }
    let big = upscale(&px, w, h, k);
    let kf = f64::from(k);
    Some(
        read_words(big, w * k, h * k)?
            .into_iter()
            .map(|mut x| {
                x.x /= kf;
                x.y /= kf;
                x.w /= kf;
                x.h /= kf;
                x
            })
            .collect(),
    )
}

/// The game's language ("de_DE", the League client's): the reader reads in it, the chat's words are
/// its (relics.rs). Empty: not known yet (English).
static LOCALE: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());

pub(crate) fn game_locale() -> String {
    LOCALE.lock().map(|l| l.clone()).unwrap_or_default()
}

/// Asks the League client for its language (at most every 5 minutes): called when a game is on.
pub(crate) async fn follow_locale() {
    use std::sync::atomic::{AtomicI64, Ordering};
    static ASKED: AtomicI64 = AtomicI64::new(0);
    let now = crate::now_ms();
    if now - ASKED.load(Ordering::Relaxed) < 300_000 {
        return;
    }
    ASKED.store(now, Ordering::Relaxed);
    let l = crate::riot::lcu("/riotclient/region-locale", 2000, "GET").await;
    if let Some(l) = l
        .as_ref()
        .and_then(|v| v["locale"].as_str())
        .filter(|l| !l.is_empty())
    {
        if let Ok(mut g) = LOCALE.lock() {
            l.clone_into(&mut g);
        }
    }
}

/// The reader's language for the game's ("de_DE" → "de-DE", Chinese by its script).
fn ocr_tag(locale: &str) -> String {
    match locale.to_ascii_lowercase().as_str() {
        "zh_cn" | "zh_my" => "zh-Hans-CN".into(),
        "zh_tw" => "zh-Hant-TW".into(),
        l => l.replace('_', "-"),
    }
}

/// A reader in the game's language if Windows has one, else English, else the user's.
fn make_engine(locale: &str) -> Option<windows::Media::Ocr::OcrEngine> {
    use windows::core::HSTRING;
    use windows::Media::Ocr::OcrEngine;
    [ocr_tag(locale), "en-US".into()]
        .iter()
        .filter(|t| !t.is_empty())
        .find_map(|t| {
            windows::Globalization::Language::CreateLanguage(&HSTRING::from(t.as_str()))
                .ok()
                .and_then(|l| OcrEngine::TryCreateFromLanguage(&l).ok())
        })
        .or_else(|| OcrEngine::TryCreateFromUserProfileLanguages().ok())
}

thread_local! {
    /// the reader, made once per thread and language (making one costs more than a read)
    static ENGINE: std::cell::RefCell<Option<(String, Option<windows::Media::Ocr::OcrEngine>)>> =
        const { std::cell::RefCell::new(None) };
}

fn engine() -> Option<windows::Media::Ocr::OcrEngine> {
    let want = game_locale();
    ENGINE.with(|e| {
        let mut e = e.borrow_mut();
        if e.as_ref().is_none_or(|(l, _)| *l != want) {
            *e = Some((want.clone(), make_engine(&want)));
        }
        e.as_ref().and_then(|(_, x)| x.clone())
    })
}

/// One picture no bigger than the reader takes; `line0` keeps line numbers apart between strips.
fn read_part(px: &[u8], w: i32, h: i32, line0: usize) -> Option<Vec<Word>> {
    use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
    use windows::Security::Cryptography::CryptographicBuffer;
    let engine = engine()?;
    let buf = CryptographicBuffer::CreateFromByteArray(px).ok()?;
    let bmp = SoftwareBitmap::CreateCopyFromBuffer(&buf, BitmapPixelFormat::Bgra8, w, h).ok()?;
    let res = engine.RecognizeAsync(&bmp).ok()?.get().ok()?;
    let mut out = vec![];
    for (line, l) in res.Lines().ok()?.into_iter().enumerate() {
        for word in l.Words().ok()? {
            let r = word.BoundingRect().ok()?;
            out.push(Word {
                x: f64::from(r.X),
                y: f64::from(r.Y),
                w: f64::from(r.Width),
                h: f64::from(r.Height),
                text: word.Text().ok()?.to_string(),
                line: line0 + line,
            });
        }
    }
    Some(out)
}
/// A part of a picture file (shares: left, top, width, height) as a JPEG of the given size, or as a PNG
/// that stays see-through where the file is (`clear`) – Windows' own decoder. None: no picture it knows.
pub fn cut_picture(
    file: &[u8],
    [left, top, pw, ph]: [f64; 4],
    (w, h): (u32, u32),
    clear: bool,
) -> Option<Vec<u8>> {
    use windows::Graphics::Imaging::{
        BitmapAlphaMode, BitmapBounds, BitmapDecoder, BitmapEncoder, BitmapInterpolationMode,
        BitmapPixelFormat, BitmapTransform, ColorManagementMode, ExifOrientationMode,
    };
    use windows::Security::Cryptography::CryptographicBuffer;
    use windows::Storage::Streams::{DataReader, InMemoryRandomAccessStream};
    let input = InMemoryRandomAccessStream::new().ok()?;
    let buf = CryptographicBuffer::CreateFromByteArray(file).ok()?;
    input.WriteAsync(&buf).ok()?.get().ok()?;
    input.Seek(0).ok()?;
    let dec = BitmapDecoder::CreateAsync(&input).ok()?.get().ok()?;
    let (fw, fh) = (
        f64::from(dec.PixelWidth().ok()?),
        f64::from(dec.PixelHeight().ok()?),
    );
    // scaled first, then cut: the whole picture at the size where the part is w × h
    let t = BitmapTransform::new().ok()?;
    let (sw, sh) = (
        (f64::from(w) / pw).round().max(f64::from(w)),
        (f64::from(h) / ph).round().max(f64::from(h)),
    );
    if fw < 1.0 || fh < 1.0 || sw > 20_000.0 || sh > 20_000.0 {
        return None;
    }
    t.SetScaledWidth(sw as u32).ok()?;
    t.SetScaledHeight(sh as u32).ok()?;
    t.SetInterpolationMode(BitmapInterpolationMode::Fant).ok()?;
    t.SetBounds(BitmapBounds {
        X: ((left * sw) as u32).min(sw as u32 - w),
        Y: ((top * sh) as u32).min(sh as u32 - h),
        Width: w,
        Height: h,
    })
    .ok()?;
    let bmp = dec
        .GetSoftwareBitmapTransformedAsync(
            BitmapPixelFormat::Bgra8,
            if clear {
                BitmapAlphaMode::Premultiplied
            } else {
                BitmapAlphaMode::Ignore
            },
            &t,
            ExifOrientationMode::IgnoreExifOrientation,
            ColorManagementMode::DoNotColorManage,
        )
        .ok()?
        .get()
        .ok()?;
    let out = InMemoryRandomAccessStream::new().ok()?;
    let id = if clear {
        BitmapEncoder::PngEncoderId()
    } else {
        BitmapEncoder::JpegEncoderId()
    };
    let enc = BitmapEncoder::CreateAsync(id.ok()?, &out)
        .ok()?
        .get()
        .ok()?;
    enc.SetSoftwareBitmap(&bmp).ok()?;
    enc.FlushAsync().ok()?.get().ok()?;
    let len = out.Size().ok()? as usize;
    let reader = DataReader::CreateDataReader(&out.GetInputStreamAt(0).ok()?).ok()?;
    reader.LoadAsync(len as u32).ok()?.get().ok()?;
    let mut bytes = vec![0u8; len];
    reader.ReadBytes(&mut bytes).ok()?;
    Some(bytes)
}

/// A title: words of one line close together (cards side by side can share a line – a gap wider
/// than the letters are high splits them). Its centre x, top y and letter height, in pixels.
#[derive(Clone, Debug, PartialEq)]
pub struct Title {
    pub cx: f64,
    pub top: f64,
    pub h: f64,
    /// its width, first letter to last
    pub w: f64,
    pub text: String,
}

pub fn titles(words: &[Word]) -> Vec<Title> {
    let mut ws: Vec<&Word> = words.iter().collect();
    ws.sort_by_key(|w| (w.line, w.x as i64));
    let mut out: Vec<Title> = vec![];
    let mut cur: Vec<&Word> = vec![];
    let flush = |cur: &mut Vec<&Word>, out: &mut Vec<Title>| {
        if cur.is_empty() {
            return;
        }
        let x0 = cur.iter().map(|w| w.x).fold(f64::MAX, f64::min);
        let x1 = cur.iter().map(|w| w.x + w.w).fold(f64::MIN, f64::max);
        out.push(Title {
            cx: (x0 + x1) / 2.0,
            top: cur.iter().map(|w| w.y).fold(f64::MAX, f64::min),
            h: cur.iter().map(|w| w.h).fold(0.0, f64::max),
            w: x1 - x0,
            text: cur
                .iter()
                .map(|w| w.text.as_str())
                .collect::<Vec<_>>()
                .join(" "),
        });
        cur.clear();
    };
    for w in ws {
        if let Some(last) = cur.last() {
            if last.line != w.line || w.x - (last.x + last.w) > 1.2 * last.h.max(w.h) {
                flush(&mut cur, &mut out);
            }
        }
        cur.push(w);
    }
    flush(&mut cur, &mut out);
    out
}
/// The screen's pixels in a rectangle (physical pixels): BGRA rows, None when it can't be read.
pub fn grab_rect(x: i32, y: i32, w: i32, h: i32) -> Option<Vec<u8>> {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Graphics::Gdi::*;
    if w <= 0 || h <= 0 {
        return None;
    }
    unsafe {
        let screen = GetDC(HWND::default());
        if screen.is_invalid() {
            return None;
        }
        let mem = CreateCompatibleDC(screen);
        let bmp = CreateCompatibleBitmap(screen, w, h);
        let old = SelectObject(mem, bmp);
        let ok = BitBlt(mem, 0, 0, w, h, screen, x, y, SRCCOPY).is_ok();
        let mut bi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut buf = vec![0u8; (w * h * 4) as usize];
        SelectObject(mem, old);
        let n = GetDIBits(
            mem,
            bmp,
            0,
            h as u32,
            Some(buf.as_mut_ptr().cast()),
            &mut bi,
            DIB_RGB_COLORS,
        );
        let _ = DeleteObject(bmp);
        let _ = DeleteDC(mem);
        ReleaseDC(HWND::default(), screen);
        (ok && n > 0).then_some(buf)
    }
}

/// Keeps a window out of screen captures (Windows 10 2004 and later; else nothing happens): the
/// windows whose spot is read off the screen (card letters, loading ranks) must not read themselves.
/// This also keeps them out of the player's own screenshots and streams.
pub fn hide_from_capture(w: &WebviewWindow) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{
        SetWindowDisplayAffinity, WDA_EXCLUDEFROMCAPTURE,
    };
    // test copies with RS_CAPTURE_OK stay on screenshots (to check the overlays)
    if test_mode() && std::env::var_os("RS_CAPTURE_OK").is_some() {
        return;
    }
    if let Ok(h) = w.hwnd() {
        unsafe {
            let _ = SetWindowDisplayAffinity(HWND(h.0 as _), WDA_EXCLUDEFROMCAPTURE);
        }
    }
}

/// A window put on screen captures (shown) or taken out of them again (see hide_from_capture).
pub fn show_in_capture(w: &WebviewWindow, shown: bool) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{SetWindowDisplayAffinity, WDA_NONE};
    if !shown {
        return hide_from_capture(w);
    }
    if let Ok(h) = w.hwnd() {
        unsafe {
            let _ = SetWindowDisplayAffinity(HWND(h.0 as _), WDA_NONE);
        }
    }
}

#[cfg(test)]
mod tests {
    /// A picture's lines as the reader reads them, 1x to 3x (BGRA rows): RS_OCR_PIC=file,w,h
    #[test]
    #[ignore]
    fn read_a_picture() {
        let v = std::env::var("RS_OCR_PIC").unwrap();
        let p: Vec<&str> = v.split(',').collect();
        let (w, h): (i32, i32) = (p[1].parse().unwrap(), p[2].parse().unwrap());
        let px = std::fs::read(p[0]).unwrap();
        for k in 1..=3 {
            let t = std::time::Instant::now();
            let words = super::read_words_scaled(px.clone(), w, h, k).unwrap_or_default();
            let ms = t.elapsed().as_millis();
            let mut lines: Vec<(usize, String)> = vec![];
            for x in &words {
                match lines.last_mut() {
                    Some((l, s)) if *l == x.line => {
                        s.push(' ');
                        s.push_str(&x.text);
                    }
                    _ => lines.push((x.line, x.text.clone())),
                }
            }
            println!("k{k} {ms} ms");
            for (_, s) in lines {
                println!("  {s}");
            }
        }
    }
}
