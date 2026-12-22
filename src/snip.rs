//! Glimt's own snip: the screen stands still, a frame is pulled, and the piece is copied, saved, put on top, read as text or drawn on. The picture of
//! the screen is only in memory, and only while the snip is open. The snip has window procedures of its own on Glimt's thread.

use std::cell::RefCell;
use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::Ordering;
use std::time::Duration;

use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Graphics::Imaging::{CLSID_WICImagingFactory, IWICImagingFactory};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree};
use windows::Win32::System::SystemInformation::{GetLocalTime, GetTickCount};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::System::SystemServices::MK_SHIFT;
use windows::Win32::UI::Shell::{FOLDERID_Screenshots, KF_FLAG_CREATE, SHGetKnownFolderPath};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, w};

use crate::draw::{Align, Color, Gfx, Picture, Rect, bright, contains, rect, tone, white};
use crate::lang::t;
use crate::view::{SIDE, TOP};
use crate::{ocr, pin, shell, sys, wallpaper};

/// The window of the bar and how high its sheet is, in units.
pub const BAR: (f32, f32) = (652.0, 126.0);
pub const SHEET: f32 = 90.0;
/// A still pin keeps at most so many points on its longer side.
const MOST_PINNED: i32 = 1920;
const PULL: f32 = 4.0; // units: less than this is a click
const PEN: Color = Color { r: 0.90, g: 0.16, b: 0.22, a: 1.0 };
const PEN_WIDE: f32 = 4.0;
const DIB: u32 = 8; // CF_DIB
/// The magnifier, in units, and so many points of the screen across.
const GLASS: (f32, f32) = (126.0, 166.0);
const CELLS: usize = 11;
/// The plates of the label and the magnifier are dark, whatever the style: they lie on any picture.
const PLATE: Color = Color { r: 0.05, g: 0.055, b: 0.07, a: 0.88 };

/// What is done with the piece that is taken. The one that is lit in the bar.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tool {
    Copy,
    Save,
    Pin,
    Text,
    Colour,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tile {
    Tool(Tool),
    Pen,
    All,
    Undo,
    Done,
    Close,
}

/// What the bar shows.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Bar {
    pub lit: Tool,
    /// Draw on the piece before it is taken.
    pub pen: bool,
    /// The piece is taken and is being drawn on.
    pub drawing: bool,
    pub strokes: usize,
    /// Print Screen is Glimt's.
    pub key: bool,
    pub pointed: Option<Tile>,
}

/// What the island says when the piece has been taken.
pub enum Done {
    Copied(bool, i32, i32),
    Saved(Option<PathBuf>),
    /// The words that were read, none when there were none. An error when Windows has no reader for the language.
    Text(Result<Option<String>, ()>),
    Colour(Option<String>),
}

pub static DONE: Mutex<Option<Done>> = Mutex::new(None);

/// What is to be done with what was taken, away from the thread that draws.
enum Job {
    /// The block for the clipboard, and the size of the picture.
    Copy(isize, i32, i32),
    /// Size and BGRA rows from the top.
    Save(u32, u32, Vec<u8>),
    Text(u32, u32, Vec<u8>),
    Colour(String),
}

/// A window as it lay when the screen was taken, in the places of the picture.
#[derive(Clone, Copy)]
struct Layer {
    place: RECT,
    /// One of Glimt's own surfaces: nothing is framed there.
    own: bool,
    /// Its program wants its picture black.
    hidden: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum Stage {
    Pointing,
    /// The left button is down, from this place. `pulled` once it has gone far enough to be a frame.
    Pulling { from: (i32, i32), pulled: bool },
    /// The piece waits for the pen. `down` while a stroke is pulled.
    Drawing { piece: RECT, down: bool },
}

// ---------- the sums ----------

/// The frame between two points of the picture, both inside it.
fn frame(a: (i32, i32), b: (i32, i32), (wide, high): (i32, i32)) -> RECT {
    let x = |v: i32| v.clamp(0, wide - 1);
    let y = |v: i32| v.clamp(0, high - 1);
    RECT { left: x(a.0.min(b.0)), top: y(a.1.min(b.1)), right: x(a.0.max(b.0)) + 1, bottom: y(a.1.max(b.1)) + 1 }
}

fn inside(r: &RECT, (x, y): (i32, i32)) -> bool {
    x >= r.left && x < r.right && y >= r.top && y < r.bottom
}

fn common(a: RECT, b: RECT) -> Option<RECT> {
    let r = RECT { left: a.left.max(b.left), top: a.top.max(b.top), right: a.right.min(b.right), bottom: a.bottom.min(b.bottom) };
    (r.left < r.right && r.top < r.bottom).then_some(r)
}

/// The four bands of `all` around `hole`, without those that are empty.
fn around(all: RECT, hole: Option<RECT>) -> Vec<RECT> {
    let Some(h) = hole.and_then(|h| common(all, h)) else { return vec![all] };
    [
        RECT { bottom: h.top, ..all },
        RECT { top: h.bottom, ..all },
        RECT { top: h.top, bottom: h.bottom, right: h.left, left: all.left },
        RECT { top: h.top, bottom: h.bottom, left: h.right, right: all.right },
    ]
    .into_iter()
    .filter(|r| r.left < r.right && r.top < r.bottom)
    .collect()
}

/// What has to be painted again when the bright piece goes from `old` to `new`.
fn changed(old: Option<RECT>, new: Option<RECT>) -> Vec<RECT> {
    match (old, new) {
        (None, None) => vec![],
        (Some(a), Some(b)) if a == b => vec![],
        (Some(a), Some(b)) => around(RECT { left: a.left.min(b.left), top: a.top.min(b.top), right: a.right.max(b.right), bottom: a.bottom.max(b.bottom) }, common(a, b)),
        (Some(a), None) | (None, Some(a)) => vec![a],
    }
}

/// Pieces that lie mostly on each other become one, so that what lies there is painted once.
fn merged(pieces: Vec<RECT>) -> Vec<RECT> {
    let size = |r: RECT| (r.right - r.left) as i64 * (r.bottom - r.top) as i64;
    let mut out: Vec<RECT> = vec![];
    for mut piece in pieces {
        while let Some((i, both)) = out.iter().enumerate().find_map(|(i, &o)| {
            let both = RECT { left: o.left.min(piece.left), top: o.top.min(piece.top), right: o.right.max(piece.right), bottom: o.bottom.max(piece.bottom) };
            (size(both) <= size(o) + size(piece)).then_some((i, both))
        }) {
            out.swap_remove(i);
            piece = both;
        }
        out.push(piece);
    }
    out
}

/// The window at a point: the topmost. None over the desktop and over Glimt's own parts.
fn pick(layers: &[Layer], at: (i32, i32)) -> Option<usize> {
    layers.iter().position(|l| inside(&l.place, at)).filter(|&i| !layers[i].own)
}

/// Whether some of a window that is black in the picture is seen in this piece, and not only covered by others.
fn black_in(layers: &[Layer], piece: RECT) -> bool {
    layers.iter().enumerate().filter(|(_, layer)| layer.hidden).any(|(i, layer)| {
        let part: Vec<RECT> = common(layer.place, piece).into_iter().collect();
        !layers[..i].iter().fold(part, |left, above| left.into_iter().flat_map(|r| around(r, Some(above.place))).collect()).is_empty()
    })
}

/// The piece as the clipboard wants it: a header, then the rows from the bottom up.
fn dib(out: &mut [u8], pixels: &[u8], wide: i32, piece: RECT) {
    let (w, h) = (piece.right - piece.left, piece.bottom - piece.top);
    let header = BITMAPINFOHEADER { biSize: 40, biWidth: w, biHeight: h, biPlanes: 1, biBitCount: 32, ..Default::default() };
    // SAFETY: the header is 40 plain bytes.
    out[..40].copy_from_slice(unsafe { std::slice::from_raw_parts(&header as *const _ as *const u8, 40) });
    let row = w as usize * 4;
    for (y, to) in out[40..].chunks_exact_mut(row).take(h as usize).enumerate() {
        let from = ((piece.bottom - 1 - y as i32) * wide + piece.left) as usize * 4;
        to.copy_from_slice(&pixels[from..from + row]);
    }
}

/// Where the label of a piece stands: above its top left corner, else inside it, else above or below what it must avoid.
fn label_place(piece: RECT, (wide, high): (i32, i32), screen: RECT, gap: i32, avoid: &[RECT]) -> RECT {
    let along = |x: i32| x.min(screen.right - wide).max(screen.left);
    let at = |x: i32, y: i32| RECT { left: along(x), top: y, right: along(x) + wide, bottom: y + high };
    let past = avoid.iter().flat_map(|a| [a.top - gap - high, a.bottom + gap]).map(|y| at(piece.left, y));
    let places: Vec<RECT> = [at(piece.left, piece.top - gap - high), at(piece.left + gap, piece.top + gap)].into_iter().chain(past).collect();
    let fits = |r: &RECT| r.top >= screen.top && r.bottom <= screen.bottom && avoid.iter().all(|a| common(*a, *r).is_none());
    places.iter().copied().find(fits).unwrap_or(places[1])
}

/// Where the magnifier stands: below and right of the pointer, else on another side of it, inside the screen and clear of the rest.
fn glass_place(at: (i32, i32), (wide, high): (i32, i32), screen: RECT, gap: i32, avoid: &[RECT]) -> RECT {
    let (right, left, below, above) = (at.0 + gap, at.0 - gap - wide, at.1 + gap, at.1 - gap - high);
    // The four sides of the pointer, then past whatever is in the way.
    let past = avoid.iter().flat_map(|a| [a.bottom + gap / 3, a.top - gap / 3 - high]);
    let places: Vec<RECT> = [(right, below), (left, below), (right, above), (left, above)].into_iter().chain(past.flat_map(|y| [(right, y), (left, y)]))
        .map(|(x, y)| RECT { left: x, top: y, right: x + wide, bottom: y + high })
        .collect();
    let on_screen = |r: &RECT| r.left >= screen.left && r.right <= screen.right && r.top >= screen.top && r.bottom <= screen.bottom;
    let free = |r: &RECT| on_screen(r) && avoid.iter().all(|a| common(*a, *r).is_none());
    places.iter().copied().find(free).or_else(|| places.iter().copied().find(on_screen)).unwrap_or(places[0])
}

/// The colour of a point as 0xRRGGBB, black outside the picture.
fn colour(pixels: &[u8], (wide, high): (i32, i32), (x, y): (i32, i32)) -> u32 {
    if x < 0 || y < 0 || x >= wide || y >= high {
        return 0;
    }
    let i = (y * wide + x) as usize * 4;
    u32::from_le_bytes([pixels[i], pixels[i + 1], pixels[i + 2], 0])
}

fn hex(colour: u32) -> String {
    format!("#{colour:06X}")
}

fn shade(colour: u32) -> Color {
    let part = |by: u32| (colour >> by & 255) as f32 / 255.0;
    Color { r: part(16), g: part(8), b: part(0), a: 1.0 }
}

/// The window of the bar on a screen, and its scale: at the foot of the screen, or at its top when `piece` is close to that place.
fn bar_place(screen: RECT, scale: f32, piece: Option<RECT>) -> (RECT, f32) {
    let scale = scale.min((screen.right - screen.left) as f32 / BAR.0);
    let part = |units: f32| (units * scale).round() as i32;
    let (wide, high) = (part(BAR.0), part(BAR.1));
    let left = (screen.left + screen.right - wide) / 2;
    let mut window = RECT { left, top: screen.bottom - high, right: left + wide, bottom: screen.bottom };
    let near = part(12.0);
    let sheet = sheet_of(window, scale);
    let grown = RECT { left: sheet.left - near, top: sheet.top - near, right: sheet.right + near, bottom: sheet.bottom + near };
    if piece.is_some_and(|p| common(p, grown).is_some()) {
        window.top = screen.top + near;
        window.bottom = window.top + high;
    }
    (window, scale)
}

/// The sheet of the bar in its window: what is seen of it.
fn sheet_of(window: RECT, scale: f32) -> RECT {
    let part = |units: f32| (units * scale).round() as i32;
    let top = window.top + part(TOP);
    RECT { left: window.left + part(SIDE), top, right: window.right - part(SIDE), bottom: top + part(SHEET) }
}

/// The name of the picture in `folder`: the time it was taken, and a number when that name is used already.
fn file_name(folder: &Path, stamp: &str, taken: impl Fn(&Path) -> bool) -> PathBuf {
    let name = t("Skärmklipp");
    (1..).map(|n| folder.join(if n == 1 { format!("{name} {stamp}.png") } else { format!("{name} {stamp} ({n}).png") })).find(|file| !taken(file)).unwrap()
}

/// Writes under a name of its own first, so that a file that is cut off never passes for a picture.
fn save(images: &IWICImagingFactory, folder: &Path, stamp: &str, wide: u32, high: u32, pixels: &[u8]) -> Option<PathBuf> {
    let file = file_name(folder, stamp, Path::exists);
    let part = file.with_extension("tmp");
    let done = crate::draw::save_png(images, part.to_str()?, wide, high, pixels).is_ok() && std::fs::rename(&part, &file).is_ok();
    if !done {
        _ = std::fs::remove_file(&part);
    }
    done.then_some(file)
}

/// Where Win+Print Screen puts its pictures too.
fn screenshots() -> Option<PathBuf> {
    unsafe {
        let found = SHGetKnownFolderPath(&FOLDERID_Screenshots, KF_FLAG_CREATE, None).ok()?;
        let path = found.to_string().ok().map(PathBuf::from);
        CoTaskMemFree(Some(found.0 as *const c_void));
        path
    }
}

/// Where a stroke through these points paints.
fn stroke_area(points: &[(i32, i32)], wide: f32) -> Option<RECT> {
    let reach = wide.ceil() as i32;
    let first = *points.first()?;
    let r = points.iter().fold(RECT { left: first.0, top: first.1, right: first.0, bottom: first.1 }, |r, &(x, y)| RECT { left: r.left.min(x), top: r.top.min(y), right: r.right.max(x), bottom: r.bottom.max(y) });
    Some(RECT { left: r.left - reach, top: r.top - reach, right: r.right + reach, bottom: r.bottom + reach })
}

/// The stroke with the pointer now at `to`, which is kept inside the piece. A straight one has only its two ends.
fn drawn(stroke: &mut Vec<(i32, i32)>, to: (i32, i32), piece: RECT, straight: bool) {
    let to = (to.0.clamp(piece.left, piece.right - 1), to.1.clamp(piece.top, piece.bottom - 1));
    let Some(&last) = stroke.last() else { return };
    if straight {
        stroke.truncate(1);
        stroke.push(to);
    } else if (to.0 - last.0).abs().max((to.1 - last.1).abs()) >= 2 {
        stroke.push(to);
    }
}

// ---------- the picture ----------

/// A bitmap of BGRA rows from the top, with a DC to paint on it.
struct Dib {
    dc: HDC,
    bitmap: HBITMAP,
    old: HGDIOBJ,
    bits: *mut u8,
    wide: i32,
    high: i32,
}

impl Dib {
    fn new(wide: i32, high: i32) -> Option<Dib> {
        unsafe {
            let dc = CreateCompatibleDC(None);
            let mut bits: *mut c_void = std::ptr::null_mut();
            let Ok(bitmap) = CreateDIBSection(Some(dc), &sys::top_down_bitmap(wide, high), DIB_RGB_COLORS, &mut bits, None, 0) else {
                _ = DeleteDC(dc);
                return None;
            };
            let old = SelectObject(dc, bitmap.into());
            Some(Dib { dc, bitmap, old, bits: bits as *mut u8, wide, high })
        }
    }

