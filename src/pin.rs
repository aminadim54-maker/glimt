//! A small live picture of a window that stays on top. Windows draws it (DWM), so no pixels are read or kept.
//! A piece taken with the snip stays on top the same way, as a still picture that is only in memory.
//! The pins have their own window procedure on Glimt's thread and never touch what `Glimt` holds.

use std::cell::RefCell;
use std::ffi::c_void;
use std::path::{Path, PathBuf};

use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent, VK_ESCAPE};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, w};

use crate::draw::Picture;
use crate::{shell, sys};

/// A fifth takes the place of the oldest.
const MOST: usize = 4;
const WIDE: i32 = 480;
const CLOSEST: f32 = 8.0;
/// The smallest side, the edge that resizes and the cross, in units of a screen at 100 %.
const SMALLEST: i32 = 90;
const EDGE: i32 = 7;
const CROSS: i32 = 26;
const WATCH: usize = 1;
const LEFT_THE_WINDOW: u32 = 0x02A3; // WM_MOUSELEAVE

#[derive(Clone, Copy)]
struct Pin {
    window: HWND,
    source: HWND,
    cross: HWND,
    picture: isize,
    /// The bitmap of a still piece, which has no source. 0 for a live pin.
    still: isize,
    /// Size of the source, as DWM tells it.
    size: (i32, i32),
    zoom: f32,
    /// The middle of what shows, in parts of the source.
    centre: (f32, f32),
    /// What a button pulls: the right one the picture, the left one the window. Where the pointer was and, for the window, where it was.
    pull: Option<(bool, POINT, POINT)>,
}

thread_local! {
    static PINS: RefCell<Vec<Pin>> = const { RefCell::new(Vec::new()) };
}

// ---------- the sums ----------

/// The middle held so that the piece stays inside the source.
fn held((x, y): (f32, f32), zoom: f32) -> (f32, f32) {
    let half = 0.5 / zoom.max(1.0);
    (x.max(half).min(1.0 - half), y.max(half).min(1.0 - half))
}

/// The piece of a source of this size that shows. Empty if the source is.
fn piece((wide, high): (i32, i32), zoom: f32, centre: (f32, f32)) -> RECT {
    if wide <= 0 || high <= 0 {
        return RECT::default();
    }
    let zoom = zoom.max(1.0).min(CLOSEST);
    let (x, y) = held(centre, zoom);
    let along = |whole: i32, middle: f32| {
        let part = ((whole as f32 / zoom).round() as i32).max(1).min(whole);
        let from = ((middle * whole as f32 - part as f32 / 2.0).round() as i32).max(0).min(whole - part);
        (from, from + part)
    };
    let ((left, right), (top, bottom)) = (along(wide, x), along(high, y));
    RECT { left, top, right, bottom }
}

/// The wheel turned `notches` over the point at these parts of the pin: it stays where it is while the rest comes closer.
fn zoomed(zoom: f32, centre: (f32, f32), at: (f32, f32), notches: f32) -> (f32, (f32, f32)) {
    let new = (zoom * 1.25f32.powf(notches)).max(1.0).min(CLOSEST);
    let along = |middle: f32, at: f32| middle + (at - 0.5) / zoom - (at - 0.5) / new;
    (new, held((along(centre.0, at.0), along(centre.1, at.1)), new))
}

/// The height for each unit of width. Extreme shapes are bounded, or one side would vanish.
fn shape((wide, high): (i32, i32)) -> f32 {
    if wide <= 0 || high <= 0 { 1.0 } else { (high as f32 / wide as f32).max(0.1).min(10.0) }
}

/// What a pulled edge (`WMSZ_…`) gives, with the shape kept and neither side under `smallest`. The other side or corner stands still.
fn shaped(r: RECT, edge: u32, shape: f32, smallest: i32) -> RECT {
    let wide = if edge == WMSZ_TOP || edge == WMSZ_BOTTOM { (r.bottom - r.top) as f32 / shape } else { (r.right - r.left) as f32 };
    let least = (smallest as f32).max(smallest as f32 / shape);
    let wide = wide.max(least).round() as i32;
    let high = (wide as f32 * shape).round() as i32;
    let left = if matches!(edge, WMSZ_LEFT | WMSZ_TOPLEFT | WMSZ_BOTTOMLEFT) { r.right - wide } else { r.left };
    let top = if matches!(edge, WMSZ_TOP | WMSZ_TOPLEFT | WMSZ_TOPRIGHT) { r.bottom - high } else { r.top };
    RECT { left, top, right: left + wide, bottom: top + high }
}

/// The first corner of the work area where no other pin is: bottom right, top right, bottom left, top left.
fn corner(area: RECT, (wide, high): (i32, i32), gap: i32, taken: &[RECT]) -> (i32, i32) {
    let (left, top, right, bottom) = (area.left + gap, area.top + gap, area.right - gap - wide, area.bottom - gap - high);
    let corners = [(right, bottom), (right, top), (left, bottom), (left, top)];
    *corners.iter().find(|(x, y)| taken.iter().all(|t| x + wide <= t.left || *x >= t.right || y + high <= t.top || *y >= t.bottom)).unwrap_or(&corners[0])
}

// ---------- the windows ----------

fn pins() -> Vec<Pin> {
    PINS.with_borrow(Clone::clone)
}

