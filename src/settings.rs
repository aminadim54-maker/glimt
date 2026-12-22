//! What Glimt reads and changes in Windows itself, and only when the user clicks: radios, notifications, a few settings, power and the lock screen.

use std::ffi::c_void;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::os::windows::ffi::OsStrExt;
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, OnceLock};
use windows::Devices::Radios::{Radio, RadioAccessStatus, RadioKind, RadioState};
use windows::Foundation::Uri;
use windows::Storage::StorageFile;
use windows::System::UserProfile::LockScreen;
use windows::UI::Notifications::Management::{UserNotificationListener, UserNotificationListenerAccessStatus};
use windows::UI::Notifications::{KnownNotificationBindings, NotificationKinds, UserNotification};
use windows::Win32::Foundation::*;
use windows::Win32::Security::*;
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
use windows::Win32::System::Power::SetSuspendState;
use windows::Win32::System::Registry::*;
use windows::Win32::System::Shutdown::LockWorkStation;
use windows::Win32::System::SystemInformation::GetSystemTimeAsFileTime;
use windows::Win32::System::Threading::{CREATE_NO_WINDOW, GetCurrentProcess, OpenProcessToken};
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, PCWSTR, PWSTR, Result, w};

use crate::logic::{CONTENT, TWEAKS, Tweak};

// ---------- radios and notifications ----------

#[derive(Clone, PartialEq, Debug)]
pub struct Notice {
    id: u32,
    pub app: String,
    pub title: String,
    pub text: String,
    pub age: String,
    /// Address that opens the program behind it.
    pub target: String,
}

impl Notice {
    /// Something that Glimt itself tells, without a program behind it.
    pub fn own(app: &str, title: String) -> Self {
        Notice { id: 0, app: app.into(), title, text: String::new(), age: String::new(), target: String::new() }
    }

    #[cfg(test)]
    pub fn made_up(app: &str, title: &str, text: &str, age: &str) -> Self {
        Notice { id: 0, app: app.into(), title: title.into(), text: text.into(), age: age.into(), target: "x".into() }
    }
}

#[derive(Clone, PartialEq, Default, Debug)]
pub struct Report {
    /// Whether each radio is on. None for a computer without it.
    pub wifi: Option<bool>,
    pub bluetooth: Option<bool>,
    /// Newest first. Kept in memory only.
    pub notices: Vec<Notice>,
    /// False when Windows does not let programs read notifications.
    pub allowed: bool,
}

impl Report {
    /// The notifications that were not there `before`, newest first, however old they are by now.
    pub fn since(&self, before: &Report) -> Vec<&Notice> {
        self.notices.iter().filter(|n| before.allowed && !before.notices.iter().any(|b| b.id == n.id)).collect()
    }

    /// Whether nothing has happened since `other` but that the notifications have got older.
    pub fn same_but_ages(&self, other: &Report) -> bool {
        let but_age = |n: &Notice| (n.id, n.app.clone(), n.title.clone(), n.text.clone(), n.target.clone());
        self.wifi == other.wifi && self.bluetooth == other.bluetooth && self.allowed == other.allowed && self.notices.len() == other.notices.len() && self.notices.iter().zip(&other.notices).all(|(a, b)| but_age(a) == but_age(b))
    }

    /// The newest notification that was not there `before`.
    pub fn news(&self, before: &Report) -> Option<&Notice> {
        // An old one can come back when it was dismissed while Windows was being asked.
        self.notices.iter().find(|n| before.allowed && n.age == NOW && !before.notices.iter().any(|b| b.id == n.id))
    }
}

pub enum Job {
    Look,
    /// Only the notifications.
    Listen,
    Wifi(bool),
    Bluetooth(bool),
    Dismiss(Vec<Notice>),
}

pub type Shared = Arc<Mutex<Report>>;

/// Where the answer to a job goes: the window, the message and what is filled in first.
type Reply = (isize, u32, Shared);

/// Does the job on the thread for notifications, looks again and then posts `message` to `window`.
pub fn start(window: HWND, message: u32, shared: Shared, job: Job) {
    // One thread for as long as Glimt lives: a new one, with a new listener, every other second cost more than the question.
    static JOBS: OnceLock<Sender<(Job, Reply)>> = OnceLock::new();
    let jobs = JOBS.get_or_init(|| {
        let (send, jobs) = channel();
        std::thread::Builder::new().name("notices".into()).spawn(move || work(jobs)).unwrap();
        send
    });
    _ = jobs.send((job, (window.0 as isize, message, shared)));
}

/// The next job. A `Listen` is dropped when another one waits behind it, which answers for both.
fn next<T>(waiting: &mut VecDeque<(Job, T)>) -> Option<(Job, T)> {
    while let Some(order) = waiting.pop_front() {
        if !matches!(order.0, Job::Listen) || !waiting.iter().any(|later| matches!(later.0, Job::Listen)) {
            return Some(order);
        }
    }
    None
}

fn work(jobs: Receiver<(Job, Reply)>) {
    _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let (mut listener, mut waiting) = (None, VecDeque::new());
    loop {
        if waiting.is_empty() {
            let Ok(job) = jobs.recv() else { return };
            waiting.push_back(job);
        }
        waiting.extend(jobs.try_iter());
        let Some((job, (window, message, shared))) = next(&mut waiting) else { continue };
        let listen = matches!(job, Job::Listen);
        // Whatever Windows refuses shows in the new look, which tells how things really are.
        _ = match job {
            Job::Look | Job::Listen => Ok(()),
            Job::Wifi(on) => switch(RadioKind::WiFi, on),
            Job::Bluetooth(on) => switch(RadioKind::Bluetooth, on),
            Job::Dismiss(notices) => UserNotificationListener::Current().map(|l| notices.iter().for_each(|n| _ = l.RemoveNotification(n.id))),
        };
        if listen {
            let known = shared.lock().unwrap().notices.clone();
            let notices = notices(&mut listener, &known);
            let mut report = shared.lock().unwrap();
            (report.allowed, report.notices) = (notices.is_ok(), notices.unwrap_or_default());
        } else {
            let report = look(&mut listener);
            *shared.lock().unwrap() = report;
        }
        _ = unsafe { PostMessageW(Some(HWND(window as _)), message, WPARAM(0), LPARAM(0)) };
    }
}

