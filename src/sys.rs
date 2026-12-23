//! Everything Glimt asks Windows for, apart from drawing.

use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use windows::Win32::System::Power::{ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED, SetThreadExecutionState};
use windows::Win32::System::Performance::*;
use windows::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Storage::EnhancedStorage::PKEY_FileDescription;
use windows::Win32::Storage::FileSystem::{GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDrives};
use windows::Win32::System::Com::{CoTaskMemFree, IBindCtx};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Memory::{QUOTA_LIMITS_HARDWS_MAX_DISABLE, QUOTA_LIMITS_HARDWS_MIN_DISABLE, SetProcessWorkingSetSizeEx, VirtualLock};
use windows::Win32::System::SystemInformation::*;
use windows::Win32::System::Threading::*;
use windows::Win32::System::Time::*;
use windows::Win32::System::WindowsProgramming::{DRIVE_FIXED, DRIVE_REMOTE};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, HRESULT, HSTRING, PCWSTR, PWSTR, Result, w};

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

/// How busy the graphics card is with 3D, the same number as in Task Manager. Windows only counts while this lives.
pub struct Graphics(PDH_HQUERY, PDH_HCOUNTER);

impl Graphics {
    pub fn new() -> Option<Self> {
        let (mut query, mut counter) = Default::default();
        unsafe {
            if PdhOpenQueryW(None, 0, &mut query) != 0 {
                return None;
            }
            let added = PdhAddEnglishCounterW(query, w!(r"\GPU Engine(*engtype_3D)\Utilization Percentage"), 0, &mut counter) == 0;
            let graphics = Graphics(query, counter);
            PdhCollectQueryData(query); // a share of time needs two readings
            added.then_some(graphics)
        }
    }

    pub fn read(&self) -> f32 {
        unsafe {
            PdhCollectQueryData(self.0);
            let (mut bytes, mut count) = (0, 0);
            PdhGetFormattedCounterArrayW(self.1, PDH_FMT_DOUBLE, &mut bytes, &mut count, None);
            // Whole items, because the buffer has to lie right for them. The texts come after them.
            let mut items = vec![PDH_FMT_COUNTERVALUE_ITEM_W::default(); (bytes as usize).div_ceil(size_of::<PDH_FMT_COUNTERVALUE_ITEM_W>())];
            if items.is_empty() || PdhGetFormattedCounterArrayW(self.1, PDH_FMT_DOUBLE, &mut bytes, &mut count, Some(items.as_mut_ptr())) != 0 {
                return 0.0;
            }
            // One item for each program. SAFETY: they were all asked for as doubles.
            items[..count as usize].iter().map(|i| i.FmtValue.Anonymous.doubleValue as f32).sum::<f32>().clamp(0.0, 100.0)
        }
    }
}

impl Drop for Graphics {
    fn drop(&mut self) {
        unsafe { PdhCloseQuery(self.0) };
    }
}

/// The cities that the world clock can show, with the name of their time in Windows.
pub const CITIES: [(&str, &str); 16] = [("Los Angeles", "Pacific Standard Time"), ("New York", "Eastern Standard Time"), ("London", "GMT Standard Time"), ("Tokyo", "Tokyo Standard Time"), ("Stockholm", "W. Europe Standard Time"), ("Paris", "Romance Standard Time"), ("Chicago", "Central Standard Time"), ("São Paulo", "E. South America Standard Time"), ("Istanbul", "Turkey Standard Time"), ("Dubai", "Arabian Standard Time"), ("Mumbai", "India Standard Time"), ("Bangkok", "SE Asia Standard Time"), ("Seoul", "Korea Standard Time"), ("Sydney", "AUS Eastern Standard Time"), ("Honolulu", "Hawaiian Standard Time"), ("Johannesburg", "South Africa Standard Time")];

