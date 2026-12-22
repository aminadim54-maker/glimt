//! Taking over from the Windows taskbar: open windows, installed programs, status, window theme and the guard that restores it all.

use std::collections::HashMap;
use std::ffi::c_void;
use std::os::windows::process::CommandExt;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering};
use std::time::Duration;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MonitorFromPoint, MonitorFromRect, MonitorFromWindow};
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{AudioSessionStateExpired, IAudioSessionControl2, IAudioSessionManager2, IMMDeviceEnumerator, DEVICE_STATE_ACTIVE, ERole, IMMDevice, ISimpleAudioVolume, MMDeviceEnumerator, eConsole, eMultimedia, eRender};
use windows::Win32::Networking::NetworkListManager::{INetworkListManager, NetworkListManager};
use windows::Win32::Storage::EnhancedStorage::{PKEY_Link_Arguments, PKEY_Link_TargetParsingPath};
use windows::Win32::System::Com::*;
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::core::{BOOL, HRESULT, HSTRING, Interface, PCWSTR, PWSTR, Result, w};

use crate::logic::Rgb;
use crate::sys;

// ---------- open windows ----------

/// Windows that belong in a taskbar, frontmost first, with the path of their program.
pub fn app_windows() -> Vec<(HWND, String)> {
    unsafe extern "system" fn visit(window: HWND, data: LPARAM) -> BOOL {
        let list = unsafe { &mut *(data.0 as *mut Vec<HWND>) };
        if is_app_window(window) {
            list.push(window);
        }
        true.into()
    }
    let mut windows: Vec<HWND> = vec![];
    _ = unsafe { EnumWindows(Some(visit), LPARAM(&mut windows as *mut _ as isize)) };
    crate::mark();
    windows.into_iter().filter_map(|window| Some((window, sys::process_path(window)?))).collect()
}

fn is_app_window(window: HWND) -> bool {
    unsafe {
        let style = WINDOW_EX_STYLE(GetWindowLongW(window, GWL_EXSTYLE) as u32);
        let owned = GetWindow(window, GW_OWNER).is_ok_and(|owner| !owner.is_invalid());
        // Asked last, because the answer comes from another program and there are hundreds of hidden windows.
        let here = || {
            let mut cloaked = 0u32; // suspended Store apps and windows on other desktops
            _ = DwmGetWindowAttribute(window, DWMWA_CLOAKED, &mut cloaked as *mut _ as *mut c_void, 4);
            cloaked == 0
        };
        IsWindowVisible(window).as_bool()
            && GetWindowTextLengthW(window) > 0
            && (style.contains(WS_EX_APPWINDOW) || !owned && !style.contains(WS_EX_TOOLWINDOW) && !style.contains(WS_EX_NOACTIVATE))
            && here()
    }
}

/// Brings the window chosen with Alt+Tab forward, and once more if Windows did not let it.
pub fn switch_to(window: HWND) {
    static LATEST: AtomicU32 = AtomicU32::new(0);
    if cfg!(test) {
        return; // a test must never send input or take the user's window
    }
    let turn = LATEST.fetch_add(1, Ordering::Relaxed) + 1;
    let before = unsafe { GetForegroundWindow() };
    take_the_turn();
    show_window(window);
    let (window, before) = (window.0 as isize, before.0 as isize);
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(150));
        let (window, front) = (HWND(window as _), unsafe { GetForegroundWindow() });
        // Not if something else has come in front or been chosen meanwhile.
        if front != window && (front.is_invalid() || front.0 as isize == before) && LATEST.load(Ordering::Relaxed) == turn {
            take_the_turn();
            show_window(window);
        }
    });
}

/// Windows lets the program that sent input last choose the window in front. An empty mouse event moves and presses nothing.
fn take_the_turn() {
    let nothing = INPUT { r#type: INPUT_MOUSE, ..Default::default() };
    unsafe { SendInput(&[nothing], size_of::<INPUT>() as i32) };
}

pub fn show_window(window: HWND) {
    unsafe {
        if IsIconic(window).as_bool() {
            _ = ShowWindowAsync(window, SW_RESTORE);
        }
        if !SetForegroundWindow(window).as_bool() {
            // On a thread of its own, because it can have to wait for the program in front.
            let window = window.0 as isize;
            std::thread::spawn(move || take_keyboard(HWND(window as _)));
        }
    }
}

/// Puts windows on their half of the screen, true for the left one, with the shortcut of Windows. So Windows knows about it, and remembers where they were.
pub fn snap(windows: Vec<(HWND, bool)>) {
    if cfg!(test) {
        return; // a test must never press the user's keys
    }
    let windows: Vec<_> = windows.into_iter().map(|(window, left)| (window.0 as isize, left)).collect();
    std::thread::spawn(move || windows.into_iter().for_each(|(window, left)| snap_one(HWND(window as _), left)));
}

fn snap_one(window: HWND, left: bool) {
    show_window(window);
    let soon = |ready: &dyn Fn() -> bool| (0..20).any(|_| {
        std::thread::sleep(std::time::Duration::from_millis(50));
        ready()
    });
    if is_on_half(window, left) {
        return;
    }
    // From the other half the shortcut would only let the window go, or give it a quarter, so it goes back to its own place first.
    let mut place = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
    if unsafe { IsWindowArranged(window).as_bool() && GetWindowPlacement(window, &mut place).is_ok() } {
        place.showCmd = SW_SHOWNORMAL.0 as u32;
        _ = unsafe { SetWindowPlacement(window, &place) };
    }
    // The shortcut goes to the window in front, so never before it is this one.
    if !soon(&|| unsafe { GetForegroundWindow() == window && !IsIconic(window).as_bool() && !IsWindowArranged(window).as_bool() }) {
        return;
    }
    let side = if left { VK_LEFT } else { VK_RIGHT };
    let press = |key, flags| INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: key, dwFlags: KEYEVENTF_EXTENDEDKEY | flags, ..Default::default() } } };
    let keys = [press(VK_LWIN, Default::default()), press(side, Default::default()), press(side, KEYEVENTF_KEYUP), press(VK_LWIN, KEYEVENTF_KEYUP)];
    unsafe { SendInput(&keys, size_of::<INPUT>() as i32) };
    _ = soon(&|| is_on_half(window, left));
}

/// What is seen of a window, without the frame around it that Windows hides, and the area windows have on the same screen.
fn seen(window: HWND) -> Option<(RECT, RECT)> {
    let (mut r, mut screen) = (RECT::default(), MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() });
    unsafe {
        DwmGetWindowAttribute(window, DWMWA_EXTENDED_FRAME_BOUNDS, &mut r as *mut _ as *mut c_void, size_of::<RECT>() as u32).ok()?;
        GetMonitorInfoW(MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST), &mut screen).as_bool().then_some((r, screen.rcWork))
    }
}

fn is_on_half(window: HWND, left: bool) -> bool {
    unsafe { IsWindowArranged(window) }.as_bool()
        && seen(window).is_some_and(|(r, area)| (r.bottom - r.top) * 10 > (area.bottom - area.top) * 9 && if left { (r.left - area.left).abs() < 4 && area.right - r.right > 40 } else { (r.right - area.right).abs() < 4 && r.left - area.left > 40 })
}

/// Windows that share the screen end where Explorer still believes that its taskbar is. They get the hidden strip as well.
pub fn fill_halves(windows: impl Iterator<Item = HWND>) {
    if cfg!(test) || unsafe { GetAsyncKeyState(VK_LBUTTON.0 as i32) } < 0 {
        return; // not while one is being pulled
    }
    for window in windows.filter(|w| unsafe { IsWindowArranged(*w).as_bool() && !IsIconic(*w).as_bool() }) {
        let Some((r, area)) = seen(window) else { continue };
        let (gap, mut whole) = (area.bottom - r.bottom, RECT::default());
        // shortcut: only a taskbar at the bottom, where Windows 11 always has it
        if (1..=unsafe { windows::Win32::UI::HiDpi::GetDpiForWindow(window) as i32 * 60 / 96 }).contains(&gap) && unsafe { GetWindowRect(window, &mut whole) }.is_ok() {
            _ = unsafe { SetWindowPos(window, None, 0, 0, whole.right - whole.left, whole.bottom - whole.top + gap, SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS) };
        }
    }
}

/// Windows that have the keyboard for a moment only, while the user goes from one window to another.
pub fn is_passing(window: HWND) -> bool {
    let mut name = [0u16; 64];
    let length = unsafe { GetClassNameW(window, &mut name) } as usize;
    let name = String::from_utf16_lossy(&name[..length]);
    // Newer Windows 11 adds _WASDK to the window behind Alt+Tab and Task view.
    length == 0 || name.starts_with("XamlExplorerHostIslandWindow") || matches!(name.as_str(), "ForegroundStaging" | "MultitaskingViewFrame" | "TaskSwitcherWnd")
}

/// Gives one of Glimt's own windows the keyboard, also when Windows would rather leave it with the program in front.
pub fn take_keyboard(window: HWND) {
    unsafe {
        if SetForegroundWindow(window).as_bool() && GetForegroundWindow() == window {
            return;
        }
        let (front, own) = (GetWindowThreadProcessId(GetForegroundWindow(), None), GetCurrentThreadId());
        // Never with a program that hangs, because then Glimt would hang as well.
        if front != 0 && front != own && !IsHungAppWindow(GetForegroundWindow()).as_bool() && AttachThreadInput(own, front, true).as_bool() {
            _ = SetForegroundWindow(window);
            _ = AttachThreadInput(own, front, false);
        }
    }
}

pub fn minimise(window: HWND) {
    _ = unsafe { ShowWindowAsync(window, SW_MINIMIZE) };
}

/// The ways a window can fly between the dock and the screen, in the order of the setting.
pub const FLIGHTS: usize = 4;
const POUR: usize = 0;
const GENIE: usize = 1;
const ZOOM: usize = 2;
const FADE: usize = 3;
/// These only come out of the island.
const WARP: usize = FLIGHTS;
/// The island grows into the window, and a new island comes afterwards.
pub const BECOME: usize = FLIGHTS + 1;
const DROP: usize = FLIGHTS + 2;
const BLIND: usize = FLIGHTS + 3;
/// The ways a window can come out of the island, in the order of the setting.
pub const UNFOLDS: [usize; 6] = [WARP, BECOME, DROP, BLIND, ZOOM, FADE];

/// The number of strips a window is cut into. More than a hundred, and a fast screen no longer keeps up.
fn pieces(style: usize) -> usize {
    match style {
        GENIE => 28,
        WARP => 96,
        BECOME | DROP | BLIND => 33,
        _ => 1,
    }
}

/// How long a flight takes, in seconds.
pub fn flight_time(style: usize, pace: usize) -> f32 {
    [1.35, 1.0, 0.7][pace.min(2)] * match style { GENIE => 0.48, WARP | BLIND => 0.55, BECOME => 0.5, DROP => 0.75, _ => 0.28 }
}

/// Where the pieces of a window are after `t` of its way out, see `flight`.
pub fn flight_out(style: usize, pieces: usize, large: RECT, icon: RECT, t: f32) -> Vec<(RECT, RECT, f32)> {
    flight(style, pieces, large, icon, gone(style, true, t))
}

/// A part of a window of this size at `place` (left, top, right, bottom) with round corners, which are made of thin strips, because a picture from Windows has none.
/// The part has the shape of the place, so nothing is stretched, and it is shown at least `least` of its own size. `middle` takes it from the middle of the window instead of the top.
fn rounded(pieces: usize, (w, h): (i32, i32), place: (f32, f32, f32, f32), radius: f32, least: f32, middle: bool, clear: f32) -> Vec<(RECT, RECT, f32)> {
    let (wide, high) = ((place.2 - place.0).max(1.0), (place.3 - place.1).max(1.0));
    let size = (wide / w.max(1) as f32).max(high / h.max(1) as f32).max(least);
    let (x, y) = ((w as f32 - wide / size) / 2.0, if middle { (h as f32 - high / size) / 2.0 } else { 0.0 });
    let (radius, corner) = (radius.clamp(0.0, wide.min(high) / 2.0), pieces / 2);
    // How far down the strips begin and end: some for the corners above, one between them, and some for those below.
    let edge = |k: usize| if k <= corner { radius * k as f32 / corner as f32 } else { high - radius * (pieces - k) as f32 / corner as f32 };
    (0..pieces).map(|k| {
        let (from, to) = ((place.1 + edge(k)).round(), (place.1 + edge(k + 1)).round());
        let up = radius - ((from + to) / 2.0 - place.1).min(place.3 - (from + to) / 2.0).clamp(0.0, radius);
        let inset = radius - (radius * radius - up * up).max(0.0).sqrt();
        let (left, right) = ((place.0 + inset).round(), (place.2 - inset).round());
        let part = RECT { left: (x + (left - place.0) / size).floor() as i32, top: (y + (from - place.1) / size).floor() as i32, right: (x + (right - place.0) / size).ceil() as i32, bottom: (y + (to - place.1) / size).ceil() as i32 };
        (RECT { left: part.left.max(0), top: part.top.max(0), right: part.right.min(w), bottom: part.bottom.min(h) }, RECT { left: left as i32, top: from as i32, right: right as i32, bottom: to as i32 }, clear)
    }).collect()
}

/// Lets a window grow out of its icon in the dock, or shrink back into it, in the way `style` says. Windows does not know where that icon is.
/// It flies over everything, or just behind `under`.
pub fn fly(window: HWND, icon: RECT, out: bool, style: usize, pace: usize, under: Option<HWND>) {
    if BENT.load(Ordering::Relaxed) {
        return fly_new(window, icon, out, style, pace, under);
    }
    let (window, under) = (window.0 as isize, under.map(|w| w.0 as isize));
    std::thread::spawn(move || {
        let (window, under) = (HWND(window as _), under.map(|w| HWND(w as _)));
        let calm = |on: bool| _ = unsafe { DwmSetWindowAttribute(window, DWMWA_TRANSITIONS_FORCEDISABLED, &BOOL::from(on) as *const _ as *const c_void, 4) };
        calm(true);
        let change = || if out { show_window(window) } else { minimise(window) };
        if fly_picture(window, icon, out, style, pace, under, change).is_err() {
            change();
        }
        std::thread::sleep(std::time::Duration::from_millis(150));
        calm(false);
    });
}

/// The flight of the Mac layout: a single picture on a mesh, and the old way when that cannot be had.
fn fly_new(window: HWND, icon: RECT, out: bool, style: usize, pace: usize, under: Option<HWND>) {
    // A rapid second click retires the previous overlay for this window only.
    static ACTIVE: Mutex<Vec<(isize,u32)>> = Mutex::new(Vec::new());
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let (window, under) = (window.0 as isize, under.map(|w| w.0 as isize));
    let ticket = (window, NEXT.fetch_add(1, Ordering::Relaxed));
    {
        let mut active = ACTIVE.lock().unwrap();
        active.retain(|(w,_)| *w != window);
        active.push(ticket);
    }
    std::thread::spawn(move || {
        let (window, under) = (HWND(window as _), under.map(|w| HWND(w as _)));
        let calm = |on: bool| _ = unsafe { DwmSetWindowAttribute(window, DWMWA_TRANSITIONS_FORCEDISABLED, &BOOL::from(on) as *const _ as *const c_void, 4) };
        let current = || ACTIVE.lock().unwrap().contains(&ticket);
        if !current() { return; }
        calm(true);
        let change = || if out { show_window(window) } else { minimise(window) };
        _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let _aloft = Aloft::new();
        let bent = fly_bent(window, icon, out, style, pace, under, &change, &current).is_ok();
        if !bent && current() && fly_picture(window, icon, out, style, pace, under, change).is_err() {
            change();
        }
        std::thread::sleep(std::time::Duration::from_millis(150));
        let mut active = ACTIVE.lock().unwrap();
        if let Some(i) = active.iter().position(|t| *t == ticket) {
            active.swap_remove(i);
            calm(false);
        }
    });
}