/// The pin that is this window, or has it as its cross.
fn find(window: HWND) -> Option<Pin> {
    PINS.with_borrow(|pins| pins.iter().find(|p| p.window == window || p.cross == window).copied())
}

/// Nothing may be borrowed while Windows is called, because it comes back into the window procedure.
fn keep(pin: Pin) {
    PINS.with_borrow_mut(|pins| pins.iter_mut().filter(|p| p.window == pin.window).for_each(|p| *p = pin));
}

/// Whether this window is one of the pins.
pub fn is(window: HWND) -> bool {
    !window.is_invalid() && find(window).is_some()
}

fn source_size(picture: isize) -> Option<(i32, i32)> {
    unsafe { DwmQueryThumbnailSourceSize(picture) }.ok().filter(|s| s.cx > 0 && s.cy > 0).map(|s| (s.cx, s.cy))
}

fn scaled(window: HWND, units: i32) -> i32 {
    units * unsafe { GetDpiForWindow(window) }.max(96) as i32 / 96
}

fn bounds(window: HWND) -> RECT {
    let mut r = RECT::default();
    _ = unsafe { GetWindowRect(window, &mut r) };
    r
}

/// Pins a window that is in the taskbar. A test opens nothing.
pub fn open(source: HWND) {
    if cfg!(test) || !shell::app_windows().iter().any(|w| w.0 == source) {
        return;
    }
    pin_window(source);
}

/// A fifth takes the place of the oldest, live or still.
fn make_room(source: HWND) {
    let old = pins();
    // The same window again takes the place of its own. Stills have no window, so each is one more.
    let spare = old.iter().find(|p| !source.is_invalid() && p.source == source).or_else(|| (old.len() >= MOST).then(|| &old[0]));
    if let Some(spare) = spare {
        _ = unsafe { DestroyWindow(spare.window) };
    }
}

/// The window of a pin and its cross, both hidden, and the work area that they belong to. `near` chooses the screen.
fn windows(near: RECT) -> Option<(HWND, HWND, RECT)> {
    unsafe {
        let instance: HINSTANCE = GetModuleHandleW(None).map(Into::into).unwrap_or_default();
        let class = WNDCLASSW { style: CS_DBLCLKS, lpfnWndProc: Some(on_message), hInstance: instance, lpszClassName: w!("GlimtPin"), hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(), hbrBackground: HBRUSH(GetStockObject(BLACK_BRUSH).0), ..Default::default() };
        RegisterClassW(&class); // fails after the first time, which is fine
        let mut monitor = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        if !GetMonitorInfoW(MonitorFromRect(&near, MONITOR_DEFAULTTONEAREST), &mut monitor).as_bool() {
            return None;
        }
        let area = monitor.rcWork;
        // A frame that nobody sees (`WM_NCCALCSIZE`) lets Windows do the resizing. It starts on its screen, for its scale.
        let window = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW, w!("GlimtPin"), w!("Glimt"), WS_POPUP | WS_THICKFRAME, area.left, area.top, WIDE, WIDE, None, None, Some(instance), None).ok()?;
        let round = DWMWCP_ROUND;
        _ = DwmSetWindowAttribute(window, DWMWA_WINDOW_CORNER_PREFERENCE, &round as *const _ as *const c_void, 4);
        let cross = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, w!("GlimtPin"), None, WS_POPUP, 0, 0, scaled(window, CROSS), scaled(window, CROSS), Some(window), None, Some(instance), None).unwrap_or_default();
        _ = DwmSetWindowAttribute(cross, DWMWA_WINDOW_CORNER_PREFERENCE, &round as *const _ as *const c_void, 4);
        Some((window, cross, area))
    }
}

/// Where a pin of this shape goes: large, in a free corner of the work area.
fn in_a_corner(window: HWND, area: RECT, size: (i32, i32)) -> RECT {
    let shape = shape(size);
    let wide = (scaled(window, WIDE) as f32).min((area.right - area.left) as f32 * 0.8).min((area.bottom - area.top) as f32 * 0.8 / shape);
    let box_size = (wide as i32, (wide * shape) as i32);
    let taken: Vec<RECT> = pins().iter().map(|p| bounds(p.window)).collect();
    let (left, top) = corner(area, box_size, scaled(window, 16), &taken);
    RECT { left, top, right: left + box_size.0, bottom: top + box_size.1 }
}

/// Puts the pin where it goes, shows it and remembers it.
fn put_up(pin: Pin, at: RECT) {
    PINS.with_borrow_mut(|pins| pins.push(pin));
    _ = unsafe { SetWindowPos(pin.window, Some(HWND_TOPMOST), at.left, at.top, at.right - at.left, at.bottom - at.top, SWP_NOACTIVATE | SWP_FRAMECHANGED) };
    _ = unsafe { ShowWindow(pin.window, SW_SHOWNOACTIVATE) };
    paint_picture(pin.window);
}

/// The pin itself, for any window.
fn pin_window(source: HWND) {
    make_room(source);
    let Some((window, cross, area)) = windows(bounds(source)) else { return };
    let Some((picture, size)) = unsafe { DwmRegisterThumbnail(window, source) }.ok().and_then(|picture| Some((picture, source_size(picture)?))) else {
        _ = unsafe { DestroyWindow(window) };
        return;
    };
    put_up(Pin { window, source, cross, picture, still: 0, size, zoom: 1.0, centre: (0.5, 0.5), pull: None }, in_a_corner(window, area, size));
    unsafe { SetTimer(Some(window), WATCH, 1000, None) };
}

