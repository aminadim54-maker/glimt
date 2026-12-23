//! The ads of Spotify Free: quiet at once. If the user has chosen to skip them, Spotify is started again and told to play the next song.
//! Nothing in Spotify is changed. Glimt only turns its sound off and on, and ends and starts it like a person would.

use crate::media::Song;
use std::time::{Duration, Instant};

/// How long an ad is only quiet before Spotify is started again. Between two songs the artist can be missing for a moment.
const WAIT: Duration = Duration::from_secs(1);
/// Not started again more often than this, so that an ad that comes back at once is only quiet.
const AGAIN: Duration = Duration::from_secs(30);
/// After a new start Spotify waits on the song, and is told to play within this long.
const WAKE: Duration = Duration::from_secs(20);
/// A Spotify that has just come may not listen yet, so it is told again after this long, but not for ever: the user may have paused it.
const TELL: Duration = Duration::from_secs(2);
const TELLS: u8 = 3;
/// If Windows has not heard of the new Spotify after this long, its window is told instead.
const SILENT: Duration = Duration::from_secs(6);

pub fn is_spotify(song: &Song) -> bool {
    song.source.to_lowercase().contains("spotify")
}

/// What Spotify tells Windows during an ad: no artist, or itself, or the word.
pub fn is_ad(song: &Song) -> bool {
    song.playing && is_spotify(song) && (song.artist.trim().is_empty() || song.artist == "Spotify" || song.title.eq_ignore_ascii_case("advertisement") || song.title == "Spotify")
}

#[derive(Debug, PartialEq)]
pub enum Do {
    Nothing,
    Quiet,
    Loud,
    Restart,
    /// Through Windows, which knows that Spotify is paused.
    Play,
    /// Through Spotify's window.
    PlayWindow,
}

#[derive(Default)]
pub struct Skipper {
    since: Option<Instant>,
    quiet: bool,
    restarted: Option<Instant>,
    told: Option<Instant>,
    tells: u8,
    /// A game is in front, and a Spotify that starts would come up over it.
    pub gaming: bool,
    /// Whether the user wants more than silence.
    pub skips: bool,
}

impl Skipper {
    /// Whether Spotify was made quiet and still is. Forgets it, for when Glimt lets go of Spotify.
    pub fn let_go(&mut self) -> bool {
        std::mem::take(self).quiet
    }

    pub fn next(&mut self, song: Option<&Song>, now: Instant) -> Do {
        if song.is_some_and(is_ad) {
            let since = *self.since.get_or_insert(now);
            if !self.quiet {
                self.quiet = true;
                return Do::Quiet;
            }
            if self.skips && !self.gaming && now - since >= WAIT && self.restarted.is_none_or(|at| now - at >= AGAIN) {
                (self.restarted, self.since, self.told, self.tells) = (Some(now), None, None, 0);
                return Do::Restart;
            }
            return Do::Nothing;
        }
        self.since = None;
        if self.quiet {
            self.quiet = false;
            return Do::Loud;
        }
        let Some(at) = self.restarted.filter(|at| now - *at < WAKE && self.tells < TELLS) else { return Do::Nothing };
        let todo = match song {
            Some(song) if is_spotify(song) && song.playing => {
                self.tells = TELLS; // it plays, so a pause from now on is the user's
                Do::Nothing
            }
            Some(song) if is_spotify(song) && self.told.is_none_or(|told| now - told >= TELL) => Do::Play,
            None if self.told.is_none() && now - at >= SILENT => Do::PlayWindow,
            _ => Do::Nothing,
        };
        if todo != Do::Nothing {
            (self.told, self.tells) = (Some(now), self.tells + 1);
        }
        todo
    }
}