/// The genie of macOS. First the side next to the icon is pulled down to it, and the others bend into a funnel while the far side still
/// lies where it was. Then the window slides down through that funnel, whose form does not change any more.
/// Says whether it goes up or down rather than to a side, the lines across the window, and how clear it still is. For each line: which part
/// of the window it is, where it lies on the way to the icon, and where it begins and ends across.
fn funnel(pieces: usize, large: RECT, icon: RECT, gone: f32) -> (bool, Vec<[f32; 4]>, f32) {
    let between = |a: i32, b: i32, part: f32| a as f32 + (b - a) as f32 * part;
    let ease = |from: f32, to: f32, x: f32| { let x = ((x - from) / (to - from)).clamp(0.0, 1.0); x * x * (3.0 - 2.0 * x) };
    let (w, h) = (large.right - large.left, large.bottom - large.top);
    let down = (icon.top + icon.bottom - large.top - large.bottom).abs() * w >= (icon.left + icon.right - large.left - large.right).abs() * h;
    // Along: toward the icon. Across: the other way.
    let (span, ispan, cross, icross) = if down { ((large.top, large.bottom), (icon.top, icon.bottom), (large.left, large.right), (icon.left, icon.right)) } else { ((large.left, large.right), (icon.left, icon.right), (large.top, large.bottom), (icon.top, icon.bottom)) };
    let ahead = ispan.0 + ispan.1 > span.0 + span.1;
    let (start, end) = if ahead { (span.0, ispan.0) } else { (span.1, ispan.1) };
    let (pull, slide) = (ease(0.0, 0.46, gone), ease(0.20, 1.0, gone));
    let near = between(if ahead { span.1 } else { span.0 }, if ahead { ispan.1 } else { ispan.0 }, pull);
    let far = between(start, end, slide);
    let (first, last) = if ahead { (far, near) } else { (near, far) };
    // How narrow the funnel is at a place on the screen.
    let neck = |at: f32| {
        let way = if end == start { 1.0 } else { ((at - start as f32) / (end - start) as f32).clamp(0.0, 1.0) };
        way * way * (3.0 - 2.0 * way) * pull
    };
    // Where the sides bend the most the strips are the thinnest, so that no steps are seen.
    const LOOKS: usize = 64;
    let sides = (cross.0 - icross.0).abs().max((cross.1 - icross.1).abs()) as f32;
    let along = |f: f32| first + (last - first) * f;
    let mut weight = [0.0f32; LOOKS + 1];
    for i in 0..LOOKS {
        let (a, b) = (along(i as f32 / LOOKS as f32), along((i + 1) as f32 / LOOKS as f32));
        weight[i + 1] = weight[i] + (neck(b) - neck(a)).abs() * sides + (b - a).abs() * 0.30 + 0.01;
    }
    let rows = (0..=pieces).map(|k| {
        let wanted = weight[LOOKS] * k as f32 / pieces as f32;
        let i = weight.iter().rposition(|w| *w <= wanted).unwrap_or(0).min(LOOKS - 1);
        let f = (i as f32 + ((wanted - weight[i]) / (weight[i + 1] - weight[i])).clamp(0.0, 1.0)) / LOOKS as f32;
        let narrow = neck(along(f));
        [f, along(f), between(cross.0, icross.0, narrow), between(cross.1, icross.1, narrow)]
    }).collect();
    (down, rows, 1.0 - ease(0.90, 1.0, gone))
}

/// Where a window is that flies in one piece, and how clear it is. Not in whole pixels, because the graphics card can show what lies between them,
/// and a window that moves in whole ones trembles.
fn as_one(style: usize, large: RECT, icon: RECT, gone: f32) -> Option<([f32; 4], f32)> {
    let between = |a: i32, b: i32, part: f32| a as f32 + (b - a) as f32 * part;
    let ease = |from: f32, to: f32, x: f32| { let x = ((x - from) / (to - from)).clamp(0.0, 1.0); x * x * (3.0 - 2.0 * x) };
    let (w, h) = ((large.right - large.left) as f32, (large.bottom - large.top) as f32);
    Some(match style {
        ZOOM => {
            // The whole window shrinks toward the middle of the icon and fades.
            let scale = between(1, 0, gone).max((icon.right - icon.left) as f32 / w.max(1.0));
            let centre = (between(large.left + large.right, icon.left + icon.right, gone) / 2.0, between(large.top + large.bottom, icon.top + icon.bottom, gone) / 2.0);
            let (hw, hh) = (w * scale / 2.0, h * scale / 2.0);
            ([centre.0 - hw, centre.1 - hh, centre.0 + hw, centre.1 + hh], 1.0 - ease(0.5, 1.0, gone))
        }
        POUR => {
            // The sides go first, so it looks poured out of the icon.
            let size = 1.0 - gone;
            let sides = size.powf(1.5);
            ([between(icon.left, large.left, sides), between(icon.top, large.top, size), between(icon.right, large.right, sides), between(icon.bottom, large.bottom, size)], (size * 4.0).min(1.0))
        }
        FADE => {
            // It stays where it is, a little smaller, and fades away.
            let (dw, dh) = (w * 0.08 * gone, h * 0.08 * gone);
            ([large.left as f32 + dw, large.top as f32 + dh, large.right as f32 - dw, large.bottom as f32 - dh], 1.0 - gone)
        }
        _ => return None,
    })
}

/// The same flight as `flight` for the graphics card: two triangles for every piece, how clear all of it is, and whether its sides are to be softened.
fn mesh(style: usize, large: RECT, icon: RECT, gone: f32) -> (Vec<crate::flight::Corner>, f32, bool) {
    let corner = |x: f32, y: f32, u: f32, v: f32| crate::flight::Corner { place: [x, y], at: [u, v] };
    let quad = |[a, b, c, d]: [crate::flight::Corner; 4]| [a, b, c, b, d, c];
    if style == GENIE {
        let (down, rows, clear) = funnel(120, large, icon, gone);
        let all = rows.windows(2).flat_map(|pair| {
            let ([f0, m0, l0, r0], [f1, m1, l1, r1]) = (pair[0], pair[1]);
            quad(if down { [corner(l0, m0, 0.0, f0), corner(r0, m0, 1.0, f0), corner(l1, m1, 0.0, f1), corner(r1, m1, 1.0, f1)] }
                else { [corner(m0, l0, f0, 0.0), corner(m1, l1, f1, 0.0), corner(m0, r0, f0, 1.0), corner(m1, r1, f1, 1.0)] })
        }).collect();
        return (all, clear, true);
    }
    if let Some(([l, t, r, b], clear)) = as_one(style, large, icon, gone) {
        return (quad([corner(l, t, 0.0, 0.0), corner(r, t, 1.0, 0.0), corner(l, b, 0.0, 1.0), corner(r, b, 1.0, 1.0)]).to_vec(), clear, true);
    }
    let (w, h) = ((large.right - large.left).max(1) as f32, (large.bottom - large.top).max(1) as f32);
    let parts = flight(style, pieces(style), large, icon, gone);
    let clear = parts.first().map_or(0.0, |p| p.2);
    let all = parts.iter().filter(|(part, place, _)| part.right > part.left && part.bottom > part.top && place.right > place.left && place.bottom > place.top).flat_map(|(part, place, _)| {
        let (l, t, r, b) = (place.left as f32, place.top as f32, place.right as f32, place.bottom as f32);
        let (u0, v0, u1, v1) = (part.left as f32 / w, part.top as f32 / h, part.right as f32 / w, part.bottom as f32 / h);
        quad([corner(l, t, u0, v0), corner(r, t, u1, v0), corner(l, b, u0, v1), corner(r, b, u1, v1)])
    }).collect();
    (all, clear, false)
}

/// How many windows are flying now. What can wait does so meanwhile.
pub static FLYING: AtomicU32 = AtomicU32::new(0);

/// Counts one in for as long as it lives, so that nothing waits for ever for a flight that went wrong.
struct Aloft;
impl Aloft {
    fn new() -> Aloft {
        FLYING.fetch_add(1, Ordering::Relaxed);
        Aloft
    }
}
impl Drop for Aloft {
    fn drop(&mut self) {
        FLYING.fetch_sub(1, Ordering::Relaxed);
    }
}

/// Set while the Mac layout is on and no full screen is in front. Everybody else gets the flights as they were.
static BENT: AtomicBool = AtomicBool::new(false);

/// Says whether the new flights are wanted now. What they keep on the graphics card goes when they are not, or have not been for a while.
pub fn bent_flights(wanted: bool) {
    BENT.store(wanted, Ordering::Relaxed);
    crate::flight::rest(wanted);
}

/// Gets the graphics card ready for the next flight, the first time that one is asked for.
fn warm_flights(style: usize) {
    if style <= BLIND && !cfg!(test) {
        std::thread::spawn(|| {
            _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
            _ = crate::flight::gpu().and_then(|gpu| gpu.rehearse());
        });
    }
}

/// The genie on the mesh is quicker, and `funnel` gives it its own pace.
fn bent_time(style: usize, pace: usize) -> f32 {
    if style == GENIE { [1.35, 1.0, 0.7][pace.min(2)] * 0.34 } else { flight_time(style, pace) }
}

fn bent_gone(style: usize, out: bool, t: f32) -> f32 {
    match style {
        WARP | DROP | BLIND => gone(style, out, t),
        GENIE => if out { 1.0 - t } else { t },
        _ => {
            // Enter and leave the real window at rest, in either direction.
            let t = if out { 1.0 - t } else { t };
            t * t * (3.0 - 2.0 * t)
        }
    }
}

/// Whether a window is somewhere that can be seen. For a moment after it is asked back it still says that it lies far outside, where Windows puts those
/// that are minimised, and what flies there after it leaves an empty screen behind.
fn arrived(place: &RECT) -> bool {
    place.right - place.left > 1 && !unsafe { MonitorFromRect(place, windows::Win32::Graphics::Gdi::MONITOR_DEFAULTTONULL) }.is_invalid()
}

/// Called when a button is pressed on what will minimise a window when it is let go, so that nothing has to be waited for then.
pub fn prepare_flight(window: HWND) {
    if BENT.load(Ordering::Relaxed) && let Some(gpu) = crate::flight::ready() {
        gpu.prepare(window);
    }
}