fn look(listener: &mut Option<UserNotificationListener>) -> Report {
    let radio = |kind| radios(kind).ok()?.first().map(|r| r.State() == Ok(RadioState::On));
    let notices = notices(listener, &[]);
    Report { wifi: radio(RadioKind::WiFi), bluetooth: radio(RadioKind::Bluetooth), allowed: notices.is_ok(), notices: notices.unwrap_or_default() }
}

fn radios(kind: RadioKind) -> Result<Vec<Radio>> {
    Ok(Radio::GetRadiosAsync()?.join()?.into_iter().filter(|r| r.Kind() == Ok(kind)).collect())
}

fn switch(kind: RadioKind, on: bool) -> Result<()> {
    if Radio::RequestAccessAsync()?.join()? != RadioAccessStatus::Allowed {
        return Err(E_ACCESSDENIED.into());
    }
    for radio in radios(kind)? {
        radio.SetStateAsync(if on { RadioState::On } else { RadioState::Off })?.join()?;
    }
    Ok(())
}

/// What is `known` from before is not asked for again, because the names of the programs take Windows a long time.
/// The listener is kept for the next time, but not one that gave an error.
fn notices(kept: &mut Option<UserNotificationListener>, known: &[Notice]) -> Result<Vec<Notice>> {
    let listener = match kept.take() {
        Some(listener) => listener,
        None => UserNotificationListener::Current()?,
    };
    if listener.GetAccessStatus()? != UserNotificationListenerAccessStatus::Allowed {
        return Err(E_ACCESSDENIED.into());
    }
    let time = unsafe { GetSystemTimeAsFileTime() };
    let now = ((time.dwHighDateTime as i64) << 32) | time.dwLowDateTime as i64;
    let mut found: Vec<(i64, Notice)> = listener.GetNotificationsAsync(NotificationKinds::Toast)?.join()?.into_iter().filter_map(|n| read(&n, now, known).ok()).collect();
    found.sort_by_key(|(age, _)| *age);
    *kept = Some(listener);
    Ok(found.into_iter().map(|(_, notice)| notice).collect())
}

fn read(notice: &UserNotification, now: i64, known: &[Notice]) -> Result<(i64, Notice)> {
    let minutes = (now - notice.CreationTime()?.universal_time) / 600_000_000;
    let id = notice.Id()?;
    if let Some(same) = known.iter().find(|k| k.id == id) {
        return Ok((minutes, Notice { age: age(minutes), ..same.clone() }));
    }
    let lines: Vec<String> = notice.Notification()?.Visual()?.GetBinding(&KnownNotificationBindings::ToastGeneric()?)?.GetTextElements()?.into_iter().filter_map(|t| Some(t.Text().ok()?.to_string_lossy())).collect();
    // Some programs send without saying who they are.
    let app = notice.AppInfo();
    Ok((minutes, Notice {
        id,
        app: app.as_ref().ok().and_then(|a| a.DisplayInfo().ok()?.DisplayName().ok()).map(|n| n.to_string_lossy()).unwrap_or_default(),
        title: lines.first().cloned().unwrap_or_default(),
        text: lines.get(1..).unwrap_or_default().join(" "),
        age: age(minutes),
        target: app.and_then(|a| a.AppUserModelId()).map(|id| format!(r"shell:AppsFolder\{}", id.to_string_lossy())).unwrap_or_default(),
    }))
}

pub const NOW: &str = "nu";

fn age(minutes: i64) -> String {
    match minutes {
        ..1 => NOW.into(),
        1..60 => format!("{minutes} min"),
        60..1440 => format!("{} h", minutes / 60),
        _ => format!("{} d", minutes / 1440),
    }
}

// ---------- settings ----------

/// The tests keep to a corner of their own in the registry.
pub const REAL: &str = "";

fn value(root: &str, key: &str, name: &str) -> Option<u32> {
    let (mut number, mut size) = (0u32, 4u32);
    let result = unsafe { RegGetValueW(HKEY_CURRENT_USER, &HSTRING::from(format!("{root}{key}")), &HSTRING::from(name), RRF_RT_REG_DWORD, None, Some(&mut number as *mut _ as *mut c_void), Some(&mut size)) };
    result.is_ok().then_some(number)
}

fn set_value(root: &str, key: &str, name: &str, number: Option<u32>) -> Result<()> {
    let (key, name) = (HSTRING::from(format!("{root}{key}")), HSTRING::from(name));
    unsafe {
        match number {
            Some(number) => RegSetKeyValueW(HKEY_CURRENT_USER, &key, &name, REG_DWORD.0, Some(&number as *const _ as *const c_void), 4).ok(),
            None => match RegDeleteKeyValueW(HKEY_CURRENT_USER, &key, &name) {
                ERROR_FILE_NOT_FOUND => Ok(()),
                result => result.ok(),
            },
        }
    }
}

/// A number of a switch: None when it is not there. Anything else that is there, or that cannot be read, is not ours.
fn number(root: &str, key: &str, name: &str) -> Result<Option<u32>> {
    let (mut number, mut size, mut kind) = (0u32, 4u32, REG_VALUE_TYPE(0));
    let result = unsafe { RegGetValueW(HKEY_CURRENT_USER, &HSTRING::from(format!("{root}{key}")), &HSTRING::from(name), RRF_RT_ANY | RRF_NOEXPAND, Some(&mut kind), Some(&mut number as *mut _ as *mut c_void), Some(&mut size)) };
    match result {
        ERROR_FILE_NOT_FOUND => Ok(None),
        ERROR_SUCCESS if kind == REG_DWORD => Ok(Some(number)),
        _ => Err(E_FAIL.into()),
    }
}

/// What Windows has at each value of a switch. An error for a switch that Glimt leaves alone.
pub fn values(root: &str, tweak: &Tweak) -> Result<Vec<Option<u32>>> {
    tweak.values.iter().map(|(key, name, _)| number(root, key, name)).collect()
}

