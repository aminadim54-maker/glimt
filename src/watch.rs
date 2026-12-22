//! The Discord watch: every program that reads where Discord keeps its login on this computer.
//! Nothing can stop a program of the same user from reading the files, but Windows itself notes each read once the files are audited,
//! so a thief that is done in a millisecond is seen too. Turning the watch on and off needs an administrator once.
//!
//! What runs as an administrator afterwards is only Windows' own wevtutil, from a task of Windows, which copies those notes
//! into a folder under Program Files that only an administrator can change. Glimt reads them from there.

use crate::lang::t;
use crate::view::Reader;
use std::collections::HashMap;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use windows::Win32::Foundation::{CloseHandle, HANDLE, HLOCAL, LocalFree, WAIT_OBJECT_0};
use windows::Win32::Security::Authentication::Identity::{AUDIT_POLICY_INFORMATION, AuditFree, AuditQuerySystemPolicy, AuditSetSystemPolicy};
use windows::Win32::Security::Authorization::{ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, SE_FILE_OBJECT, SetNamedSecurityInfoW};
use windows::Win32::Security::*;
use windows::Win32::System::EventLog::{EVT_HANDLE, EvtClose, EvtNext, EvtQuery, EvtRender};
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Shell::{SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW};
use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;
use windows::core::{GUID, HSTRING, PCWSTR, PWSTR, w};

/// The task of Windows that copies the notes.
const TASK: &str = "Glimt Discord";
/// The part of the audit policy that is about files.
const FILE_SYSTEM: GUID = GUID::from_u128(0x0CCE921D_69AE_11D9_BED3_505054503030);
const KINDS: [&str; 3] = ["discord", "discordptb", "discordcanary"];

/// Where the notes and what the watch changed are kept, which only an administrator can change.
/// Asked of Windows, for any program can change the environment that Glimt gets as an administrator.
fn folder() -> PathBuf {
    PathBuf::from(crate::trust::known_folder("{6D809377-6AF0-444B-8957-A3773F02200E}").unwrap_or_else(|| r"C:\Program Files".into())).join("Glimt")
}

/// The notes of the last day, copied by the task.
pub fn log() -> PathBuf {
    folder().join("discord.evtx")
}

/// What the watch changed: whether Windows noted reads of files before, and then the watched files, one on each line.
fn changed() -> PathBuf {
    folder().join("discord.txt")
}

pub fn on() -> bool {
    changed().is_file()
}

/// The watched files, as they are written in the notes.
pub fn watched() -> Vec<String> {
    std::fs::read_to_string(changed()).unwrap_or_default().lines().skip(1).filter(|l| allowed(l)).map(str::to_lowercase).collect()
}

/// Discord's login of this user: the folder with the token and the file with its key, for each kind of Discord there is.
pub fn targets() -> Vec<PathBuf> {
    let Some(roaming) = std::env::var_os("APPDATA").map(PathBuf::from) else { return vec![] };
    KINDS.iter().flat_map(|kind| [roaming.join(kind).join(r"Local Storage\leveldb"), roaming.join(kind).join("Local State")]).filter(|p| p.exists()).collect()
}

/// Only Discord's own login may be audited, whatever an administrator is asked to do.
fn allowed(path: &str) -> bool {
    let path = path.to_lowercase();
    let Some((home, rest)) = path.split_once(r"\appdata\roaming\") else { return false };
    let Some((kind, file)) = rest.split_once('\\') else { return false };
    home.len() > 3 && home.as_bytes()[1..3] == *b":\\" && !path.contains("..") && !path.contains('"') && KINDS.contains(&kind) && (file == r"local storage\leveldb" || file == "local state")
}

fn sid_ok(sid: &str) -> bool {
    sid.starts_with("S-1-5-21-") && sid.len() < 80 && sid[2..].chars().all(|c| c.is_ascii_digit() || c == '-')
}

/// The user that Glimt runs as, such as S-1-5-21-…
pub fn user() -> Option<String> {
    unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).ok()?;
        let mut size = 0;
        _ = GetTokenInformation(token, TokenUser, None, 0, &mut size);
        let mut buffer = vec![0u8; size as usize];
        let read = GetTokenInformation(token, TokenUser, Some(buffer.as_mut_ptr() as _), size, &mut size);
        _ = CloseHandle(token);
        read.ok()?;
        let mut text = PWSTR::null();
        ConvertSidToStringSidW((*(buffer.as_ptr() as *const TOKEN_USER)).User.Sid, &mut text).ok()?;
        let sid = text.to_string().ok();
        LocalFree(Some(HLOCAL(text.0 as _)));
        sid
    }
}

