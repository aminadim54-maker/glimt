//! "Verktyg": one panel beside the dock for the small tools, with a tab for each. What a page shows is only read while it is the one shown.

use std::path::Path;
use std::time::Instant;

use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

use crate::draw::*;
use crate::lang::{fill, t};
use crate::view::{self, Action, App, Kind};
use crate::{After, Glimt, TOOL_READ};

/// Width and height of the panel, the same for every page, so that nothing jumps.
pub const SIZE: (f32, f32) = (420.0, 520.0);
/// What a note can show, here and in its widget.
const NOTE_MOST: usize = 2000;

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Tab {
    #[default]
    Timer,
    Note,
}

impl Tab {
    /// In the order of the panel.
    pub const ALL: &[Tab] = &[Tab::Timer, Tab::Note];

    pub fn name(self) -> &'static str {
        match self {
            Tab::Timer => t("Timer"),
            Tab::Note => t("Anteckning"),
        }
    }

    fn symbol(self) -> &'static str {
        match self {
            Tab::Timer => "\u{E916}",
            Tab::Note => "\u{E70B}",
        }
    }

    /// What the command in Start calls it.
    pub fn from_id(id: &str) -> Option<Tab> {
        match id {
            "timer" => Some(Tab::Timer),
            "note" => Some(Tab::Note),
            _ => None,
        }
    }

    /// The one that Ctrl+Tab goes on to, round.
    fn next(self, by: isize) -> Tab {
        let here = Self::ALL.iter().position(|tab| *tab == self).unwrap_or(0) as isize;
        Self::ALL[(here + by).rem_euclid(Self::ALL.len() as isize) as usize]
    }
}

#[derive(Default)]
pub struct Tools {
    /// The page that was used last.
    pub tab: Tab,
}

/// What a thread has read from the disk for a page.
pub enum News {
    Note(String),
}

/// The text of the note, or nothing when there is none.
pub fn note_of(path: &Path) -> String {
    String::from_utf8_lossy(&std::fs::read(path).unwrap_or_default()).trim_start_matches('\u{feff}').chars().take(NOTE_MOST).collect()
}

impl App {
    pub(crate) fn toolbox_panel(&self, g: &Gfx) -> Vec<(Rect, Action)> {
        let kind = Kind::Toolbox;
        let r = self.card(g, kind);
        let mut hits = vec![];
        self.heading(g, r, t("Verktyg"));
        self.close_button(g, kind, &mut hits, r);
        for (i, tab) in Tab::ALL.iter().enumerate() {
            let area = rect(r.left + i as f32 * 78.0, r.top + 30.0, 72.0, 46.0);
            let chosen = *tab == self.tools.tab;
            g.fill(area, self.corner(10.0), white(if chosen { 0.14 } else if self.pointed(kind, &area) { 0.10 } else { 0.06 }));
            if chosen {
                g.outline(area, self.corner(10.0), tone(g.light, 0.95), 1.5);
            }
            g.symbol(tab.symbol(), rect(area.left, area.top + 5.0, 72.0, 20.0), 15.0, if chosen { tone(g.light, 1.0) } else { white(0.85) });
            let size = if g.width(tab.name(), 10.5, 500) > 68.0 { 9.5 } else { 10.5 };
            g.text(tab.name(), rect(area.left + 2.0, area.top + 26.0, 68.0, 16.0), size, 500, Align::Center, white(if chosen { 0.95 } else { 0.7 }));
            hits.push((area, Action::Tool(*tab)));
        }
        let page = rect(r.left, r.top + 88.0, r.right - r.left, r.bottom - r.top - 88.0);
        match self.tools.tab {
            Tab::Timer => self.timer_page(g, page, &mut hits),
            Tab::Note => self.note_page(g, page, &mut hits),
        }
        hits
    }

    /// The timer of the island: how far it has come, and what starts and stops it.
    fn timer_page(&self, g: &Gfx, page: Rect, hits: &mut Vec<(Rect, Action)>) {
        let (x, y) = ((page.left + page.right) / 2.0, page.top + 104.0);
        let left = self.timer.as_ref().map(|timer| (timer, timer.until.saturating_duration_since(Instant::now())));
        g.ring(x, y, 78.0, left.map_or(0.0, |(timer, left)| left.as_secs_f32() / timer.total.as_secs_f32().max(1.0)));
        let time = left.map_or(0, |(_, left)| left.as_secs());
        let color = left.map_or(white(0.5), |(timer, _)| if timer.pause { view::hex(0x7fd88f) } else { tone(g.light, 1.0) });
        g.text(&format!("{:02}:{:02}", time / 60, time % 60), rect(x - 70.0, y - 26.0, 140.0, 40.0), 32.0, 600, Align::Center, color);
        let under = match &self.timer {
            None => t("Välj en tid").to_string(),
            Some(timer) if timer.work => t("Arbete").to_string(),
            Some(timer) if timer.pause => t("Paus").to_string(),
            Some(timer) => fill("Timer {} min", timer.total.as_secs() / 60),
        };
        g.text(&under, rect(x - 70.0, y + 16.0, 140.0, 18.0), 12.0, 400, Align::Center, white(0.75));
        for (i, (minutes, words)) in [(5, "5"), (15, "15"), (25, "25"), (view::POMODORO, "25+5")].into_iter().enumerate() {
            self.button(g, Kind::Toolbox, hits, rect(page.left + i as f32 * 98.0, page.top + 216.0, 90.0, 40.0), words, false, Some(Action::Timer(minutes)));
        }
        if self.timer.is_some() {
            self.button(g, Kind::Toolbox, hits, rect(page.left, page.top + 266.0, page.right - page.left, 40.0), t("Stoppa"), false, Some(Action::Timer(0)));
        }
    }