    fn pixels(&self) -> &[u8] {
        // SAFETY: the bitmap is wide * high * 4 bytes and lives as long as this.
        unsafe { std::slice::from_raw_parts(self.bits, self.wide as usize * self.high as usize * 4) }
    }

    fn pixels_mut(&mut self) -> &mut [u8] {
        // SAFETY: as above, and nothing else holds them while this borrow does.
        unsafe { std::slice::from_raw_parts_mut(self.bits, self.wide as usize * self.high as usize * 4) }
    }
}

impl Drop for Dib {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            _ = DeleteObject(self.bitmap.into());
            _ = DeleteDC(self.dc);
        }
    }
}

/// The screen in `area`, all of its alpha filled, since GDI leaves that undefined.
// shortcut: on a screen in HDR the picture can get too bright, take it in 16 bits with Windows.Graphics.Capture when somebody asks
fn take_screen(area: RECT) -> Option<Dib> {
    let mut shot = Dib::new(area.right - area.left, area.bottom - area.top)?;
    unsafe {
        let screen = GetDC(None);
        let taken = BitBlt(shot.dc, 0, 0, shot.wide, shot.high, Some(screen), area.left, area.top, SRCCOPY | CAPTUREBLT);
        ReleaseDC(None, screen);
        taken.ok()?;
        _ = GdiFlush();
    }
    shot.pixels_mut().chunks_exact_mut(4).for_each(|p| p[3] = 255);
    Some(shot)
}

/// Every window that can be seen, from the top of the pile to the desktop.
fn layers(origin: (i32, i32)) -> Vec<Layer> {
    unsafe extern "system" fn each(window: HWND, out: LPARAM) -> BOOL {
        let out = unsafe { &mut *(out.0 as *mut Vec<Layer>) };
        unsafe {
            if !IsWindowVisible(window).as_bool() || IsIconic(window).as_bool() {
                return true.into();
            }
            if wallpaper::is_desktop(window) {
                return false.into();
            }
            let (mut cloaked, mut affinity, mut r) = (0u32, 0u32, RECT::default());
            _ = DwmGetWindowAttribute(window, DWMWA_CLOAKED, &mut cloaked as *mut _ as _, 4);
            _ = GetWindowDisplayAffinity(window, &mut affinity);
            // 0x11 is left out of pictures altogether, so what lies behind it is what shows.
            if cloaked != 0 || affinity == 0x11 || GetWindowLongPtrW(window, GWL_EXSTYLE) as u32 & WS_EX_TRANSPARENT.0 != 0 {
                return true.into();
            }
            if DwmGetWindowAttribute(window, DWMWA_EXTENDED_FRAME_BOUNDS, &mut r as *mut _ as _, size_of::<RECT>() as u32).is_err() || r.right <= r.left || r.bottom <= r.top {
                return true.into();
            }
            let mut name = [0u16; 16];
            let length = GetClassNameW(window, &mut name) as usize;
            out.push(Layer { place: r, own: String::from_utf16_lossy(&name[..length]) == "Glimt", hidden: affinity == 1 });
        }
        true.into()
    }
    let mut found: Vec<Layer> = vec![];
    _ = unsafe { EnumWindows(Some(each), LPARAM(&mut found as *mut _ as isize)) };
    for layer in &mut found {
        _ = unsafe { OffsetRect(&mut layer.place, -origin.0, -origin.1) };
    }
    found
}

/// Where each screen lies in the picture, and its scale.
fn screens(origin: (i32, i32)) -> Vec<(RECT, f32)> {
    unsafe extern "system" fn each(monitor: HMONITOR, _: HDC, r: *mut RECT, out: LPARAM) -> BOOL {
        let out = unsafe { &mut *(out.0 as *mut Vec<(RECT, f32)>) };
        let (mut dpi, mut down) = (96, 96);
        unsafe { _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut down) };
        out.push((unsafe { *r }, dpi as f32 / 96.0));
        true.into()
    }
    let mut found: Vec<(RECT, f32)> = vec![];
    _ = unsafe { EnumDisplayMonitors(None, None, Some(each), LPARAM(&mut found as *mut _ as isize)) };
    for screen in &mut found {
        _ = unsafe { OffsetRect(&mut screen.0, -origin.0, -origin.1) };
    }
    found
}

