//! The empty desktop keeps ordinary left clicks and selection. A right drag marks icons and a right click opens Glimt's menu.
//! Icons, windows and everything else keep what they have in Windows.

use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU8, AtomicU32, Ordering::Relaxed};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::{ClientToScreen, PtInRect};
use windows::Win32::System::Com::*;
use windows::Win32::System::Threading::*;
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{Interface, Result};

use crate::shell::desktop_list;
use crate::wallpaper;

/// To Glimt's main window. `wparam` is one of these, and the pointer says where.
pub const MARK: usize = 0;
pub const MARKED: usize = 1;
pub const MENU: usize = 2;
/// The middle button went down on the empty desktop, and went up again: the ring of wallpapers opens, and picks.
pub const RING: usize = 3;
pub const PICK: usize = 4;

/// Where the icons are on the screen, in the order of Explorer.
static CELLS: Mutex<Vec<RECT>> = Mutex::new(vec![]);
static JOBS: OnceLock<Sender<Job>> = OnceLock::new();
static LATER: OnceLock<Sender<()>> = OnceLock::new();
static HOOK_THREAD: AtomicU32 = AtomicU32::new(0);
static WANTED: AtomicBool = AtomicBool::new(false);
/// Glimt's main window, the message it wants, and the window of the live wallpaper.
static MAIN: (AtomicIsize, AtomicU32) = (AtomicIsize::new(0), AtomicU32::new(0));
static WALLPAPER: AtomicIsize = AtomicIsize::new(0);
/// Which button is held on the empty desktop.
static HELD: AtomicU8 = AtomicU8::new(NONE);
const NONE: u8 = 0;
const LEFT: u8 = 1;
const RIGHT: u8 = 2;
const MARKING: u8 = 3;
/// A bit of its own, like LEFT and RIGHT, for what Windows has seen.
const MIDDLE: u8 = 4;
/// The middle button went down on the empty desktop, so its release belongs to the ring, wherever it is let go.
pub static TURNS: AtomicBool = AtomicBool::new(false);
static RINGING: AtomicBool = AtomicBool::new(false);
/// The buttons whose release Windows must not see, because it has not seen them go down, or has seen them go up already.
static OWED: AtomicU8 = AtomicU8::new(0);
/// Where the right button went down.
static START: Mutex<POINT> = Mutex::new(POINT { x: 0, y: 0 });
/// A move that Glimt has not looked at yet.
static MOVED: AtomicBool = AtomicBool::new(false);
/// When the hook last heard from the mouse.
static HEARD: Mutex<Option<Instant>> = Mutex::new(None);
/// The right button was held through a silence, so it may have been let go unheard: it no longer marks.
static DOUBT: AtomicBool = AtomicBool::new(false);

/// Marks the clicks that Glimt itself sends.
const OWN: usize = 0x676C_696D;

enum Job {
    /// Find out where the icons are.
    Look,
    /// Mark the icons that this touches, and no others.
    Mark(RECT),
    /// Let go of all icons.
    Clear,
}

/// What the mouse must not wait for. Windows hears about a click only after the thread with the hook has answered,
/// so a click that is sent from there makes both wait until Windows gives up, and then a button stays down.
/// Starts or stops listening to the mouse. It is never on during games.
pub fn listen(on: bool, main: HWND, message: u32, wallpaper: Option<HWND>) {
    MAIN.0.store(main.0 as isize, Relaxed);
    MAIN.1.store(message, Relaxed);
    WALLPAPER.store(wallpaper.map_or(0, |w| w.0 as isize), Relaxed);
    if WANTED.swap(on, Relaxed) == on {
        return;
    }
    if on {
        JOBS.get_or_init(|| {
            let (send, jobs) = channel();
            std::thread::spawn(move || look_after(jobs));
            send
        });
        LATER.get_or_init(|| {
            let (send, later) = channel();
            std::thread::spawn(move || do_later(later));
            send
        });
        std::thread::Builder::new().name("mouse".into()).spawn(watch).unwrap();
    } else {
        _ = unsafe { PostThreadMessageW(HOOK_THREAD.load(Relaxed), WM_QUIT, WPARAM(0), LPARAM(0)) };
    }
}