/// The flight as a single picture on a mesh. An error means that nothing has been seen and nothing was done to the window yet.
fn fly_bent(window: HWND, icon: RECT, out: bool, style: usize, pace: usize, under: Option<HWND>, change: &impl Fn(), current: &impl Fn() -> bool) -> Result<()> {
    #[cfg(test)]
    let entered = std::time::Instant::now();
    let Some(gpu) = crate::flight::ready() else {
        warm_flights(style); // for the next one
        return Err(windows::Win32::Foundation::E_FAIL.into());
    };
    let taken = if out && unsafe { IsIconic(window) }.as_bool() { gpu.recall(window).ok_or(windows::Win32::Foundation::E_FAIL)? } else { gpu.take_soon(window)? };
    #[cfg(test)]
    println!("    picture after {} ms", entered.elapsed().as_millis());
    let large = taken.covers;
    if unsafe { MonitorFromRect(&large, windows::Win32::Graphics::Gdi::MONITOR_DEFAULTTONULL) }.is_invalid() {
        return Err(windows::Win32::Foundation::E_FAIL.into()); // the screen that it lay on is gone
    }
    if !out {
        gpu.remember(window, &taken);
    }
    let area = RECT { left: large.left.min(icon.left) - 2, top: large.top.min(icon.top) - 2, right: large.right.max(icon.right) + 2, bottom: large.bottom.max(icon.bottom) + 2 };
    let stage = crate::flight::Stage::new(gpu.clone(), area)?;
    #[cfg(test)]
    println!("    stage after {} ms", entered.elapsed().as_millis());
    #[cfg(test)]
    let began = std::cell::Cell::new(std::time::Instant::now());
    let show = |gone: f32, large: RECT, opacity: f32| {
        #[cfg(test)]
        let work = std::time::Instant::now();
        let (corners, clear, soft) = mesh(style, large, icon, gone);
        #[cfg(test)]
        let worked = work.elapsed();
        #[cfg(test)]
        let soft = soft && std::env::var("GLIMT_HARD").is_err();
        let drawn = stage.draw(&taken, &corners, clear * opacity, soft && gone > 0.0);
        #[cfg(test)]
        flight_tests::FRAMES.lock().unwrap().push((worked, began.replace(std::time::Instant::now()).elapsed()));
        drawn
    };
    show(if out { 1.0 } else { 0.0 }, large, 1.0)?;
    stage.appear(under);
    #[cfg(test)]
    println!("    seen after {} ms", entered.elapsed().as_millis());
    if !out {
        _ = show(0.0, large, 1.0); // seen before the window itself goes
        if current() { change(); }
    }
    let long = bent_time(style, pace);
    let since = std::time::Instant::now();
    #[cfg(test)]
    flight_tests::SEEN.lock().unwrap().clear();
    while current() {
        let t = (since.elapsed().as_secs_f32() / long).min(1.0);
        #[cfg(test)]
        flight_tests::SEEN.lock().unwrap().push(stage.seen().1);
        if show(bent_gone(style, out, t), large, 1.0).is_err() || t == 1.0 {
            break;
        }
    }
    if out && current() {
        change();
        // Windows brings it back in its own time. The picture lies there until it has, and then fades over to it.
        let until = std::time::Instant::now() + std::time::Duration::from_millis(220);
        let bounds = || {
            let mut actual = RECT::default();
            (unsafe { !IsIconic(window).as_bool() && DwmGetWindowAttribute(window, DWMWA_EXTENDED_FRAME_BOUNDS, &mut actual as *mut _ as *mut c_void, size_of::<RECT>() as u32).is_ok() }).then_some(actual)
        };
        while current() && bounds() != Some(large) && std::time::Instant::now() < until {
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        if let Some(actual) = bounds().filter(|actual| arrived(actual)) {
            // Browsers and many others are empty until they have painted themselves again. Nobody has to see that.
            if actual == large {
                gpu.until_back(window, &taken, std::time::Duration::from_millis(320), current);
            }
            let since = std::time::Instant::now();
            while current() {
                let t = (since.elapsed().as_secs_f32() / 0.07).min(1.0);
                let mix = |a: i32, b: i32| a + ((b - a) as f32 * t).round() as i32;
                let frame = RECT { left: mix(large.left, actual.left), top: mix(large.top, actual.top), right: mix(large.right, actual.right), bottom: mix(large.bottom, actual.bottom) };
                if show(0.0, frame, 1.0 - t).is_err() || t == 1.0 { break; }
            }
        }
    }
    Ok(())
}

/// Where the pieces of a window are when it is `gone` of the way into its icon (0 on the screen, 1 in the icon).
/// Each piece is (the part of the window, where it is shown, how clear it is).
fn flight(style: usize, pieces: usize, large: RECT, icon: RECT, gone: f32) -> Vec<(RECT, RECT, f32)> {
    let between = |a: i32, b: i32, part: f32| a as f32 + (b - a) as f32 * part;
    let ease = |from: f32, to: f32, x: f32| { let x = ((x - from) / (to - from)).clamp(0.0, 1.0); x * x * (3.0 - 2.0 * x) };
    let (w, h) = (large.right - large.left, large.bottom - large.top);
    let whole = RECT { left: 0, top: 0, right: w, bottom: h };
    let round = |l: f32, t: f32, r: f32, b: f32| RECT { left: l.round() as i32, top: t.round() as i32, right: r.round() as i32, bottom: b.round() as i32 };
    match style {
        GENIE => {
            // It is sucked in through a narrowing neck: the side next to the icon goes first.
            let down = (icon.top + icon.bottom - large.top - large.bottom).abs() * w >= (icon.left + icon.right - large.left - large.right).abs() * h;
            // Along: toward the icon. Across: the other way.
            let (span, ispan, cross, icross) = if down { ((large.top, large.bottom), (icon.top, icon.bottom), (large.left, large.right), (icon.left, icon.right)) } else { ((large.left, large.right), (icon.left, icon.right), (large.top, large.bottom), (icon.top, icon.bottom)) };
            let ahead = ispan.0 + ispan.1 > span.0 + span.1;
            let near = between(if ahead { span.1 } else { span.0 }, if ahead { ispan.1 } else { ispan.0 }, ease(0.0, 0.65, gone));
            let far = between(if ahead { span.0 } else { span.1 }, if ahead { ispan.0 } else { ispan.1 }, ease(0.3, 1.0, gone));
            let (first, last) = if ahead { (far, near) } else { (near, far) };
            let long = if down { h } else { w };
            (0..pieces).map(|k| {
                let (f0, f1) = (k as f32 / pieces as f32, (k + 1) as f32 / pieces as f32);
                let close = if ahead { (f0 + f1) / 2.0 } else { 1.0 - (f0 + f1) / 2.0 };
                let squeeze = ease(0.0, 1.0, gone * 1.8 - (1.0 - close) * 0.8);
                let (c0, c1) = (between(cross.0, icross.0, squeeze), between(cross.1, icross.1, squeeze));
                let (m0, m1) = (first + (last - first) * f0, first + (last - first) * f1 + 1.0);
                let (s0, s1) = ((long as f32 * f0) as i32, (long as f32 * f1).ceil() as i32);
                let clear = 1.0 - ease(0.85, 1.0, gone);
                if down { (RECT { top: s0, bottom: s1, ..whole }, round(c0, m0, c1, m1), clear) } else { (RECT { left: s0, right: s1, ..whole }, round(m0, c0, m1, c1), clear) }
            }).collect()
        }
        ZOOM => {
            // The whole window shrinks toward the middle of the icon and fades.
            let scale = between(1, 0, gone).max((icon.right - icon.left) as f32 / w.max(1) as f32);
            let centre = (between(large.left + large.right, icon.left + icon.right, gone) / 2.0, between(large.top + large.bottom, icon.top + icon.bottom, gone) / 2.0);
            let (hw, hh) = (w as f32 * scale / 2.0, h as f32 * scale / 2.0);
            vec![(whole, round(centre.0 - hw, centre.1 - hh, centre.0 + hw, centre.1 + hh), 1.0 - ease(0.5, 1.0, gone))]
        }
        BECOME => {
            // The sides go a little ahead, so that the island first gets wide, as if it opened.
            let here = 1.0 - gone;
            let down = here.powf(1.3);
            let place = (between(icon.left, large.left, here), between(icon.top, large.top, down), between(icon.right, large.right, here), between(icon.bottom, large.bottom, down));
            let radius = (icon.bottom - icon.top) as f32 / 2.0 * (1.0 + 1.5 * ease(0.0, 0.3, here)) * (1.0 - ease(0.6, 1.0, here));
            rounded(pieces, (w, h), place, radius, 0.0, false, ease(0.0, 0.02, here))
        }
        DROP => {
            // A drop falls to the middle of the window, stretched by the speed, and opens there.
            let t = 1.0 - gone;
            let (fall, open) = ((t / 0.4).min(1.0).powi(2), 1.0 - (1.0 - ((t - 0.36) / 0.64).max(0.0)).powi(3));
            let (high, wide) = ((icon.bottom - icon.top) as f32, (icon.right - icon.left) as f32);
            let large_drop = (w.min(h) as f32 * 0.14).max(high);
            let across = wide + (high * 1.3 - wide) * ease(0.0, 0.18, t) + (large_drop - high * 1.3) * ease(0.15, 0.4, t);
            let along = (high + (large_drop - high) * ease(0.1, 0.4, t)) * (1.0 + 0.7 * ease(0.05, 0.25, t) * (1.0 - ease(0.28, 0.42, t)));
            let (x, y) = (between(icon.left + icon.right, large.left + large.right, fall) / 2.0, between(icon.top + icon.bottom, large.top + large.bottom, fall) / 2.0);
            let to = |from: f32, to: i32| from + (to as f32 - from) * open;
            let place = (to(x - across / 2.0, large.left), to(y - along / 2.0, large.top), to(x + across / 2.0, large.right), to(y + along / 2.0, large.bottom));
            let round = across.min(along) / 2.0;
            rounded(pieces, (w, h), place, round * (1.0 + open) * (1.0 - ease(0.3, 1.0, open)), 0.0, true, ease(0.0, 0.05, t))
        }
        BLIND => {
            // First a bar as wide as the window, and then it is rolled down.
            let t = 1.0 - gone;
            let (out, down) = (1.0 - (1.0 - (t / 0.42).min(1.0)).powi(3), ease(0.28, 1.0, t));
            let high = ((icon.bottom - icon.top) as f32).min(h as f32);
            let top = between(icon.top, large.top, out);
            let bottom = top + high;
            let place = (between(icon.left, large.left, out), top, between(icon.right, large.right, out), bottom + (large.bottom as f32 - bottom) * down);
            rounded(pieces, (w, h), place, high / 2.0 * (1.0 - ease(0.4, 1.0, t)), 1.0, false, ease(0.0, 0.05, t))
        }
        WARP => {
            // It unfolds: the lower edge leads, and the sides follow it up to the island, where it is narrow the longest.
            const BEHIND: f32 = 0.45;
            let here = 1.0 - gone;
            let (top, bottom) = (between(icon.top, large.top, ease(0.0, 1.0, here)), between(icon.bottom, large.bottom, here));
            let strip = (bottom - top) / pieces as f32;
            (0..pieces).map(|k| {
                let down = (k as f32 + 0.5) / pieces as f32;
                let open = ease(BEHIND * (1.0 - down), 1.0, here);
                let (y, part) = (top + strip * k as f32, RECT { top: h * k as i32 / pieces as i32, bottom: h * (k as i32 + 1) / pieces as i32, ..whole });
                (part, round(between(icon.left, large.left, open), y, between(icon.right, large.right, open), y + strip), ease(0.0, 0.12, here))
            }).collect()
        }
        POUR => {
            // The sides go first, so it looks poured out of the icon.
            let size = 1.0 - gone;
            let sides = size.powf(1.5);
            vec![(whole, round(between(icon.left, large.left, sides), between(icon.top, large.top, size), between(icon.right, large.right, sides), between(icon.bottom, large.bottom, size)), (size * 4.0).min(1.0))]
        }
        _ => {
            // It stays where it is, a little smaller, and fades away.
            let (dw, dh) = (w as f32 * 0.08 * gone, h as f32 * 0.08 * gone);
            vec![(whole, round(large.left as f32 + dw, large.top as f32 + dh, large.right as f32 - dw, large.bottom as f32 - dh), 1.0 - gone)]
        }
    }
}

/// How much of the window is in its icon after `t` of the time.
fn gone(style: usize, out: bool, t: f32) -> f32 {
    match style {
        WARP if out => (1.0 - t.powf(1.2)).powi(3), // starts softly, so nobody sees it jump
        DROP | BLIND => 1.0 - t, // have their own pace inside
        _ if out => (1.0 - t).powi(3),
        POUR => 1.0 - (1.0 - t).powi(2),
        _ => t * t * (3.0 - 2.0 * t),
    }
}

/// Moves a living picture of the window, and does `change` with the window itself where nobody sees it.
fn fly_picture(window: HWND, icon: RECT, out: bool, style: usize, pace: usize, under: Option<HWND>, change: impl Fn()) -> Result<()> {
    unsafe {
        let corner = (GetSystemMetrics(SM_XVIRTUALSCREEN), GetSystemMetrics(SM_YVIRTUALSCREEN));
        let mut large = RECT::default();
        if out && IsIconic(window).as_bool() {
            let mut place = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
            GetWindowPlacement(window, &mut place)?;
            let mut screen = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            GetMonitorInfoW(MonitorFromRect(&place.rcNormalPosition, MONITOR_DEFAULTTONEAREST), &mut screen).ok()?;
            // The normal place is counted from the corner of the work area, which a dock at the top or left moves.
            let (dx, dy) = (screen.rcWork.left - screen.rcMonitor.left, screen.rcWork.top - screen.rcMonitor.top);
            let normal = place.rcNormalPosition;
            large = if place.flags.contains(WPF_RESTORETOMAXIMIZED) { screen.rcWork } else { RECT { left: normal.left + dx, top: normal.top + dy, right: normal.right + dx, bottom: normal.bottom + dy } };
        } else {
            GetWindowRect(window, &mut large)?;
        }
        let style_ex = WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT | WS_EX_LAYERED | WS_EX_NOREDIRECTIONBITMAP;
        let stage = CreateWindowExW(style_ex, w!("Static"), None, WS_POPUP, corner.0, corner.1, GetSystemMetrics(SM_CXVIRTUALSCREEN), GetSystemMetrics(SM_CYVIRTUALSCREEN), None, None, None, None)?;
        _ = SetLayeredWindowAttributes(stage, COLORREF(0), 255, LWA_ALPHA);
        let pieces = pieces(style);
        let pictures: Vec<isize> = (0..pieces).map_while(|_| DwmRegisterThumbnail(stage, window).ok()).collect();
        if pictures.len() < pieces {
            pictures.iter().for_each(|p| _ = DwmUnregisterThumbnail(*p));
            _ = DestroyWindow(stage);
            return Err(windows::Win32::Foundation::E_FAIL.into());
        }
        // The picture of the window may not be as large as the window; the parts are cut from it in its own size.
        let source = DwmQueryThumbnailSourceSize(pictures[0]).ok().filter(|s| s.cx > 0 && s.cy > 0);
        let show = |gone: f32| {
            for (picture, (part, place, clear)) in pictures.iter().zip(flight(style, pieces, large, icon, gone)) {
                let part = source.map_or(part, |s| {
                    let (fx, fy) = (s.cx as f32 / (large.right - large.left).max(1) as f32, s.cy as f32 / (large.bottom - large.top).max(1) as f32);
                    RECT { left: (part.left as f32 * fx) as i32, top: (part.top as f32 * fy) as i32, right: (part.right as f32 * fx).ceil() as i32, bottom: (part.bottom as f32 * fy).ceil() as i32 }
                });
                let place = RECT { left: place.left - corner.0, top: place.top - corner.1, right: place.right - corner.0, bottom: place.bottom - corner.1 };
                let look = DWM_THUMBNAIL_PROPERTIES { dwFlags: DWM_TNP_RECTDESTINATION | DWM_TNP_RECTSOURCE | DWM_TNP_OPACITY | DWM_TNP_VISIBLE, rcDestination: place, rcSource: part, opacity: (clear.clamp(0.0, 1.0) * 255.0) as u8, fVisible: (place.right > place.left && place.bottom > place.top).into(), ..Default::default() };
                _ = DwmUpdateThumbnailProperties(*picture, &look);
            }
            _ = DwmFlush(); // waits for the screen
        };
        show(if out { 1.0 } else { 0.0 });
        _ = SetWindowPos(stage, under, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW);
        if !out {
            _ = DwmFlush();
            change();
        }
        let long = flight_time(style, pace);
        let since = std::time::Instant::now();
        loop {
            let t = (since.elapsed().as_secs_f32() / long).min(1.0);
            show(gone(style, out, t));
            if t == 1.0 {
                break;
            }
        }
        if out {
            change();
            (0..5).for_each(|_| _ = DwmFlush()); // the window is there when its picture goes
        }
        pictures.iter().for_each(|p| _ = DwmUnregisterThumbnail(*p));
        _ = DestroyWindow(stage);
    }
    Ok(())
}

#[cfg(test)]
mod flight_tests {
    use super::*;

    #[test]
    fn pictures_of_windows_keep_their_shape() {
        let place = RECT { left: 100, top: 100, right: 300, bottom: 220 };
        assert_eq!(fitted((2000, 1000), place), RECT { left: 100, top: 110, right: 300, bottom: 210 });
        assert_eq!(fitted((500, 1200), place), RECT { left: 175, top: 100, right: 225, bottom: 220 });
        assert_eq!(fitted((40, 20), place), RECT { left: 180, top: 150, right: 220, bottom: 170 });
    }

    /// The frame that is not seen is left out, and nothing is cut away when the picture is of something else.
    #[test]
    fn pictures_of_windows_have_no_black_edge() {
        let r = |left, top, right, bottom| RECT { left, top, right, bottom };
        assert_eq!(inside(r(-8, -8, 2568, 1408), r(0, 0, 2560, 1400), (2576, 1416)), Some(r(8, 8, 2568, 1408)));
        assert_eq!(inside(r(100, 100, 900, 700), r(108, 100, 892, 692), (800, 600)), Some(r(8, 0, 792, 592)));
        assert_eq!(inside(r(100, 100, 900, 700), r(108, 100, 892, 692), (640, 480)), None);
    }

    /// Windows rounds the picture. Shows two small squares for a second.
    #[test]
    #[ignore]
    fn pictures_of_windows_are_round() {
        unsafe {
            windows::Win32::UI::HiDpi::SetThreadDpiAwarenessContext(windows::Win32::UI::HiDpi::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let g = crate::draw::Gfx::new().unwrap();
            let make = |x: i32| CreateWindowExW(WS_EX_LAYERED | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST, w!("Static"), None, WS_POPUP, x, 60, 300, 200, None, None, None, None).unwrap();
            let (from, under) = (make(40), make(360));
            for (window, x, colour) in [(from, 40, [1.0, 0.0, 0.0]), (under, 360, [0.0, 0.0, 1.0])] {
                g.show(window, (x, 60), (300, 200), 1.0, 1.0, |g| g.fill(crate::draw::rect(0.0, 0.0, 300.0, 200.0), 0.0, crate::draw::tone(colour, 1.0))).unwrap();
                _ = ShowWindow(window, SW_SHOWNOACTIVATE);
            }
            let pictures = Pictures::new(&[(from, RECT { left: 400, top: 90, right: 620, bottom: 230 })], true).unwrap();
            pictures.show(1.0);
            std::thread::sleep(std::time::Duration::from_millis(500));
            let dc = windows::Win32::Graphics::Gdi::GetDC(None);
            let mut r = RECT::default();
            GetWindowRect(pictures.pictures[0].0, &mut r).unwrap();
            let line: Vec<String> = (-1..14).map(|i| format!("{:06x}", windows::Win32::Graphics::Gdi::GetPixel(dc, r.left + i, r.top + i.max(0)).0)).collect();
            let edge: Vec<String> = (-2..4).map(|i| format!("{:06x}", windows::Win32::Graphics::Gdi::GetPixel(dc, r.left + i, (r.top + r.bottom) / 2).0)).collect();
            windows::Win32::Graphics::Gdi::ReleaseDC(None, dc);
            drop(pictures);
            _ = (DestroyWindow(from), DestroyWindow(under));
            println!("at {r:?}, from the corner in {line:?}, over the side {edge:?}");
        }
    }

    /// What each frame of a flight took to order, and how long after the one before it came.
    pub static FRAMES: std::sync::Mutex<Vec<(std::time::Duration, std::time::Duration)>> = std::sync::Mutex::new(vec![]);

    /// The number of the frame on the screen, each time one was drawn.
    pub static SEEN: std::sync::Mutex<Vec<u32>> = std::sync::Mutex::new(vec![]);

    /// How often Windows itself draws the screen while nothing flies.
    #[test]
    #[ignore]
    fn how_quick_is_windows() {
        let mut gaps: Vec<f32> = vec![];
        let since = std::time::Instant::now();
        let mut last = since;
        while since.elapsed().as_secs() < 4 {
            _ = unsafe { DwmFlush() };
            gaps.push(last.elapsed().as_secs_f32() * 1000.0);
            last = std::time::Instant::now();
        }
        gaps.sort_by(f32::total_cmp);
        println!("{} frames in 4 s, gap middle {:.1}, nine of ten under {:.1}, worst {:.1}", gaps.len(), gaps[gaps.len() / 2], gaps[gaps.len() * 9 / 10], gaps[gaps.len() - 1]);
    }

    /// A window of another program flies in and out. Shows a window for some seconds.
    #[test]
    #[ignore]
    fn how_smooth_is_the_genie() {
        unsafe { windows::Win32::UI::HiDpi::SetThreadDpiAwarenessContext(windows::Win32::UI::HiDpi::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
        _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let script = "Add-Type -AssemblyName System.Windows.Forms; $f = New-Object Windows.Forms.Form; $f.Text = 'GlimtFlightTest'; $f.StartPosition = 'Manual'; $f.Left = 200; $f.Top = 100; $f.Width = 1500; $f.Height = 850; $f.BackColor = 'SteelBlue'; if ($env:GLIMT_BIG) { $f.WindowState = 'Maximized' }; $t = New-Object Windows.Forms.Timer; $t.Interval = 25000; $t.Add_Tick({ $f.Close() }); $t.Start(); [void]$f.ShowDialog()";
        let mut other = std::process::Command::new("powershell").args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", script]).spawn().unwrap();
        let window = (0..100).find_map(|_| unsafe {
            std::thread::sleep(std::time::Duration::from_millis(100));
            FindWindowW(None, w!("GlimtFlightTest")).ok()
        }).expect("the other window");
        std::thread::sleep(std::time::Duration::from_millis(900));
        let style = std::env::var("GLIMT_STYLE").ok().and_then(|s| s.parse().ok()).unwrap_or(GENIE);
        let start = std::time::Instant::now();
        assert!(crate::flight::ready().is_none() && crate::flight::gpu().and_then(|gpu| gpu.rehearse()).is_ok() && crate::flight::ready().is_some());
        println!("the graphics card is ready after {} ms, once, while nobody waits", start.elapsed().as_millis());
        let screen = unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) };
        let icon = RECT { left: screen.0 / 2 - 28, top: screen.1 - 80, right: screen.0 / 2 + 28, bottom: screen.1 - 24 };
        for round in 0..3 {
            for out in [false, true] {
                FRAMES.lock().unwrap().clear();
                let began = std::time::Instant::now();
                if round == 0 {
                    std::thread::spawn(move || {
                        std::thread::sleep(std::time::Duration::from_millis(if out { 330 } else { 260 }));
                        *crate::flight::WANTED.lock().unwrap() = Some(out as u32);
                    });
                }
                let change = || if out { show_window(window) } else { minimise(window) };
                let done = if std::env::var("GLIMT_OLD").is_ok() { fly_picture(window, icon, out, style, 1, None, change) } else { fly_bent(window, icon, out, style, 1, None, &change, &|| true) };
                let all = began.elapsed();
                let mut seen = std::mem::take(&mut *SEEN.lock().unwrap());
                seen.dedup();
                let frames = std::mem::take(&mut *FRAMES.lock().unwrap());
                let ms = |d: std::time::Duration| d.as_secs_f32() * 1000.0;
                let mut gaps: Vec<f32> = frames.iter().skip(2).map(|f| ms(f.1)).collect();
                gaps.sort_by(f32::total_cmp);
                let work = frames.iter().map(|f| ms(f.0)).sum::<f32>() / frames.len().max(1) as f32;
                println!("{round} {}: first after {:.0} ms, {} frames, {:.0} ms in all, work {work:.1} ms a frame, gap middle {:.1} worst {:.1}, over 20 ms: {} {:?}, on the screen: {}", if out { "open " } else { "close" }, ms(all) - frames.iter().map(|f| ms(f.1)).sum::<f32>(), frames.len(), ms(all), gaps.get(gaps.len() / 2).unwrap_or(&0.0), gaps.last().unwrap_or(&0.0), gaps.iter().filter(|g| **g > 20.0).count(), done.is_ok(), seen.len());
                std::thread::sleep(std::time::Duration::from_millis(500));
                if let Some((name, w, h, mut pixels)) = crate::flight::PICTURED.lock().unwrap().take() {
                    pixels.chunks_exact_mut(4).for_each(|p| (0..3).for_each(|c| p[c] = (p[c] as u32 + (255 - p[3] as u32) * 40 / 255).min(255) as u8));
                    pixels.chunks_exact_mut(4).for_each(|p| p[3] = 255);
                    let g = crate::draw::Gfx::new().unwrap();
                    crate::draw::save_png(&g.images, &format!("glimt-mac-genie-kort-{name}.png"), w, h, &pixels).unwrap();
                }
            }
        }
        _ = other.kill();
    }

    /// What is really seen in the middle of a window of a real program while it goes and comes back: where the picture jumps, turns white or stands still.
    /// Takes a window with this in its title, which has to be open.
    #[test]
    #[ignore]
    fn what_is_seen_on_the_way() {
        unsafe { windows::Win32::UI::HiDpi::SetThreadDpiAwarenessContext(windows::Win32::UI::HiDpi::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
        _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        unsafe extern "system" fn each(window: HWND, out: LPARAM) -> BOOL {
            let mut text = [0u16; 200];
            let many = unsafe { GetWindowTextW(window, &mut text) } as usize;
            if unsafe { IsWindowVisible(window) }.as_bool() && String::from_utf16_lossy(&text[..many]).contains("GlimtProbe") {
                unsafe { *(out.0 as *mut isize) = window.0 as isize };
                return false.into();
            }
            true.into()
        }
        let mut found = 0isize;
        for _ in 0..60 {
            _ = unsafe { EnumWindows(Some(each), LPARAM(&mut found as *mut _ as isize)) };
            if found != 0 { break; }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        assert!(found != 0, "the other window");
        std::thread::sleep(std::time::Duration::from_millis(1200));
        crate::flight::gpu().unwrap();
        let style = std::env::var("GLIMT_STYLE").ok().and_then(|s| s.parse().ok()).unwrap_or(POUR);
        let screen = unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) };
        let icon = RECT { left: screen.0 / 2 - 28, top: screen.1 - 80, right: screen.0 / 2 + 28, bottom: screen.1 - 24 };
        // A window that is minimised with its own button: is there still time for a picture when Windows tells?
        let window = HWND(found as _);
        minimise(window);
        let start = std::time::Instant::now();
        let late = crate::flight::ready().unwrap().take(window);
        println!("after its own button: a picture {} after {} ms", late.is_ok(), start.elapsed().as_millis());
        std::thread::sleep(std::time::Duration::from_millis(700));
        show_window(window);
        std::thread::sleep(std::time::Duration::from_millis(1000));
        for out in [false, true, false, true] {
            if !out && std::env::var("GLIMT_OLD").is_err() {
                prepare_flight(HWND(found as _));
                std::thread::sleep(std::time::Duration::from_millis(80)); // as long as a finger is down
            }
            let start = std::time::Instant::now();
            let ms = move || start.elapsed().as_secs_f32() * 1000.0;
            let eye = std::thread::spawn(move || unsafe {
                windows::Win32::UI::HiDpi::SetThreadDpiAwarenessContext(windows::Win32::UI::HiDpi::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
                let dc = windows::Win32::Graphics::Gdi::GetDC(None);
                let mut runs: Vec<(f32, u32)> = vec![];
                while ms() < 1100.0 {
                    let colour = windows::Win32::Graphics::Gdi::GetPixel(dc, 1000, 520).0;
                    let far = |a: u32, b: u32| (0..3).any(|i| ((a >> (8 * i)) & 255).abs_diff((b >> (8 * i)) & 255) > 24);
                    if runs.last().is_none_or(|r| far(r.1, colour)) { runs.push((ms(), colour)); }
                    std::thread::sleep(std::time::Duration::from_millis(12)); // looking holds Windows up, so not more often
                }
                windows::Win32::Graphics::Gdi::ReleaseDC(None, dc);
                runs
            });
            let changed = std::sync::Mutex::new((0.0, 0.0));
            let window = HWND(found as _);
            let change = || {
                let began = ms();
                if out { show_window(window) } else { minimise(window) }
                *changed.lock().unwrap() = (began, ms());
                std::thread::spawn(move || {
                    while unsafe { IsIconic(HWND(found as _)) }.as_bool() == out && ms() < 1500.0 { std::thread::sleep(std::time::Duration::from_millis(1)); }
                    println!("    the window itself {} at {:.0}", if out { "is back" } else { "is gone" }, ms());
                });
            };
            let old = std::env::var("GLIMT_OLD").is_ok();
            let done = if old { fly_picture(window, icon, out, style, 1, None, change) } else { fly_bent(window, icon, out, style, 1, None, &change, &|| true) };
            let end = ms();
            let runs = eye.join().unwrap();
            let (asked, answered) = *changed.lock().unwrap();
            println!("{} {:?}: asked at {:.0}, answered {:.0}, flight over at {end:.0}; seen {}", if out { "open " } else { "close" }, done.is_ok(), asked, answered, runs.iter().map(|(t, c)| format!("{t:.0}:{:02x}{:02x}{:02x}", c & 255, c >> 8 & 255, c >> 16 & 255)).collect::<Vec<_>>().join(" "));
        }
        shell_close_probe(found);
    }

    fn shell_close_probe(window: isize) {
        close(HWND(window as _));
    }

    /// A window that is asked back says for a moment that it is where minimised ones are. Nothing may fly there.
    #[test]
    fn a_window_far_outside_has_not_come_back() {
        assert!(!arrived(&RECT { left: -32000, top: -32000, right: -31840, bottom: -31972 }));
        assert!(!arrived(&RECT::default()));
        assert!(arrived(&RECT { left: 100, top: 100, right: 900, bottom: 700 }));
    }

    #[test]
    fn every_flight_starts_on_the_window_and_ends_in_the_icon() {
        let (large, icon) = (RECT { left: 100, top: 100, right: 1100, bottom: 800 }, RECT { left: 500, top: 1000, right: 560, bottom: 1060 });
        for style in 0..=BLIND {
            let pieces = pieces(style);
            let start = flight(style, pieces, large, icon, 0.0);
            assert!(start.iter().all(|(_, p, c)| *c > 0.99 && p.left >= large.left - 1 && p.right <= large.right + 1 && p.top >= large.top - 1 && p.bottom <= large.bottom + 1), "{style} starts on the window");
            let end = flight(style, pieces, large, icon, 1.0);
            assert!(end.iter().all(|(_, _, c)| *c < 0.01), "{style} is gone at the end");
            if style != FADE {
                assert!(end.iter().all(|(_, p, _)| p.left >= icon.left - 2 && p.right <= icon.right + 2 && p.top >= icon.top - 2 && p.bottom <= icon.bottom + 2), "{style} ends in the icon: {:?}", end.iter().map(|e| e.1).collect::<Vec<_>>());
            }
        }
        // The genie's pieces cover the whole window, top to bottom, and the side by the icon narrows first.
        // The mesh starts as the whole window and ends in the icon too, in every way that has one.
        for style in 0..=BLIND {
            let (all, clear, _) = mesh(style, large, icon, 0.0);
            let far = |i: usize| all.iter().map(|c| c.place[i]).fold((f32::MAX, f32::MIN), |(a, b), n| (a.min(n), b.max(n)));
            assert!(clear > 0.99 && (far(0).0 - 100.0).abs() <= 1.0 && (far(0).1 - 1100.0).abs() <= 1.0 && (far(1).0 - 100.0).abs() <= 1.0 && (far(1).1 - 800.0).abs() <= 1.0, "{style}: {:?} {:?}", far(0), far(1));
            for gone in [0.0, 0.2, 0.5, 0.8, 1.0] {
                let all = mesh(style, large, icon, gone).0;
                assert!(all.len() % 6 == 0 && all.len() <= 6 * 256 && all.iter().all(|c| c.at.iter().all(|n| (-0.01..=1.01).contains(n))), "{style} {gone}");
                // Every triangle turns the same way, or the graphics card would leave it out.
                assert!(all.chunks(3).all(|t| (t[1].place[0] - t[0].place[0]) * (t[2].place[1] - t[0].place[1]) - (t[1].place[1] - t[0].place[1]) * (t[2].place[0] - t[0].place[0]) >= -0.01), "{style} {gone}");
            }
        }
        let half = flight(GENIE, 28, large, icon, 0.4);
        assert!(half.windows(2).all(|p| p[0].1.bottom >= p[1].1.top));
        assert!(half[27].1.right - half[27].1.left < half[0].1.right - half[0].1.left);
        // The funnel of the Mac layout, as pieces: which part of the window, and where it is.
        let funnelled = |pieces, gone| {
            funnel(pieces, large, icon, gone).1.windows(2).map(|p| {
                let (c0, c1) = ((p[0][2] + p[1][2]) / 2.0, (p[0][3] + p[1][3]) / 2.0);
                let part = RECT { left: 0, right: 1000, top: (700.0 * p[0][0]).round() as i32, bottom: (700.0 * p[1][0]).round() as i32 };
                (part, RECT { left: c0.round() as i32, right: c1.round() as i32, top: p[0][1].round() as i32, bottom: p[1][1].round() as i32 })
            }).collect::<Vec<_>>()
        };
        // While it is pulled the far side lies still, and the funnel only gets narrower towards the icon, with no step that can be seen.
        let pulled = funnelled(96, 0.18);
        assert!((pulled[0].1.top - large.top).abs() <= 1 && pulled[95].1.bottom > large.bottom + 20, "{:?}", pulled[95].1);
        for gone in [0.1, 0.25, 0.4, 0.55, 0.7, 0.85] {
            let all = funnelled(96, gone);
            assert!(all.windows(2).all(|p| p[0].1.bottom == p[1].1.top && p[0].0.bottom == p[1].0.top), "no gaps at {gone}");
            assert!(all.windows(2).all(|p| (0..=12).contains(&(p[1].1.left - p[0].1.left)) && (0..=12).contains(&(p[0].1.right - p[1].1.right))), "{gone}: {:?}", all.windows(2).map(|p| p[1].1.left - p[0].1.left).max());
        }
        // Out of the island above: no gaps between the strips, and never wider near it than further down.
        let island = RECT { left: 560, top: 8, right: 680, bottom: 46 };
        for gone in [0.9, 0.6, 0.3, 0.1] {
            let open = flight(WARP, 96, large, island, gone);
            assert!(open.windows(2).all(|p| p[0].1.bottom == p[1].1.top && p[0].1.right - p[0].1.left <= p[1].1.right - p[1].1.left), "{gone}");
        }
        // The round ones cover their place without gaps, and end as the whole window.
        for style in [BECOME, DROP, BLIND] {
            for step in 1..40 {
                let all = flight_out(style, 33, large, island, step as f32 / 40.0);
                assert!(all.windows(2).all(|p| p[0].1.bottom == p[1].1.top) && all.iter().all(|(part, p, _)| part.left >= 0 && part.top >= 0 && part.right <= 1000 && part.bottom <= 700 && (p.bottom <= p.top || part.bottom > part.top && part.right > part.left)), "{style} at {step}");
            }
            let end = flight_out(style, 33, large, island, 1.0);
            assert!(end[16] == (RECT { left: 0, top: 0, right: 1000, bottom: 700 }, large, 1.0), "{style}: {:?}", end[16]);
        }
        // Nothing of this is for those without the Mac layout: the flights are those of 0.11.1.
        assert!((flight_time(GENIE, 1), pieces(GENIE), gone(GENIE, false, 0.25), gone(ZOOM, true, 0.5)) == (0.48, 28, 0.15625, 0.125));
        bent_flights(false);
        assert!(!BENT.load(Ordering::Relaxed) && crate::flight::ready().is_none());
        // A dock at the side.
        let side = flight(GENIE, 28, large, RECT { left: 1800, top: 400, right: 1860, bottom: 460 }, 0.4);
        assert!(side[27].1.bottom - side[27].1.top < side[0].1.bottom - side[0].1.top);
    }
}

/// Living pictures of windows, on a stage of their own over the panel that frames them. Clicks go through it.
pub struct Pictures {
    /// The window that each lies in, and the picture itself. One for each, because Windows rounds the corners of windows and not of pictures.
    pictures: Vec<(HWND, isize)>,
}

/// How wide and high what is seen of a window is, also when it is minimised.
pub fn shape_of(window: HWND) -> Option<(i32, i32)> {
    unsafe {
        let mut r = RECT::default();
        if IsIconic(window).as_bool() {
            let mut place = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
            GetWindowPlacement(window, &mut place).ok()?;
            r = place.rcNormalPosition;
            if place.flags.contains(WPF_RESTORETOMAXIMIZED) {
                let mut screen = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
                GetMonitorInfoW(MonitorFromRect(&r, MONITOR_DEFAULTTONEAREST), &mut screen).ok().ok()?;
                r = screen.rcWork;
            }
        } else {
            DwmGetWindowAttribute(window, DWMWA_EXTENDED_FRAME_BOUNDS, &mut r as *mut _ as *mut c_void, size_of::<RECT>() as u32).ok()?;
        }
        Some((r.right - r.left, r.bottom - r.top)).filter(|s| s.0 > 0 && s.1 > 0)
    }
}

/// The part of the picture of a window that is seen on the screen. Around it lies a frame for the pointer, which is black in the picture.
fn without_frame(window: HWND, size: (i32, i32)) -> RECT {
    let whole = RECT { left: 0, top: 0, right: size.0, bottom: size.1 };
    let (mut r, mut seen) = (RECT::default(), RECT::default());
    unsafe {
        if IsIconic(window).as_bool() || GetWindowRect(window, &mut r).is_err() || DwmGetWindowAttribute(window, DWMWA_EXTENDED_FRAME_BOUNDS, &mut seen as *mut _ as *mut c_void, size_of::<RECT>() as u32).is_err() {
            return whole;
        }
        if IsZoomed(window).as_bool() {
            // What hangs over the edges of the screen is not seen either.
            let mut screen = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            if GetMonitorInfoW(MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST), &mut screen).as_bool() {
                let s = screen.rcMonitor;
                seen = RECT { left: seen.left.max(s.left), top: seen.top.max(s.top), right: seen.right.min(s.right), bottom: seen.bottom.min(s.bottom) };
            }
        }
    }
    inside(r, seen, size).unwrap_or(whole)
}

/// Where `seen` is in a picture of all of `r`. None if the picture is of something else, or next to nothing would be left.
fn inside(r: RECT, seen: RECT, size: (i32, i32)) -> Option<RECT> {
    let part = RECT { left: seen.left - r.left, top: seen.top - r.top, right: seen.right - r.left, bottom: seen.bottom - r.top };
    ((r.right - r.left, r.bottom - r.top) == size && part.left >= 0 && part.top >= 0 && part.right <= size.0 && part.bottom <= size.1 && 2 * (part.right - part.left) > size.0 && 2 * (part.bottom - part.top) > size.1).then_some(part)
}

impl Pictures {
    /// Each window is shown as large as fits in its place on the screen. Invisible until `show`.
    pub fn new(windows: &[(HWND, RECT)], round: bool) -> Result<Self> {
        unsafe {
            let style = WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT | WS_EX_LAYERED | WS_EX_NOREDIRECTIONBITMAP;
            let mut all = Pictures { pictures: vec![] };
            for (window, place) in windows {
                let stage = CreateWindowExW(style, w!("Static"), None, WS_POPUP, place.left, place.top, place.right - place.left, place.bottom - place.top, None, None, None, None)?;
                let Ok(picture) = DwmRegisterThumbnail(stage, *window) else {
                    _ = DestroyWindow(stage);
                    continue;
                };
                all.pictures.push((stage, picture));
                _ = SetLayeredWindowAttributes(stage, COLORREF(0), 255, LWA_ALPHA);
                let Some(size) = DwmQueryThumbnailSourceSize(picture).ok().filter(|s| s.cx > 0 && s.cy > 0) else { continue };
                let part = without_frame(*window, (size.cx, size.cy));
                let to = fitted((part.right - part.left, part.bottom - part.top), *place);
                // The window is as large as the picture, so that the corners of both are the same.
                _ = SetWindowPos(stage, None, to.left, to.top, to.right - to.left, to.bottom - to.top, SWP_NOACTIVATE | SWP_NOZORDER);
                let corners = if round { DWMWCP_ROUND } else { DWMWCP_DONOTROUND };
                _ = DwmSetWindowAttribute(stage, DWMWA_WINDOW_CORNER_PREFERENCE, &corners as *const _ as *const c_void, 4);
                _ = DwmSetWindowAttribute(stage, DWMWA_BORDER_COLOR, &0xFFFF_FFFEu32 as *const _ as *const c_void, 4); // none
                let look = DWM_THUMBNAIL_PROPERTIES { dwFlags: DWM_TNP_RECTDESTINATION | DWM_TNP_RECTSOURCE | DWM_TNP_OPACITY | DWM_TNP_VISIBLE, rcDestination: RECT { left: 0, top: 0, right: to.right - to.left, bottom: to.bottom - to.top }, rcSource: part, opacity: 0, fVisible: true.into(), ..Default::default() };
                _ = DwmUpdateThumbnailProperties(picture, &look);
                _ = ShowWindow(stage, SW_SHOWNOACTIVATE);
            }
            Ok(all)
        }
    }

    /// The panel is shown by Windows a moment after it has been asked to, and would land on top.
    pub fn show(&self, clear: f32) {
        let look = DWM_THUMBNAIL_PROPERTIES { dwFlags: DWM_TNP_OPACITY, opacity: (clear.clamp(0.0, 1.0) * 255.0) as u8, ..Default::default() };
        for (stage, picture) in &self.pictures {
            unsafe {
                _ = SetWindowPos(*stage, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
                _ = DwmUpdateThumbnailProperties(*picture, &look);
            }
        }
    }
}

impl Drop for Pictures {
    fn drop(&mut self) {
        for (stage, picture) in &self.pictures {
            _ = unsafe { (DwmUnregisterThumbnail(*picture), DestroyWindow(*stage)) };
        }
    }
}

/// The largest place with the shape of `size` in the middle of `place`. Nothing gets larger than it is.
fn fitted((wide, high): (i32, i32), place: RECT) -> RECT {
    let (w, h) = ((place.right - place.left) as f32, (place.bottom - place.top) as f32);
    let scale = (w / wide as f32).min(h / high as f32).min(1.0);
    let (x, y, hw, hh) = ((place.left + place.right) as f32 / 2.0, (place.top + place.bottom) as f32 / 2.0, wide as f32 * scale / 2.0, high as f32 * scale / 2.0);
    RECT { left: (x - hw).round() as i32, top: (y - hh).round() as i32, right: (x + hw).round() as i32, bottom: (y + hh).round() as i32 }
}

pub fn close(window: HWND) {
    _ = unsafe { PostMessageW(Some(window), WM_CLOSE, WPARAM(0), LPARAM(0)) }; // the program may still ask about unsaved work
}

/// A maximised window gets its own size back, and any other fills the screen.
pub fn zoom(window: HWND) {
    _ = unsafe { ShowWindowAsync(window, if IsZoomed(window).as_bool() { SW_RESTORE } else { SW_MAXIMIZE }) };
}

/// Presses a key for the program of a window, together with 1 for Ctrl, 2 for Shift and 4 for Alt.
pub fn press(window: HWND, key: u16, with: u8) {
    if cfg!(test) {
        return; // a test must never press the user's keys
    }
    let window = window.0 as isize;
    std::thread::spawn(move || {
        let window = HWND(window as _);
        show_window(window);
        // Only ever to the window it was meant for. Any other in front, and nothing is pressed.
        if !(0..20).any(|_| {
            std::thread::sleep(std::time::Duration::from_millis(30));
            unsafe { GetForegroundWindow() == window }
        }) {
            return;
        }
        let input = |key, flags| INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: key, dwFlags: flags, ..Default::default() } } };
        let held: Vec<VIRTUAL_KEY> = [VK_CONTROL, VK_SHIFT, VK_MENU].into_iter().enumerate().filter(|(i, _)| with & (1 << i) != 0).map(|(_, key)| key).collect();
        let mut keys: Vec<INPUT> = held.iter().map(|key| input(*key, Default::default())).collect();
        keys.extend([input(VIRTUAL_KEY(key), Default::default()), input(VIRTUAL_KEY(key), KEYEVENTF_KEYUP)]);
        keys.extend(held.iter().rev().map(|key| input(*key, KEYEVENTF_KEYUP)));
        unsafe { SendInput(&keys, size_of::<INPUT>() as i32) };
    });
}

/// The desktop of Explorer opens it, as if from a shortcut there.
pub fn launch_by_explorer(path: &str) -> windows::core::Result<()> {
    use windows::Win32::System::Variant::VARIANT;
    use windows::core::{BSTR, Interface};
    unsafe {
        let windows: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_LOCAL_SERVER)?;
        let mut found = 0;
        let desktop = windows.FindWindowSW(&VARIANT::from(CSIDL_DESKTOP as i32), &VARIANT::default(), SWC_DESKTOP, &mut found, SWFO_NEEDDISPATCH)?;
        let browser: IShellBrowser = desktop.cast::<IServiceProvider>()?.QueryService(&SID_STopLevelBrowser)?;
        let background: IDispatch = browser.QueryActiveShellView()?.GetItemObject(SVGIO_BACKGROUND)?;
        let shell: IShellDispatch2 = background.cast::<IShellFolderViewDual>()?.Application()?.cast()?;
        shell.ShellExecute(&BSTR::from(path), &VARIANT::from(BSTR::new()), &VARIANT::from(BSTR::new()), &VARIANT::from(BSTR::from("open")), &VARIANT::from(SW_SHOWNORMAL.0))
    }
}

