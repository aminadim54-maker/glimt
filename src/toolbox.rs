//! "Verktyg": one panel beside the dock for the small tools, with a tab for each. What a page shows is only read while it is the one shown.

use std::path::Path;
use std::time::Instant;

use windows::Win32::Foundation::{GlobalFree, LPARAM, WPARAM};
use windows::Win32::Graphics::Direct2D::ID2D1Bitmap;
use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, SetTimer};

use crate::draw::*;
use crate::lang::{self, fill, t};
use crate::logic;
use crate::shell::{self, Clip, Shot};
use crate::{snip, sys};
use crate::view::{self, Action, App, Kind};
use crate::{After, CARET, Glimt, Setting, TOOL_COPIED, TOOL_READ};

/// Width and height of the panel, the same for every page, so that nothing jumps.
pub const SIZE: (f32, f32) = (420.0, 520.0);
/// What a note can show, here and in its widget.
const NOTE_MOST: usize = 2000;
/// No more tasks are added after these.
const TODO_MOST: usize = 100;
const TODO_ROWS: usize = 8;
const TODO_HIGH: f32 = 40.0;
const CLIP_ROWS: usize = 6;
const CLIP_HIGH: f32 = 48.0;
/// The buttons over what has been copied: everything, or one kind of it.
const ALL_KINDS: u8 = 0;
const TEXTS: u8 = 1;
const PICTURES: u8 = 2;
const PINNED: u8 = 3;

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Tab {
    System,
    Copied,
    /// Where the panel opens the first time: it says by itself what the panel is for.
    #[default]
    Todo,
    Timer,
    Note,
}

impl Tab {
    /// In the order of the panel.
    pub const ALL: &[Tab] = &[Tab::Copied, Tab::Todo, Tab::Timer, Tab::Note, Tab::System];

    pub fn name(self) -> &'static str {
        match self {
            Tab::System => t("System"),
            Tab::Copied => t("Kopierat"),
            Tab::Todo => t("Att göra"),
            Tab::Timer => t("Timer"),
            Tab::Note => t("Anteckning"),
        }
    }

    fn symbol(self) -> &'static str {
        match self {
            Tab::System => "\u{E9D9}",
            Tab::Copied => "\u{E77F}",
            Tab::Todo => "\u{E9D5}",
            Tab::Timer => "\u{E916}",
            Tab::Note => "\u{E70B}",
        }
    }

    /// What the command in Start calls it.
    pub fn from_id(id: &str) -> Option<Tab> {
        match id {
            "system" => Some(Tab::System),
            "copied" => Some(Tab::Copied),
            "todo" => Some(Tab::Todo),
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
    /// The tasks, those left to do first. `todo.txt` in Glimt's folder.
    pub todo: Vec<(bool, String)>,
    pub todo_file: File,
    /// The last change is not on the disk.
    pub unsaved: bool,
    /// Writes that the disk has not answered. Until then what is here is newer than any reading of the file.
    pub writing: usize,
    /// What is written in the field of the page.
    pub entry: String,
    /// The row that the arrows are on. None until one is pressed, so that Enter and Delete never act on a row nobody chose.
    pub chosen: Option<usize>,
    pub scroll: usize,
    /// What is looked for among the copied, and which button over the list is lit.
    pub find: String,
    pub kind: u8,
    /// Small pictures of the copied ones, by their key, for as long as the list is shown.
    pub thumbs: Vec<(u64, ID2D1Bitmap)>,
    /// Bytes of memory used and in all, and seconds since the computer started. Read while the system is shown.
    pub memory: (u64, u64),
    pub up: u64,
    /// There is no reading of the graphics card: none yet, or the computer has no counter for it.
    pub no_gpu: bool,
    /// The note has been read, so an empty one is empty.
    pub noted: bool,
}

/// One row of what has been copied.
#[derive(Debug, PartialEq)]
pub enum Listed<'a> {
    /// And whether it is pinned.
    Text(bool, &'a str),
    Picture(&'a Shot),
}

/// How far Glimt has come with a file of the user's: nothing is written over one that has not been read.
#[derive(Clone, Copy, PartialEq, Default, Debug)]
pub enum File {
    #[default]
    Reading,
    Ready,
    Broken,
}

impl Tools {
    /// Opens on the page that was shown last, and the first time on the list of things to do.
    pub fn new(last: usize) -> Tools {
        Tools { tab: last.checked_sub(1).and_then(|i| Tab::ALL.get(i).copied()).unwrap_or_default(), ..Default::default() }
    }

    /// Chooses the row above or below, and scrolls until it is seen.
    fn choose(&mut self, by: isize, rows: usize, seen: usize) {
        let Some(last) = rows.checked_sub(1) else { return };
        let to = self.chosen.map_or(if by > 0 { 0 } else { last }, |at| (at as isize + by).clamp(0, last as isize) as usize);
        self.chosen = Some(to);
        self.scroll = self.scroll.min(to).max((to + 1).saturating_sub(seen));
    }

    fn scroll_by(&mut self, by: isize, rows: usize, seen: usize) -> bool {
        let to = (self.scroll as isize + by).clamp(0, rows.saturating_sub(seen) as isize) as usize;
        // A row that is out of sight is not what Delete and Enter act on.
        self.chosen = self.chosen.filter(|i| (to..to + seen).contains(i));
        std::mem::replace(&mut self.scroll, to) != to
    }

    /// First in the list. False when there is nothing to add or no room for it.
    fn add(&mut self) -> bool {
        let words = self.entry.trim();
        if words.is_empty() || self.todo.len() >= TODO_MOST || self.todo_file != File::Ready {
            return false;
        }
        self.todo.insert(0, (false, words.into()));
        (self.entry, self.scroll, self.chosen) = (String::new(), 0, None);
        true
    }

    /// Ticked goes to the top of those that are done, unticked last among those left: the same place.
    fn tick(&mut self, i: usize) {
        let (done, text) = self.todo.remove(i);
        let at = self.todo.iter().position(|task| task.0).unwrap_or(self.todo.len());
        self.todo.insert(at, (!done, text));
    }

    /// One step among those of its own kind. True if it moved.
    fn shift(&mut self, i: usize, by: isize) -> bool {
        let to = i.wrapping_add_signed(by);
        let can = self.todo.get(to).zip(self.todo.get(i)).is_some_and(|(there, here)| there.0 == here.0);
        if can {
            self.todo.swap(i, to);
        }
        can
    }
}

/// What a thread has read from the disk for a page.
pub enum News {
    Note(String),
    /// The tasks, or None when the file is there but cannot be read.
    Todo(Option<Vec<(bool, String)>>),
    /// Whether the tasks were written.
    Saved(bool),
    Disks(Vec<(char, f32, u64)>),
}

/// How long it has been, in the two largest units of it.
fn since(seconds: u64) -> String {
    let (days, hours, minutes) = (seconds / 86_400, seconds / 3600 % 24, seconds / 60 % 60);
    if days > 0 {
        format!("{days} d {hours} h")
    } else if hours > 0 {
        format!("{hours} h {minutes} min")
    } else {
        format!("{minutes} min")
    }
}

/// A missing file is an empty list. One that cannot be read, or is in another writing than UTF-8, is left alone.
fn todo_read(path: &Path) -> Option<Vec<(bool, String)>> {
    // A folder of that name is not a missing file, whatever the reading of it answers.
    if path.is_dir() {
        return None;
    }
    match std::fs::read(path) {
        // Plain letters in UTF-16 are UTF-8 too, with a zero after each.
        Ok(bytes) => String::from_utf8(bytes).ok().filter(|text| !text.contains('\0')).map(|text| logic::todo_from(&text)),
        Err(error) => (error.kind() == std::io::ErrorKind::NotFound).then(Vec::new),
    }
}

/// The bytes in memory that the clipboard can take over.
fn block_of(bytes: &[u8]) -> Option<isize> {
    unsafe {
        let block = GlobalAlloc(GMEM_MOVEABLE, bytes.len()).ok()?;
        let start = GlobalLock(block) as *mut u8;
        if start.is_null() {
            _ = GlobalFree(Some(block));
            return None;
        }
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), start, bytes.len());
        _ = GlobalUnlock(block);
        Some(block.0 as isize)
    }
}