/// What lies over the picture just now. Reckoned once for each painting, as measuring a text takes time.
struct Things {
    frame: Option<RECT>,
    label: Option<(String, RECT)>,
    glass: Option<RECT>,
}

/// The picture, its two copies and what was where when it was taken. No windows, so that a test can paint a made-up one.
struct Shot {
    /// Never painted on.
    still: Dib,
    /// What the overlay shows.
    shown: Dib,
    screens: Vec<(RECT, f32)>,
    layers: Vec<Layer>,
    tool: Tool,
    pen: bool,
    strokes: Vec<Vec<(i32, i32)>>,
    /// The tile of the bar under the pointer.
    pointed: Option<Tile>,
    /// How round the corners of the two plates are.
    round: f32,
    stage: Stage,
    /// The pointer, in the places of the picture.
    at: (i32, i32),
}

impl Shot {
    fn new(still: Dib, screens: Vec<(RECT, f32)>, layers: Vec<Layer>, tool: Tool, at: (i32, i32)) -> Option<Shot> {
        let shown = Dib::new(still.wide, still.high)?;
        Some(Shot { still, shown, screens, layers, tool, pen: false, strokes: vec![], pointed: None, round: 7.0, stage: Stage::Pointing, at })
    }

    fn all(&self) -> RECT {
        RECT { left: 0, top: 0, right: self.still.wide, bottom: self.still.high }
    }

    /// The screen under a point, with its scale.
    fn screen(&self, at: (i32, i32)) -> (RECT, f32) {
        self.screens.iter().find(|s| inside(&s.0, at)).or(self.screens.first()).copied().unwrap_or((self.all(), 1.0))
    }

    fn scale(&self, at: (i32, i32)) -> f32 {
        self.screen(at).1
    }

    /// The size of the framed piece and where that stands.
    fn label(&self, g: &Gfx) -> Option<(String, RECT)> {
        let (piece, protected) = self.outlined()?;
        let (screen, scale) = self.screen((piece.left, piece.top));
        let mut text = format!("{} × {}", piece.right - piece.left, piece.bottom - piece.top);
        if protected {
            text = format!("{text} · {}", t("Skyddat fönster"));
        }
        let size = ((g.width(&text, 12.0 * scale, 600) + 18.0 * scale).ceil() as i32, (24.0 * scale).round() as i32);
        let avoid: Vec<RECT> = self.bar_sheet().into_iter().collect();
        Some((text, label_place(piece, size, screen, (6.0 * scale).round() as i32, &avoid)))
    }

    /// Where the magnifier stands.
    fn glass(&self, label: Option<RECT>) -> Option<RECT> {
        if self.over_bar() || matches!(self.stage, Stage::Drawing { .. }) {
            return None;
        }
        let (screen, scale) = self.screen(self.at);
        let size = ((GLASS.0 * scale).round() as i32, (GLASS.1 * scale).round() as i32);
        let avoid: Vec<RECT> = label.into_iter().chain(self.bar_sheet()).collect();
        Some(glass_place(self.at, size, screen, (18.0 * scale).round() as i32, &avoid))
    }

    /// The bar lies at the foot of the screen of the pointer, and is away while a frame is pulled.
    fn bar_window(&self) -> Option<(RECT, f32)> {
        let (screen, scale) = self.screen(self.at);
        let piece = if let Stage::Drawing { piece, .. } = self.stage { Some(piece) } else { None };
        (!matches!(self.stage, Stage::Pulling { pulled: true, .. })).then(|| bar_place(screen, scale, piece))
    }

    fn bar_sheet(&self) -> Option<RECT> {
        self.bar_window().map(|(window, scale)| sheet_of(window, scale))
    }

    fn over_bar(&self) -> bool {
        self.bar_sheet().is_some_and(|sheet| inside(&sheet, self.at))
    }

    fn bar(&self) -> Bar {
        Bar { lit: self.tool, pen: self.pen, drawing: matches!(self.stage, Stage::Drawing { .. }), strokes: self.strokes.len(), key: shell::SNIP_TO.load(Ordering::Relaxed) != 0 && !crate::switch::FULL.load(Ordering::Relaxed), pointed: self.pointed }
    }

    fn bright(&self) -> Option<RECT> {
        // With Colour there is no frame: a click takes the colour under the pointer.
        if self.tool == Tool::Colour {
            return None;
        }
        match self.stage {
            Stage::Pulling { from, pulled: true } => Some(frame(from, self.at, (self.still.wide, self.still.high))),
            Stage::Drawing { piece, .. } => Some(piece),
            _ => None,
        }
    }

    /// What has a frame: the pulled piece, or the window under the pointer.
    fn outlined(&self) -> Option<(RECT, bool)> {
        if self.tool == Tool::Colour {
            return None;
        }
        self.bright().map(|r| (r, black_in(&self.layers, r))).or_else(|| {
            if self.over_bar() && self.stage == Stage::Pointing {
                return None;
            }
            let layer = self.layers[pick(&self.layers, self.at)?];
            Some((common(layer.place, self.all())?, layer.hidden))
        })
    }

    /// The four sides of the frame, as thin bands just inside the piece.
    fn edges(&self) -> Vec<RECT> {
        let Some((r, _)) = self.outlined() else { return vec![] };
        let wide = (3.0 * self.scale((r.left, r.top))).round() as i32;
        around(r, Some(RECT { left: r.left + wide, top: r.top + wide, right: r.right - wide, bottom: r.bottom - wide }))
    }

    fn things(&self, g: &Gfx) -> Things {
        let label = self.label(g);
        let glass = self.glass(label.as_ref().map(|l| l.1));
        Things { frame: self.outlined().map(|o| o.0), label, glass }
    }

    /// Where everything that is painted over the picture lies, but for the strokes.
    fn elements(&self, things: &Things) -> Vec<RECT> {
        self.edges().into_iter().chain(things.label.as_ref().map(|l| l.1)).chain(things.glass).collect()
    }

    fn pen_wide(&self) -> f32 {
        let Stage::Drawing { piece, .. } = self.stage else { return 0.0 };
        PEN_WIDE * self.scale((piece.left, piece.top))
    }

    /// Where the strokes paint.
    fn stroked(&self) -> impl Iterator<Item = RECT> {
        self.strokes.iter().filter_map(|stroke| stroke_area(stroke, self.pen_wide()))
    }

    /// The strokes, in the places of the picture. They never leave the piece.
    fn draw_strokes(&self, g: &Gfx) {
        let Stage::Drawing { piece, .. } = self.stage else { return };
        g.clipped(rect(piece.left as f32, piece.top as f32, (piece.right - piece.left) as f32, (piece.bottom - piece.top) as f32), || {
            for stroke in &self.strokes {
                let points: Vec<(f32, f32)> = stroke.iter().map(|&(x, y)| (x as f32 + 0.5, y as f32 + 0.5)).collect();
                g.line(&points, PEN, self.pen_wide());
            }
        });
    }

    /// The overlay things, painted into the piece `r` of `shown`.
    fn overlay(&self, g: &Gfx, things: &Things, r: RECT) {
        g.smaller(-r.left as f32, -r.top as f32, 1.0, || {
            let area = |p: RECT| rect(p.left as f32, p.top as f32, (p.right - p.left) as f32, (p.bottom - p.top) as f32);
            self.draw_strokes(g);
            let here = |p: RECT| common(p, r).is_some();
            if let Some(piece) = things.frame.filter(|&p| here(p)) {
                let line = self.scale((piece.left, piece.top)).round().max(1.0);
                let ring = |from: f32, wide: f32, color: Color| {
                    let (l, t, right, b) = (piece.left as f32 + from, piece.top as f32 + from, piece.right as f32 - from, piece.bottom as f32 - from);
                    for side in [(l, t, right, t + wide), (l, b - wide, right, b), (l, t + wide, l + wide, b - wide), (right - wide, t + wide, right, b - wide)] {
                        g.fill(rect(side.0, side.1, side.2 - side.0, side.3 - side.1), 0.0, color);
                    }
                };
                ring(0.0, line, Color { r: 0.0, g: 0.0, b: 0.0, a: 0.5 });
                ring(line, 2.0 * line, tone(g.light, 1.0));
            }
            let plate = |p: RECT, scale: f32| {
                g.fill(area(p), self.round * scale, PLATE);
                let inner = rect(p.left as f32 + 0.5, p.top as f32 + 0.5, (p.right - p.left) as f32 - 1.0, (p.bottom - p.top) as f32 - 1.0);
                g.outline(inner, self.round * scale, white(0.10), scale);
            };
            if let Some((text, place)) = things.label.as_ref().filter(|l| here(l.1)).map(|l| (&l.0, l.1)) {
                let scale = self.scale((place.left, place.top));
                plate(place, scale);
                g.text(text, area(place), 12.0 * scale, 600, Align::Center, bright(0.97));
            }
            if let Some(place) = things.glass.filter(|&p| here(p)) {
                let (screen, scale) = self.screen(self.at);
                plate(place, scale);
                let part = |x: f32, y: f32, w: f32, h: f32| rect(place.left as f32 + x * scale, place.top as f32 + y * scale, w * scale, h * scale);
                let size = (self.still.wide, self.still.high);
                // Squares and not a picture made larger, which would blur.
                let half = CELLS as i32 / 2;
                for (row, column) in (0..CELLS).flat_map(|row| (0..CELLS).map(move |column| (row, column))) {
                    let at = (self.at.0 + column as i32 - half, self.at.1 + row as i32 - half);
                    g.fill(part(8.0 + 10.0 * column as f32, 8.0 + 10.0 * row as f32, 10.0, 10.0), 0.0, shade(colour(self.still.pixels(), size, at)));
                }
                let middle = 8.0 + 10.0 * half as f32;
                g.outline(part(middle - 1.25, middle - 1.25, 12.5, 12.5), 0.0, Color { r: 0.0, g: 0.0, b: 0.0, a: 0.6 }, scale);
                g.outline(part(middle, middle, 10.0, 10.0), 0.0, bright(1.0), 1.5 * scale);
                let here = colour(self.still.pixels(), size, self.at);
                g.text(&format!("{}, {}", self.at.0 - screen.left, self.at.1 - screen.top), part(8.0, 124.0, 110.0, 18.0), 12.0 * scale, 600, Align::Left, bright(0.97));
                g.fill(part(8.0, 145.0, 12.0, 12.0), 3.0 * scale, shade(here));
                g.text(&hex(here), part(26.0, 142.0, 92.0, 18.0), 12.0 * scale, 600, Align::Left, bright(0.97));
            }
        });
    }

