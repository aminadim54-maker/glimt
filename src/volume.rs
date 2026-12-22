//! A headset changes the volume itself, without a key that Glimt could take before Windows sees it. Then Windows shows a box of its own, which is
//! hidden here the moment it comes, and the island tells how loud it became instead. Where the island cannot, as over a game, the box stays.
//! The same little window of Explorer's tells about the light of the screen and the flight mode, so it is only hidden when the volume has just
//! changed. The box of Windows 10 is another window and stays.

use std::sync::Mutex;
use std::sync::atomic::Ordering::Relaxed;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::*;
use windows::Win32::Media::Audio::Endpoints::{IAudioEndpointVolume, IAudioEndpointVolumeCallback, IAudioEndpointVolumeCallback_Impl};
use windows::Win32::Media::Audio::{AUDIO_VOLUME_NOTIFICATION_DATA, IMMDeviceEnumerator, MMDeviceEnumerator, eMultimedia, eRender};
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance};
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{Result, implement};

use crate::shell::{self, VOLUME_TO};

/// Posted to the window that answers the volume keys, with how loud it became in percent.
pub const HEARD: u32 = WM_APP + 31;

/// A change and the box about it come within this time of each other, in either order.
const NEAR: Duration = Duration::from_millis(500);
/// For as long as Windows would have shown its box, the changes after the first one are told too.
const STAYS: Duration = Duration::from_secs(3);

struct Story {
    /// How loud it is in percent, 0 when muted.
    level: u8,
    changed: Option<Instant>,
    /// A box that came before any change was heard of.
    unexplained: Option<(isize, Instant)>,
    hidden: Option<Instant>,
}

static STORY: Mutex<Story> = Mutex::new(Story::NEW);

impl Story {
    const NEW: Story = Story { level: 0, changed: None, unexplained: None, hidden: None };

    /// The volume has changed. Says which box is about it, and whether the island should tell.
    fn changed(&mut self, level: u8, now: Instant) -> (Option<isize>, bool) {
        (self.level, self.changed) = (level, Some(now));
        let window = self.unexplained.take().filter(|(_, at)| now - *at < NEAR).map(|(window, _)| window);
        if window.is_some() {
            self.hidden = Some(now);
        }
        (window, self.hidden.is_some_and(|at| now - at < STAYS))
    }

    /// Windows shows its box. Says whether it is about the volume.
    fn shown(&mut self, window: isize, now: Instant) -> bool {
        let about = self.changed.is_some_and(|at| now - at < NEAR);
        if about {
            self.hidden = Some(now);
        } else {
            self.unexplained = Some((window, now));
        }
        about
    }
}

/// Hears every change at once, whoever makes it.
#[implement(IAudioEndpointVolumeCallback)]
pub struct Ear;

impl IAudioEndpointVolumeCallback_Impl for Ear_Impl {
    fn OnNotify(&self, data: *mut AUDIO_VOLUME_NOTIFICATION_DATA) -> Result<()> {
        // SAFETY: Windows lends this structure for the call.
        if let Some(data) = unsafe { data.as_ref() } {
            changed(percent(data.fMasterVolume, data.bMuted.as_bool()), VOLUME_TO.load(Relaxed));
        }
        Ok(())
    }
}

fn percent(level: f32, muted: bool) -> u8 {
    if muted { 0 } else { (level * 100.0).round() as u8 }
}

/// The loudspeaker that sound comes out of, with its name in Windows, while the ear is at it.
pub type Used = Option<(String, IAudioEndpointVolume)>;

/// How loud it is in percent, 0 when muted. The ear follows when the sound begins to come out somewhere else, as when a headset is connected.
pub fn hear(ear: &IAudioEndpointVolumeCallback, used: &mut Used) -> Result<u8> {
    let mut read = || unsafe {
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let device = devices.GetDefaultAudioEndpoint(eRender, eMultimedia)?;
        let id = shell::speaker_id(&device)?;
        if used.as_ref().is_none_or(|(old, _)| *old != id) {
            leave(ear, used);
            let volume: IAudioEndpointVolume = device.Activate(CLSCTX_ALL, None)?;
            volume.RegisterControlChangeNotify(ear)?;
            *used = Some((id, volume));
        }
        let volume = &used.as_ref().unwrap().1;
        Ok(percent(volume.GetMasterVolumeLevelScalar()?, volume.GetMute()?.as_bool()))
    };
    let level = read();
    if level.is_err() {
        leave(ear, used); // the next time everything is asked for anew
    }
    level
}