/// Programs that are part of Windows itself, which must never be ended.
const KEPT: [&str; 6] = ["explorer.exe", "applicationframehost.exe", "glimt.exe", "svchost.exe", "searchhost.exe", "startmenuexperiencehost.exe"];

/// Closes the windows, and a moment later ends what is left of their programs with everything that they started, unless one of them still shows a window, such as a question about unsaved work.
pub fn quit(windows: Vec<HWND>) {
    if cfg!(test) {
        return; // the monkey clicks Close too, and the programs on this computer are real
    }
    windows.iter().for_each(|window| close(*window));
    let ids: Vec<u32> = windows.iter().map(|window| { let mut id = 0; unsafe { GetWindowThreadProcessId(*window, Some(&mut id)) }; id }).filter(|id| *id != 0).collect();
    let windows: Vec<isize> = windows.iter().map(|w| w.0 as isize).collect();
    std::thread::spawn(move || {
        let before = processes(true);
        std::thread::sleep(std::time::Duration::from_millis(2500));
        let still = windows.iter().any(|w| unsafe { IsWindow(Some(HWND(*w as _))).as_bool() && IsWindowVisible(HWND(*w as _)).as_bool() });
        // A program that asked about unsaved work is left alone.
        if still {
            return;
        }
        // It may be saving without its window. What lives in the tray stays until then and is ended after that.
        let same = |all: &[Process], id: u32| before.iter().any(|b| b.0 .0 == id && all.iter().any(|p| p.0 .0 == id && p.2 == b.2));
        let mut all = processes(true);
        for _ in 0..10 {
            if !ids.iter().any(|id| same(&all, *id)) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_secs(1));
            all = processes(true);
        }
        // Windows gives the number of a program that has ended to another.
        let tops: std::collections::BTreeSet<u32> = ids.iter().filter(|id| same(&all, **id)).map(|id| top(&all, *id)).collect();
        for id in tops {
            for (child, _) in family(&all, id, &shows_window) {
                end(child);
            }
        }
    });
}