    /// The picture in `r`, dimmed outside the bright piece. A colour is picked from the picture as it is.
    fn restore(&mut self, r: RECT) {
        let Some(r) = common(r, self.all()) else { return };
        let bright = if self.tool == Tool::Colour { Some(r) } else { self.bright().and_then(|b| common(b, r)) };
        let wide = self.still.wide as usize;
        let (still, shown) = (self.still.pixels(), self.shown.pixels_mut());
        for y in r.top..r.bottom {
            let span = |left: i32, right: i32| (y as usize * wide + left as usize) * 4..(y as usize * wide + right as usize) * 4;
            let (clear_from, clear_to) = bright.filter(|b| y >= b.top && y < b.bottom).map_or((r.right, r.right), |b| (b.left, b.right));
            for (from, to) in [(r.left, clear_from), (clear_to, r.right)] {
                let range = span(from, to);
                // 0.55 of each colour, as black at 0.45 over it. Red and blue at once, a whole screen has millions of points.
                for (to, from) in shown[range.clone()].chunks_exact_mut(4).zip(still[range].chunks_exact(4)) {
                    let v = u32::from_le_bytes([from[0], from[1], from[2], from[3]]);
                    let dim = ((v & 0x00FF_00FF) * 141 >> 8 & 0x00FF_00FF) | ((v & 0x0000_FF00) * 141 >> 8 & 0x0000_FF00) | 0xFF00_0000;
                    to.copy_from_slice(&dim.to_le_bytes());
                }
            }
            let range = span(clear_from, clear_to);
            shown[range.clone()].copy_from_slice(&still[range]);
        }
    }

    /// Paints these pieces of `shown` anew.
    fn paint(&mut self, g: &Gfx, things: &Things, pieces: &[RECT]) {
        let lies: Vec<RECT> = self.elements(things).into_iter().chain(self.stroked()).collect();
        for &piece in pieces {
            let Some(piece) = common(piece, self.all()) else { continue };
            self.restore(piece);
            if lies.iter().any(|e| common(*e, piece).is_some()) {
                _ = g.onto(self.shown.dc, piece, |g| self.overlay(g, things, piece));
            }
        }
    }

    /// The first picture: all of it dimmed, then what lies on it.
    fn first(&mut self, g: &Gfx) {
        self.restore(self.all());
        let things = self.things(g);
        let lies: Vec<RECT> = self.elements(&things).into_iter().chain(self.stroked()).collect();
        self.paint(g, &things, &merged(lies));
    }

    /// Changes something, and says which pieces that painted anew.
    fn change(&mut self, g: &Gfx, edit: impl FnOnce(&mut Shot)) -> Vec<RECT> {
        // The magnifier and the label also hang on the stage and on where the bar stands.
        let seen = |s: &Shot| (s.bright(), s.outlined(), s.at, s.tool, s.over_bar(), s.bar_sheet(), matches!(s.stage, Stage::Drawing { .. }));
        let before = seen(self);
        let (count, last, wide) = (self.strokes.len(), self.strokes.last().cloned().unwrap_or_default(), self.pen_wide());
        let mut pieces = self.elements(&self.things(g));
        edit(self);
        let now = self.strokes.last().map_or(&[][..], Vec::as_slice);
        let same_strokes = count == self.strokes.len() && last == now;
        if same_strokes && before == seen(self) {
            return vec![];
        }
        if !same_strokes {
            // A stroke that only grows paints its new end, else what was and what is.
            if count == self.strokes.len() && now.starts_with(&last) {
                pieces.extend(stroke_area(&now[last.len().saturating_sub(1)..], wide));
            } else {
                pieces.extend(stroke_area(&last, wide));
                pieces.extend(stroke_area(now, self.pen_wide()));
            }
        }
        pieces.extend(changed(before.0, self.bright()));
        if (before.3 == Tool::Colour) != (self.tool == Tool::Colour) {
            pieces.push(self.all());
        }
        let things = self.things(g);
        pieces.extend(self.elements(&things));
        let pieces = merged(pieces);
        self.paint(g, &things, &pieces);
        pieces
    }

    /// A pull is one only while it is that far from where it began: back there, letting go is a click again.
    fn pull(&mut self, to: (i32, i32)) {
        if let Stage::Pulling { from, .. } = self.stage {
            let least = PULL * self.scale(from);
            self.stage = Stage::Pulling { from, pulled: (to.0 - from.0).abs() as f32 >= least || (to.1 - from.1).abs() as f32 >= least };
        }
    }

    /// A tool or the pen is lit. Words and colours are not read from a drawing, so those two and the pen put each other out.
    fn light(&mut self, tile: Tile) {
        let reads = |tool| matches!(tool, Tool::Text | Tool::Colour);
        match tile {
            Tile::Tool(tool) => (self.tool, self.pen) = (tool, self.pen && !reads(tool)),
            Tile::Pen => {
                self.pen ^= true;
                if self.pen && reads(self.tool) {
                    self.tool = Tool::Copy;
                }
            }
            _ => {}
        }
    }

    /// The piece that a release of the button takes, if any.
    fn released(&self) -> Option<RECT> {
        if !matches!(self.stage, Stage::Pulling { .. }) {
            return None;
        }
        // For Colour the piece is the point itself.
        if self.tool == Tool::Colour {
            return Some(RECT { left: self.at.0, top: self.at.1, right: self.at.0 + 1, bottom: self.at.1 + 1 });
        }
        self.outlined().map(|o| o.0)
    }
}

// ---------- the windows ----------

struct Snip {
    window: HWND,
    bar: HWND,
    /// Glimt's own window, which hears what was done.
    home: HWND,
    /// Gets the keyboard back.
    back: HWND,
    /// Where the picture begins on the screens.
    origin: (i32, i32),
    hooks: [HWINEVENTHOOK; 2],
    shot: Shot,
    /// What the bar was painted as, and where.
    painted: Option<(Bar, RECT)>,
    /// The tiles of the bar, in its units.
    hits: Vec<(Rect, Tile)>,
    /// When the still screen stood there, in the ticks of Windows.
    opened: u32,
}

thread_local! {
    static SNIP: RefCell<Option<Snip>> = const { RefCell::new(None) };
}

/// Nothing may be borrowed while Windows is called, because it comes back into the window procedure.
fn with_snip<R>(run: impl FnOnce(&mut Snip) -> R) -> Option<R> {
    SNIP.with(|cell| cell.try_borrow_mut().ok()?.as_mut().map(run))
}

/// Whether this window is the snip or its bar.
pub fn is(window: HWND) -> bool {
    !window.is_invalid() && with_snip(|s| s.window == window || s.bar == window) == Some(true)
}

pub fn is_open() -> bool {
    with_snip(|_| ()).is_some()
}

/// Takes the picture and puts it over all screens. `waited` when a panel has just been hidden, `back` when Glimt itself has the keyboard.
/// A test opens nothing.
pub fn open(tool: Tool, waited: bool, home: HWND, back: HWND) {
    if cfg!(test) || is_open() {
        return;
    }
    unsafe {
        let front = GetForegroundWindow();
        let mut name = [0u16; 8];
        let ours = GetClassNameW(front, &mut name) == 5 && String::from_utf16_lossy(&name[..5]) == "Glimt";
        let back = if ours { back } else { front };
        if waited {
            // Two pictures of the desktop later the panel is gone from it.
            _ = DwmFlush();
            _ = DwmFlush();
        }
        let (x, y) = (GetSystemMetrics(SM_XVIRTUALSCREEN), GetSystemMetrics(SM_YVIRTUALSCREEN));
        let area = RECT { left: x, top: y, right: x + GetSystemMetrics(SM_CXVIRTUALSCREEN), bottom: y + GetSystemMetrics(SM_CYVIRTUALSCREEN) };
        let mut at = POINT::default();
        _ = GetCursorPos(&mut at);
        let shot = take_screen(area).and_then(|still| Shot::new(still, screens((x, y)), layers((x, y)), tool, (at.x - x, at.y - y)));
        let painted = shot.and_then(|mut shot| {
            crate::with(|glimt| {
                shot.round = glimt.app.round().min(7.0);
                shot.first(&glimt.g);
            })
            .map(|()| shot)
        });
        let Some(shot) = painted else {
            return failed();
        };
        let instance: HINSTANCE = GetModuleHandleW(None).map(Into::into).unwrap_or_default();
        let class = WNDCLASSW { lpfnWndProc: Some(on_message), hInstance: instance, lpszClassName: w!("GlimtSnip"), hCursor: LoadCursorW(None, IDC_CROSS).unwrap_or_default(), ..Default::default() };
        RegisterClassW(&class); // fails after the first time, which is fine
        let Ok(window) = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW, w!("GlimtSnip"), w!("Glimt"), WS_POPUP, x, y, area.right - x, area.bottom - y, None, None, Some(instance), None) else {
            return failed();
        };
        // It stands there at once, without the growing of Windows.
        let off = BOOL(1);
        _ = DwmSetWindowAttribute(window, DWMWA_TRANSITIONS_FORCEDISABLED, &off as *const _ as *const c_void, 4);
        let bar = WNDCLASSW { lpfnWndProc: Some(on_bar), hInstance: instance, lpszClassName: w!("GlimtSnipBar"), hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(), ..Default::default() };
        RegisterClassW(&bar);
        // Its owner is the overlay, so it stays above it and goes with it. It never takes the keyboard from it.
        let bar = CreateWindowExW(WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, w!("GlimtSnipBar"), None, WS_POPUP, 0, 0, 0, 0, Some(window), None, Some(instance), None).unwrap_or_default();
        SNIP.set(Some(Snip { window, bar, home, back, origin: (x, y), hooks: Default::default(), shot, painted: None, hits: vec![], opened: 0 }));
        _ = ShowWindow(window, SW_SHOW);
        _ = UpdateWindow(window);
        sync_bar();
        shell::take_keyboard(window);
        // Whatever comes to the front, the lock screen included, ends it, also if the keyboard never came here.
        let hooks = [EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_DESKTOPSWITCH].map(|event| SetWinEventHook(event, event, None, Some(on_front), 0, 0, WINEVENT_OUTOFCONTEXT));
        with_snip(|s| (s.hooks, s.opened) = (hooks, GetTickCount()));
    }
}

