//! Looks at a program before it may stay in the dock: where it lies, its signature and what Microsoft Defender says.

use std::ffi::c_void;
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::sync::{Arc, Mutex};
use windows::Win32::Foundation::{HWND, LPARAM, S_OK, TRUST_E_NOSIGNATURE, TRUST_E_PROVIDER_UNKNOWN, TRUST_E_SUBJECT_FORM_UNKNOWN, WPARAM};
use windows::Win32::Security::WinTrust::*;
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
use windows::Win32::System::Threading::CREATE_NO_WINDOW;
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;
use windows::core::{HRESULT, HSTRING, PCWSTR};

use crate::shell;

#[derive(Clone, PartialEq, Debug)]
pub enum Verdict {
    /// Signed by a known publisher, or in a folder that only an administrator can write to.
    Trusted,
    /// Nothing wrong was found, but nobody vouches for it. Says why.
    Unknown(&'static str),
    /// Must not be in the dock. Says why.
    Dangerous(&'static str),
}

/// Pins that have been looked at: the address of each one and the verdict.
pub type Shared = Arc<Mutex<Vec<(String, Verdict)>>>;

/// Looks on a thread of its own, because a scan takes seconds, and then posts `message` to `window`.
pub fn start(window: HWND, message: u32, shared: Shared, launches: Vec<String>) {
    let window = window.0 as isize;
    std::thread::spawn(move || {
        _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let found: Vec<_> = launches.into_iter().map(|launch| (check(&launch), launch)).map(|(verdict, launch)| (launch, verdict)).collect();
        shared.lock().unwrap().extend(found);
        _ = unsafe { PostMessageW(Some(HWND(window as _)), message, WPARAM(0), LPARAM(0)) };
    });
}

pub fn check(launch: &str) -> Verdict {
    // A program as Start knows it: by its file, by its file in a known folder, or by a name that Windows itself keeps.
    if let Some(id) = launch.strip_prefix(r"shell:AppsFolder\") {
        return match start_file(launch) {
            Some(file) => check(&file),
            None if id.starts_with('{') => Verdict::Unknown("Filen finns inte längre."),
            None if id.contains('\\') => Verdict::Dangerous("Det är inte ett vanligt program utan till exempel ett skript."),
            // A Store app, which Windows checked when it was installed, or a name that a program's installer gave its shortcut in Start.
            None => Verdict::Trusted,
        };
    }
    let program = if launch.to_lowercase().ends_with(".lnk") {
        match shell::shortcut_target(launch) {
            Some(target) if target.contains(r":\") => target,
            _ => return Verdict::Trusted, // a place in Windows, such as File Explorer, and not a file
        }
    } else {
        launch.to_string()
    };
    const RUNS_SCRIPTS: [&str; 8] = ["powershell.exe", "pwsh.exe", "cmd.exe", "mshta.exe", "wscript.exe", "cscript.exe", "rundll32.exe", "regsvr32.exe"];
    if launch != program && shell::has_arguments(launch) && RUNS_SCRIPTS.iter().any(|name| program.to_lowercase().ends_with(&format!(r"\{name}"))) {
        return Verdict::Dangerous("Genvägen kör ett dolt kommando.");
    }
    if program.starts_with(r"\\") {
        return Verdict::Dangerous("Programmet ligger på en annan dator.");
    }
    if !program.to_lowercase().ends_with(".exe") {
        return Verdict::Dangerous("Det är inte ett vanligt program utan till exempel ett skript.");
    }
    if !Path::new(&program).is_file() {
        return Verdict::Unknown("Filen finns inte längre.");
    }
    match signature(&program) {
        S_OK => Verdict::Trusted,
        TRUST_E_NOSIGNATURE | TRUST_E_SUBJECT_FORM_UNKNOWN | TRUST_E_PROVIDER_UNKNOWN if protected(&program) => Verdict::Trusted,
        TRUST_E_NOSIGNATURE | TRUST_E_SUBJECT_FORM_UNKNOWN | TRUST_E_PROVIDER_UNKNOWN => scan(&program),
        _ => Verdict::Dangerous("Signaturen är ogiltig. Filen kan ha ändrats av någon annan än utgivaren."),
    }
}

/// The file behind a program as Start knows it: by its file, or by its file in a known folder such as Program Files.
pub fn start_file(launch: &str) -> Option<String> {
    let id = launch.strip_prefix(r"shell:AppsFolder\")?;
    if id.contains(":\\") {
        return Some(id.into());
    }
    let (folder, rest) = id.split_once('\\').filter(|f| f.0.starts_with('{'))?;
    Some(format!(r"{}\{rest}", known_folder(folder)?))
}

/// The path of a known folder such as Program Files, from its GUID in braces.
pub fn known_folder(guid: &str) -> Option<String> {
    let id = windows::core::GUID::try_from(guid.trim_matches(['{', '}'])).ok()?;
    let path = unsafe { windows::Win32::UI::Shell::SHGetKnownFolderPath(&id, windows::Win32::UI::Shell::KNOWN_FOLDER_FLAG(0), None) }.ok()?;
    let text = unsafe { path.to_string() }.ok();
    unsafe { windows::Win32::System::Com::CoTaskMemFree(Some(path.0 as *const c_void)) };
    text
}

/// Asked of Windows and not of the environment, which any program can change.
pub fn program_files() -> String {
    known_folder("{6D809377-6AF0-444B-8957-A3773F02200E}").unwrap_or_else(|| r"C:\Program Files".into())
}

/// Nearly always C:\Windows, and then written so and not C:\WINDOWS, which is what Windows itself says: some paths of programs are compared letter by letter.
pub fn windows_folder() -> String {
    known_folder("{F38BF404-1D43-42F2-9305-67DE0B28FC23}").filter(|folder| !folder.eq_ignore_ascii_case(r"C:\Windows")).unwrap_or_else(|| r"C:\Windows".into())
}

/// Windows keeps the signatures of its own programs in a separate list, but only an administrator can put anything here.
fn protected(program: &str) -> bool {
    let (program, windows, files) = (program.to_lowercase(), windows_folder().to_lowercase(), program_files().to_lowercase());
    // Some folders inside these two are open to everyone.
    let right_in = |folder: &str| program.strip_prefix(folder).is_some_and(|rest| !rest.contains('\\'));
    right_in(&format!(r"{windows}\")) || right_in(&format!(r"{windows}\system32\")) || program.starts_with(&format!(r"{files}\windowsapps\"))
}

/// Whether the program has a valid signature, of any publisher.
pub fn signed(program: &str) -> bool {
    signature(program) == S_OK
}

/// Never asks the network.
fn signature(program: &str) -> HRESULT {
    let path = HSTRING::from(program);
    let mut file = WINTRUST_FILE_INFO { cbStruct: size_of::<WINTRUST_FILE_INFO>() as u32, pcwszFilePath: PCWSTR(path.as_ptr()), ..Default::default() };
    let mut about = WINTRUST_DATA {
        cbStruct: size_of::<WINTRUST_DATA>() as u32,
        dwUIChoice: WTD_UI_NONE,
        fdwRevocationChecks: WTD_REVOKE_NONE,
        dwUnionChoice: WTD_CHOICE_FILE,
        Anonymous: WINTRUST_DATA_0 { pFile: &mut file },
        dwStateAction: WTD_STATEACTION_IGNORE,
        dwProvFlags: WTD_CACHE_ONLY_URL_RETRIEVAL,
        ..Default::default()
    };
    let mut how = WINTRUST_ACTION_GENERIC_VERIFY_V2;
    HRESULT(unsafe { WinVerifyTrust(HWND(-1isize as _), &mut how, &mut about as *mut _ as *mut c_void) })
}

/// Lets Microsoft Defender look at the one file, without removing anything.
fn scan(program: &str) -> Verdict {
    let result = std::process::Command::new(program_files() + r"\Windows Defender\MpCmdRun.exe").args(["-Scan", "-ScanType", "3", "-File", program, "-DisableRemediation"]).creation_flags(CREATE_NO_WINDOW.0).output();
    match result.ok().map(|r| (r.status.code(), String::from_utf8_lossy(&r.stdout).to_lowercase())) {
        Some((Some(0), _)) => Verdict::Unknown("Utgivaren är okänd, men Microsoft Defender hittade inget skadligt."),
        // It also answers 2 when it could not scan at all.
        Some((Some(2), text)) if text.contains("threat") => Verdict::Dangerous("Microsoft Defender varnar för programmet."),
        _ => Verdict::Unknown("Utgivaren är okänd och Microsoft Defender kunde inte kontrollera filen."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn programs_in_use_are_not_called_dangerous() {
        _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let mut programs: Vec<_> = shell::app_windows().into_iter().map(|w| w.1).chain(crate::sys::pinned_apps()).collect();
        programs.sort();
        programs.dedup();
        for program in programs {
            let verdict = check(&program);
            println!("{program}: {verdict:?}");
            assert!(!matches!(verdict, Verdict::Dangerous(_)));
        }
    }

    #[test]
    fn a_changed_program_is_stopped_and_an_unknown_one_is_asked_about() {
        _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        assert_eq!(check(r"C:\Windows\explorer.exe"), Verdict::Trusted);
        assert_eq!(check(r"C:\Windows\System32\cmd.exe"), Verdict::Trusted);
        assert!(matches!(check(r"\\server\share\a.exe"), Verdict::Dangerous(_)));
        assert!(matches!(check(r"C:\Temp\a.vbs"), Verdict::Dangerous(_)));
        // As Start knows programs.
        assert_eq!(check(r"shell:AppsFolder\C:\Windows\explorer.exe"), Verdict::Trusted);
        assert_eq!(check(r"shell:AppsFolder\{F38BF404-1D43-42F2-9305-67DE0B28FC23}\explorer.exe"), Verdict::Trusted);
        assert_eq!(check(r"shell:AppsFolder\Microsoft.WindowsCalculator_8wekyb3d8bbwe!App"), Verdict::Trusted);
        assert!(matches!(check(r"shell:AppsFolder\C:\Temp\a.vbs"), Verdict::Dangerous(_)));
        assert!(matches!(check(r"shell:AppsFolder\a\b"), Verdict::Dangerous(_)));
        assert!(matches!(check(r"shell:AppsFolder\{00000000-0000-0000-0000-000000000000}\a.exe"), Verdict::Unknown(_)));
        assert_eq!(start_file(r"shell:AppsFolder\{F38BF404-1D43-42F2-9305-67DE0B28FC23}\regedit.exe").map(|f| f.to_lowercase()), Some(r"c:\windows\regedit.exe".into()));
        assert!(!crate::sys::display_name(r"shell:AppsFolder\Microsoft.WindowsCalculator_8wekyb3d8bbwe!App").contains('!'), "the name Start shows");
        assert!(!protected(r"C:\Windows\Temp\a.exe") && !protected(r"C:\Windows\System32\Tasks\a.exe"), "anyone can write there");

        let copy = std::env::temp_dir().join(format!("glimt-trust-{}.exe", std::process::id()));
        let place = copy.to_string_lossy().into_owned();
        let mut bytes = std::fs::read(r"C:\Windows\explorer.exe").unwrap();
        std::fs::write(&copy, &bytes).unwrap();
        let untouched = check(&place);
        let middle = bytes.len() / 2;
        bytes[middle] ^= 1;
        std::fs::write(&copy, &bytes).unwrap();
        let changed = check(&place);
        std::fs::remove_file(&copy).unwrap();
        assert_eq!(untouched, Verdict::Trusted);
        assert!(matches!(changed, Verdict::Dangerous(_)), "{changed:?}");

        let me = check(&std::env::current_exe().unwrap().to_string_lossy());
        println!("this unsigned test: {me:?}");
        assert!(matches!(me, Verdict::Unknown(_)), "{me:?}");
    }
}