/// The places of the values that count. Of the two for offers only one decides: the newer one where Windows has it.
fn deciding(root: &str, tweak: &Tweak) -> std::ops::Range<usize> {
    if tweak.id != "offers" {
        return 0..tweak.values.len();
    }
    let (key, name, _) = tweak.values[1];
    if value(root, key, name).is_some() { 1..2 } else { 0..1 }
}

pub fn is_on(root: &str, tweak: &Tweak) -> bool {
    tweak.values[deciding(root, tweak)].iter().all(|(key, name, wanted)| value(root, key, name) == Some(*wanted))
}

/// Sets the values and returns the ones that were there before. All or nothing, also when Windows says yes and keeps something else.
pub fn turn_on(root: &str, tweak: &Tweak) -> Result<Vec<Option<u32>>> {
    let before = values(root, tweak)?;
    let written = deciding(root, tweak);
    let result = tweak.values[written].iter().try_for_each(|(key, name, wanted)| set_value(root, key, name, Some(*wanted)));
    if let Err(error) = result.and_then(|()| if is_on(root, tweak) { Ok(()) } else { Err(E_ACCESSDENIED.into()) }) {
        _ = turn_off(root, tweak, Some(&before));
        return Err(error);
    }
    Ok(before)
}

/// Puts back what was there, or the usual value if someone else turned it on.
pub fn turn_off(root: &str, tweak: &Tweak, before: Option<&Vec<Option<u32>>>) -> Result<()> {
    let places = if before.is_some() { 0..tweak.values.len() } else { deciding(root, tweak) };
    for i in places {
        // Glimt writes the newer value for offers only where it is: with nothing saved for it, it has not been touched.
        if tweak.id == "offers" && i == 1 && before.is_some_and(|b| b[1].is_none()) {
            continue;
        }
        let (key, name, wanted) = tweak.values[i];
        set_value(root, key, name, before.map_or(Some(1 - wanted), |b| b[i]))?;
    }
    Ok(())
}

// ---------- programs that start with Windows ----------

const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";

#[derive(Clone, PartialEq, Debug)]
pub struct Autostart {
    /// The name of the value, which is what Windows knows it by.
    pub name: String,
    pub command: String,
    pub on: bool,
}

/// What Task Manager keeps about a start-up program: twelve bytes, of which the first is odd when it is off.
fn approved(root: &str, name: &str) -> Option<[u8; 12]> {
    let (mut bytes, mut size) = ([0u8; 12], 12u32);
    let result = unsafe { RegGetValueW(HKEY_CURRENT_USER, &HSTRING::from(format!("{root}{APPROVED}")), &HSTRING::from(name), RRF_RT_REG_BINARY, None, Some(bytes.as_mut_ptr() as *mut c_void), Some(&mut size)) };
    result.is_ok().then_some(bytes)
}

/// The programs that the user's own Run key starts, except Glimt. None if Windows did not give the whole list.
pub fn autostarts(root: &str) -> Option<Vec<Autostart>> {
    let (mut found, mut whole) = (vec![], true);
    let mut key = HKEY::default();
    match unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, &HSTRING::from(format!("{root}{RUN}")), None, KEY_READ, &mut key) } {
        ERROR_SUCCESS => {}
        ERROR_FILE_NOT_FOUND => return Some(found),
        _ => return None,
    }
    for index in 0.. {
        let (mut name, mut data) = (vec![0u16; 16384], vec![0u8; 8192]);
        let (mut long, mut size, mut kind) = (name.len() as u32, data.len() as u32, 0u32);
        match unsafe { RegEnumValueW(key, index, Some(PWSTR(name.as_mut_ptr())), &mut long, None, Some(&mut kind), Some(data.as_mut_ptr()), Some(&mut size)) } {
            ERROR_NO_MORE_ITEMS => break,
            ERROR_SUCCESS => {}
            ERROR_MORE_DATA => continue, // a command this long is nobody's program
            _ => {
                whole = false;
                break; // an error that every place gives would never end
            }
        }
        let name = String::from_utf16_lossy(&name[..long as usize]);
        if (kind != REG_SZ.0 && kind != REG_EXPAND_SZ.0) || name.eq_ignore_ascii_case("Glimt") {
            continue;
        }
        let wide: Vec<u16> = data[..size as usize].chunks_exact(2).map(|b| u16::from_le_bytes([b[0], b[1]])).take_while(|c| *c != 0).collect();
        let on = approved(root, &name).is_none_or(|b| b[0] & 1 == 0);
        found.push(Autostart { command: String::from_utf16_lossy(&wide), name, on });
    }
    _ = unsafe { RegCloseKey(key) };
    whole.then_some(found)
}

/// Writes Windows' own switch for a start-up program, the one that Task Manager writes. The Run value itself is never touched.
pub fn set_autostart(root: &str, name: &str, on: bool) -> Result<()> {
    let old = approved(root, name);
    let bytes = match (on, old) {
        (true, None) => return Ok(()),
        (true, Some(mut bytes)) => {
            bytes[0] &= !1;
            bytes
        }
        (false, _) => {
            let now = unsafe { GetSystemTimeAsFileTime() };
            let mut bytes = [3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
            bytes[4..8].copy_from_slice(&now.dwLowDateTime.to_le_bytes());
            bytes[8..].copy_from_slice(&now.dwHighDateTime.to_le_bytes());
            bytes
        }
    };
    unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, &HSTRING::from(format!("{root}{APPROVED}")), &HSTRING::from(name), REG_BINARY.0, Some(bytes.as_ptr() as *const c_void), 12).ok() }
}

/// Puts back the switches and the start-up programs, and strikes each from the lists as it is put back.
/// A removed app cannot be put back this way, and hibernation stays as it is.
pub fn put_back(root: &str, before: &mut BTreeMap<String, Vec<Option<u32>>>, cleaned: &mut BTreeSet<String>) -> Result<()> {
    for tweak in &TWEAKS {
        if let Some(values) = before.get(tweak.id) {
            turn_off(root, tweak, Some(values))?;
            before.remove(tweak.id);
        }
    }
    let starts: Vec<String> = cleaned.iter().filter(|key| key.starts_with("start ")).cloned().collect();
    for key in starts {
        set_autostart(root, &key["start ".len()..], true)?;
        cleaned.remove(&key);
    }
    Ok(())
}

