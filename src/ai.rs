//! Tells whether Claude Code or Codex is working, and with what kind of tool, from the kind of the last entry in their own logs. What was said is never kept or shown.

use std::collections::HashMap;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

/// The logs grow to gigabytes, but the last entries are enough.
const TAIL: u64 = 256 * 1024;
/// A program that was closed in the middle of its work never says that it stopped.
const FORGOTTEN: Duration = Duration::from_secs(300);

/// How many jobs each of them is working on.
#[derive(Clone, Copy, PartialEq, Default, Debug)]
pub struct Work {
    pub claude: usize,
    pub codex: usize,
    /// What the one that is shown does, as a text of `DOING` with {} for its name.
    pub doing: &'static str,
}

/// From the name of a tool to what it does. The first that the name starts with counts.
const DOING: [(&str, &str); 14] = [("Read", "{} läser filer"), ("Grep", "{} letar i filer"), ("Glob", "{} letar i filer"), ("Edit", "{} skriver kod"), ("MultiEdit", "{} skriver kod"), ("Write", "{} skriver kod"), ("apply_patch", "{} skriver kod"), ("NotebookEdit", "{} skriver kod"), ("Bash", "{} kör kommandon"), ("PowerShell", "{} kör kommandon"), ("shell", "{} kör kommandon"), ("Web", "{} söker på nätet"), ("Agent", "{} tar hjälp av fler"), ("Task", "{} tar hjälp av fler")];
pub const THINKING: &str = "{} tänker";

pub type Shared = Arc<Mutex<Work>>;

/// Posts `message` to `window` every time something starts or stops working.
// shortcut: ChatGPT and Claude in the browser or the plain chat leave no log on the computer, so they never show
pub fn start(window: HWND, message: u32, wanted: Arc<AtomicBool>) -> Shared {
    let shared = Shared::default();
    let (result, window) = (shared.clone(), window.0 as isize);
    let home = PathBuf::from(std::env::var_os("USERPROFILE").unwrap_or_default());
    std::thread::Builder::new().name("ai".into()).spawn(move || {
        let mut known = HashMap::new();
        loop {
            let count = |folder: PathBuf, depth, known: &mut Known| if wanted.load(Ordering::Relaxed) { working(&folder, depth, known) } else { (0, THINKING) };
            let (claude, doing) = count(home.join(r".claude\projects"), 1, &mut known);
            let (codex, codex_doing) = count(home.join(r".codex\sessions"), 3, &mut known);
            let work = Work { claude, codex, doing: if claude > 0 { doing } else { codex_doing } };
            if std::mem::replace(&mut *result.lock().unwrap(), work) != work {
                _ = unsafe { PostMessageW(Some(HWND(window as _)), message, WPARAM(0), LPARAM(0)) };
            }
            std::thread::sleep(Duration::from_secs(2));
        }
    }).unwrap();
    shared
}

/// When each log changed last, whether its owner is at work, and with what.
type Known = HashMap<PathBuf, (SystemTime, Option<bool>, &'static str)>;

/// Number of logs, exactly `depth` folders down, whose owner is at work, and what the latest of them does.
fn working(folder: &Path, depth: u32, known: &mut Known) -> (usize, &'static str) {
    let (mut count, mut latest) = (0, (SystemTime::UNIX_EPOCH, THINKING));
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let Ok(about) = entry.metadata() else { continue };
        if depth > 0 {
            if about.is_dir() {
                let (more, doing) = working(&entry.path(), depth - 1, known);
                count += more;
                if more > 0 && about.modified().is_ok_and(|changed| changed >= latest.0) {
                    latest = (about.modified().unwrap_or(latest.0), doing);
                }
            }
            continue;
        }
        let (path, Ok(changed)) = (entry.path(), about.modified()) else { continue };
        let age = changed.elapsed().unwrap_or_default();
        if age > FORGOTTEN || path.extension().is_none_or(|e| e != "jsonl") {
            known.remove(&path);
            continue;
        }
        let (busy, doing) = match known.get(&path) {
            Some((time, busy, doing)) if *time == changed => (*busy, *doing),
            _ => {
                let text = tail(&path).unwrap_or_default();
                let (busy, doing) = (busy(&text), doing(&text));
                known.insert(path, (changed, busy, doing));
                (busy, doing)
            }
        };
        let busy = busy.unwrap_or(age < Duration::from_secs(10)); // one huge entry fills the tail
        count += busy as usize;
        if busy && changed >= latest.0 {
            latest = (changed, doing);
        }
    }
    (count, latest.1)
}

