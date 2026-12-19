//! Text from the screen: Windows' own snipping tool takes a piece of it, and Windows' own reader finds the words.
//! Nothing leaves the computer.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::{Duration, Instant};
use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
use windows::Media::Ocr::OcrEngine;
use windows::Storage::Streams::DataWriter;
use windows::Win32::Foundation::{HANDLE, HGLOBAL, HWND, LPARAM, WPARAM};
use windows::Win32::Graphics::Gdi::BITMAPINFOHEADER;
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
use windows::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, GetClipboardData, GetClipboardSequenceNumber, IsClipboardFormatAvailable, OpenClipboard, SetClipboardData};
use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;
use windows::core::{Error, Result};

const DIB: u32 = 8;
const UNICODE_TEXT: u32 = 13;

/// What the last snip said: its words, or `None` when nothing was read.
pub static FOUND: Mutex<Option<Option<String>>> = Mutex::new(None);
/// A snip is being waited for, so a second click starts no second wait.
static WAITING: AtomicBool = AtomicBool::new(false);

/// Waits a minute at most for a picture on the clipboard, reads it, puts its words there instead and posts `message`.
/// Nothing is said when no picture came, as when the snip was given up. Call it just before the snipping tool is started.
pub fn start(window: HWND, message: u32) {
    if WAITING.swap(true, Relaxed) {
        return;
    }
    let window = window.0 as isize;
    let before = unsafe { GetClipboardSequenceNumber() };
    std::thread::spawn(move || {
        _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let began = Instant::now();
        let mut words = None;
        let mut came = false;
        while began.elapsed() < Duration::from_secs(60) {
            std::thread::sleep(Duration::from_millis(150));
            if unsafe { GetClipboardSequenceNumber() } == before {
                continue;
            }
            if unsafe { IsClipboardFormatAvailable(DIB) }.is_ok() {
                came = true;
                words = clipboard_picture().and_then(|(wide, high, pixels)| read(wide, high, &pixels).ok()).filter(|w| !w.trim().is_empty());
                if let Some(text) = &words {
                    _ = set_clipboard_text(text);
                }
                break;
            }
        }
        WAITING.store(false, Relaxed);
        if came {
            *FOUND.lock().unwrap() = Some(words);
            _ = unsafe { PostMessageW(Some(HWND(window as _)), message, WPARAM(0), LPARAM(0)) };
        }
    });
}

/// The words in a picture of BGRA rows, line by line.
pub fn read(wide: u32, high: u32, pixels: &[u8]) -> Result<String> {
    let engine = OcrEngine::TryCreateFromUserProfileLanguages()?;
    // shortcut: a larger snip is made smaller first, upgrade when someone reads whole screens of small print.
    let most = OcrEngine::MaxImageDimension()?;
    let step = wide.max(high).div_ceil(most).max(1);
    let (w, h) = (wide / step, high / step);
    let mut smaller = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            let at = (((y * step) * wide + x * step) * 4) as usize;
            smaller.extend_from_slice(&pixels[at..at + 4]);
        }
    }
    let writer = DataWriter::new()?;
    writer.WriteBytes(&smaller)?;
    let bitmap = SoftwareBitmap::Create(BitmapPixelFormat::Bgra8, w as i32, h as i32)?;
    bitmap.CopyFromBuffer(&writer.DetachBuffer()?)?;
    let result = engine.RecognizeAsync(&bitmap)?.join()?;
    let lines: Vec<String> = result.Lines()?.into_iter().filter_map(|line| line.Text().ok()).map(|text| String::from_utf16_lossy(&text)).collect();
    Ok(lines.join("\r\n"))
}

/// The picture on the clipboard as width, height and BGRA rows from the top.
fn clipboard_picture() -> Option<(u32, u32, Vec<u8>)> {
    unsafe {
        // Whoever put it there may still hold the clipboard for a moment.
        let open = (0..20).any(|_| OpenClipboard(None).is_ok() || { std::thread::sleep(Duration::from_millis(50)); false });
        if !open {
            return None;
        }
        let picture = GetClipboardData(DIB).ok().and_then(|data| {
            let memory = HGLOBAL(data.0);
            let start = GlobalLock(memory) as *const u8;
            let picture = (!start.is_null()).then(|| dib_pixels(std::slice::from_raw_parts(start, GlobalSize(memory)))).flatten();
            _ = GlobalUnlock(memory);
            picture
        });
        _ = CloseClipboard();
        picture
    }
}