/// The whole screen under the pointer, as with the All tile. `pressed` is when the key went down: a press from before the
/// still screen stood there was not meant for it.
pub fn whole(pressed: u32) {
    if with_snip(|s| later(pressed, s.opened) && matches!(s.shot.stage, Stage::Pointing) && s.shot.tool != Tool::Colour) == Some(true) {
        press(Tile::All);
    }
}

/// The ticks of Windows start over after 49 days.
fn later(tick: u32, than: u32) -> bool {
    tick.wrapping_sub(than) as i32 > 0
}

/// The screen could not be taken, for want of memory or because Windows says no.
fn failed() {
    crate::with(|glimt| glimt.peek(Some(crate::settings::Notice::own("Glimt", crate::lang::t("Det gick inte att ta en bild av skärmen").into()))));
}

/// Closes it, and nothing is taken. `give_back` unless another window has taken the keyboard itself.
fn end(give_back: bool) {
    let Some(snip) = SNIP.with(|cell| cell.try_borrow_mut().ok()?.take()) else { return };
    unsafe {
        for hook in snip.hooks.iter().filter(|h| !h.is_invalid()) {
            _ = UnhookWinEvent(*hook);
        }
        let had = GetForegroundWindow() == snip.window;
        _ = DestroyWindow(snip.window);
        if give_back && had && IsWindow(Some(snip.back)).as_bool() {
            _ = SetForegroundWindow(snip.back);
        }
    }
}

unsafe extern "system" fn on_front(_: HWINEVENTHOOK, event: u32, window: HWND, _: i32, _: i32, _: u32, _: u32) {
    if event == EVENT_SYSTEM_DESKTOPSWITCH || !window.is_invalid() && !is(window) {
        end(false);
    }
}

/// Paints the bar anew, moves it or hides it, when what it shows has changed.
fn sync_bar() {
    let Some(wanted) = with_snip(|s| {
        let place = s.shot.bar_window().map(|(mut window, scale)| {
            _ = unsafe { OffsetRect(&mut window, s.origin.0, s.origin.1) };
            (window, scale)
        });
        let now = place.map(|p| (s.shot.bar(), p.0));
        let changed = now != s.painted;
        s.painted = now;
        changed.then_some((s.bar, place.map(|p| (s.shot.bar(), p.0, p.1))))
    })
    .flatten() else {
        return;
    };
    let (window, shown) = wanted;
    let Some((bar, at, scale)) = shown else {
        _ = unsafe { ShowWindow(window, SW_HIDE) };
        return;
    };
    let hits = RefCell::new(vec![]);
    crate::with(|glimt| {
        _ = glimt.g.show_clear(window, (at.left, at.top), (at.right - at.left, at.bottom - at.top), scale, 1.0, |g| {
            *hits.borrow_mut() = glimt.app.snip_bar(g, &bar);
            hits.borrow().iter().map(|h| h.0).collect()
        });
    });
    with_snip(|s| s.hits = hits.into_inner());
    _ = unsafe { ShowWindow(window, SW_SHOWNA) };
}

/// Takes what is under the pointer, or `piece`, and closes. What takes time is done on a thread of its own.
fn take(piece: RECT) {
    let taken = crate::with(|glimt| with_snip(|s| (s.shot.job(&glimt.g, piece), s.shot.tool, s.home.0 as isize, s.origin))).flatten();
    let Some((job, tool, home, origin)) = taken else { return };
    if tool == Tool::Pin {
        let cut = RECT { left: piece.left + origin.0, top: piece.top + origin.1, right: piece.right + origin.0, bottom: piece.bottom + origin.1 };
        let picture = crate::with(|glimt| with_snip(|s| Picture { width: (piece.right - piece.left) as u32, height: (piece.bottom - piece.top) as u32, pixels: s.shot.cut(&glimt.g, piece) })).flatten();
        end(true);
        if let Some(picture) = picture {
            let longest = picture.width.max(picture.height) as i32;
            let smaller = (longest > MOST_PINNED).then(|| {
                let part = |side: u32| (side * MOST_PINNED as u32 / longest as u32).max(1);
                crate::with(|glimt| glimt.g.resized(&picture, part(picture.width), part(picture.height)).ok()).flatten()
            });
            pin::open_still(smaller.flatten().unwrap_or(picture), cut, false);
        }
        return;
    }
    end(true);
    std::thread::spawn(move || {
        _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let done = match job {
            None => Done::Copied(false, 0, 0),
            Some(Job::Copy(block, wide, high)) => Done::Copied(shell::set_clipboard(block, DIB), wide, high),
            Some(Job::Colour(hex)) => Done::Colour(copy_text(&hex).then_some(hex)),
            Some(Job::Text(wide, high, pixels)) => match ocr::read(wide, high, &pixels) {
                Err(_) => Done::Text(Err(())),
                Ok(words) if words.trim().is_empty() => Done::Text(Ok(None)),
                Ok(words) if copy_text(&words) => Done::Text(Ok(Some(words))),
                Ok(_) => Done::Copied(false, 0, 0),
            },
            Some(Job::Save(wide, high, pixels)) => {
                let now = unsafe { GetLocalTime() };
                let stamp = format!("{:04}-{:02}-{:02} {:02}{:02}{:02}", now.wYear, now.wMonth, now.wDay, now.wHour, now.wMinute, now.wSecond);
                let images: Option<IWICImagingFactory> = unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER) }.ok();
                Done::Saved(images.zip(screenshots()).and_then(|(images, folder)| save(&images, &folder, &stamp, wide, high, &pixels)))
            }
        };
        *DONE.lock().unwrap() = Some(done);
        _ = unsafe { PostMessageW(Some(HWND(home as _)), crate::SNIP_DONE, WPARAM(0), LPARAM(0)) };
    });
}

/// Another program may hold the clipboard for a moment, so never on the thread that draws.
pub fn copy_text(text: &str) -> bool {
    (0..10).any(|_| ocr::set_clipboard_text(text).is_ok() || { std::thread::sleep(Duration::from_millis(20)); false })
}

impl Shot {
    /// The picture that the piece is taken from: the still one, or with strokes, `shown` with only those painted on it.
    fn source(&mut self, g: &Gfx, piece: RECT) -> &Dib {
        if self.strokes.is_empty() {
            return &self.still;
        }
        self.restore(piece);
        _ = g.onto(self.shown.dc, piece, |g| g.smaller(-piece.left as f32, -piece.top as f32, 1.0, || self.draw_strokes(g)));
        // Painting may leave the alpha as anything.
        let wide = self.shown.wide as usize;
        for y in piece.top..piece.bottom {
            let row = &mut self.shown.pixels_mut()[(y as usize * wide + piece.left as usize) * 4..(y as usize * wide + piece.right as usize) * 4];
            row.chunks_exact_mut(4).for_each(|p| p[3] = 255);
        }
        &self.shown
    }

    /// The rows of a piece, from the top.
    fn cut(&mut self, g: &Gfx, piece: RECT) -> Vec<u8> {
        let source = self.source(g, piece);
        let (wide, pixels) = (source.wide as usize, source.pixels());
        (piece.top..piece.bottom).flat_map(|y| pixels[(y as usize * wide + piece.left as usize) * 4..(y as usize * wide + piece.right as usize) * 4].iter().copied()).collect()
    }

    fn job(&mut self, g: &Gfx, piece: RECT) -> Option<Job> {
        let (wide, high) = (piece.right - piece.left, piece.bottom - piece.top);
        Some(match self.tool {
            Tool::Copy => {
                let size = 40 + wide as usize * high as usize * 4;
                unsafe {
                    // Written straight into the block of the clipboard, so that there is no second copy of the picture.
                    let block = GlobalAlloc(GMEM_MOVEABLE, size).ok()?;
                    let start = GlobalLock(block) as *mut u8;
                    if start.is_null() {
                        _ = GlobalFree(Some(block));
                        return None;
                    }
                    let source = self.source(g, piece);
                    dib(std::slice::from_raw_parts_mut(start, size), source.pixels(), source.wide, piece);
                    _ = GlobalUnlock(block);
                    Job::Copy(block.0 as isize, wide, high)
                }
            }
            Tool::Save => Job::Save(wide as u32, high as u32, self.cut(g, piece)),
            Tool::Text => Job::Text(wide as u32, high as u32, self.cut(g, piece)),
            Tool::Colour => Job::Colour(hex(colour(self.still.pixels(), (self.still.wide, self.still.high), self.at))),
            // Made into a window on this thread, see `take`.
            Tool::Pin => return None,
        })
    }
}