/// A program and what it takes: processor in percent of the whole computer, memory in bytes.
#[derive(Clone, Debug, Default)]
pub struct Hog {
    pub name: String,
    pub cpu: f32,
    pub ram: u64,
    pub ids: Vec<u32>,
    /// The program file, for its icon.
    pub path: String,
    /// It has a window, so it can be closed like from the dock.
    pub windowed: bool,
}

/// The programs that take the most right now. `before` keeps the processor time of each process until the next look.
pub fn hogs(before: &mut HashMap<u32, u64>, seconds: f32) -> Vec<Hog> {
    use windows::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX};
    let cores = std::thread::available_parallelism().map_or(1, |n| n.get()) as f32;
    let windowed = windowed_ids();
    let mut groups: HashMap<String, Hog> = HashMap::new();
    let mut now = HashMap::new();
    for ((id, _), name, _) in processes(false).into_iter().filter(|p| p.0 .0 > 4) {
        let (mut time, mut ram) = (0, 0);
        unsafe {
            let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, id) else { continue };
            let mut times = [FILETIME::default(); 4];
            if windows::Win32::System::Threading::GetProcessTimes(process, &mut times[0], &mut times[1], &mut times[2], &mut times[3]).is_ok() {
                time = [times[2], times[3]].iter().map(|t| (t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64).sum();
            }
            let mut memory = PROCESS_MEMORY_COUNTERS_EX { cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32, ..Default::default() };
            if K32GetProcessMemoryInfo(process, &mut memory as *mut _ as *mut PROCESS_MEMORY_COUNTERS, memory.cb).as_bool() {
                ram = memory.PrivateUsage as u64;
            }
            _ = CloseHandle(process);
        }
        let used = before.get(&id).map_or(0, |t| time.saturating_sub(*t));
        now.insert(id, time);
        let hog = groups.entry(name.to_lowercase()).or_insert_with(|| Hog { name: name.trim_end_matches(".exe").trim_end_matches(".EXE").into(), ..Default::default() });
        hog.cpu += used as f32 / (seconds * 10_000_000.0 * cores) * 100.0;
        hog.ram += ram;
        hog.ids.push(id);
        hog.windowed |= windowed.contains(&id);
    }
    *before = now;
    let mut all: Vec<Hog> = groups.into_values().filter(|h| !KEPT.contains(&format!("{}.exe", h.name.to_lowercase()).as_str())).collect();
    all.sort_by(|a, b| (b.cpu, b.ram).partial_cmp(&(a.cpu, a.ram)).unwrap_or(std::cmp::Ordering::Equal));
    all.truncate(8);
    for hog in &mut all {
        hog.path = hog.ids.iter().find_map(|id| crate::sys::path_of_process(*id)).unwrap_or_default();
    }
    all
}

/// Processes with a window that can be seen.
fn windowed_ids() -> std::collections::HashSet<u32> {
    unsafe extern "system" fn look(window: HWND, data: LPARAM) -> BOOL {
        let found = unsafe { &mut *(data.0 as *mut std::collections::HashSet<u32>) };
        let mut r = RECT::default();
        if unsafe { IsWindowVisible(window) }.as_bool() && (unsafe { IsIconic(window) }.as_bool() || unsafe { GetWindowRect(window, &mut r) }.is_ok() && r.right - r.left > 40 && r.bottom - r.top > 40) {
            let mut id = 0;
            unsafe { GetWindowThreadProcessId(window, Some(&mut id)) };
            found.insert(id);
        }
        true.into()
    }
    let mut found = std::collections::HashSet::new();
    _ = unsafe { EnumWindows(Some(look), LPARAM(&mut found as *mut _ as isize)) };
    found
}

/// Closes a program by its processes, the same way as Close in the dock.
pub fn end_program(ids: &[u32]) {
    unsafe extern "system" fn look(window: HWND, data: LPARAM) -> BOOL {
        let (ids, found) = unsafe { &mut *(data.0 as *mut (&[u32], Vec<HWND>)) };
        let mut id = 0;
        unsafe { GetWindowThreadProcessId(window, Some(&mut id)) };
        if ids.contains(&id) && unsafe { IsWindowVisible(window) }.as_bool() {
            found.push(window);
        }
        true.into()
    }
    let mut data: (&[u32], Vec<HWND>) = (ids, vec![]);
    _ = unsafe { EnumWindows(Some(look), LPARAM(&mut data as *mut _ as isize)) };
    if !data.1.is_empty() {
        quit(data.1);
    }
}

/// Whether there is something in the recycle bin.
pub fn bin_full() -> bool {
    let mut info = SHQUERYRBINFO { cbSize: std::mem::size_of::<SHQUERYRBINFO>() as u32, ..Default::default() };
    unsafe { SHQueryRecycleBinW(None, &mut info) }.is_ok() && info.i64NumItems > 0
}

/// Empties the recycle bin after Windows has asked.
pub fn empty_bin(owner: HWND) {
    if !cfg!(test) {
        _ = unsafe { SHEmptyRecycleBinW(Some(owner), None, 0) };
    }
}

/// What tells how loud the computer plays right now.
pub fn meter() -> Option<windows::Win32::Media::Audio::Endpoints::IAudioMeterInformation> {
    sound_part().ok()
}

/// The program that a process belongs to. Apps that are made of web pages leave the sound to a process of Edge.
pub fn program_behind(id: u32) -> Option<String> {
    let path = sys::path_of_process(id)?;
    if !path.to_lowercase().ends_with(r"\msedgewebview2.exe") {
        return Some(path);
    }
    let all = processes(false);
    let (mut id, mut name) = (id, "msedgewebview2.exe".to_string());
    for _ in 0..8 {
        id = all.iter().find(|p| p.0.0 == id)?.0.1;
        name = all.iter().find(|p| p.0.0 == id)?.1.to_lowercase();
        if name != "msedgewebview2.exe" {
            break;
        }
    }
    (name != "msedgewebview2.exe").then(|| sys::path_of_process(id)).flatten()
}

/// Id and parent, name and when it started, of every process.
type Process = ((u32, u32), String, u64);

/// Id, parent, name and start of every process.
fn processes(started: bool) -> Vec<Process> {
    use windows::Win32::System::Diagnostics::ToolHelp::*;
    let mut all = vec![];
    unsafe {
        let Ok(snapshot) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return all };
        let mut entry = PROCESSENTRY32W { dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(snapshot, &mut entry).is_ok();
        while more {
            let length = entry.szExeFile.iter().position(|c| *c == 0).unwrap_or(entry.szExeFile.len());
            let mut start = 0;
            if started && let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, entry.th32ProcessID) {
                let mut times = [FILETIME::default(); 4];
                if windows::Win32::System::Threading::GetProcessTimes(process, &mut times[0], &mut times[1], &mut times[2], &mut times[3]).is_ok() {
                    start = (times[0].dwHighDateTime as u64) << 32 | times[0].dwLowDateTime as u64;
                }
                _ = CloseHandle(process);
            }
            all.push(((entry.th32ProcessID, entry.th32ParentProcessID), String::from_utf16_lossy(&entry.szExeFile[..length]), start));
            more = Process32NextW(snapshot, &mut entry).is_ok();
        }
        _ = CloseHandle(snapshot);
    }
    all
}

/// Where the program with this name lies, if it runs.
pub fn running(name: &str) -> Option<String> {
    processes(false).iter().find(|p| p.1.to_lowercase().strip_suffix(".exe") == Some(name)).and_then(|p| sys::path_of_process(p.0.0))
}

/// Whether `child` was started by `parent`: Windows gives a dead parent's id to new processes.
fn started_by(child: &Process, parent: &Process) -> bool {
    child.0 .1 == parent.0 .0 && child.0 .0 != parent.0 .0 && (child.2 == 0 || parent.2 == 0 || child.2 >= parent.2)
}

/// The program that a helper belongs to: Steam for steamwebhelper, Chrome for the other chrome. A game that Steam started is its own.
fn top(all: &[Process], id: u32) -> u32 {
    let stem = |p: &Process| p.1.to_lowercase().trim_end_matches(".exe").to_string();
    let mut at = id;
    for _ in 0..16 {
        let Some(me) = all.iter().find(|p| p.0 .0 == at) else { break };
        match all.iter().find(|p| started_by(me, p) && !KEPT.contains(&p.1.to_lowercase().as_str()) && stem(me).starts_with(&stem(p))) {
            Some(parent) => at = parent.0 .0,
            None => break,
        }
    }
    at
}

/// The process and all that it has started, children first. What still shows a window, such as a game that a launcher started, is spared with all it started.
fn family(all: &[Process], root: u32, shows: &dyn Fn(u32) -> bool) -> Vec<(u32, String)> {
    let Some(me) = all.iter().find(|p| p.0 .0 == root) else { return vec![] };
    if KEPT.contains(&me.1.to_lowercase().as_str()) || shows(root) {
        return vec![];
    }
    let mut found: Vec<_> = all.iter().filter(|p| started_by(p, me)).flat_map(|p| family(all, p.0 .0, shows)).collect();
    found.push((root, me.1.clone()));
    found
}

fn shows_window(id: u32) -> bool {
    unsafe extern "system" fn look(window: HWND, data: LPARAM) -> BOOL {
        let (id, found) = unsafe { &mut *(data.0 as *mut (u32, bool)) };
        let mut owner = 0;
        unsafe { GetWindowThreadProcessId(window, Some(&mut owner)) };
        // A minimised game still has a window, and must not be ended with its launcher.
        if owner == *id && unsafe { IsWindowVisible(window) }.as_bool() {
            let mut r = RECT::default();
            *found |= unsafe { IsIconic(window) }.as_bool() || unsafe { GetWindowRect(window, &mut r) }.is_ok() && r.right - r.left > 40 && r.bottom - r.top > 40;
        }
        (!*found).into()
    }
    let mut data = (id, false);
    _ = unsafe { EnumWindows(Some(look), LPARAM(&mut data as *mut _ as isize)) };
    data.1
}

fn end(id: u32) {
    unsafe {
        if let Ok(process) = OpenProcess(PROCESS_TERMINATE, false, id) {
            _ = TerminateProcess(process, 0);
            _ = CloseHandle(process);
        }
    }
}

/// The program that a shortcut starts.
pub fn shortcut_target(path: &str) -> Option<String> {
    unsafe {
        let item: IShellItem2 = SHCreateItemFromParsingName(&HSTRING::from(path), None::<&IBindCtx>).ok()?;
        Some(owned(item.GetString(&PKEY_Link_TargetParsingPath).ok()?))
    }
}

/// Whether a shortcut tells its program what to do.
pub fn has_arguments(path: &str) -> bool {
    unsafe {
        let item: Result<IShellItem2> = SHCreateItemFromParsingName(&HSTRING::from(path), None::<&IBindCtx>);
        item.and_then(|i| i.GetString(&PKEY_Link_Arguments)).is_ok_and(|text| !owned(text).trim().is_empty())
    }
}

fn owned(text: PWSTR) -> String {
    unsafe {
        let copy = text.to_string().unwrap_or_default();
        CoTaskMemFree(Some(text.0 as *const c_void));
        copy
    }
}

// ---------- programs to search ----------

/// Name and address of everything in the Start menu, those of the Store included, and whether it is something else than an app, see `apps`.
/// That is only found by its name: a tool, and with `others` a manual or what removes a program too.
pub fn all_programs(others: bool) -> Result<Vec<(String, String, bool)>> {
    let all = start_menu()?;
    let kinds = crate::apps::sorted(&all, &std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into()));
    Ok(all.into_iter().zip(kinds).filter(|(_, kind)| others || *kind != crate::apps::Kind::Other).map(|(e, kind)| (e.name, format!(r"shell:AppsFolder\{}", e.id), kind != crate::apps::Kind::App)).collect())
}