/// The text of the note, or nothing when there is none.
pub fn note_of(path: &Path) -> String {
    String::from_utf8_lossy(&std::fs::read(path).unwrap_or_default()).trim_start_matches('\u{feff}').chars().take(NOTE_MOST).collect()
}

impl App {
    /// The field of the page that is shown, if it has one.
    pub fn tool_words(&mut self) -> Option<&mut String> {
        match self.tools.tab {
            Tab::Copied if self.state.clips => Some(&mut self.tools.find),
            Tab::Todo if self.tools.todo_file != File::Broken => Some(&mut self.tools.entry),
            _ => None,
        }
    }

    /// What has been copied as it is listed: the pinned texts first, in the order they were pinned, then the rest newest first.
    /// Pictures have no words, so none of them is left when something is searched for.
    pub fn clips_shown(&self) -> Vec<Listed<'_>> {
        let (words, kind) = (self.tools.find.trim().to_lowercase(), self.tools.kind);
        let pinned = self.pinned_clips.iter().filter(|_| kind != PICTURES).map(|text| Listed::Text(true, text));
        let others = self.clips.iter().filter_map(|clip| match clip {
            Clip::Text(text) => (matches!(kind, ALL_KINDS | TEXTS) && !self.pinned_clips.contains(text)).then(|| Listed::Text(false, text)),
            Clip::Shot(shot) => (matches!(kind, ALL_KINDS | PICTURES) && words.is_empty()).then(|| Listed::Picture(shot)),
        });
        pinned.chain(others).filter(|row| !matches!(row, Listed::Text(_, text) if !text.to_lowercase().contains(&words))).collect()
    }

    /// The rows of the list on the page that is shown, and how many of them are seen at once.
    fn tool_rows(&self) -> (usize, usize) {
        match self.tools.tab {
            Tab::Copied => (self.clips_shown().len(), CLIP_ROWS),
            Tab::Todo => (self.tools.todo.len(), TODO_ROWS),
            _ => (0, 1),
        }
    }

    /// Chooses the row above or below, and scrolls until it is seen.
    fn tool_choose(&mut self, by: isize) {
        let (rows, seen) = self.tool_rows();
        self.tools.choose(by, rows, seen);
    }

    /// True if it moved.
    fn tool_scroll(&mut self, by: isize) -> bool {
        let (rows, seen) = self.tool_rows();
        self.tools.scroll_by(by, rows, seen)
    }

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
            Tab::Copied => self.copied_page(g, page, &mut hits),
            Tab::Todo => self.todo_page(g, page, &mut hits),
            Tab::Timer => self.timer_page(g, page, &mut hits),
            Tab::Note => self.note_page(g, page, &mut hits),
            Tab::System => self.system_page(g, page),
        }
        hits
    }

    /// The field that letters go to, see `typed`.
    fn tool_field(&self, g: &Gfx, page: Rect, symbol: &str, empty: &str, words: &str) {
        let f = rect(page.left, page.top, page.right - page.left, 36.0);
        let radius = self.corner(18.0);
        g.fill(f, radius, white(0.10));
        g.outline(rect(f.left + 0.75, f.top + 0.75, f.right - f.left - 1.5, 34.5), (radius - 0.75).max(0.0), tone(g.light, 0.85), 1.5);
        g.symbol(symbol, rect(f.left + 8.0, f.top, 26.0, 36.0), 14.0, tone(g.light, 1.0));
        let text = rect(f.left + 40.0, f.top, f.right - f.left - 50.0, 36.0);
        if words.is_empty() {
            g.text(empty, text, 14.0, 400, Align::Left, white(0.55));
            if self.caret {
                g.fill(rect(text.left - 3.0, f.top + 9.0, 2.0, 18.0), 0.0, tone(g.light, 1.0));
            }
            return;
        }
        let shown = format!("{words}{}", if self.caret { "|" } else { "" });
        let wide = g.width(&shown, 14.0, 400) + 1.0;
        // Longer than the field, its end is what is seen: that is where the typing goes on.
        let place = if wide > text.right - text.left { Rect { left: text.right - wide, ..text } } else { text };
        g.clipped(text, || g.text(&shown, place, 14.0, 400, Align::Left, white(1.0)));
    }

    /// One plain line, or two, in the middle of where the rows would be.
    fn tool_empty(&self, g: &Gfx, page: Rect, top: f32, words: &str) {
        let (first, second) = g.two_lines(words, page.right - page.left - 40.0, 13.0, 400);
        for (i, line) in [first, second].into_iter().enumerate() {
            g.text(line, rect(page.left, top + i as f32 * 20.0, page.right - page.left, 20.0), 13.0, 400, Align::Center, white(0.75));
        }
    }

    /// The thin mark beside a list that has more rows than are seen.
    fn tool_mark(&self, g: &Gfx, x: f32, top: f32, high: f32, rows: usize, seen: usize) {
        if rows > seen {
            let part = high / rows as f32;
            g.fill(rect(x, top + self.tools.scroll as f32 * part, 3.0, (seen as f32 * part).max(8.0)), 1.5, white(0.3));
        }
    }

    fn copied_page(&self, g: &Gfx, page: Rect, hits: &mut Vec<(Rect, Action)>) {
        let kind = Kind::Toolbox;
        let wide = page.right - page.left;
        if !self.state.clips {
            g.symbol("\u{E77F}", rect(page.left, page.top + 90.0, wide, 40.0), 28.0, white(0.85));
            g.text(t("Urklippshistoriken är av"), rect(page.left, page.top + 140.0, wide, 22.0), 14.0, 600, Align::Center, white(0.95));
            self.tool_empty(g, page, page.top + 170.0, t("Det du kopierar finns bara i minnet och glöms när Glimt stängs"));
            self.button(g, kind, hits, rect(page.left + 122.0, page.top + 224.0, 140.0, 34.0), t("Slå på"), true, Some(Action::Set(Setting::Clips)));
            return;
        }
        let tools = &self.tools;
        self.tool_field(g, page, "\u{E721}", t("Sök bland det kopierade"), &tools.find);
        for (i, (value, name)) in [(ALL_KINDS, t("Alla")), (TEXTS, t("Text")), (PICTURES, t("Bilder")), (PINNED, t("Fästa"))].into_iter().enumerate() {
            self.button(g, kind, hits, rect(page.left + i as f32 * 97.5, page.top + 44.0, 91.5, 28.0), name, tools.kind == value, Some(Action::ClipKind(value)));
        }
        let top = page.top + 80.0;
        let shown = self.clips_shown();
        if shown.is_empty() {
            let why = if !tools.find.trim().is_empty() {
                t("Inget kopierat passar")
            } else if tools.kind == PICTURES {
                t("Inga bilder än")
            } else if tools.kind == PINNED {
                t("Fäst en text med stjärnan, så ligger den kvar tills Glimt stängs")
            } else {
                t("Kopiera något, så finns det här")
            };
            self.tool_empty(g, page, top + 110.0, why);
        }
        for (i, listed) in shown.iter().enumerate().skip(tools.scroll).take(CLIP_ROWS) {
            let row = rect(page.left - 4.0, top + (i - tools.scroll) as f32 * CLIP_HIGH, wide + 8.0, CLIP_HIGH);
            let (chosen, pointed) = (tools.chosen == Some(i), self.pointed(kind, &row));
            if chosen || pointed {
                g.fill(rect(row.left, row.top + 1.0, row.right - row.left, CLIP_HIGH - 2.0), self.corner(10.0), white(if chosen { 0.11 } else { 0.06 }));
            }
            let (pinned, text) = match *listed {
                Listed::Text(pinned, text) => (pinned, text),
                Listed::Picture(shot) => {
                    if let Some((_, small)) = tools.thumbs.iter().find(|thumb| thumb.0 == shot.key) {
                        g.picture(small, rect(row.left + 6.0, row.top + 4.0, 72.0, 40.0), self.corner(6.0), 1.0);
                    }
                    let line = |down: f32, high: f32| rect(row.left + 88.0, row.top + down, row.right - row.left - 96.0, high);
                    g.text(&format!("{} \u{D7} {}", shot.wide, shot.high), line(6.0, 18.0), 13.5, 500, Align::Left, white(0.97));
                    g.text(t("Bild"), line(26.0, 16.0), 11.5, 400, Align::Left, white(0.65));
                    hits.push((row, Action::Clip(i)));
                    continue;
                }
            };
            g.symbol("\u{E8C8}", rect(row.left + 9.0, row.top + 10.0, 28.0, 28.0), 16.0, white(0.85));
            let flat: String = text.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(240).collect();
            let room = row.right - row.left - 92.0;
            let (first, second) = g.two_lines(&flat, room, 13.5, 400);
            let line = |down: f32, high: f32| rect(row.left + 48.0, row.top + down, room, high);
            if second.is_empty() {
                g.text(first, line(0.0, CLIP_HIGH), 13.5, 400, Align::Left, white(0.97));
            } else {
                g.text(first, line(6.0, 18.0), 13.5, 400, Align::Left, white(0.97));
                g.text(second, line(26.0, 16.0), 11.5, 400, Align::Left, white(0.65));
            }
            // The star comes before the row, so that it is the one that is pressed.
            if pinned || self.pinned_clips.len() < shell::MOST_PINNED {
                let star = rect(row.right - 40.0, row.top + 7.0, 34.0, 34.0);
                let color = if pinned || self.pointed(kind, &star) { tone(g.light, 1.0) } else { white(0.55) };
                g.symbol(if pinned { "\u{E735}" } else { "\u{E734}" }, star, 14.0, color);
                hits.push((star, Action::PinClip(i)));
            }
            hits.push((row, Action::Clip(i)));
        }
        self.tool_mark(g, page.right + 6.0, top, CLIP_ROWS as f32 * CLIP_HIGH, shown.len(), CLIP_ROWS);
        let foot = page.top + 372.0;
        if !shown.is_empty() {
            g.text(t("Klicka för att kopiera igen"), rect(page.left, foot, 230.0, 32.0), 11.5, 400, Align::Left, white(0.55));
        }
        // Not under a list where nothing would go away.
        if shown.iter().any(|row| !matches!(row, Listed::Text(true, _))) {
            let words = t("Glöm allt");
            let button = g.width(words, 13.0, 600) + 24.0;
            self.button(g, kind, hits, rect(page.right - button, foot, button, 32.0), words, false, Some(Action::ForgetClips));
        }
    }

    fn todo_page(&self, g: &Gfx, page: Rect, hits: &mut Vec<(Rect, Action)>) {
        let kind = Kind::Toolbox;
        let tools = &self.tools;
        if tools.todo_file == File::Broken {
            self.tool_empty(g, page, page.top + 140.0, t("Listan kan inte läsas"));
            self.button(g, kind, hits, rect(page.left + 92.0, page.top + 184.0, 200.0, 34.0), t("Öppna filen"), true, Some(Action::TodoFile));
            return;
        }
        let full = tools.todo.len() >= TODO_MOST;
        self.tool_field(g, page, "\u{E710}", if full { t("Listan är full") } else { t("Lägg till och tryck Enter") }, &tools.entry);
        let top = page.top + 44.0;
        let ready = tools.todo_file == File::Ready;
        if ready && tools.todo.is_empty() {
            self.tool_empty(g, page, top + 100.0, t("Skriv något du ska göra, till exempel Köp mjölk"));
        }
        for (i, (done, text)) in tools.todo.iter().enumerate().skip(tools.scroll).take(TODO_ROWS) {
            let row = rect(page.left - 4.0, top + (i - tools.scroll) as f32 * TODO_HIGH, page.right - page.left + 8.0, TODO_HIGH);
            let (chosen, pointed) = (tools.chosen == Some(i), self.pointed(kind, &row));
            if chosen || pointed {
                g.fill(rect(row.left, row.top + 1.0, row.right - row.left, TODO_HIGH - 2.0), self.corner(10.0), white(if chosen { 0.11 } else { 0.06 }));
            }
            let tick = rect(row.left + 10.0, row.top + 10.0, 20.0, 20.0);
            if *done {
                g.fill(tick, self.corner(6.0), tone(g.light, 1.0));
                g.symbol("\u{E73E}", tick, 12.0, INK);
            } else {
                g.outline(tick, self.corner(6.0), white(0.45), 1.5);
            }
            let room = if chosen || pointed { 280.0 } else { 340.0 };
            let place = rect(row.left + 42.0, row.top, room, TODO_HIGH);
            g.text(text, place, 13.5, 400, Align::Left, white(if *done { 0.5 } else { 0.97 }));
            if *done {
                g.fill(rect(place.left, row.top + 20.0, g.width(text, 13.5, 400).min(room), 1.0), 0.0, white(0.5));
            }
            if chosen || pointed {
                // Up only where there is a task of the same kind above.
                if !*done && i > 0 {
                    self.button(g, kind, hits, rect(row.right - 66.0, row.top + 6.0, 28.0, 28.0), "\u{E74A}", false, ready.then_some(Action::TodoUp(i)));
                }
                self.button(g, kind, hits, rect(row.right - 34.0, row.top + 6.0, 28.0, 28.0), "\u{E711}", false, ready.then_some(Action::TodoDrop(i)));
            }
            hits.push((row, Action::Todo(i)));
        }
        self.tool_mark(g, page.right + 6.0, top, TODO_ROWS as f32 * TODO_HIGH, tools.todo.len(), TODO_ROWS);
        let foot = page.top + 372.0;
        let left = tools.todo.iter().filter(|task| !task.0).count();
        if tools.unsaved {
            g.text(t("Kunde inte spara"), rect(page.left, foot, 180.0, 32.0), 12.0, 600, Align::Left, white(0.95)); // ink, not a warning colour: orange cannot be read on the light styles
        } else if full && !tools.entry.is_empty() {
            g.text(t("Listan är full"), rect(page.left, foot, 180.0, 32.0), 12.0, 600, Align::Left, white(0.95)); // the field has no room for it now
        } else if !tools.todo.is_empty() {
            g.text(&fill("{} kvar", left), rect(page.left, foot, 180.0, 32.0), 12.0, 400, Align::Left, white(0.65));
        }
        if left < tools.todo.len() {
            let words = t("Ta bort klara");
            let wide = g.width(words, 13.0, 600) + 24.0;
            self.button(g, kind, hits, rect(page.right - wide, foot, wide, 32.0), words, false, ready.then_some(Action::TodoClear));
        }
    }

    /// The timer of the island: how far it has come, and what starts and stops it.
    fn timer_page(&self, g: &Gfx, page: Rect, hits: &mut Vec<(Rect, Action)>) {
        let (x, y) = ((page.left + page.right) / 2.0, page.top + 104.0);
        let left = self.timer.as_ref().map(|timer| (timer, timer.until.saturating_duration_since(Instant::now())));
        g.ring(x, y, 78.0, left.map_or(0.0, |(timer, left)| left.as_secs_f32() / timer.total.as_secs_f32().max(1.0)));
        let time = left.map_or(0, |(_, left)| left.as_secs());
        let color = if left.is_some() { tone(g.light, 1.0) } else { white(0.5) };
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

    /// How the computer is doing, from what Glimt reads already.
    fn system_page(&self, g: &Gfx, page: Rect) {
        let wide = page.right - page.left;
        let half = (wide - 10.0) / 2.0;
        for (i, (name, value)) in [(t("Processor"), Some(self.cpu)), (t("Grafik"), (!self.tools.no_gpu).then_some(self.gpu))].into_iter().enumerate() {
            let plate = rect(page.left + i as f32 * (half + 10.0), page.top, half, 124.0);
            g.fill(plate, self.corner(13.0), white(0.06));
            let x = plate.left + half / 2.0;
            g.ring(x, plate.top + 52.0, 34.0, value.unwrap_or(0.0) / 100.0);
            let number = value.map_or("\u{2013}".into(), |value| format!("{value:.0}%"));
            g.text(&number, rect(x - 30.0, plate.top + 41.0, 60.0, 22.0), 16.0, 600, Align::Center, white(1.0));
            g.text(name, rect(plate.left, plate.top + 96.0, half, 18.0), 12.0, 500, Align::Center, white(0.75));
        }
        let (used, all) = self.tools.memory;
        let gigabytes = |bytes: u64| {
            let size = format!("{:.1}", bytes as f64 / (1u64 << 30) as f64);
            if lang::comma() { size.replace('.', ",") } else { size }
        };
        let y = page.top + 136.0;
        g.text(t("Minne"), rect(page.left, y, 120.0, 20.0), 13.0, 600, Align::Left, white(0.95));
        g.text(&format!("{} / {} GB", gigabytes(used), gigabytes(all)), rect(page.left + 120.0, y, wide - 120.0, 20.0), 12.0, 400, Align::Right, white(0.75));
        let part = used as f32 / all.max(1) as f32;
        g.fill(rect(page.left, y + 24.0, wide, 6.0), 3.0, white(0.14));
        g.fill(rect(page.left, y + 24.0, (wide * part).clamp(6.0, wide), 6.0), 3.0, if part > 0.92 { view::hex(0xff6a5a) } else { tone(g.light, 1.0) });
        for (i, disk) in self.disks.iter().take(3).enumerate() {
            self.disk_row(g, page, page.top + 176.0 + i as f32 * 36.0, disk);
        }
        // In the foot, where it stays when the disks have answered.
        let foot = page.top + 372.0;
        g.text(t("Igång"), rect(page.left, foot, 120.0, 32.0), 13.0, 600, Align::Left, white(0.95));
        g.text(&since(self.tools.up), rect(page.left + 120.0, foot, wide - 120.0, 32.0), 12.0, 400, Align::Right, white(0.75));
    }

    /// The note in one plate. All of it opens the window that the note is written in.
    fn note_page(&self, g: &Gfx, page: Rect, hits: &mut Vec<(Rect, Action)>) {
        g.fill(page, self.corner(13.0), white(if self.pointed(Kind::Toolbox, &page) { 0.10 } else { 0.06 }));
        let inside = rect(page.left + 14.0, page.top + 14.0, page.right - page.left - 28.0, page.bottom - page.top - 28.0);
        let empty = self.note.trim().is_empty();
        let hint = if self.tools.noted { t("Klicka för att skriva") } else { "" };
        g.clipped(inside, || g.text(if empty { hint } else { &self.note }, inside, 14.0, 400, Align::Page, white(if empty { 0.6 } else { 0.95 })));
        hits.push((page, Action::OpenNote));
    }
}

