//! Pointers in the manner of macOS: black with a white rim, a white hand, and a ball in all colours while something is waited for.
//! They are drawn here, in the size that the user has chosen in Windows. Windows forgets them as soon as it is asked to read its own again,
//! so nothing is changed that stays after Glimt.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};
use windows::Win32::Graphics::Gdi::{BITMAPINFO, BITMAPINFOHEADER, CreateBitmap, CreateDIBSection, DIB_RGB_COLORS, DeleteObject};
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{Result, w};

type Point = (f32, f32);
type Colour = [f32; 3];
const BLACK: Colour = [0.0; 3];
const WHITE: Colour = [1.0; 3];
/// The pointers are drawn on a square with this side, whatever size they get.
const SIDE: f32 = 32.0;
/// How many pictures the ball has for one turn.
const TURNS: usize = 24;

/// What a pointer is put together from.
enum Part {
    Shape(Vec<Point>),
    /// A line with round ends, and half its width.
    Line(Point, Point, f32),
    Ball(Point, f32),
}

impl Part {
    /// How far outside of it a place is, less than 0 inside.
    fn far(&self, p: Point) -> f32 {
        let to_line = |a: Point, b: Point| {
            let (d, q) = ((b.0 - a.0, b.1 - a.1), (p.0 - a.0, p.1 - a.1));
            let t = ((q.0 * d.0 + q.1 * d.1) / (d.0 * d.0 + d.1 * d.1).max(1e-6)).clamp(0.0, 1.0);
            (q.0 - d.0 * t).hypot(q.1 - d.1 * t)
        };
        match self {
            Part::Line(a, b, wide) => to_line(*a, *b) - wide,
            Part::Ball(c, r) => (p.0 - c.0).hypot(p.1 - c.1) - r,
            Part::Shape(corners) => {
                let sides = || corners.iter().zip(corners.iter().cycle().skip(1));
                let inside = sides().filter(|(a, b)| (a.1 > p.1) != (b.1 > p.1) && p.0 < (b.0 - a.0) * (p.1 - a.1) / (b.1 - a.1) + a.0).count() % 2 == 1;
                let edge = sides().map(|(a, b)| to_line(*a, *b)).fold(f32::MAX, f32::min);
                if inside { -edge } else { edge }
            }
        }
    }
}

/// Parts in one colour, made larger all around by `grow`.
struct Layer {
    parts: Vec<Part>,
    grow: f32,
    colour: Colour,
}

struct Pointer {
    /// The one of Windows that it takes the place of.
    of: SYSTEM_CURSOR_ID,
    /// The place in it that points.
    hot: Point,
    layers: Vec<Layer>,
    /// The middle and the size of the ball that turns, if it has one.
    ball: Option<(Point, f32)>,
}

const TIP: Point = (6.0, 4.0);

fn arrow() -> Vec<Part> {
    let corners = [(0.0, 0.0), (0.0, 17.6), (4.0, 13.9), (6.5, 19.9), (9.4, 18.7), (6.9, 12.8), (12.3, 12.5)];
    vec![Part::Shape(corners.map(|(x, y)| (TIP.0 + x, TIP.1 + y)).to_vec())]
}

/// Black with a white rim, as nearly all of them are.
fn rimmed(parts: fn() -> Vec<Part>, rim: f32) -> Vec<Layer> {
    vec![Layer { parts: parts(), grow: rim, colour: WHITE }, Layer { parts: parts(), grow: 0.0, colour: BLACK }]
}

/// An arrow with two heads, turned by this part of a whole turn.
fn double(turn: f32) -> Vec<Part> {
    let (sin, cos) = (turn * std::f32::consts::TAU).sin_cos();
    let at = |x: f32, y: f32| (16.0 + x * cos - y * sin, 16.0 + x * sin + y * cos);
    vec![Part::Shape(vec![at(-10.6, 0.0), at(-5.4, -4.7), at(-5.4, 4.7)]), Part::Shape(vec![at(10.6, 0.0), at(5.4, 4.7), at(5.4, -4.7)]), Part::Line(at(-6.0, 0.0), at(6.0, 0.0), 1.15)]
}

fn beam() -> Vec<Part> {
    let mut all = vec![Part::Line((16.0, 8.6), (16.0, 23.4), 0.62), Part::Line((14.2, 19.6), (17.8, 19.6), 0.5)];
    for (y, out) in [(8.6, -1.7), (23.4, 1.7)] {
        all.extend([-3.1, 3.1].map(|x| Part::Line((16.0, y), (16.0 + x, y + out), 0.62)));
    }
    all
}