fn leave(ear: &IAudioEndpointVolumeCallback, used: &mut Used) {
    if let Some((_, volume)) = used.take() {
        _ = unsafe { volume.UnregisterControlChangeNotify(ear) };
    }
}

fn changed(level: u8, to: isize) {
    let (window, tell) = STORY.lock().unwrap().changed(level, Instant::now());
    if to != 0 && tell {
        answer(window, to, level);
    }
}

/// Is told when Explorer shows a window. Asked for again now and then, because an Explorer that has started again is another process.
pub fn watch(watched: &mut (u32, HWINEVENTHOOK)) {
    let mut explorer = 0;
    unsafe {
        GetWindowThreadProcessId(GetShellWindow(), Some(&mut explorer));
        if explorer != 0 && explorer != watched.0 {
            _ = UnhookWinEvent(watched.1);
            *watched = (explorer, SetWinEventHook(EVENT_OBJECT_SHOW, EVENT_OBJECT_SHOW, None, Some(on_shown), explorer, 0, WINEVENT_OUTOFCONTEXT));
        }
    }
}

unsafe extern "system" fn on_shown(_: HWINEVENTHOOK, _: u32, window: HWND, object: i32, _: i32, _: u32, _: u32) {
    if object == OBJID_WINDOW.0 {
        shown(window, VOLUME_TO.load(Relaxed));
    }
}

fn shown(window: HWND, to: isize) {
    if to != 0 && is_box(window) {
        let mut story = STORY.lock().unwrap();
        if story.shown(window.0 as isize, Instant::now()) {
            answer(Some(window.0 as isize), to, story.level);
        }
    }
}

/// Explorer's other windows of this kind, such as Alt+Tab, have a title and take the keyboard.
fn is_box(window: HWND) -> bool {
    let style = WINDOW_EX_STYLE(unsafe { GetWindowLongW(window, GWL_EXSTYLE) } as u32);
    style.contains(WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW) && crate::desktop::class(window).starts_with("XamlExplorerHostIslandWindow") && unsafe { GetWindowTextLengthW(window) } == 0
}

