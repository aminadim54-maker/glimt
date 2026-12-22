//! Notices when the user is in a call, from which programs listen to a microphone right now. Nothing is recorded and no sound is ever read, only how loud it is.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::S_OK;
use windows::Win32::Media::Audio::Endpoints::{IAudioEndpointVolume, IAudioMeterInformation};
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree};
use windows::core::{HSTRING, Interface, Result};

use crate::{shell, sys};

/// Programs that are made for calls. Others also listen, such as games and recorders, and are no calls.
const PROGRAMS: [(&str, &str); 20] = [
    ("discord", "Discord"), ("discordptb", "Discord"), ("discordcanary", "Discord"), ("vesktop", "Discord"), ("ms-teams", "Microsoft Teams"), ("teams", "Microsoft Teams"), ("zoom", "Zoom"),
    ("whatsapp", "WhatsApp"), ("whatsapp.root", "WhatsApp"), ("signal", "Signal"), ("telegram", "Telegram"), ("slack", "Slack"), ("skype", "Skype"), ("viber", "Viber"), ("messenger", "Messenger"),
    ("ciscocollabhost", "Webex"), ("phoneexperiencehost", "Phone Link"), ("ts3client_win64", "TeamSpeak"), ("teamspeak", "TeamSpeak"), ("mumble", "Mumble"),
];
const BROWSERS: [&str; 8] = ["chrome", "msedge", "firefox", "brave", "opera", "vivaldi", "arc", "zen"];
/// What the title of a browser says during a call.
const PAGES: [(&str, &str); 8] = [("Meet", "Google Meet"), ("Microsoft Teams", "Microsoft Teams"), ("Discord", "Discord"), ("Zoom", "Zoom"), ("WhatsApp", "WhatsApp"), ("Messenger", "Messenger"), ("Slack", "Slack"), ("Webex", "Webex")];

/// Spoken messages and searches use the microphone too, but not for long.
const SURE: Duration = Duration::from_secs(5);
/// A program can let go of the microphone for a moment, for example when the user changes headset.
const LOST: Duration = Duration::from_secs(4);

/// A program and the sound device that it uses right now.
pub type Use = (String, String);

#[derive(Clone, Default, PartialEq, Debug)]
pub struct Heard {
    pub listens: Vec<Use>,
    pub plays: Vec<Use>,
    /// Every microphone there is, and whether it is turned off in Windows.
    pub muted: Mics,
    /// Those that Windows uses when a program asks for no special one.
    pub usual: Vec<String>,
    /// How many orders had been carried out before this look, and the microphones that refused to be turned off.
    pub told: u32,
    pub refused: Vec<String>,
}

pub type Mics = Vec<(String, bool)>;

/// Turns these microphones off or on.
pub type Order = (Vec<String>, bool);

#[derive(Clone, PartialEq, Debug)]
pub struct Call {
    pub program: String,
    pub name: String,
    pub since: Instant,
    /// The microphone it uses.
    pub device: String,
}

#[derive(Default)]
pub struct Calls {
    pub now: Option<Call>,
    /// Listens, but not for long enough yet.
    maybe: Option<(String, Instant)>,
    /// When it stopped listening.
    lost: Option<Instant>,
}

fn stem(program: &str) -> String {
    Path::new(program).file_stem().unwrap_or_default().to_string_lossy().to_lowercase()
}

fn is_browser(program: &str) -> bool {
    BROWSERS.contains(&stem(program).as_str())
}

/// What to call it, or None if it is nothing that people talk in.
fn name_of(program: &str, titles: &dyn Fn(&str) -> Vec<String>) -> Option<String> {
    let own = stem(program);
    if let Some((_, name)) = PROGRAMS.iter().find(|p| p.0 == own) {
        return Some((*name).into());
    }
    is_browser(program).then(|| {
        let titles = titles(program);
        PAGES.iter().find(|page| titles.iter().any(|title| title.contains(page.0))).map_or_else(|| sys::name_of(program), |page| page.1.into())
    })
}

impl Calls {
    /// Nothing that could be a call either.
    pub fn none(&self) -> bool {
        self.now.is_none() && self.maybe.is_none()
    }

