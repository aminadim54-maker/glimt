//! Everything Glimt asks Windows for, apart from drawing.

use std::ffi::c_void;
use std::path::{Path, PathBuf};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Storage::EnhancedStorage::PKEY_FileDescription;
use windows::Win32::System::Com::{CoTaskMemFree, IBindCtx};
use windows::Win32::System::SystemInformation::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, HSTRING, PWSTR, Result, w};

use crate::draw::Picture;

pub fn now() -> SYSTEMTIME {
    unsafe { GetLocalTime() }
}

// ---------- load ----------

#[derive(Default)]
pub struct Cpu {
    idle: u64,
    total: u64,
}

impl Cpu {
    /// Load in percent since the previous call.
    pub fn read(&mut self) -> f32 {
        let (mut idle, mut kernel, mut user) = (FILETIME::default(), FILETIME::default(), FILETIME::default());
        if unsafe { GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)) }.is_err() {
            return 0.0;
        }
        let number = |t: FILETIME| (t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64;
        let (idle, total) = (number(idle), number(kernel) + number(user)); // kernel time already includes idle time
        let (idle_delta, total_delta) = (idle.saturating_sub(self.idle), total.saturating_sub(self.total));
        (self.idle, self.total) = (idle, total);
        if total_delta == 0 { 0.0 } else { (100.0 - 100.0 * idle_delta as f32 / total_delta as f32).clamp(0.0, 100.0) }
    }
}

pub fn ram() -> f32 {
    let mut status = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    _ = unsafe { GlobalMemoryStatusEx(&mut status) };
    status.dwMemoryLoad as f32
}

// ---------- programs ----------

/// Store apps live inside a window of ApplicationFrameHost, so for those the program of the inner window is used.
pub fn process_path(window: HWND) -> Option<String> {
    unsafe extern "system" fn visit(inner: HWND, data: LPARAM) -> BOOL {
        let found = unsafe { &mut *(data.0 as *mut Option<String>) };
        *found = path_of(inner).filter(|p| !p.ends_with("ApplicationFrameHost.exe"));
        found.is_none().into()
    }
    let path = path_of(window)?;
    let mut inner: Option<String> = None;
    if path.ends_with("ApplicationFrameHost.exe") {
        _ = unsafe { EnumChildWindows(Some(window), Some(visit), LPARAM(&mut inner as *mut _ as isize)) };
    }
    Some(inner.unwrap_or(path))
}

fn path_of(window: HWND) -> Option<String> {
    let mut id = 0;
    unsafe { GetWindowThreadProcessId(window, Some(&mut id)) };
    if id == 0 || id == unsafe { GetCurrentProcessId() } { None } else { path_of_process(id) }
}

pub fn path_of_process(id: u32) -> Option<String> {
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, id).ok()?;
        let mut buffer = [0u16; 1024];
        let mut length = buffer.len() as u32;
        let found = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(buffer.as_mut_ptr()), &mut length);
        _ = CloseHandle(process);
        found.ok()?;
        Some(String::from_utf16_lossy(&buffer[..length as usize]))
    }
}

/// Path of the program in front, or None if nobody has touched the computer for three minutes.
pub fn program_in_use() -> Option<String> {
    unsafe {
        let mut input = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
        if GetLastInputInfo(&mut input).as_bool() && GetTickCount().wrapping_sub(input.dwTime) > 180_000 {
            return None;
        }
        process_path(GetForegroundWindow())
    }
}

/// Brings the frontmost window of the program forward. False if it has no window open.
pub fn bring_to_front(path: &str) -> bool {
    let window = crate::shell::app_windows().into_iter().find(|(_, program)| program.eq_ignore_ascii_case(path));
    if let Some((window, _)) = window {
        crate::shell::show_window(window);
    }
    window.is_some()
}