const SENDERS: &str = r"Software\Microsoft\Windows\CurrentVersion\Notifications\Settings";
const BOX: &str = "ShowBanner";
/// The programs whose boxes Glimt has turned off, one on each line.
const BOXES: &str = "boxes.txt";
/// Alarms and calls need their buttons.
const URGENT: [&str; 2] = ["microsoft.windowsalarms_", "microsoft.yourphone_"];

/// Turns off the box that Windows shows for a notification, for every program that has sent one, or gives back those that Glimt has turned off.
/// The notifications still come to the island and to the list in Windows.
pub fn hide_boxes(root: &str, folder: &Path, hidden: bool) -> Result<()> {
    let file = folder.join(BOXES);
    let mut ours: Vec<String> = std::fs::read_to_string(&file).unwrap_or_default().lines().map(String::from).collect();
    let place = |sender: &str| format!(r"{SENDERS}\{sender}");
    if !hidden {
        for sender in &ours {
            if value(root, &place(sender), BOX) == Some(0) {
                set_value(root, &place(sender), BOX, None)?;
            }
        }
        if file.exists() {
            std::fs::remove_file(&file)?;
        }
        return Ok(());
    }
    let new: Vec<String> = senders(root).into_iter().filter(|s| !URGENT.iter().any(|u| s.to_lowercase().starts_with(u)) && value(root, &place(s), BOX) != Some(0)).collect();
    if new.is_empty() {
        return Ok(());
    }
    ours.extend(new.iter().filter(|s| !ours.contains(s)).cloned().collect::<Vec<_>>());
    std::fs::write(&file, ours.join("\n"))?; // first, so that they can always be given back
    new.iter().try_for_each(|sender| set_value(root, &place(sender), BOX, Some(0)))
}

/// The keys of the programs that have sent notifications.
fn senders(root: &str) -> Vec<String> {
    let (mut key, mut found) = (HKEY::default(), vec![]);
    unsafe {
        if RegOpenKeyExW(HKEY_CURRENT_USER, &HSTRING::from(format!("{root}{SENDERS}")), None, KEY_READ, &mut key).is_ok() {
            loop {
                let (mut name, mut length) = ([0u16; 256], 256);
                if RegEnumKeyExW(key, found.len() as u32, Some(PWSTR(name.as_mut_ptr())), &mut length, None, None, None, None).is_err() {
                    break;
                }
                found.push(String::from_utf16_lossy(&name[..length as usize]));
            }
            _ = RegCloseKey(key);
        }
    }
    found
}

/// Makes open windows, such as File Explorer, change at once.
pub fn announce() {
    std::thread::spawn(|| unsafe {
        _ = SendMessageTimeoutW(HWND_BROADCAST, WM_SETTINGCHANGE, WPARAM(0), LPARAM(w!("ImmersiveColorSet").0 as isize), SMTO_ABORTIFHUNG, 1000, None);
    });
}

// ---------- text files ----------

const TEXT: &str = r"Software\Classes\Glimt.Text";
const TEXT_PROGRAMS: &str = r"Software\Classes\.txt\OpenWithProgids";

fn words(key: &str, name: &str) -> Option<String> {
    let mut buffer = [0u16; 1024];
    let mut size = size_of_val(&buffer) as u32;
    let result = unsafe { RegGetValueW(HKEY_CURRENT_USER, &HSTRING::from(key), &HSTRING::from(name), RRF_RT_REG_SZ, None, Some(buffer.as_mut_ptr() as *mut c_void), Some(&mut size)) };
    result.is_ok().then(|| String::from_utf16_lossy(&buffer[..(size as usize / 2).saturating_sub(1)]))
}

fn set_words(key: &str, name: &str, text: Option<&str>) -> Result<()> {
    let (key, name) = (HSTRING::from(key), HSTRING::from(name));
    unsafe {
        let Some(text) = text else {
            _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, &key, &name);
            return Ok(());
        };
        let text: Vec<u16> = text.encode_utf16().chain([0]).collect();
        RegSetKeyValueW(HKEY_CURRENT_USER, &key, &name, REG_SZ.0, Some(text.as_ptr() as *const c_void), size_of_val(&text[..]) as u32).ok()
    }
}

pub fn opens_text() -> bool {
    words(TEXT_PROGRAMS, "Glimt.Text").is_some()
}

/// Puts Glimt in the "Open with" menu for text files. The program that opens them by default stays the same.
pub fn open_text(wanted: bool) -> Result<()> {
    if wanted {
        let program = std::env::current_exe().map_err(|_| E_FAIL)?;
        set_words(TEXT, "", Some("Textdokument"))?;
        set_words(&format!(r"{TEXT}\Application"), "ApplicationName", Some("Glimt"))?;
        set_words(&format!(r"{TEXT}\shell\open\command"), "", Some(&format!("\"{}\" \"%1\"", program.display())))?;
        set_words(TEXT_PROGRAMS, "Glimt.Text", Some(""))?;
    } else {
        set_words(TEXT_PROGRAMS, "Glimt.Text", None)?;
        _ = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(TEXT)) };
    }
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) };
    Ok(())
}

// ---------- starting with Windows ----------

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

/// Not when it is switched off in the Task Manager or in Windows' own settings either, which leave the entry itself as it is.
pub fn starts() -> bool {
    words(RUN, "Glimt").is_some() && approved(REAL, "Glimt").is_none_or(|b| b[0] & 1 == 0)
}

pub fn set_starts(wanted: bool) -> Result<()> {
    let program = std::env::current_exe().map_err(|_| E_FAIL)?;
    set_words(RUN, "Glimt", wanted.then(|| format!("\"{}\"", program.display())).as_deref())?;
    if wanted { set_autostart(REAL, "Glimt", true) } else { Ok(()) } // switched off there it would still not start
}