    /// Takes in who listens and plays. `titles` gives the titles of the windows of a program.
    pub fn step(&mut self, heard: &Heard, now: Instant, titles: &dyn Fn(&str) -> Vec<String>) {
        if let Some(call) = &mut self.now {
            let uses = |all: &[Use]| all.iter().find(|u| u.0.eq_ignore_ascii_case(&call.program)).map(|u| u.1.clone());
            let device = uses(&heard.listens);
            // Some let go of the microphone while it is off in the program itself, but the others are still heard.
            let goes_on = device.is_some() || !is_browser(&call.program) && uses(&heard.plays).is_some();
            if let Some(device) = device {
                call.device = device;
            }
            if goes_on {
                self.lost = None;
                return;
            }
            if now - *self.lost.get_or_insert(now) < LOST {
                return;
            }
            // Another call may have gone on beside it, and is looked for in the same step, so that the microphone is not turned on in it.
            (self.now, self.lost, self.maybe) = (None, None, None);
        }
        let Some((program, device, name)) = heard.listens.iter().find_map(|(program, device)| Some((program, device, name_of(program, titles)?))) else {
            self.maybe = None;
            return;
        };
        let since = match &self.maybe {
            Some((before, since)) if before == program => *since,
            _ => now,
        };
        self.maybe = Some((program.clone(), since));
        if now - since >= SURE {
            self.now = Some(Call { program: program.clone(), name, since, device: device.clone() });
        }
    }
}

/// A voice search flickers on and off, so a program must have listened this long before it shows, and be gone this long before it hides.
const FLICKER: Duration = Duration::from_secs(2);

/// A program that listens to the microphone and is nothing that people talk in.
struct Other {
    program: String,
    name: String,
    /// When it was heard first and last.
    since: Instant,
    heard: Instant,
}

/// All of them that listen now, the latest last. Some listen all day, and must not hide one that begins.
#[derive(Default)]
pub struct Others(Vec<Other>);

impl Others {
    /// Takes in who listens. `own` is Glimt's program and `windows` the folder of Windows, whose services can listen all the time: neither shows. `name` is asked once, when a program begins.
    pub fn step(&mut self, heard: &Heard, now: Instant, own: &str, windows: &str, name: &dyn Fn(&str) -> String) {
        let windows = format!(r"{}\", windows.to_lowercase());
        for (program, _) in &heard.listens {
            if let Some(known) = self.0.iter_mut().find(|o| o.program.eq_ignore_ascii_case(program)) {
                known.heard = now;
            } else if !PROGRAMS.iter().any(|p| p.0 == stem(program)) && !is_browser(program) && !program.eq_ignore_ascii_case(own) && !program.to_lowercase().starts_with(&windows) {
                self.0.push(Other { program: program.clone(), name: name(program), since: now, heard: now });
            }
        }
        // One that shows is still there after a moment of silence.
        self.0.retain(|o| o.heard == now || o.heard - o.since >= FLICKER && now - o.heard <= FLICKER);
    }

    /// The name of the one to show, and since when it has.
    pub fn shown(&self, now: Instant) -> Option<(&str, Instant)> {
        self.0.iter().rev().map(|o| (o.name.as_str(), o.since + FLICKER)).find(|o| o.1 <= now)
    }
}

/// Whether a notification is somebody who calls right now.
pub fn rings(title: &str, text: &str) -> bool {
    const WORDS: [&str; 14] = ["inkommande samtal", "inkommande videosamtal", "inkommande röstsamtal", "ringer dig", "incoming call", "incoming voice call", "incoming video call", "incoming audio call", "is calling", "eingehender anruf", "eingehender videoanruf", "ruft dich an", "llamada entrante", "videollamada entrante"];
    let all = format!("{title} {text}").to_lowercase();
    WORDS.iter().any(|word| all.contains(word))
}

/// 4:07, or 1:04:07.
pub fn length(since: Instant) -> String {
    let all = since.elapsed().as_secs();
    if all < 3600 { format!("{}:{:02}", all / 60, all % 60) } else { format!("{}:{:02}:{:02}", all / 3600, all / 60 % 60, all % 60) }
}

// ---------- what Windows knows ----------

fn devices() -> Result<IMMDeviceEnumerator> {
    unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }
}

fn device(id: &str) -> Result<IMMDevice> {
    unsafe { devices()?.GetDevice(&HSTRING::from(id)) }
}