/// Everything that Windows has in the Start menu.
pub fn start_menu() -> Result<Vec<crate::apps::Entry>> {
    unsafe {
        let folder: IShellItem = SHCreateItemFromParsingName(w!("shell:AppsFolder"), None::<&IBindCtx>)?;
        let items: IEnumShellItems = folder.BindToHandler(None::<&IBindCtx>, &BHID_EnumItems)?;
        let mut programs = vec![];
        loop {
            let mut next = [None];
            _ = items.Next(&mut next, None);
            let [Some(item)] = next else { return Ok(programs) };
            if let (Ok(name), Ok(id)) = (item.GetDisplayName(SIGDN_NORMALDISPLAY), item.GetDisplayName(SIGDN_PARENTRELATIVEPARSING)) {
                let about = item.cast::<IShellItem2>().ok();
                let of = |key| about.as_ref().and_then(|item| item.GetString(key).ok()).map(|text| owned(text)).unwrap_or_default();
                programs.push(crate::apps::Entry { name: owned(name), id: owned(id), file: of(&PKEY_Link_TargetParsingPath), arguments: of(&PKEY_Link_Arguments) });
            }
        }
    }
}

pub fn clipboard_text() -> Option<String> {
    unsafe {
        OpenClipboard(None).ok()?;
        let text = open_text();
        _ = CloseClipboard();
        text
    }
}

/// The text in the clipboard, which has to be open.
unsafe fn open_text() -> Option<String> {
    const UNICODE_TEXT: u32 = 13;
    unsafe {
        let memory = HGLOBAL(GetClipboardData(UNICODE_TEXT).ok()?.0);
        let start = GlobalLock(memory) as *const u16;
        let text = (!start.is_null()).then(|| windows::core::PCWSTR(start).to_string().ok()).flatten();
        _ = GlobalUnlock(memory);
        text
    }
}

/// The texts that were copied last, newest first. They are never written to the disk.
pub static CLIPS: Mutex<Vec<String>> = Mutex::new(vec![]);
/// Off until the user wants it.
static KEEPS_CLIPS: AtomicBool = AtomicBool::new(false);

/// Begins or stops telling `window` when something is copied, with WM_CLIPBOARDUPDATE. What was kept is forgotten when it stops.
pub fn keep_clips(window: HWND, keep: bool) {
    if cfg!(test) || KEEPS_CLIPS.swap(keep, Ordering::SeqCst) == keep {
        return; // a test leaves what the user copies alone
    }
    _ = unsafe { if keep { AddClipboardFormatListener(window) } else { RemoveClipboardFormatListener(window) } };
    if !keep {
        CLIPS.lock().unwrap().clear();
    }
}

/// Remembers what was just copied. In a thread of its own, since the program that has it can take its time to hand it over.
pub fn remember_clip() {
    std::thread::spawn(|| {
        for _ in 0..8 {
            if unsafe { OpenClipboard(None) }.is_ok() {
                let text = unsafe { if is_secret() { None } else { open_text() } };
                _ = unsafe { CloseClipboard() };
                let mut clips = CLIPS.lock().unwrap();
                if let Some(text) = text && KEEPS_CLIPS.load(Ordering::SeqCst) {
                    add_clip(&mut clips, text);
                }
                return;
            }
            std::thread::sleep(Duration::from_millis(30)); // another program has it open
        }
    });
}

/// Whether the program that copied it says that nobody may keep it, as those for passwords do. The clipboard has to be open.
unsafe fn is_secret() -> bool {
    unsafe {
        let has = |format: u32| IsClipboardFormatAvailable(format).is_ok();
        if has(RegisterClipboardFormatW(w!("ExcludeClipboardContentFromMonitorProcessing"))) || has(RegisterClipboardFormatW(w!("Clipboard Viewer Ignore"))) {
            return true;
        }
        // This one is a number, and only 0 means no. One that cannot be read counts as that.
        let history = RegisterClipboardFormatW(w!("CanIncludeInClipboardHistory"));
        has(history) && GetClipboardData(history).ok().is_none_or(|data| {
            let memory = HGLOBAL(data.0);
            let number = GlobalLock(memory) as *const u32;
            let no = number.is_null() || GlobalSize(memory) < 4 || number.read_unaligned() == 0;
            _ = GlobalUnlock(memory);
            no
        })
    }
}

/// How many copied texts can be pinned.
pub const MOST_PINNED: usize = 10;

/// Pins a copied text or takes the pin away. A text that lost its pin is given back, to be kept as the others are.
pub fn pin_clip(pinned: &mut Vec<String>, text: &str) -> Option<String> {
    match pinned.iter().position(|p| p == text) {
        Some(i) => return Some(pinned.remove(i)),
        None if pinned.len() < MOST_PINNED => pinned.push(text.into()),
        None => {}
    }
    None
}

pub fn add_clip(clips: &mut Vec<String>, text: String) {
    const MOST: usize = 20; // more than are shown, for those who search among them
    const LONGEST: usize = 100_000;
    if text.trim().is_empty() || text.len() > LONGEST {
        return;
    }
    clips.retain(|old| *old != text);
    clips.insert(0, text);
    clips.truncate(MOST);
}

// ---------- status ----------

#[derive(Clone, Copy, PartialEq, Default)]
pub struct Status {
    /// Percent, 0 when muted, None without a sound device.
    pub volume: Option<u8>,
    pub online: bool,
    /// Percent and whether it is charging. None on a desktop computer.
    pub battery: Option<(u8, bool)>,
    /// Windows saves battery, so nothing moves just to look nice.
    pub saver: bool,
}

/// Asking about the network is slower, so that is only done when wanted.
pub fn status(with_network: bool) -> Status {
    unsafe {
        let sound = || -> Result<u8> {
            let volume: IAudioEndpointVolume = sound_part()?;
            Ok(if volume.GetMute()?.as_bool() { 0 } else { (volume.GetMasterVolumeLevelScalar()? * 100.0).round() as u8 })
        };
        let network = || CoCreateInstance::<_, INetworkListManager>(&NetworkListManager, None, CLSCTX_ALL)?.IsConnected();
        let mut power = SYSTEM_POWER_STATUS::default();
        _ = GetSystemPowerStatus(&mut power);
        Status {
            volume: sound().ok(),
            online: with_network && network().is_ok_and(|yes| yes.as_bool()),
            battery: (power.BatteryLifePercent <= 100 && power.BatteryFlag & 128 == 0).then_some((power.BatteryLifePercent, power.ACLineStatus == 1)),
            saver: power.SystemStatusFlag == 1,
        }
    }
}

// ---------- sound ----------

/// The loudspeaker itself, which sets the limit for everything else.
pub const MASTER: &str = "";
pub const SYSTEM_SOUNDS: &str = "system";

#[derive(Clone, PartialEq, Debug)]
pub struct Sound {
    /// Path of the program, or one of the two names above.
    pub program: String,
    /// 0 to 1.
    pub level: f32,
    pub muted: bool,
}

fn sound_part<T: Interface>() -> Result<T> {
    unsafe {
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        devices.GetDefaultAudioEndpoint(eRender, eMultimedia)?.Activate(CLSCTX_ALL, None)
    }
}

/// Somewhere that sound can come out.
#[derive(Clone, PartialEq, Debug)]
pub struct Speaker {
    pub name: String,
    pub id: String,
    /// The sound comes out here now.
    pub used: bool,
}

pub fn speakers() -> Vec<Speaker> {
    let id = |device: &IMMDevice| unsafe { device.GetId().map(|text| { let id = text.to_string().unwrap_or_default(); CoTaskMemFree(Some(text.0 as *const c_void)); id }) };
    let read = || -> Result<Vec<Speaker>> {
        unsafe {
            let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let (all, used) = (devices.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?, id(&devices.GetDefaultAudioEndpoint(eRender, eMultimedia)?)?);
            Ok((0..all.GetCount()?).filter_map(|i| {
                let (device, id) = (all.Item(i).ok()?, id(&all.Item(i).ok()?).ok()?);
                let name = device.OpenPropertyStore(STGM_READ).ok()?.GetValue(&PKEY_Device_FriendlyName).ok()?.to_string();
                Some(Speaker { name, used: id == used, id })
            }).collect())
        }
    };
    read().unwrap_or_default()
}

/// Windows has no documented way to choose the loudspeaker. This is what its own sound settings use, in the same shape since Windows 7,
/// as EarTrumpet, SoundSwitch and others describe it. Only the place of the last one matters, so the others have no arguments.
#[windows::core::interface("f8679f50-850a-41cf-9c72-430f290290c8")]
unsafe trait IPolicyConfig: windows::core::IUnknown {
    fn get_mix_format(&self) -> HRESULT;
    fn get_device_format(&self) -> HRESULT;
    fn reset_device_format(&self) -> HRESULT;
    fn set_device_format(&self) -> HRESULT;
    fn get_processing_period(&self) -> HRESULT;
    fn set_processing_period(&self) -> HRESULT;
    fn get_share_mode(&self) -> HRESULT;
    fn set_share_mode(&self) -> HRESULT;
    fn get_property_value(&self) -> HRESULT;
    fn set_property_value(&self) -> HRESULT;
    fn set_default_endpoint(&self, id: PCWSTR, role: ERole) -> HRESULT;
}

/// Calls keep their own device, as when it is chosen in Windows.
pub fn use_speaker(id: &str) -> Result<()> {
    const POLICY: windows::core::GUID = windows::core::GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);
    unsafe {
        let (policy, id): (IPolicyConfig, _) = (CoCreateInstance(&POLICY, None, CLSCTX_ALL)?, HSTRING::from(id));
        [eConsole, eMultimedia].into_iter().try_for_each(|role| policy.set_default_endpoint(PCWSTR(id.as_ptr()), role).ok())
    }
}

/// The volume of every program that has opened the sound device. A program may have several.
fn sessions() -> Result<Vec<(String, ISimpleAudioVolume)>> {
    unsafe {
        let all = sound_part::<IAudioSessionManager2>()?.GetSessionEnumerator()?;
        let mut found = vec![];
        for i in 0..all.GetCount()? {
            let Ok(session) = all.GetSession(i).and_then(|s| s.cast::<IAudioSessionControl2>()) else { continue };
            if session.GetState() == Ok(AudioSessionStateExpired) {
                continue;
            }
            let program = if session.IsSystemSoundsSession() == S_OK { Some(SYSTEM_SOUNDS.into()) } else { session.GetProcessId().ok().and_then(sys::path_of_process) };
            if let (Some(program), Ok(volume)) = (program, session.cast()) {
                found.push((program, volume));
            }
        }
        Ok(found)
    }
}

/// The loudspeaker first and then one entry for each program. Empty without a sound device.
pub fn sounds() -> Vec<Sound> {
    let read = || -> Result<Vec<Sound>> {
        unsafe {
            let master: IAudioEndpointVolume = sound_part()?;
            let mut sounds = vec![Sound { program: MASTER.into(), level: master.GetMasterVolumeLevelScalar()?, muted: master.GetMute()?.as_bool() }];
            for (program, volume) in sessions()? {
                if !sounds.iter().any(|s| s.program.eq_ignore_ascii_case(&program)) {
                    sounds.push(Sound { program, level: volume.GetMasterVolume()?, muted: volume.GetMute()?.as_bool() });
                }
            }
            Ok(sounds)
        }
    };
    read().unwrap_or_default()
}

/// Turns the volume of the computer up or down, and says what it became.
pub fn turn_volume(by: f32) -> Result<u8> {
    unsafe {
        let master: IAudioEndpointVolume = sound_part()?;
        let level = (master.GetMasterVolumeLevelScalar()? + by).clamp(0.0, 1.0);
        master.SetMasterVolumeLevelScalar(level, std::ptr::null())?;
        if by > 0.0 {
            master.SetMute(false, std::ptr::null())?;
        }
        Ok(if master.GetMute()?.as_bool() { 0 } else { (level * 100.0).round() as u8 })
    }
}

/// Sets the volume of the computer in percent, and says what it became.
pub fn set_volume(percent: u8) -> Result<u8> {
    unsafe {
        let master: IAudioEndpointVolume = sound_part()?;
        master.SetMasterVolumeLevelScalar(percent.min(100) as f32 / 100.0, std::ptr::null())?;
        if percent > 0 {
            master.SetMute(false, std::ptr::null())?;
        }
    }
    turn_volume(0.0)
}

/// Silent or not, without touching the level.
pub fn set_mute(silent: bool) -> Result<u8> {
    unsafe {
        let master: IAudioEndpointVolume = sound_part()?;
        master.SetMute(silent, std::ptr::null())?;
    }
    turn_volume(0.0)
}

/// Silent, or as loud as before. Says what it became.
pub fn turn_mute() -> Result<u8> {
    unsafe {
        let master: IAudioEndpointVolume = sound_part()?;
        master.SetMute(!master.GetMute()?.as_bool(), std::ptr::null())?;
    }
    turn_volume(0.0)
}

pub fn set_sound(sound: &Sound) -> Result<()> {
    unsafe {
        if sound.program == MASTER {
            let master: IAudioEndpointVolume = sound_part()?;
            master.SetMasterVolumeLevelScalar(sound.level, std::ptr::null())?;
            return master.SetMute(sound.muted, std::ptr::null());
        }
        for (_, volume) in sessions()?.into_iter().filter(|(program, _)| program.eq_ignore_ascii_case(&sound.program)) {
            volume.SetMasterVolume(sound.level, std::ptr::null())?;
            volume.SetMute(sound.muted, std::ptr::null())?;
        }
        Ok(())
    }
}

// ---------- the taskbar ----------

/// The taskbar of Windows. Other windows may have the same name, such as Glimt's own in `tray`.
pub fn taskbar() -> Option<HWND> {
    unsafe {
        let process = |window| {
            let mut process = 0;
            GetWindowThreadProcessId(window, Some(&mut process));
            process
        };
        let (shell, mut last) = (process(GetShellWindow()), None);
        while let Ok(window) = FindWindowExW(None, last, w!("Shell_TrayWnd"), None) {
            if process(window) == shell {
                return Some(window);
            }
            last = Some(window);
        }
        None
    }
}

/// The ones on the other screens, if Windows shows any there.
fn other_taskbars() -> Vec<HWND> {
    let mut all = vec![];
    unsafe {
        while let Ok(window) = FindWindowExW(None, all.last().copied(), w!("Shell_SecondaryTrayWnd"), None) {
            all.push(window);
        }
    }
    all
}

/// Only hides the window. No Windows setting is changed, so a restart always brings the taskbar back.
pub fn show_taskbar(show: bool) {
    show_bars(taskbar(), show);
}

fn show_bars(bars: impl IntoIterator<Item = HWND>, show: bool) {
    if cfg!(test) {
        return; // a test must never change the real taskbar, icons or work area
    }
    for bar in bars {
        unsafe {
            if IsWindowVisible(bar).as_bool() != show {
                _ = ShowWindowAsync(bar, if show { SW_SHOWNOACTIVATE } else { SW_HIDE });
            }
        }
    }
}

/// Hides the taskbars of the other screens and lets windows use all of them, or gives both back.
pub fn fill_other_screens(fill: bool) {
    if cfg!(test) {
        return; // a test must never change the real taskbar, icons or work area
    }
    let bars = other_taskbars();
    show_bars(bars.iter().copied(), !fill);
    for taskbar in bars {
        unsafe {
            let mut screen = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            let mut strip = RECT::default();
            if !GetMonitorInfoW(MonitorFromWindow(taskbar, MONITOR_DEFAULTTONEAREST), &mut screen).as_bool() || GetWindowRect(taskbar, &mut strip).is_err() {
                continue;
            }
            let mut bar = APPBARDATA { cbSize: size_of::<APPBARDATA>() as u32, ..Default::default() };
            let hides = SHAppBarMessage(ABM_GETSTATE, &mut bar) as u32 & ABS_AUTOHIDE != 0;
            let mut area = if fill || hides { screen.rcMonitor } else { beside(&strip, &screen.rcMonitor) };
            let before = screen.rcWork;
            if area == before || !fill && before != screen.rcMonitor || SystemParametersInfoW(SPI_SETWORKAREA, 0, Some(&mut area as *mut _ as *mut c_void), if fill { Default::default() } else { SPIF_SENDCHANGE }).is_err() {
                continue;
            }
            let on = MonitorFromWindow(taskbar, MONITOR_DEFAULTTONEAREST);
            for (window, _) in app_windows() {
                if IsZoomed(window).as_bool() && MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST) == on {
                    fit_maximised(window, &before, &area);
                }
            }
        }
    }
}

/// What a taskbar along one of the sides leaves of a screen. All of it, when it lies along none.
fn beside(strip: &RECT, screen: &RECT) -> RECT {
    let (wide, high) = (strip.right - strip.left >= screen.right - screen.left, strip.bottom - strip.top >= screen.bottom - screen.top);
    match (wide, high) {
        (true, false) if strip.top > screen.top => RECT { bottom: strip.top.min(screen.bottom), ..*screen },
        (true, false) => RECT { top: strip.bottom.max(screen.top), ..*screen },
        (false, true) if strip.left > screen.left => RECT { right: strip.left.min(screen.right), ..*screen },
        (false, true) => RECT { left: strip.right.max(screen.left), ..*screen },
        _ => *screen,
    }
}