fn hand() -> Vec<Part> {
    vec![
        Part::Line((13.0, 5.8), (13.0, 16.0), 1.95),
        Part::Line((16.7, 12.4), (16.7, 17.0), 1.85),
        Part::Line((20.2, 13.2), (20.2, 18.0), 1.8),
        Part::Line((23.4, 14.8), (23.4, 19.0), 1.6),
        Part::Line((8.3, 16.6), (12.6, 22.0), 1.95),
        Part::Shape(vec![(11.05, 14.5), (25.0, 16.0), (25.0, 20.6), (22.7, 26.0), (13.7, 26.0), (11.05, 21.5)]),
    ]
}

/// Something small beside the arrow, in the lower right corner.
fn beside(colour: Colour, sign: Vec<Part>) -> Vec<Layer> {
    let ball = || vec![Part::Ball((22.6, 23.0), 5.2)];
    let mut all = rimmed(arrow, 1.25);
    all.extend([Layer { parts: ball(), grow: 1.1, colour: WHITE }, Layer { parts: ball(), grow: 0.0, colour }, Layer { parts: sign, grow: 0.0, colour: WHITE }]);
    all
}

fn all() -> Vec<Pointer> {
    let middle = (16.0, 16.0);
    let two = |of, turn: f32| Pointer { of, hot: middle, layers: vec![Layer { parts: double(turn), grow: 1.2, colour: WHITE }, Layer { parts: double(turn), grow: 0.0, colour: BLACK }], ball: None };
    let every_way = || double(0.0).into_iter().chain(double(0.25)).collect();
    let cross = || vec![Part::Line((16.0, 6.5), (16.0, 25.5), 0.6), Part::Line((6.5, 16.0), (25.5, 16.0), 0.6)];
    let up = || vec![Part::Shape(vec![(16.0, 5.0), (21.4, 11.2), (10.6, 11.2)]), Part::Line((16.0, 10.5), (16.0, 24.5), 1.3)];
    // The gaps between the fingers.
    let gaps = vec![Part::Line((14.9, 13.6), (14.9, 17.4), 0.45), Part::Line((18.45, 14.4), (18.45, 17.8), 0.45), Part::Line((21.8, 15.6), (21.8, 18.4), 0.45)];
    let slash = vec![Part::Line((20.0, 20.4), (25.2, 25.6), 0.85)];
    let question = [(20.9, 21.4), (21.4, 20.2), (22.7, 19.8), (24.0, 20.3), (24.3, 21.5), (23.5, 22.5), (22.7, 23.1), (22.7, 24.0)];
    let question = question.windows(2).map(|p| Part::Line(p[0], p[1], 0.6)).chain([Part::Ball((22.7, 26.0), 0.75)]).collect();
    vec![
        Pointer { of: OCR_NORMAL, hot: TIP, layers: rimmed(arrow, 1.25), ball: None },
        Pointer { of: OCR_HAND, hot: (13.0, 3.9), layers: vec![Layer { parts: hand(), grow: 1.15, colour: BLACK }, Layer { parts: hand(), grow: 0.0, colour: WHITE }, Layer { parts: gaps, grow: 0.0, colour: BLACK }], ball: None },
        Pointer { of: OCR_IBEAM, hot: middle, layers: rimmed(beam, 0.95), ball: None },
        Pointer { of: OCR_CROSS, hot: middle, layers: rimmed(cross, 0.9), ball: None },
        Pointer { of: OCR_UP, hot: (16.0, 5.0), layers: rimmed(up, 1.2), ball: None },
        two(OCR_SIZEWE, 0.0),
        two(OCR_SIZENS, 0.25),
        two(OCR_SIZENWSE, 0.125),
        two(OCR_SIZENESW, 0.375),
        Pointer { of: OCR_SIZEALL, hot: middle, layers: rimmed(every_way, 1.2), ball: None },
        Pointer { of: OCR_NO, hot: TIP, layers: beside([0.86, 0.20, 0.18], slash), ball: None },
        Pointer { of: OCR_HELP, hot: TIP, layers: beside([0.10, 0.46, 0.95], question), ball: None },
        Pointer { of: OCR_WAIT, hot: middle, layers: vec![], ball: Some((middle, 9.6)) },
        Pointer { of: OCR_APPSTARTING, hot: TIP, layers: rimmed(arrow, 1.25), ball: Some(((22.6, 23.0), 5.6)) },
    ]
}

