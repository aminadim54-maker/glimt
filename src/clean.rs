//! What the cleaner finds, and what it does in the background: preinstalled apps of the current user, programs that start with Windows,
//! old files and the hibernation file. What may be touched is decided by the tables in `logic`.
//! Under `cargo test` the worker only looks, nothing is removed and nobody is asked for an administrator.

use std::collections::BTreeSet;
use std::ffi::c_void;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};
use windows::ApplicationModel::{Package, PackageSignatureKind};
use windows::Management::Deployment::PackageManager;
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, WPARAM};
use windows::Win32::Storage::FileSystem::{FindClose, FindFirstFileW, WIN32_FIND_DATAW};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoTaskMemFree};
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows::Win32::System::Registry::*;
use windows::Win32::System::SystemInformation::GetSystemDirectoryW;
use windows::Win32::System::Threading::{INFINITE, WaitForSingleObject};
use windows::Win32::UI::Shell::{FOLDERID_LocalAppData, IsOS, KF_FLAG_DEFAULT, OS_DOMAINMEMBER, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, SHGetKnownFolderPath, ShellExecuteExW};
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, SW_HIDE};
use windows::core::{HSTRING, PCWSTR, Result, w};

use crate::lang::{comma, fill, t};
use crate::logic::{BY_HAND, COPILOT_LINK, JUNK, LINKS, TWEAKS, UNWANTED, app_group, tab, unwanted};
use crate::{settings, sys};

/// The level of a row that only opens a page of Windows, which puts it last.
pub const LINK: u8 = 3;

#[derive(Clone, PartialEq, Debug)]
pub enum What {
    /// An installed app, with the name that identifies exactly this version of it.
    App(String),
    /// An app that the cleaner has removed.
    Gone,
    /// A switch in `TWEAKS`.
    Fix,
    /// A program that starts with Windows, with the name of its value.
    Start(String),
    /// Files in `JUNK`.
    Junk,
    /// The hibernation file.
    Sleep,
    Link,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Row {
    pub group: u8,
    pub level: u8,
    /// Place in its table: the app, the switch, the files or the link.
    pub order: usize,
    pub what: What,
    /// What it is remembered by: "app <package>", "start <value>", "sleep" or "fix <id>". Empty for files and links.
    pub key: String,
    /// In the language that was chosen when Windows was asked.
    pub name: String,
    pub detail: String,
    /// Already clean.
    pub done: bool,
    /// Cleaned by Glimt, which can then offer to put it back.
    pub ours: bool,
    pub bytes: u64,
}

impl Row {
    /// The id that fetches a removed app again from Microsoft Store, empty if there is none.
    pub fn store(&self) -> &'static str {
        if matches!(self.what, What::App(_) | What::Gone) { UNWANTED[self.order].4 } else { "" }
    }

    /// An app that cannot be had back once it is removed.
    pub fn unfetchable(&self) -> bool {
        matches!(self.what, What::App(_) | What::Gone) && self.store().is_empty()
    }

    pub fn admin(&self) -> bool {
        self.what == What::Sleep
    }
}

// ---------- what is true of this computer ----------

#[derive(Clone, Copy, Default, Debug)]
pub struct Facts {
    /// The build of Windows, 22000 or later is Windows 11.
    pub build: u32,
    /// An organisation decides over the computer.
    pub managed: bool,
    /// A test version of Windows.
    pub flighting: bool,
    /// Xbox Game Bar is recording what was just played.
    pub records: bool,
    pub battery: bool,
}

/// Apps that somebody at work needs.
const WORK: [&str; 5] = ["MSTeams", "Microsoft.PowerAutomateDesktop", "Microsoft.MicrosoftPowerBIForWindows", "Microsoft.Todos", "MicrosoftCorporationII.QuickAssist"];

/// How freely an app is ticked on this computer.
fn level(order: usize, facts: Facts) -> u8 {
    let (package, _, _, level, _) = UNWANTED[order];
    if facts.managed && WORK.contains(&package) || facts.flighting && package == "Microsoft.WindowsFeedbackHub" { BY_HAND } else { level }
}

// ---------- what was found ----------

#[derive(Clone, Debug)]
pub struct App {
    pub order: usize,
    pub package: String,
    pub full_name: String,
    /// What the package calls itself, maybe nothing.
    pub display: String,
}

#[derive(Clone, Debug)]
pub struct Program {
    /// The name of the value.
    pub value: String,
    pub name: String,
    /// "OneDrive.exe"
    pub file: String,
    pub on: bool,
}

#[derive(Default)]
pub struct Seen {
    pub apps: Vec<App>,
    pub programs: Vec<Program>,
    /// The names of all that start with Windows, also those whose file was not found. None if Windows did not tell.
    pub starts: Option<BTreeSet<String>>,
    /// Bytes for each of `JUNK`.
    pub junk: [u64; 3],
    /// The size of the hibernation file, if there is one.
    pub hiber: Option<u64>,
    pub copilot: bool,
    pub facts: Facts,
}

/// Programs that keep files in a cloud.
const CLOUD: [&str; 8] = ["OneDrive.exe", "GoogleDriveFS.exe", "Dropbox.exe", "iCloudServices.exe", "iCloudDrive.exe", "MEGAsync.exe", "nextcloud.exe", "pCloud.exe"];