/// Windows that are maximised already keep their old size when the room for them changes.
fn fit_maximised(window: HWND, before: &RECT, area: &RECT) {
    let mut r = RECT::default();
    if unsafe { GetWindowRect(window, &mut r) }.is_ok() {
        // The frame lies outside, and the window may already have moved by itself.
        let frame = [before.left, area.left].map(|left| left - r.left).into_iter().find(|f| (0..=32).contains(f)).unwrap_or(0);
        let (width, height) = (area.right - area.left + 2 * frame, area.bottom - area.top + 2 * frame);
        _ = unsafe { SetWindowPos(window, None, area.left - frame, area.top - frame, width, height, SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS) };
    }
}

/// Only hides the list, like the taskbar. Right-clicking the desktop works as before.
pub fn show_desktop_icons(show: bool) {
    if cfg!(test) {
        return; // a test must never change the real taskbar, icons or work area
    }
    // Someone who has turned them off in Windows itself keeps it that way.
    if let Some(list) = desktop_list() && unsafe { IsWindowVisible(list) }.as_bool() != show && !(show && crate::settings::hides_icons()) {
        _ = unsafe { ShowWindowAsync(list, if show { SW_SHOWNOACTIVATE } else { SW_HIDE }) };
    }
}

/// Moves all icons on the desktop this far from the left and the top edge, so that the dock does not lie on them. (0, 0) is their own place.
// shortcut: one screen only, because the list covers all of them at once; place each icon by itself if someone with two asks
pub fn move_desktop_icons((left, top): (i32, i32)) {
    if cfg!(test) {
        return; // a test must never change the real taskbar, icons or work area
    }
    unsafe {
        let Some(list) = desktop_list() else { return };
        let Ok(parent) = GetParent(list) else { return };
        let (mut now, mut whole) = (RECT::default(), RECT::default());
        if GetWindowRect(list, &mut now).is_err() || GetWindowRect(parent, &mut whole).is_err() {
            return;
        }
        let (left, top) = if GetSystemMetrics(SM_CMONITORS) == 1 { (left, top) } else { (0, 0) };
        if (now.left, now.top) != (whole.left + left, whole.top + top) {
            _ = SetWindowPos(list, None, left, top, whole.right - whole.left - left, whole.bottom - whole.top - top, SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS);
        }
    }
}

/// The list in Explorer that holds the icons of the desktop.
pub fn desktop_list() -> Option<HWND> {
    unsafe extern "system" fn visit(window: HWND, data: LPARAM) -> BOOL {
        unsafe {
            if let Ok(view) = FindWindowExW(Some(window), None, w!("SHELLDLL_DefView"), None) {
                *(data.0 as *mut HWND) = FindWindowExW(Some(view), None, w!("SysListView32"), None).unwrap_or_default();
            }
            (*(data.0 as *mut HWND)).is_invalid().into()
        }
    }
    let mut list = HWND::default();
    unsafe {
        _ = EnumWindows(Some(visit), LPARAM(&mut list as *mut _ as isize));
    }
    (!list.is_invalid()).then_some(list)
}

/// Lets windows use `space`, also the strip of the hidden taskbar, or gives the strip back.
/// Lasts until Windows restarts at most, because nothing is saved.
// shortcut: forgets strips that other docks have reserved, add those up if someone runs two docks
pub fn fill_screen(space: Option<RECT>) {
    if cfg!(test) {
        return; // a test must never change the real taskbar, icons or work area
    }
    unsafe {
        let mut area = space.unwrap_or_else(|| RECT { left: 0, top: 0, right: GetSystemMetrics(SM_CXSCREEN), bottom: GetSystemMetrics(SM_CYSCREEN) });
        let mut bar = APPBARDATA { cbSize: size_of::<APPBARDATA>() as u32, ..Default::default() };
        if space.is_none() && SHAppBarMessage(ABM_GETSTATE, &mut bar) as u32 & ABS_AUTOHIDE == 0 && SHAppBarMessage(ABM_GETTASKBARPOS, &mut bar) != 0 {
            match bar.uEdge {
                ABE_BOTTOM => area.bottom = bar.rc.top,
                ABE_TOP => area.top = bar.rc.bottom,
                ABE_LEFT => area.left = bar.rc.right,
                _ => area.right = bar.rc.left,
            }
        }
        // The taskbar takes its strip back at once if it hears about this, so only the windows themselves are told.
        let tell = if space.is_some() { Default::default() } else { SPIF_SENDCHANGE };
        let before = sys::work_area();
        if before == area || SystemParametersInfoW(SPI_SETWORKAREA, 0, Some(&mut area as *mut _ as *mut c_void), tell).is_err() {
            return;
        }
        for (window, _) in app_windows() {
            _ = PostMessageW(Some(window), WM_SETTINGCHANGE, WPARAM(SPI_SETWORKAREA.0 as usize), LPARAM(0));
            if IsZoomed(window).as_bool() && on_main_screen(window) {
                fit_maximised(window, &before, &area);
            }
        }
    }
}

fn on_main_screen(window: HWND) -> bool {
    unsafe { MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST) == MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY) }
}

/// Whether the visible part of a window reaches into an area of the screen.
pub fn reaches(window: HWND, area: &RECT) -> bool {
    let mut r = RECT::default();
    unsafe {
        IsWindowVisible(window).as_bool() && !IsIconic(window).as_bool()
            && DwmGetWindowAttribute(window, DWMWA_EXTENDED_FRAME_BOUNDS, &mut r as *mut _ as *mut c_void, size_of::<RECT>() as u32).is_ok()
            && r.left < area.right && r.right > area.left && r.top < area.bottom && r.bottom > area.top
    }
}

/// True when the window has nothing but its empty title bar at these places, so there is nothing to click there.
pub fn only_title_bar(window: HWND, places: &[(i32, i32)]) -> bool {
    places.iter().all(|&(x, y)| {
        let (at, mut answer) = (LPARAM(((y as i16 as u16 as isize) << 16) | x as i16 as u16 as isize), 0);
        // A program that hangs must not take Glimt with it.
        unsafe { SendMessageTimeoutW(window, WM_NCHITTEST, WPARAM(0), at, SMTO_ABORTIFHUNG | SMTO_BLOCK, 40, Some(&mut answer)) }.0 != 0 && answer == HTCAPTION as usize
    })
}

/// An ordinary window of another program on the main screen that can have any size.
pub fn can_share(window: HWND) -> bool {
    unsafe {
        let mut process = 0;
        GetWindowThreadProcessId(window, Some(&mut process));
        let style = WINDOW_STYLE(GetWindowLongW(window, GWL_STYLE) as u32);
        process != GetCurrentProcessId() && style.contains(WS_THICKFRAME) && !IsIconic(window).as_bool() && !IsZoomed(window).as_bool() && on_main_screen(window)
    }
}

/// Puts what can be seen of a window in this place. False if the window does not let Glimt move it.
pub fn place(window: HWND, [left, top, right, bottom]: [i32; 4]) -> bool {
    let (mut whole, mut seen) = (RECT::default(), RECT::default());
    unsafe {
        // Windows has an invisible frame around most windows.
        GetWindowRect(window, &mut whole).is_ok()
            && DwmGetWindowAttribute(window, DWMWA_EXTENDED_FRAME_BOUNDS, &mut seen as *mut _ as *mut c_void, size_of::<RECT>() as u32).is_ok()
            && {
                let r = RECT { left: left + whole.left - seen.left, top: top + whole.top - seen.top, right: right + whole.right - seen.right, bottom: bottom + whole.bottom - seen.bottom };
                r == whole || put(window, &r)
            }
    }
}

pub fn put(window: HWND, r: &RECT) -> bool {
    unsafe { SetWindowPos(window, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS) }.is_ok()
}

// ---------- the same look on every window ----------

/// Colours the frame and title bar of another program's window, and gives it the corners of the setting
/// (0 straight, 1 as Windows has them, 2 round). None gives it back its own look.
// shortcut: programs that draw their own title bar (browsers, Discord) only get the frame, more would need code injected into them
pub fn theme(window: HWND, frame: Option<Rgb>, corners: usize) {
    const OWN_LOOK: u32 = 0xFFFF_FFFF;
    let number = |[r, g, b]: Rgb| (r * 255.0) as u32 | ((g * 255.0) as u32) << 8 | ((b * 255.0) as u32) << 16;
    let (border, caption, text) = match frame {
        Some(color) => (number(color), number([0.075, 0.085, 0.11]), number([0.95, 0.95, 0.97])),
        None => (OWN_LOOK, OWN_LOOK, OWN_LOOK),
    };
    for (what, color) in [(DWMWA_BORDER_COLOR, border), (DWMWA_CAPTION_COLOR, caption), (DWMWA_TEXT_COLOR, text)] {
        _ = unsafe { DwmSetWindowAttribute(window, what, &color as *const _ as *const c_void, 4) };
    }
    let round = match (frame, corners) {
        (Some(_), 0) => DWMWCP_DONOTROUND,
        (Some(_), 2) => DWMWCP_ROUND,
        _ => DWMWCP_DEFAULT,
    };
    _ = unsafe { DwmSetWindowAttribute(window, DWMWA_WINDOW_CORNER_PREFERENCE, &round as *const _ as *const c_void, 4) };
}

pub fn restore_windows() {
    crate::pointer::give_back();
    show_taskbar(true);
    fill_screen(None);
    fill_other_screens(false);
    move_desktop_icons((0, 0));
    show_desktop_icons(true);
    for (window, _) in app_windows() {
        theme(window, None, 1);
    }
}

/// Starts a second, idle copy of Glimt that restores Windows when this one ends for any reason, crashes included.
pub fn start_guard(flag: &str, process: u32) -> std::io::Result<()> {
    if cfg!(test) {
        return Err(std::io::ErrorKind::Unsupported.into());
    }
    std::process::Command::new(std::env::current_exe()?).args([flag, &process.to_string()]).creation_flags(CREATE_NO_WINDOW.0).spawn()?;
    Ok(())
}

fn guard_name(process: u32) -> HSTRING {
    HSTRING::from(format!(r"Local\GlimtGuard{process}"))
}

/// True while a guard watches this Glimt.
pub fn guarded() -> bool {
    unsafe { OpenEventW(SYNCHRONIZATION_SYNCHRONIZE, false, &guard_name(std::process::id())) }.is_ok_and(|seen| unsafe { CloseHandle(seen) }.is_ok())
}

/// How a Glimt that has stopped answering ends.
const HUNG: u32 = 0xCFFF_FFFF;

/// Whether a program that ended with this code crashed, and was not closed by itself, by the user or by an installer.
fn crashed(code: u32) -> bool {
    (0xC000_0000..0xD000_0000).contains(&code)
}

/// Waits until Glimt has ended, or ends it when it has not answered for a long time, and gives Windows back what is its own.
/// True if Glimt crashed or hung.
pub fn guard(process: u32) -> bool {
    /// Seconds between the looks, and how many in a row without an answer that bring the taskbar back and that end Glimt.
    const LOOK: u32 = 2;
    const HELP: u32 = 2;
    const GIVE_UP: u32 = 10;
    let _seen = unsafe { CreateEventW(None, true, false, &guard_name(process)) }; // shows Glimt that it is watched, gone with this process
    let mut code = 0;
    unsafe {
        if let Ok(handle) = OpenProcess(PROCESS_SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_TERMINATE, false, process) {
            let mut silent = 0;
            while WaitForSingleObject(handle, LOOK * 1000) == WAIT_TIMEOUT {
                silent = if hangs(process) { silent + 1 } else { 0 };
                if silent == HELP {
                    show_bars(taskbar().into_iter().chain(other_taskbars()), true); // Glimt hides them again if it wakes up
                }
                if silent >= GIVE_UP {
                    _ = TerminateProcess(handle, HUNG);
                    WaitForSingleObject(handle, 5000);
                    break;
                }
            }
            _ = GetExitCodeProcess(handle, &mut code);
            _ = CloseHandle(handle);
        }
    }
    restore_windows();
    // Explorer can miss the first call while the live wallpaper leaves the same window.
    std::thread::sleep(std::time::Duration::from_millis(700));
    show_taskbar(true);
    show_desktop_icons(true);
    crashed(code)
}

/// Whether the dock of this Glimt has stopped answering Windows.
fn hangs(process: u32) -> bool {
    let (mut window, mut owner) = (None, 0);
    while let Ok(next) = unsafe { FindWindowExW(None, window, w!("Glimt"), w!("Glimt – Docka")) } {
        unsafe { GetWindowThreadProcessId(next, Some(&mut owner)) };
        if owner == process {
            return unsafe { IsHungAppWindow(next) }.as_bool();
        }
        window = Some(next);
    }
    false
}

// ---------- night light ----------

/// Warms every screen, 0 is a plain screen and 1 the warmest. Windows refuses a curve too far from plain,
/// then a weaker one is tried. Gives how warm it became.
pub fn warm_screens(warmth: f32) -> f32 {
    use windows::Win32::Graphics::Gdi::{CreateDCW, DeleteDC, EnumDisplayMonitors, HDC, HMONITOR, MONITORINFOEXW};
    unsafe extern "system" fn each(monitor: HMONITOR, _: HDC, _: *mut RECT, list: LPARAM) -> BOOL {
        let mut about = MONITORINFOEXW::default();
        about.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
        if unsafe { GetMonitorInfoW(monitor, &mut about.monitorInfo) }.as_bool() {
            unsafe { &mut *(list.0 as *mut Vec<[u16; 32]>) }.push(about.szDevice);
        }
        true.into()
    }
    if cfg!(test) {
        return warmth;
    }
    let mut screens: Vec<[u16; 32]> = vec![];
    _ = unsafe { EnumDisplayMonitors(None, None, Some(each), LPARAM(&mut screens as *mut _ as isize)) };
    let mut became = warmth;
    for screen in &screens {
        let dc = unsafe { CreateDCW(w!("DISPLAY"), PCWSTR(screen.as_ptr()), None, None) };
        if dc.is_invalid() {
            continue;
        }
        for part in [1.0, 0.75, 0.5, 0.25, 0.0] {
            let ramp = night_ramp(warmth * part);
            if unsafe { windows::Win32::UI::ColorSystem::SetDeviceGammaRamp(dc, ramp.as_ptr() as *const _) }.as_bool() {
                became = became.min(warmth * part);
                break;
            }
        }
        _ = unsafe { DeleteDC(dc) };
    }
    became
}

/// Red stays, green and most of all blue go down.
fn night_ramp(warmth: f32) -> [[u16; 256]; 3] {
    // Blue stays above half, because Windows refuses a curve that goes further from plain.
    let keep = [1.0, 1.0 - 0.3 * warmth, 1.0 - 0.55 * warmth];
    keep.map(|keep| std::array::from_fn(|i| (i as f32 * 257.0 * keep) as u16))
}

// ---------- the Windows key ----------

/// No keyboard has this key. Together with the Windows key it is Glimt's shortcut for Start.
pub const START: VIRTUAL_KEY = VIRTUAL_KEY(0xE8);
/// Off when the user wants the Start of Windows.
pub static OWN_START: AtomicBool = AtomicBool::new(false);

/// The window that answers the volume keys, or 0 when Windows does it with a box of its own.
pub static VOLUME_TO: AtomicIsize = AtomicIsize::new(0);
/// Posted to it with the key in WPARAM.
pub const VOLUME_KEY: u32 = WM_APP + 23;

/// Turns the Windows key, pressed on its own, into Glimt's shortcut. The hook goes away together with the process.
pub fn watch_windows_key() {
    if cfg!(test) {
        return; // a test must never take the user's Windows key
    }
    // A thread of its own, because every key press of the computer waits for the answer.
    std::thread::spawn(|| unsafe {
        _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL);
        let mut hook = SetWindowsHookExW(WH_KEYBOARD_LL, Some(on_key), None, 0);
        // Windows drops a hook without a word when the computer has been too busy for it to answer, so it is renewed now and then.
        SetTimer(None, 0, 10_000, None);
        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).as_bool() {
            if message.message == WM_TIMER && let Ok(new) = SetWindowsHookExW(WH_KEYBOARD_LL, Some(on_key), None, 0) {
                if let Ok(old) = std::mem::replace(&mut hook, Ok(new)) {
                    _ = UnhookWindowsHookEx(old);
                }
            }
        }
    });
}

/// Opens the Windows 11 recording selector. Windows owns both the region
/// picker and the Start button. No image or recording passes through Glimt.
pub fn recording_picker() -> bool {
    if cfg!(test) { return false; }
    let input = |key, flags| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: key, dwFlags: flags, ..Default::default() } },
    };
    let mut keys = Vec::with_capacity(6);
    let modifiers = [VK_LWIN, VK_SHIFT];
    // Leave any modifiers already held by the user alone.
    if [VK_CONTROL, VK_MENU].iter().any(|key| unsafe { GetAsyncKeyState(key.0 as i32) } < 0) { return false; }
    let held = modifiers.map(|key| unsafe { GetAsyncKeyState(key.0 as i32) } < 0);
    for (i,key) in modifiers.into_iter().enumerate() {
        if !held[i] { keys.push(input(key, if i == 0 {KEYEVENTF_EXTENDEDKEY} else {Default::default()})); }
    }
    keys.push(input(VK_R, Default::default()));
    keys.push(input(VK_R, KEYEVENTF_KEYUP));
    for (i,key) in modifiers.into_iter().enumerate().rev() {
        if !held[i] { keys.push(input(key, if i == 0 {KEYEVENTF_EXTENDEDKEY|KEYEVENTF_KEYUP} else {KEYEVENTF_KEYUP})); }
    }
    unsafe { SendInput(&keys, size_of::<INPUT>() as i32) as usize == keys.len() }
}