impl Pointer {
    /// Its picture with this many pixels along each side, premultiplied. `turn` is how far the ball has come, from 0 to 1.
    fn draw(&self, size: u32, turn: f32) -> Vec<u8> {
        let unit = SIDE / size as f32;
        let mut pixels = Vec::with_capacity((size * size * 4) as usize);
        let mut outer: Vec<&Part> = self.layers.first().map(|l| l.parts.iter().collect()).unwrap_or_default();
        let ball = self.ball.map(|(middle, r)| Part::Ball(middle, r));
        outer.extend(&ball);
        let rim = self.layers.first().map_or(0.0, |l| l.grow);
        for i in 0..size * size {
            let p = (((i % size) as f32 + 0.5) * unit, ((i / size) as f32 + 0.5) * unit);
            let far = |parts: &[Part], p: Point| parts.iter().map(|part| part.far(p)).fold(f32::MAX, f32::min);
            let (mut colour, mut alpha) = ([0.0f32; 3], 0.0f32);
            let mut over = |with: Colour, a: f32| {
                (0..3).for_each(|c| colour[c] = colour[c] * (1.0 - a) + with[c] * a);
                alpha += (1.0 - alpha) * a;
            };
            // A soft shadow right under it.
            let below = outer.iter().map(|part| part.far((p.0, p.1 - 0.9))).fold(f32::MAX, f32::min) - rim;
            over(BLACK, 0.30 * (1.0 - below / 2.2).clamp(0.0, 1.0).powi(2));
            for layer in &self.layers {
                over(layer.colour, (0.5 - (far(&layer.parts, p) - layer.grow) / unit).clamp(0.0, 1.0));
            }
            if let Some((middle, r)) = self.ball {
                let (x, y) = (p.0 - middle.0, p.1 - middle.1);
                let from = x.hypot(y);
                // The colours are drawn along when it turns, more the further out they are.
                let hue = (y.atan2(x) / std::f32::consts::TAU - turn + 0.10 * from / r + 2.0).fract();
                let light = 1.0 - 0.28 * (from / r).powi(3) + 0.10 * (-(y / r)).max(0.0);
                over(rainbow(hue).map(|c| (c * light).min(1.0)), (0.5 - (from - r) / unit).clamp(0.0, 1.0));
            }
            pixels.extend([colour[2], colour[1], colour[0], alpha].map(|c| (c * 255.0).round() as u8));
        }
        pixels
    }

    fn hot(&self, size: u32) -> (u32, u32) {
        let at = |n: f32| ((n / SIDE * size as f32) as u32).min(size - 1);
        (at(self.hot.0), at(self.hot.1))
    }

    fn load(&self, size: u32) -> Result<HCURSOR> {
        if self.ball.is_some() {
            let bytes = moving(self, size);
            return unsafe { CreateIconFromResourceEx(&bytes, false, 0x30000, size as i32, size as i32, LR_DEFAULTCOLOR) }.map(|icon| HCURSOR(icon.0));
        }
        let (pixels, hot) = (self.draw(size, 0.0), self.hot(size));
        unsafe {
            let about = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: size as i32, biHeight: -(size as i32), biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
            let mut bits = std::ptr::null_mut();
            let colour = CreateDIBSection(None, &about, DIB_RGB_COLORS, &mut bits, None, 0)?;
            // SAFETY: the bitmap has four bytes for each of its pixels, and so has the picture.
            std::ptr::copy_nonoverlapping(pixels.as_ptr(), bits as *mut u8, pixels.len());
            let mask = CreateBitmap(size as i32, size as i32, 1, 1, None);
            let icon = CreateIconIndirect(&ICONINFO { fIcon: false.into(), xHotspot: hot.0, yHotspot: hot.1, hbmMask: mask, hbmColor: colour });
            _ = (DeleteObject(colour.into()), DeleteObject(mask.into()));
            icon.map(|icon| HCURSOR(icon.0))
        }
    }
}

/// Red, orange, yellow, green, blue and purple, each flowing into the next.
fn rainbow(at: f32) -> Colour {
    const ALL: [Colour; 6] = [[0.98, 0.26, 0.24], [1.0, 0.58, 0.12], [0.99, 0.84, 0.16], [0.28, 0.80, 0.36], [0.16, 0.56, 0.98], [0.66, 0.34, 0.90]];
    let at = at * 6.0;
    let (from, to) = (ALL[at as usize % 6], ALL[(at as usize + 1) % 6]);
    let part = ((at.fract() - 0.25) * 2.0).clamp(0.0, 1.0);
    std::array::from_fn(|c| from[c] + (to[c] - from[c]) * part)
}

