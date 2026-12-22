//! Glimt's own snip: the screen stands still, a frame is pulled, and the piece is copied. The picture is only in memory, and only while the
//! snip is open. The snip has window procedures of its own on Glimt's thread.

use std::cell::RefCell;
use std::ffi::c_void;
use std::sync::Mutex;
use std::time::Duration;

use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, w};

use crate::draw::{Align, Color, Gfx, bright, rect, tone, white};
use crate::lang::t;
use crate::{shell, sys, wallpaper};

const PULL: f32 = 4.0; // units: less than this is a click
const DIB: u32 = 8; // CF_DIB
/// The magnifier, in units, and so many points of the screen across.
const GLASS: (f32, f32) = (126.0, 166.0);
const CELLS: usize = 11;
/// The plates of the label and the magnifier are dark, whatever the style: they lie on any picture.
const PLATE: Color = Color { r: 0.05, g: 0.055, b: 0.07, a: 0.88 };

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tool {
    Copy,
}

/// What the island says when the piece has been taken.
pub enum Done {
    Copied(bool, i32, i32),
}

pub static DONE: Mutex<Option<Done>> = Mutex::new(None);

/// What a press asks for, once a frame has been taken.
enum Job {
    /// The block for the clipboard, and the size of the picture.
    Copy(isize, i32, i32),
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

/// The window at a point: the topmost. None over the desktop and over Glimt's own parts.
fn pick(layers: &[Layer], at: (i32, i32)) -> Option<usize> {
    layers.iter().position(|l| inside(&l.place, at)).filter(|&i| !layers[i].own)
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

/// Where the label of a piece stands: above its top left corner, else inside it, and never on what it must avoid.
fn label_place(piece: RECT, (wide, high): (i32, i32), screen: RECT, gap: i32, avoid: &[RECT]) -> RECT {
    let along = |x: i32| x.min(screen.right - wide).max(screen.left);
    let at = |x: i32, y: i32| RECT { left: along(x), top: y, right: along(x) + wide, bottom: y + high };
    let above = avoid.iter().map(|a| at(piece.left, a.top - gap - high));
    let places: Vec<RECT> = [at(piece.left, piece.top - gap - high), at(piece.left + gap, piece.top + gap)].into_iter().chain(above).collect();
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

/// The picture, its two copies and what was where when it was taken. No windows, so that a test can paint a made-up one.
struct Shot {
    /// Never painted on.
    still: Dib,
    /// What the overlay shows.
    shown: Dib,
    screens: Vec<(RECT, f32)>,
    layers: Vec<Layer>,
    tool: Tool,
    /// How round the corners of the two plates are.
    round: f32,
    stage: Stage,
    /// The pointer, in the places of the picture.
    at: (i32, i32),
}

impl Shot {
    fn new(still: Dib, screens: Vec<(RECT, f32)>, layers: Vec<Layer>, tool: Tool, at: (i32, i32)) -> Option<Shot> {
        let shown = Dib::new(still.wide, still.high)?;
        Some(Shot { still, shown, screens, layers, tool, round: 7.0, stage: Stage::Pointing, at })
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
        Some((text, label_place(piece, size, screen, (6.0 * scale).round() as i32, &[])))
    }

    /// Where the magnifier stands.
    fn glass(&self, g: &Gfx) -> Option<RECT> {
        let (screen, scale) = self.screen(self.at);
        let size = ((GLASS.0 * scale).round() as i32, (GLASS.1 * scale).round() as i32);
        let avoid: Vec<RECT> = self.label(g).map(|l| l.1).into_iter().collect();
        Some(glass_place(self.at, size, screen, (18.0 * scale).round() as i32, &avoid))
    }

    fn bright(&self) -> Option<RECT> {
        match self.stage {
            Stage::Pulling { from, pulled: true } => Some(frame(from, self.at, (self.still.wide, self.still.high))),
            _ => None,
        }
    }

    /// What has a frame: the pulled piece, or the window under the pointer.
    fn outlined(&self) -> Option<(RECT, bool)> {
        self.bright().map(|r| (r, false)).or_else(|| {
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

    /// Everything that is painted over the picture.
    fn elements(&self, g: &Gfx) -> Vec<RECT> {
        self.edges().into_iter().chain(self.label(g).map(|l| l.1)).chain(self.glass(g)).collect()
    }

    /// The overlay things, painted into the piece `r` of `shown`.
    fn overlay(&self, g: &Gfx, r: RECT) {
        g.smaller(-r.left as f32, -r.top as f32, 1.0, || {
            let area = |p: RECT| rect(p.left as f32, p.top as f32, (p.right - p.left) as f32, (p.bottom - p.top) as f32);
            if let Some((piece, _)) = self.outlined() {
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
            if let Some((text, place)) = self.label(g) {
                let scale = self.scale((place.left, place.top));
                plate(place, scale);
                g.text(&text, area(place), 12.0 * scale, 600, Align::Center, bright(0.97));
            }
            if let Some(place) = self.glass(g) {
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

    /// The picture in `r`, dimmed outside the bright piece.
    fn restore(&mut self, r: RECT) {
        let Some(r) = common(r, self.all()) else { return };
        let bright = self.bright().and_then(|b| common(b, r));
        let wide = self.still.wide as usize;
        let (still, shown) = (self.still.pixels(), self.shown.pixels_mut());
        for y in r.top..r.bottom {
            let span = |left: i32, right: i32| (y as usize * wide + left as usize) * 4..(y as usize * wide + right as usize) * 4;
            let (clear_from, clear_to) = bright.filter(|b| y >= b.top && y < b.bottom).map_or((r.right, r.right), |b| (b.left, b.right));
            for (from, to) in [(r.left, clear_from), (clear_to, r.right)] {
                let range = span(from, to);
                // 0.55 of each colour, as black at 0.45 over it.
                shown[range.clone()].iter_mut().zip(&still[range]).for_each(|(to, from)| *to = ((*from as u32 * 141) >> 8) as u8);
            }
            let range = span(clear_from, clear_to);
            shown[range.clone()].copy_from_slice(&still[range]);
        }
    }

    /// Paints these pieces of `shown` anew.
    fn paint(&mut self, g: &Gfx, pieces: &[RECT]) {
        for &piece in pieces {
            let Some(piece) = common(piece, self.all()) else { continue };
            self.restore(piece);
            if self.elements(g).iter().any(|e| common(*e, piece).is_some()) {
                _ = g.onto(self.shown.dc, piece, |g| self.overlay(g, piece));
            }
        }
    }

    /// The first picture: all of it dimmed, then what lies on it.
    fn first(&mut self, g: &Gfx) {
        self.restore(self.all());
        let elements = self.elements(g);
        self.paint(g, &elements);
    }

    /// Changes something, and says which pieces that painted anew.
    fn change(&mut self, g: &Gfx, edit: impl FnOnce(&mut Shot)) -> Vec<RECT> {
        let before = (self.bright(), self.outlined(), self.at, self.tool);
        let mut pieces = self.elements(g);
        edit(self);
        if before == (self.bright(), self.outlined(), self.at, self.tool) {
            return vec![];
        }
        pieces.extend(changed(before.0, self.bright()));
        pieces.extend(self.elements(g));
        self.paint(g, &pieces);
        pieces
    }

    /// The piece that a release of the button takes, if any.
    fn released(&self) -> Option<RECT> {
        matches!(self.stage, Stage::Pulling { .. }).then(|| self.outlined().map(|o| o.0))?
    }
}

// ---------- the windows ----------

struct Snip {
    window: HWND,
    /// Glimt's own window, which hears what was done.
    home: HWND,
    /// Gets the keyboard back.
    back: HWND,
    hooks: [HWINEVENTHOOK; 2],
    shot: Shot,
}

thread_local! {
    static SNIP: RefCell<Option<Snip>> = const { RefCell::new(None) };
}

/// Nothing may be borrowed while Windows is called, because it comes back into the window procedure.
fn with_snip<R>(run: impl FnOnce(&mut Snip) -> R) -> Option<R> {
    SNIP.with(|cell| cell.try_borrow_mut().ok()?.as_mut().map(run))
}

/// Whether this window is the snip.
pub fn is(window: HWND) -> bool {
    !window.is_invalid() && with_snip(|s| s.window == window) == Some(true)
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
        SNIP.set(Some(Snip { window, home, back, hooks: Default::default(), shot }));
        _ = ShowWindow(window, SW_SHOW);
        _ = UpdateWindow(window);
        shell::take_keyboard(window);
        // Whatever comes to the front, the lock screen included, ends it, also if the keyboard never came here.
        let hooks = [EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_DESKTOPSWITCH].map(|event| SetWinEventHook(event, event, None, Some(on_front), 0, 0, WINEVENT_OUTOFCONTEXT));
        with_snip(|s| s.hooks = hooks);
    }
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

/// Takes the piece and does what the lit tile says, on a thread of its own: the clipboard may have to be waited for.
fn take(piece: RECT) {
    let Some(Some((job, home))) = with_snip(|s| s.shot.job(piece).map(|job| (job, s.home.0 as isize))) else {
        end(true);
        DONE.lock().unwrap().replace(Done::Copied(false, 0, 0));
        return;
    };
    end(true);
    std::thread::spawn(move || {
        let done = match job {
            Job::Copy(block, wide, high) => Done::Copied(put_on_clipboard(block, DIB), wide, high),
        };
        *DONE.lock().unwrap() = Some(done);
        _ = unsafe { PostMessageW(Some(HWND(home as _)), crate::SNIP_DONE, WPARAM(0), LPARAM(0)) };
    });
}

impl Shot {
    fn job(&self, piece: RECT) -> Option<Job> {
        let (wide, high) = (piece.right - piece.left, piece.bottom - piece.top);
        match self.tool {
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
                    dib(std::slice::from_raw_parts_mut(start, size), self.still.pixels(), self.still.wide, piece);
                    _ = GlobalUnlock(block);
                    Some(Job::Copy(block.0 as isize, wide, high))
                }
            }
        }
    }
}

/// Another program may hold the clipboard for a moment.
fn put_on_clipboard(block: isize, format: u32) -> bool {
    let block = HGLOBAL(block as *mut c_void);
    unsafe {
        let open = (0..10).any(|_| OpenClipboard(None).is_ok() || { std::thread::sleep(Duration::from_millis(20)); false });
        let put = open && EmptyClipboard().is_ok() && SetClipboardData(format, Some(HANDLE(block.0))).is_ok();
        if open {
            _ = CloseClipboard();
        }
        if !put {
            _ = GlobalFree(Some(block));
        }
        put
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
            update(|shot| (shot.at, shot.stage) = (point, Stage::Pulling { from: point, pulled: false }));
        }
        WM_MOUSEMOVE => update(|shot| {
            shot.at = point;
            if let Stage::Pulling { from, pulled } = shot.stage {
                let least = PULL * shot.scale(from);
                let far = (point.0 - from.0).abs() as f32 >= least || (point.1 - from.1).abs() as f32 >= least;
                shot.stage = Stage::Pulling { from, pulled: pulled || far };
            }
        }),
        WM_LBUTTONUP => {
            update(|shot| shot.at = point);
            let piece = with_snip(|s| s.shot.released()).flatten();
            _ = unsafe { ReleaseCapture() };
            match piece {
                Some(piece) => take(piece),
                None => update(|shot| shot.stage = Stage::Pointing),
            }
        }
        WM_RBUTTONUP => end(true),
        // Esc goes back one step. Alt and the Windows key are on their way to something else.
        WM_KEYDOWN if wparam.0 == VK_ESCAPE.0 as usize => {
            if with_snip(|s| s.shot.stage != Stage::Pointing) == Some(true) {
                _ = unsafe { ReleaseCapture() };
                update(|shot| shot.stage = Stage::Pointing);
            } else {
                end(true);
            }
        }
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
        assert_eq!(glass_place((100, 100), (126, 166), screen, 18, &[]), r(118, 118, 244, 284));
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
        shot.change(&g, |s| s.at = (120, 110));
        let pieces = shot.shown.pixels().to_vec();
        shot.first(&g);
        assert!(pieces == shot.shown.pixels(), "painting only what changed gives the same picture as painting it all");
    }

    fn save(g: &Gfx, shot: &Shot, file: &str) {
        crate::draw::save_png(&g.images, file, shot.shown.wide as u32, shot.shown.high as u32, shot.shown.pixels()).unwrap();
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
        save(&g, &shot, "glimt-klipp.png");
        shot.change(&g, |s| (s.at, s.stage) = ((800, 500), Stage::Pulling { from: (240, 130), pulled: true }));
        save(&g, &shot, "glimt-klipp-drar.png");
        shot.change(&g, |s| (s.at, s.stage) = ((700, 300), Stage::Pointing));
        save(&g, &shot, "glimt-klipp-skyddat.png");
        // The pointer and the frame against every edge and corner.
        for (name, x, y) in [("uppe-vanster", 0, 0), ("uppe-hoger", 959, 0), ("nere-vanster", 0, 599), ("nere-hoger", 959, 599), ("uppe", 480, 0), ("nere", 480, 599), ("vanster", 0, 300), ("hoger", 959, 300)] {
            shot.change(&g, |s| (s.at, s.stage) = ((x, y), Stage::Pulling { from: (480, 300), pulled: true }));
            save(&g, &shot, &format!("glimt-klipp-kant-{name}.png"));
            shot.change(&g, |s| (s.at, s.stage) = ((x, y), Stage::Pointing));
        }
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