/// Where the marking began.
pub fn start() -> POINT {
    *START.lock().unwrap()
}

pub fn marking() -> bool {
    HELD.load(Relaxed) == MARKING
}

/// Glimt has seen the latest move and wants to hear about the next.
pub fn seen() {
    MOVED.store(false, Relaxed);
}

pub fn mark(area: RECT) {
    if let Some(jobs) = JOBS.get() {
        _ = jobs.send(Job::Mark(area));
    }
}

/// The menu that Windows itself has for the desktop.
pub fn windows_menu(at: POINT) {
    if let Some(list) = desktop_list() {
        unsafe {
            let Ok(view) = GetParent(list) else { return };
            let mut process = 0;
            GetWindowThreadProcessId(view, Some(&mut process));
            _ = AllowSetForegroundWindow(process);
            _ = PostMessageW(Some(view), WM_CONTEXTMENU, WPARAM(list.0 as usize), LPARAM((at.x as u16 as u32 | (at.y as u16 as u32) << 16) as isize));
        }
    }
}

// ---------- the mouse ----------

fn watch() {
    // A thread of its own, because every movement of the mouse waits for the answer.
    unsafe {
        HOOK_THREAD.store(GetCurrentThreadId(), Relaxed);
        _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL);
        let mut hook = SetWindowsHookExW(WH_MOUSE_LL, Some(on_mouse), None, 0);
        // Windows drops a hook without a word when the computer has been too busy for it to answer, so it is renewed now and then.
        SetTimer(None, 0, 10_000, None);
        let mut message = MSG::default();
        // Stopped before it could be told: then `WANTED` says so.
        while WANTED.load(Relaxed) && GetMessageW(&mut message, None, 0, 0).as_bool() {
            if message.message == WM_TIMER && let Ok(new) = SetWindowsHookExW(WH_MOUSE_LL, Some(on_mouse), None, 0) {
                if let Ok(old) = std::mem::replace(&mut hook, Ok(new)) {
                    _ = UnhookWindowsHookEx(old);
                }
            }
        }
        if let Ok(hook) = hook {
            _ = UnhookWindowsHookEx(hook);
        }
        let_go(); // a game may have started while the button was down
    }
}

fn tell(what: usize) {
    _ = unsafe { PostMessageW(Some(HWND(MAIN.0.load(Relaxed) as _)), MAIN.1.load(Relaxed), WPARAM(what), LPARAM(0)) };
}


/// Ends whatever the held button was doing. Returns what it was.
fn let_go() -> u8 {
    let was = HELD.swap(NONE, Relaxed);
    match was {
        MARKING => tell(MARKED),
        _ => {}
    }
    was
}

unsafe extern "system" fn on_mouse(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        // SAFETY: Windows promises this structure for HC_ACTION.
        let event = unsafe { *(lparam.0 as *const MSLLHOOKSTRUCT) };
        // Not Glimt's own clicks, and not fingers and pens, which Windows turns into a mouse.
        let real = event.dwExtraInfo != OWN && event.dwExtraInfo as u32 & 0xFFFF_FF00 != 0xFF51_5700;
        // While the ring or the row of wallpapers is open the wheel turns it, wherever the pointer is.
        if real && wparam.0 as u32 == WM_MOUSEWHEEL && TURNS.load(Relaxed) {
            _ = unsafe { PostMessageW(Some(HWND(MAIN.0.load(Relaxed) as _)), WM_MOUSEWHEEL, WPARAM(event.mouseData as usize & 0xFFFF_0000), LPARAM(0)) };
            return LRESULT(1);
        }
        if real && answer(wparam.0 as u32, event.pt) {
            return LRESULT(1);
        }
    }
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