pub fn launch(path: &str) {
    unsafe {
        let result = ShellExecuteW(None, w!("open"), &HSTRING::from(path), None, None, SW_SHOWNORMAL);
        if result.0 as isize <= 32 && GetLastError() != ERROR_CANCELLED {
            let text = format!("Kunde inte öppna {}.", display_name(path));
            MessageBoxW(None, &HSTRING::from(text), w!("Glimt"), MB_ICONWARNING);
        }
    }
}

/// "Google Chrome" rather than "chrome.exe" when the file says so.
pub fn display_name(path: &str) -> String {
    let described = unsafe {
        SHCreateItemFromParsingName::<_, _, IShellItem2>(&HSTRING::from(path), None::<&IBindCtx>).and_then(|item| item.GetString(&PKEY_FileDescription)).ok().map(|text| {
            let name = text.to_string().unwrap_or_default();
            CoTaskMemFree(Some(text.0 as *const c_void));
            name
        })
    };
    described.filter(|name| !name.trim().is_empty()).unwrap_or_else(|| Path::new(path).file_stem().unwrap_or_default().to_string_lossy().into_owned())
}

// shortcut: Store apps have no .lnk file here, read the shell's AppsFolder if they are wanted
pub fn pinned_apps() -> Vec<String> {
    let folder = PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join(r"Microsoft\Internet Explorer\Quick Launch\User Pinned\TaskBar");
    let mut pins: Vec<String> = std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|e| e.eq_ignore_ascii_case("lnk")))
        .map(|path| path.to_string_lossy().into_owned())
        .collect();
    if pins.is_empty() {
        pins.push(r"C:\Windows\explorer.exe".into());
    }
    pins
}

/// Premultiplied BGRA pixels of an icon. Some icons come in another size than the one asked for.
pub fn icon(path: &str, size: i32) -> Result<Picture> {
    unsafe {
        let item: IShellItemImageFactory = SHCreateItemFromParsingName(&HSTRING::from(path), None::<&IBindCtx>)?;
        let bitmap = item.GetImage(SIZE { cx: size, cy: size }, SIIGBF_ICONONLY)?;
        let mut about = BITMAP::default();
        GetObjectW(bitmap.into(), size_of::<BITMAP>() as i32, Some(&mut about as *mut _ as *mut c_void));
        let (width, height) = (about.bmWidth, about.bmHeight.abs());
        let mut pixels = vec![0u8; (width * height * 4) as usize];
        let mut info = top_down_bitmap(width, height);
        let screen = GetDC(None);
        let lines = GetDIBits(screen, bitmap, 0, height as u32, Some(pixels.as_mut_ptr() as *mut c_void), &mut info, DIB_RGB_COLORS);
        ReleaseDC(None, screen);
        _ = DeleteObject(bitmap.into());
        if lines == 0 || lines != height {
            return Err(E_FAIL.into());
        }
        if pixels.chunks(4).all(|p| p[3] == 0) {
            pixels.chunks_mut(4).for_each(|p| p[3] = 255); // an old icon without transparency
        }
        pixels.chunks_mut(4).for_each(|p| (0..3).for_each(|i| p[i] = p[i].min(p[3])));
        if pixels.chunks(4).all(|p| p[..3].iter().all(|c| *c < 48)) {
            pixels.chunks_mut(4).for_each(|p| (0..3).for_each(|i| p[i] = p[3] - p[i])); // a black symbol would not show on dark glass
        }
        Ok(Picture { width: width as u32, height: height as u32, pixels })
    }
}