/// Asks for an administrator and turns the watch on or off. Err(1223) when the user said no.
pub fn elevate(on: bool) -> Result<(), u32> {
    if cfg!(test) {
        return Err(1223); // a test never asks for an administrator
    }
    let arguments = match on {
        true => format!("--discord-watch on {} {}", user().ok_or(1u32)?, targets().iter().map(|t| format!("\"{}\"", t.display())).collect::<Vec<_>>().join(" ")),
        false => "--discord-watch off".into(),
    };
    let (exe, arguments) = (HSTRING::from(std::env::current_exe().map_err(|_| 1u32)?.as_os_str()), HSTRING::from(arguments));
    let mut run = SHELLEXECUTEINFOW { cbSize: size_of::<SHELLEXECUTEINFOW>() as u32, fMask: SEE_MASK_NOCLOSEPROCESS, lpVerb: w!("runas"), lpFile: PCWSTR(exe.as_ptr()), lpParameters: PCWSTR(arguments.as_ptr()), nShow: SW_HIDE.0, ..Default::default() };
    unsafe {
        ShellExecuteExW(&mut run).map_err(|e| (e.code().0 & 0xFFFF) as u32)?;
        let mut code = 1;
        if WaitForSingleObject(run.hProcess, INFINITE) == WAIT_OBJECT_0 {
            _ = GetExitCodeProcess(run.hProcess, &mut code);
        }
        _ = CloseHandle(run.hProcess);
        if code == 0 { Ok(()) } else { Err(code) }
    }
}

/// As an administrator: `on <user> <files…>` or `off`. Answers 0 when all went well.
pub fn run(arguments: &[String]) -> i32 {
    match arguments {
        [what, user, files @ ..] if what == "on" && sid_ok(user) && !files.is_empty() && files.iter().all(|f| allowed(f)) => start(user, files),
        [what] if what == "off" => stop(),
        _ => 2,
    }
}

fn start(user: &str, files: &[String]) -> i32 {
    if !privilege() || std::fs::create_dir_all(folder()).is_err() {
        return 3;
    }
    // Turned on again: what was before the first time is kept.
    let before = std::fs::read_to_string(changed()).ok().and_then(|t| t.lines().next().map(|l| l == "before 1")).unwrap_or_else(|| policy() & 1 != 0);
    let list = std::iter::once(format!("before {}", before as u8)).chain(files.iter().cloned()).collect::<Vec<_>>().join("\n");
    if std::fs::write(changed(), list).is_err() || !set_policy(policy() | 1) {
        return 4;
    }
    if !files.iter().all(|file| audit(Path::new(file), true)) {
        return 5;
    }
    let task = folder().join("task.xml");
    let text: Vec<u8> = [0xFEFFu16].into_iter().chain(task_xml(user).encode_utf16()).flat_map(u16::to_le_bytes).collect();
    let made = std::fs::write(&task, text).is_ok() && quiet("schtasks.exe", &["/create", "/tn", TASK, "/xml", &task.to_string_lossy(), "/f"]);
    _ = std::fs::remove_file(&task);
    if !made {
        return 6;
    }
    quiet("schtasks.exe", &["/run", "/tn", TASK]); // the notes so far
    0
}

fn stop() -> i32 {
    if !privilege() {
        return 3;
    }
    quiet("schtasks.exe", &["/delete", "/tn", TASK, "/f"]);
    let text = std::fs::read_to_string(changed()).unwrap_or_default();
    for file in text.lines().skip(1).filter(|l| allowed(l)) {
        audit(Path::new(file), false);
    }
    if text.lines().next() == Some("before 0") {
        set_policy(policy() & !1);
    }
    match std::fs::remove_dir_all(folder()) {
        Ok(()) => 0,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => 0,
        Err(_) => 7,
    }
}