/// Whether Windows should never hear about this.
fn answer(message: u32, at: POINT) -> bool {
    // Silence while a button is held: nothing reaches the hook behind a question of Windows or the lock screen, where it may be let go.
    let silent = HEARD.lock().unwrap().replace(Instant::now()).is_some_and(|at| at.elapsed() > Duration::from_secs(3));
    match message {
        WM_MOUSEMOVE => {
            // A right button let go where Glimt could not hear it must not mark much later. Its release still opens the menu.
            if HELD.load(Relaxed) == RIGHT && silent {
                DOUBT.store(true, Relaxed);
            }
            if matches!(HELD.load(Relaxed), RIGHT | MARKING) && !DOUBT.load(Relaxed) {
                let from = start();
                if (at.x - from.x).abs().max((at.y - from.y).abs()) > 6 && HELD.swap(MARKING, Relaxed) == RIGHT {
                    if let Some(hand) = LATER.get() {
                        _ = hand.send(()); // Give Explorer the keyboard so Delete works on the icons.
                    }
                }
                if HELD.load(Relaxed) == MARKING && !MOVED.swap(true, Relaxed) {
                    tell(MARK);
                }
            } else {
                look_soon(at);
            }
            false
        }
        WM_LBUTTONDOWN | WM_RBUTTONDOWN => {
            let button = if message == WM_LBUTTONDOWN { LEFT } else { RIGHT };
            // Whatever was held is over: either the other button is down too, or Windows never told that it was let go.
            OWED.fetch_and(!button, Relaxed);
            let_go();
            DOUBT.store(false, Relaxed);
            // With swapped buttons either of them may be the one that clicks. The wallpaper sees which is down.
            let swapped = swapped();
            if button == LEFT || swapped {
                let window = WALLPAPER.load(Relaxed);
                if window != 0 && on_main_screen(at) && is_bare(at) {
                    _ = unsafe { PostMessageW(Some(HWND(window as _)), wallpaper::CLICK, WPARAM(0), LPARAM(0)) };
                }
            }
            if button == LEFT || !is_empty(at) {
                return false;
            }
            if let Some(jobs) = JOBS.get() {
                // No click here: Explorer would take the keyboard a moment later, and that closes Glimt's menu.
                _ = jobs.send(Job::Clear);
            }
            *START.lock().unwrap() = at;
            MOVED.store(false, Relaxed);
            OWED.fetch_or(button, Relaxed);
            HELD.store(button, Relaxed);
            true
        }
        WM_MBUTTONDOWN => {
            let ring = on_main_screen(at) && is_empty(at);
            RINGING.store(ring, Relaxed);
            if ring {
                *START.lock().unwrap() = at;
                tell(RING);
            }
            ring
        }
        WM_MBUTTONUP => {
            let ring = RINGING.swap(false, Relaxed);
            if ring {
                tell(PICK);
            }
            // As with the right button: if Windows has seen the press after all, it sees the release too.
            ring && !is_down(MIDDLE)
        }
        WM_LBUTTONUP | WM_RBUTTONUP => {
            let button = if message == WM_LBUTTONUP { LEFT } else { RIGHT };
            let held = HELD.load(Relaxed);
            // Windows does not wait for an answer for long. If it has seen the press after all, it must see the release too.
            let seen = is_down(button);
            if held == button || held == MARKING && button == RIGHT {
                let_go();
                if held == RIGHT && !seen {
                    tell(MENU);
                }
            }
            OWED.fetch_and(!button, Relaxed) & button != 0 && !seen
        }
        _ => false,
    }
}

fn do_later(jobs: Receiver<()>) {
    for () in jobs {
        // The pointer may already have left the desktop for a window, which must not get a click it never asked for.
        let mut at = POINT::default();
        if unsafe { GetCursorPos(&mut at) }.is_ok() && is_desktop(at) {
            click(&[MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP]);
        }
    }
}