/// The rows of the cleaner, in the order they are shown. `root` is where the switches are read, `before` the ids of the switches that Glimt has turned on.
pub fn rows(root: &str, seen: &Seen, before: &BTreeSet<String>, cleaned: &BTreeSet<String>) -> Vec<Row> {
    let row = |group, level, order, what, key: String, name: String, detail: &str| Row { group, level, order, what, key, name, detail: detail.into(), done: false, ours: false, bytes: 0 };
    let mut found = vec![];
    for app in &seen.apps {
        let (_, name, loss, ..) = UNWANTED[app.order];
        let own = app.display.trim();
        let name = if own.is_empty() || own.starts_with("ms-resource:") { t(name) } else { own };
        found.push(row(app_group(app.order), level(app.order, seen.facts), app.order, What::App(app.full_name.clone()), format!("app {}", app.package), name.into(), t(loss)));
    }
    for key in cleaned {
        let Some(package) = key.strip_prefix("app ") else { continue };
        let Some(order) = unwanted(package) else { continue };
        if !seen.apps.iter().any(|app| app.package.eq_ignore_ascii_case(package)) {
            let gone = row(app_group(order), level(order, seen.facts), order, What::Gone, key.clone(), t(UNWANTED[order].1).into(), t("Borttagen"));
            found.push(Row { done: true, ours: true, ..gone });
        }
    }
    for (order, tweak) in TWEAKS.iter().enumerate() {
        if tweak.group == tab::ELSEWHERE || tweak.id == "account" && seen.facts.build < 22000 || settings::values(root, tweak).is_err() {
            continue;
        }
        let level = if tweak.id == "capture" && !seen.facts.records { BY_HAND } else { tweak.level };
        let fix = row(tweak.group, level, order, What::Fix, format!("fix {}", tweak.id), t(tweak.name).into(), t(tweak.detail));
        found.push(Row { done: settings::is_on(root, tweak), ours: before.contains(tweak.id), ..fix });
    }
    for (order, program) in seen.programs.iter().enumerate() {
        let cloud = CLOUD.iter().any(|c| c.eq_ignore_ascii_case(&program.file));
        let detail = if cloud { t("Filer sparas inte till molnet förrän du startar det") } else { t("Gör inget förrän du själv startar det") };
        let key = format!("start {}", program.value);
        let ours = cleaned.contains(&key);
        let start = row(tab::BACK, BY_HAND, order, What::Start(program.value.clone()), key, program.name.clone(), detail);
        found.push(Row { done: !program.on, ours, ..start });
    }
    for (order, &(_, name, detail, level, ..)) in JUNK.iter().enumerate() {
        if seen.junk[order] > 0 {
            let junk = row(tab::JUNK, level, order, What::Junk, String::new(), t(name).into(), t(detail));
            found.push(Row { bytes: seen.junk[order], ..junk });
        }
    }
    let detail = if seen.facts.battery { t("Tar batteriet slut kan datorn inte spara det du höll på med. Snabbstart försvinner också") } else { t("Viloläge och snabbstart försvinner: datorn startar lite långsammare") };
    let sleep = row(tab::JUNK, BY_HAND, JUNK.len(), What::Sleep, "sleep".into(), t("Vilolägesfilen").into(), detail);
    found.push(match seen.hiber {
        Some(bytes) => Row { bytes, ..sleep },
        None => Row { done: true, ours: cleaned.contains("sleep"), ..sleep },
    });
    for (order, &(group, name, detail, _)) in LINKS.iter().enumerate() {
        if order != COPILOT_LINK || seen.copilot {
            found.push(row(group, LINK, order, What::Link, String::new(), t(name).into(), t(detail)));
        }
    }
    found.sort_by_key(|r| (r.group, r.level, r.order));
    found
}

/// What Glimt cleaned and is back, that nobody has been told about: the keys and the names.
pub fn returned(rows: &[Row], before: &BTreeSet<String>, cleaned: &BTreeSet<String>, told: &BTreeSet<String>) -> Vec<(String, String)> {
    let ours = |key: &str| cleaned.contains(key) || key.strip_prefix("fix ").is_some_and(|id| before.contains(id));
    let new = |r: &&Row| !told.contains(&r.key) && !told.contains(&fetched(&r.key));
    rows.iter().filter(|r| !r.done && !r.key.is_empty() && ours(&r.key)).filter(new).map(|r| (r.key.clone(), r.name.clone())).collect()
}

/// The mark in `told` for a removed app that the user has asked to fetch again: its coming back is no news.
// shortcut: the mark stays if the page in the Store is opened but nothing is installed, so that app is not named again when it comes back. Look for the app itself if anyone misses it.
pub fn fetched(key: &str) -> String {
    format!("get {key}")
}

/// After a look, and after it has been told about: what is clean again may be told about another time, and what is no longer clean is no longer cleaned.
pub fn settle(rows: &[Row], starts: Option<&BTreeSet<String>>, cleaned: &mut BTreeSet<String>, told: &mut BTreeSet<String>) {
    // A look that failed says nothing about anything.
    if rows.is_empty() {
        return;
    }
    for row in rows {
        if row.done {
            told.remove(&row.key);
        } else if matches!(row.what, What::App(_) | What::Start(_) | What::Sleep) {
            cleaned.remove(&row.key);
            told.remove(&fetched(&row.key));
        }
    }
    // What Windows no longer starts has nothing to put back.
    if let Some(starts) = starts {
        cleaned.retain(|key| key.strip_prefix("start ").is_none_or(|name| starts.contains(name)));
    }
}

// ---------- the work ----------

/// What to do besides looking. The switches and the start-up programs are already done when this is given.
#[derive(Default, Clone)]
pub struct Work {
    pub apps: Vec<Row>,
    /// Places in `JUNK`.
    pub junk: Vec<usize>,
    /// Some(true) turns hibernation on again, Some(false) turns it off.
    pub sleep: Option<bool>,
    /// How many switches and start-up programs were turned off, and the names of those that Windows kept.
    pub done: usize,
    pub refused: Vec<String>,
    /// A switch was among them.
    pub switched: bool,
    /// Keys that were noted before the work and go away again if it does not happen.
    pub noted: Vec<String>,
}

impl Work {
    fn is_empty(&self) -> bool {
        self.apps.is_empty() && self.junk.is_empty() && self.sleep.is_none() && self.done == 0 && self.refused.is_empty()
    }
}

#[derive(Default)]
pub struct Job {
    pub work: Work,
    pub root: String,
    pub before: BTreeSet<String>,
    pub cleaned: BTreeSet<String>,
    /// A look that nobody asked for, which measures no files.
    pub quiet: bool,
    pub game: bool,
    /// The window that Windows' question about an administrator belongs to.
    pub owner: isize,
}

#[derive(Default)]
pub struct Report {
    pub rows: Vec<Row>,
    /// As in `Seen`.
    pub starts: Option<BTreeSet<String>>,
    /// What happened, for the user. Empty after a plain look.
    pub message: String,
    /// Keys that are not true after all.
    pub strike: Vec<String>,
    pub quiet: bool,
    /// Windows is asking for an administrator, and the work goes on after the answer.
    pub asking: bool,
}

pub type Shared = Arc<Mutex<Vec<Report>>>;

/// Does the work, looks at what there is and then posts `message` to `window`.
pub fn start(window: HWND, message: u32, shared: Shared, job: Job) {
    let window = window.0 as isize;
    std::thread::spawn(move || {
        _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let tell = |report| {
            shared.lock().unwrap().push(report);
            _ = unsafe { PostMessageW(Some(HWND(window as _)), message, WPARAM(0), LPARAM(0)) };
        };
        tell(carry_out(job, &tell));
    });
}

/// Deletes the ticked kinds of junk with `clear`. Gives how many of them freed something, the bytes, the names of those that freed nothing,
/// and whether the graphics had to stay for a game.
fn throw(junk: &[usize], game: bool, clear: impl Fn(usize) -> u64) -> (usize, u64, Vec<String>, bool) {
    let (mut done, mut freed, mut stayed, mut waits) = (0, 0, vec![], false);
    for &i in junk {
        if game && JUNK[i].0 == "shaders" {
            waits = true;
            continue;
        }
        match clear(i) {
            0 => stayed.push(t(JUNK[i].1).to_string()),
            bytes => (done, freed) = (done + 1, freed + bytes),
        }
    }
    (done, freed, stayed, waits)
}