/// A pointer that moves, in the form that Windows has its files for them in.
fn moving(pointer: &Pointer, size: u32) -> Vec<u8> {
    let chunk = |name: &[u8; 4], inside: &[u8]| [&name[..], &(inside.len() as u32).to_le_bytes(), inside, &[0][..inside.len() % 2]].concat();
    let numbers = |all: &[u32]| all.iter().flat_map(|n| n.to_le_bytes()).collect::<Vec<u8>>();
    let hot = pointer.hot(size);
    let pictures: Vec<u8> = (0..TURNS).flat_map(|turn| {
        let pixels = pointer.draw(size, turn as f32 / TURNS as f32);
        // From the lowest row up, and then a mask of one bit for each pixel, with whole groups of four bytes in a row.
        let rows = pixels.chunks_exact(size as usize * 4).rev().flatten().copied();
        let mask = vec![0u8; ((size.div_ceil(32) * 4) * size) as usize];
        let mut picture = numbers(&[40, size, size * 2, 1 | 32 << 16, 0, 0, 0, 0, 0, 0]);
        picture.extend(rows);
        picture.extend(mask);
        let side = if size >= 256 { 0 } else { size as u8 };
        let mut file = vec![0, 0, 2, 0, 1, 0, side, side, 0, 0];
        file.extend([hot.0 as u16, hot.1 as u16].iter().flat_map(|n| n.to_le_bytes()));
        file.extend(numbers(&[picture.len() as u32, 22]));
        file.extend(picture);
        chunk(b"icon", &file)
    }).collect();
    // How many there are, how many are shown in a turn, and how long each stays in sixtieths of a second.
    let about = numbers(&[36, TURNS as u32, TURNS as u32, 0, 0, 0, 0, 3, 1]);
    let inside = [b"ACON".to_vec(), chunk(b"anih", &about), chunk(b"LIST", &[b"fram".to_vec(), pictures].concat())].concat();
    chunk(b"RIFF", &inside)
}

/// How large the user wants the pointer, on a screen with this scale.
fn size(scale: f32) -> u32 {
    let (mut base, mut long) = (32u32, 4u32);
    _ = unsafe { RegGetValueW(HKEY_CURRENT_USER, w!(r"Control Panel\Cursors"), w!("CursorBaseSize"), RRF_RT_REG_DWORD, None, Some(&mut base as *mut _ as _), Some(&mut long)) };
    ((base.clamp(32, 256) as f32 * scale).round() as u32).clamp(32, 384)
}

/// One change at a time, and only the one that was asked for last.
static TURN: Mutex<()> = Mutex::new(());
static LAST: AtomicU32 = AtomicU32::new(0);

/// Written before Windows gets these pointers, so that only what was changed is given back, also by the guard after a crash.
fn mark() -> PathBuf {
    crate::data_folder().join("pointers-worn")
}

fn owed(mark: &Path, reload: impl FnOnce()) {
    if mark.exists() {
        reload();
        _ = std::fs::remove_file(mark);
    }
}

fn reload() {
    _ = unsafe { SystemParametersInfoW(SPI_SETCURSORS, 0, None, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)) };
}

/// Gives Windows these pointers, or lets it have its own back. Also once more when Windows has read its own again by itself.
pub fn wear(on: bool, scale: f32) {
    if cfg!(test) {
        return; // a test must never change what the user points with
    }
    let asked = LAST.fetch_add(1, Ordering::SeqCst) + 1;
    std::thread::spawn(move || {
        let _turn = TURN.lock().unwrap();
        if LAST.load(Ordering::SeqCst) != asked {
            return; // something else has been chosen since
        }
        if !on {
            return owed(&mark(), reload);
        }
        if std::fs::write(mark(), "").is_err() {
            return; // or they could not be given back after a crash
        }
        let size = size(scale);
        for pointer in all() {
            // Windows takes it over, and there is nothing to throw away afterwards.
            if let Ok(cursor) = pointer.load(size) {
                _ = unsafe { SetSystemCursor(cursor, pointer.of) };
            }
        }
    });
}