/// The task: some seconds after a read is noted, wevtutil copies the reads of the user's files of the last day.
fn task_xml(user: &str) -> String {
    let mine = format!("*[EventData[Data[@Name='SubjectUserSid']='{user}']]");
    let trigger = format!("<QueryList><Query Id=\"0\" Path=\"Security\"><Select Path=\"Security\">*[System[EventID=4663]] and {mine}</Select></Query></QueryList>");
    let copy = format!("epl Security \"{}\" \"/q:*[System[(EventID=4663) and TimeCreated[timediff(@SystemTime) <= 86400000]]] and {mine}\" /ow:true", log().display());
    let escape = |s: &str| s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;");
    format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo><Description>Glimt: copies the notes of programs that read Discord's login, so that Glimt can show them.</Description></RegistrationInfo>
  <Triggers><EventTrigger><Enabled>true</Enabled><Subscription>{}</Subscription><Delay>PT3S</Delay></EventTrigger></Triggers>
  <Principals><Principal id="System"><UserId>S-1-5-18</UserId><RunLevel>HighestAvailable</RunLevel></Principal></Principals>
  <Settings><MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy><DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries><StopIfGoingOnBatteries>false</StopIfGoingOnBatteries><ExecutionTimeLimit>PT1M</ExecutionTimeLimit><Hidden>true</Hidden></Settings>
  <Actions Context="System"><Exec><Command>C:\Windows\System32\wevtutil.exe</Command><Arguments>{}</Arguments></Exec></Actions>
</Task>"#,
        escape(&trigger),
        escape(&copy)
    )
}

/// One of Windows' own programs. By its name alone it would be looked for beside Glimt first, where any program can put another one.
fn quiet(program: &str, arguments: &[&str]) -> bool {
    let Some(folder) = crate::clean::system_directory() else { return false };
    std::process::Command::new(folder.join(program)).args(arguments).creation_flags(CREATE_NO_WINDOW.0).status().is_ok_and(|s| s.success())
}

/// Reading and changing the audit needs this right, which an administrator has but must take up.
fn privilege() -> bool {
    unsafe {
        let mut token = HANDLE::default();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY, &mut token).is_err() {
            return false;
        }
        let mut wanted = TOKEN_PRIVILEGES { PrivilegeCount: 1, ..Default::default() };
        wanted.Privileges[0].Attributes = SE_PRIVILEGE_ENABLED;
        let taken = LookupPrivilegeValueW(None, SE_SECURITY_NAME, &mut wanted.Privileges[0].Luid).is_ok()
            && AdjustTokenPrivileges(token, false, Some(&wanted), 0, None, None).is_ok()
            && windows::Win32::Foundation::GetLastError().is_ok();
        _ = CloseHandle(token);
        taken
    }
}

/// How Windows notes the use of files: 1 for what was allowed, 2 for what was refused.
fn policy() -> u32 {
    unsafe {
        let mut found = std::ptr::null_mut();
        if AuditQuerySystemPolicy(&[FILE_SYSTEM], &mut found) == 0 || found.is_null() {
            return 0;
        }
        let flags = (*found).AuditingInformation;
        AuditFree(found as _);
        flags & 3
    }
}

fn set_policy(flags: u32) -> bool {
    const NONE: u32 = 4;
    unsafe { AuditSetSystemPolicy(&[AUDIT_POLICY_INFORMATION { AuditSubCategoryGuid: FILE_SYSTEM, AuditingInformation: if flags & 3 == 0 { NONE } else { flags & 3 }, AuditCategoryGuid: GUID::zeroed() }]) != 0 }
}

/// Windows notes each program that reads the file, or each file in the folder, or stops doing it.
fn audit(path: &Path, on: bool) -> bool {
    // Read data, by anyone, noted when it was allowed. A folder: only the files in it, not the folder itself.
    let text = match (on, path.is_dir()) {
        (true, true) => "S:(AU;SAOIIO;0x1;;;WD)",
        (true, false) => "S:(AU;SA;0x1;;;WD)",
        (false, _) => "S:",
    };
    unsafe {
        let mut described = PSECURITY_DESCRIPTOR::default();
        if ConvertStringSecurityDescriptorToSecurityDescriptorW(&HSTRING::from(text), 1, &mut described, None).is_err() {
            return false;
        }
        let (mut present, mut defaulted, mut list) = (false.into(), false.into(), std::ptr::null_mut());
        let set = GetSecurityDescriptorSacl(described, &mut present, &mut list, &mut defaulted).is_ok()
            && SetNamedSecurityInfoW(&HSTRING::from(path.as_os_str()), SE_FILE_OBJECT, SACL_SECURITY_INFORMATION | UNPROTECTED_SACL_SECURITY_INFORMATION, None, None, None, Some(list)).is_ok();
        LocalFree(Some(HLOCAL(described.0)));
        set
    }
}

