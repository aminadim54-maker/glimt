//! Taking over from the Windows taskbar: open windows, installed programs, status, window theme and the guard that restores it all.

use std::collections::HashMap;
use std::ffi::c_void;
use std::os::windows::process::CommandExt;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MonitorFromPoint, MonitorFromRect, MonitorFromWindow};
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{AudioSessionStateExpired, IAudioSessionControl2, IAudioSessionManager2, IMMDeviceEnumerator, ISimpleAudioVolume, MMDeviceEnumerator, eMultimedia, eRender};
use windows::Win32::Networking::NetworkListManager::{INetworkListManager, NetworkListManager};
use windows::Win32::Storage::EnhancedStorage::{PKEY_Link_Arguments, PKEY_Link_TargetParsingPath};
use windows::Win32::System::Com::*;
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::Memory::{GlobalLock, GlobalUnlock};
use windows::Win32::System::Registry::{HKEY, HKEY_CURRENT_USER, KEY_READ, RegCloseKey, RegEnumValueW, RegOpenKeyExW};
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, HSTRING, Interface, PCWSTR, PWSTR, Result, w};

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
    windows.into_iter().filter_map(|window| Some((window, sys::process_path(window)?))).collect()
}

fn is_app_window(window: HWND) -> bool {
    unsafe {
        let style = WINDOW_EX_STYLE(GetWindowLongW(window, GWL_EXSTYLE) as u32);
        let owned = GetWindow(window, GW_OWNER).is_ok_and(|owner| !owner.is_invalid());
        let mut cloaked = 0u32; // suspended Store apps and windows on other desktops
        _ = DwmGetWindowAttribute(window, DWMWA_CLOAKED, &mut cloaked as *mut _ as *mut c_void, 4);
        IsWindowVisible(window).as_bool()
            && GetWindowTextLengthW(window) > 0
            && cloaked == 0
            && (style.contains(WS_EX_APPWINDOW) || !owned && !style.contains(WS_EX_TOOLWINDOW) && !style.contains(WS_EX_NOACTIVATE))
    }
}