/// The pointer has moved, or a button: changes the shot and shows what that painted.
fn update(edit: impl FnOnce(&mut Shot)) {
    let painted = crate::with(|glimt| with_snip(|s| {
        let pieces = s.shot.change(&glimt.g, edit);
        (s.window, s.shot.shown.dc, pieces)
    }));
    let Some(Some((window, shown, pieces))) = painted else { return };
    unsafe {
        let dc = GetDC(Some(window));
        for r in pieces {
            _ = BitBlt(dc, r.left, r.top, r.right - r.left, r.bottom - r.top, Some(shown), r.left, r.top, SRCCOPY);
        }
        ReleaseDC(Some(window), dc);
    }
    sync_bar();
}

/// A piece has been chosen: taken at once, or first drawn on.
fn chosen(piece: RECT) {
    if with_snip(|s| s.shot.pen) != Some(true) {
        return take(piece);
    }
    update(|shot| shot.stage = Stage::Drawing { piece, down: false });
}

/// Back to pointing, without the strokes. A button that is still down stays captured, so that its release does not press
/// the tile of the bar that shows up under it.
fn back_to_pointing() {
    update(|shot| {
        shot.strokes.clear();
        shot.stage = Stage::Pointing;
    });
}

fn drawing() -> Option<RECT> {
    with_snip(|s| if let Stage::Drawing { piece, .. } = s.shot.stage { Some(piece) } else { None }).flatten()
}

fn undo() {
    update(|shot| {
        shot.strokes.pop();
        // The one that was being pulled is given up, and the pointer draws on no other.
        if let Stage::Drawing { piece, .. } = shot.stage {
            shot.stage = Stage::Drawing { piece, down: false };
        }
    });
}

/// A tile of the bar was pressed. A tool only moves the light.
fn press(tile: Tile) {
    match tile {
        Tile::Tool(_) | Tile::Pen => update(|shot| shot.light(tile)),
        Tile::All => {
            if let Some(screen) = with_snip(|s| s.shot.screen(s.shot.at).0) {
                chosen(screen);
            }
        }
        Tile::Undo => undo(),
        Tile::Done => {
            if let Some(piece) = drawing() {
                take(piece);
            }
        }
        Tile::Close => end(true),
    }
}

/// The tile at a point of the bar's window, in pixels.
fn tile_at((x, y): (i32, i32)) -> Option<Tile> {
    with_snip(|s| {
        let scale = s.shot.bar_window()?.1;
        s.hits.iter().find(|(r, _)| contains(r, x as f32 / scale, y as f32 / scale)).map(|h| h.1)
    })
    .flatten()
}

unsafe extern "system" fn on_bar(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let point = (lparam.0 as i16 as i32, (lparam.0 >> 16) as i16 as i32);
    match message {
        WM_MOUSEMOVE => {
            let mut track = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: window, dwHoverTime: 0 };
            _ = unsafe { TrackMouseEvent(&mut track) };
            let (tile, mut at) = (tile_at(point), POINT::default());
            _ = unsafe { GetCursorPos(&mut at) };
            // The pointer is over the bar, so the frame and the magnifier behind it go.
            let origin = with_snip(|s| s.origin).unwrap_or_default();
            update(|shot| (shot.at, shot.pointed) = ((at.x - origin.0, at.y - origin.1), tile));
        }
        0x02A3 => update(|shot| shot.pointed = None), // WM_MOUSELEAVE
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_LBUTTONUP => {
            if let Some(tile) = tile_at(point) {
                press(tile);
            }
        }
        WM_RBUTTONUP => end(true),
        _ => return unsafe { DefWindowProcW(window, message, wparam, lparam) },
    }
    LRESULT(0)
}