impl Glimt {
    /// Opens the panel on this page, or turns to it when it is open already.
    pub(crate) fn open_tools(&mut self, tab: Option<Tab>) -> After {
        if let Some(tab) = tab.filter(|tab| *tab != self.app.tools.tab) {
            (self.app.tools.tab, self.app.tools.chosen, self.app.tools.scroll) = (tab, None, 0);
        }
        if self.surface(Kind::Toolbox).visible {
            self.show_tool(self.app.tools.tab);
            return After::Focus(self.surface(Kind::Toolbox).window);
        }
        self.toggle(Kind::Toolbox)
    }

    pub(crate) fn show_tool(&mut self, tab: Tab) {
        if tab != self.app.tools.tab {
            (self.app.tools.tab, self.app.tools.chosen, self.app.tools.scroll) = (tab, None, 0);
        }
        self.caret_on();
        self.read_tool();
        self.stale(Kind::Toolbox);
        self.draw();
    }

    /// Asks a thread for what the page shows of the disk, for a busy disk can take seconds. `tool_read` gets it.
    pub(crate) fn read_tool(&mut self) {
        match self.app.tools.tab {
            // Kept in memory, where the thread that listens puts it. A test has what it has made up.
            Tab::Copied => {
                if !cfg!(test) && self.app.state.clips {
                    self.app.clips.clone_from(&shell::CLIPS.lock().unwrap());
                }
                self.app.tools.thumbs = self.app.clips.iter().filter_map(|clip| match clip {
                    Clip::Shot(shot) => Some((shot.key, self.g.bitmap(&shot.small).ok()?)),
                    Clip::Text(_) => None,
                }).collect();
            }
            Tab::Note => {
                let path = self.folder.join("note.txt");
                self.ask_disk(move || News::Note(note_of(&path)));
            }
            // What could not be written is newer than the file.
            Tab::Todo if self.app.tools.unsaved => self.write_todo(),
            Tab::Todo if self.app.tools.writing > 0 => {}
            Tab::Todo => {
                if self.app.tools.todo_file == File::Ready {
                    self.app.tools.todo_file = File::Reading;
                }
                let path = self.folder.join("todo.txt");
                self.ask_disk(move || News::Todo(todo_read(&path)));
            }
            Tab::Timer => {}
            Tab::System => {
                // What was read the last time is old: a dash until the thread has read again.
                if self.graphics.as_ref().is_none_or(|thread| thread.is_finished()) {
                    self.load_read.store(u32::MAX, std::sync::atomic::Ordering::Relaxed);
                    self.app.tools.no_gpu = true;
                }
                self.read_system();
                // A sleeping disk wakes up to answer.
                self.ask_thread(&self.files, || News::Disks(sys::disks()));
            }
        }
    }