/// What the clock says in four places of `CITIES`.
pub fn world(cities: [usize; 4]) -> [(&'static str, SYSTEMTIME); 4] {
    static ZONES: OnceLock<Vec<Option<DYNAMIC_TIME_ZONE_INFORMATION>>> = OnceLock::new();
    let zones = ZONES.get_or_init(|| {
        let mut zone = DYNAMIC_TIME_ZONE_INFORMATION::default();
        let all: Vec<_> = (0..1000).map_while(|i| (unsafe { EnumDynamicTimeZoneInformation(i, &mut zone) } == 0).then_some(zone)).collect();
        CITIES.iter().map(|(_, name)| all.iter().find(|z| String::from_utf16_lossy(&z.TimeZoneKeyName).split('\0').next() == Some(name)).copied()).collect() // after the name there can be a piece of a longer one
    });
    let now = unsafe { GetSystemTime() };
    cities.map(|city| {
        let city = city % CITIES.len();
        let mut there = now;
        _ = zones[city].map(|zone| unsafe { SystemTimeToTzSpecificLocalTimeEx(Some(&zone), &now, &mut there) });
        (CITIES[city].0, there)
    })
}

/// Letter of every disk inside the computer, how full it is from 0 to 1, and how many bytes are free.
pub fn disks() -> Vec<(char, f32, u64)> {
    let letters = unsafe { GetLogicalDrives() };
    (0..26u8).filter(|i| letters >> i & 1 == 1).filter_map(|i| {
        let (letter, mut all, mut free) = ((b'A' + i) as char, 0, 0);
        let root = HSTRING::from(format!("{letter}:\\"));
        unsafe { GetDriveTypeW(&root) == DRIVE_FIXED }.then_some(())?;
        unsafe { GetDiskFreeSpaceExW(&root, None, Some(&mut all), Some(&mut free)) }.ok()?;
        (all > 0).then(|| (letter, 1.0 - free as f32 / all as f32, free))
    }).collect()
}

/// What this thread has used of the processor in units of 100 nanoseconds, and how many pages of memory Glimt has had to fetch.
pub fn used() -> (u64, u32) {
    let number = |t: FILETIME| (t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64;
    let (mut a, mut b, mut kernel, mut user) = Default::default();
    let mut memory = PROCESS_MEMORY_COUNTERS::default();
    unsafe {
        _ = GetThreadTimes(GetCurrentThread(), &mut a, &mut b, &mut kernel, &mut user);
        _ = K32GetProcessMemoryInfo(GetCurrentProcess(), &mut memory, size_of::<PROCESS_MEMORY_COUNTERS>() as u32);
    }
    (number(kernel) + number(user), memory.PageFaultCount)
}

/// Where Glimt's own code lies in memory, and its size: about 2 MB.
fn own_code() -> Option<(*const c_void, usize)> {
    let base = unsafe { GetModuleHandleW(None) }.ok()?.0 as *const u8;
    // SAFETY: Windows has put the header of the program that runs there, whole, and it says where the rest is.
    let number = |at: usize| unsafe { (base.add(at) as *const u32).read_unaligned() } as usize;
    let header = number(0x3c);
    let (size, start) = (number(header + 28), number(header + 44)); // SizeOfCode and BaseOfCode
    Some((unsafe { base.add(start) } as _, size))
}

/// Keeps Glimt's own code in memory. When memory is short Windows clears what has not been used for a minute or two, and then a press
/// had to wait up to 0.7 s for a few kilobytes from a disk that other programs kept busy.
pub fn keep_code() -> bool {
    let Some((code, size)) = own_code() else { return false };
    let least = size + (4 << 20); // no more can be locked than Glimt has been promised
    unsafe {
        SetProcessWorkingSetSizeEx(GetCurrentProcess(), least, 4 * least, QUOTA_LIMITS_HARDWS_MIN_DISABLE | QUOTA_LIMITS_HARDWS_MAX_DISABLE).is_ok() && VirtualLock(code, size).is_ok()
    }
}

pub fn ram() -> f32 {
    let mut status = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    _ = unsafe { GlobalMemoryStatusEx(&mut status) };
    status.dwMemoryLoad as f32
}

/// Bytes of memory that are used, and all there are.
pub fn memory() -> (u64, u64) {
    let mut status = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    _ = unsafe { GlobalMemoryStatusEx(&mut status) };
    (status.ullTotalPhys - status.ullAvailPhys, status.ullTotalPhys)
}

/// Seconds since the computer started. After "Shut down" with Fast Startup on, Windows goes on counting, as Task Manager does.
pub fn up() -> u64 {
    unsafe { GetTickCount64() / 1000 }
}

/// Written to the side first, so a crash never leaves a half-written file behind. It lies on the disk before it gets its name,
/// or a power cut could leave an empty one.
pub fn write_whole(file: &std::path::Path, text: &str) -> std::io::Result<()> {
    let temporary = file.with_extension("tmp");
    let write = |mut new: std::fs::File| std::io::Write::write_all(&mut new, text.as_bytes()).and_then(|_| if cfg!(test) { Ok(()) } else { new.sync_all() });
    std::fs::File::create(&temporary).and_then(write).and_then(|_| std::fs::rename(&temporary, file))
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
        if let Some(path) = &inner {
            let mut known = STORE_APPS.lock().unwrap();
            if !known.contains_key(path) && let Some(name) = store_name(window) {
                known.insert(path.clone(), name);
            }
        } else {
            inner = store_name(window); // asleep, with nothing inside
        }
    }
    Some(inner.unwrap_or(path))
}

/// What Windows calls the Store apps that have been seen, by their files. Their icons are only found by those names.
static STORE_APPS: std::sync::Mutex<std::collections::BTreeMap<String, String>> = std::sync::Mutex::new(std::collections::BTreeMap::new());

fn store_name(window: HWND) -> Option<String> {
    use windows::Win32::Storage::EnhancedStorage::PKEY_AppUserModel_ID;
    use windows::Win32::UI::Shell::PropertiesSystem::*;
    unsafe {
        let about: IPropertyStore = SHGetPropertyStoreForWindow(window).ok()?;
        let name = about.GetValue(&PKEY_AppUserModel_ID).ok()?.to_string();
        name.contains('!').then(|| format!(r"shell:AppsFolder\{name}"))
    }
}

fn path_of(window: HWND) -> Option<String> {
    let mut id = 0;
    unsafe { GetWindowThreadProcessId(window, Some(&mut id)) };
    if id == 0 || id == unsafe { GetCurrentProcessId() } {
        return None;
    }
    // Asked about every open window each second, and the same window never changes program.
    static KNOWN: std::sync::Mutex<Vec<((isize, u32), String)>> = std::sync::Mutex::new(vec![]);
    let key = (window.0 as isize, id);
    let known = KNOWN.lock().unwrap().iter().find(|k| k.0 == key).map(|k| k.1.clone());
    known.or_else(|| {
        let path = path_of_process(id)?;
        let mut known = KNOWN.lock().unwrap();
        if known.len() > 200 {
            known.drain(..100); // the oldest
        }
        known.push((key, path.clone()));
        Some(path)
    })
}

/// Start, search, the quick settings and the notices of Windows itself.
pub fn is_shell_panel(window: HWND) -> bool {
    path_of(window).is_some_and(|path| {
        let name = path.rsplit('\\').next().unwrap_or_default().to_ascii_lowercase();
        matches!(name.as_str(), "shellhost.exe" | "shellexperiencehost.exe" | "startmenuexperiencehost.exe" | "searchhost.exe" | "searchapp.exe")
    })
}

/// The keyboard languages added in Windows: the layout, its name in its own language with the keys it has, and a short code such as SV.
pub fn keyboard_layouts() -> Vec<(isize, String, String)> {
    use windows::Win32::Globalization::*;
    // What Windows knows of a language, such as its name in its own words.
    let read = |id: u32, kind: u32| -> Option<String> {
        let mut locale = [0u16; 85];
        (unsafe { LCIDToLocaleName(id, Some(&mut locale), 0) } > 0).then_some(())?;
        let mut text = [0u16; 128];
        let length = unsafe { GetLocaleInfoEx(PCWSTR(locale.as_ptr()), kind, Some(&mut text)) } as usize;
        let text = String::from_utf16_lossy(&text[..length.max(1) - 1]);
        let mut letters = text.chars();
        letters.next().map(|first| first.to_uppercase().chain(letters).collect())
    };
    let mut list = [HKL::default(); 16];
    let count = unsafe { GetKeyboardLayoutList(Some(&mut list)) }.clamp(0, 16) as usize;
    let found: Vec<(isize, String, String, String, String)> = list[..count].iter().filter_map(|layout| {
        let (language, keys) = (layout.0 as usize as u32 & 0xFFFF, layout.0 as usize as u32 >> 16 & 0xFFFF);
        let mut name = read(language, LOCALE_SNATIVEDISPLAYNAME)?;
        // The keys can be of another language than the words, such as English on a Swedish keyboard.
        // shortcut: special layouts (F000 and up) such as Dvorak are not named, look them up in the registry if someone has one.
        let other = keys != language && keys & 0xF000 != 0xF000;
        if other && let Some(keys) = read(keys, LOCALE_SNATIVELANGUAGENAME) {
            name = format!("{name} · {keys}");
        }
        let key_code = other.then(|| read(keys, LOCALE_SISO639LANGNAME)).flatten().unwrap_or_default().to_uppercase();
        Some((layout.0 as isize, name, read(language, LOCALE_SISO639LANGNAME)?.to_uppercase(), read(language, LOCALE_SISO3166CTRYNAME).unwrap_or_default(), key_code))
    }).collect();
    // Two of the same language are told apart by their country, such as EN-US and EN-GB, and then by their keys, such as EN-SV for English on Swedish keys.
    found.iter().map(|(layout, name, code, country, keys)| {
        let twins = found.iter().filter(|other| &other.2 == code).count() > 1 && !country.is_empty();
        let same_place = found.iter().filter(|other| &other.2 == code && &other.3 == country).count() > 1;
        let short = if same_place && !keys.is_empty() { format!("{code}-{keys}") } else if twins { format!("{code}-{country}") } else { code.clone() };
        (*layout, name.clone(), short)
    }).collect()
}

/// The keyboard language that the window's program writes in.
pub fn keyboard_layout(window: HWND) -> isize {
    unsafe { GetKeyboardLayout(GetWindowThreadProcessId(window, None)).0 as isize }
}

/// Lets the window's program, and Glimt, write in another keyboard language, as the language button of the taskbar does.
pub fn switch_keyboard(window: HWND, layout: isize) {
    if cfg!(test) {
        return; // a test must never change how the user writes
    }
    unsafe {
        _ = PostMessageW(Some(window), WM_INPUTLANGCHANGEREQUEST, WPARAM(0), LPARAM(layout));
        _ = ActivateKeyboardLayout(HKL(layout as _), KLF_SETFORPROCESS);
    }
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

/// Nobody has touched the computer for three minutes.
pub fn away() -> bool {
    let mut input = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    unsafe { GetLastInputInfo(&mut input).as_bool() && GetTickCount().wrapping_sub(input.dwTime) > 180_000 }
}

/// Path of the program in front, or None if nobody is at the computer.
pub fn program_in_use() -> Option<String> {
    if away() { None } else { process_path(unsafe { GetForegroundWindow() }) }
}

/// Brings the frontmost window of the program forward. False if it has no window open.
pub fn bring_to_front(path: &str) -> bool {
    let window = crate::shell::app_windows().into_iter().find(|(_, program)| program.eq_ignore_ascii_case(path));
    if let Some((window, _)) = window {
        crate::shell::show_window(window);
    }
    window.is_some()
}

/// Started by Explorer rather than by Glimt, so that Windows counts the program as one of its own and not as a part of Glimt.
/// The user's desktop folder and the one every user shares.
pub fn desktop_folders() -> [Option<String>; 2] {
    ["{B4BFCC3A-DB2C-424C-B029-7FE99A87C641}", "{C4AA340D-F20F-4863-AFEF-F87EF2E6BA25}"].map(crate::trust::known_folder)
}

/// What lies on the desktop, as paths and whether each is a folder, by name. Hidden and system files such as desktop.ini are left out.
pub fn desktop_files() -> Vec<(String, bool)> {
    use std::os::windows::fs::MetadataExt;
    desktop_folders().into_iter().flatten().filter_map(|folder| std::fs::read_dir(folder).ok()).flatten().flatten()
        .filter_map(|entry| {
            let data = entry.metadata().ok()?;
            (data.file_attributes() & 0x6 == 0).then(|| (entry.path().to_string_lossy().into_owned(), data.is_dir()))
        }).collect()
}

/// Whether a file is on another computer, which can take half a minute to answer that it is not there.
pub fn far(path: &str) -> bool {
    path.starts_with(r"\\") || path.get(..3).is_some_and(|root| unsafe { GetDriveTypeW(&HSTRING::from(root)) } == DRIVE_REMOTE)
}

/// Programs such as Discord get a new folder, app-1.2.3, with every version. The same file in the newest one.
pub fn newest(path: &str) -> Option<String> {
    let file = std::path::Path::new(path);
    let folder = file.parent()?;
    let version = |name: &str| name.strip_prefix("app-").map(|v| v.split('.').map(|n| n.parse().unwrap_or(0)).collect::<Vec<u32>>());
    version(&folder.file_name()?.to_string_lossy())?;
    let found = std::fs::read_dir(folder.parent()?).ok()?.flatten().filter_map(|e| Some((version(&e.file_name().to_string_lossy())?, e.path().join(file.file_name()?)))).filter(|f| f.1.exists()).max()?;
    Some(found.1.to_string_lossy().into_owned())
}

pub fn launch(path: &str) {
    let path = path.to_string();
    // Explorer starts it, and neither has been clicked. Without this Windows opens it behind the window in use.
    _ = unsafe { AllowSetForegroundWindow(ASFW_ANY) };
    std::thread::spawn(move || {
        _ = unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED) };
        let path = in_full(&path);
        let found = opens(&path);
        if found.as_ref().is_some_and(|found| crate::shell::launch_by_explorer(found).is_err()) {
            // A name alone would be looked for beside Glimt too, where anybody can have put something.
            if path.contains(['\\', ':']) { launch_here(&path) } else { could_not_open(&path) }
        } else if found.is_none() && path.contains('!') {
            could_not_open(&path); // an app that has been removed
        }
    });
}