pub fn hides_icons() -> bool {
    value(REAL, r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced", "HideIcons") == Some(1)
}

// ---------- Glimt's own lock screen ----------

/// Windows runs a screen saver on a desktop of its own and asks for the code afterwards, so Glimt never sees the code.
const DESKTOP: &str = r"Control Panel\Desktop";
const SAVER: [&str; 4] = ["SCRNSAVE.EXE", "ScreenSaveActive", "ScreenSaveTimeOut", "ScreenSaverIsSecure"];
const SAVER_BEFORE: &str = "saver-before.txt";
const SAVER_FILE: &str = "Glimt.scr";

pub fn own_lock(folder: &Path) -> bool {
    words(DESKTOP, SAVER[0]).is_some_and(|file| Path::new(&file) == folder.join(SAVER_FILE)) && words(DESKTOP, SAVER[3]).as_deref() == Some("1")
}

/// A copy in Glimt's own folder, so that it works wherever Glimt itself lies.
pub fn copy_saver(folder: &Path) -> std::io::Result<()> {
    std::fs::copy(std::env::current_exe()?, folder.join(SAVER_FILE)).map(|_| ())
}

pub fn set_own_lock(folder: &Path, wanted: bool) -> Result<()> {
    let before = folder.join(SAVER_BEFORE);
    if wanted {
        copy_saver(folder).map_err(|_| E_ACCESSDENIED)?;
        if !own_lock(folder) {
            let now: Vec<String> = SAVER.iter().map(|name| words(DESKTOP, name).unwrap_or("-".into())).collect();
            std::fs::write(&before, now.join("\n")).map_err(|_| E_ACCESSDENIED)?;
        }
        let minutes = words(DESKTOP, SAVER[2]).filter(|t| t.parse::<u32>().is_ok_and(|t| t >= 60)).unwrap_or("300".into());
        set_saver(&[&folder.join(SAVER_FILE).to_string_lossy(), "1", &minutes, "1"])
    } else {
        let old = std::fs::read_to_string(&before).unwrap_or("-\n-\n-\n-".into());
        set_saver(&old.split('\n').collect::<Vec<_>>())?;
        _ = std::fs::remove_file(before);
        Ok(())
    }
}

fn set_saver(values: &[&str]) -> Result<()> {
    let [file, active, time, secure] = values else { return Err(E_INVALIDARG.into()) };
    let number = |text: &str, usual| text.parse().unwrap_or(usual);
    unsafe {
        // Windows reads these once and has to be told. It also saves them.
        let tell = SPIF_UPDATEINIFILE | SPIF_SENDCHANGE;
        SystemParametersInfoW(SPI_SETSCREENSAVETIMEOUT, number(time, 0), None, tell)?;
        SystemParametersInfoW(SPI_SETSCREENSAVESECURE, number(secure, 0), None, tell)?;
        SystemParametersInfoW(SPI_SETSCREENSAVEACTIVE, if *file == "-" { 0 } else { number(active, 1) }, None, tell)?;
    }
    for (name, text) in SAVER.iter().zip([file, active, time, secure]) {
        set_words(DESKTOP, name, (*text != "-").then_some(*text))?;
    }
    Ok(())
}

const SC_SCREENSAVE: usize = 0xF140;

/// Shows Glimt's lock screen, or the one of Windows if that does not start, so the computer is never left open.
fn lock(own: bool) {
    unsafe {
        if own && PostMessageW(Some(GetDesktopWindow()), WM_SYSCOMMAND, WPARAM(SC_SCREENSAVE), LPARAM(0)).is_ok() {
            for _ in 0..20 {
                std::thread::sleep(std::time::Duration::from_millis(100));
                let mut runs = windows::core::BOOL(0);
                _ = SystemParametersInfoW(SPI_GETSCREENSAVERRUNNING, 0, Some(&mut runs as *mut _ as *mut c_void), Default::default());
                if runs.as_bool() {
                    return;
                }
            }
        }
        _ = LockWorkStation();
    }
}

// ---------- leaving ----------

/// Puts back everything Glimt has changed in Windows, and then throws its folder and shortcut in the recycle bin.
/// If something cannot be put back, the folder stays, because it holds the old values.
pub fn remove(folder: &Path, changed: &mut BTreeMap<String, Vec<Option<u32>>>, cleaned: &mut BTreeSet<String>) -> Result<()> {
    if cfg!(test) {
        return Err(E_ACCESSDENIED.into()); // a test never takes Glimt away from the computer
    }
    put_back(REAL, changed, cleaned)?;
    hide_boxes(REAL, folder, false)?;
    announce();
    _ = crate::pictures::leave(folder); // must not stand in the way of the rest
    if folder.join(LOCK_BEFORE).exists() {
        let process = std::process::Command::new(std::env::current_exe().map_err(|_| E_FAIL)?).arg("--lock-picture").arg(folder).arg("back").creation_flags(CREATE_NO_WINDOW.0).status();
        process.ok().filter(|code| code.success()).ok_or(E_FAIL)?;
    }
    if own_lock(folder) {
        set_own_lock(folder, false)?;
    }
    if opens_text() {
        open_text(false)?;
    }
    set_starts(false)?;
    let shortcut = Path::new(&std::env::var_os("APPDATA").unwrap_or_default()).join(r"Microsoft\Windows\Start Menu\Programs\Glimt.lnk");
    for path in [folder, &shortcut] {
        if path.exists() {
            recycle(path)?;
        }
    }
    Ok(())
}

pub fn recycle(path: &Path) -> Result<()> {
    let from: Vec<u16> = path.as_os_str().encode_wide().chain([0, 0]).collect(); // a list, so it ends twice
    let mut work = SHFILEOPSTRUCTW { wFunc: FO_DELETE, pFrom: PCWSTR(from.as_ptr()), fFlags: (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_SILENT | FOF_NOERRORUI).0 as u16, ..Default::default() };
    match unsafe { SHFileOperationW(&mut work) } {
        0 if !work.fAnyOperationsAborted.as_bool() => Ok(()),
        _ => Err(E_FAIL.into()),
    }
}

// ---------- power ----------

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Power {
    Lock,
    Sleep,
    Restart,
    Off,
}

pub fn power(power: Power, folder: &Path) {
    match power {
        Power::Lock => {
            let own = own_lock(folder);
            std::thread::spawn(move || lock(own));
        }
        Power::Sleep => {
            if may_shut_down().is_ok() {
                _ = unsafe { SetSuspendState(0, 0, 0) };
            }
        }
        // Without /f and with no delay, programs may still stop it to ask about unsaved work.
        Power::Restart | Power::Off => {
            let flag = if power == Power::Off { "/s" } else { "/r" };
            _ = std::process::Command::new(r"C:\Windows\System32\shutdown.exe").args([flag, "/t", "0"]).creation_flags(CREATE_NO_WINDOW.0).spawn();
        }
    }
}

/// Windows wants every program to ask for this right before it puts the computer to sleep.
fn may_shut_down() -> Result<()> {
    unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(GetCurrentProcess(), TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY, &mut token)?;
        let mut right = TOKEN_PRIVILEGES { PrivilegeCount: 1, ..Default::default() };
        right.Privileges[0].Attributes = SE_PRIVILEGE_ENABLED;
        let result = LookupPrivilegeValueW(None, SE_SHUTDOWN_NAME, &mut right.Privileges[0].Luid).and_then(|_| AdjustTokenPrivileges(token, false, Some(&right), 0, None, None));
        _ = CloseHandle(token);
        result
    }
}