/// Windows reads the pointers that the user has chosen there again, if Glimt has changed them. What is still on its way is called off.
pub fn give_back() {
    if !cfg!(test) {
        LAST.fetch_add(1, Ordering::SeqCst);
        let _turn = TURN.lock();
        owed(&mark(), reload);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_pointers_that_were_changed_are_given_back() {
        let mark = std::env::temp_dir().join(format!("glimt-test-pointers-{}", std::process::id()));
        let mut given = 0;
        owed(&mark, || given += 1);
        std::fs::write(&mark, "").unwrap();
        owed(&mark, || given += 1);
        owed(&mark, || given += 1);
        assert!(given == 1 && !mark.exists());
    }

    #[test]
    fn every_pointer_can_be_used_by_windows() {
        let all = all();
        for size in [32, 40, 48, 64, 96] {
            for pointer in &all {
                let picture = pointer.draw(size, 0.3);
                assert!(picture.chunks_exact(4).all(|p| p[..3].iter().all(|c| *c <= p[3])), "no colour is stronger than it is covered");
                let seen = picture.chunks_exact(4).filter(|p| p[3] > 200).count();
                assert!(seen > 30, "{:?} is hardly there", pointer.of);
                // Nothing of it is cut off at the edges.
                let edge = (0..size).flat_map(|n| [n, (size - 1) * size + n, n * size, n * size + size - 1]).map(|i| picture[i as usize * 4 + 3]).max().unwrap();
                assert!(edge < 40, "{:?} reaches the edge at {size}: {edge}", pointer.of);
                let cursor = pointer.load(size).unwrap();
                let mut about = ICONINFO::default();
                unsafe { GetIconInfo(HICON(cursor.0), &mut about).unwrap() };
                assert_eq!((about.fIcon.as_bool(), (about.xHotspot, about.yHotspot)), (false, pointer.hot(size)));
                _ = unsafe { (DeleteObject(about.hbmColor.into()), DeleteObject(about.hbmMask.into())) };
                _ = unsafe { DestroyCursor(cursor) };
            }
        }
        // The very tip of the arrow and of the finger are where they point.
        for i in [0, 1] {
            let (picture, hot) = (all[i].draw(64, 0.0), all[i].hot(64));
            assert!(picture[((hot.1 + 1) * 64 + hot.0) as usize * 4 + 3] > 150);
        }
    }

    /// Windows really takes them, and has its own back afterwards. Changes the pointer for a moment.
    #[test]
    #[ignore]
    fn windows_wears_them_and_gets_its_own_back() {
        let of = |id: SYSTEM_CURSOR_ID| unsafe {
            let mut about = ICONINFO::default();
            GetIconInfo(HICON(LoadCursorW(None, windows::core::PCWSTR(id.0 as usize as _)).unwrap().0), &mut about).unwrap();
            _ = (DeleteObject(about.hbmColor.into()), DeleteObject(about.hbmMask.into()));
            (about.xHotspot, about.yHotspot)
        };
        let size = size(1.25);
        let all = all();
        let before: Vec<_> = all.iter().map(|p| of(p.of)).collect();
        let set: Vec<bool> = all.iter().map(|p| p.load(size).and_then(|c| unsafe { SetSystemCursor(c, p.of) }).is_ok()).collect();
        std::thread::sleep(std::time::Duration::from_millis(400));
        let during: Vec<_> = all.iter().map(|p| of(p.of)).collect();
        _ = unsafe { SystemParametersInfoW(SPI_SETCURSORS, 0, None, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)) };
        std::thread::sleep(std::time::Duration::from_millis(200));
        let after: Vec<_> = all.iter().map(|p| of(p.of)).collect();
        println!("size {size}, before {before:?}, during {during:?}, after {after:?}");
        assert!(set.iter().all(|s| *s) && during != before);
        assert_eq!(before, after);
    }

    /// All of them beside each other, on white, grey and black.
    #[test]
    fn a_picture_of_the_pointers() {
        const BIG: u32 = 96;
        let all = all();
        let (wide, high) = (BIG * all.len() as u32, BIG * 3);
        let mut sheet = vec![255u8; (wide * high * 4) as usize];
        for (row, back) in [255.0f32, 128.0, 20.0].into_iter().enumerate() {
            for (n, pointer) in all.iter().enumerate() {
                for (i, p) in pointer.draw(BIG, 0.0).chunks_exact(4).enumerate() {
                    let at = ((row as u32 * BIG + i as u32 / BIG) * wide + n as u32 * BIG + i as u32 % BIG) as usize * 4;
                    (0..3).for_each(|c| sheet[at + c] = (p[c] as f32 + back * (1.0 - p[3] as f32 / 255.0)) as u8);
                }
            }
        }
        _ = unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED) };
        let g = crate::draw::Gfx::new().unwrap();
        crate::draw::save_png(&g.images, "glimt-mac-pekare.png", wide, high, &sheet).unwrap();
    }
}