unsafe extern "system" fn on_message(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let point = (lparam.0 as i16 as i32, (lparam.0 >> 16) as i16 as i32);
    match message {
        WM_PAINT => unsafe {
            let mut paint = PAINTSTRUCT::default();
            let dc = BeginPaint(window, &mut paint);
            let r = paint.rcPaint;
            if let Some(shown) = with_snip(|s| s.shot.shown.dc) {
                _ = BitBlt(dc, r.left, r.top, r.right - r.left, r.bottom - r.top, Some(shown), r.left, r.top, SRCCOPY);
            }
            _ = EndPaint(window, &paint);
        },
        WM_LBUTTONDOWN => {
            _ = unsafe { SetCapture(window) };
            update(|shot| {
                shot.at = point;
                match shot.stage {
                    Stage::Drawing { piece, .. } => {
                        if inside(&piece, point) {
                            shot.strokes.push(vec![point]);
                            shot.stage = Stage::Drawing { piece, down: true };
                        }
                    }
                    _ => shot.stage = Stage::Pulling { from: point, pulled: false },
                }
            });
        }
        WM_MOUSEMOVE => update(|shot| {
            (shot.at, shot.pointed) = (point, None);
            if let Stage::Drawing { piece, down: true } = shot.stage && let Some(stroke) = shot.strokes.last_mut() {
                drawn(stroke, point, piece, wparam.0 & MK_SHIFT.0 as usize != 0);
            }
            shot.pull(point);
        }),
        WM_LBUTTONUP => {
            update(|shot| {
                shot.at = point;
                shot.pull(point);
            });
            let piece = with_snip(|s| s.shot.released()).flatten();
            _ = unsafe { ReleaseCapture() };
            if drawing().is_some() {
                update(|shot| {
                    if let Stage::Drawing { piece, .. } = shot.stage {
                        shot.stage = Stage::Drawing { piece, down: false };
                    }
                });
            } else if let Some(piece) = piece {
                chosen(piece);
            } else {
                update(|shot| shot.stage = Stage::Pointing);
            }
        }
        WM_RBUTTONUP => end(true),
        // Esc goes back one step. Alt and the Windows key are on their way to something else.
        WM_KEYDOWN if wparam.0 == VK_ESCAPE.0 as usize => {
            if with_snip(|s| s.shot.stage != Stage::Pointing) == Some(true) {
                back_to_pointing();
            } else {
                end(true);
            }
        }
        WM_KEYDOWN if wparam.0 == VK_RETURN.0 as usize => {
            if let Some(piece) = drawing() {
                take(piece);
            }
        }
        WM_KEYDOWN if wparam.0 == 'Z' as usize && unsafe { GetKeyState(VK_CONTROL.0 as i32) } < 0 => undo(),
        WM_KEYDOWN if [VK_LWIN.0, VK_RWIN.0].contains(&(wparam.0 as u16)) => end(false),
        WM_SYSKEYDOWN => end(true),
        WM_ACTIVATE if wparam.0 as u16 == WA_INACTIVE as u16 => end(false),
        // Screens come and go: the picture no longer fits.
        WM_DISPLAYCHANGE | WM_CLOSE => end(true),
        _ => return unsafe { DefWindowProcW(window, message, wparam, lparam) },
    }
    LRESULT(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(left: i32, top: i32, right: i32, bottom: i32) -> RECT {
        RECT { left, top, right, bottom }
    }

    #[test]
    fn a_frame_holds_both_its_points_and_stays_in_the_picture() {
        assert_eq!(frame((10, 20), (3, 25), (100, 50)), r(3, 20, 11, 26));
        assert_eq!(frame((0, 0), (99, 49), (100, 50)), r(0, 0, 100, 50));
        assert_eq!(frame((-5, 70), (200, 0), (100, 50)), r(0, 0, 100, 50));
    }

    #[test]
    fn what_changed_is_painted_again() {
        let pieces = [None, Some(r(2, 2, 10, 10)), Some(r(4, 0, 14, 8)), Some(r(5, 5, 7, 7)), Some(r(12, 12, 16, 16))];
        for old in pieces {
            for new in pieces {
                let painted = changed(old, new);
                for point in (0..20).flat_map(|y| (0..20).map(move |x| (x, y))) {
                    if old.is_some_and(|o| inside(&o, point)) != new.is_some_and(|n| inside(&n, point)) {
                        assert!(painted.iter().any(|p| inside(p, point)), "{old:?} {new:?} {point:?}");
                    }
                }
            }
        }
        assert!(changed(pieces[1], pieces[1]).is_empty());
    }

    #[test]
    fn the_topmost_window_is_picked_and_glimts_own_frames_nothing() {
        let layer = |place, own| Layer { place, own, hidden: false };
        let layers = [layer(r(0, 0, 10, 10), false), layer(r(5, 5, 30, 30), true), layer(r(0, 0, 40, 40), false)];
        assert_eq!(pick(&layers, (6, 6)), Some(0));
        assert_eq!(pick(&layers, (20, 20)), None, "over the dock");
        assert_eq!(pick(&layers, (35, 35)), Some(2));
        assert_eq!(pick(&layers, (50, 50)), None);
    }

    #[test]
    fn the_clipboard_gets_the_rows_from_the_bottom_up() {
        // Three by three, and each pixel holds its own number.
        let pixels: Vec<u8> = (0..9u8).flat_map(|i| [i, i, i, 255]).collect();
        let mut out = [0; 40 + 16];
        dib(&mut out, &pixels, 3, r(1, 1, 3, 3));
        assert_eq!((out[0], out[4], out[8], out[14]), (40, 2, 2, 32));
        assert_eq!(out[40..].chunks(4).map(|p| p[0]).collect::<Vec<_>>(), [7, 8, 4, 5]);
    }

    #[test]
    fn the_label_and_the_magnifier_stay_inside_and_clear_of_each_other() {
        let screen = r(0, 0, 1000, 700);
        for x in [0, 1, 500, 998, 999] {
            for y in [0, 1, 350, 698, 699] {
                for piece in [frame((0, 0), (x, y), (1000, 700)), frame((x, y), (999, 699), (1000, 700))] {
                    let label = label_place(piece, (90, 24), screen, 6, &[]);
                    let glass = glass_place((x, y), (126, 166), screen, 18, &[label]);
                    for p in [label, glass] {
                        assert!(p.left >= 0 && p.top >= 0 && p.right <= 1000 && p.bottom <= 700, "{piece:?} {x} {y}: {p:?}");
                    }
                    assert!(common(label, glass).is_none() && !inside(&glass, (x, y)), "{piece:?} {x} {y}: {label:?} {glass:?}");
                }
            }
        }
        assert_eq!(label_place(r(100, 100, 300, 200), (90, 24), screen, 6, &[]), r(100, 70, 190, 94));
        assert_eq!(label_place(r(200, 40, 760, 590), (90, 24), screen, 6, &[r(178, 24, 782, 114)]).top, 120, "below the bar, when that covers the top of a tall piece");
        assert_eq!(glass_place((100, 100), (126, 166), screen, 18, &[]), r(118, 118, 244, 284));
    }

    #[test]
    fn the_bar_stands_at_the_foot_and_gives_way() {
        let screen = r(100, 0, 2020, 1080);
        let (window, scale) = bar_place(screen, 1.0, None);
        assert_eq!((window, scale), (r(734, 954, 1386, 1080), 1.0));
        assert_eq!(sheet_of(window, scale), r(758, 966, 1362, 1056), "its sheet 24 above the foot");
        // A piece close to it sends it to the top, one far from it does not.
        assert_eq!(bar_place(screen, 1.0, Some(r(700, 900, 800, 955))).0.top, 12);
        assert_eq!(bar_place(screen, 1.0, Some(r(700, 100, 800, 900))).0.top, 954);
        // A screen that is narrower than the bar makes it smaller.
        let (window, scale) = bar_place(r(0, 0, 600, 900), 1.5, None);
        assert!(window.left >= 0 && window.right <= 600 && scale < 1.0, "{window:?} {scale}");
    }

    #[test]
    fn a_saved_picture_gets_a_name_of_its_own() {
        _ = unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED) };
        let g = Gfx::new().unwrap();
        let folder = std::env::temp_dir().join(format!("glimt-snip-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let pixels = [10, 20, 30, 255].repeat(12);
        let first = save(&g.images, &folder, "2026-12-22 201530", 4, 3, &pixels).unwrap();
        let second = save(&g.images, &folder, "2026-12-22 201530", 4, 3, &pixels).unwrap();
        assert!(second.to_str().unwrap().ends_with("201530 (2).png"), "{second:?}");
        let back = g.picture_from_file(first.to_str().unwrap(), 4, 3).unwrap();
        assert_eq!(back.pixels, pixels);
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 2, "nothing half written is left");
        assert_eq!(save(&g.images, &folder.join("nowhere"), "x", 4, 3, &pixels), None);
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn strokes_stay_inside_and_are_in_what_is_taken() {
        let piece = r(10, 10, 50, 40);
        let mut stroke = vec![(20, 20)];
        drawn(&mut stroke, (21, 20), piece, false);
        drawn(&mut stroke, (30, 20), piece, false);
        drawn(&mut stroke, (90, -5), piece, false);
        assert_eq!(stroke, [(20, 20), (30, 20), (49, 10)], "a near point is left out, a far one is held inside");
        drawn(&mut stroke, (20, 90), piece, true);
        assert_eq!(stroke, [(20, 20), (20, 39)], "straight");
        _ = unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED) };
        let g = Gfx::new().unwrap();
        let mut shot = Shot::new(still(400, 300), vec![(r(0, 0, 400, 300), 1.0)], vec![], Tool::Copy, (390, 5)).unwrap();
        shot.first(&g);
        let piece = r(50, 50, 350, 250);
        shot.change(&g, |s| s.stage = Stage::Drawing { piece, down: false });
        let clean = shot.cut(&g, piece);
        shot.change(&g, |s| s.strokes.push(vec![(100, 100)]));
        for x in [150, 200, 390] {
            shot.change(&g, |s| drawn(s.strokes.last_mut().unwrap(), (x, 100), piece, false));
        }
        let pieces = shot.shown.pixels().to_vec();
        shot.first(&g);
        assert!(pieces == shot.shown.pixels(), "a stroke painted bit by bit is the same as painted at once");
        let taken = shot.cut(&g, piece);
        let at = |pixels: &[u8], x: usize, y: usize| pixels[((y - 50) * 300 + (x - 50)) * 4..][..4].to_vec();
        assert_eq!(at(&taken, 175, 100), [56, 41, 230, 255], "red");
        assert_eq!(at(&taken, 175, 120), at(&clean, 175, 120));
        assert!(taken.chunks(4).all(|p| p[3] == 255));
        // Taken back, it is as it was.
        shot.change(&g, |s| _ = s.strokes.pop());
        assert!(shot.cut(&g, piece) == clean);
    }

    #[test]
    fn pieces_on_each_other_are_painted_once() {
        assert_eq!(merged(vec![r(0, 0, 10, 10), r(2, 2, 12, 12), r(100, 0, 110, 10)]), [r(0, 0, 12, 12), r(100, 0, 110, 10)]);
        assert_eq!(merged(vec![r(0, 0, 100, 3), r(0, 0, 3, 100)]).len(), 2, "a cross of two thin bands stays two");
    }

    #[test]
    fn a_colour_is_read_and_written() {
        let pixels = [3, 2, 1, 255, 0x56, 0x34, 0x12, 255];
        assert_eq!(hex(colour(&pixels, (2, 1), (1, 0))), "#123456");
        assert_eq!(hex(colour(&pixels, (2, 1), (0, 0))), "#010203");
        assert_eq!((colour(&pixels, (2, 1), (2, 0)), colour(&pixels, (2, 1), (0, -1))), (0, 0));
    }

    /// A made-up still: a gradient.
    fn still(wide: i32, high: i32) -> Dib {
        let mut dib = Dib::new(wide, high).unwrap();
        for (i, p) in dib.pixels_mut().chunks_exact_mut(4).enumerate() {
            let (x, y) = (i as i32 % wide, i as i32 / wide);
            p.copy_from_slice(&[(x * 200 / wide) as u8 + 40, (y * 160 / high) as u8 + 60, 120, 255]);
        }
        dib
    }

    #[test]
    fn a_press_and_a_pull_take_what_they_should() {
        _ = unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED) };
        let g = Gfx::new().unwrap();
        let layer = Layer { place: r(20, 20, 200, 150), own: false, hidden: false };
        let mut shot = Shot::new(still(400, 300), vec![(r(0, 0, 400, 300), 1.0)], vec![layer], Tool::Copy, (300, 250)).unwrap();
        shot.first(&g);
        let at = |d: &Dib, x: usize, y: usize| d.pixels()[(y * 400 + x) * 4];
        // Everything is dimmed, also the window under the pointer.
        shot.change(&g, |s| s.at = (100, 100));
        assert!(at(&shot.shown, 100, 100) < at(&shot.still, 100, 100));
        assert_eq!(shot.outlined(), Some((layer.place, false)));
        // A click takes a framed window, and nothing where none is framed.
        shot.stage = Stage::Pulling { from: (100, 100), pulled: false };
        assert_eq!(shot.released(), Some(layer.place));
        shot.at = (300, 250);
        shot.stage = Stage::Pulling { from: (300, 250), pulled: false };
        assert_eq!(shot.released(), None);
        // Back where the picture was painted from.
        (shot.at, shot.stage) = ((100, 100), Stage::Pointing);
        // A pull is bright inside and dim outside, and what it leaves behind is painted as it was.
        shot.change(&g, |s| (s.at, s.stage) = ((390, 290), Stage::Pulling { from: (50, 50), pulled: true }));
        assert_eq!(at(&shot.shown, 200, 200), at(&shot.still, 200, 200));
        assert!(at(&shot.shown, 30, 250) < at(&shot.still, 30, 250));
        assert_eq!(shot.released(), Some(r(50, 50, 391, 291)));
        assert_eq!(shot.cut(&g, r(50, 50, 52, 51)), shot.still.pixels()[(50 * 400 + 50) * 4..(50 * 400 + 52) * 4]);
        shot.change(&g, |s| s.at = (120, 110));
        let pieces = shot.shown.pixels().to_vec();
        shot.first(&g);
        assert!(pieces == shot.shown.pixels(), "painting only what changed gives the same picture as painting it all");
        // Pulled out and back to where it began is a click, not a piece of a point or two.
        shot.stage = Stage::Pulling { from: (100, 100), pulled: false };
        shot.pull((300, 250));
        assert!(shot.stage == Stage::Pulling { from: (100, 100), pulled: true });
        shot.at = (101, 101);
        shot.pull((101, 101));
        assert_eq!(shot.released(), Some(layer.place));
        // Letting go with the pen on: the magnifier goes, and the label moves when the bar does.
        for (from, to) in [((350, 250), (50, 20)), ((50, 20), (390, 299))] {
            let mut shot = Shot::new(still(400, 300), vec![(r(0, 0, 400, 300), 1.0)], vec![], Tool::Copy, from).unwrap();
            shot.first(&g);
            shot.change(&g, |s| (s.at, s.stage) = (to, Stage::Pulling { from, pulled: true }));
            let piece = shot.released().unwrap();
            shot.change(&g, |s| s.stage = Stage::Drawing { piece, down: false });
            let pieces = shot.shown.pixels().to_vec();
            shot.first(&g);
            assert!(pieces == shot.shown.pixels(), "left behind after letting go at {to:?}");
        }
        // The pen puts out Text and Colour, and they put out the pen.
        for tool in [Tool::Text, Tool::Colour] {
            shot.light(Tile::Tool(tool));
            shot.light(Tile::Pen);
            assert!(shot.pen && shot.tool == Tool::Copy);
            shot.light(Tile::Tool(Tool::Save));
            assert!(shot.pen && shot.tool == Tool::Save);
            shot.light(Tile::Tool(tool));
            assert!(!shot.pen && shot.tool == tool);
        }
        // A key pressed before the still screen stood there, also over the turn of the ticks.
        assert!(later(11, 10) && !later(10, 10) && !later(9, 10) && later(3, u32::MAX - 3) && !later(u32::MAX, 3));
    }

    fn keep(g: &Gfx, shot: &mut Shot, file: &str) {
        // The bar is a window of its own: its place is marked, and the plates must keep clear of it.
        if let Some(sheet) = shot.bar_sheet() {
            let things = shot.things(g);
            for plate in things.label.map(|l| l.1).into_iter().chain(things.glass) {
                assert!(common(plate, sheet).is_none(), "{file}: {plate:?} under the bar at {sheet:?}");
            }
            _ = g.onto(shot.shown.dc, sheet, |g| g.fill(rect(0.0, 0.0, (sheet.right - sheet.left) as f32, (sheet.bottom - sheet.top) as f32), 0.0, Color { r: 1.0, g: 0.5, b: 0.0, a: 0.5 }));
        }
        crate::draw::save_png(&g.images, file, shot.shown.wide as u32, shot.shown.high as u32, shot.shown.pixels()).unwrap();
        shot.first(g);
    }

    /// The time that the real screen takes, by hand: `cargo test --release a_snip_for_real -- --ignored --nocapture`.
    /// A window of its own covers every screen first, so that nothing else is in the picture, and nothing is kept.
    #[test]
    #[ignore = "covers all screens with a window of its own for a moment"]
    fn a_snip_for_real() {
        use windows::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetThreadDpiAwarenessContext};
        unsafe extern "system" fn red(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
            unsafe { DefWindowProcW(window, message, wparam, lparam) }
        }
        _ = unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED) };
        let g = Gfx::new().unwrap();
        unsafe {
            SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            let instance: HINSTANCE = GetModuleHandleW(None).unwrap().into();
            let brush = CreateSolidBrush(COLORREF(0x0000_00E6));
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(red), hInstance: instance, lpszClassName: w!("GlimtSnipTest"), hbrBackground: brush, ..Default::default() });
            let (x, y, wide, high) = (GetSystemMetrics(SM_XVIRTUALSCREEN), GetSystemMetrics(SM_YVIRTUALSCREEN), GetSystemMetrics(SM_CXVIRTUALSCREEN), GetSystemMetrics(SM_CYVIRTUALSCREEN));
            let window = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, w!("GlimtSnipTest"), None, WS_POPUP, x, y, wide, high, None, None, Some(instance), None).unwrap();
            _ = ShowWindow(window, SW_SHOWNOACTIVATE);
            _ = UpdateWindow(window);
            for _ in 0..30 {
                let mut message = MSG::default();
                while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                    DispatchMessageW(&message);
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            let began = std::time::Instant::now();
            let still = take_screen(RECT { left: x, top: y, right: x + wide, bottom: y + high }).expect("the screen could not be taken");
            let grab = began.elapsed();
            let middle = colour(still.pixels(), (wide, high), (wide / 2, high / 2));
            let began = std::time::Instant::now();
            let mut shot = Shot::new(still, screens((x, y)), vec![], Tool::Copy, (wide / 2, high / 2)).unwrap();
            shot.first(&g);
            let first = began.elapsed();
            shot.change(&g, |s| (s.at, s.stage) = ((wide / 4, high / 4), Stage::Pulling { from: (wide / 8, high / 8), pulled: true }));
            let began = std::time::Instant::now();
            for step in 1..=100 {
                shot.change(&g, |s| s.at = (wide / 4 + step * 5, high / 4 + step * 3));
            }
            let each = began.elapsed() / 100;
            _ = DestroyWindow(window);
            _ = DeleteObject(brush.into());
            println!("{wide} x {high}: the screen {grab:?}, the first picture {first:?}, a move of the frame {each:?}");
            assert!(middle >> 16 > 200 && middle & 0xFFFF < 0x4040, "the middle is not the red window: {middle:06X}");
        }
    }

    /// The pictures to look at, and the time that painting takes on a large screen.
    #[test]
    fn the_overlay_is_painted() {
        _ = unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED) };
        let mut g = Gfx::new().unwrap();
        g.light = [0.55, 0.78, 1.0];
        g.hears.set(true);
        let made = |wide: i32, high: i32, tool| {
            let mut pic = still(wide, high);
            // Two made-up windows, one white and one black.
            for (area, shade) in [(r(wide / 12, high / 8, wide / 2, high * 3 / 4), 255u8), (r(wide / 2 + 30, high / 4, wide - 60, high - 90), 0)] {
                for y in area.top..area.bottom {
                    pic.pixels_mut()[(y * wide + area.left) as usize * 4..(y * wide + area.right) as usize * 4].chunks_exact_mut(4).for_each(|p| p.copy_from_slice(&[shade, shade, shade, 255]));
                }
            }
            let layers = vec![Layer { place: r(wide / 12, high / 8, wide / 2, high * 3 / 4), own: false, hidden: false }, Layer { place: r(wide / 2 + 30, high / 4, wide - 60, high - 90), own: false, hidden: true }];
            Shot::new(pic, vec![(r(0, 0, wide, high), 1.0)], layers, tool, (wide / 3, high / 2)).unwrap()
        };
        let mut shot = made(960, 600, Tool::Copy);
        shot.first(&g);
        keep(&g, &mut shot, "glimt-klipp.png");
        shot.change(&g, |s| (s.at, s.stage) = ((800, 500), Stage::Pulling { from: (240, 130), pulled: true }));
        keep(&g, &mut shot, "glimt-klipp-drar.png");
        // A protected window in the frame is told of, but not one beside it or behind another.
        assert_eq!(shot.outlined(), Some((r(240, 130, 801, 501), true)));
        assert!(!black_in(&shot.layers, r(240, 130, 510, 500)));
        let above = [r(400, 100, 700, 600), r(700, 100, 960, 600)].map(|place| Layer { place, own: false, hidden: false });
        let pile = |n: usize| above[..n].iter().chain(&shot.layers).copied().collect::<Vec<_>>();
        assert!(black_in(&pile(1), r(240, 130, 800, 500)) && !black_in(&pile(2), r(240, 130, 800, 500)));
        shot.change(&g, |s| (s.at, s.stage) = ((700, 300), Stage::Pointing));
        keep(&g, &mut shot, "glimt-klipp-skyddat.png");
        // The pointer and the frame against every edge and corner.
        for (name, x, y) in [("uppe-vanster", 0, 0), ("uppe-hoger", 959, 0), ("nere-vanster", 0, 599), ("nere-hoger", 959, 599), ("uppe", 480, 0), ("nere", 480, 599), ("vanster", 0, 300), ("hoger", 959, 300)] {
            // Against one edge the pull starts off the middle, so that the frame has a width.
            let from = (if x == 480 { 240 } else { 480 }, if y == 300 { 150 } else { 300 });
            shot.change(&g, |s| (s.at, s.stage) = ((x, y), Stage::Pulling { from, pulled: true }));
            keep(&g, &mut shot, &format!("glimt-klipp-kant-{name}.png"));
            shot.change(&g, |s| (s.at, s.stage) = ((x, y), Stage::Pointing));
        }
        // Drawing on the whole screen: the bar goes to the top.
        let mut shot = made(960, 600, Tool::Copy);
        shot.first(&g);
        shot.change(&g, |s| (s.pen, s.stage) = (true, Stage::Drawing { piece: r(200, 150, 760, 598), down: false }));
        for stroke in [vec![(260, 200), (300, 260), (380, 240), (420, 300), (430, 360)], vec![(500, 200), (700, 450)]] {
            shot.change(&g, |s| s.strokes.push(stroke));
        }
        keep(&g, &mut shot, "glimt-klipp-ritar.png");
        assert_eq!(shot.bar_window().unwrap().0.top, 12);
        // White and black behind, with each tool that changes what is painted.
        for (name, shade) in [("vit", 255u8), ("svart", 0)] {
            let mut pic = still(960, 600);
            pic.pixels_mut().chunks_exact_mut(4).for_each(|p| p.copy_from_slice(&[shade, shade, shade, 255]));
            let mut shot = Shot::new(pic, vec![(r(0, 0, 960, 600), 1.0)], vec![], Tool::Copy, (500, 300)).unwrap();
            shot.first(&g);
            shot.change(&g, |s| (s.at, s.stage) = ((500, 300), Stage::Pulling { from: (240, 130), pulled: true }));
            keep(&g, &mut shot, &format!("glimt-klipp-{name}.png"));
        }
        shot.change(&g, |s| (s.at, s.stage, s.tool) = ((300, 300), Stage::Pointing, Tool::Colour));
        assert_eq!(shot.outlined(), None);
        keep(&g, &mut shot, "glimt-klipp-farg.png");
        // Two screens side by side, the second at 180 %.
        let two = vec![(r(0, 0, 960, 600), 1.0), (r(960, 0, 1920, 600), 1.8)];
        let layers = vec![Layer { place: r(1100, 100, 1700, 500), own: false, hidden: false }];
        let mut shot = Shot::new(still(1920, 600), two, layers, Tool::Copy, (1300, 250)).unwrap();
        shot.first(&g);
        keep(&g, &mut shot, "glimt-klipp-tva.png");
        assert_eq!(g.bad_texts.take(), Vec::<String>::new());
        g.hears.set(false);
        // The time on a large screen: the first picture and a move of the frame.
        let mut large = made(2560, 1440, Tool::Copy);
        let began = std::time::Instant::now();
        large.first(&g);
        let first = began.elapsed();
        large.change(&g, |s| (s.at, s.stage) = ((600, 400), Stage::Pulling { from: (300, 200), pulled: true }));
        let began = std::time::Instant::now();
        for step in 1..=100 {
            large.change(&g, |s| s.at = (600 + step * 12, 400 + step * 7));
        }
        println!("2560 x 1440: first picture {first:?}, a move of the frame {:?}", began.elapsed() / 100);
    }
}