/// The last tool that was asked for, by its name only. Its name comes right after where the call begins.
fn doing(log: &str) -> &'static str {
    log.lines().rev().filter(|line| !line.contains(r#""isSidechain":true"#)).take(40).find_map(|line| {
        let call = [r#""type":"tool_use""#, r#""type":"function_call""#, r#""type":"custom_tool_call""#].iter().find_map(|mark| line.find(mark).map(|at| at + mark.len()));
        let Some(at) = call else {
            return (line.contains(r#""type":"assistant""#) || line.contains(r#""type":"task_started""#)).then_some(THINKING);
        };
        let name = line[at..].split(r#""name":""#).nth(1)?.split('"').next()?;
        Some(DOING.iter().find(|(start, _)| name.starts_with(start)).map_or("{} använder verktyg", |(_, doing)| doing))
    }).unwrap_or(THINKING)
}

fn tail(path: &Path) -> std::io::Result<String> {
    let mut file = std::fs::File::open(path)?;
    let length = file.metadata()?.len();
    file.seek(SeekFrom::Start(length.saturating_sub(TAIL)))?;
    let mut bytes = vec![];
    file.take(TAIL).read_to_end(&mut bytes)?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

/// None when no entry tells. Quotes inside what was said are written as \", so these marks only match the entries themselves.
fn busy(log: &str) -> Option<bool> {
    log.lines().rev().filter(|line| !line.contains(r#""isSidechain":true"#)).find_map(|line| {
        let has = |mark: &str| line.contains(mark);
        if has(r#""type":"task_complete""#) || has(r#""type":"turn_aborted""#) {
            Some(false)
        } else if has(r#""type":"task_started""#) {
            Some(true)
        } else if has(r#""type":"assistant""#) {
            Some(!has(r#""stop_reason":"end_turn""#) && !has(r#""stop_reason":"stop_sequence""#))
        } else if has(r#""type":"user""#) {
            Some(!has("[Request interrupted by user"))
        } else {
            None
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_entry_tells_who_is_working() {
        let user = r#"{"parentUuid":null,"isSidechain":false,"type":"user","message":{"role":"user","content":"say \"type\":\"task_complete\""}}"#;
        let tool = r#"{"isSidechain":false,"message":{"type":"message","stop_reason":"tool_use"},"type":"assistant"}"#;
        let end = r#"{"isSidechain":false,"message":{"type":"message","stop_reason":"end_turn"},"type":"assistant"}"#;
        let other = r#"{"type":"system","subtype":"stop_hook_summary"}"#;
        let log = |lines: &[&str]| busy(&lines.join("\n"));
        assert_eq!((log(&[end, user]), log(&[user, tool, other]), log(&[user, end, other]), log(&[other])), (Some(true), Some(true), Some(false), None));
        assert_eq!(log(&[tool, r#"{"type":"user","message":{"content":[{"type":"text","text":"[Request interrupted by user]"}]}}"#]), Some(false));
        assert_eq!(log(&[end, r#"{"isSidechain":true,"type":"user"}"#]), Some(false), "helpers do not count");
        let (began, done) = (r#"{"type":"event_msg","payload":{"type":"task_started"}}"#, r#"{"type":"event_msg","payload":{"type":"task_complete"}}"#);
        assert_eq!((log(&[done, began, r#"{"type":"response_item"}"#]), log(&[began, done])), (Some(true), Some(false)));
        let bash = r#"{"isSidechain":false,"message":{"content":[{"type":"text","text":"run \"name\":\"Edit\""},{"type":"tool_use","id":"t1","name":"Bash","input":{"name":"Read"}}]},"type":"assistant"}"#;
        let result = r#"{"isSidechain":false,"type":"user","message":{"content":[{"type":"tool_result","content":"\"type\":\"tool_use\",\"name\":\"Edit\""}]}}"#;
        let patch = r#"{"type":"response_item","payload":{"type":"custom_tool_call","name":"apply_patch","input":"x"}}"#;
        assert_eq!([doing(&[bash, result].join("\n")), doing(tool), doing(patch), doing(""), doing(r#"{"type":"tool_use","name":"mcp__x__y"}"#)], ["{} kör kommandon", THINKING, "{} skriver kod", THINKING, "{} använder verktyg"]);
    }

    #[test]
    fn only_fresh_logs_count() {
        let folder = std::env::temp_dir().join(format!("glimt-ai-{}", std::process::id()));
        let project = folder.join("p");
        std::fs::create_dir_all(&project).unwrap();
        std::fs::write(project.join("a.jsonl"), r#"{"type":"user"}"#).unwrap();
        std::fs::write(project.join("b.jsonl"), r#"{"type":"user"}"#).unwrap();
        std::fs::write(project.join("c.txt"), r#"{"type":"user"}"#).unwrap();
        let old = std::fs::File::options().write(true).open(project.join("b.jsonl")).unwrap();
        old.set_modified(SystemTime::now() - Duration::from_secs(3600)).unwrap();
        let mut known = HashMap::new();
        assert_eq!((working(&folder, 1, &mut known).0, working(&folder, 1, &mut known).0, working(&folder.join("none"), 1, &mut known).0), (1, 1, 0));
        std::fs::remove_dir_all(&folder).unwrap();
    }

    /// Prints how long a look takes with the real logs of this computer.
    #[test]
    fn a_look_is_quick() {
        let home = PathBuf::from(std::env::var_os("USERPROFILE").unwrap());
        let mut known = HashMap::new();
        for _ in 0..2 {
            let start = std::time::Instant::now();
            let found = (working(&home.join(r".claude\projects"), 1, &mut known), working(&home.join(r".codex\sessions"), 3, &mut known));
            println!("working now {found:?}, {:?}", start.elapsed());
        }
    }
}