    /// The note in one plate. All of it opens the window that the note is written in.
    fn note_page(&self, g: &Gfx, page: Rect, hits: &mut Vec<(Rect, Action)>) {
        g.fill(page, self.corner(13.0), white(if self.pointed(Kind::Toolbox, &page) { 0.10 } else { 0.06 }));
        let inside = rect(page.left + 14.0, page.top + 14.0, page.right - page.left - 28.0, page.bottom - page.top - 28.0);
        let empty = self.note.trim().is_empty();
        g.clipped(inside, || g.text(if empty { t("Klicka för att skriva") } else { &self.note }, inside, 14.0, 400, Align::Page, white(if empty { 0.6 } else { 0.95 })));
        hits.push((page, Action::OpenNote));
    }
}

impl Glimt {
    /// Opens the panel on this page, or turns to it when it is open already.
    pub(crate) fn open_tools(&mut self, tab: Option<Tab>) -> After {
        if let Some(tab) = tab {
            self.app.tools.tab = tab;
        }
        if self.surface(Kind::Toolbox).visible {
            self.show_tool(self.app.tools.tab);
            return After::Focus(self.surface(Kind::Toolbox).window);
        }
        self.toggle(Kind::Toolbox)
    }

    pub(crate) fn show_tool(&mut self, tab: Tab) {
        self.app.tools.tab = tab;
        self.read_tool();
        self.stale(Kind::Toolbox);
        self.draw();
    }

    /// Asks a thread for what the page shows of the disk, for a busy disk can take seconds. `tool_read` gets it.
    pub(crate) fn read_tool(&mut self) {
        match self.app.tools.tab {
            Tab::Note => {
                let path = self.folder.join("note.txt");
                self.ask_disk(move || News::Note(note_of(&path)));
            }
            Tab::Timer => {}
        }
    }

    /// Runs `read` after what is still to be written, and posts the answer.
    fn ask_disk(&self, read: impl FnOnce() -> News + Send + 'static) {
        let (news, window) = (self.tool_news.clone(), self.surfaces[0].window.0 as isize);
        _ = self.disk.send(Box::new(move || {
            let answer = read();
            news.lock().unwrap().push(answer);
            _ = unsafe { PostMessageW(Some(windows::Win32::Foundation::HWND(window as _)), TOOL_READ, WPARAM(0), LPARAM(0)) };
        }));
    }

    pub(crate) fn tool_read(&mut self) -> After {
        let news = std::mem::take(&mut *self.tool_news.lock().unwrap());
        for answer in news {
            match answer {
                News::Note(text) => {
                    if self.app.note != text {
                        self.app.note = text;
                        self.stale(Kind::Note);
                    }
                }
            }
        }
        self.stale(Kind::Toolbox);
        self.draw();
        After::Nothing
    }

    /// The keys of this panel that are not those of every panel. None leaves the key to `key`.
    pub(crate) fn tool_key(&mut self, key: windows::Win32::UI::Input::KeyboardAndMouse::VIRTUAL_KEY, ctrl: bool, shift: bool, alt: bool) -> Option<After> {
        match tool_key(key.0, ctrl, shift, alt, self.app.keyboard.is_some())? {
            Key::Turn(by) => self.show_tool(self.app.tools.tab.next(by)),
        }
        Some(After::Nothing)
    }
}

/// What a key does here.
#[derive(Debug, PartialEq)]
enum Key {
    /// To the next page or the one before.
    Turn(isize),
}

/// AltGr, which writes @ and brackets on many keyboards, arrives as Ctrl and Alt: nothing happens while Alt is down.
/// `walking` is whether Tab has put the keyboard on a button, which then has the arrows and Enter.
fn tool_key(key: u16, ctrl: bool, shift: bool, alt: bool, _walking: bool) -> Option<Key> {
    const TAB: u16 = 9;
    match key {
        _ if alt => None,
        TAB if ctrl => Some(Key::Turn(if shift { -1 } else { 1 })),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ctrl_tab_goes_round_the_tools_but_not_with_alt() {
        assert_eq!((tool_key(9, true, false, false, false), tool_key(9, true, true, false, true)), (Some(Key::Turn(1)), Some(Key::Turn(-1))));
        assert_eq!((tool_key(9, true, false, true, false), tool_key(9, false, false, false, false), tool_key(b'2' as u16, true, false, false, false)), (None, None, None));
        let mut tab = Tab::ALL[0];
        (0..Tab::ALL.len()).for_each(|_| tab = tab.next(1));
        assert!(tab == Tab::ALL[0] && tab.next(-1) == *Tab::ALL.last().unwrap());
    }

    #[test]
    fn a_note_is_read_without_its_mark_and_not_longer_than_it_can_be_shown() {
        let file = std::env::temp_dir().join(format!("glimt-verktyg-note-{}.txt", std::process::id()));
        std::fs::write(&file, format!("\u{feff}{}", "a".repeat(NOTE_MOST + 9))).unwrap();
        assert_eq!(note_of(&file), "a".repeat(NOTE_MOST));
        std::fs::remove_file(&file).unwrap();
        assert_eq!(note_of(&file), "");
    }
}
