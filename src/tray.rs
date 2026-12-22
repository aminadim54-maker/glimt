//! The small icons that programs keep beside the clock. Programs look for the taskbar and tell it about their icon,
//! so Glimt has a window with that name in front of it. Everything goes on to the real one, which keeps its own icons.

use std::sync::{Arc, Mutex};
use windows::Win32::Foundation::*;
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{Result, w};

use crate::shell;

const ICON_DATA: usize = 1;
const LOOK: usize = 1;

pub type Shared = Arc<Mutex<Vec<Icon>>>;

#[derive(Default)]
pub struct Icon {
    window: usize,
    id: u32,
    guid: [u8; 16],
    /// What the program wants to hear when the icon is clicked, and in which way.
    message: u32,
    version: u32,
    pub hidden: bool,
    pub tip: String,
    /// Glimt's own copy, because the program may throw its icon away.
    pub picture: Own,
}

#[derive(Default)]
pub struct Own(usize);

impl Own {
    pub fn handle(&self) -> HICON {
        HICON(self.0 as _)
    }
}

impl Drop for Own {
    fn drop(&mut self) {
        if self.0 != 0 {
            _ = unsafe { DestroyIcon(self.handle()) };
        }
    }
}

struct Host {
    icons: Shared,
    /// Where to tell that something changed.
    window: HWND,
    message: u32,
}

pub fn start(window: HWND, message: u32) -> Shared {
    let icons = Shared::default();
    if cfg!(test) {
        return icons; // a test must not tell every program that the taskbar has come back
    }
    let (shared, window) = (icons.clone(), window.0 as isize);
    // On its own thread, so that no program has to wait for Glimt.
    std::thread::Builder::new().name("tray".into()).spawn(move || _ = host(Host { icons: shared, window: HWND(window as _), message })).unwrap();
    icons
}

fn host(host: Host) -> Result<()> {
    unsafe {
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(on_message), lpszClassName: w!("Shell_TrayWnd"), ..Default::default() });
        // In the same place as the real one, for programs that want to know where that is.
        let mut place = RECT::default();
        if let Some(real) = shell::taskbar() {
            _ = GetWindowRect(real, &mut place);
        }
        // Layered and never given a picture, so it cannot be seen even when a program shows "the taskbar" it found first: that drew an empty dark bar.
        let window = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED | WS_EX_TRANSPARENT, w!("Shell_TrayWnd"), None, WS_POPUP, place.left, place.top, place.right - place.left, place.bottom - place.top, None, None, None, None)?;
        SetWindowLongPtrW(window, GWLP_USERDATA, Box::into_raw(Box::new(host)) as isize); // lives as long as Glimt
        SetTimer(Some(window), LOOK, 1000, None);
        stay_first(window);
        // What Windows itself says when it has a new taskbar. Every program answers with its icons.
        _ = SendNotifyMessageW(HWND_BROADCAST, RegisterWindowMessageW(w!("TaskbarCreated")), WPARAM(0), LPARAM(0));
        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).as_bool() {
            DispatchMessageW(&message);
        }
    }
    Ok(())
}