pub fn show_window(window: HWND) {
    unsafe {
        if IsIconic(window).as_bool() {
            _ = ShowWindowAsync(window, SW_RESTORE);
        }
        _ = SetForegroundWindow(window);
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

/// Lets a window grow out of its icon in the dock, or shrink back into it. Windows does not know where that icon is.
pub fn fly(window: HWND, icon: RECT, out: bool) {
    let window = window.0 as isize;
    std::thread::spawn(move || {
        let window = HWND(window as _);
        let calm = |on: bool| _ = unsafe { DwmSetWindowAttribute(window, DWMWA_TRANSITIONS_FORCEDISABLED, &BOOL::from(on) as *const _ as *const c_void, 4) };
        calm(true);
        let change = || if out { show_window(window) } else { minimise(window) };
        if fly_picture(window, icon, out, change).is_err() {
            change();
        }
        std::thread::sleep(std::time::Duration::from_millis(150));
        calm(false);
    });
}

/// Moves a living picture of the window, and does `change` with the window itself where nobody sees it.
fn fly_picture(window: HWND, icon: RECT, out: bool, change: impl Fn()) -> Result<()> {
    unsafe {
        let corner = (GetSystemMetrics(SM_XVIRTUALSCREEN), GetSystemMetrics(SM_YVIRTUALSCREEN));
        let mut large = RECT::default();
        if out {
            let mut place = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
            GetWindowPlacement(window, &mut place)?;
            let mut screen = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            GetMonitorInfoW(MonitorFromRect(&place.rcNormalPosition, MONITOR_DEFAULTTONEAREST), &mut screen).ok()?;
            large = if place.flags.contains(WPF_RESTORETOMAXIMIZED) { screen.rcWork } else { place.rcNormalPosition };
        } else {
            GetWindowRect(window, &mut large)?;
        }
        let style = WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT | WS_EX_LAYERED | WS_EX_NOREDIRECTIONBITMAP;
        let stage = CreateWindowExW(style, w!("Static"), None, WS_POPUP, corner.0, corner.1, GetSystemMetrics(SM_CXVIRTUALSCREEN), GetSystemMetrics(SM_CYVIRTUALSCREEN), None, None, None, None)?;
        _ = SetLayeredWindowAttributes(stage, COLORREF(0), 255, LWA_ALPHA);
        let Ok(picture) = DwmRegisterThumbnail(stage, window) else {
            _ = DestroyWindow(stage);
            return Err(windows::Win32::Foundation::E_FAIL.into());
        };
        let show = |size: f32| {
            // The sides go first, so it looks poured out of the icon.
            let between = |small: i32, large: i32, part: f32| (small as f32 + (large - small) as f32 * part) as i32;
            let sides = size.powf(1.5);
            let place = RECT { left: between(icon.left, large.left, sides) - corner.0, top: between(icon.top, large.top, size) - corner.1, right: between(icon.right, large.right, sides) - corner.0, bottom: between(icon.bottom, large.bottom, size) - corner.1 };
            let look = DWM_THUMBNAIL_PROPERTIES { dwFlags: DWM_TNP_RECTDESTINATION | DWM_TNP_OPACITY | DWM_TNP_VISIBLE, rcDestination: place, opacity: ((size * 4.0).min(1.0) * 255.0) as u8, fVisible: true.into(), ..Default::default() };
            _ = DwmUpdateThumbnailProperties(picture, &look);
            _ = DwmFlush(); // waits for the screen
        };
        show(if out { 0.0 } else { 1.0 });
        _ = ShowWindow(stage, SW_SHOWNOACTIVATE);
        if !out {
            _ = DwmFlush();
            change();
        }
        let since = std::time::Instant::now();
        loop {
            let t = (since.elapsed().as_secs_f32() / 0.28).min(1.0);
            show(if out { 1.0 - (1.0 - t).powi(3) } else { (1.0 - t).powi(2) });
            if t == 1.0 {
                break;
            }
        }
        if out {
            change();
            (0..5).for_each(|_| _ = DwmFlush()); // the window is there when its picture goes
        }
        _ = DwmUnregisterThumbnail(picture);
        _ = DestroyWindow(stage);
    }
    Ok(())
}

pub fn close(window: HWND) {
    _ = unsafe { PostMessageW(Some(window), WM_CLOSE, WPARAM(0), LPARAM(0)) }; // the program may still ask about unsaved work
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
        std::thread::sleep(std::time::Duration::from_millis(2500));
        let all = processes(true);
        let still = windows.iter().any(|w| unsafe { IsWindow(Some(HWND(*w as _))).as_bool() && IsWindowVisible(HWND(*w as _)).as_bool() });
        // A program that asked about unsaved work is left alone.
        if still {
            return;
        }
        let tops: std::collections::BTreeSet<u32> = ids.iter().map(|id| top(&all, *id)).collect();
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

/// When Windows last saw each program start and how many times it has been in front, by its address in the Start menu.
pub fn usage() -> HashMap<String, (u64, u32)> {
    const PROGRAMS: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\UserAssist\{CEBFF5CD-ACE2-4F4F-9178-9926F41749EA}\Count");
    let mut found = HashMap::new();
    unsafe {
        let mut key = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, PROGRAMS, None, KEY_READ, &mut key).is_err() {
            return found;
        }
        for i in 0.. {
            let (mut name, mut data) = ([0u16; 1024], [0u8; 128]);
            let (mut length, mut size) = (name.len() as u32, data.len() as u32);
            let result = RegEnumValueW(key, i, Some(PWSTR(name.as_mut_ptr())), &mut length, None, None, Some(data.as_mut_ptr()), Some(&mut size));
            if result != ERROR_SUCCESS && result != ERROR_MORE_DATA {
                break;
            }
            if result == ERROR_SUCCESS && size >= 68 {
                // Windows writes the names with every letter moved thirteen steps.
                let name: String = String::from_utf16_lossy(&name[..length as usize]).chars().map(|c| if c.is_ascii_alphabetic() { let first = if c.is_ascii_uppercase() { b'A' } else { b'a' }; ((c as u8 - first + 13) % 26 + first) as char } else { c }).collect();
                let (times, time) = (u32::from_le_bytes(data[8..12].try_into().unwrap()), u64::from_le_bytes(data[60..68].try_into().unwrap()));
                found.insert(name.to_lowercase(), (time / 10_000_000, times));
            }
        }
        _ = RegCloseKey(key);
    }
    found
}

/// Name and address of everything in the Start menu, Store apps included.
pub fn all_programs() -> Result<Vec<(String, String)>> {
    unsafe {
        let folder: IShellItem = SHCreateItemFromParsingName(w!("shell:AppsFolder"), None::<&IBindCtx>)?;
        let items: IEnumShellItems = folder.BindToHandler(None::<&IBindCtx>, &BHID_EnumItems)?;
        let mut programs = vec![];
        loop {
            let mut next = [None];
            _ = items.Next(&mut next, None);
            let [Some(item)] = next else { return Ok(programs) };
            if let (Ok(name), Ok(id)) = (item.GetDisplayName(SIGDN_NORMALDISPLAY), item.GetDisplayName(SIGDN_PARENTRELATIVEPARSING)) {
                programs.push((owned(name), format!(r"shell:AppsFolder\{}", owned(id))));
            }
        }
    }
}

pub fn clipboard_text() -> Option<String> {
    const UNICODE_TEXT: u32 = 13;
    unsafe {
        OpenClipboard(None).ok()?;
        let text = GetClipboardData(UNICODE_TEXT).ok().and_then(|data| {
            let memory = HGLOBAL(data.0);
            let start = GlobalLock(memory) as *const u16;
            let text = (!start.is_null()).then(|| windows::core::PCWSTR(start).to_string().ok()).flatten();
            _ = GlobalUnlock(memory);
            text
        });
        _ = CloseClipboard();
        text
    }
}

// ---------- status ----------

#[derive(Clone, Copy, PartialEq, Default)]
pub struct Status {
    /// Percent, 0 when muted, None without a sound device.
    pub volume: Option<u8>,
    pub online: bool,
    /// Percent and whether it is charging. None on a desktop computer.
    pub battery: Option<(u8, bool)>,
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

/// Only hides the window. No Windows setting is changed, so a restart always brings the taskbar back.
pub fn show_taskbar(show: bool) {
    if cfg!(test) {
        return; // a test must never change the real taskbar, icons or work area
    }
    unsafe {
        if let Some(taskbar) = taskbar()
            && IsWindowVisible(taskbar).as_bool() != show
        {
            _ = ShowWindowAsync(taskbar, if show { SW_SHOWNOACTIVATE } else { SW_HIDE });
        }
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
        // Windows that are maximised already keep their old size otherwise.
        for (window, _) in app_windows() {
            _ = PostMessageW(Some(window), WM_SETTINGCHANGE, WPARAM(SPI_SETWORKAREA.0 as usize), LPARAM(0));
            let mut r = RECT::default();
            if IsZoomed(window).as_bool() && GetWindowRect(window, &mut r).is_ok() && on_main_screen(window) {
                // The frame lies outside, and the window may already have moved by itself.
                let frame = [before.left, area.left].map(|left| left - r.left).into_iter().find(|f| (0..=32).contains(f)).unwrap_or(0);
                let (width, height) = (area.right - area.left + 2 * frame, area.bottom - area.top + 2 * frame);
                _ = SetWindowPos(window, None, area.left - frame, area.top - frame, width, height, SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS);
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

/// Colours the frame and title bar of another program's window. None gives it back its own look.
// shortcut: programs that draw their own title bar (browsers, Discord) only get the frame, more would need code injected into them
pub fn theme(window: HWND, frame: Option<Rgb>) {
    const OWN_LOOK: u32 = 0xFFFF_FFFF;
    let number = |[r, g, b]: Rgb| (r * 255.0) as u32 | ((g * 255.0) as u32) << 8 | ((b * 255.0) as u32) << 16;
    let (border, caption, text) = match frame {
        Some(color) => (number(color), number([0.075, 0.085, 0.11]), number([0.95, 0.95, 0.97])),
        None => (OWN_LOOK, OWN_LOOK, OWN_LOOK),
    };
    for (what, color) in [(DWMWA_BORDER_COLOR, border), (DWMWA_CAPTION_COLOR, caption), (DWMWA_TEXT_COLOR, text)] {
        _ = unsafe { DwmSetWindowAttribute(window, what, &color as *const _ as *const c_void, 4) };
    }
}

// ---------- the guard ----------

pub fn restore_windows() {
    show_taskbar(true);
    fill_screen(None);
    move_desktop_icons((0, 0));
    show_desktop_icons(true);
    for (window, _) in app_windows() {
        theme(window, None);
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

pub fn guard(process: u32) {
    let _seen = unsafe { CreateEventW(None, true, false, &guard_name(process)) }; // shows Glimt that it is watched, gone with this process
    unsafe {
        if let Ok(handle) = OpenProcess(PROCESS_SYNCHRONIZE, false, process) {
            WaitForSingleObject(handle, INFINITE);
        }
    }
    restore_windows();
    // Explorer can miss the first call while the live wallpaper leaves the same window.
    std::thread::sleep(std::time::Duration::from_millis(700));
    show_desktop_icons(true);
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
        if alone(&LATEST, key, matches!(wparam.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN)) && OWN_START.load(Ordering::Relaxed) {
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

#[cfg(test)]
mod tests {
    use super::*;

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

    /// The groups that the programs on this computer get in Start.
    #[test]
    #[ignore]
    fn real_programs_get_groups() {
        _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let mut all: Vec<(usize, String)> = all_programs().unwrap().into_iter().map(|(name, target)| (crate::logic::group_of(&name, &target), name)).collect();
        all.sort();
        for group in 1..crate::logic::GROUPS.len() {
            let names: Vec<&str> = all.iter().filter(|p| p.0 == group).map(|p| p.1.as_str()).collect();
            println!("{} ({}): {}", crate::logic::GROUPS[group], names.len(), names.join(", "));
        }
        let store: Vec<String> = all_programs().unwrap().into_iter().map(|p| p.1).filter(|t| t.starts_with("shell:")).collect();
        for target in store.iter().filter(|t| t.matches('\\').count() > 1) {
            println!("{target}: {:?}", crate::trust::check(target));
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

    /// With a window of the test's own.
    #[test]
    fn a_window_lands_exactly_in_its_place() {
        unsafe {
            let window = CreateWindowExW(WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW, w!("STATIC"), w!("Glimt testar"), WS_OVERLAPPEDWINDOW, 50, 50, 300, 200, None, None, None, None).unwrap();
            _ = ShowWindow(window, SW_SHOWNOACTIVATE);
            assert!(!can_share(window), "never Glimt's own windows");
            assert!(place(window, [120, 140, 520, 460]));
            std::thread::sleep(std::time::Duration::from_millis(60));
            let mut seen = RECT::default();
            DwmGetWindowAttribute(window, DWMWA_EXTENDED_FRAME_BOUNDS, &mut seen as *mut _ as *mut c_void, size_of::<RECT>() as u32).unwrap();
            assert_eq!((seen.left, seen.top, seen.right, seen.bottom), (120, 140, 520, 460));
            DestroyWindow(window).unwrap();
        }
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