/// Everything that uses a microphone or a speaker right now. Windows' own sounds do not count. Of the microphones it also says which are off.
fn in_use(devices: &IMMDeviceEnumerator, flow: EDataFlow, mics: &mut Mics) -> Result<Vec<Use>> {
    let mut found = vec![];
    unsafe {
        let all = devices.EnumAudioEndpoints(flow, DEVICE_STATE_ACTIVE)?;
        for i in 0..all.GetCount()? {
            // One that was just pulled out must not hide the others.
            _ = || -> Result<()> {
                let device = all.Item(i)?;
                let letters = device.GetId()?;
                let id = letters.to_string().unwrap_or_default();
                CoTaskMemFree(Some(letters.0 as _));
                if flow == eCapture && let Ok(volume) = device.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None) && let Ok(muted) = volume.GetMute() {
                    mics.push((id.clone(), muted.as_bool()));
                }
                let sessions = device.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None)?.GetSessionEnumerator()?;
                for j in 0..sessions.GetCount()? {
                    let Ok(session) = sessions.GetSession(j).and_then(|s| s.cast::<IAudioSessionControl2>()) else { continue };
                    if session.GetState() == Ok(AudioSessionStateActive) && session.IsSystemSoundsSession() != S_OK && let Some(program) = session.GetProcessId().ok().and_then(shell::program_behind) {
                        found.push((program, id.clone()));
                    }
                }
                Ok(())
            }();
        }
    }
    Ok(found)
}

/// During a call it also matters who plays.
pub static CALLING: AtomicBool = AtomicBool::new(false);
/// Glimt ends and has turned the microphones on: an "off" that still waits must not come after that.
pub static LEAVING: AtomicBool = AtomicBool::new(false);

fn look(calling: bool) -> Heard {
    let (mut muted, Ok(devices)) = (vec![], devices()) else { return Default::default() };
    let listens = in_use(&devices, eCapture, &mut muted).unwrap_or_default();
    let usual = [eConsole, eCommunications].into_iter().filter_map(|role| unsafe { shell::speaker_id(&devices.GetDefaultAudioEndpoint(eCapture, role).ok()?).ok() }).collect();
    Heard { listens, plays: if calling { in_use(&devices, eRender, &mut vec![]).unwrap_or_default() } else { vec![] }, muted, usual, ..Default::default() }
}

/// What was heard last, None until it has looked once.
pub type Shared = Arc<Mutex<Option<Heard>>>;

/// Looks every second on a thread of its own, because Windows can take long to answer about a headset that comes or goes.
/// The orders are carried out there too, so that no look is older than the order it says it has seen.
pub fn start(shared: Shared, orders: Receiver<Order>) {
    std::thread::Builder::new().name("calls".into()).spawn(move || {
        _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let (mut told, mut refused) = (0, vec![]);
        loop {
            let heard = look(CALLING.load(Relaxed));
            refused.retain(|id: &String| heard.muted.contains(&(id.clone(), false))); // not one that was only away just then
            *shared.lock().unwrap() = Some(Heard { told, refused: refused.clone(), ..heard });
            match orders.recv_timeout(Duration::from_secs(1)) {
                Ok((ids, muted)) => {
                    for id in ids.into_iter().filter(|_| !muted || !LEAVING.load(Relaxed)) {
                        refused.retain(|r| *r != id);
                        if mute(&id, muted).is_err() && muted {
                            refused.push(id);
                        }
                    }
                    told += 1;
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    }).unwrap();
}

pub fn meter(id: &str) -> Option<IAudioMeterInformation> {
    unsafe { device(id).ok()?.Activate(CLSCTX_ALL, None).ok() }
}

#[cfg(test)]
fn is_muted(id: &str) -> Option<bool> {
    unsafe { device(id).ok()?.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None).ok()?.GetMute().ok().map(|m| m.as_bool()) }
}

pub fn mute(id: &str, muted: bool) -> Result<()> {
    unsafe { device(id)?.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None)?.SetMute(muted, std::ptr::null()) }
}

// ---------- the microphones turned off ----------

/// The microphones that Glimt has turned off. It is written to a file before the first one is, so that a crash leaves none off without Glimt knowing.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Hush {
    pub noted: Vec<String>,
    /// Turned off by hand, not with the button of a call: it stays when the call ends.
    pub stays: bool,
    /// Glimt has let go of these, but they were away: Windows keeps them off, so each is turned on when it is back.
    pub wake: Vec<String>,
}

/// The line in the file for one that stays. A file with an id alone is for a call.
const STAYS: &str = "kvar";
/// Before the id of one that waits to be turned on.
const WAKE: &str = "på:";

impl Hush {
    pub fn read(text: &str) -> Hush {
        let lines = || text.lines().map(str::trim).filter(|l| !l.is_empty());
        let noted = lines().filter(|l| *l != STAYS && !l.starts_with(WAKE)).map(str::to_string).collect();
        let wake = lines().filter_map(|l| l.strip_prefix(WAKE)).map(str::to_string).collect();
        Hush { noted, stays: lines().any(|l| l == STAYS), wake }
    }