/// Whether the Windows key was let go without any other key in between. Remembers the latest key and nothing more.
fn alone(latest: &AtomicU32, key: u32, down: bool) -> bool {
    if down {
        latest.store(key, Ordering::Relaxed);
    }
    !down && matches!(VIRTUAL_KEY(key as u16), VK_LWIN | VK_RWIN) && latest.load(Ordering::Relaxed) == key
}

unsafe extern "system" fn on_key(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    static LATEST: AtomicU32 = AtomicU32::new(0);
    if code == HC_ACTION as i32 {
        // SAFETY: Windows promises this structure for HC_ACTION.
        let key = unsafe { (*(lparam.0 as *const KBDLLHOOKSTRUCT)).vkCode };
        let down = matches!(wparam.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
        if takes_volume(key, down, VOLUME_TO.load(Ordering::Relaxed)) {
            return LRESULT(1);
        }
        // Real keys only: Glimt's own presses come back here.
        let flags = unsafe { (*(lparam.0 as *const KBDLLHOOKSTRUCT)).flags };
        if !flags.contains(LLKHF_INJECTED) && crate::switch::hook_key(key, down, flags.contains(LLKHF_ALTDOWN)) {
            return LRESULT(1);
        }
        if alone(&LATEST, key, down) && OWN_START.load(Ordering::Relaxed) {
            let press = |key, flags| INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: key, dwFlags: flags, ..Default::default() } } };
            let keys = [press(START, Default::default()), press(START, KEYEVENTF_KEYUP), press(VIRTUAL_KEY(key as u16), KEYEVENTF_KEYUP | KEYEVENTF_EXTENDEDKEY)];
            // The release comes back as the last of these. If Windows refuses them the real one goes on, so the key never sticks.
            if unsafe { SendInput(&keys, size_of::<INPUT>() as i32) } == keys.len() as u32 {
                return LRESULT(1);
            }
        }
    }
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

/// Whether the key is taken from Windows, so that its box does not come up too.
fn takes_volume(key: u32, down: bool, window: isize) -> bool {
    window != 0
        && matches!(VIRTUAL_KEY(key as u16), VK_VOLUME_UP | VK_VOLUME_DOWN | VK_VOLUME_MUTE)
        && (!down || unsafe { PostMessageW(Some(HWND(window as _)), VOLUME_KEY, WPARAM(key as usize), LPARAM(0)) }.is_ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Chooses the one that is used already, so nothing changes for whoever sits at the computer.
    #[test]
    #[ignore]
    fn the_loudspeaker_can_be_chosen() {
        _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let before = speakers();
        let used = before.iter().find(|s| s.used).expect("a loudspeaker");
        println!("{} loudspeakers", before.len());
        use_speaker(&used.id).unwrap();
        assert_eq!(speakers(), before);
        assert!(use_speaker("finns inte").is_err() && speakers() == before);
    }

    #[test]
    fn the_volume_keys_are_only_taken_when_somebody_answers() {
        let up = VK_VOLUME_UP.0 as u32;
        assert!(!takes_volume(up, true, 0) && !takes_volume(up, false, 0), "Windows keeps them");
        assert!(takes_volume(up, false, 1) && !takes_volume(VK_A.0 as u32, false, 1));
        assert!(!takes_volume(up, true, 1), "that window does not exist, so the key goes on to Windows");
    }

    #[test]
    fn the_latest_copies_are_kept_once_each() {
        let mut clips = vec![];
        for text in ["a", "b", " \r\n", "a", &"x".repeat(200_000)] {
            add_clip(&mut clips, text.into());
        }
        assert_eq!(clips, ["a", "b"]);
        (0..50).for_each(|i| add_clip(&mut clips, i.to_string()));
        assert!(clips.len() == 20 && clips[0] == "49");
    }

    /// Alone, with `--ignored`: the program gets a window station of its own, with a clipboard that is not the user's.
    #[test]
    #[ignore]
    fn what_is_secret_is_not_kept() {
        use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc};
        windows::core::link!("user32.dll" "system" fn CreateWindowStationW(name: *const u16, flags: u32, access: u32, security: *const std::ffi::c_void) -> HANDLE);
        windows::core::link!("user32.dll" "system" fn SetProcessWindowStation(station: HANDLE) -> BOOL);
        unsafe {
            let station = CreateWindowStationW(std::ptr::null(), 0, 0x37F, std::ptr::null());
            assert!(!station.is_invalid() && SetProcessWindowStation(station).as_bool(), "never on the clipboard of the user");
            let put = |format: u32, bytes: &[u8]| {
                let memory = GlobalAlloc(GMEM_MOVEABLE, bytes.len()).unwrap();
                std::ptr::copy_nonoverlapping(bytes.as_ptr(), GlobalLock(memory) as *mut u8, bytes.len());
                _ = GlobalUnlock(memory);
                SetClipboardData(format, Some(HANDLE(memory.0))).unwrap();
            };
            let history = w!("CanIncludeInClipboardHistory");
            for (mark, bytes, secret) in [(None, 0u32, false), (Some(history), 1, false), (Some(history), 0, true), (Some(w!("ExcludeClipboardContentFromMonitorProcessing")), 1, true), (Some(w!("Clipboard Viewer Ignore")), 1, true)] {
                OpenClipboard(None).unwrap();
                EmptyClipboard().unwrap();
                put(13, &"hemligt\0".encode_utf16().flat_map(u16::to_le_bytes).collect::<Vec<_>>());
                if let Some(mark) = mark {
                    put(RegisterClipboardFormatW(mark), &bytes.to_le_bytes());
                }
                CloseClipboard().unwrap();
                OpenClipboard(None).unwrap();
                assert_eq!((is_secret(), open_text()), (secret, Some("hemligt".into())));
                CloseClipboard().unwrap();
            }
        }
    }

    #[test]
    fn a_program_ends_with_all_that_it_started_but_never_windows_itself() {
        let all = [((1, 0), "explorer.exe", 1), ((10, 1), "steam.exe", 5), ((11, 10), "steamwebhelper.exe", 6), ((12, 11), "steamwebhelper.exe", 7), ((13, 10), "explorer.exe", 7), ((14, 10), "game.exe", 8), ((15, 14), "crashhandler.exe", 9), ((20, 1), "other.exe", 2), ((21, 10), "old.exe", 3)].map(|(ids, name, start)| (ids, name.to_string(), start));
        let ids = |root, shows: &dyn Fn(u32) -> bool| family(&all, root, shows).iter().map(|p| p.0).collect::<Vec<u32>>();
        // 21 had the id of a parent that was gone before Steam got it.
        assert_eq!(ids(10, &|_| false), [12, 11, 15, 14, 10], "children first, never Explorer, never a stranger");
        assert_eq!(ids(10, &|id| id == 14), [12, 11, 10], "a game that is played stays");
        // The window of Steam belongs to a steamwebhelper: closing it closes Steam. A game started by Steam closes alone.
        assert_eq!([top(&all, 12), top(&all, 11), top(&all, 14), top(&all, 20)], [10, 10, 14, 20]);
        assert!(processes(true).iter().any(|p| p.1.eq_ignore_ascii_case("explorer.exe") && p.2 > 0) && !shows_window(0));
    }

    /// Measures the real programs, the bin and the sound, and ends a tree of processes started here.
    #[test]
    #[ignore]
    fn real_programs_are_measured_and_ended() {
        let mut before = HashMap::new();
        hogs(&mut before, 1.0);
        std::thread::sleep(std::time::Duration::from_secs(2));
        let started = std::time::Instant::now();
        let found = hogs(&mut before, 2.0);
        println!("hogs took {:?}", started.elapsed());
        found.iter().for_each(|h| println!("{:>6.1}% {:>6} MB {:>3} {} {} {}", h.cpu, h.ram >> 20, h.ids.len(), h.windowed, h.name, !h.path.is_empty()));
        assert!(found.iter().filter(|h| !h.path.is_empty()).count() >= found.len() / 2, "most have a file for the icon");
        assert!(found.iter().any(|h| h.ram > 0) && found.iter().all(|h| (0.0..=101.0).contains(&h.cpu)));
        let started = std::time::Instant::now();
        println!("bin full {} took {:?}", bin_full(), started.elapsed());
        _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        println!("sound {:?}", sound_part::<windows::Win32::Media::Audio::Endpoints::IAudioMeterInformation>().map(|m| unsafe { m.GetPeakValue() }));
        println!("volume {:?}", sound_part::<IAudioEndpointVolume>().map(|v| unsafe { v.GetMasterVolumeLevelScalar() }));
        println!("claude windowed {:?}", found.iter().find(|h| h.name.eq_ignore_ascii_case("claude")).map(|h| h.windowed));
        // A cmd that started a ping: the whole tree ends, and nothing else.
        let mut cmd = std::process::Command::new("cmd").args(["/c", "ping -n 30 127.0.0.1 >nul"]).spawn().unwrap();
        std::thread::sleep(std::time::Duration::from_secs(1));
        let all = processes(true);
        let tree = family(&all, cmd.id(), &|_| false);
        println!("tree {tree:?}");
        assert!(tree.len() >= 2 && tree.iter().any(|p| p.1.eq_ignore_ascii_case("ping.exe")));
        tree.iter().for_each(|p| end(p.0));
        assert!(cmd.wait().is_ok());
        std::thread::sleep(std::time::Duration::from_millis(300));
        let now = processes(true);
        assert!(tree.iter().all(|p| !now.iter().any(|q| q.0 .0 == p.0 && q.2 == all.iter().find(|a| a.0 .0 == p.0).unwrap().2)), "all of it ended");
    }

    /// A white window is shown small on top of a black one, both made here.
    #[test]
    #[ignore = "shows two windows on the screen for a second"]
    fn a_window_is_seen_in_its_picture() {
        use windows::Win32::Graphics::Gdi::{GetDC, GetPixel};
        unsafe {
            let plain = |colour: u32, x, y, w, h| CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, w!("Static"), None, WS_POPUP | WS_VISIBLE | WINDOW_STYLE(colour), x, y, w, h, None, None, None, None).unwrap();
            let (black, white) = (plain(4, 100, 300, 500, 400), plain(6, 700, 300, 600, 300));
            let wait = |ms: u64| {
                let until = std::time::Instant::now() + std::time::Duration::from_millis(ms);
                let mut message = MSG::default();
                while std::time::Instant::now() < until {
                    while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() { DispatchMessageW(&message); }
                    std::thread::sleep(std::time::Duration::from_millis(5));
                }
            };
            let seen = |x, y| GetPixel(GetDC(None), x, y).0;
            wait(400);
            let (dark, light) = (seen(350, 500), seen(1000, 400));
            assert_ne!(dark, light);
            let pictures = Pictures::new(&[(white, RECT { left: 250, top: 400, right: 450, bottom: 600 })], true).unwrap();
            wait(200);
            assert_eq!(seen(350, 500), dark, "nothing before it is shown");
            SetWindowPos(black, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE).unwrap(); // the panel came last
            pictures.show(1.0);
            wait(300);
            assert_eq!((seen(350, 500), seen(260, 490), seen(350, 430), seen(240, 500)), (light, light, dark, dark), "in the middle of its place, with its own shape");
            assert!(WindowFromPoint(POINT { x: 350, y: 500 }) != pictures.pictures[0].0, "clicks go through");
            drop(pictures);
            wait(300);
            assert_eq!(seen(350, 500), dark);
            _ = (DestroyWindow(white), DestroyWindow(black));
        }
    }

    /// Opens Notepad for a moment, to see that Explorer started it.
    #[test]
    #[ignore]
    fn explorer_starts_programs() {
        _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let before: Vec<u32> = processes(true).iter().filter(|p| p.1.eq_ignore_ascii_case("notepad.exe")).map(|p| p.0 .0).collect();
        launch_by_explorer("notepad.exe").unwrap();
        std::thread::sleep(std::time::Duration::from_secs(3));
        let all = processes(true);
        let new: Vec<_> = all.iter().filter(|p| p.1.eq_ignore_ascii_case("notepad.exe") && !before.contains(&p.0 .0)).collect();
        new.iter().for_each(|p| end(p.0 .0));
        let parent = all.iter().find(|p| new.first().is_some_and(|n| p.0 .0 == n.0 .1)).map(|p| p.1.clone());
        assert_eq!(parent.as_deref(), Some("explorer.exe"));
    }

    #[test]
    fn only_a_crash_starts_glimt_again() {
        assert!(crashed(0xC000_0005) && crashed(0xC000_0409) && crashed(HUNG));
        // Quit, ended in Task Manager, replaced by an installer, logged off.
        assert!([0, 1, u32::MAX, 0x4001_0004].iter().all(|code| !crashed(*code)));
    }

    /// With a window of the test's own.
    #[test]
    fn a_window_lands_exactly_in_its_place() {
        use windows::Win32::UI::HiDpi::*;
        unsafe {
            // Use physical pixels for both GetWindowRect and DWM, as in main.
            let previous = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            let window = CreateWindowExW(WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW, w!("STATIC"), w!("Glimt testar"), WS_OVERLAPPEDWINDOW, 50, 50, 300, 200, None, None, None, None).unwrap();
            _ = ShowWindow(window, SW_SHOWNOACTIVATE);
            assert!(!can_share(window), "never Glimt's own windows");
            assert!(place(window, [120, 140, 520, 460]));
            std::thread::sleep(std::time::Duration::from_millis(60));
            let mut seen = RECT::default();
            DwmGetWindowAttribute(window, DWMWA_EXTENDED_FRAME_BOUNDS, &mut seen as *mut _ as *mut c_void, size_of::<RECT>() as u32).unwrap();
            DestroyWindow(window).unwrap();
            _ = SetThreadDpiAwarenessContext(previous);
            assert_eq!((seen.left, seen.top, seen.right, seen.bottom), (120, 140, 520, 460));
        }
    }

    #[test]
    fn a_taskbar_leaves_the_rest_of_its_screen() {
        let r = |left, top, right, bottom| RECT { left, top, right, bottom };
        let screen = r(2560, 156, 4480, 1236); // to the right of the main one, and lower
        assert_eq!(beside(&r(2560, 1188, 4480, 1236), &screen), r(2560, 156, 4480, 1188));
        assert_eq!(beside(&r(2560, 156, 4480, 204), &screen), r(2560, 204, 4480, 1236));
        assert_eq!(beside(&r(2560, 156, 2622, 1236), &screen), r(2622, 156, 4480, 1236));
        assert_eq!(beside(&r(4418, 156, 4480, 1236), &screen), r(2560, 156, 4418, 1236));
        assert_eq!(beside(&r(0, 0, 0, 0), &screen), screen, "one that has not come yet");
    }

    #[test]
    fn only_the_windows_key_alone_opens_start() {
        let (win, e, own) = (VK_LWIN.0 as u32, 'E' as u32, START.0 as u32);
        let latest = AtomicU32::new(0);
        let last = |keys: &[(u32, bool)]| keys.iter().map(|&(key, down)| alone(&latest, key, down)).last().unwrap();
        assert!(last(&[(win, true), (win, true), (win, false)]), "also when it is held for a while");
        assert!(!last(&[(win, true), (e, true), (e, false), (win, false)]));
        assert!(!last(&[(win, true), (own, true), (own, false), (win, false)]), "Glimt's own keys do not start it again");
        assert!(!last(&[(win, true), (e, true)]), "Win+L never shows the release");
        assert!(last(&[(win, true), (win, false)]));
    }
    use windows::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_LOOP, SND_MEMORY};

    /// Plays silence, so only the volume of this test program is touched.
    #[test]
    fn the_volume_of_one_program_changes_alone() {
        _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        if sounds().is_empty() {
            return; // a computer without a sound device
        }
        let length = 88200u32;
        let mut silence = b"RIFF".to_vec();
        silence.extend((36 + length).to_le_bytes());
        silence.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0\x44\xAC\0\0\x88\x58\x01\0\x02\0\x10\0data");
        silence.extend(length.to_le_bytes());
        silence.resize(44 + length as usize, 0);
        let sound = windows::core::PCWSTR(silence.as_ptr() as *const u16);
        assert!(unsafe { PlaySoundW(sound, None, SND_MEMORY | SND_ASYNC | SND_LOOP) }.as_bool());

        let me = std::env::current_exe().unwrap().to_string_lossy().into_owned();
        let find = || sounds().into_iter().find(|s| s.program.eq_ignore_ascii_case(&me));
        let before = (0..50).find_map(|_| find().or_else(|| { std::thread::sleep(std::time::Duration::from_millis(100)); None })).expect("this program is heard");
        let others = || sounds().into_iter().filter(|s| !s.program.eq_ignore_ascii_case(&me)).collect::<Vec<_>>();
        let untouched = others();
        set_sound(&Sound { level: 0.3, muted: true, ..before.clone() }).unwrap();
        let after = find().unwrap();
        let rest = others();
        set_sound(&Sound { level: 1.0, muted: false, ..before }).unwrap(); // Windows remembers the level for the next run
        unsafe { _ = PlaySoundW(windows::core::PCWSTR::null(), None, Default::default()) };
        assert!((after.level - 0.3).abs() < 0.01 && after.muted, "{after:?}");
        assert_eq!(rest, untouched);
    }
}