    /// What the page of the system reads by itself each second. The processor is read for the whole of Glimt.
    pub(crate) fn read_system(&mut self) {
        (self.app.tools.memory, self.app.tools.up) = (sys::memory(), sys::up());
        self.update_graphics();
    }

    pub(crate) fn system_shown(&mut self) -> bool {
        self.surface(Kind::Toolbox).visible && self.app.tools.tab == Tab::System
    }

    /// The bar of the field blinks while a page with a field is shown.
    pub(crate) fn caret_on(&mut self) {
        if self.app.tool_words().is_some() {
            self.app.caret = true;
            _ = unsafe { SetTimer(Some(self.surfaces[0].window), CARET, 530, None) };
        }
    }

    /// Written to the side first, so that a crash never leaves half a list behind.
    pub(crate) fn write_todo(&mut self) {
        self.app.tools.writing += 1;
        let (text, folder) = (logic::todo_text(&self.app.tools.todo), self.folder.clone());
        self.ask_disk(move || News::Saved(sys::write_whole(&folder.join("todo.txt"), &text).is_ok()));
    }

    /// Changes the tasks, writes them and shows it. Nothing happens while the file has not been read.
    pub(crate) fn change_todo(&mut self, change: impl FnOnce(&mut Tools)) {
        if self.app.tools.todo_file != File::Ready {
            return;
        }
        let before = self.app.tools.todo.clone();
        change(&mut self.app.tools);
        self.app.tools.chosen = self.app.tools.chosen.filter(|_| !self.app.tools.todo.is_empty()).map(|i| i.min(self.app.tools.todo.len() - 1));
        self.app.tool_scroll(0);
        if before != self.app.tools.todo {
            self.write_todo();
        }
        self.stale(Kind::Toolbox);
        self.draw();
    }

