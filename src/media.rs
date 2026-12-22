//! What is playing, from Windows' own media controls on a separate thread. They tell when something changes, and it looks once a second as well.

use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::Foundation::{TimeSpan, TypedEventHandler};
use windows::Media::Control::*;
use windows::Storage::Streams::DataReader;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx};
use windows::Win32::System::SystemInformation::GetSystemTimeAsFileTime;
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::Input::KeyboardAndMouse::{VK_MEDIA_NEXT_TRACK, VK_MEDIA_PLAY_PAUSE, VK_MEDIA_PREV_TRACK};
use windows::Win32::UI::WindowsAndMessaging::{GetWindowTextW, PostMessageW};
use windows::core::Result;

use crate::{shell, sys};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Command {
    Previous,
    Toggle,
    Next,
    /// Seconds from the beginning.
    Seek(f32),
}

#[derive(Clone)]
pub struct Song {
    pub title: String,
    pub artist: String,
    pub playing: bool,
    /// Image file as delivered by the player, empty if there is none.
    pub cover: Vec<u8>,
    /// What Windows calls the program that plays.
    pub source: String,
    pub time: Option<Time>,
}

#[derive(Clone, Copy)]
pub struct Time {
    /// Seconds into the song when it was `seen`.
    pub at: f32,
    pub seen: Instant,
    pub length: f32,
}

impl Song {
    /// Seconds into the song right now, and its length.
    pub fn position(&self) -> Option<(f32, f32)> {
        let time = self.time?;
        Some(((time.at + if self.playing { time.seen.elapsed().as_secs_f32() } else { 0.0 }).clamp(0.0, time.length), time.length))
    }

    /// Nothing to draw again, apart from the time that goes on by itself.
    fn same(&self, other: &Song) -> bool {
        let times = match (self.position(), other.position()) {
            (Some(a), Some(b)) => a.1 == b.1 && (a.0 - b.0).abs() < 1.5,
            (a, b) => a.is_none() && b.is_none(),
        };
        times && self.title == other.title && self.artist == other.artist && self.playing == other.playing && self.source == other.source && self.cover == other.cover
    }
}

pub type Shared = Arc<Mutex<Option<Song>>>;

/// The island keeps a paused song this long.
const PAUSE: Duration = Duration::from_secs(120);
/// Between two songs a player may say nothing at all for this long.
const GAP: Duration = Duration::from_secs(3);
/// So long after a command the player is asked how it went.
pub const SETTLES: Duration = Duration::from_millis(1500);
/// The title often changes before the cover does.
const COVER: Duration = Duration::from_secs(3);

/// What to show: the song before stays while the player only changes songs. `since` is when it went quiet.
fn bridged(song: Option<Song>, last: Option<&Song>, since: &mut Option<Instant>) -> Option<Song> {
    let Some(last) = last else { return song };
    // Meanwhile Windows may point at another program that is paused.
    if song.as_ref().is_some_and(|s| s.playing || !last.playing || s.source == last.source) {
        *since = None;
        return song;
    }
    if since.get_or_insert_with(Instant::now).elapsed() < GAP { Some(last.clone()) } else { song }
}