/// The menus know Windows' own programs by their names alone. An app that only has such a name, like the Snipping Tool, keeps it.
pub fn in_full(name: &str) -> String {
    if name.contains(['\\', '/', ':']) {
        return name.into();
    }
    let folders = [crate::clean::system_directory(), Some(crate::trust::windows_folder().into())];
    folders.into_iter().flatten().map(|folder| folder.join(name)).find(|file| file.is_file()).map_or(name.into(), |file| file.to_string_lossy().into())
}

/// What to open for a name that a notice or a song came with. Windows itself and some programs send under names that are no apps,
/// and Explorer would only say that it cannot find them. None if there is nothing to open.
fn opens(path: &str) -> Option<String> {
    let Some(id) = path.strip_prefix(r"shell:AppsFolder\") else { return Some(path.into()) };
    if unsafe { SHCreateItemFromParsingName::<_, _, IShellItem>(&HSTRING::from(path), None::<&IBindCtx>) }.is_ok() {
        return Some(path.into());
    }
    let id = id.to_lowercase();
    if ["windows.", "microsoft.windows."].iter().any(|own| id.starts_with(own)) && !id.contains('!') {
        let pages = [("defender", "windowsdefender:"), ("securityandmaintenance", "windowsdefender:"), ("lowdisk", "ms-settings:storagesense"), ("wifi", "ms-settings:network-wifi"), ("startupapp", "ms-settings:startupapps"), ("autoplay", "ms-settings:autoplay"), ("inputswitch", "ms-settings:regionlanguage")];
        return Some(pages.iter().find(|page| id.contains(page.0)).map_or("ms-settings:", |page| page.1).into());
    }
    // "Spotify.exe" or "velopack.Medal": the program that runs under that name.
    let name = id.strip_suffix(".exe").unwrap_or(&id).rsplit(['.', '/', '\\']).next()?.to_string();
    crate::shell::running(&name)
}

fn could_not_open(path: &str) {
    let text = crate::lang::fill("Kunde inte öppna {}.", display_name(path));
    unsafe { MessageBoxW(None, &HSTRING::from(text), w!("Glimt"), MB_ICONWARNING) };
}

fn launch_here(path: &str) {
    unsafe {
        let result = ShellExecuteW(None, w!("open"), &HSTRING::from(path), None, None, SW_SHOWNORMAL);
        if result.0 as isize <= 32 && GetLastError() != ERROR_CANCELLED {
            could_not_open(path);
        }
    }
}

/// Keeps the computer and the screen from going to sleep, or lets them again. It holds for the thread that says it, and Windows takes it back
/// when that thread ends: only Glimt's main thread calls this.
pub fn keep_awake(on: bool) {
    if !cfg!(test) {
        unsafe { SetThreadExecutionState(if on { ES_CONTINUOUS | ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED } else { ES_CONTINUOUS }) };
    }
}

/// Since 1601, as Windows counts.
pub fn seconds() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |t| t.as_secs() + 11_644_473_600)
}