/// Programs talk to the taskbar they find first.
fn stay_first(window: HWND) {
    unsafe {
        if FindWindowW(w!("Shell_TrayWnd"), None).is_ok_and(|first| first != window) {
            _ = SetWindowPos(window, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        }
    }
}

extern "system" fn on_message(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe {
        let host = GetWindowLongPtrW(window, GWLP_USERDATA) as *const Host;
        let real = || shell::taskbar();
        match message {
            WM_COPYDATA if !host.is_null() => {
                let host = &*host;
                let data = &*(lparam.0 as *const COPYDATASTRUCT);
                if data.dwData == ICON_DATA && !data.lpData.is_null() {
                    let bytes = std::slice::from_raw_parts(data.lpData as *const u8, data.cbData as usize);
                    let copy = |icon: u32| Own(CopyIcon(HICON(icon as i32 as isize as _)).map_or(0, |icon| icon.0 as usize));
                    if take(&mut host.icons.lock().unwrap(), bytes, copy) {
                        _ = PostMessageW(Some(host.window), host.message, WPARAM(0), LPARAM(0));
                    }
                }
                let mut answer = 0;
                if let Some(real) = real() {
                    SendMessageTimeoutW(real, message, wparam, lparam, SMTO_ABORTIFHUNG, 3000, Some(&mut answer));
                }
                LRESULT(if data.dwData == ICON_DATA { answer.max(1) } else { answer } as isize)
            }
            WM_TIMER if !host.is_null() => {
                stay_first(window);
                // In the place of the real one, which moves with the screen and may not have been there when Glimt started.
                let (mut real, mut mine) = (RECT::default(), RECT::default());
                if let Some(taskbar) = shell::taskbar()
                    && GetWindowRect(taskbar, &mut real).is_ok()
                    && GetWindowRect(window, &mut mine).is_ok()
                    && real != mine
                {
                    _ = SetWindowPos(window, None, real.left, real.top, real.right - real.left, real.bottom - real.top, SWP_NOACTIVATE | SWP_NOZORDER);
                }
                let host = &*host;
                let mut icons = host.icons.lock().unwrap();
                let before = icons.len();
                icons.retain(|icon| IsWindow(Some(icon.hwnd())).as_bool()); // a program that crashed says nothing
                if icons.len() != before {
                    _ = PostMessageW(Some(host.window), host.message, WPARAM(0), LPARAM(0));
                }
                LRESULT(0)
            }
            WM_COMMAND | WM_USER.. => {
                if let Some(real) = real() {
                    _ = PostMessageW(Some(real), message, wparam, lparam);
                }
                LRESULT(0)
            }
            WM_CLOSE => LRESULT(0), // programs must keep finding a taskbar
            WM_WINDOWPOSCHANGING => {
                (*(lparam.0 as *mut WINDOWPOS)).flags &= !SWP_SHOWWINDOW; // it stays hidden whoever asks
                DefWindowProcW(window, message, wparam, lparam)
            }
            _ => DefWindowProcW(window, message, wparam, lparam),
        }
    }
}

/// Reads what a program says about its icon. Windows sends it in the same form from programs of 32 and 64 bits.
/// True when there is something new to show.
fn take(icons: &mut Vec<Icon>, data: &[u8], copy: impl Fn(u32) -> Own) -> bool {
    const SIGN: u32 = 0x3475_3423;
    const ADD: u32 = 0;
    const CHANGE: u32 = 1;
    const DELETE: u32 = 2;
    const VERSION: u32 = 4;
    let number = |at: usize| data.get(at..at + 4).map_or(0, |b| u32::from_le_bytes(b.try_into().unwrap()));
    // The first eight bytes are the sign and what to do, the rest is about the icon.
    let (order, about) = (number(4), 8);
    if number(0) != SIGN || data.len() < about + 24 {
        return false;
    }
    let (window, id, flags) = (number(about + 4) as i32 as isize as usize, number(about + 8), number(about + 12));
    let mut guid = [0; 16];
    if flags & 0x20 != 0 && let Some(bytes) = data.get(about + 936..about + 952) {
        guid.copy_from_slice(bytes);
    }
    let found = icons.iter().position(|i| if guid != [0; 16] { i.guid == guid } else { i.window == window && i.id == id });
    match order {
        DELETE => return found.map(|i| icons.remove(i)).is_some(),
        VERSION => {
            if let Some(i) = found {
                icons[i].version = number(about + 800);
            }
            return false;
        }
        ADD | CHANGE => {}
        _ => return false,
    }
    let i = found.unwrap_or_else(|| {
        icons.push(Icon { window, id, guid, ..Default::default() });
        icons.len() - 1
    });
    let icon = &mut icons[i];
    (icon.window, icon.id) = (window, id);
    if flags & 1 != 0 {
        icon.message = number(about + 16);
    }
    if flags & 2 != 0 {
        icon.picture = copy(number(about + 20));
    }
    if flags & 4 != 0 {
        let text: Vec<u16> = data.get(about + 24..about + 280).unwrap_or(&[]).chunks(2).map(|b| u16::from_le_bytes([b[0], b[1]])).take_while(|u| *u != 0).collect();
        icon.tip = String::from_utf16_lossy(&text);
    }
    if flags & 8 != 0 && number(about + 284) & 1 != 0 {
        icon.hidden = number(about + 280) & 1 != 0;
    }
    true
}

#[derive(Clone, Copy, PartialEq)]
pub enum Click {
    Left,
    Double,
    Right,
}

impl Icon {
    fn hwnd(&self) -> HWND {
        HWND(self.window as _)
    }

    pub fn key(&self) -> (usize, u32) {
        (self.window, self.id)
    }

    /// Tells the program in the words that the taskbar uses.
    pub fn click(&self, click: Click, at: POINT) {
        const SELECT: u32 = WM_USER;
        unsafe {
            let mut process = 0;
            GetWindowThreadProcessId(self.hwnd(), Some(&mut process));
            _ = AllowSetForegroundWindow(process); // or its menu would never close
        }
        let words: &[u32] = match click {
            Click::Left => &[WM_LBUTTONDOWN, WM_LBUTTONUP, SELECT],
            Click::Double => &[WM_LBUTTONDBLCLK, WM_LBUTTONUP],
            Click::Right => &[WM_RBUTTONDOWN, WM_RBUTTONUP, WM_CONTEXTMENU],
        };
        for &word in words.iter().filter(|word| self.version >= 3 || !matches!(**word, SELECT | WM_CONTEXTMENU)) {
            let (w, l) = self.words(word, at);
            _ = unsafe { PostMessageW(Some(self.hwnd()), self.message, WPARAM(w), LPARAM(l)) };
        }
    }

    fn words(&self, word: u32, at: POINT) -> (usize, isize) {
        if self.version >= 4 {
            ((at.x as u16 as usize) | (at.y as u16 as usize) << 16, (word | self.id << 16) as i32 as isize)
        } else {
            (self.id as usize, word as isize)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(order: u32, window: u32, id: u32, flags: u32, tip: &str) -> Vec<u8> {
        let mut data = vec![0u8; 8 + 956];
        for (at, value) in [(0, 0x3475_3423), (4, order), (8, 956), (12, window), (16, id), (20, flags), (24, 0x8001), (28, 77)] {
            data[at..at + 4].copy_from_slice(&u32::to_le_bytes(value));
        }
        tip.encode_utf16().enumerate().for_each(|(i, unit)| data[32 + i * 2..34 + i * 2].copy_from_slice(&unit.to_le_bytes()));
        data
    }

    #[test]
    fn icons_come_change_and_go() {
        let mut icons = vec![];
        let none = |_| Own(0);
        assert!(take(&mut icons, &said(0, 10, 1, 7, "Steam"), none) && take(&mut icons, &said(0, 10, 2, 7, "Ljud på"), none));
        assert!(take(&mut icons, &said(1, 10, 1, 4, "Steam – 2 nya"), none));
        assert_eq!(icons.iter().map(|i| i.tip.as_str()).collect::<Vec<_>>(), ["Steam – 2 nya", "Ljud på"]);
        assert_eq!((icons[0].message, icons[0].key()), (0x8001, (10, 1)));
        let mut version = said(4, 10, 2, 0, "");
        version[808..812].copy_from_slice(&4u32.to_le_bytes());
        assert!(!take(&mut icons, &version, none) && icons[1].version == 4);
        assert_eq!(icons[0].words(WM_RBUTTONUP, POINT { x: 5, y: 6 }), (1, WM_RBUTTONUP as isize));
        assert_eq!(icons[1].words(WM_CONTEXTMENU, POINT { x: 5, y: 6 }), (5 | 6 << 16, (WM_CONTEXTMENU | 2 << 16) as isize));
        assert!(take(&mut icons, &said(2, 10, 1, 0, ""), none) && icons.len() == 1);
        assert!(!take(&mut icons, &said(2, 99, 1, 0, ""), none));
        assert!(!take(&mut icons, &[1, 2, 3], none) && !take(&mut icons, &said(0, 1, 1, 7, "")[..20], none), "damaged data");
    }
}