    /// Glimt keeps nothing off any more. Gives the noted ones that are there, to turn on now; those that are away wait.
    pub fn let_go(&mut self, mics: &[(String, bool)]) -> Vec<String> {
        let (there, away): (Vec<String>, Vec<String>) = std::mem::take(&mut self.noted).into_iter().partition(|id| mics.iter().any(|m| m.0 == *id));
        self.wake.extend(away);
        self.stays = false;
        there
    }

    /// Somebody else may log in now, without a Glimt that says that the microphone is off. The note stays, so the next start turns them off again.
    pub fn lend(&self) {
        self.noted.iter().filter(|_| !cfg!(test)).for_each(|id| _ = mute(id, false));
    }

    /// Glimt ends: all that can be reached are on again. The others are turned on when Glimt sees them the next time.
    pub fn leave(&mut self, folder: &Path) {
        _ = self.let_go(&[]);
        self.wake.retain(|id| !cfg!(test) && mute(id, false).is_err());
        _ = self.write(folder);
    }

    /// No file when none is off.
    pub fn write(&self, folder: &Path) -> std::io::Result<()> {
        let file = note_file(folder);
        if self.noted.is_empty() && self.wake.is_empty() {
            return match std::fs::remove_file(file) {
                Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error),
                _ => Ok(()),
            };
        }
        let stays = self.stays.then_some(STAYS);
        let wake = self.wake.iter().map(|id| format!("{WAKE}{id}"));
        std::fs::write(file, self.noted.iter().cloned().chain(stays.map(str::to_string)).chain(wake).collect::<Vec<_>>().join("\n"))
    }
}

pub fn note_file(folder: &Path) -> PathBuf {
    folder.join("mikrofon.txt")
}

/// For the guard, when Glimt was ended and does not come back: nothing would say that a microphone is off.
pub fn give_back(folder: &Path) {
    let Ok(text) = std::fs::read_to_string(note_file(folder)) else { return };
    _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    Hush::read(&text).leave(folder);
}

/// Nobody can be heard: there is a microphone, and every one is off.
pub fn all_off(mics: &[(String, bool)]) -> bool {
    !mics.is_empty() && mics.iter().all(|m| m.1)
}

/// Which to turn off: every one that is on.
pub fn to_hush(mics: &[(String, bool)]) -> Vec<String> {
    mics.iter().filter(|m| !m.1).map(|m| m.0.clone()).collect()
}

/// Which to turn on when Glimt has none of its own to turn on: only the usual ones, so that what the user has turned off
/// on purpose stays off.
pub fn usual_off(mics: &[(String, bool)], usual: &[String]) -> Vec<String> {
    mics.iter().filter(|m| m.1 && usual.contains(&m.0)).map(|m| m.0.clone()).collect()
}