fn carry_out(job: Job, tell: &dyn Fn(Report)) -> Report {
    let Job { work, root, before, mut cleaned, quiet, game, owner } = job;
    let work = if cfg!(test) { Work::default() } else { work };
    let removed: Vec<(Result<()>, &Row)> = work.apps.iter().filter_map(|row| match &row.what {
        What::App(full_name) => Some((remove(full_name), row)),
        _ => None,
    }).collect();
    let (thrown, mut freed, stayed, waits) = throw(&work.junk, game, |i| clear(i, true));
    let mut done = work.done + thrown;
    let mut refused = work.refused.clone();
    refused.extend(stayed);
    let mut strike = vec![];
    let (mut denied, mut again) = (None, false);
    // Last, so that everything else is done whatever the answer is.
    if let Some(on) = work.sleep {
        let was = hiber_size();
        // Nobody is asked to turn on what is on already.
        let answer = if on && was.is_some() {
            Ok(())
        } else {
            tell(Report { asking: true, ..Default::default() });
            hibernate(on, HWND(owner as _))
        };
        // What counts is the file, not the answer. Without Windows' folder nobody knows about the file.
        if system_directory().is_some() && hiber_size().is_some() == on {
            if on {
                again = true;
                strike.push("sleep".to_string());
            } else {
                done += 1;
                freed += was.unwrap_or(0);
            }
        } else {
            if !on && work.noted.iter().any(|k| k == "sleep") {
                strike.push("sleep".to_string());
            }
            match answer {
                Err(1223) => denied = Some(on),
                _ => refused.push(t("Vilolägesfilen").into()),
            }
        }
    }
    let seen = look(&root, !quiet, game);
    let mut failed = vec![];
    for (result, row) in removed {
        // Only what is really gone counts as removed, whatever Windows answered.
        let left = matches!(&seen, Ok(seen) if seen.apps.iter().any(|a| What::App(a.full_name.clone()) == row.what));
        match result {
            Ok(()) if !left => done += 1,
            result => {
                if work.noted.contains(&row.key) {
                    strike.push(row.key.clone());
                }
                let reason = result.err().map(|e| e.message()).unwrap_or_default();
                failed.push((row.name.clone(), reason.lines().next().unwrap_or_default().to_string()));
            }
        }
    }
    cleaned.retain(|key| !strike.contains(key));
    let mut message = if work.is_empty() { String::new() } else { summary(done, freed, work.switched, denied, &failed, &refused, again, waits) };
    let (rows, starts) = match seen {
        Ok(seen) => (rows(&root, &seen, &before, &cleaned), seen.starts),
        Err(error) => {
            message = fill("Kunde inte läsa listan över appar: {}", error.message());
            Default::default()
        }
    };
    Report { rows, starts, message, strike, quiet, asking: false }
}

/// What is asked before the ticked rows are cleaned: everything that will happen and that cannot be taken back.
pub fn question(rows: &[Row]) -> (String, String) {
    let count = |wanted: fn(&What) -> bool| rows.iter().filter(|r| wanted(&r.what)).count();
    let apps = count(|w| matches!(w, What::App(_)));
    let fixes = count(|w| *w == What::Fix);
    let starts = count(|w| matches!(w, What::Start(_)));
    let mut what = vec![];
    for (number, one, many) in [(apps, "1 app", "{} appar"), (fixes, "1 inställning", "{} inställningar"), (starts, "1 program som startar med Windows", "{} program som startar med Windows")] {
        match number {
            0 => {}
            1 => what.push(t(one).to_string()),
            more => what.push(fill(many, more)),
        }
    }
    let mut parts = vec![];
    if !what.is_empty() {
        parts.push(what.join(", "));
    }
    let lost: Vec<String> = rows.iter().filter(|r| r.unfetchable()).map(|r| r.name.clone()).collect();
    if !lost.is_empty() {
        parts.push(fill("Kan inte hämtas igen: {}", first_of(&lost, 24)));
    }
    let files: Vec<String> = rows.iter().filter(|r| r.what == What::Junk).map(|r| format!("{} ({})", r.name, size(r.bytes))).collect();
    if !files.is_empty() {
        parts.push(fill("Raderas för gott: {}", files.join(", ")));
    }
    if apps > 0 {
        parts.push(t("Appar tar med sig det som bara finns i dem.").into());
    }
    if rows.iter().any(Row::admin) {
        parts.push(t("Windows frågar efter administratör för vilolägesfilen. Säger du nej görs allt annat ändå.").into());
    }
    if fixes + starts > 0 || rows.iter().any(|r| !r.store().is_empty()) {
        parts.push(t("Inställningar ångrar du under Rensat. Appar med Hämta kan du installera igen, men tomma.").into());
    }
    let title = if rows.len() == 1 { t("Rensa en sak?").into() } else { fill("Rensa {} saker?", rows.len()) };
    (title, parts.join("\n\n"))
}

/// The first of the names, and how many more there are.
pub fn first_of(names: &[String], most: usize) -> String {
    let more = names.len().saturating_sub(most);
    let listed = names[..names.len() - more].join(", ");
    if more > 0 { format!("{listed}{}", fill(" och {} till", more)) } else { listed }
}

/// What went wrong comes first, so that it is seen also when there is too much to say. Windows' own reason, which can be long, is last of that.
pub fn summary(done: usize, freed: u64, switched: bool, denied: Option<bool>, failed: &[(String, String)], refused: &[String], again: bool, waits: bool) -> String {
    let mut parts: Vec<String> = vec![];
    match denied {
        Some(false) => parts.push(t("Administratören sa nej: vilolägesfilen är kvar.").into()),
        Some(true) => parts.push(t("Administratören sa nej: viloläget är fortfarande avstängt.").into()),
        None => {}
    }
    if !refused.is_empty() {
        parts.push(format!("{}.", fill("Windows vägrade: {}", first_of(refused, 1))));
    }
    if let Some((_, reason)) = failed.first() {
        let names: Vec<_> = failed.iter().map(|f| f.0.clone()).collect();
        parts.push(format!("{}. {reason}", fill("Kunde inte ta bort {}", first_of(&names, 1))).trim_end().into());
    }
    if waits {
        parts.push(t("Grafikkortets filer får vara kvar medan ett spel körs.").into());
    }
    if done > 0 {
        parts.push(if done == 1 { t("1 rensad.").into() } else { fill("{} rensade.", done) });
    }
    if freed > 0 {
        parts.push(fill("{} frigjort.", size(freed)));
    }
    if again {
        parts.push(t("Viloläget är på igen.").into());
    }
    if switched && done > 0 {
        parts.push(t("En del syns först när du loggat ut och in.").into());
    }
    parts.join(" ")
}

/// "1,3 GB", "340 MB".
pub fn size(bytes: u64) -> String {
    const KB: u64 = 1024;
    match bytes {
        0 => "0 MB".into(),
        b if b < KB * KB => format!("{} KB", b.div_ceil(KB)),
        b if b < KB * KB * KB => format!("{} MB", b / (KB * KB)),
        b => {
            let text = format!("{:.1} GB", b as f64 / (KB * KB * KB) as f64);
            if comma() { text.replace('.', ",") } else { text }
        }
    }
}

// ---------- looking ----------