/// Ends every Spotify of this user and starts it again from where it lies. On a thread, since it waits.
pub fn restart(program: String) {
    std::thread::spawn(move || {
        use std::os::windows::process::CommandExt;
        // A new one would only wake the old, so every part of that has to be gone. Then there is nothing left to end, which is an error.
        for _ in 0..15 {
            let ended = crate::clean::system_program("taskkill.exe").map(|mut end| end.args(["/IM", "Spotify.exe", "/F"]).creation_flags(0x0800_0000).status()); // no window
            if !ended.is_some_and(|ended| ended.is_ok_and(|status| status.success())) {
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        // The one from the Microsoft Store cannot be started from its folder, but its link can.
        let store = program.to_lowercase().contains(r"\windowsapps\") || program.is_empty();
        if store || std::process::Command::new(&program).arg("--minimized").spawn().is_err() {
            crate::sys::launch(if store { "spotify:" } else { &program });
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn song(title: &str, artist: &str, playing: bool) -> Song {
        Song { title: title.into(), artist: artist.into(), playing, cover: vec![], source: "Spotify.exe".into(), time: None }
    }

    #[test]
    fn an_ad_is_quiet_then_spotify_starts_again_and_plays() {
        let music = song("Song", "Artist", true);
        let ad = song("Advertisement", "", true);
        assert!(is_ad(&ad) && !is_ad(&music) && !is_ad(&song("Advertisement", "", false)));
        assert!(!is_ad(&Song { source: "Chrome".into(), ..ad.clone() }), "only Spotify");
        let (mut skip, t) = (Skipper { skips: true, ..Default::default() }, Instant::now());
        let at = |s| t + Duration::from_secs(s);
        assert_eq!(skip.next(Some(&music), t), Do::Nothing);
        assert_eq!(skip.next(Some(&ad), at(1)), Do::Quiet);
        assert_eq!(skip.next(Some(&ad), t + Duration::from_millis(1500)), Do::Nothing, "it may only be a song without its artist yet");
        assert_eq!(skip.next(Some(&ad), at(2)), Do::Restart);
        assert_eq!(skip.next(Some(&ad), at(4)), Do::Nothing, "the island keeps the old song for a moment");
        assert_eq!(skip.next(None, at(5)), Do::Loud);
        let paused = song("Song", "Artist", false);
        assert_eq!([6, 7, 8].map(|s| skip.next(Some(&paused), at(s))), [Do::Play, Do::Nothing, Do::Play], "told again when it did not listen");
        assert_eq!([9, 10, 12].map(|s| skip.next(Some(if s == 9 { &music } else { &paused }), at(s))), [Do::Nothing, Do::Nothing, Do::Nothing], "the user's own pause is left alone");
        // A new Spotify that tells Windows nothing.
        let mut silent = Skipper { restarted: Some(t), ..Default::default() };
        assert_eq!([3, 6, 9].map(|s| silent.next(None, at(s))), [Do::Nothing, Do::PlayWindow, Do::Nothing]);
        assert_eq!(silent.next(Some(&Song { source: "Chrome".into(), ..paused.clone() }), at(10)), Do::Nothing, "never another player");
        assert_eq!([11, 13, 15, 17].map(|s| silent.next(Some(&paused), at(s))), [Do::Play, Do::Play, Do::Nothing, Do::Nothing], "three times at most");
        let mut game = Skipper { gaming: true, skips: true, ..Default::default() };
        assert_eq!([at(0), at(60)].map(|now| game.next(Some(&ad), now)), [Do::Quiet, Do::Nothing], "only quiet during a game");
        let mut quiet = Skipper::default();
        assert_eq!([0, 60].map(|s| quiet.next(Some(&ad), at(s))), [Do::Quiet, Do::Nothing], "never started again unless the user wants it");
        assert_eq!(quiet.next(Some(&music), at(61)), Do::Loud);
        // An ad that comes back at once is only quiet, never a new start in a row.
        assert_eq!(skip.next(Some(&ad), at(20)), Do::Quiet);
        assert_eq!(skip.next(Some(&ad), at(30)), Do::Nothing);
        assert_eq!(skip.next(Some(&ad), at(40)), Do::Restart);
    }
}
