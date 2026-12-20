//! Glimt's own lock screen. Windows runs it as a screen saver and asks for the code itself afterwards,
//! so nothing here ever sees a key that matters, and a fault here can only lead to the lock screen of Windows.

use std::cell::Cell;
use std::path::Path;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dxgi::DXGI_PRESENT;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Shutdown::LockWorkStation;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{Result, w};

use crate::draw::{Align, Color, Gfx, Picture, rect, white};
use crate::lang::{self, t};
use crate::logic::{SOFT, Spring, State};
use crate::view::{self, App, Kind};
use crate::{sys, wallpaper};

const HIGH: f32 = 560.0;
/// From one widget to the next, and where their cards begin below the clock.
const STEP: f32 = 220.0;
const PARTS: f32 = 262.0;

fn wide(parts: &[Kind]) -> f32 {
    (parts.len() as f32 * STEP + 48.0).max(760.0)
}

/// The widgets that the user has chosen, as many as a screen of this width has room for.
fn parts(state: &State, screen: f32) -> Vec<Kind> {
    Kind::ON_LOCK.into_iter().filter(|kind| state.lock_parts.contains(kind.name())).take(((screen - 48.0) / STEP).max(0.0) as usize).collect()
}

thread_local! {
    /// Where the pointer was at the start. A nudge of the table must not end it.
    static POINTER: Cell<Option<(i32, i32)>> = const { Cell::new(None) };
}

extern "system" fn on_message(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe {
        match message {
            WM_KEYDOWN | WM_SYSKEYDOWN | WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_MOUSEWHEEL | WM_CLOSE => PostQuitMessage(0),
            WM_MOUSEMOVE => {
                let mut at = POINT::default();
                _ = GetCursorPos(&mut at);
                let first = POINTER.get().unwrap_or((at.x, at.y));
                POINTER.set(Some(first));
                if (at.x - first.0).abs() + (at.y - first.1).abs() > 16 {
                    PostQuitMessage(0);
                }
            }
            WM_SETCURSOR => _ = SetCursor(None),
            WM_SYSCOMMAND if wparam.0 as u32 & 0xFFF0 == SC_SCREENSAVE => {}
            _ => return DefWindowProcW(window, message, wparam, lparam),
        }
    }
    LRESULT(0)
}

fn paint(g: &Gfx, app: &App, parts: &[Kind]) {
    let (wide, now) = (wide(parts), &app.now);
    let (clock, date) = (format!("{:02}:{:02}", now.wHour, now.wMinute), view::long_date(now));
    let line = |text: &str, top: f32, high: f32, size: f32, weight: i32| {
        // A soft shadow keeps it readable on a bright sky.
        for (down, alpha) in [(1.0, 0.22), (3.0, 0.12), (6.0, 0.06)] {
            g.text(text, rect(0.0, top + down, wide, high), size, weight, Align::Center, Color { a: alpha, ..Default::default() });
        }
        g.text(text, rect(0.0, top, wide, high), size, weight, Align::Center, white(0.98));
    };
    for (i, kind) in parts.iter().enumerate() {
        let left = (wide - parts.len() as f32 * STEP) / 2.0 + i as f32 * STEP - (app.size(*kind).0 - STEP) / 2.0;
        g.smaller(left, PARTS - view::TOP, 1.0, || _ = app.paint(g, *kind));
    }
    line(&date, 20.0, 36.0, 24.0, 500);
    line(&clock, 50.0, 190.0, 148.0, 600);
    let pill = rect(wide / 2.0 - 150.0, HIGH - 70.0, 300.0, 42.0);
    g.glass(pill, 21.0);
    g.symbol("\u{E72E}", rect(pill.left + 12.0, pill.top, 30.0, 42.0), 14.0, crate::draw::tone(g.light, 1.0));
    g.text(t("Tryck på en tangent för att logga in"), rect(pill.left + 42.0, pill.top, 246.0, 42.0), 13.5, 500, Align::Left, white(0.95));
}

/// Shows it until somebody touches the computer. A trial run does not lock anything.
pub fn run(folder: &Path, trial: bool) -> Result<()> {
    if !trial {
        // A fault ends the program at once, and then the line below is never reached.
        std::panic::set_hook(Box::new(|_| _ = unsafe { LockWorkStation() }));
    }
    let result = show(folder);
    if !trial {
        _ = unsafe { LockWorkStation() }; // Windows gives a few seconds without the code after a screen saver, this takes them away
    }
    result
}