fn look(root: &str, measure: bool, game: bool) -> Result<Seen> {
    let apps = installed()?;
    let listed = settings::autostarts(root);
    let starts = listed.as_ref().map(|all| all.iter().map(|start| start.name.clone()).collect());
    let programs = listed.unwrap_or_default().into_iter().filter_map(|start| {
        let path = program_of(&start.command)?;
        let file = path.file_name()?.to_string_lossy().into_owned();
        let own = sys::display_name(&path.to_string_lossy());
        // Without a name of its own the program goes by the name of its value.
        let name = if path.file_stem().is_some_and(|stem| stem.to_string_lossy() == own) { start.name.clone() } else { own };
        Some(Program { value: start.name, name, file, on: start.on })
    });
    let mut junk = [0; 3];
    if measure && !cfg!(test) {
        for (i, (id, ..)) in JUNK.iter().enumerate() {
            // A running game keeps its graphics where they are.
            if !(game && *id == "shaders") {
                junk[i] = clear(i, false);
            }
        }
    }
    let copilot = key_exists(HKEY_LOCAL_MACHINE, r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\Microsoft Copilot");
    Ok(Seen { apps, programs: programs.collect(), starts, junk, hiber: hiber_size(), copilot, facts: facts() })
}

/// The apps of the current user that are in the list. One that does not answer is left out, and never ends the search.
fn installed() -> Result<Vec<App>> {
    let mut found: Vec<App> = PackageManager::new()?.FindPackagesByUserSecurityId(&HSTRING::new())?.into_iter().filter_map(|p| ask(&p).ok().flatten()).collect();
    found.sort_by_key(|app| app.order);
    Ok(found)
}

/// The name first, and the rest only for those in the list.
fn ask(package: &Package) -> Result<Option<App>> {
    let id = package.Id()?;
    let name = id.Name()?.to_string_lossy();
    let Some(order) = unwanted(&name) else { return Ok(None) };
    // A package with its files somewhere else is only the nameplate of an ordinary program.
    if package.IsFramework()? || package.SignatureKind()? == PackageSignatureKind::System || !package.EffectiveExternalPath()?.is_empty() {
        return Ok(None);
    }
    let display = package.DisplayName().map(|n| n.to_string_lossy()).unwrap_or_default();
    Ok(Some(App { order, package: name, full_name: id.FullName()?.to_string_lossy(), display }))
}

fn remove(full_name: &str) -> Result<()> {
    if cfg!(test) {
        return Err(windows::Win32::Foundation::E_ACCESSDENIED.into()); // a test never removes an app
    }
    PackageManager::new()?.RemovePackageAsync(&HSTRING::from(full_name))?.join()?.ExtendedErrorCode()?.ok()
}

/// The program that a line of the Run key starts, if it is on the disk. Glimt itself is not one of them.
fn program_of(command: &str) -> Option<PathBuf> {
    // %SystemRoot% and the like.
    let mut text = String::new();
    for (i, part) in command.split('%').enumerate() {
        match std::env::var(part) {
            Ok(value) if i % 2 == 1 => text += &value,
            _ if i % 2 == 1 => text += &format!("%{part}%"),
            _ => text += part,
        }
    }
    let text = text.trim();
    let full = |name: &str| {
        let path = PathBuf::from(name);
        let windows = PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_default());
        let places = if path.is_absolute() { vec![path] } else { vec![windows.join("System32").join(&path), windows.join(&path)] };
        places.into_iter().flat_map(|p| [p.clone(), PathBuf::from(format!("{}.exe", p.display()))]).find(|p| p.is_file())
    };
    let program = match text.strip_prefix('"') {
        Some(rest) => full(rest.split('"').next()?),
        // Without quotes the name can have spaces in it: the shortest beginning that is a file.
        None => text.match_indices(' ').map(|m| m.0).chain([text.len()]).find_map(|end| full(&text[..end])),
    }?;
    let own = std::env::current_exe().unwrap_or_default();
    (!program.as_os_str().eq_ignore_ascii_case(own.as_os_str())).then_some(program)
}

// ---------- facts ----------

fn key_exists(hive: HKEY, key: &str) -> bool {
    let mut found = HKEY::default();
    let there = unsafe { RegOpenKeyExW(hive, &HSTRING::from(key), None, KEY_READ, &mut found) }.is_ok();
    if there {
        _ = unsafe { RegCloseKey(found) };
    }
    there
}

/// Raw bytes of a value, if it is of the asked kind.
fn read(hive: HKEY, key: &str, name: &str, kind: REG_ROUTINE_FLAGS) -> Option<Vec<u8>> {
    let (key, name) = (HSTRING::from(key), HSTRING::from(name));
    let mut size = 0u32;
    unsafe { RegGetValueW(hive, &key, &name, kind, None, None, Some(&mut size)) }.ok().ok()?;
    let mut data = vec![0u8; size as usize];
    unsafe { RegGetValueW(hive, &key, &name, kind, None, Some(data.as_mut_ptr() as *mut c_void), Some(&mut size)) }.ok().ok()?;
    data.truncate(size as usize);
    Some(data)
}

/// The texts of a value of one or more lines.
fn texts(data: Option<Vec<u8>>) -> Vec<String> {
    let wide: Vec<u16> = data.unwrap_or_default().chunks_exact(2).map(|b| u16::from_le_bytes([b[0], b[1]])).collect();
    wide.split(|c| *c == 0).filter(|line| !line.is_empty()).map(String::from_utf16_lossy).collect()
}

fn facts() -> Facts {
    let number = |hive, key, name| read(hive, key, name, RRF_RT_REG_DWORD).and_then(|d| d.try_into().ok()).map(u32::from_le_bytes);
    let build = texts(read(HKEY_LOCAL_MACHINE, r"SOFTWARE\Microsoft\Windows NT\CurrentVersion", "CurrentBuildNumber", RRF_RT_REG_SZ)).first().and_then(|t| t.parse().ok()).unwrap_or(0);
    let mut joined = 0u32;
    let mut key = HKEY::default();
    if unsafe { RegOpenKeyExW(HKEY_LOCAL_MACHINE, w!(r"SYSTEM\CurrentControlSet\Control\CloudDomainJoin\JoinInfo"), None, KEY_READ, &mut key) }.is_ok() {
        _ = unsafe { RegQueryInfoKeyW(key, None, None, None, Some(&mut joined), None, None, None, None, None, None, None) };
        _ = unsafe { RegCloseKey(key) };
    }
    let mut power = SYSTEM_POWER_STATUS::default();
    // 128 is no battery at all, 255 that Windows does not know.
    let battery = unsafe { GetSystemPowerStatus(&mut power) }.is_ok() && power.BatteryFlag < 128;
    Facts {
        build,
        managed: unsafe { IsOS(OS_DOMAINMEMBER) }.as_bool() || joined > 0,
        flighting: number(HKEY_LOCAL_MACHINE, r"SOFTWARE\Microsoft\WindowsSelfHost\Applicability", "IsBuildFlightingEnabled") == Some(1),
        records: number(HKEY_CURRENT_USER, r"Software\Microsoft\Windows\CurrentVersion\GameDVR", "HistoricalCaptureEnabled") == Some(1),
        battery,
    }
}