/// Now in UTC, written as the notes write their time.
pub fn now() -> String {
    let now = unsafe { windows::Win32::System::SystemInformation::GetSystemTime() };
    format!("{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.0000000Z", now.wYear, now.wMonth, now.wDay, now.wHour, now.wMinute, now.wSecond)
}

/// A program that read Discord's login, as noted.
#[derive(Clone, Debug, PartialEq)]
pub struct Read {
    /// UTC, as 2026-12-17T18:30:00.1234567Z, so that later is larger.
    pub time: String,
    pub program: String,
    pub file: String,
    /// The process that read, while it may still run.
    pub process: u32,
}

/// Reads the notes each time they have changed, for as long as the watch is on. Gives everybody who has read, what to tell about it and the time of the latest read,
/// which is written to `file` too, so that nothing is told twice. For a thread of its own: the disk and the signatures can take seconds.
pub fn follow(mut since: String, file: &Path, mut found: impl FnMut(Vec<Reader>, String, String)) {
    let (mut seen, mut known) = (None, HashMap::new());
    while on() {
        let changed = std::fs::metadata(log()).and_then(|m| m.modified()).ok();
        if changed.is_some() && changed != seen {
            seen = changed;
            let discord = |program: &str| *known.entry(program.to_lowercase()).or_insert_with(|| is_discord(program));
            let (readers, told) = readers(reads(&watched()), &since, discord, |read| end(read.process, &read.program));
            let latest = readers.iter().map(|r| r.time.clone()).max().unwrap_or_default().max(since.clone());
            if latest != since {
                _ = std::fs::write(file, &latest);
                since = latest;
            }
            found(readers, told, since.clone());
        }
        std::thread::sleep(std::time::Duration::from_secs(1));
    }
}

/// The programs that have read, strangers first and then the latest first, and what to tell about the strangers that have read after `since`. Those are ended.
fn readers(reads: Vec<Read>, since: &str, mut discord: impl FnMut(&str) -> bool, mut end: impl FnMut(&Read) -> bool) -> (Vec<Reader>, String) {
    let (mut readers, mut stopped): (Vec<Reader>, Vec<String>) = (vec![], vec![]);
    for read in reads {
        let discord = discord(&read.program);
        // Ended at once, before it can send away what it read.
        if !discord && *read.time > *since && end(&read) {
            stopped.push(read.program.clone());
        }
        match readers.iter_mut().find(|r| r.program.eq_ignore_ascii_case(&read.program)) {
            Some(reader) => {
                reader.count += 1;
                reader.time = reader.time.clone().max(read.time);
            }
            None => readers.push(Reader { program: read.program, time: read.time, count: 1, discord }),
        }
    }
    readers.sort_by(|a, b| a.discord.cmp(&b.discord).then(b.time.cmp(&a.time)));
    let told = readers.iter().filter(|r| !r.discord && *r.time > *since).map(|r| {
        let what = if stopped.iter().any(|s| s.eq_ignore_ascii_case(&r.program)) { t("stängdes") } else { t("körs kanske fortfarande") };
        format!("{} ({what})\n{}", r.name(), r.program)
    }).collect::<Vec<_>>().join("\n\n");
    (readers, told)
}

/// The reads in the notes that the task copied, of the watched files only.
fn reads(watched: &[String]) -> Vec<Read> {
    notes(&log()).iter().filter_map(|note| parse(note, watched)).collect()
}