    /// The buttons and rows of the tasks.
    pub(crate) fn todo_act(&mut self, action: Action) -> After {
        match action {
            Action::Todo(i) if i < self.app.tools.todo.len() => self.change_todo(|tools| tools.tick(i)),
            Action::TodoUp(i) if i < self.app.tools.todo.len() => self.change_todo(|tools| _ = tools.shift(i, -1)),
            Action::TodoDrop(i) if i < self.app.tools.todo.len() => self.change_todo(|tools| _ = tools.todo.remove(i)),
            Action::TodoClear => self.change_todo(|tools| tools.todo.retain(|task| !task.0)),
            Action::TodoFile => {
                if !cfg!(test) {
                    sys::launch(&self.folder.join("todo.txt").to_string_lossy());
                }
                return self.dismiss(Kind::Toolbox);
            }
            _ => {}
        }
        After::Nothing
    }

    /// A row of what has been copied, its star, and the buttons around the list.
    pub(crate) fn clip_act(&mut self, action: Action) -> After {
        match action {
            Action::Clip(i) => {
                let clip = match self.app.clips_shown().get(i) {
                    Some(Listed::Text(_, text)) => Clip::Text(text.to_string()),
                    Some(Listed::Picture(shot)) => {
                        let Some(clip) = self.app.clips.iter().find(|clip| matches!(clip, Clip::Shot(kept) if kept.key == shot.key)) else { return After::Nothing };
                        clip.clone()
                    }
                    None => return After::Nothing,
                };
                self.copy_again(clip);
                // Back to the program the user was in, where it can be pasted at once.
                return self.dismiss(Kind::Toolbox);
            }
            Action::PinClip(i) => {
                let Some(Listed::Text(_, text)) = self.app.clips_shown().into_iter().nth(i) else { return After::Nothing };
                let text = text.to_string();
                if let Some(back) = shell::pin_clip(&mut self.app.pinned_clips, &text) {
                    shell::add_clip(&mut self.app.clips, Clip::Text(back.clone()));
                    if !cfg!(test) {
                        shell::add_clip(&mut shell::CLIPS.lock().unwrap(), Clip::Text(back));
                    }
                }
                self.app.tools.chosen = None;
            }
            Action::ClipKind(kind) => (self.app.tools.kind, self.app.tools.chosen, self.app.tools.scroll) = (kind, None, 0),
            Action::ForgetClips => {
                if !cfg!(test) {
                    shell::CLIPS.lock().unwrap().clear();
                }
                self.app.clips.clear();
                self.app.tools.thumbs.clear();
                (self.app.tools.chosen, self.app.tools.scroll) = (None, 0);
            }
            _ => {}
        }
        self.app.tool_scroll(0);
        self.stale(Kind::Toolbox);
        self.draw();
        After::Nothing
    }

