//! Skips the ads of Spotify Free: quiet at once, and Spotify started again if the ad goes on.
//! Nothing in Spotify is changed. Glimt only turns its sound off and on, and ends and starts it like a person would.

use crate::media::Song;
use std::time::{Duration, Instant};

/// How long an ad is only quiet before Spotify is started again.
const WAIT: Duration = Duration::from_secs(5);
/// Not started again more often than this, so that an ad that comes back at once is only quiet.
const AGAIN: Duration = Duration::from_secs(90);
/// After a new start Spotify waits on the song, and is told to play within this long.
const WAKE: Duration = Duration::from_secs(20);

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
    Play,
}

#[derive(Default)]
pub struct Skipper {
    since: Option<Instant>,
    quiet: bool,
    restarted: Option<Instant>,
    played: bool,
    /// A game is in front, and a Spotify that starts would come up over it.
    pub gaming: bool,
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
            if !self.gaming && now - since >= WAIT && self.restarted.is_none_or(|at| now - at >= AGAIN) {
                (self.restarted, self.since, self.played) = (Some(now), None, false);
                return Do::Restart;
            }
            return Do::Nothing;
        }
        self.since = None;
        if self.quiet {
            self.quiet = false;
            return Do::Loud;
        }
        if let Some(at) = self.restarted && !self.played && now - at < WAKE && song.is_some_and(|s| is_spotify(s) && !s.playing) {
            self.played = true;
            return Do::Play;
        }
        Do::Nothing
    }
}

/// Ends every Spotify of this user and starts it again from where it lies. On a thread, since it waits.
pub fn restart(program: String) {
    std::thread::spawn(move || {
        use std::os::windows::process::CommandExt;
        _ = std::process::Command::new("taskkill.exe").args(["/IM", "Spotify.exe", "/F"]).creation_flags(0x0800_0000).status(); // no window
        std::thread::sleep(Duration::from_millis(1500));
        // The one from the Microsoft Store cannot be started from its folder, but its link can.
        crate::sys::launch(if program.to_lowercase().contains(r"\windowsapps\") || program.is_empty() { "spotify:" } else { &program });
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
        let (mut skip, t) = (Skipper::default(), Instant::now());
        let at = |s| t + Duration::from_secs(s);
        assert_eq!(skip.next(Some(&music), t), Do::Nothing);
        assert_eq!(skip.next(Some(&ad), at(1)), Do::Quiet);
        assert_eq!(skip.next(Some(&ad), at(3)), Do::Nothing, "a short ad is only quiet");
        assert_eq!(skip.next(Some(&ad), at(6)), Do::Restart);
        assert_eq!(skip.next(None, at(7)), Do::Loud);
        assert_eq!(skip.next(Some(&song("Song", "Artist", false)), at(10)), Do::Play);
        assert_eq!(skip.next(Some(&song("Song", "Artist", false)), at(11)), Do::Nothing, "told once");
        let mut game = Skipper { gaming: true, ..Default::default() };
        assert_eq!([at(0), at(60)].map(|now| game.next(Some(&ad), now)), [Do::Quiet, Do::Nothing], "only quiet during a game");
        // An ad that comes back at once is only quiet, never a new start in a row.
        assert_eq!(skip.next(Some(&ad), at(20)), Do::Quiet);
        assert_eq!(skip.next(Some(&ad), at(40)), Do::Nothing);
        assert_eq!(skip.next(Some(&ad), at(100)), Do::Restart);
    }
}