/// Beside its own place, so that it is seen to have left the screen behind: 12 units down and right, or up and left where
/// there is no room, inside the work area.
/// None when it is too large for that.
fn beside(cut: RECT, area: RECT, step: i32) -> Option<RECT> {
    let (wide, high) = (cut.right - cut.left, cut.bottom - cut.top);
    if wide * 10 > (area.right - area.left) * 6 || high * 10 > (area.bottom - area.top) * 6 {
        return None;
    }
    let beside = |from: i32, first: i32, last: i32| if from + step <= last { from + step } else { (from - step).min(last) }.max(first);
    let (left, top) = (beside(cut.left, area.left, area.right - wide), beside(cut.top, area.top, area.bottom - high));
    Some(RECT { left, top, right: left + wide, bottom: top + high })
}

/// Puts a piece of the screen on top, beside `cut`, where it was taken. One that was there `before` stands there again. A test opens nothing.
pub fn open_still(picture: Picture, cut: RECT, before: bool) {
    if cfg!(test) {
        return;
    }
    make_room(HWND::default());
    let size = (picture.width as i32, picture.height as i32);
    let Some((window, cross, area)) = windows(cut) else { return };
    let Some(still) = still_bitmap(&picture) else {
        _ = unsafe { DestroyWindow(window) };
        return;
    };
    let at = if before { cut } else { beside(cut, area, scaled(window, 12)).unwrap_or_else(|| in_a_corner(window, area, size)) };
    let pin = Pin { window, source: HWND::default(), cross, picture: 0, still: still.0 as isize, size, zoom: 1.0, centre: (0.5, 0.5), pull: None };
    put_up(pin, at);
    show_cross(pin, true); // or it looks like a part of the screen that eats clicks
}

fn left_file(folder: &Path, n: usize) -> PathBuf {
    folder.join(format!("pin-{n}.raw"))
}

/// The pictures of the still pieces are nowhere else, so a Glimt that is started in the place of this one gets them: the pixels in
/// files, and where they stand in the arguments that this gives.
pub fn leave_stills(folder: &Path) -> Vec<String> {
    let mut said = vec![];
    for (n, pin) in pins().iter().filter(|pin| pin.still != 0).enumerate() {
        let mut about = BITMAP::default();
        unsafe { GetObjectW(HGDIOBJ(pin.still as *mut c_void), size_of::<BITMAP>() as i32, Some(&mut about as *mut _ as *mut c_void)) };
        if about.bmBits.is_null() {
            continue;
        }
        // SAFETY: `still_bitmap` made it this large, and it goes with its pin.
        let pixels = unsafe { std::slice::from_raw_parts(about.bmBits as *const u8, pin.size.0 as usize * pin.size.1 as usize * 4) };
        if std::fs::write(left_file(folder, n), pixels).is_ok() {
            let at = bounds(pin.window);
            said.push(format!("--pin={n},{},{},{},{},{},{}", pin.size.0, pin.size.1, at.left, at.top, at.right, at.bottom));
        }
    }
    said
}

/// What the Glimt before this one left, and where each piece stood. No file stays behind, not even one that nobody asked for.
pub fn take_stills(folder: &Path, arguments: &[String]) -> Vec<(Picture, RECT)> {
    (0..MOST).filter_map(|n| {
        let pixels = std::fs::read(left_file(folder, n)).ok()?;
        _ = std::fs::remove_file(left_file(folder, n));
        let said = arguments.iter().find_map(|a| a.strip_prefix(&format!("--pin={n},")))?;
        let numbers: Vec<i32> = said.split(',').filter_map(|number| number.parse().ok()).collect();
        let [width, height, left, top, right, bottom] = numbers[..] else { return None };
        let (width, height) = (u32::try_from(width).ok()?, u32::try_from(height).ok()?);
        let whole = !pixels.is_empty() && pixels.len() == width as usize * height as usize * 4;
        whole.then_some((Picture { width, height, pixels }, RECT { left, top, right, bottom }))
    }).collect()
}

fn still_bitmap(picture: &Picture) -> Option<HBITMAP> {
    let mut bits: *mut c_void = std::ptr::null_mut();
    let bitmap = unsafe { CreateDIBSection(None, &sys::top_down_bitmap(picture.width as i32, picture.height as i32), DIB_RGB_COLORS, &mut bits, None, 0) }.ok()?;
    // SAFETY: the bitmap is as large as the pixels.
    unsafe { std::ptr::copy_nonoverlapping(picture.pixels.as_ptr(), bits as *mut u8, picture.pixels.len()) };
    Some(bitmap)
}