/// What Windows thinks, not what the finger does.
fn is_down(button: u8) -> bool {
    #[cfg(test)]
    return tests::SEEN.load(Relaxed) & button != 0;
    #[cfg(not(test))]
    return unsafe { GetAsyncKeyState(match button { LEFT => VK_LBUTTON, RIGHT => VK_RBUTTON, _ => VK_MBUTTON }.0 as i32) } < 0;
}

fn click(parts: &[MOUSE_EVENT_FLAGS]) {
    let parts: Vec<INPUT> = parts.iter().map(|part| INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi: MOUSEINPUT { dwFlags: *part, dwExtraInfo: OWN, ..Default::default() } } }).collect();
    unsafe { SendInput(&parts, size_of::<INPUT>() as i32) };
}

fn on_main_screen(at: POINT) -> bool {
    unsafe { (0..GetSystemMetrics(SM_CXSCREEN)).contains(&at.x) && (0..GetSystemMetrics(SM_CYSCREEN)).contains(&at.y) }
}

pub fn class(window: HWND) -> String {
    let mut name = [0u16; 32];
    let length = unsafe { GetClassNameW(window, &mut name) } as usize;
    String::from_utf16_lossy(&name[..length])
}

/// The desktop or one of the layers that it is made of. Folders have such lists too, so the outermost window decides.
fn is_desktop(at: POINT) -> bool {
    unsafe {
        let window = WindowFromPoint(at);
        matches!(class(window).as_str(), "SysListView32" | "SHELLDLL_DefView" | "WorkerW" | "Progman") && matches!(class(GetAncestor(window, GA_ROOT)).as_str(), "WorkerW" | "Progman")
    }
}

fn swapped() -> bool {
    !cfg!(test) && unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0
}

/// Empty, and the buttons are where Glimt expects them for its own right button.
fn is_empty(at: POINT) -> bool {
    !swapped() && is_bare(at)
}

/// The desktop is there, with no icon on it, and nothing else waits for this click.
fn is_bare(at: POINT) -> bool {
    if cfg!(test) {
        return at.x < 100;
    }
    unsafe {
        if !is_desktop(at) {
            return false;
        }
        // Ctrl, Shift and Alt mean something to Explorer.
        if [VK_SHIFT, VK_CONTROL, VK_MENU].iter().any(|key| GetAsyncKeyState(key.0 as i32) < 0) {
            return false;
        }
        // A menu that is open, something that is being dragged, or the new name of an icon.
        let mut front = GUITHREADINFO { cbSize: size_of::<GUITHREADINFO>() as u32, ..Default::default() };
        if GetGUIThreadInfo(0, &mut front).is_ok() && (front.flags.contains(GUI_INMENUMODE) || !front.hwndCapture.is_invalid() || class(front.hwndFocus) == "Edit" && class(front.hwndActive) == "Progman") {
            return false;
        }
    }
    // If the list is being written right now, Windows may take this one.
    CELLS.try_lock().is_ok_and(|cells| !cells.iter().any(|cell| unsafe { PtInRect(cell, at) }.as_bool()))
}

/// Keeps the places of the icons fresh while the pointer is over the desktop.
fn look_soon(at: POINT) {
    static LAST: Mutex<Option<Instant>> = Mutex::new(None);
    let Ok(mut last) = LAST.try_lock() else { return };
    if last.is_none_or(|last| last.elapsed() > Duration::from_millis(400)) {
        *last = Some(Instant::now());
        if is_desktop(at) && let Some(jobs) = JOBS.get() {
            _ = jobs.send(Job::Look);
        }
    }
}

// ---------- the icons ----------

