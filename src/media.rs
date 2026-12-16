//! What is playing, read once a second from Windows' own media controls on a separate thread.

use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use windows::Media::Control::*;
use windows::Storage::Streams::DataReader;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
use windows::Win32::UI::Input::KeyboardAndMouse::{VK_MEDIA_NEXT_TRACK, VK_MEDIA_PLAY_PAUSE, VK_MEDIA_PREV_TRACK};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;
use windows::core::Result;

use crate::sys;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Command {
    Previous,
    Toggle,
    Next,
}

#[derive(Clone, PartialEq)]
pub struct Song {
    pub title: String,
    pub artist: String,
    pub playing: bool,
    /// Image file as delivered by the player, empty if there is none.
    pub cover: Vec<u8>,
}

pub type Shared = Arc<Mutex<Option<Song>>>;

/// Posts `message` to `window` every time the song changes.
pub fn start(window: HWND, message: u32) -> (Sender<Command>, Shared) {
    let (sender, commands) = channel();
    let shared = Shared::default();
    let (result, window) = (shared.clone(), window.0 as isize);
    std::thread::spawn(move || {
        _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let manager = GlobalSystemMediaTransportControlsSessionManager::RequestAsync().and_then(|m| m.join()).ok();
        let mut last: Option<Song> = None;
        loop {
            let session = manager.as_ref().and_then(|m| m.GetCurrentSession().ok());
            let song = session.as_ref().and_then(|s| read(s, last.as_ref()).ok());
            if song != last {
                last = song.clone();
                *result.lock().unwrap() = song;
                _ = unsafe { PostMessageW(Some(HWND(window as _)), message, WPARAM(0), LPARAM(0)) };
            }
            match commands.recv_timeout(Duration::from_secs(1)) {
                Ok(command) => send(session.as_ref(), command),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    });
    (sender, shared)
}

fn send(session: Option<&GlobalSystemMediaTransportControlsSession>, command: Command) {
    let done = session.is_some_and(|s| {
        match command {
            Command::Previous => s.TrySkipPreviousAsync(),
            Command::Toggle => s.TryTogglePlayPauseAsync(),
            Command::Next => s.TrySkipNextAsync(),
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
        });
    }
}

fn read(session: &GlobalSystemMediaTransportControlsSession, last: Option<&Song>) -> Result<Song> {
    let playing = session.GetPlaybackInfo()?.PlaybackStatus()? == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing;
    let info = session.TryGetMediaPropertiesAsync()?.join()?;
    let (title, artist) = (info.Title()?.to_string_lossy(), info.Artist()?.to_string_lossy());
    // Covers often arrive a moment after the title, so keep asking until there is one.
    let cover = match last {
        Some(l) if l.title == title && l.artist == artist && !l.cover.is_empty() => l.cover.clone(),
        _ => cover(&info).unwrap_or_default(),
    };
    Ok(Song { title, artist, playing, cover })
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