/// The piece of a still that shows, over the whole pin.
fn paint_still(window: HWND, pin: Pin) {
    unsafe {
        let mut paint = PAINTSTRUCT::default();
        let dc = BeginPaint(window, &mut paint);
        let mut client = RECT::default();
        _ = GetClientRect(window, &mut client);
        let from = piece(pin.size, pin.zoom, pin.centre);
        let memory = CreateCompatibleDC(Some(dc));
        let before = SelectObject(memory, HGDIOBJ(pin.still as *mut c_void));
        SetStretchBltMode(dc, HALFTONE);
        _ = StretchBlt(dc, 0, 0, client.right, client.bottom, Some(memory), from.left, from.top, from.right - from.left, from.bottom - from.top, SRCCOPY);
        SelectObject(memory, before);
        _ = DeleteDC(memory);
        _ = EndPaint(window, &paint);
    }
}

/// The piece of the source over the whole pin.
fn paint_picture(window: HWND) {
    let Some(pin) = find(window) else { return };
    if pin.still != 0 {
        _ = unsafe { InvalidateRect(Some(window), None, false) };
        return;
    }
    let mut client = RECT::default();
    _ = unsafe { GetClientRect(window, &mut client) };
    let look = DWM_THUMBNAIL_PROPERTIES { dwFlags: DWM_TNP_RECTDESTINATION | DWM_TNP_RECTSOURCE | DWM_TNP_OPACITY | DWM_TNP_VISIBLE, rcDestination: client, rcSource: piece(pin.size, pin.zoom, pin.centre), opacity: 255, fVisible: BOOL(1), ..Default::default() };
    _ = unsafe { DwmUpdateThumbnailProperties(pin.picture, &look) };
}

/// The cross at the top right shows while the pointer is over the pin. Windows of its own, since the picture covers all that is painted in the pin.
fn show_cross(pin: Pin, show: bool) {
    let r = bounds(pin.window);
    let (side, gap) = (scaled(pin.window, CROSS), scaled(pin.window, EDGE + 1));
    unsafe {
        if show {
            _ = SetWindowPos(pin.cross, Some(HWND_TOPMOST), r.right - side - gap, r.top + gap, side, side, SWP_NOACTIVATE | SWP_SHOWWINDOW);
        } else {
            _ = ShowWindow(pin.cross, SW_HIDE);
        }
    }
}

fn pointer_inside(window: HWND) -> bool {
    let (r, mut at) = (bounds(window), POINT::default());
    _ = unsafe { GetCursorPos(&mut at) };
    at.x >= r.left && at.x < r.right && at.y >= r.top && at.y < r.bottom
}