/// Posts `message` to `window` every time the song changes.
pub fn start(window: HWND, message: u32) -> (Sender<Option<Command>>, Shared) {
    let (sender, commands) = channel();
    let shared = Shared::default();
    let (result, window, wake) = (shared.clone(), window.0 as isize, sender.clone());
    std::thread::Builder::new().name("media".into()).spawn(move || {
        _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let ask = || GlobalSystemMediaTransportControlsSessionManager::RequestAsync().and_then(|m| m.join()).ok();
        let (mut manager, mut asked) = (ask(), Instant::now());
        let mut last: Option<Song> = None;
        // A song that has been paused for long is not playing any more.
        let mut heard: Option<Instant> = None;
        // The session that tells when it changes. It stops as soon as it is let go.
        let mut watched: Option<(String, GlobalSystemMediaTransportControlsSession)> = None;
        // A player needs a moment for a command, so it is watched closely until then.
        let mut settled: Option<Instant> = None;
        // When the player went quiet, when the title was new, and whether the cover is still the one before.
        let (mut quiet, mut new, mut borrowed) = (None, Instant::now(), false);
        loop {
            // Windows may not be ready when Glimt starts with it, and its service can start again later.
            if manager.is_none() && asked.elapsed() > Duration::from_secs(10) {
                (manager, asked) = (ask(), Instant::now());
            }
            let session = match manager.as_ref().map(|m| m.GetCurrentSession()) {
                Some(Ok(session)) => Some(session),
                Some(Err(error)) if error.code().is_err() => {
                    manager = None;
                    None
                }
                _ => None, // nothing plays
            };
            let source = session.as_ref().and_then(|s| s.SourceAppUserModelId().ok()).map(|id| id.to_string_lossy());
            if watched.as_ref().map(|w| &w.0) != source.as_ref() {
                watched = source.zip(session.clone());
                if let Some((_, session)) = &watched {
                    let (playback, words, time) = (wake.clone(), wake.clone(), wake.clone());
                    _ = session.PlaybackInfoChanged(&TypedEventHandler::new(move |_, _| {
                        _ = playback.send(None);
                        Ok(())
                    }));
                    _ = session.MediaPropertiesChanged(&TypedEventHandler::new(move |_, _| {
                        _ = words.send(None);
                        Ok(())
                    }));
                    _ = session.TimelinePropertiesChanged(&TypedEventHandler::new(move |_, _| {
                        _ = time.send(None);
                        Ok(())
                    }));
                }
            }
            let song = session.as_ref().and_then(|s| read(s, last.as_ref(), &mut new, &mut borrowed).ok()).filter(|s| !s.title.is_empty()); // some programs say that they play, but nothing more
            if song.as_ref().is_some_and(|s| s.playing) {
                heard = Some(Instant::now());
            }
            let song = song.filter(|_| heard.is_some_and(|at| at.elapsed() < PAUSE));
            let song = bridged(song, last.as_ref(), &mut quiet);
            // The island has already shown what was asked for, so afterwards it always hears how it went.
            let answer = settled.take_if(|until| *until <= Instant::now()).is_some();
            let same = match (&song, &last) {
                (Some(song), Some(last)) => song.same(last),
                (song, last) => song.is_none() && last.is_none(),
            };
            if answer || !same {
                last = song.clone();
                *result.lock().unwrap() = song;
                _ = unsafe { PostMessageW(Some(HWND(window as _)), message, WPARAM(0), LPARAM(0)) };
            }
            match commands.recv_timeout(Duration::from_millis(if settled.is_some() || quiet.is_some_and(|at: Instant| at.elapsed() < GAP) { 100 } else { 1000 })) {
                Ok(Some(command)) => {
                    send(session.as_ref(), command);
                    settled = Some(Instant::now() + SETTLES);
                }
                // Several changes often come at once.
                Ok(None) => std::thread::sleep(Duration::from_millis(30)),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    }).unwrap();
    (sender, shared)
}

fn send(session: Option<&GlobalSystemMediaTransportControlsSession>, command: Command) {
    let done = session.is_some_and(|s| {
        match command {
            Command::Previous => s.TrySkipPreviousAsync(),
            Command::Toggle => s.TryTogglePlayPauseAsync(),
            Command::Next => s.TrySkipNextAsync(),
            Command::Seek(to) => s.TryChangePlaybackPositionAsync((to * 1e7) as i64),
        }
        .and_then(|a| a.join())
        .unwrap_or(false)
    });
    if !done {
        // Older players only understand the media keys.
        sys::press_key(match command {
            Command::Previous => VK_MEDIA_PREV_TRACK,
            Command::Toggle => VK_MEDIA_PLAY_PAUSE,
            Command::Next => VK_MEDIA_NEXT_TRACK,
            Command::Seek(_) => return, // there is no such key
        });
    }
}

fn read(session: &GlobalSystemMediaTransportControlsSession, last: Option<&Song>, new: &mut Instant, borrowed: &mut bool) -> Result<Song> {
    type Status = GlobalSystemMediaTransportControlsSessionPlaybackStatus;
    let playing = match session.GetPlaybackInfo()?.PlaybackStatus()? {
        Status::Opened | Status::Changing => last.is_some_and(|l| l.playing),
        status => status == Status::Playing,
    };
    let info = session.TryGetMediaPropertiesAsync()?.join()?;
    let (title, artist) = (info.Title()?.to_string_lossy(), info.Artist()?.to_string_lossy());
    let same = last.filter(|l| l.title == title && l.artist == artist);
    if same.is_none() {
        *new = Instant::now();
    }
    // Covers often arrive a moment after the title, so keep asking until there is one. Until then the one before stays.
    let young = new.elapsed() < COVER;
    let cover = match same {
        Some(same) if !young && !*borrowed && !same.cover.is_empty() => same.cover.clone(),
        _ => {
            let cover = cover(&info).unwrap_or_default();
            *borrowed = young && cover.is_empty();
            if *borrowed { last.map(|l| l.cover.clone()).unwrap_or_default() } else { cover }
        }
    };
    Ok(Song { title, artist, playing, cover, source: session.SourceAppUserModelId()?.to_string_lossy(), time: time(session, playing).ok().flatten() })
}

/// None for what has no end, such as a live broadcast.
fn time(session: &GlobalSystemMediaTransportControlsSession, playing: bool) -> Result<Option<Time>> {
    let line = session.GetTimelineProperties()?;
    let seconds = |span: TimeSpan| span.duration as f32 / 1e7;
    let (length, at) = (seconds(line.EndTime()?), seconds(line.Position()?));
    let now = unsafe { GetSystemTimeAsFileTime() };
    let now = ((now.dwHighDateTime as i64) << 32) | now.dwLowDateTime as i64;
    // The player only tells where it is now and then. Some never say when.
    let since = (now - line.LastUpdatedTime()?.universal_time) as f32 / 1e7;
    let at = if playing && (0.0..length).contains(&since) { at + since } else { at };
    Ok((length > 0.0).then(|| Time { at, seen: Instant::now(), length }))
}

// ---------- the program that plays ----------

/// A window of the program that plays, for the caller to bring forward at once. In a browser the right tab follows a moment later.
/// `flight` is how long it takes for the window that is shown at once to come.
pub fn source_window(song: &Song, flight: Duration) -> Option<HWND> {
    let clicked = Instant::now();
    let Song { title, artist, source, .. } = song.clone();
    let mut windows: Vec<isize> = shell::app_windows().into_iter().filter(|(_, path)| plays(&source, path)).map(|w| w.0.0 as isize).collect();
    // The title of a browser is its tab in front, so the right window can often be told at once.
    windows.sort_by_key(|window| std::cmp::Reverse(likeness(&title_of(HWND(*window as _)), &title, &artist)));
    let first = *windows.first()?;
    // Browsers with many tabs take their time.
    std::thread::spawn(move || {
        _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let best = windows.iter().flat_map(|window| tabs(HWND(*window as _)).unwrap_or_default().into_iter().map(|(name, tab)| (likeness(&name, &title, &artist), *window, tab))).max_by_key(|t| t.0).filter(|t| t.0 > 0);
        if let Some((_, window, tab)) = best {
            _ = unsafe { tab.GetCurrentPatternAs::<IUIAutomationSelectionItemPattern>(UIA_SelectionItemPatternId).and_then(|tab| tab.Select()) };
            if window != first {
                std::thread::sleep(flight.saturating_sub(clicked.elapsed())); // or the first one would land on top of it
                shell::show_window(HWND(window as _));
            }
        }
    });
    Some(HWND(first as _))
}

/// Whether the program at `path` is the one Windows calls `source`.
pub fn plays(source: &str, path: &str) -> bool {
    // An app from the Store that has been pinned has its whole name in Windows instead of a file.
    if let Some(id) = path.strip_prefix(r"shell:AppsFolder\") {
        return id.eq_ignore_ascii_case(source);
    }
    let source = source.to_lowercase();
    let program = std::path::Path::new(path).file_stem().unwrap_or_default().to_string_lossy().to_lowercase();
    // Firefox is only known by a number.
    source.contains(&program) || program == "firefox" && source.len() == 16 && source.chars().all(|c| c.is_ascii_hexdigit())
}

/// Whether the song is what the user already looks at, in this window of the program at `path`.
pub fn is_up(song: &Song, window: HWND, path: &str) -> bool {
    shows(song, path, &title_of(window))
}

/// A browser can have another tab in front, and then its title does not name the song.
fn shows(song: &Song, path: &str, window_title: &str) -> bool {
    const BROWSERS: [&str; 8] = ["chrome", "msedge", "firefox", "brave", "opera", "vivaldi", "arc", "zen"];
    let program = std::path::Path::new(path).file_stem().unwrap_or_default().to_string_lossy().to_lowercase();
    plays(&song.source, path) && (!BROWSERS.contains(&program.as_str()) || !song.title.is_empty() && window_title.contains(&song.title))
}

pub fn title_of(window: HWND) -> String {
    let mut text = [0u16; 256];
    let length = unsafe { GetWindowTextW(window, &mut text) } as usize;
    String::from_utf16_lossy(&text[..length])
}

/// How much the name of a tab says that the song comes from it. 0 for not at all.
fn likeness(tab: &str, title: &str, artist: &str) -> u32 {
    const PLAYERS: [&str; 9] = ["Spotify", "YouTube", "SoundCloud", "Deezer", "TIDAL", "Apple Music", "Twitch", "Netflix", "SVT Play"];
    let has = |text: &str| !text.is_empty() && tab.contains(text);
    4 * has(title) as u32 + 2 * has(artist) as u32 + PLAYERS.iter().any(|name| has(name)) as u32
}

fn tabs(window: HWND) -> Result<Vec<(String, IUIAutomationElement)>> {
    unsafe {
        let reader: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)?;
        let is_tab = reader.CreatePropertyCondition(UIA_ControlTypePropertyId, &VARIANT::from(UIA_TabItemControlTypeId.0))?;
        let found = reader.ElementFromHandle(window)?.FindAll(TreeScope_Descendants, &is_tab)?;
        Ok((0..found.Length()?).filter_map(|i| found.GetElement(i).ok()).filter_map(|tab| Some((String::from_utf16_lossy(&tab.CurrentName().ok()?), tab))).collect())
    }
}

fn cover(info: &GlobalSystemMediaTransportControlsSessionMediaProperties) -> Result<Vec<u8>> {
    const LIMIT: u64 = 8 * 1024 * 1024;
    let stream = info.Thumbnail()?.OpenReadAsync()?.join()?;
    let size = stream.Size()?;
    if size > LIMIT {
        return Ok(vec![]);
    }
    let reader = DataReader::CreateDataReader(&stream)?;
    let loaded = reader.LoadAsync(size as u32)?.join()?;
    let mut bytes = vec![0; loaded as usize];
    reader.ReadBytes(&mut bytes)?;
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_right_tab_is_found() {
        let best = |names: &[&str]| names.iter().copied().max_by_key(|name| likeness(name, "Blinding Lights", "The Weeknd")).unwrap().to_string();
        assert_eq!(best(&["YouTube", "Blinding Lights • The Weeknd", "Spotify"]), "Blinding Lights • The Weeknd");
        assert_eq!(best(&["Nyheter", "Spotify – Web Player"]), "Spotify – Web Player", "a paused player only has its own name");
        assert_eq!(likeness("Nyheter", "", ""), 0);
        assert!(plays("Chrome", r"C:\x\chrome.exe") && plays("SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify", r"C:\x\Spotify.exe") && plays("308046B0AF4A39CB", r"C:\x\firefox.exe"));
        assert!(!plays("Chrome", r"C:\x\msedge.exe"));
        let terminal = r"shell:AppsFolder\Microsoft.WindowsTerminal_8wekyb3d8bbwe!App";
        assert!(plays("Microsoft.WindowsTerminal_8wekyb3d8bbwe!App", terminal) && !plays("Microsoft.ScreenSketch_8wekyb3d8bbwe!App", terminal));
        let song = |source: &str| Song { title: "Blinding Lights".into(), artist: "The Weeknd".into(), playing: true, cover: vec![], source: source.into(), time: None };
        assert!(shows(&song("Chrome"), r"C:\x\chrome.exe", "(3) Blinding Lights - YouTube - Google Chrome"));
        assert!(!shows(&song("Chrome"), r"C:\x\chrome.exe", "Nyheter - Google Chrome"), "another tab is in front");
        assert!(shows(&song("Spotify.exe"), r"C:\x\Spotify.exe", "Spotify Premium") && !shows(&song("Spotify.exe"), r"C:\x\notepad.exe", "Blinding Lights"));
    }

    #[test]
    fn a_song_stays_while_the_player_changes_to_the_next() {
        let song = |title: &str, source: &str, playing| Some(Song { title: title.into(), artist: String::new(), playing, cover: vec![], source: source.into(), time: None });
        let title = |song: Option<Song>| song.map(|s| s.title);
        let (last, mut since) = (song("a", "Spotify", true), None);
        assert_eq!(title(bridged(None, last.as_ref(), &mut since)).as_deref(), Some("a"));
        assert_eq!(title(bridged(song("old", "Chrome", false), last.as_ref(), &mut since)).as_deref(), Some("a"), "another program that is paused");
        assert_eq!(title(bridged(song("b", "Spotify", true), last.as_ref(), &mut since)).as_deref(), Some("b"));
        assert!(since.is_none());
        assert!(!bridged(song("a", "Spotify", false), last.as_ref(), &mut since).unwrap().playing, "a pause shows at once");
        since = Some(Instant::now() - GAP);
        assert!(bridged(None, last.as_ref(), &mut since).is_none(), "the player was closed");
    }

    #[test]
    fn time_goes_on_by_itself() {
        let song = |at: f32, ago: u64, playing| Song { title: "a".into(), artist: String::new(), playing, cover: vec![], source: String::new(), time: Some(Time { at, seen: Instant::now() - Duration::from_secs(ago), length: 100.0 }) };
        assert!(song(10.0, 20, true).same(&song(30.0, 0, true)) && !song(10.0, 20, true).same(&song(60.0, 0, true)));
        assert!(song(10.0, 20, false).same(&song(10.0, 0, false)) && song(90.0, 20, true).position() == Some((100.0, 100.0)));
    }
}