/// What `name_of` has found, by where the program is.
static NAMES: std::sync::Mutex<std::collections::BTreeMap<String, String>> = std::sync::Mutex::new(std::collections::BTreeMap::new());

/// As `display_name`, but a file is read only once: a busy disk can take a second. Where nothing may stand still, a thread asks and `known_name` is used.
pub fn name_of(path: &str) -> String {
    known_name(path).unwrap_or_else(|| {
        let name = display_name(path);
        NAMES.lock().unwrap().insert(path.into(), name.clone());
        name
    })
}

pub fn known_name(path: &str) -> Option<String> {
    NAMES.lock().unwrap().get(path).cloned()
}

/// The program that an address in Start stands for. An app from the Store has none, because Windows starts it in a way of its own, and
/// neither has an entry that only tells a shared program (pythonw.exe, explorer.exe) what to do.
pub fn start_target(address: &str) -> Option<String> {
    if !address.starts_with(r"shell:AppsFolder\") || address.contains('!') || address.contains("Microsoft.AutoGenerated.") {
        return None;
    }
    let path = unsafe {
        let item: IShellItem2 = SHCreateItemFromParsingName(&HSTRING::from(address), None::<&IBindCtx>).ok()?;
        let text = item.GetString(&windows::Win32::Storage::EnhancedStorage::PKEY_Link_TargetParsingPath).ok()?;
        let path = text.to_string().ok();
        CoTaskMemFree(Some(text.0 as *const c_void));
        path?
    };
    // Some lie in a folder that is only given by its number.
    match path.strip_prefix('{').and_then(|rest| rest.split_once('}')) {
        Some((folder, rest)) => Some(crate::trust::known_folder(folder)? + rest),
        None => Some(path),
    }.filter(|path| path.get(1..3) == Some(r":\"))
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
    // A program as Start knows it has the name that Start shows.
    let shown = || unsafe {
        SHCreateItemFromParsingName::<_, _, IShellItem>(&HSTRING::from(path), None::<&IBindCtx>).and_then(|item| item.GetDisplayName(SIGDN_NORMALDISPLAY)).ok().map(|text| {
            let name = text.to_string().unwrap_or_default();
            CoTaskMemFree(Some(text.0 as *const c_void));
            name
        })
    };
    described.filter(|name| !name.trim().is_empty()).or_else(|| path.starts_with("shell:").then(shown).flatten()).unwrap_or_else(|| Path::new(path).file_stem().unwrap_or_default().to_string_lossy().into_owned())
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
        pins.push(crate::trust::windows_folder() + r"\explorer.exe");
    }
    pins
}

/// Where Windows finds the icon of a program: in its file, or by the name of a Store app that has been seen.
pub fn icon_source(path: &str) -> String {
    STORE_APPS.lock().unwrap().get(path).cloned().unwrap_or_else(|| path.into())
}

/// The largest size that Windows gives every icon in.
const SMALL: i32 = 48;

/// Whether Windows had no large picture of it, and has put the small one in the middle of a thin frame of its own.
fn framed(p: &Picture) -> bool {
    let (size, faint) = (p.width as usize, |x: usize, y: usize| (1..100).contains(&p.pixels[(y * p.width as usize + x) * 4 + 3]));
    size > 2 && p.width == p.height && (1..size - 1).all(|i| faint(i, 1) && faint(1, i) && faint(i, size - 2) && faint(size - 2, i))
}

/// Premultiplied BGRA pixels of an icon. Some icons come in another size than the one asked for.
pub fn icon(path: &str, size: i32) -> Result<Picture> {
    let mut picture = shell_picture(&icon_source(path), size, SIIGBF_ICONONLY)?;
    if size > SMALL && framed(&picture) {
        picture = shell_picture(&icon_source(path), SMALL, SIIGBF_ICONONLY)?;
    }
    if picture.pixels.chunks(4).all(|p| p[..3].iter().all(|c| *c < 48)) {
        picture.pixels.chunks_mut(4).for_each(|p| (0..3).for_each(|i| p[i] = p[3] - p[i])); // a black symbol would not show on dark glass
    }
    Ok(picture)
}

/// What is in a file, or its icon if there is nothing to see.
pub fn preview(path: &str, size: i32) -> Result<Picture> {
    shell_picture(path, size, SIIGBF_RESIZETOFIT)
}

fn shell_picture(path: &str, size: i32, what: SIIGBF) -> Result<Picture> {
    const NOT_YET: HRESULT = HRESULT(0x8000_000A_u32 as i32); // E_PENDING
    unsafe {
        let item: IShellItemImageFactory = SHCreateItemFromParsingName(&HSTRING::from(path), None::<&IBindCtx>)?;
        let mut again = 30;
        let bitmap = loop {
            match item.GetImage(SIZE { cx: size, cy: size }, what) {
                // Another thread is fetching the same one just now. Taken for an answer it would leave a program without its icon.
                Err(error) if error.code() == NOT_YET && again > 0 => again -= 1,
                answer => break answer?,
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        };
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
        Ok(Picture { width: width as u32, height: height as u32, pixels })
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

/// True when `window` is a borderless one that, such as a game or a film, covers the whole main screen.
/// Windows' own SHQueryUserNotificationState also says yes to some windows that are only maximised.
pub fn fills_screen(window: HWND) -> bool {
    let (right, bottom) = unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) };
    fills(window, RECT { left: 0, top: 0, right, bottom })
}

/// The same for the screen that the window is on.
pub fn fills_its_screen(window: HWND) -> bool {
    let mut screen = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    unsafe { GetMonitorInfoW(MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST), &mut screen) }.as_bool() && fills(window, screen.rcMonitor)
}

pub fn fills(window: HWND, screen: RECT) -> bool {
    unsafe {
        let mut name = [0u16; 32];
        let length = GetClassNameW(window, &mut name) as usize;
        let desktop = matches!(String::from_utf16_lossy(&name[..length]).as_str(), "Progman" | "WorkerW" | "Glimt" | "GlimtSnip");
        let style = GetWindowLongW(window, GWL_STYLE) as u32;
        // Some programs draw their own title bar. Maximised, they fill the screen as well, but they can still be resized.
        let framed = style & WS_CAPTION.0 == WS_CAPTION.0 || style & WS_THICKFRAME.0 != 0 && IsZoomed(window).as_bool();
        // Windows keeps some of its own over the whole screen but hidden, such as the touch keyboard, which can have the keyboard once all is minimised.
        // Asked last, because a busy window manager can take half a second to answer.
        let here = || {
            let mut cloaked = 0u32;
            _ = windows::Win32::Graphics::Dwm::DwmGetWindowAttribute(window, windows::Win32::Graphics::Dwm::DWMWA_CLOAKED, &mut cloaked as *mut _ as *mut c_void, 4);
            cloaked == 0
        };
        // Clicks go straight through what Discord, recorders and others lay over the whole screen, so nobody plays in that.
        let overlay = GetWindowLongW(window, GWL_EXSTYLE) as u32 & WS_EX_TRANSPARENT.0 != 0;
        let mut r = RECT::default();
        !desktop && !framed && !overlay && IsWindowVisible(window).as_bool() && GetWindowRect(window, &mut r).is_ok()
            && r.left <= screen.left && r.top <= screen.top && r.right >= screen.right && r.bottom >= screen.bottom && here()
    }
}

pub fn press_key(key: VIRTUAL_KEY) {
    unsafe {
        keybd_event(key.0 as u8, 0, KEYBD_EVENT_FLAGS(0), 0);
        keybd_event(key.0 as u8, 0, KEYEVENTF_KEYUP, 0);
    }
}

#[cfg(test)]
fn zones_found(city: usize) -> bool {
    let mut zone = DYNAMIC_TIME_ZONE_INFORMATION::default();
    (0..1000).map_while(|i| (unsafe { EnumDynamicTimeZoneInformation(i, &mut zone) } == 0).then_some(zone)).any(|z| String::from_utf16_lossy(&z.TimeZoneKeyName).split('\0').next() == Some(CITIES[city].1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn several_can_ask_for_the_same_icon_at_once() {
        std::thread::scope(|all| (0..8).for_each(|_| _ = all.spawn(|| {
            _ = unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED) };
            (0..10).for_each(|_| _ = icon(r"C:\Windows\explorer.exe", 256).unwrap());
        })));
    }

    #[test]
    fn a_small_icon_fills_its_place() {
        _ = unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED) };
        for program in [r"C:\Windows\System32\magnify.exe", r"C:\Windows\explorer.exe"] {
            for size in [40, 48, 50, 60, 72, 80, 96, 120, 144, 192, 256] {
                let p = icon(program, size).unwrap();
                let (wide, high) = (p.width as usize, p.height as usize);
                let drawn: Vec<usize> = (0..wide).filter(|x| (0..high).any(|y| p.pixels[(y * wide + x) * 4 + 3] > 100)).collect();
                assert!(drawn[drawn.len() - 1] - drawn[0] > wide * 3 / 4, "{program} {size}");
            }
        }
    }

    #[test]
    fn the_own_code_stays_when_windows_clears_the_memory() {
        use windows::Win32::System::ProcessStatus::{K32EmptyWorkingSet, K32QueryWorkingSetEx, PSAPI_WORKING_SET_EX_INFORMATION};
        assert!(keep_code());
        let (code, size) = own_code().unwrap();
        assert!(unsafe { K32EmptyWorkingSet(GetCurrentProcess()) }.as_bool());
        let mut pages: Vec<_> = (0..size.div_ceil(4096)).map(|i| PSAPI_WORKING_SET_EX_INFORMATION { VirtualAddress: unsafe { code.byte_add(i * 4096) } as _, ..Default::default() }).collect();
        assert!(unsafe { K32QueryWorkingSetEx(GetCurrentProcess(), pages.as_mut_ptr() as _, size_of_val(&pages[..]) as u32) }.as_bool());
        let gone = pages.iter().filter(|page| unsafe { page.VirtualAttributes.Flags } & 1 == 0).count();
        assert!(pages.len() > 100 && gone == 0, "{gone} of {} pages are gone", pages.len());
    }

    #[test]
    fn a_pin_follows_to_the_newest_version() {
        let folder = std::env::temp_dir().join(format!("glimt-version-{}", std::process::id()));
        for version in ["app-1.0.9", "app-1.0.10", "app-1.0.11", "packages"] {
            std::fs::create_dir_all(folder.join(version)).unwrap();
        }
        ["app-1.0.9", "app-1.0.10"].iter().for_each(|v| std::fs::write(folder.join(v).join("X.exe"), "").unwrap());
        let path = |version: &str| folder.join(version).join("X.exe").to_string_lossy().into_owned();
        assert_eq!(newest(&path("app-1.0.8")), Some(path("app-1.0.10")), "the last one is not complete");
        assert_eq!((newest(&path("packages")), newest(r"shell:AppsFolder\X!App")), (None, None));
        assert!(far(r"\\server\share\a.txt") && !far(r"C:\Windows\a.txt"));
        _ = std::fs::remove_dir_all(folder);
    }

    #[test]
    fn what_a_notice_points_at_can_be_opened() {
        let of = |id: &str| opens(&format!(r"shell:AppsFolder\{id}"));
        unsafe { _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED) };
        assert_eq!(of("Windows.Defender.SecurityCenter").as_deref(), Some("windowsdefender:"), "it is no app, and Explorer said that it could not find it");
        assert_eq!(of("Windows.SystemToast.LowDisk").as_deref(), Some("ms-settings:storagesense"));
        assert_eq!(of("Windows.SystemToast.Something").as_deref(), Some("ms-settings:"));
        // What is there is opened as it is.
        let calculator = r"shell:AppsFolder\Microsoft.WindowsCalculator_8wekyb3d8bbwe!App";
        assert_eq!((opens(calculator).as_deref(), opens(r"C:\a b.exe").as_deref()), (Some(calculator), Some(r"C:\a b.exe")));
        // A program by the name it runs under, and nothing for what is gone.
        assert!(of("explorer.exe").is_some_and(|p| p.to_lowercase().ends_with(r"\explorer.exe")));
        assert_eq!((of("NotifyIconGeneratedAumid_4859798742271064279"), of("Gone.App_8wekyb3d8bbwe!App")), (None, None));
    }

    #[test]
    fn the_keyboard_languages_have_names() {
        let layouts = keyboard_layouts();
        assert!(!layouts.is_empty() && layouts.iter().all(|(_, name, code)| !name.is_empty() && code.len() >= 2), "{layouts:?}");
        let codes: std::collections::BTreeSet<_> = layouts.iter().map(|l| &l.2).collect();
        assert_eq!(codes.len(), layouts.len(), "every language can be told apart: {layouts:?}");
        println!("{layouts:?}");
    }

    #[test]
    fn the_clocks_of_the_world_are_not_the_same() {
        let minutes = world([0, 1, 2, 3]).map(|(_, t)| t.wDay as i32 * 1440 + t.wHour as i32 * 60 + t.wMinute as i32);
        let now = unsafe { GetSystemTime() };
        assert_eq!((now.wHour as i32 * 60 + now.wMinute as i32 + 540 - minutes[3]).rem_euclid(1440) / 2, 0, "Tokyo is always nine hours ahead");
        assert!((120..=240).contains(&(minutes[1] - minutes[0]).rem_euclid(1440)) && (minutes[2] - minutes[1]).rem_euclid(1440) >= 240);
        let stockholm = world([4, 4, 9, 15]).map(|(_, t)| t.wHour as i32 * 60 + t.wMinute as i32);
        assert_eq!((stockholm[2] - stockholm[0]).rem_euclid(1440) / 60, 3, "Dubai is three hours ahead of Stockholm in winter");
        assert!(world([99, 0, 0, 0])[0].0 == CITIES[99 % 16].0 && CITIES.iter().enumerate().all(|(i, _)| zones_found(i)));
        assert!(disks().iter().all(|(_, used, _)| (0.0..=1.0).contains(used)) && !disks().is_empty());
    }

    #[test]
    fn the_graphics_card_can_be_read() {
        let graphics = Graphics::new().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(300));
        let began = std::time::Instant::now();
        let busy = graphics.read();
        println!("GPU {busy} in {:?}", began.elapsed());
        assert!((0.0..=100.0).contains(&busy));
    }
}