fn paint_cross(window: HWND) {
    unsafe {
        let mut paint = PAINTSTRUCT::default();
        let dc = BeginPaint(window, &mut paint);
        let mut r = RECT::default();
        _ = GetClientRect(window, &mut r);
        let font = CreateFontW(r.bottom / 2, 0, 0, 0, 400, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY, 0, w!("Segoe Fluent Icons"));
        let before = SelectObject(dc, font.into());
        SetTextColor(dc, COLORREF(0x00FF_FFFF));
        SetBkMode(dc, TRANSPARENT);
        DrawTextW(dc, &mut [0xE711], &mut r, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
        SelectObject(dc, before);
        _ = DeleteObject(font.into());
        _ = EndPaint(window, &paint);
    }
}

fn point(lparam: LPARAM) -> (i32, i32) {
    (lparam.0 as i16 as i32, (lparam.0 >> 16) as i16 as i32)
}

unsafe extern "system" fn on_message(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let pin = find(window);
    if let Some(pin) = pin.filter(|p| p.cross == window) {
        match message {
            WM_PAINT => paint_cross(window),
            WM_LBUTTONUP => _ = unsafe { DestroyWindow(pin.window) },
            _ => return unsafe { DefWindowProcW(window, message, wparam, lparam) },
        }
        return LRESULT(0);
    }
    match message {
        WM_NCCALCSIZE if wparam.0 != 0 => return LRESULT(0), // all of the window is picture
        WM_NCACTIVATE => return LRESULT(1),                  // or a frame is painted when another takes the keyboard
        _ => {}
    }
    let Some(mut pin) = pin else { return unsafe { DefWindowProcW(window, message, wparam, lparam) } };
    // Where the message says that the pointer was: the wheel tells it on the screen, buttons and moves within the window.
    let mut pointer = POINT { x: point(lparam).0, y: point(lparam).1 };
    if message != WM_MOUSEWHEEL {
        _ = unsafe { ClientToScreen(window, &mut pointer) };
    }
    let r = bounds(window);
    match message {
        WM_PAINT if pin.still != 0 => paint_still(window, pin),
        WM_ERASEBKGND if pin.still != 0 => return LRESULT(1),
        WM_NCHITTEST => {
            let ((x, y), edge) = (point(lparam), scaled(window, EDGE));
            let (left, right, top, bottom) = (x < r.left + edge, x >= r.right - edge, y < r.top + edge, y >= r.bottom - edge);
            let hit = match (left, right, top, bottom) {
                (true, _, true, _) => HTTOPLEFT,
                (_, true, true, _) => HTTOPRIGHT,
                (true, _, _, true) => HTBOTTOMLEFT,
                (_, true, _, true) => HTBOTTOMRIGHT,
                (true, ..) => HTLEFT,
                (_, true, ..) => HTRIGHT,
                (_, _, true, _) => HTTOP,
                (_, _, _, true) => HTBOTTOM,
                _ => HTCLIENT,
            };
            return LRESULT(hit as isize);
        }
        WM_SIZING => {
            let rect = unsafe { &mut *(lparam.0 as *mut RECT) };
            *rect = shaped(*rect, wparam.0 as u32, shape(pin.size), scaled(window, SMALLEST));
            return LRESULT(1);
        }
        WM_SIZE => {
            paint_picture(window);
            if unsafe { IsWindowVisible(pin.cross) }.as_bool() {
                show_cross(pin, true);
            }
        }
        WM_LBUTTONDOWN | WM_RBUTTONDOWN => {
            pin.pull = Some((message == WM_RBUTTONDOWN, pointer, POINT { x: r.left, y: r.top }));
            keep(pin);
            _ = unsafe { SetCapture(window) };
        }
        WM_MOUSEMOVE => {
            let mut track = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: window, dwHoverTime: 0 };
            _ = unsafe { TrackMouseEvent(&mut track) };
            if !unsafe { IsWindowVisible(pin.cross) }.as_bool() {
                show_cross(pin, true);
            }
            match pin.pull {
                Some((false, from, at)) => {
                    _ = unsafe { SetWindowPos(window, None, at.x + pointer.x - from.x, at.y + pointer.y - from.y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE) };
                    show_cross(pin, true);
                }
                Some((true, from, at)) => {
                    let part = |moved: i32, across: i32| moved as f32 / across.max(1) as f32 / pin.zoom;
                    pin.centre = held((pin.centre.0 - part(pointer.x - from.x, r.right - r.left), pin.centre.1 - part(pointer.y - from.y, r.bottom - r.top)), pin.zoom);
                    pin.pull = Some((true, pointer, at));
                    keep(pin);
                    paint_picture(window);
                }
                None => {}
            }
        }
        WM_LBUTTONUP | WM_RBUTTONUP => _ = unsafe { ReleaseCapture() },
        WM_CAPTURECHANGED => {
            pin.pull = None;
            keep(pin);
        }
        WM_MOUSEWHEEL => {
            let notches = (wparam.0 >> 16) as i16 as f32 / 120.0;
            let at = ((pointer.x - r.left) as f32 / (r.right - r.left).max(1) as f32, (pointer.y - r.top) as f32 / (r.bottom - r.top).max(1) as f32);
            (pin.zoom, pin.centre) = zoomed(pin.zoom, pin.centre, (at.0.max(0.0).min(1.0), at.1.max(0.0).min(1.0)), notches);
            keep(pin);
            paint_picture(window);
        }
        WM_LBUTTONDBLCLK if pin.still == 0 => shell::show_window(pin.source),
        WM_MBUTTONUP => _ = unsafe { DestroyWindow(window) },
        WM_KEYDOWN if wparam.0 == VK_ESCAPE.0 as usize => _ = unsafe { DestroyWindow(window) },
        LEFT_THE_WINDOW => {
            if !pointer_inside(window) {
                show_cross(pin, false);
            }
        }
        WM_TIMER => {
            // Gone, or hidden away by its program.
            if !unsafe { IsWindow(Some(pin.source)).as_bool() && IsWindowVisible(pin.source).as_bool() } {
                _ = unsafe { DestroyWindow(window) };
                return LRESULT(0);
            }
            if !pointer_inside(window) {
                show_cross(pin, false);
            }
            // A minimised window keeps its picture, and the size that it had.
            if let Some(size) = source_size(pin.picture).filter(|size| *size != pin.size && !unsafe { IsIconic(pin.source) }.as_bool()) {
                pin.size = size;
                keep(pin);
                let wide = r.right - r.left;
                _ = unsafe { SetWindowPos(window, None, 0, 0, wide, (wide as f32 * shape(size)).round() as i32, SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE) };
                paint_picture(window);
            }
        }
        WM_DESTROY => {
            if pin.still == 0 {
                _ = unsafe { DwmUnregisterThumbnail(pin.picture) };
            } else {
                _ = unsafe { DeleteObject(HGDIOBJ(pin.still as *mut c_void)) };
            }
            PINS.with_borrow_mut(|pins| pins.retain(|p| p.window != window));
        }
        _ => return unsafe { DefWindowProcW(window, message, wparam, lparam) },
    }
    LRESULT(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};
    use windows::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetThreadDpiAwarenessContext};

    fn r(left: i32, top: i32, right: i32, bottom: i32) -> RECT {
        RECT { left, top, right, bottom }
    }

    #[test]
    fn the_piece_stays_inside_the_source() {
        assert_eq!(piece((1600, 900), 1.0, (0.9, 0.1)), r(0, 0, 1600, 900));
        assert_eq!(piece((1600, 900), 8.0, (1.0, 1.0)), r(1400, 787, 1600, 900));
        assert_eq!(piece((1600, 900), 80.0, (0.0, 0.0)), r(0, 0, 200, 113));
        assert_eq!(piece((0, 900), 8.0, (0.5, 0.5)), RECT::default());
        assert_eq!(piece((3, 100_000), 8.0, (1.0, 1.0)), r(2, 87_500, 3, 100_000));
    }

    #[test]
    fn the_wheel_zooms_around_the_pointer() {
        let (zoom, centre) = zoomed(1.0, (0.5, 0.5), (1.0, 1.0), 40.0);
        assert!(zoom == 8.0 && piece((800, 800), zoom, centre) == r(700, 700, 800, 800));
        let (zoom, centre) = zoomed(2.0, (0.5, 0.5), (0.25, 0.5), 1.0);
        // What was under the pointer still is.
        assert!((centre.0 - 0.25 / zoom - (0.5 - 0.25 / 2.0)).abs() < 1e-5);
        assert_eq!(zoomed(8.0, centre, (0.0, 0.0), -40.0), (1.0, (0.5, 0.5)));
        assert_eq!(held((f32::NAN, 2.0), 1.0), (0.5, 0.5));
    }

    #[test]
    fn resizing_keeps_the_shape() {
        let start = r(100, 100, 500, 300);
        assert_eq!(shaped(r(100, 100, 700, 300), WMSZ_RIGHT, 0.5, 90), r(100, 100, 700, 400));
        assert_eq!(shaped(r(0, 100, 500, 300), WMSZ_LEFT, 0.5, 90), r(0, 100, 500, 350));
        assert_eq!(shaped(r(300, 200, 500, 300), WMSZ_TOPLEFT, 0.5, 90), r(300, 200, 500, 300));
        assert_eq!(shaped(r(100, 100, 500, 400), WMSZ_BOTTOM, 0.5, 90), r(100, 100, 700, 400));
        for shape in [shape((0, 0)), shape((1, 10_000)), shape((10_000, 1))] {
            for edge in [WMSZ_LEFT, WMSZ_TOP, WMSZ_BOTTOMRIGHT] {
                let out = shaped(r(100, 100, 100, 100), edge, shape, 90);
                let (w, h) = (out.right - out.left, out.bottom - out.top);
                assert!(w >= 90 && h >= 90 && (h as f32 / w as f32 - shape).abs() < 0.01, "{shape} {edge}: {w}x{h}");
            }
        }
        assert_eq!(shaped(start, WMSZ_BOTTOMRIGHT, 0.5, 90), start);
    }

    #[test]
    fn pins_take_free_corners() {
        let area = r(0, 0, 1000, 800);
        assert_eq!(corner(area, (400, 200), 10, &[]), (590, 590));
        assert_eq!(corner(area, (400, 200), 10, &[r(590, 590, 990, 790)]), (590, 10));
        assert_eq!(corner(area, (400, 200), 10, &[area]), (590, 590));
    }

    /// An update starts Glimt again, and the picture of a still piece is nowhere else.
    #[test]
    fn a_still_goes_to_the_next_glimt() {
        let folder = std::env::temp_dir().join(format!("glimt-pin-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let picture = Picture { width: 200, height: 120, pixels: (0..200 * 120 * 4).map(|n| (n % 251) as u8).collect() };
        let at = r(60, 40, 460, 280);
        let (window, cross, _) = windows(at).unwrap();
        _ = unsafe { SetWindowPos(window, None, at.left, at.top, at.right - at.left, at.bottom - at.top, SWP_NOACTIVATE | SWP_NOZORDER) };
        let still = still_bitmap(&picture).unwrap().0 as isize;
        PINS.with_borrow_mut(|pins| pins.push(Pin { window, source: HWND::default(), cross, picture: 0, still, size: (200, 120), zoom: 1.0, centre: (0.5, 0.5), pull: None }));
        let said = leave_stills(&folder);
        _ = unsafe { DestroyWindow(window) };
        assert!(pins().is_empty() && said == ["--pin=0,200,120,60,40,460,280"], "{said:?}");
        // One that nobody asks for, or that is not whole, is thrown away.
        std::fs::write(left_file(&folder, 1), [0; 4]).unwrap();
        std::fs::write(left_file(&folder, 2), [0; 4]).unwrap();
        let taken = take_stills(&folder, &[&["glimt.exe".into(), "--awake=5".into(), "--pin=2,2,2,0,0,9,9".into()], &said[..]].concat());
        assert!(taken.len() == 1 && taken[0].1 == at && taken[0].0.pixels == picture.pixels && (taken[0].0.width, taken[0].0.height) == (200, 120));
        assert!(leave_stills(&folder).is_empty() && take_stills(&folder, &said).is_empty());
        std::fs::remove_dir(&folder).unwrap(); // only when it is empty
    }

    #[test]
    fn a_still_stands_beside_its_own_place() {
        let area = r(0, 0, 1000, 800);
        assert_eq!(beside(r(100, 100, 300, 200), area, 12), Some(r(112, 112, 312, 212)));
        assert_eq!(beside(r(800, 700, 1000, 800), area, 12), Some(r(788, 688, 988, 788)));
        assert_eq!(beside(r(0, 0, 601, 100), area, 12), None, "a large one goes to a corner");
    }

    const COLOURS: [u32; 2] = [0x0000_00E6, 0x0000_C800]; // red on the left, green on the right

    unsafe extern "system" fn two_colours(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        if message != WM_PAINT {
            return unsafe { DefWindowProcW(window, message, wparam, lparam) };
        }
        unsafe {
            let mut paint = PAINTSTRUCT::default();
            let dc = BeginPaint(window, &mut paint);
            let mut r = RECT::default();
            _ = GetClientRect(window, &mut r);
            for (i, colour) in COLOURS.into_iter().enumerate() {
                let brush = CreateSolidBrush(COLORREF(colour));
                let half = RECT { left: r.right / 2 * i as i32, right: r.right / 2 * (i as i32 + 1), ..r };
                FillRect(dc, &half, brush);
                _ = DeleteObject(brush.into());
            }
            _ = EndPaint(window, &paint);
        }
        LRESULT(0)
    }

    /// Takes messages for a while, or until `done`. Says whether it was.
    fn pump(millis: u64, done: impl Fn() -> bool) -> bool {
        let until = Instant::now() + Duration::from_millis(millis);
        loop {
            let mut message = MSG::default();
            while unsafe { PeekMessageW(&mut message, None, 0, 0, PM_REMOVE) }.as_bool() {
                unsafe { DispatchMessageW(&message) };
            }
            if done() {
                return true;
            }
            if Instant::now() > until {
                return false;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    fn send(window: HWND, message: u32, wparam: usize, (x, y): (i32, i32)) {
        unsafe { SendMessageW(window, message, Some(WPARAM(wparam)), Some(LPARAM(((y as u16 as u32) << 16 | x as u16 as u32) as isize))) };
    }

    /// The colour of the screen at these parts of a window.
    fn seen(window: HWND, across: f32) -> u32 {
        let r = bounds(window);
        unsafe {
            let screen = GetDC(None);
            let colour = GetPixel(screen, r.left + ((r.right - r.left) as f32 * across) as i32, (r.top + r.bottom) / 2).0;
            ReleaseDC(None, screen);
            colour
        }
    }

    fn near(a: u32, b: u32) -> bool {
        (0..3).all(|i| ((a >> (8 * i)) as u8).abs_diff((b >> (8 * i)) as u8) < 40)
    }

    fn two_show(window: HWND) -> bool {
        near(seen(window, 0.25), COLOURS[0]) && near(seen(window, 0.75), COLOURS[1])
    }

    fn follows(pin: HWND) -> bool {
        let Some(p) = find(pin) else { return false };
        let (r, mut now) = (bounds(pin), RECT::default());
        _ = unsafe { GetClientRect(p.source, &mut now) };
        // DWM's size of a window is its frame as seen, a little more than its client area.
        ((r.bottom - r.top) as f32 / (r.right - r.left) as f32 - shape(p.size)).abs() < 0.02 && (p.size.0 - now.right).abs() < 40
    }

    /// The pin tried for real, with windows of its own: `cargo test --release pin_for_real -- --ignored --nocapture`.
    /// Messages go only to those, the pointer stays where it is and the keyboard stays with what has it.
    #[test]
    #[ignore = "shows windows on the screen for a few seconds"]
    fn a_pin_for_real() {
        let start = Instant::now();
        unsafe {
            SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            let instance: HINSTANCE = GetModuleHandleW(None).unwrap().into();
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(two_colours), hInstance: instance, lpszClassName: w!("GlimtPinTest"), ..Default::default() });
            let mut area = RECT::default();
            SystemParametersInfoW(SPI_GETWORKAREA, 0, Some(&mut area as *mut _ as *mut c_void), Default::default()).unwrap();
            let sources: Vec<HWND> = (0..5)
                .map(|i| {
                    let window = CreateWindowExW(Default::default(), w!("GlimtPinTest"), w!("Glimt pin test"), WS_OVERLAPPEDWINDOW, area.left + 10 + 40 * i, area.top + 10 + 30 * i, 400, 300, None, None, Some(instance), None).unwrap();
                    _ = ShowWindow(window, SW_SHOWNOACTIVATE);
                    _ = UpdateWindow(window);
                    window
                })
                .collect();
            pump(400, || false);
            let pin_of = |source: HWND| pins().into_iter().find(|p| p.source == source).map(|p| p.window);
            let now = |pin: HWND| find(pin).unwrap();

            // It is there, on top, in the shape of its source, and shows it.
            pin_window(sources[0]);
            let pin = pin_of(sources[0]).expect("no pin");
            assert!(IsWindowVisible(pin).as_bool() && GetWindowLongW(pin, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 != 0);
            assert!(pump(2000, || follows(pin)), "not the shape of the source: {:?} {:?}", bounds(pin), now(pin).size);
            assert!(pump(2000, || two_show(pin)), "shows {:06x} {:06x}", seen(pin, 0.25), seen(pin, 0.75));

            // The wheel, over a point three quarters across.
            let r = bounds(pin);
            let (wide, high) = (r.right - r.left, r.bottom - r.top);
            send(pin, WM_MOUSEWHEEL, 120 << 16, (r.left + wide * 3 / 4, r.top + high / 2));
            let expected = zoomed(1.0, (0.5, 0.5), ((wide * 3 / 4) as f32 / wide as f32, (high / 2) as f32 / high as f32), 1.0);
            assert_eq!((now(pin).zoom, now(pin).centre), expected);
            // The right button pulls the picture.
            let before = now(pin).centre;
            send(pin, WM_RBUTTONDOWN, 0, (100, 60));
            send(pin, WM_MOUSEMOVE, 0, (110, 60));
            pump(100, || false); // the pointer is elsewhere, so Windows says at once that it left
            assert!(now(pin).pull.is_some(), "leaving ended the pull");
            send(pin, WM_RBUTTONUP, 0, (110, 60));
            let wanted = held((before.0 - 10.0 / wide as f32 / 1.25, before.1), 1.25);
            assert!(now(pin).pull.is_none() && (now(pin).centre.0 - wanted.0).abs() < 1e-4 && (now(pin).centre.1 - wanted.1).abs() < 1e-4, "{:?} {wanted:?}", now(pin).centre);
            // The left one pulls the window.
            send(pin, WM_LBUTTONDOWN, 0, (100, 60));
            send(pin, WM_MOUSEMOVE, 0, (70, 40));
            send(pin, WM_LBUTTONUP, 0, (100, 60));
            let moved = bounds(pin);
            assert_eq!((moved.left, moved.top, moved.right - moved.left), (r.left - 30, r.top - 20, wide));
            // Resizing keeps the shape.
            let mut pulled = RECT { right: moved.right + 100, ..moved };
            SendMessageW(pin, WM_SIZING, Some(WPARAM(WMSZ_RIGHT as usize)), Some(LPARAM(&mut pulled as *mut _ as isize)));
            assert_eq!(pulled, shaped(RECT { right: moved.right + 100, ..moved }, WMSZ_RIGHT, shape(now(pin).size), scaled(pin, SMALLEST)));

            // The source grows and the pin follows.
            SetWindowPos(sources[0], None, 0, 0, 600, 280, SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE).unwrap();
            let size = now(pin).size;
            assert!(pump(2000, || find(pin).is_some_and(|p| p.size != size) && follows(pin)), "did not follow: {:?}", now(pin).size);

            // Hidden away, then destroyed.
            _ = ShowWindow(sources[0], SW_HIDE);
            assert!(pump(2000, || pins().is_empty()) && !IsWindow(Some(pin)).as_bool(), "hidden");
            pin_window(sources[1]);
            let pin = pin_of(sources[1]).unwrap();
            DestroyWindow(sources[1]).unwrap();
            assert!(pump(2000, || pins().is_empty()) && !IsWindow(Some(pin)).as_bool(), "destroyed");

            // A minimised window gives a useful picture too, and takes no keyboard.
            _ = ShowWindow(sources[2], SW_SHOWMINNOACTIVE);
            pump(600, || false);
            pin_window(sources[2]);
            let pin = pin_of(sources[2]).expect("no pin of a minimised window");
            let shown = pump(2000, || two_show(pin));
            println!("minimised: iconic {}, size {:?}, seen {:06x} {:06x}", IsIconic(sources[2]).as_bool(), now(pin).size, seen(pin, 0.25), seen(pin, 0.75));
            let size = now(pin).size;
            assert!(shown && (size.0 - 400).abs() < 40 && (size.1 - 300).abs() < 40, "nothing useful from a minimised window: {size:?}");
            assert!(IsIconic(sources[2]).as_bool() && GetForegroundWindow() != sources[2], "it stays minimised");
            send(pin, WM_KEYDOWN, VK_ESCAPE.0 as usize, (0, 0));
            assert!(pins().is_empty() && !IsWindow(Some(pin)).as_bool(), "Esc");

            // Two stills are two pins, without a timer, and they go like the others.
            let red = Picture { width: 200, height: 120, pixels: [0u8, 0, 230, 255].repeat(200 * 120) };
            let still = beside(RECT { left: area.left + 40, top: area.top + 40, right: area.left + 240, bottom: area.top + 160 }, area, 12).unwrap();
            for _ in 0..2 {
                make_room(HWND::default());
                let (window, cross, _) = windows(still).unwrap();
                put_up(Pin { window, source: HWND::default(), cross, picture: 0, still: still_bitmap(&red).unwrap().0 as isize, size: (200, 120), zoom: 1.0, centre: (0.5, 0.5), pull: None }, still);
            }
            assert_eq!(pins().len(), 2, "one still does not take the place of the other");
            let top = pins()[1].window;
            assert!(pump(2000, || near(seen(top, 0.25), COLOURS[0])), "the still shows {:06x}", seen(top, 0.25));
            for pin in pins() {
                send(pin.window, WM_MBUTTONUP, 0, (10, 10));
            }

            // A fifth replaces the oldest, and the middle button closes.
            _ = ShowWindow(sources[0], SW_SHOWNOACTIVATE);
            let extra = CreateWindowExW(Default::default(), w!("GlimtPinTest"), w!("Glimt pin test"), WS_OVERLAPPEDWINDOW, area.left + 250, area.top + 200, 300, 200, None, None, Some(instance), None).unwrap();
            _ = ShowWindow(extra, SW_SHOWNOACTIVATE);
            let five = [sources[0], sources[2], sources[3], sources[4], extra];
            five.iter().for_each(|source| pin_window(*source));
            pump(200, || false);
            assert_eq!(pins().iter().map(|p| p.source.0).collect::<Vec<_>>(), five[1..].iter().map(|s| s.0).collect::<Vec<_>>());
            for pin in pins() {
                send(pin.window, WM_MBUTTONUP, 0, (10, 10));
            }
            assert!(pins().is_empty(), "middle button");

            five.iter().for_each(|window| _ = DestroyWindow(*window));
            pump(100, || false);
            let front = GetForegroundWindow();
            assert!(!sources.contains(&front) && front != extra);
        }
        println!("{:?}", start.elapsed());
        assert!(start.elapsed() < Duration::from_secs(15));
    }
}