/// Explorer answers here, so that neither the mouse nor Glimt has to wait for it.
fn look_after(jobs: Receiver<Job>) {
    _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    let mut folder = None;
    let mut marked: Vec<bool> = vec![];
    loop {
        let mut job = match jobs.recv_timeout(Duration::from_secs(30)) {
            Ok(job) => job,
            Err(RecvTimeoutError::Timeout) => continue,
            Err(RecvTimeoutError::Disconnected) => return,
        };
        while let Ok(newer) = jobs.try_recv() {
            // Only the newest matters, but looking can wait.
            if !matches!((&job, &newer), (Job::Mark(_) | Job::Clear, Job::Look)) {
                job = newer;
            }
        }
        if folder.is_none() {
            folder = desktop_folder().ok();
        }
        let Some(view) = &folder else { continue };
        let done = match job {
            Job::Look => {
                marked.clear();
                cells(view).map(|new| *CELLS.lock().unwrap() = new)
            }
            Job::Clear => {
                marked.clear();
                view.cast::<IShellView>().and_then(|view| unsafe { view.SelectItem(std::ptr::null(), SVSI_DESELECTOTHERS.0 as u32) })
            }
            Job::Mark(area) => {
                let touched: Vec<bool> = CELLS.lock().unwrap().iter().map(|cell| touches(cell, &area)).collect();
                let changes: Vec<(usize, bool)> = touched.iter().copied().enumerate().filter(|(i, now)| marked.get(*i).copied().unwrap_or(false) != *now).collect();
                marked = touched;
                changes.into_iter().try_for_each(|(i, on)| unsafe { view.SelectItem(i as i32, if on { SVSI_SELECT.0 } else { SVSI_DESELECT.0 } as u32) })
            }
        };
        if done.is_err() {
            folder = None; // Explorer has started again
        }
    }
}

fn touches(a: &RECT, b: &RECT) -> bool {
    a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom
}

/// The folder view that Explorer shows as the desktop.
fn desktop_folder() -> Result<IFolderView2> {
    unsafe {
        let windows: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_LOCAL_SERVER)?;
        let mut handle = 0;
        let desktop = windows.FindWindowSW(&VARIANT::default(), &VARIANT::default(), SWC_DESKTOP, &mut handle, SWFO_NEEDDISPATCH)?;
        let browser: IShellBrowser = desktop.cast::<IServiceProvider>()?.QueryService(&SID_STopLevelBrowser)?;
        browser.QueryActiveShellView()?.cast()
    }
}

/// Where each icon and its name are on the screen.
fn cells(view: &IFolderView2) -> Result<Vec<RECT>> {
    unsafe {
        let Some(list) = desktop_list().filter(|list| IsWindowVisible(*list).as_bool()) else { return Ok(vec![]) };
        let (mut step, mut corner) = (POINT::default(), POINT::default());
        view.GetSpacing(&mut step)?;
        _ = ClientToScreen(list, &mut corner);
        let (mut mode, mut icon) = (FOLDERVIEWMODE::default(), 0);
        view.GetViewModeAndIconSize(&mut mode, &mut icon)?;
        (0..view.ItemCount(SVGIO_ALLVIEW)?).map(|i| {
            let item = view.Item(i)?;
            let at = view.GetItemPosition(item);
            CoTaskMemFree(Some(item as *const _));
            let at = at?;
            Ok(cell((corner.x + at.x, corner.y + at.y), (step.x, step.y), icon))
        }).collect()
    }
}

