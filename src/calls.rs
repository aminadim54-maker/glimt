//! Notices when the user is in a call, from which programs listen to a microphone right now. Nothing is recorded and no sound is ever read, only how loud it is.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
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
    /// The microphones in use, and whether each is turned off in Windows.
    pub muted: Vec<(String, bool)>,
}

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
        PAGES.iter().find(|page| titles.iter().any(|title| title.contains(page.0))).map_or_else(|| sys::display_name(program), |page| page.1.into())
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
            } else if now - *self.lost.get_or_insert(now) >= LOST {
                (self.now, self.lost, self.maybe) = (None, None, None);
            }
            return;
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

/// Everything that uses a microphone or a speaker right now. Windows' own sounds do not count.
fn in_use(flow: EDataFlow) -> Result<Vec<Use>> {
    let mut found = vec![];
    unsafe {
        let all = devices()?.EnumAudioEndpoints(flow, DEVICE_STATE_ACTIVE)?;
        for i in 0..all.GetCount()? {
            // One that was just pulled out must not hide the others.
            _ = || -> Result<()> {
                let device = all.Item(i)?;
                let letters = device.GetId()?;
                let id = letters.to_string().unwrap_or_default();
                CoTaskMemFree(Some(letters.0 as _));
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

fn look(calling: bool) -> Heard {
    let listens = in_use(eCapture).unwrap_or_default();
    let muted = listens.iter().filter_map(|u| Some((u.1.clone(), is_muted(&u.1)?))).collect();
    Heard { listens, plays: if calling { in_use(eRender).unwrap_or_default() } else { vec![] }, muted }
}

/// What was heard last, None until it has looked once.
pub type Shared = Arc<Mutex<Option<Heard>>>;

/// Looks every second on a thread of its own, because Windows can take long to answer about a headset that comes or goes.
pub fn start(shared: Shared) {
    std::thread::Builder::new().name("calls".into()).spawn(move || {
        _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        loop {
            let heard = look(CALLING.load(Relaxed));
            *shared.lock().unwrap() = Some(heard);
            std::thread::sleep(Duration::from_secs(1));
        }
    }).unwrap();
}

pub fn meter(id: &str) -> Option<IAudioMeterInformation> {
    unsafe { device(id).ok()?.Activate(CLSCTX_ALL, None).ok() }
}

fn is_muted(id: &str) -> Option<bool> {
    unsafe { device(id).ok()?.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None).ok()?.GetMute().ok().map(|m| m.as_bool()) }
}

pub fn mute(id: &str, muted: bool) -> Result<()> {
    unsafe { device(id)?.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None)?.SetMute(muted, std::ptr::null()) }
}

/// The microphone that Glimt has turned off, so that it is turned on again after the call also if Glimt is ended before that.
pub fn note_file(folder: &Path) -> PathBuf {
    folder.join("mikrofon.txt")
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
        let heard = |listens: &[&str], plays: &[&str]| Heard { listens: uses(listens), plays: uses(plays), muted: vec![] };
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
