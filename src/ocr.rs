//! Text in a picture: Windows' own reader finds the words. Nothing leaves the computer.

use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
use windows::Media::Ocr::OcrEngine;
use windows::Storage::Streams::DataWriter;
use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData};
use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
use windows::core::{Error, Result};

const UNICODE_TEXT: u32 = 13;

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
    }
}