    /// On a thread, since another program may hold the clipboard. Only when it cannot be done is anything said.
    fn copy_again(&self, clip: Clip) {
        if cfg!(test) {
            return; // a test leaves what the user has copied alone
        }
        let window = self.surfaces[0].window.0 as isize;
        shell::with_clips(move || {
            let copied = match &clip {
                Clip::Text(text) => snip::copy_text(text),
                Clip::Shot(shot) => block_of(&shot.dib).is_some_and(|block| shell::set_clipboard(block, shell::DIB)),
            };
            if !copied {
                _ = unsafe { PostMessageW(Some(windows::Win32::Foundation::HWND(window as _)), TOOL_COPIED, WPARAM(0), LPARAM(0)) };
            }
        });
    }

    /// The wheel over the panel.
    pub(crate) fn tool_wheel(&mut self, rows: i32) {
        if self.app.tool_scroll(-rows as isize) {
            self.stale(Kind::Toolbox);
            self.draw();
        }
    }

    /// Runs `read` after what is still to be written, and posts the answer.
    fn ask_disk(&self, read: impl FnOnce() -> News + Send + 'static) {
        self.ask_thread(&self.disk, read);
    }

    fn ask_thread(&self, thread: &shell::Jobs, read: impl FnOnce() -> News + Send + 'static) {
        let (news, window) = (self.tool_news.clone(), self.surfaces[0].window.0 as isize);
        _ = thread.send(Box::new(move || {
            let answer = read();
            news.lock().unwrap().push(answer);
            _ = unsafe { PostMessageW(Some(windows::Win32::Foundation::HWND(window as _)), TOOL_READ, WPARAM(0), LPARAM(0)) };
        }));
    }