/// Explorer tells the corner of the picture, and the name under it is as wide as the step to the next icon.
fn cell((x, y): (i32, i32), (wide, high): (i32, i32), icon: i32) -> RECT {
    let left = x - (wide - icon).max(0) / 2;
    RECT { left, top: y, right: left + wide, bottom: y + high }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The buttons that Windows thinks are down.
    pub static SEEN: AtomicU8 = AtomicU8::new(0);

    #[test]
    fn icons_are_touched_by_the_marking() {
        let icon = cell((20, 10), (76, 100), 48);
        assert_eq!(icon, RECT { left: 6, top: 10, right: 82, bottom: 110 });
        assert!(touches(&icon, &RECT { left: 80, top: 100, right: 300, bottom: 300 }));
        assert!(!touches(&icon, &RECT { left: 82, top: 0, right: 300, bottom: 300 }));
    }

    /// Whatever gets lost on the way, other programs get both halves of every click.
    #[test]
    fn no_click_is_ever_stolen() {
        const LOST: u32 = 0;
        let (desktop, program) = (POINT { x: 50, y: 50 }, POINT { x: 900, y: 50 });
        // Explorer sees both ends of a left drag.
        assert!(!answer(WM_LBUTTONDOWN, desktop) && HELD.load(Relaxed) == NONE);
        assert!(!answer(WM_MOUSEMOVE, program) && !answer(WM_LBUTTONUP, program));
        // Right: neither of them. Pulled, it marks.
        assert!(answer(WM_RBUTTONDOWN, desktop) && !answer(WM_MOUSEMOVE, program) && marking() && answer(WM_RBUTTONUP, program) && !marking());
        for before in [
            &[WM_LBUTTONDOWN, LOST][..], &[WM_RBUTTONDOWN, LOST], &[WM_RBUTTONDOWN, WM_MOUSEMOVE, LOST], &[WM_LBUTTONDOWN, WM_RBUTTONDOWN, LOST],
            &[WM_RBUTTONDOWN, WM_LBUTTONDOWN, LOST], &[WM_LBUTTONDOWN, WM_RBUTTONDOWN, WM_LBUTTONUP, LOST], &[WM_RBUTTONDOWN, WM_LBUTTONDOWN, WM_RBUTTONUP, LOST],
        ] {
            for (down, up) in [(WM_LBUTTONDOWN, WM_LBUTTONUP), (WM_RBUTTONDOWN, WM_RBUTTONUP)] {
                before.iter().for_each(|message| _ = answer(*message, desktop));
                assert!(!answer(down, program) && HELD.load(Relaxed) == NONE, "{before:?} then {down:#x}");
                assert!(!answer(WM_MOUSEMOVE, desktop) && !answer(up, program), "{before:?} then {up:#x}");
                OWED.store(0, Relaxed);
            }
        }
        // Windows gave up waiting and took the press, so it gets the release as well.
        assert!(answer(WM_RBUTTONDOWN, desktop));
        SEEN.store(RIGHT, Relaxed);
        assert!(!answer(WM_RBUTTONUP, desktop) && HELD.load(Relaxed) == NONE);
        // Held still through a silence: no marking, but the release is still a right-click.
        SEEN.store(0, Relaxed);
        assert!(answer(WM_RBUTTONDOWN, desktop));
        *HEARD.lock().unwrap() = Some(Instant::now() - Duration::from_secs(4));
        assert!(!answer(WM_MOUSEMOVE, program) && !marking() && HELD.load(Relaxed) == RIGHT);
        assert!(answer(WM_RBUTTONUP, program) && HELD.load(Relaxed) == NONE);
        SEEN.store(0, Relaxed);
        // Middle: both halves on the empty desktop are the ring's, also when let go over a program. Elsewhere they are the program's.
        assert!(answer(WM_MBUTTONDOWN, desktop) && answer(WM_MBUTTONUP, program));
        assert!(!answer(WM_MBUTTONDOWN, program) && !answer(WM_MBUTTONUP, desktop));
        assert!(answer(WM_MBUTTONDOWN, desktop));
        SEEN.store(MIDDLE, Relaxed);
        assert!(!answer(WM_MBUTTONUP, desktop), "Windows took the press, so it gets the release");
        SEEN.store(0, Relaxed);
    }

    /// Only looks: where Explorer says that the icons are.
    #[test]
    #[ignore = "asks the desktop of the computer"]
    fn asks_explorer() {
        _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let view = desktop_folder().unwrap();
        let began = Instant::now();
        let cells = cells(&view).unwrap();
        println!("{} icons in {:?}", cells.len(), began.elapsed());
        cells.iter().take(8).for_each(|c| println!("{} {} {} {}", c.left, c.top, c.right, c.bottom));
    }
}