/// Every note in a file of notes, as Windows writes it.
fn notes(file: &Path) -> Vec<String> {
    let mut found = vec![];
    unsafe {
        const FILE_PATH: u32 = 2;
        const XML: u32 = 1;
        let Ok(query) = EvtQuery(None, &HSTRING::from(file.as_os_str()), &HSTRING::from("*"), FILE_PATH) else { return found };
        let mut events = [0isize; 64];
        loop {
            let mut count = 0;
            if EvtNext(query, &mut events, 0, 0, &mut count).is_err() {
                break;
            }
            for &event in &events[..count as usize] {
                let mut text = vec![0u16; 4096];
                let mut used = 0;
                // A longer note says how much room it needs.
                for _ in 0..2 {
                    if EvtRender(None, EVT_HANDLE(event), XML, (text.len() * 2) as u32, Some(text.as_mut_ptr() as _), &mut used, &mut 0).is_ok() {
                        found.push(String::from_utf16_lossy(&text[..(used as usize / 2).saturating_sub(1)]));
                        break;
                    }
                    text.resize(used as usize / 2 + 1, 0);
                }
                _ = EvtClose(EVT_HANDLE(event));
            }
        }
        _ = EvtClose(query);
    }
    found
}

/// One note as Windows writes it, if it is a read of a watched file.
fn parse(xml: &str, watched: &[String]) -> Option<Read> {
    let data = |name: &str| {
        let start = xml.find(&format!("<Data Name='{name}'>"))? + name.len() + 14;
        let text = &xml[start..start + xml[start..].find("</Data>")?];
        Some(text.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&amp;", "&"))
    };
    let file = data("ObjectName")?;
    let lower = file.to_lowercase();
    if !watched.iter().any(|w| lower == *w || lower.starts_with(&format!("{w}\\"))) {
        return None;
    }
    let start = xml.find("SystemTime='")? + 12;
    let time = xml[start..start + xml[start..].find('\'')?].to_string();
    let process = u32::from_str_radix(data("ProcessId")?.trim_start_matches("0x"), 16).ok()?;
    Some(Read { time, program: data("ProcessName")?, file, process })
}

/// Ends the process that read, if it is still that program. Not one that runs as administrator, which Glimt cannot end.
pub fn end(process: u32, program: &str) -> bool {
    // shortcut: Explorer is never ended, since the desktop would go with it; it reads for thumbnails and search.
    if crate::sys::path_of_process(process).is_none_or(|p| !p.eq_ignore_ascii_case(program)) || program.to_lowercase().ends_with(r"\explorer.exe") || process == std::process::id() {
        return false;
    }
    unsafe {
        let Ok(handle) = OpenProcess(PROCESS_TERMINATE, false, process) else { return false };
        let ended = TerminateProcess(handle, 1).is_ok();
        _ = CloseHandle(handle);
        ended
    }
}

/// Whether the program is Discord itself: signed, and where Discord puts itself.
pub fn is_discord(program: &str) -> bool {
    let Some(local) = std::env::var_os("LOCALAPPDATA") else { return false };
    let place = program.to_lowercase();
    // shortcut: any valid signature counts, not only Discord's; check the publisher if a thief is ever found signed in that folder.
    KINDS.iter().any(|kind| place.starts_with(&format!("{}\\{kind}\\", local.to_string_lossy().to_lowercase()))) && crate::trust::signed(program)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stranger_is_ended_and_told_about_once() {
        let read = |time: &str, program: &str| Read { time: time.into(), program: program.into(), file: String::new(), process: 7 };
        let all = || vec![read("T10", r"C:\Discord.exe"), read("T11", r"C:\Nitro.exe"), read("T15", r"C:\nitro.exe"), read("T16", r"C:\Discord.exe"), read("T12", r"C:\Old.exe")];
        let discord = |program: &str| program.ends_with("Discord.exe");
        let mut ended = vec![];
        let (found, told) = readers(all(), "T12", discord, |read| { ended.push(read.time.clone()); true });
        assert_eq!(ended, ["T15"], "never Discord, and nobody for what has been told already");
        assert_eq!(found.iter().map(|r| (r.name(), r.count, &*r.time)).collect::<Vec<_>>(), [("Nitro.exe".to_string(), 2, "T15"), ("Old.exe".into(), 1, "T12"), ("Discord.exe".into(), 2, "T16")]);
        assert!(told.contains("Nitro.exe") && !told.contains("Old.exe") && !told.contains("Discord.exe"), "{told}");
        assert_ne!(told, readers(all(), "T12", discord, |_| false).1, "whether it was ended is told");
        assert!(readers(all(), "T16", discord, |read| panic!("{read:?}")).1.is_empty());
    }

    #[test]
    fn only_discords_login_is_watched_and_its_reads_are_read() {
        assert!(allowed(r"C:\Users\a\AppData\Roaming\discord\Local Storage\leveldb"));
        assert!(allowed(r"C:\Users\a\AppData\Roaming\discordcanary\Local State"));
        assert!(!allowed(r"C:\Windows\System32"));
        assert!(!allowed(r"C:\Users\a\AppData\Roaming\discord\..\..\Local State"));
        assert!(!allowed(r"C:\Users\a\AppData\Roaming\Microsoft\Local State"));
        assert!(!allowed(r"\\server\c$\Users\a\AppData\Roaming\discord\Local State"));
        assert!(sid_ok("S-1-5-21-1-2-3-1001") && !sid_ok("S-1-5-18") && !sid_ok("S-1-5-21-1 /f"));
        assert!(user().is_some_and(|u| sid_ok(&u)));
        assert_eq!(run(&["on".into(), "S-1-5-18".into(), r"C:\Windows".into()]), 2, "nothing is done for what is not allowed");
        assert_eq!(folder(), Path::new(&std::env::var("ProgramFiles").unwrap()).join("Glimt"), "Windows says the same folder as an environment that nobody has changed");

        let watched = vec![r"c:\users\a\appdata\roaming\discord\local storage\leveldb".to_string(), r"c:\users\a\appdata\roaming\discord\local state".to_string()];
        let note = |object: &str| format!("<Event><System><EventID>4663</EventID><TimeCreated SystemTime='2026-12-17T18:30:00.1234567Z'/></System><EventData><Data Name='SubjectUserSid'>S-1-5-21-1</Data><Data Name='ObjectName'>{object}</Data><Data Name='ProcessId'>0x1a2c</Data><Data Name='ProcessName'>C:\\Users\\a\\Downloads\\Free Nitro &amp; more.exe</Data></EventData></Event>");
        let read = parse(&note(r"C:\Users\a\AppData\Roaming\discord\Local Storage\leveldb\000005.ldb"), &watched).unwrap();
        assert_eq!(read.process, 0x1a2c);
        // Only the program that read is ended, and only while it runs.
        let mut child = std::process::Command::new("cmd.exe").args(["/c", "ping -n 30 127.0.0.1 >nul"]).spawn().unwrap();
        let cmd = crate::sys::path_of_process(child.id()).unwrap();
        assert!(!end(child.id(), r"C:\Users\a\Downloads\FreeNitro.exe"), "another program with the same number is left alone");
        assert!(end(child.id(), &cmd));
        assert!(!child.wait().unwrap().success());
        assert!(!end(child.id(), &cmd), "it has ended");
        assert_eq!(read, Read { time: "2026-12-17T18:30:00.1234567Z".into(), program: r"C:\Users\a\Downloads\Free Nitro & more.exe".into(), file: r"C:\Users\a\AppData\Roaming\discord\Local Storage\leveldb\000005.ldb".into() , process: 0x1a2c });
        assert!(parse(&note(r"C:\Users\a\AppData\Roaming\discord\Local State"), &watched).is_some());
        assert!(parse(&note(r"C:\Users\a\AppData\Roaming\discord\Local State Old"), &watched).is_none());
        assert!(parse(&note(r"C:\Users\a\Documents\x.txt"), &watched).is_none());
        assert!(!is_discord(r"C:\Users\a\Downloads\Discord.exe"));
        assert!(now().len() == read.time.len() && now() > read.time, "compared as text with the time of a note");

        // A file of notes as the task makes it, here from a log that anyone may copy.
        let copy = std::env::temp_dir().join(format!("glimt-notes-{}.evtx", std::process::id()));
        assert!(quiet("wevtutil.exe", &["epl", "Application", &copy.to_string_lossy(), "/q:*[System[TimeCreated[timediff(@SystemTime) <= 864000000]]]", "/ow:true"]));
        let all = notes(&copy);
        _ = std::fs::remove_file(&copy);
        assert!(!all.is_empty() && all.iter().all(|n| n.starts_with("<Event") && n.ends_with("</Event>")), "{:?}", all.first());

        let xml = task_xml("S-1-5-21-1");
        if let Some(file) = std::env::var_os("GLIMT_TASK_XML") {
            std::fs::write(file, &xml).unwrap();
        }
        assert!(xml.contains("&lt;= 86400000") && xml.contains("wevtutil.exe") && xml.contains("S-1-5-18") && !xml.contains("glimt.exe"), "only Windows' own program runs as administrator");
    }
}