    pub(crate) fn tool_read(&mut self) -> After {
        let news = std::mem::take(&mut *self.tool_news.lock().unwrap());
        for answer in news {
            match answer {
                News::Todo(read) => match read {
                    // A change made since it was asked for is newer.
                    _ if self.app.tools.unsaved || self.app.tools.writing > 0 => self.app.tools.todo_file = File::Ready,
                    Some(mut todo) => {
                        todo.sort_by_key(|task| task.0);
                        (self.app.tools.todo, self.app.tools.todo_file) = (todo, File::Ready);
                        self.app.tool_scroll(0);
                        self.app.tools.chosen = self.app.tools.chosen.filter(|i| *i < self.app.tools.todo.len());
                    }
                    None => (self.app.tools.todo, self.app.tools.todo_file, self.app.tools.chosen, self.app.tools.scroll) = (vec![], File::Broken, None, 0),
                },
                News::Saved(written) => (self.app.tools.unsaved, self.app.tools.writing) = (!written, self.app.tools.writing.saturating_sub(1)),
                News::Disks(disks) => {
                    // The widget with the disks is as high as it has to be.
                    if disks.len() != std::mem::replace(&mut self.app.disks, disks).len() {
                        self.rearrange = true;
                    }
                    self.stale(Kind::Disks);
                }
                News::Note(text) => {
                    self.app.tools.noted = true;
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
            Key::Choose(by) => {
                self.app.tool_choose(by);
                self.stale(Kind::Toolbox);
                self.draw();
            }
            Key::Shift(by) => {
                if let Some(i) = self.app.tools.chosen.filter(|_| self.app.tools.tab == Tab::Todo) {
                    self.change_todo(|tools| {
                        if tools.shift(i, by) {
                            tools.choose(by, tools.todo.len(), TODO_ROWS);
                        }
                    });
                }
            }
            Key::Enter => {
                if let Some(i) = self.app.tools.chosen.filter(|_| self.app.tools.tab == Tab::Copied) {
                    return Some(self.clip_act(Action::Clip(i)));
                }
                if self.app.tools.tab == Tab::Todo {
                    let chosen = self.app.tools.chosen;
                    match chosen {
                        _ if !self.app.tools.entry.trim().is_empty() => self.change_todo(|tools| _ = tools.add()),
                        Some(i) => self.change_todo(|tools| tools.tick(i)),
                        None => {}
                    }
                }
            }
            Key::Nothing => {}
            Key::Delete => {
                if let Some(i) = self.app.tools.chosen.filter(|_| self.app.tools.tab == Tab::Todo) {
                    self.change_todo(|tools| _ = tools.todo.remove(i));
                }
            }
            // The words go first, and only then the panel.
            Key::Escape => {
                let field = self.app.tool_words().filter(|words| !words.is_empty())?;
                field.clear();
                (self.app.tools.chosen, self.app.tools.scroll) = (None, 0);
                self.stale(Kind::Toolbox);
                self.draw();
            }
        }
        Some(After::Nothing)
    }
}

/// What a key does here.
#[derive(Debug, PartialEq)]
enum Key {
    /// To the next page or the one before.
    Turn(isize),
    /// The row above or below.
    Choose(isize),
    /// Moves the chosen task.
    Shift(isize),
    Enter,
    Delete,
    Escape,
    /// Taken and left alone: the fields have no caret, and the walk would end on the close button.
    Nothing,
}

/// AltGr, which writes @ and brackets on many keyboards, arrives as Ctrl and Alt: nothing happens while Alt is down.
/// `walking` is whether Tab has put the keyboard on a button, which then has the arrows and Enter.
fn tool_key(key: u16, ctrl: bool, shift: bool, alt: bool, walking: bool) -> Option<Key> {
    const TAB: u16 = 9;
    const ENTER: u16 = 13;
    const ESCAPE: u16 = 27;
    const LEFT: u16 = 37;
    const RIGHT: u16 = 39;
    const UP: u16 = 38;
    const DOWN: u16 = 40;
    const DELETE: u16 = 46;
    let by = if key == UP { -1 } else { 1 };
    match key {
        _ if alt => None,
        TAB if ctrl => Some(Key::Turn(if shift { -1 } else { 1 })),
        ESCAPE => Some(Key::Escape),
        _ if walking => None,
        UP | DOWN if ctrl => Some(Key::Shift(by)),
        UP | DOWN => Some(Key::Choose(by)),
        ENTER => Some(Key::Enter),
        DELETE => Some(Key::Delete),
        LEFT | RIGHT => Some(Key::Nothing),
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
    fn the_arrows_and_enter_belong_to_a_button_the_keyboard_has_reached() {
        for key in [37, 38, 39, 40, 13, 46] {
            assert!(tool_key(key, false, false, false, false).is_some() && tool_key(key, false, false, false, true).is_none() && tool_key(key, false, false, true, false).is_none(), "{key}");
        }
        assert_eq!(tool_key(38, true, false, false, false), Some(Key::Shift(-1)));
    }

    #[test]
    fn tasks_are_added_ticked_and_moved_and_nothing_is_written_before_the_file_is_read() {
        let mut tools = Tools { entry: "  Köp mjölk ".into(), ..Default::default() };
        assert!(!tools.add(), "still being read");
        tools.todo_file = File::Ready;
        assert!(tools.add() && !tools.add() && tools.entry.is_empty() && tools.chosen.is_none());
        tools.entry = "Ring".into();
        assert!(tools.add());
        let names = |tools: &Tools| tools.todo.iter().map(|task| format!("{}{}", if task.0 { "x " } else { "" }, task.1)).collect::<Vec<_>>();
        tools.tick(0);
        assert_eq!(names(&tools), ["Köp mjölk", "x Ring"]);
        assert!(!tools.shift(0, 1) && !tools.shift(1, -1) && !tools.shift(0, -1), "not across the done ones");
        tools.tick(1);
        assert_eq!(names(&tools), ["Köp mjölk", "Ring"]);
        assert!(tools.shift(1, -1));
        assert_eq!(names(&tools), ["Ring", "Köp mjölk"]);
        (0..200).for_each(|_| {
            tools.entry = "en till".into();
            tools.add();
        });
        assert_eq!((tools.todo.len(), tools.entry.as_str()), (TODO_MOST, "en till"));
        (0..20).for_each(|_| tools.choose(1, 100, TODO_ROWS));
        assert_eq!((tools.chosen, tools.scroll), (Some(19), 20 - TODO_ROWS));
        tools.choose(-19, 100, TODO_ROWS);
        assert_eq!((tools.chosen, tools.scroll), (Some(0), 0));
        assert!(!tools.scroll_by(-1, 100, TODO_ROWS) && tools.chosen == Some(0), "still in sight");
        assert!(tools.scroll_by(500, 100, TODO_ROWS) && tools.scroll == TODO_MOST - TODO_ROWS && tools.chosen.is_none());
    }

    #[test]
    fn a_file_that_cannot_be_read_is_not_taken_for_an_empty_one() {
        let file = std::env::temp_dir().join(format!("glimt-verktyg-todo-{}.txt", std::process::id()));
        _ = std::fs::remove_file(&file);
        assert_eq!(todo_read(&file), Some(vec![]));
        std::fs::write(&file, b"[ ] K\xf6p").unwrap();
        assert_eq!(todo_read(&file), None, "another writing than UTF-8");
        std::fs::write(&file, b"m\0j\0o\0l\0k\0").unwrap();
        assert_eq!(todo_read(&file), None, "UTF-16 without a mark");
        assert_eq!(todo_read(&std::env::temp_dir()), None, "a folder");
        std::fs::remove_file(&file).unwrap();
    }

    #[test]
    fn the_time_since_the_start_is_told_in_two_units() {
        for (seconds, told) in [(0, "0 min"), (59, "0 min"), (60, "1 min"), (3600, "1 h 0 min"), (86_399, "23 h 59 min"), (86_400, "1 d 0 h"), (273_600, "3 d 4 h")] {
            assert_eq!(since(seconds), told);
        }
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