// ---------- old files ----------

/// The user's own AppData, asked of Windows and not of the environment.
fn app_data() -> Option<PathBuf> {
    let found = unsafe { SHGetKnownFolderPath(&FOLDERID_LocalAppData, KF_FLAG_DEFAULT, None) }.ok()?;
    let local = unsafe { found.to_string() }.ok();
    unsafe { CoTaskMemFree(Some(found.0 as *const c_void)) };
    Some(Path::new(&local?).parent()?.to_path_buf())
}

/// What an installation waits to move or remove at the next restart.
fn pending() -> Vec<String> {
    let lines = texts(read(HKEY_LOCAL_MACHINE, r"SYSTEM\CurrentControlSet\Control\Session Manager", "PendingFileRenameOperations", RRF_RT_REG_MULTI_SZ));
    lines.iter().filter_map(|line| line.find(r"\??\").map(|at| line[at + 4..].to_string())).collect()
}

/// The bytes that lie in the folders of one of `JUNK`, or the bytes that were removed from them.
fn clear(junk: usize, delete: bool) -> u64 {
    if delete && cfg!(test) {
        return 0;
    }
    let (id, _, _, _, days, folders) = JUNK[junk];
    let Some(data) = app_data() else { return 0 };
    // Only the user's own folder for temporary files: a TEMP that points elsewhere may be anybody's.
    if id == "temp" && std::fs::canonicalize(std::env::temp_dir()).ok() != std::fs::canonicalize(data.join(r"Local\Temp")).ok() {
        return 0;
    }
    let keep = if id == "temp" { pending() } else { vec![] };
    let own = std::env::current_exe().unwrap_or_default();
    folders.iter().map(|folder| sweep(&data.join(folder), days, delete, &keep, &own)).sum()
}

/// The path as the disk itself writes it, as far as it exists: a short name such as LONGNA~1 must not hide that two are the same.
fn canonical(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| match (path.parent(), path.file_name()) {
        (Some(parent), Some(name)) => canonical(parent).join(name),
        _ => path.to_path_buf(),
    })
}

/// Whether one of the paths lies in the other, or they are the same.
fn overlaps(a: &Path, b: &Path) -> bool {
    let whole = |p: &Path| format!("{}\\", p.to_string_lossy().trim_end_matches('\\').to_lowercase());
    let (a, b) = (whole(a), whole(b));
    a.starts_with(&b) || b.starts_with(&a)
}

/// Each thing that lies directly in `folder` and has not been touched for `days` days, whole or not at all.
/// Gives their bytes, or with `delete` the bytes of those that could be removed. `own` is Glimt's program, which stays.
// shortcut: the length of the files, not their size on the disk; and a file can be opened between the check and the removal.
fn sweep(folder: &Path, days: u64, delete: bool, keep: &[String], own: &Path) -> u64 {
    let Some(limit) = SystemTime::now().checked_sub(Duration::from_secs(days * 24 * 60 * 60)) else { return 0 };
    // Compared in the same form on both sides.
    let (folder, own) = (canonical(folder), canonical(own));
    let keep: Vec<PathBuf> = keep.iter().map(|k| canonical(Path::new(k))).collect();
    let Ok(entries) = std::fs::read_dir(folder) else { return 0 };
    let mut bytes = 0;
    for path in entries.filter_map(|e| Some(e.ok()?.path())) {
        if keep.iter().any(|k| overlaps(&path, k)) || own.starts_with(&path) {
            continue;
        }
        let Some(weight) = weigh(&path, limit, days > 0) else { continue };
        if delete {
            let Ok(found) = std::fs::symlink_metadata(&path) else { continue };
            let removed = if found.is_dir() { std::fs::remove_dir_all(&path) } else { std::fs::remove_file(&path) };
            if removed.is_err() {
                continue;
            }
        }
        bytes += weight;
    }
    bytes
}

/// The bytes of a file or a folder, or None if anything in it is young or in use. Links are never followed.
fn weigh(path: &Path, limit: SystemTime, aged: bool) -> Option<u64> {
    const DELETE: u32 = 0x0001_0000;
    const WRITE_DATA: u32 = 0x2;
    let found = std::fs::symlink_metadata(path).ok()?;
    if found.file_type().is_symlink() {
        return None;
    }
    // Looking into a folder touches when it was last read.
    let read = if found.is_dir() { None } else { found.accessed().ok() };
    if aged && [found.created().ok(), found.modified().ok(), read].into_iter().flatten().any(|at| at > limit) {
        return None;
    }
    if found.is_dir() {
        let mut bytes = 0;
        for entry in std::fs::read_dir(path).ok()? {
            let inside = entry.ok()?.path();
            // A link inside goes away with its folder, and what it points at stays.
            if !std::fs::symlink_metadata(&inside).ok()?.file_type().is_symlink() {
                bytes += weigh(&inside, limit, aged)?;
            }
        }
        return Some(bytes);
    }
    // Only when nobody else has it open. To write is also refused for a program or a library that is loaded.
    std::fs::OpenOptions::new().access_mode(DELETE | WRITE_DATA).share_mode(0).open(path).ok()?;
    Some(found.len())
}

// ---------- hibernation ----------

/// None when Windows does not say, so that nothing is ever looked for or started by a name alone.
pub fn system_directory() -> Option<PathBuf> {
    let mut path = [0u16; 260];
    let long = unsafe { GetSystemDirectoryW(Some(&mut path)) } as usize;
    (long > 0 && long < path.len()).then(|| PathBuf::from(String::from_utf16_lossy(&path[..long])))
}

/// One of Windows' own programs. By its name alone it would be looked for beside Glimt first, where any program can put another one.
pub fn system_program(name: &str) -> Option<std::process::Command> {
    Some(std::process::Command::new(system_directory()?.join(name)))
}

/// The size of the hibernation file. Asking the folder about it needs no rights.
pub fn hiber_size() -> Option<u64> {
    let drive = system_directory()?.components().take(2).collect::<PathBuf>();
    let path: Vec<u16> = drive.join("hiberfil.sys").as_os_str().encode_wide().chain([0]).collect();
    let mut found = WIN32_FIND_DATAW::default();
    let search = unsafe { FindFirstFileW(PCWSTR(path.as_ptr()), &mut found) }.ok()?;
    _ = unsafe { FindClose(search) };
    Some((found.nFileSizeHigh as u64) << 32 | found.nFileSizeLow as u64)
}

/// Lets Windows' own program turn hibernation on or off, with Windows' own question about an administrator. Err(1223) when the user said no.
fn hibernate(on: bool, window: HWND) -> std::result::Result<(), u32> {
    if cfg!(test) {
        return Err(1223); // a test never starts it and never asks
    }
    let folder = system_directory().ok_or(3u32)?; // "path not found"
    let program = HSTRING::from(folder.join("powercfg.exe").as_os_str());
    let arguments = if on { w!("/hibernate on") } else { w!("/hibernate off") };
    let mut run = SHELLEXECUTEINFOW { cbSize: size_of::<SHELLEXECUTEINFOW>() as u32, fMask: SEE_MASK_NOCLOSEPROCESS, hwnd: window, lpVerb: w!("runas"), lpFile: PCWSTR(program.as_ptr()), lpParameters: arguments, nShow: SW_HIDE.0, ..Default::default() };
    unsafe {
        ShellExecuteExW(&mut run).map_err(|e| (e.code().0 & 0xFFFF) as u32)?;
        WaitForSingleObject(run.hProcess, INFINITE);
        _ = CloseHandle(run.hProcess);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// People start Glimt from their downloads, where any page can put a curl.exe. And Windows can lie on another disk.
    #[test]
    fn programs_of_windows_are_only_started_where_windows_lies() {
        for (file, source) in [("ads", include_str!("ads.rs")), ("apps", include_str!("apps.rs")), ("clean", include_str!("clean.rs")), ("flight", include_str!("flight.rs")), ("lens", include_str!("lens.rs")), ("mac", include_str!("mac.rs")), ("mac_controls", include_str!("mac_controls.rs")), ("mac_settings", include_str!("mac_settings.rs")), ("pointer", include_str!("pointer.rs")), ("main", include_str!("main.rs")), ("settings", include_str!("settings.rs")), ("shell", include_str!("shell.rs")), ("trust", include_str!("trust.rs")), ("update", include_str!("update.rs")), ("watch", include_str!("watch.rs"))] {
            let mut tests = false;
            for line in source.lines() {
                tests |= line.ends_with("tests {") && !line.starts_with(' ');
                assert!(tests || !line.contains("Command::new(\"") && !line.contains("Command::new(r\""), "{file}: {line}");
                tests &= line != "}";
            }
        }
        // The menus name some of them without a folder.
        for (name, end) in [("taskmgr.exe", r"\system32\taskmgr.exe"), ("DisplaySwitch.exe", r"\system32\displayswitch.exe"), ("explorer.exe", r"windows\explorer.exe"), ("ms-settings:about", "ms-settings:about"), ("nothing.exe", "nothing.exe")] {
            assert!(crate::sys::in_full(name).to_lowercase().ends_with(end), "{name}");
        }
        assert!(system_directory().unwrap().join(r"..\explorer.exe").exists());
        assert!(system_program("curl.exe").unwrap().arg("--version").output().unwrap().stdout.starts_with(b"curl"));
    }
    use std::fs::{File, FileTimes};
    use std::os::windows::fs::FileTimesExt;

    fn set(keys: &[&str]) -> BTreeSet<String> {
        keys.iter().map(|k| k.to_string()).collect()
    }

    /// A made-up computer with these apps.
    pub(crate) fn seen(packages: &[&str]) -> Seen {
        let apps = packages.iter().map(|p| App { order: unwanted(p).unwrap(), package: p.to_string(), full_name: format!("{p}_1"), display: String::new() }).collect();
        Seen { apps, facts: Facts { build: 26100, records: true, ..Default::default() }, ..Default::default() }
    }

    /// A corner of the registry where nothing is, so that every switch is offered and none is on.
    const NOWHERE: &str = r"Software\GlimtTestNothing\";

    #[test]
    fn the_rows_say_what_is_true_of_this_computer() {
        let mut here = seen(&["Microsoft.SkypeApp", "MSTeams", "Microsoft.WindowsFeedbackHub", "Microsoft.Copilot"]);
        here.apps[0].display = "ms-resource:AppName".into();
        here.apps[1].display = "Teams på svenska".into();
        here.programs = vec![Program { value: "OneDrive".into(), name: "OneDrive".into(), file: "onedrive.exe".into(), on: true }, Program { value: "x".into(), name: "X".into(), file: "x.exe".into(), on: false }];
        here.junk = [0, 5, 0];
        let find = |rows: &[Row], key: &str| rows.iter().find(|r| r.key == key).unwrap().clone();
        let found = rows(NOWHERE, &here, &set(&["ads"]), &set(&["app Microsoft.BingNews", "sleep"]));
        assert_eq!(find(&found, "app Microsoft.SkypeApp").name, t("Skype"));
        assert_eq!(find(&found, "app MSTeams").name, "Teams på svenska");
        assert_eq!((find(&found, "app Microsoft.Copilot").group, find(&found, "app MSTeams").level, find(&found, "app Microsoft.WindowsFeedbackHub").level), (tab::AI, 1, 0));
        let gone = find(&found, "app Microsoft.BingNews");
        assert!(gone.done && gone.ours && gone.what == What::Gone && gone.store() == "9WZDNCRFHVFW");
        assert!(find(&found, "fix ads").ours && !find(&found, "fix ads").done && !find(&found, "fix adid").ours);
        assert_eq!((find(&found, "fix capture").level, find(&found, "fix lock").level, find(&found, "fix account").level), (1, BY_HAND, 1));
        let cloud = find(&found, "start OneDrive");
        assert!(cloud.level == BY_HAND && !cloud.done && cloud.detail == t("Filer sparas inte till molnet förrän du startar det"));
        assert!(find(&found, "start x").done && !find(&found, "start x").ours);
        assert!(find(&found, "sleep").done && find(&found, "sleep").ours);
        assert_eq!(found.iter().filter(|r| r.what == What::Junk).map(|r| r.order).collect::<Vec<_>>(), [1], "what weighs nothing is not shown");
        assert_eq!(found.iter().filter(|r| r.what == What::Link).count(), LINKS.len() - 1, "no Copilot program");
        assert!(found.is_sorted_by_key(|r| (r.group, r.level)) && found.iter().all(|r| r.group != tab::ELSEWHERE));

        here.facts = Facts { build: 19045, managed: true, flighting: true, records: false, battery: true };
        (here.hiber, here.copilot) = (Some(7), true);
        let found = rows(NOWHERE, &here, &set(&[]), &set(&[]));
        assert_eq!((find(&found, "app MSTeams").level, find(&found, "app Microsoft.WindowsFeedbackHub").level, find(&found, "fix capture").level), (BY_HAND, BY_HAND, BY_HAND));
        assert!(found.iter().all(|r| r.key != "fix account"), "only on Windows 11");
        let sleep = find(&found, "sleep");
        assert!(!sleep.done && sleep.level == BY_HAND && sleep.bytes == 7 && sleep.admin() && sleep.detail.contains(t("Tar batteriet slut kan datorn inte spara det du höll på med. Snabbstart försvinner också")));
        assert_eq!(found.iter().filter(|r| r.what == What::Link).count(), LINKS.len());
    }

    #[test]
    fn what_comes_back_is_told_once() {
        let mut here = seen(&["Microsoft.BingNews"]);
        here.hiber = Some(1);
        here.programs = vec![Program { value: "a".into(), name: "A".into(), file: "a.exe".into(), on: true }];
        let before = set(&["adid"]);
        let (mut cleaned, mut told) = (set(&["app Microsoft.BingNews", "start a", "sleep"]), set(&[]));
        let found = rows(NOWHERE, &here, &before, &cleaned);
        let back = returned(&found, &before, &cleaned, &told);
        assert_eq!(back.iter().map(|b| b.0.as_str()).collect::<Vec<_>>(), ["app Microsoft.BingNews", "fix adid", "start a", "sleep"]);
        told.extend(back.into_iter().map(|b| b.0));
        let starts = set(&["a"]);
        settle(&found, Some(&starts), &mut cleaned, &mut told);
        assert_eq!(cleaned, set(&[]), "what is back is no longer cleaned");
        assert!(returned(&found, &before, &cleaned, &told).is_empty(), "only once");
        // Cleaned again, and back again: that is news.
        cleaned.insert("start a".into());
        here.programs[0].on = false;
        settle(&rows(NOWHERE, &here, &before, &cleaned), Some(&starts), &mut cleaned, &mut told);
        assert!(!told.contains("start a") && told.contains("fix adid") && cleaned.contains("start a"));
        here.programs[0].on = true;
        assert_eq!(returned(&rows(NOWHERE, &here, &before, &cleaned), &before, &cleaned, &told).len(), 1);

        // A look that failed empties nothing.
        let kept = set(&["app Microsoft.BingNews", "start a", "sleep"]);
        let (mut cleaned, mut told) = (kept.clone(), kept.clone());
        settle(&[], None, &mut cleaned, &mut told);
        assert_eq!((&cleaned, &told), (&kept, &kept));
        // A program that is gone is forgotten, and hibernation that is still off is not.
        (here.programs, here.hiber) = (vec![], None);
        cleaned.remove("app Microsoft.BingNews");
        // But not while only its file is away, or when Windows would not tell what starts.
        for starts in [Some(&starts), None] {
            settle(&rows(NOWHERE, &here, &before, &cleaned), starts, &mut cleaned, &mut told);
            assert_eq!(cleaned, set(&["sleep", "start a"]));
        }
        settle(&rows(NOWHERE, &here, &before, &cleaned), Some(&set(&[])), &mut cleaned, &mut told);
        assert_eq!(cleaned, set(&["sleep"]));
    }

    #[test]
    fn only_what_happened_is_said() {
        let said = |done, freed, switched, denied| summary(done, freed, switched, denied, &[], &[], false, false);
        assert_eq!(said(0, 0, false, None), "");
        assert_eq!(said(2, 0, false, None), fill("{} rensade.", 2));
        let freed = said(1, 3 << 29, true, None);
        assert_eq!(freed, [t("1 rensad.").into(), fill("{} frigjort.", size(3 << 29)), t("En del syns först när du loggat ut och in.").into()].join(" "));
        assert_eq!(said(0, 0, false, Some(false)), t("Administratören sa nej: vilolägesfilen är kvar."));
        assert_eq!(summary(0, 0, false, None, &[], &[], true, false), t("Viloläget är på igen."), "nothing was cleaned");
        let failed = [("A".to_string(), "Why.".to_string()), ("B".to_string(), String::new())];
        // What went wrong comes first.
        let said = summary(3, 0, false, Some(false), &failed, &["C".to_string()], false, true);
        let wrong = format!("{} {}. {}{}. Why.", t("Administratören sa nej: vilolägesfilen är kvar."), fill("Windows vägrade: {}", "C"), fill("Kunde inte ta bort {}", "A"), fill(" och {} till", 1));
        assert_eq!(said, format!("{wrong} {} {}", t("Grafikkortets filer får vara kvar medan ett spel körs."), fill("{} rensade.", 3)));
        assert_eq!((size(1), size(5 << 20), size(3 << 30).replace(',', ".")), ("1 KB".into(), "5 MB".into(), "3.0 GB".into()));
    }

    /// Nothing is deleted here: what would delete is made up.
    #[test]
    fn junk_counts_only_when_something_went_and_the_graphics_wait_for_the_game() {
        let asked = Mutex::new(vec![]);
        let clear = |i| {
            asked.lock().unwrap().push(i);
            [5, 0, 7][i]
        };
        assert_eq!(throw(&[0, 1, 2], false, clear), (2, 12, vec![t(JUNK[1].1).to_string()], false));
        asked.lock().unwrap().clear();
        assert_eq!(throw(&[0, 2], true, clear), (1, 5, vec![], true));
        assert_eq!((JUNK[2].0, &*asked.lock().unwrap()), ("shaders", &vec![0]));
    }

    #[test]
    fn the_question_names_what_cannot_be_taken_back() {
        let mut here = seen(&["Microsoft.SkypeApp", "Microsoft.BingNews"]);
        (here.hiber, here.junk) = (Some(1 << 30), [0, 12 << 20, 0]);
        let all = rows(NOWHERE, &here, &set(&[]), &set(&[]));
        let chosen: Vec<Row> = all.iter().filter(|r| r.what != What::Link).cloned().collect();
        let (title, text) = question(&chosen);
        assert_eq!(title, fill("Rensa {} saker?", chosen.len()));
        for row in &chosen {
            assert_eq!(text.contains(&row.name), row.unfetchable() || row.what == What::Junk, "{}", row.name);
        }
        let admin = t("Windows frågar efter administratör för vilolägesfilen. Säger du nej görs allt annat ändå.");
        assert!(text.contains(admin) && text.contains("12 MB") && text.ends_with(t("Inställningar ångrar du under Rensat. Appar med Hämta kan du installera igen, men tomma.")));
        let (title, text) = question(&chosen.iter().filter(|r| r.what == What::Junk).cloned().collect::<Vec<_>>());
        assert_eq!(title, t("Rensa en sak?"));
        assert_eq!(text, fill("Raderas för gott: {}", format!("{} (12 MB)", t("Kraschfiler äldre än en vecka"))));
    }

    #[test]
    fn looking_works_and_a_test_never_changes_anything() {
        _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        installed().unwrap();
        // Only read: what the panel asks about this computer.
        assert!(facts().build >= 10000 && app_data().is_some_and(|data| data.join("Local").is_dir()));
        _ = (pending(), hiber_size());
        assert!(remove("Glimt.FinnsInte_1.0.0.0_x64__8wekyb3d8bbwe").is_err());
        assert_eq!((hibernate(false, HWND::default()), hibernate(true, HWND::default())), (Err(1223), Err(1223)));
        let asked = Mutex::new(0);
        let row = Row { group: 0, level: 0, order: 0, what: What::App("x".into()), key: "app x".into(), name: "x".into(), detail: String::new(), done: false, ours: false, bytes: 0 };
        let work = Work { apps: vec![row], junk: vec![0, 1], sleep: Some(false), ..Default::default() };
        let report = carry_out(Job { work, root: NOWHERE.into(), ..Default::default() }, &|_| *asked.lock().unwrap() += 1);
        assert!(report.message.is_empty() && report.strike.is_empty() && *asked.lock().unwrap() == 0);
        assert!(!report.rows.is_empty());
    }

    #[test]
    fn a_line_of_the_run_key_names_its_program() {
        let windows = std::env::var("SystemRoot").unwrap();
        let expected = |line: &str| program_of(line).map(|p| p.to_string_lossy().to_lowercase());
        let notepad = Some(format!(r"{windows}\notepad.exe").to_lowercase());
        assert_eq!(expected(&format!(r#""{windows}\notepad.exe" /x"#)), notepad);
        assert_eq!(expected(r"%SystemRoot%\notepad.exe -y"), notepad);
        assert!(expected("notepad").is_some_and(|p| p.ends_with("notepad.exe")));
        assert_eq!(expected(r"C:\finns\inte.exe /a"), None);
        assert_eq!(expected(&format!("\"{}\"", std::env::current_exe().unwrap().display())), None, "Glimt itself");
        let folder = std::env::temp_dir().join(format!("glimt med mellanslag {}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        File::create(folder.join("ett program.exe")).unwrap();
        assert!(expected(&format!(r"{}\ett program.exe --tyst", folder.display())).is_some());
        std::fs::remove_dir_all(folder).unwrap();
    }

    /// Ten days old in every way.
    fn age(path: &Path) {
        let then = SystemTime::now() - Duration::from_secs(10 * 24 * 60 * 60);
        let times = FileTimes::new().set_created(then).set_modified(then).set_accessed(then);
        // A folder can only be opened with this flag, and only for its attributes.
        const WRITE_ATTRIBUTES: u32 = 0x100;
        const BACKUP_SEMANTICS: u32 = 0x0200_0000;
        std::fs::OpenOptions::new().access_mode(WRITE_ATTRIBUTES).custom_flags(BACKUP_SEMANTICS).open(path).unwrap().set_times(times).unwrap();
    }

    #[test]
    fn only_old_and_unused_files_go() {
        let base = std::env::temp_dir().join(format!("glimt-rensa-{}", std::process::id()));
        _ = std::fs::remove_dir_all(&base);
        let (folder, outside) = (base.join("in"), base.join("ute"));
        for d in [&folder, &outside] {
            std::fs::create_dir_all(d).unwrap();
        }
        let put = |path: PathBuf, old: bool| {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, [0; 100]).unwrap();
            if old {
                age(&path);
            }
            path
        };
        let old = put(folder.join("gammal"), true);
        let young = put(folder.join("ny"), false);
        let mixed = put(folder.join(r"blandad\gammal"), true);
        put(folder.join(r"blandad\ny"), false);
        let held = put(folder.join("öppen"), true);
        let waits = put(folder.join(r"väntar\fil"), true);
        let kept = put(outside.join("kvar"), true);
        let linked = std::os::windows::fs::symlink_dir(&outside, folder.join("länk")).is_ok();
        for d in ["blandad", "väntar"] {
            age(&folder.join(d));
        }
        let open = std::fs::OpenOptions::new().read(true).share_mode(0).open(&held).unwrap();
        let keep = [format!("{}", waits.display()).to_uppercase()];
        let nobody = Path::new("");
        assert_eq!(sweep(&folder, 7, false, &keep, nobody), 100);
        assert!(old.exists(), "measuring removes nothing");
        assert_eq!(sweep(&folder, 7, true, &keep, nobody), 100);
        assert!(!old.exists() && young.exists() && mixed.exists() && held.exists() && waits.exists() && kept.exists());
        assert!(!linked || folder.join("länk").exists());
        drop(open);
        assert_eq!(sweep(&folder, 7, true, &[], nobody), 200);
        assert!(!held.exists() && !waits.exists() && kept.exists());
        assert_eq!(sweep(&base.join("finns inte"), 7, true, &[], nobody), 0);
        std::fs::remove_dir_all(base).unwrap();
    }

    /// A program that lives in a folder of its own among the temporary files, with a library that it has loaded.
    #[test]
    fn a_folder_that_a_running_program_lives_in_is_left_whole() {
        use windows::Win32::Foundation::FreeLibrary;
        use windows::Win32::System::LibraryLoader::LoadLibraryW;
        let base = std::env::temp_dir().join(format!("glimt-laddad-{}", std::process::id()));
        _ = std::fs::remove_dir_all(&base);
        let program = base.join("program");
        std::fs::create_dir_all(&program).unwrap();
        let (library, data) = (program.join("glimt_prov_laddad.dll"), program.join("data.bin"));
        std::fs::copy(system_directory().unwrap().join("version.dll"), &library).unwrap();
        std::fs::write(&data, [0; 100]).unwrap();
        let old = || [&library, &data, &program].into_iter().for_each(|p| age(p));
        let loaded = unsafe { LoadLibraryW(&HSTRING::from(library.as_os_str())) }.unwrap();
        old();
        assert_eq!(sweep(&base, 7, true, &[], Path::new("")), 0);
        assert!(library.exists() && data.exists());
        unsafe { FreeLibrary(loaded) }.unwrap();
        old();
        assert!(sweep(&base, 7, true, &[], Path::new("")) > 100);
        assert!(!program.exists());
        std::fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn a_path_written_another_way_is_still_the_same_path() {
        use windows::Win32::Storage::FileSystem::GetShortPathNameW;
        let base = std::env::temp_dir().join(format!("glimt-korta-namn-{}", std::process::id()));
        _ = std::fs::remove_dir_all(&base);
        let folder = base.join("tillfälliga filer");
        let (waiting, program, free) = (folder.join("väntar på omstart"), folder.join("glimts egen mapp"), folder.join("övergiven mapp"));
        for d in [&waiting, &program, &free] {
            std::fs::create_dir_all(d).unwrap();
            std::fs::write(d.join("programfil.exe"), [0; 100]).unwrap();
            age(&d.join("programfil.exe"));
            age(d);
        }
        // The short name where the disk gives one, otherwise the long one again.
        let short = |p: &Path| {
            let mut out = [0u16; 1024];
            let long = unsafe { GetShortPathNameW(&HSTRING::from(p.as_os_str()), Some(&mut out)) } as usize;
            assert!(long > 0 && long < out.len());
            String::from_utf16_lossy(&out[..long])
        };
        let round = |p: &Path| format!(r"{}\..\{}\{}", folder.display(), "Tillfälliga Filer", p.file_name().unwrap().to_string_lossy().to_uppercase());
        println!("short name: {}", short(&waiting));
        for (keep, own) in [(short(&waiting), short(&program.join("programfil.exe"))), (round(&waiting), round(&program) + r"\PROGRAMFIL.EXE"), (round(&waiting) + r"\finns inte än", round(&program) + r"\programfil.exe")] {
            assert_eq!(sweep(&folder, 7, false, &[keep.clone()], Path::new(&own)), 100, "{keep} {own}");
        }
        let round_folder = PathBuf::from(format!(r"{}\..\tillfälliga filer", folder.display()));
        assert_eq!(sweep(&round_folder, 7, true, &[short(&waiting)], Path::new(&short(&program.join("programfil.exe")))), 100);
        assert!(waiting.exists() && program.exists() && !free.exists());
        std::fs::remove_dir_all(base).unwrap();
    }
}