/// What a look asks for while Glimt keeps them off, after the look `before` it: the ones to turn off, such as a headset that was just
/// connected, or one that refused and is asked again. None when one that was off is on: the user did that somewhere else, and Glimt lets go.
pub fn keep_off(before: &[(String, bool)], mics: &[(String, bool)], refused: &[String]) -> Option<Vec<String>> {
    (!mics.iter().any(|m| !m.1 && before.contains(&(m.0.clone(), true)) && !refused.contains(&m.0))).then(|| to_hush(mics))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "only for looking at"]
    fn who_uses_the_sound() {
        _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        for _ in 0..3 {
            let at = Instant::now();
            let heard = look(true);
            let short = |all: &[Use]| all.iter().map(|u| stem(&u.0)).collect::<Vec<_>>();
            // The same questions about a microphone as in a call. Told to be as it already is, nothing changes.
            let first = unsafe { || -> Result<String> { Ok(devices()?.EnumAudioEndpoints(eCapture, DEVICE_STATE_ACTIVE)?.Item(0)?.GetId()?.to_string().unwrap_or_default()) }() }.unwrap();
            let muted = is_muted(&first).unwrap();
            mute(&first, muted).unwrap();
            assert_eq!(is_muted(&first), Some(muted));
            println!("microphone: muted {muted}, level {:?}", unsafe { meter(&first).unwrap().GetPeakValue() }.unwrap());
            println!("{:?}: listens {:?} plays {:?}", at.elapsed(), short(&heard.listens), short(&heard.plays));
            std::thread::sleep(Duration::from_secs(1));
        }
    }

    #[test]
    fn what_glimt_does_with_the_microphones() {
        let mics = |all: &[(&str, bool)]| all.iter().map(|m| (m.0.to_string(), m.1)).collect::<Mics>();
        let ids = |all: &[&str]| all.iter().map(|id| id.to_string()).collect::<Vec<_>>();
        let (on, off) = (mics(&[("desk", false), ("cam", true)]), mics(&[("desk", true), ("cam", true)]));
        // All off: none at all is not.
        assert!(all_off(&off) && !all_off(&on) && !all_off(&[]));
        assert_eq!(to_hush(&on), ids(&["desk"]), "the one the user has turned off is not Glimt's to turn on again");
        assert_eq!(usual_off(&off, &ids(&["cam", "cam2"])), ids(&["cam"]));
        assert!(usual_off(&on, &ids(&["desk"])).is_empty() && to_hush(&[]).is_empty());
        // Letting go: those there are turned on now, those away when they are back.
        let mut hush = Hush { noted: ids(&["desk", "gone"]), stays: true, wake: ids(&["older"]) };
        assert_eq!(hush.let_go(&off), ids(&["desk"]));
        assert_eq!(hush, Hush { wake: ids(&["older", "gone"]), ..Default::default() });
        // A new one while off is turned off, also the first look after a start and one that comes back.
        let headset = mics(&[("desk", true), ("head", false)]);
        assert_eq!(keep_off(&off, &headset, &[]), Some(ids(&["head"])));
        assert_eq!(keep_off(&[], &on, &[]), Some(ids(&["desk"])));
        assert_eq!(keep_off(&off, &on, &[]), None, "turned on somewhere else");
        assert_eq!(keep_off(&off, &on, &ids(&["desk"])), Some(ids(&["desk"])), "it was never off, and is asked again");
        assert_eq!(keep_off(&off, &[], &[]), Some(vec![]));
        // The note there and back. A file from before has one id and was for a call.
        let hush = Hush { noted: ids(&["{0.0.1.00000000}.{a}", "b"]), stays: true, wake: ids(&["{0.0.1.00000000}.{c}"]) };
        let folder = std::env::temp_dir().join(format!("glimt-mik-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        hush.write(&folder).unwrap();
        assert_eq!(Hush::read(&std::fs::read_to_string(note_file(&folder)).unwrap()), hush);
        // One that only waits is noted too.
        let waits = Hush { wake: ids(&["c"]), ..Default::default() };
        waits.write(&folder).unwrap();
        assert_eq!(Hush::read(&std::fs::read_to_string(note_file(&folder)).unwrap()), waits);
        Hush::default().write(&folder).unwrap();
        Hush::default().write(&folder).unwrap();
        assert!(!note_file(&folder).exists());
        assert_eq!(Hush::read("old"), Hush { noted: ids(&["old"]), ..Default::default() });
        _ = std::fs::remove_dir(&folder);
    }

    #[test]
    fn another_program_on_the_microphone_shows_after_a_moment() {
        let start = Instant::now();
        let mut others = Others::default();
        let mut hear = |second: u64, listens: &[&str]| {
            let heard = Heard { listens: listens.iter().map(|p| (p.to_string(), "mic".to_string())).collect(), ..Default::default() };
            let now = start + Duration::from_secs(second);
            others.step(&heard, now, r"C:\g\Glimt.exe", r"C:\WINDOWS", &|p| stem(p).to_uppercase());
            others.shown(now).map(|(name, since)| (name.to_string(), (since - start).as_secs()))
        };
        // Calls, browsers, Glimt and Windows' own are not for this.
        let never = [r"C:\x\Discord.exe", r"C:\x\chrome.exe", r"c:\g\glimt.exe", r"C:\Windows\SystemApps\a\SearchHost.exe"];
        assert!((0..5).all(|s| hear(s, &never).is_none()));
        // A flicker is not shown.
        assert_eq!((hear(10, &[r"C:\x\audacity.exe"]), hear(11, &[]), hear(12, &[r"C:\x\audacity.exe"]), hear(13, &[r"C:\x\audacity.exe"])), (None, None, None, None));
        let shown = Some(("AUDACITY".to_string(), 14));
        assert_eq!(hear(14, &[r"C:\x\obs.exe", r"C:\x\audacity.exe"]), shown, "the one that was first");
        // A moment without it is no end, two seconds are.
        assert_eq!((hear(15, &[]), hear(16, &[r"C:\x\audacity.exe"]), hear(17, &[]), hear(18, &[])), (shown.clone(), shown.clone(), shown.clone(), shown));
        assert_eq!(hear(19, &[]), None);
        // One that listens all day does not hide another that begins, and is not told about again when that one is done.
        let (mixer, obs) = (r"C:\x\mixer.exe", r"C:\x\obs.exe");
        let all_day = Some(("MIXER".to_string(), 32));
        assert_eq!((hear(30, &[mixer]), hear(32, &[mixer]), hear(40, &[mixer, obs])), (None, all_day.clone(), all_day.clone()));
        assert_eq!((hear(42, &[obs, mixer]), hear(43, &[mixer]), hear(45, &[mixer])), (Some(("OBS".to_string(), 42)), Some(("OBS".to_string(), 42)), all_day));
    }

    #[test]
    fn a_call_is_told_from_everything_else_that_listens() {
        let start = Instant::now();
        let at = |seconds: u64| start + Duration::from_secs(seconds);
        let uses = |names: &[&str]| names.iter().map(|n| (format!(r"C:\x\{n}.exe"), "mic".to_string())).collect::<Vec<_>>();
        let heard = |listens: &[&str], plays: &[&str]| Heard { listens: uses(listens), plays: uses(plays), ..Default::default() };
        let none = |_: &str| vec![];
        let mut calls = Calls::default();
        // Games and recorders are no calls, and neither is a program that only plays.
        calls.step(&heard(&["cs2", "MedalEncoder"], &["Discord"]), at(0), &none);
        assert!(calls.now.is_none());
        calls.step(&heard(&["cs2", "Discord"], &["Discord"]), at(1), &none);
        assert!(calls.now.is_none(), "it can be a spoken message");
        calls.step(&heard(&["cs2", "Discord"], &["Discord"]), at(6), &none);
        assert_eq!(calls.now.as_ref().map(|c| (c.name.as_str(), c.since)), Some(("Discord", at(1))));
        // With the microphone off in Discord the others are still heard.
        for second in 7..60 {
            calls.step(&heard(&[], &["Discord"]), at(second), &none);
        }
        assert!(calls.now.is_some());
        // A moment without anything is no end, but a longer one is.
        calls.step(&heard(&[], &[]), at(60), &none);
        calls.step(&heard(&["Discord"], &[]), at(63), &none);
        calls.step(&heard(&[], &[]), at(64), &none);
        calls.step(&heard(&[], &[]), at(67), &none);
        assert_eq!(calls.now.as_ref().map(|c| c.since), Some(at(1)), "the same call all the time");
        calls.step(&heard(&[], &[]), at(68), &none);
        assert!(calls.now.is_none());
        // Of two calls at once the other one goes on. There is no moment without any, for in that one the microphone would be turned on.
        let mut both = Calls::default();
        for second in 0..20 {
            both.step(&heard(if second < 10 { &["Discord", "ms-teams"] } else { &["ms-teams"] }, &[]), at(second), &none);
            assert!(!both.none(), "{second}");
        }
        assert_eq!(both.now.as_ref().map(|c| c.name.as_str()), Some("Microsoft Teams"));
        // A browser has to listen for a while, and its page gives the name. What it plays afterwards is something else.
        let meet = |_: &str| vec!["Nyheter".into(), "Meet – abc-defg-hij".to_string()];
        calls.step(&heard(&["chrome"], &[]), at(70), &meet);
        calls.step(&heard(&[], &[]), at(72), &meet);
        calls.step(&heard(&["chrome"], &[]), at(73), &meet);
        calls.step(&heard(&["chrome"], &[]), at(76), &meet);
        assert!(calls.now.is_none(), "a spoken search");
        calls.step(&heard(&["chrome"], &[]), at(78), &meet);
        assert_eq!(calls.now.as_ref().map(|c| (c.name.as_str(), c.since)), Some(("Google Meet", at(73))));
        calls.step(&heard(&[], &["chrome"]), at(79), &meet);
        calls.step(&heard(&[], &["chrome"]), at(83), &meet);
        assert!(calls.now.is_none());
        assert!(rings("Sara", "Inkommande samtal") && rings("Anna is calling", "") && !rings("Sara", "Missat samtal") && !rings("Sara", "Ska vi ringas?"));
        assert_eq!((length(Instant::now() - Duration::from_secs(247)), length(Instant::now() - Duration::from_secs(3847))), ("4:07".into(), "1:04:07".into()));
    }
}