fn show(folder: &Path) -> Result<()> {
    unsafe {
        _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        let state = std::fs::read(folder.join("state.txt")).map(|b| State::parse(&String::from_utf8_lossy(&b))).unwrap_or_else(|_| State::new());
        lang::choose(state.language);
        let scene = wallpaper::SCENES.iter().position(|name| *name == state.wallpaper).unwrap_or(0);
        let instance: HINSTANCE = GetModuleHandleW(None)?.into();
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(on_message), hInstance: instance, lpszClassName: w!("GlimtLock"), hbrBackground: HBRUSH(GetStockObject(BLACK_BRUSH).0), ..Default::default() });
        let window = |style, owner, x, y, w, h| CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW | style, w!("GlimtLock"), w!("Glimts låsskärm"), WS_POPUP, x, y, w, h, owner, None, Some(instance), None);
        let (width, height) = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
        // Every other screen is black.
        let dark = window(Default::default(), None, GetSystemMetrics(SM_XVIRTUALSCREEN), GetSystemMetrics(SM_YVIRTUALSCREEN), GetSystemMetrics(SM_CXVIRTUALSCREEN), GetSystemMetrics(SM_CYVIRTUALSCREEN))?;
        let sky = window(Default::default(), Some(dark), 0, 0, width, height)?;
        // Its owner is the sky, so it always lies above it.
        let front = window(WS_EX_LAYERED | WS_EX_TRANSPARENT, Some(sky), 0, 0, 1, 1)?;
        let zoom = GetDpiForWindow(sky).max(96) as f32 / 96.0 * (height as f32 / 1080.0).clamp(0.8, 1.5);

        let hour = || { let now = sys::now(); now.wHour as f32 + now.wMinute as f32 / 60.0 + now.wSecond as f32 / 3600.0 };
        let mut g = Gfx::new()?;
        g.set_hour(hour());
        if let Some(light) = crate::logic::colour(state.colour) {
            g.light = light;
        }
        g.tint = view::TINTS[state.glass];
        g.screen = (width as f32 / zoom, height as f32 / zoom);
        let parts = parts(&state, g.screen.0);
        let mut app = App::new(state, sys::now());
        let size = ((wide(&parts) * zoom) as i32, (HIGH * zoom) as i32);
        let at = ((width - size.0) / 2, height / 9);
        g.origin = (at.0 as f32 / zoom, at.1 as f32 / zoom);

        // Without a graphics card there is still a clock on black.
        let pixels = wallpaper::sharpness((width as u32, height as u32), scene);
        let picture = wallpaper::Painter::new(scene).and_then(|painter| {
            let small = g.small_screen();
            let still = painter.still(small, 60.0, hour())?;
            g.set_wallpaper(Some(Picture { width: small.0, height: small.1, pixels: still }));
            let chain = wallpaper::chain(&painter.device, sky, pixels)?;
            Ok((painter, chain))
        });
        for window in [dark, sky, front] {
            _ = ShowWindow(window, SW_SHOWNOACTIVATE);
        }
        _ = SetForegroundWindow(sky);

        let began = Instant::now();
        let (mut rise, mut last, mut minute) = (Spring::default(), Instant::now(), 99);
        let mut message = MSG::default();
        loop {
            while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                if message.message == WM_QUIT {
                    return Ok(());
                }
                DispatchMessageW(&message);
            }
            if let Ok((painter, chain)) = &picture {
                painter.paint(&chain.GetBuffer(0)?, pixels, 60.0 + began.elapsed().as_secs_f32() % 36000.0, hour(), Default::default(), [1.0, 0.0, 0.0, 0.0])?;
                chain.Present(0, DXGI_PRESENT(0)).ok()?;
            }
            let now = sys::now();
            let moving = rise.step(1.0, SOFT, last.elapsed().as_secs_f32().min(0.05));
            last = Instant::now();
            let place = (at.0, at.1 + ((1.0 - rise.at) * 40.0 * zoom) as i32);
            if now.wMinute != minute {
                minute = now.wMinute;
                app.now = now;
                g.show(front, place, size, zoom, rise.at.clamp(0.0, 1.0), |g| paint(g, &app, &parts))?;
            } else if moving {
                Gfx::fade(front, place, rise.at.clamp(0.0, 1.0))?;
            }
            let pause = if moving { 14 } else { 33 };
            MsgWaitForMultipleObjects(None, false, Duration::from_millis(pause).as_millis() as u32, QS_ALLINPUT);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picture_of_the_lock_screen() {
        _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let Ok(painter) = wallpaper::Painter::new(0) else { return };
        let mut g = Gfx::new().unwrap();
        g.set_hour(22.0);
        g.screen = (1600.0, 900.0);
        let sky = painter.still((1600, 900), 60.0, 22.0).unwrap();
        let sky = g.bitmap(&Picture { width: 1600, height: 900, pixels: sky }).unwrap();
        let small = g.small_screen();
        g.set_wallpaper(Some(Picture { width: small.0, height: small.1, pixels: painter.still(small, 60.0, 22.0).unwrap() }));
        let now = windows::Win32::Foundation::SYSTEMTIME { wYear: 2026, wMonth: 12, wDayOfWeek: 3, wDay: 16, wHour: 22, wMinute: 4, ..Default::default() };
        let all: std::collections::BTreeSet<String> = Kind::ON_LOCK.iter().map(|kind| kind.name().into()).collect();
        for (chosen, look, screen, count, file) in [(Default::default(), 0, 1600.0, 0, "glimt-lasskarm.png"), (all.clone(), 0, 1600.0, 5, "glimt-lasskarm-widgetar.png"), (all, 8, 800.0, 3, "glimt-lasskarm-smal.png")] {
            let state = State { lock_parts: chosen, look, ..State::new() };
            let parts = parts(&state, screen);
            assert_eq!(parts.len(), count, "only as many as there is room for");
            let app = App::new(state, now);
            assert!(parts.iter().all(|kind| app.size(*kind).1 - view::TOP - view::SIDE < HIGH - 70.0 - PARTS), "they end above the words at the bottom");
            let wide = wide(&parts);
            g.origin = ((1600.0 - wide) / 2.0, 100.0);
            let front = g.canvas(wide as i32, HIGH as i32, 1.0, |g| paint(g, &app, &parts), |_, pixels| Ok(pixels.to_vec())).unwrap();
            let front = g.bitmap(&Picture { width: wide as u32, height: HIGH as u32, pixels: front }).unwrap();
            g.canvas(1600, 900, 1.0, |g| {
                g.picture(&sky, rect(0.0, 0.0, 1600.0, 900.0), 0.0, 1.0);
                g.picture(&front, rect((1600.0 - wide) / 2.0, 100.0, wide, HIGH), 0.0, 1.0);
            }, |_, pixels| crate::draw::save_png(&g.images, file, 1600, 900, pixels)).unwrap();
        }
    }
}