/// Only hides the box, as with the taskbar: Explorer shows it again by itself the next time.
fn answer(window: Option<isize>, to: isize, level: u8) {
    unsafe {
        if let Some(window) = window {
            _ = ShowWindowAsync(HWND(window as _), SW_HIDE);
        }
        _ = PostMessageW(Some(HWND(to as _)), HEARD, WPARAM(level as usize), LPARAM(0));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::core::w;

    #[test]
    fn the_box_is_only_about_the_volume_when_that_has_just_changed() {
        let (start, after) = (Instant::now(), |ms| Duration::from_millis(ms));
        // The change comes first, as it nearly always does, and the ones that follow are told without a new box.
        let mut story = Story::NEW;
        assert_eq!(story.changed(40, start), (None, false), "somebody pulls a line, and Windows shows nothing");
        assert!(story.shown(7, start + after(20)));
        assert_eq!(story.changed(42, start + after(900)), (None, true));
        assert_eq!(story.changed(44, start + after(3100)), (None, false), "the box would have been gone");
        // The box comes first.
        let mut story = Story::NEW;
        assert!(!story.shown(7, start));
        assert_eq!(story.changed(50, start + after(30)), (Some(7), true));
        // The light of the screen.
        let mut story = Story::NEW;
        story.changed(50, start);
        assert!(!story.shown(7, start + after(800)));
        assert_eq!(story.changed(52, start + after(1400)), (None, false), "that box was about something else");
        assert_eq!((percent(0.918, false), percent(0.918, true)), (92, 0));
    }

    /// With windows that look like those of Explorer, on a desktop that nobody sees.
    #[test]
    fn the_box_is_hidden_and_the_level_is_told() {
        use windows::Win32::System::StationsAndDesktops::{CreateDesktopW, DESKTOP_CONTROL_FLAGS, SetThreadDesktop};
        std::thread::spawn(|| unsafe {
            unsafe extern "system" fn plain(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
                unsafe { DefWindowProcW(window, message, w, l) }
            }
            SetThreadDesktop(CreateDesktopW(w!("GlimtVolume"), None, None, DESKTOP_CONTROL_FLAGS(0), 0x1000_0000, None).unwrap()).unwrap();
            let class = w!("XamlExplorerHostIslandWindow");
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(plain), lpszClassName: class, ..Default::default() });
            let make = |style, title| CreateWindowExW(style, class, title, WS_POPUP | WS_VISIBLE, 0, 0, 169, 61, None, None, None, None).unwrap();
            let little = WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW;
            let (small, tabs, to) = (make(little, w!("")), make(little, w!("Task Switching")), make(WS_EX_TOOLWINDOW, w!("")));
            assert!(is_box(small) && !is_box(tabs) && !is_box(to) && !is_box(HWND::default()));
            let told = || {
                let (mut message, mut levels) = (MSG::default(), vec![]);
                while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                    if message.message == HEARD && message.hwnd == to {
                        levels.push(message.wParam.0);
                    }
                    DispatchMessageW(&message); // or it is asked to paint for ever
                }
                levels
            };
            let window = to.0 as isize;
            shown(small, window);
            assert!(told().is_empty() && IsWindowVisible(small).as_bool(), "nothing has changed");
            changed(40, window);
            assert!(told() == [40] && !IsWindowVisible(small).as_bool());
            changed(42, window);
            assert_eq!(told(), [42]);
            _ = ShowWindow(small, SW_SHOWNOACTIVATE);
            shown(small, 0);
            changed(44, 0);
            assert!(told().is_empty() && IsWindowVisible(small).as_bool(), "over a game Windows keeps its box");
            shown(tabs, window);
            assert!(told().is_empty() && IsWindowVisible(tabs).as_bool());
            shown(small, window);
            assert!(told() == [44] && !IsWindowVisible(small).as_bool());
        }).join().unwrap();
    }

    /// Turns the volume of the computer one step down and up again, the way a headset asks for it, and leaves it as it was.
    #[test]
    #[ignore = "changes the volume of the computer for a moment"]
    fn the_box_of_windows_gives_way() {
        use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
        unsafe {
            _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let to = CreateWindowExW(WS_EX_TOOLWINDOW, w!("Static"), None, WS_POPUP, 0, 0, 1, 1, None, None, None, None).unwrap();
            let (ear, mut used, mut watched): (IAudioEndpointVolumeCallback, Used, _) = (Ear.into(), None, Default::default());
            let before = hear(&ear, &mut used).unwrap();
            let exact = used.as_ref().unwrap().1.GetMasterVolumeLevelScalar().unwrap();
            VOLUME_TO.store(to.0 as isize, Relaxed);
            watch(&mut watched);
            let find = || {
                let mut last = None;
                while let Ok(window) = FindWindowExW(None, last, w!("XamlExplorerHostIslandWindow"), None) {
                    if is_box(window) && IsWindowVisible(window).as_bool() {
                        return true;
                    }
                    last = Some(window);
                }
                false
            };
            let (down, up) = (9, 10); // APPCOMMAND_VOLUME_DOWN and _UP
            for command in [down, up, down, up] {
                DefWindowProcW(to, WM_APPCOMMAND, WPARAM(to.0 as usize), LPARAM(command << 16));
                let (began, mut levels, mut seen, mut message) = (Instant::now(), vec![], 0, MSG::default());
                while began.elapsed() < Duration::from_millis(700) {
                    while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                        if message.message == HEARD {
                            levels.push((message.wParam.0, began.elapsed().as_millis()));
                        }
                    }
                    seen += find() as u32;
                    std::thread::sleep(Duration::from_millis(1));
                }
                println!("from {before}: told {levels:?} (percent, ms), the box was seen in {seen} looks");
                assert!(!levels.is_empty() && !find());
            }
            VOLUME_TO.store(0, Relaxed);
            used.as_ref().unwrap().1.SetMasterVolumeLevelScalar(exact, std::ptr::null()).unwrap();
            leave(&ear, &mut used);
            _ = UnhookWinEvent(watched.1);
        }
    }
}