/// A small copy of a part of the screen, upside down like a reflection.
pub fn reflection(area: RECT, width: i32, height: i32) -> Option<Picture> {
    unsafe {
        let screen = GetDC(None);
        let dc = CreateCompatibleDC(Some(screen));
        let bitmap = CreateCompatibleBitmap(screen, width, height);
        let old = SelectObject(dc, bitmap.into());
        SetStretchBltMode(dc, HALFTONE);
        let mut pixels = vec![0u8; (width * height * 4) as usize];
        let mut done = StretchBlt(dc, 0, 0, width, height, Some(screen), area.left, area.top, area.right - area.left, area.bottom - area.top, SRCCOPY).as_bool();
        SelectObject(dc, old);
        done &= GetDIBits(dc, bitmap, 0, height as u32, Some(pixels.as_mut_ptr() as *mut c_void), &mut top_down_bitmap(width, height), DIB_RGB_COLORS) == height;
        _ = (DeleteObject(bitmap.into()), DeleteDC(dc), ReleaseDC(None, screen));
        let mut pixels: Vec<u8> = pixels.rchunks(width as usize * 4).flatten().copied().collect();
        pixels.chunks_mut(4).for_each(|p| p[3] = 255);
        done.then_some(Picture { width: width as u32, height: height as u32, pixels })
    }
}

pub fn top_down_bitmap(width: i32, height: i32) -> BITMAPINFO {
    BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: -height,
            biPlanes: 1,
            biBitCount: 32,
            ..Default::default()
        },
        ..Default::default()
    }
}

// ---------- settings ----------

pub fn wallpaper_path() -> String {
    let mut buffer = [0u16; 1024];
    _ = unsafe { SystemParametersInfoW(SPI_GETDESKWALLPAPER, buffer.len() as u32, Some(buffer.as_mut_ptr() as *mut c_void), Default::default()) };
    String::from_utf16_lossy(&buffer).trim_end_matches('\0').to_string()
}

pub fn work_area() -> RECT {
    let mut area = RECT::default();
    _ = unsafe { SystemParametersInfoW(SPI_GETWORKAREA, 0, Some(&mut area as *mut _ as *mut c_void), Default::default()) };
    area
}

pub fn animations_on() -> bool {
    let mut on = BOOL(1);
    _ = unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some(&mut on as *mut _ as *mut c_void), Default::default()) };
    on.as_bool()
}

/// Films in full screen should not have a clock on top, games may.
pub fn is_video_program(path: &str) -> bool {
    let name = path.rsplit('\\').next().unwrap_or_default().to_lowercase();
    matches!(name.as_str(), "chrome.exe" | "msedge.exe" | "firefox.exe" | "opera.exe" | "brave.exe" | "vivaldi.exe" | "arc.exe" | "vlc.exe" | "mpc-hc64.exe" | "mpv.exe" | "netflix.exe" | "spotify.exe" | "microsoft.media.player.exe" | "video.ui.exe" | "powerpnt.exe")
}

/// True when a borderless window, such as a game or a film, covers the whole main screen.
/// Windows' own SHQueryUserNotificationState also says yes to some windows that are only maximised.
pub fn full_screen_app_running() -> bool {
    unsafe {
        let window = GetForegroundWindow();
        let mut name = [0u16; 32];
        let length = GetClassNameW(window, &mut name) as usize;
        let desktop = matches!(String::from_utf16_lossy(&name[..length]).as_str(), "Progman" | "WorkerW" | "Glimt");
        let style = GetWindowLongW(window, GWL_STYLE) as u32;
        // Some programs draw their own title bar. Maximised, they fill the screen as well, but they can still be resized.
        let framed = style & WS_CAPTION.0 == WS_CAPTION.0 || style & WS_THICKFRAME.0 != 0 && IsZoomed(window).as_bool();
        let mut r = RECT::default();
        !desktop && !framed && GetWindowRect(window, &mut r).is_ok()
            && r.left <= 0 && r.top <= 0 && r.right >= GetSystemMetrics(SM_CXSCREEN) && r.bottom >= GetSystemMetrics(SM_CYSCREEN)
    }
}

pub fn press_key(key: VIRTUAL_KEY) {
    unsafe {
        keybd_event(key.0 as u8, 0, KEYBD_EVENT_FLAGS(0), 0);
        keybd_event(key.0 as u8, 0, KEYEVENTF_KEYUP, 0);
    }
}