// ---------- the lock screen ----------

/// The picture that was there before Glimt's, and on the next line whether Windows changed it every day.
pub const LOCK_BEFORE: &str = "lock-before.txt";
const ROTATING: &str = "RotatingLockScreenEnabled";

/// Windows answers with an address such as file:///C:/Windows/Web/a%20b.jpg.
fn lock_picture_now() -> Result<String> {
    let address = Uri::UnescapeComponent(&LockScreen::OriginalImageFile()?.Path()?)?.to_string_lossy();
    Ok(address.trim_start_matches('/').replace('/', "\\"))
}

/// Runs in a process of its own, because the graphics code would otherwise stay in memory.
/// Puts a scene on the lock screen, or without a scene the picture that was there before.
pub fn lock_picture(folder: &Path, scene: Option<usize>) -> Result<()> {
    _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let before = folder.join(LOCK_BEFORE);
    let picture = match scene {
        Some(scene) => {
            let picture = folder.join("lock.png");
            crate::wallpaper::save_picture(scene, &picture.to_string_lossy())?;
            if !before.exists() {
                let rotating = value(REAL, CONTENT, ROTATING).unwrap_or(0);
                std::fs::write(&before, format!("{}\n{rotating}", lock_picture_now()?)).map_err(|_| E_ACCESSDENIED)?;
            }
            picture.to_string_lossy().into_owned()
        }
        None => std::fs::read_to_string(&before).map_err(|_| ERROR_FILE_NOT_FOUND)?,
    };
    let (picture, rotating) = picture.split_once('\n').unwrap_or((&picture, "0"));
    LockScreen::SetImageFileAsync(&StorageFile::GetFileFromPathAsync(&HSTRING::from(picture))?.join()?)?.join()?;
    if scene.is_none() {
        if rotating == "1" {
            set_value(REAL, CONTENT, ROTATING, Some(1))?; // Windows turned it off when the picture was set
        }
        _ = std::fs::remove_file(&before);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::logic::TWEAKS;

    /// Only times and a count are printed, never what a notification says or who sent it.
    #[test]
    #[ignore = "only measures"]
    fn what_asking_for_notifications_costs() {
        fn timed<R>(times: &mut Vec<f32>, run: impl FnOnce() -> R) -> R {
            let at = std::time::Instant::now();
            let result = run();
            times.push(at.elapsed().as_secs_f32() * 1000.0);
            result
        }
        // Processor time of the whole test program, in thousandths of a second.
        fn processor() -> f32 {
            let (mut start, mut end, mut kernel, mut user) = Default::default();
            _ = unsafe { windows::Win32::System::Threading::GetProcessTimes(GetCurrentProcess(), &mut start, &mut end, &mut kernel, &mut user) };
            let part = |t: FILETIME| ((t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64) as f32 / 10_000.0;
            part(kernel) + part(user)
        }
        fn show(name: &str, mut times: Vec<f32>) {
            times.sort_by(f32::total_cmp);
            println!("{name}: {:.2} ms, at most {:.2} ms", times[times.len() / 2], times[times.len() - 1]);
        }
        let com = || _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        // As before: a new thread each time.
        let (mut turns, mut known, used) = (vec![], vec![], processor());
        for _ in 0..20 {
            known = timed(&mut turns, || {
                let known = known.clone();
                std::thread::spawn(move || {
                    com();
                    notices(&mut None, &known)
                }).join().unwrap()
            }).unwrap_or_default();
        }
        println!("{} notifications", known.len());
        show("a new thread for each turn", turns);
        println!("  processor for each turn: {:.1} ms", (processor() - used) / 20.0);
        // As now: one thread that keeps its listener.
        let known_now = known.clone();
        std::thread::spawn(move || {
            com();
            let (mut turns, mut kept, used) = (vec![], None, processor());
            for _ in 0..20 {
                _ = timed(&mut turns, || notices(&mut kept, &known_now));
            }
            show("one thread that keeps its listener", turns);
            println!("  processor for each turn: {:.1} ms", (processor() - used) / 20.0);
        }).join().unwrap();
        std::thread::spawn(move || {
            com();
            let (mut listener_new, mut access, mut get, mut whole, mut radios_new) = (vec![], vec![], vec![], vec![], vec![]);
            for _ in 0..20 {
                _ = timed(&mut listener_new, UserNotificationListener::Current);
            }
            let listener = UserNotificationListener::Current().unwrap();
            for _ in 0..20 {
                let allowed = timed(&mut access, || listener.GetAccessStatus());
                let got = timed(&mut get, || listener.GetNotificationsAsync(NotificationKinds::Toast).and_then(|a| a.join()));
                _ = timed(&mut whole, || {
                    let time = unsafe { GetSystemTimeAsFileTime() };
                    let now = ((time.dwHighDateTime as i64) << 32) | time.dwLowDateTime as i64;
                    listener.GetAccessStatus().and_then(|_| listener.GetNotificationsAsync(NotificationKinds::Toast)?.join()).map(|all| all.into_iter().filter_map(|n| read(&n, now, &known).ok()).count())
                });
                if allowed != Ok(UserNotificationListenerAccessStatus::Allowed) || got.is_err() {
                    println!("Windows does not let this program read notifications");
                    break;
                }
            }
            for _ in 0..20 {
                timed(&mut radios_new, || (radios(RadioKind::WiFi).map(|r| r.first().map(|r| r.State())), radios(RadioKind::Bluetooth).map(|r| r.first().map(|r| r.State()))).0.is_ok());
            }
            show("Current alone", listener_new);
            show("GetAccessStatus alone", access);
            show("GetNotificationsAsync alone", get);
            show("a turn with the listener kept", whole);
            show("the radios of Job::Look", radios_new);
        }).join().unwrap();
    }

    #[test]
    fn a_notification_that_only_got_older_is_the_same() {
        let notice = |id, title: &str, age: &str| Notice { id, ..Notice::made_up("Discord", title, "", age) };
        let report = |notices| Report { allowed: true, notices, ..Default::default() };
        let now = report(vec![notice(2, "a", NOW), notice(1, "b", "1 min")]);
        assert!(now.same_but_ages(&report(vec![notice(2, "a", "1 min"), notice(1, "b", "2 min")])));
        for other in [vec![notice(3, "a", NOW), notice(1, "b", "1 min")], vec![notice(2, "c", NOW), notice(1, "b", "1 min")], vec![notice(1, "b", "1 min"), notice(2, "a", NOW)], vec![notice(2, "a", NOW)]] {
            assert!(!now.same_but_ages(&report(other)));
        }
        assert!(!now.same_but_ages(&Report { wifi: Some(true), ..now.clone() }) && !now.same_but_ages(&Report { allowed: false, ..now.clone() }));
    }

    #[test]
    fn a_listen_that_waits_is_dropped_for_the_next() {
        let mut waiting: VecDeque<(Job, u8)> = [(Job::Listen, 1), (Job::Wifi(true), 2), (Job::Listen, 3), (Job::Look, 4)].into_iter().collect();
        assert_eq!(std::iter::from_fn(|| next(&mut waiting)).map(|job| job.1).collect::<Vec<_>>(), [2, 3, 4]);
    }

    #[test]
    fn only_new_notifications_are_news() {
        let notice = |id, age: &str| Notice { id, ..Notice::made_up("Discord", "Hej", "", age) };
        let report = |allowed, notices| Report { allowed, notices, ..Default::default() };
        let now = report(true, vec![notice(3, NOW), notice(2, NOW), notice(1, "5 min")]);
        assert_eq!(now.news(&report(true, vec![notice(2, NOW)])).map(|n| n.id), Some(3));
        assert!(now.news(&now).is_none() && now.news(&report(true, vec![notice(3, NOW), notice(2, NOW)])).is_none(), "the old one is no news");
        assert!(now.news(&report(false, vec![])).is_none(), "everything looks new after Windows has refused");
        assert_eq!(now.since(&report(true, vec![notice(1, "1 min")])).iter().map(|n| n.id).collect::<Vec<_>>(), [3, 2]);
        assert!(now.since(&now).is_empty() && now.since(&report(false, vec![])).is_empty());
    }

    /// Looks only. Prints how many and how long it took, never what they say.
    #[test]
    fn listens_quickly() {
        _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let mut listener = None;
        let known = notices(&mut listener, &[]).unwrap_or_default();
        let began = std::time::Instant::now();
        let found = notices(&mut listener, &known).map(|n| n.len());
        println!("notifications {found:?} in {:?}", began.elapsed());
    }

    /// Looks only. Without this path the earlier picture could not be put back.
    #[test]
    fn the_picture_on_the_lock_screen_is_found() {
        _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let now = match lock_picture_now() {
            Ok(now) => now,
            Err(error) if error.code().is_ok() => return println!("Windows does not say which picture it has"),
            Err(error) => panic!("{error}"),
        };
        println!("lock screen: {now}");
        assert!(Path::new(&now).is_file(), "{now}");
        StorageFile::GetFileFromPathAsync(&HSTRING::from(now)).unwrap().join().unwrap();
    }

    /// Uses a corner of the registry that only this test knows, so no setting of Windows changes.
    #[test]
    fn a_setting_comes_back_exactly_as_it_was() {
        const ROOT: &str = r"Software\GlimtTest\";
        let clear = || _ = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, w!(r"Software\GlimtTest")) };
        clear();
        for tweak in &TWEAKS {
            let (key, name, _) = tweak.values[0];
            set_value(ROOT, key, name, Some(2)).unwrap(); // the others do not exist
            assert!(!is_on(ROOT, tweak));
            let before = turn_on(ROOT, tweak).unwrap();
            assert!(is_on(ROOT, tweak));
            turn_off(ROOT, tweak, Some(&before)).unwrap();
            assert_eq!(values(ROOT, tweak).unwrap(), before, "{}", tweak.id);
            assert_eq!(before[0], Some(2));
            assert!(before[1..].iter().all(Option::is_none));
            turn_on(ROOT, tweak).unwrap();
            turn_off(ROOT, tweak, None).unwrap();
            assert!(!is_on(ROOT, tweak));
        }
        clear();
    }

    #[test]
    fn a_value_of_another_type_is_left_alone() {
        const ROOT: &str = r"Software\GlimtTestType\";
        let clear = || _ = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, w!(r"Software\GlimtTestType")) };
        clear();
        let ask = TWEAKS.iter().find(|t| t.id == "ask").unwrap();
        let (key, name, _) = ask.values[1];
        set_words(&format!("{ROOT}{key}"), name, Some("6048000000000")).unwrap();
        assert!(values(ROOT, ask).is_err() && !is_on(ROOT, ask));
        assert!(turn_on(ROOT, ask).is_err());
        let (first, number, _) = ask.values[0];
        assert_eq!(value(ROOT, first, number), None, "refused before anything was written");
        assert_eq!(words(&format!("{ROOT}{key}"), name).as_deref(), Some("6048000000000"));
        clear();
    }

    #[test]
    fn of_the_two_for_offers_only_one_is_written() {
        const ROOT: &str = r"Software\GlimtTestOffers\";
        let clear = || _ = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, w!(r"Software\GlimtTestOffers")) };
        clear();
        let offers = TWEAKS.iter().find(|t| t.id == "offers").unwrap();
        let [(key, old, _), (_, new, _)] = [offers.values[0], offers.values[1]];
        let before = turn_on(ROOT, offers).unwrap();
        assert_eq!((value(ROOT, key, old), value(ROOT, key, new), &before), (Some(0), None, &vec![None, None]));
        turn_off(ROOT, offers, Some(&before)).unwrap();
        assert_eq!((value(ROOT, key, old), value(ROOT, key, new)), (None, None));
        set_value(ROOT, key, new, Some(1)).unwrap();
        set_value(ROOT, key, old, Some(1)).unwrap();
        let before = turn_on(ROOT, offers).unwrap();
        assert_eq!((value(ROOT, key, old), value(ROOT, key, new)), (Some(1), Some(0)));
        set_value(ROOT, key, old, Some(0)).unwrap(); // somebody else
        turn_off(ROOT, offers, Some(&before)).unwrap();
        assert_eq!((value(ROOT, key, old), value(ROOT, key, new)), (Some(1), Some(1)), "both as they were");
        // With nothing saved for the newer one, what Windows has added since is left.
        turn_off(ROOT, offers, Some(&vec![Some(0), None])).unwrap();
        assert_eq!((value(ROOT, key, old), value(ROOT, key, new)), (Some(0), Some(1)));
        clear();
    }

    #[test]
    fn a_start_up_program_is_switched_as_task_manager_does_it_and_comes_back() {
        const ROOT: &str = r"Software\GlimtTestStarts\";
        let clear = || _ = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, w!(r"Software\GlimtTestStarts")) };
        clear();
        assert_eq!(autostarts(ROOT).map(|all| all.len()), Some(0), "no list is an empty one");
        let run = format!("{ROOT}{RUN}");
        set_words(&run, "Glimt", Some("glimt.exe")).unwrap();
        set_words(&run, "Sak", Some("\"C:\\sak.exe\" /tyst")).unwrap();
        set_words(&run, "Lång", Some(&"x".repeat(5000))).unwrap(); // too long to read, and left out
        let autostarts = |root| autostarts(root).unwrap();
        let listed = autostarts(ROOT);
        assert_eq!(listed.iter().map(|a| (a.name.as_str(), a.command.as_str(), a.on)).collect::<Vec<_>>(), [("Sak", "\"C:\\sak.exe\" /tyst", true)]);
        set_autostart(ROOT, "Sak", true).unwrap();
        assert_eq!(approved(ROOT, "Sak"), None, "nothing to clear");
        set_autostart(ROOT, "Sak", false).unwrap();
        let off = approved(ROOT, "Sak").unwrap();
        assert!(off[0] == 3 && off[4..] != [0; 8] && !autostarts(ROOT)[0].on);
        set_autostart(ROOT, "Sak", true).unwrap();
        let on = approved(ROOT, "Sak").unwrap();
        assert!(on[0] == 2 && on[1..] == off[1..] && autostarts(ROOT)[0].on);

        // Everything at once, as when Glimt is removed.
        let ads = TWEAKS.iter().find(|t| t.id == "adid").unwrap();
        let mut before = BTreeMap::from([(ads.id.to_string(), turn_on(ROOT, ads).unwrap())]);
        set_autostart(ROOT, "Sak", false).unwrap();
        let mut cleaned = BTreeSet::from(["start Sak".to_string(), "app X".into(), "sleep".into()]);
        put_back(ROOT, &mut before, &mut cleaned).unwrap();
        assert!(!is_on(ROOT, ads) && autostarts(ROOT)[0].on && before.is_empty());
        assert_eq!(cleaned, BTreeSet::from(["app X".to_string(), "sleep".into()]));
        clear();
    }

    #[test]
    fn the_boxes_of_windows_come_back() {
        const ROOT: &str = r"Software\GlimtTestBoxes\";
        let clear = || _ = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, w!(r"Software\GlimtTestBoxes")) };
        clear();
        let folder = std::env::temp_dir().join(format!("glimt-rutor-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let place = |sender: &str| format!(r"{SENDERS}\{sender}");
        let all = ["Discord", "Own choice", "Microsoft.WindowsAlarms_8wekyb3d8bbwe!App"];
        let now = || all.map(|s| value(ROOT, &place(s), BOX));
        all.iter().for_each(|s| set_value(ROOT, &place(s), "Enabled", Some(1)).unwrap());
        set_value(ROOT, &place(all[1]), BOX, Some(0)).unwrap(); // the user turned this one off
        hide_boxes(ROOT, &folder, true).unwrap();
        assert_eq!(now(), [Some(0), Some(0), None], "an alarm keeps its box");
        set_value(ROOT, &place("New"), "Enabled", Some(1)).unwrap();
        hide_boxes(ROOT, &folder, true).unwrap();
        assert_eq!(value(ROOT, &place("New"), BOX), Some(0));
        hide_boxes(ROOT, &folder, false).unwrap();
        assert_eq!(now(), [None, Some(0), None], "what the user chose stays");
        assert!(value(ROOT, &place("New"), BOX).is_none() && !folder.join(BOXES).exists());
        hide_boxes(ROOT, &folder, false).unwrap(); // nothing to do
        clear();
        _ = std::fs::remove_dir_all(folder);
    }

    /// Only looks. Switching a radio here could cut the user's connection.
    #[test]
    fn looking_at_radios_and_notifications_works() {
        _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let report = look(&mut None);
        println!("wifi {:?}, bluetooth {:?}, notifications allowed {} ({})", report.wifi, report.bluetooth, report.allowed, report.notices.len());
        println!("may switch radios: {:?}", Radio::RequestAccessAsync().and_then(|r| r.join()));
        may_shut_down().unwrap();
        assert_eq!([age(0), age(59), age(61), age(3000)], ["nu", "59 min", "1 h", "2 d"]);
    }
}