/// A device independent bitmap of 24 or 32 bits, as the snipping tool leaves it.
fn dib_pixels(memory: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    if memory.len() < size_of::<BITMAPINFOHEADER>() {
        return None;
    }
    let header = unsafe { (memory.as_ptr() as *const BITMAPINFOHEADER).read_unaligned() };
    let (wide, high, bits) = (header.biWidth.unsigned_abs(), header.biHeight.unsigned_abs(), header.biBitCount as u32);
    if !(bits == 24 || bits == 32) || wide == 0 || high == 0 || wide > 20_000 || high > 20_000 {
        return None;
    }
    const BITFIELDS: u32 = 3;
    let masks = if header.biCompression == BITFIELDS && header.biSize == 40 { 12 } else { 0 };
    let row = (wide * bits / 8).div_ceil(4) * 4;
    let rows = memory.get(header.biSize as usize + masks..)?.get(..(row as usize).checked_mul(high as usize)?)?;
    let mut pixels = Vec::with_capacity((wide * high * 4) as usize);
    for y in 0..high {
        // Rows go upwards unless the height is negative.
        let from = if header.biHeight > 0 { high - 1 - y } else { y };
        let line = &rows[(from * row) as usize..];
        for x in 0..wide as usize {
            let at = x * bits as usize / 8;
            pixels.extend_from_slice(&[line[at], line[at + 1], line[at + 2], 255]);
        }
    }
    Some((wide, high, pixels))
}

pub fn set_clipboard_text(text: &str) -> Result<()> {
    let wide: Vec<u16> = text.encode_utf16().chain([0]).collect();
    unsafe {
        OpenClipboard(None)?;
        let done = (|| {
            EmptyClipboard()?;
            let memory = GlobalAlloc(GMEM_MOVEABLE, wide.len() * 2)?;
            let start = GlobalLock(memory) as *mut u16;
            if start.is_null() {
                return Err(Error::from_thread());
            }
            std::ptr::copy_nonoverlapping(wide.as_ptr(), start, wide.len());
            _ = GlobalUnlock(memory);
            SetClipboardData(UNICODE_TEXT, Some(HANDLE(memory.0)))?;
            Ok(())
        })();
        _ = CloseClipboard();
        done
    }
}

#[cfg(test)]
mod tests {
    use crate::draw::{Align, Color, Gfx, rect};
    use windows::Win32::Graphics::Gdi::BITMAPINFOHEADER;
    use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};

    /// Dark words on a light piece of screen come back as the same words.
    #[test]
    fn words_in_a_picture_are_read() {
        _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let g = Gfx::new().unwrap();
        let (wide, high) = (900, 220);
        let pixels = g
            .canvas(wide, high, 1.0, |g| {
                g.fill(rect(0.0, 0.0, wide as f32, high as f32), 0.0, Color { r: 1.0, g: 1.0, b: 1.0, a: 1.0 });
                g.text("Glimt reads this line", rect(30.0, 30.0, 840.0, 70.0), 44.0, 400, Align::Left, Color { a: 1.0, ..Default::default() });
                g.text("and the second one 2026", rect(30.0, 120.0, 840.0, 70.0), 44.0, 400, Align::Left, Color { a: 1.0, ..Default::default() });
            }, |_, pixels| Ok(pixels.to_vec()))
            .unwrap();
        let words = super::read(wide as u32, high as u32, &pixels).unwrap();
        assert_eq!(words, "Glimt reads this line\r\nand the second one 2026");
        // A bitmap as on the clipboard, two by two, rows upwards, and one that says it is bigger than it is.
        let header = BITMAPINFOHEADER { biSize: 40, biWidth: 2, biHeight: 2, biPlanes: 1, biBitCount: 24, ..Default::default() };
        let mut dib = unsafe { std::slice::from_raw_parts(&header as *const _ as *const u8, 40) }.to_vec();
        dib.extend([1, 2, 3, 4, 5, 6, 0, 0, 7, 8, 9, 10, 11, 12, 0, 0]);
        assert_eq!(super::dib_pixels(&dib), Some((2, 2, vec![7, 8, 9, 255, 10, 11, 12, 255, 1, 2, 3, 255, 4, 5, 6, 255])));
        assert_eq!(super::dib_pixels(&dib[..50]), None);
    }
}
