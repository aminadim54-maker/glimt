//! Glimt's own Alt+Tab: large live pictures of the open windows. Windows draws them (DWM), so no pixels are read,
//! and no title or picture is kept after the panel has closed. A broken Alt+Tab would leave the user stuck, so
//! whenever something is in doubt the keys go on to Windows, and the panel is cancelled rather than finished.

use std::cell::Cell;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HWND, LPARAM, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Direct2D::ID2D1Bitmap;
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint};
use windows::Win32::System::SystemInformation::GetTickCount;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

use crate::draw::*;
use crate::lang::t;
use crate::view::{self, Action, App, Hits, Kind};
use crate::{After, Glimt, media, shell};

// ---------- the hook ----------

/// The switch of the user, a game in front, and the panel being open. Read by the hook, which may never wait.
pub static ON: AtomicBool = AtomicBool::new(false);
pub static FULL: AtomicBool = AtomicBool::new(false);
static OPEN: AtomicBool = AtomicBool::new(false);
/// Glimt's main window, and when the oldest key that it has not answered was posted (0 for none).
pub static TO: AtomicIsize = AtomicIsize::new(0);
static WAITING: AtomicU32 = AtomicU32::new(0);
/// Posted to it with the step in WPARAM and the time in LPARAM.
pub const KEY: u32 = WM_APP + 26;
/// Longer without an answer, and Windows gets the keys.
const PATIENCE: u32 = 300;
/// When the hook last let an Alt+Tab go to Windows because Glimt had not answered (0 for never).
pub static LET_GO: AtomicU32 = AtomicU32::new(0);
/// A step this old is dropped whatever has happened since.
const STALE: u32 = 1500;
/// After this long without a key the gate no longer trusts that Alt has been held all along.
const HOLD: u32 = 10_000;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Step {
    Next,
    Back,
    Left,
    Up,
    Right,
    Down,
    Cancel,
    /// No key: asks a Glimt that has been slow whether it is back.
    Ping,
}

const STEPS: [Step; 8] = [Step::Next, Step::Back, Step::Left, Step::Up, Step::Right, Step::Down, Step::Cancel, Step::Ping];

/// What matters when a key goes down.
#[derive(Clone, Copy, Default, Debug)]
pub struct Ctx {
    pub on: bool,
    pub full_screen: bool,
    pub open: bool,
    pub answering: bool,
    pub alt: bool,
    pub ctrl: bool,
    pub win: bool,
    pub shift: bool,
    /// The time of the key, in ticks.
    pub now: u32,
}

/// Which of the keys that are down were taken from Windows, and which it has seen. A bit for each key.
#[derive(Clone, Copy, Default, Debug)]
pub struct Gate {
    taken: u8,
    passed: u8,
    /// Windows has had a Tab in this hold of Alt, and keeps the rest: two switchers would be open otherwise.
    windows_has: bool,
    /// When the latest key was seen.
    at: u32,
}

fn is_alt(key: u32) -> bool {
    [VK_MENU, VK_LMENU, VK_RMENU].iter().any(|k| k.0 as u32 == key)
}

fn key_bit(key: u32) -> Option<u8> {
    [VK_TAB, VK_LEFT, VK_UP, VK_RIGHT, VK_DOWN, VK_ESCAPE].iter().position(|k| k.0 as u32 == key).map(|i| 1 << i)
}

impl Gate {
    /// True if the key stays in Glimt. A release does what its press did, so no program is left with half a key.
    /// `post` hands the step over, and the key goes on to Windows if that fails.
    pub fn decide(&mut self, key: u32, down: bool, ctx: Ctx, post: impl FnOnce(Step) -> bool) -> bool {
        if ctx.now.wrapping_sub(std::mem::replace(&mut self.at, ctx.now)) > HOLD {
            self.windows_has = false; // the release of Alt may have been missed
        }
        if is_alt(key) && !down {
            self.windows_has = false;
        }
        let Some(bit) = key_bit(key) else { return false };
        if !down {
            let take = self.taken & bit != 0 && self.passed & bit == 0;
            (self.taken, self.passed) = (self.taken & !bit, self.passed & !bit);
            return take;
        }
        let tab = key == VK_TAB.0 as u32;
        if tab && !ctx.alt {
            self.windows_has = false;
        }
        // A key that Windows has seen go down stays its own until it is let go.
        let step = if self.passed & bit == 0 && !self.windows_has && ctx.on && !ctx.full_screen && ctx.answering && ctx.alt && !ctx.ctrl && !ctx.win {
            match VIRTUAL_KEY(key as u16) {
                VK_TAB => Some(if ctx.shift { Step::Back } else { Step::Next }),
                _ if !ctx.open => None,
                VK_LEFT => Some(Step::Left),
                VK_UP => Some(Step::Up),
                VK_RIGHT => Some(Step::Right),
                VK_DOWN => Some(Step::Down),
                _ => Some(Step::Cancel),
            }
        } else {
            None
        };
        let take = step.is_some_and(post);
        if take {
            self.taken |= bit;
        } else {
            self.passed |= bit;
            self.windows_has |= tab && ctx.alt;
        }
        take
    }
}

fn answering(waiting: u32, now: u32) -> bool {
    waiting == 0 || now.wrapping_sub(waiting) <= PATIENCE
}

fn post(step: Step) -> bool {
    let window = TO.load(Ordering::Relaxed);
    if window == 0 {
        return false;
    }
    let now = unsafe { GetTickCount() }.max(1);
    let first = WAITING.compare_exchange(0, now, Ordering::Relaxed, Ordering::Relaxed).is_ok();
    let sent = unsafe { PostMessageW(Some(HWND(window as _)), KEY, WPARAM(step as usize), LPARAM(now as isize)) }.is_ok();
    if !sent && first {
        WAITING.store(0, Ordering::Relaxed);
    }
    sent
}

/// Whether a step posted at `posted` is of no use any more: far too old, or Windows got an Alt+Tab after it.
fn outdated(posted: u32, let_go: u32, now: u32) -> bool {
    let age = now.wrapping_sub(posted);
    age > STALE || let_go != 0 && let_go.wrapping_sub(posted) <= age
}

/// Called by the low-level hook for every real key. True if the key stops here. Returns at once: atomics and a post.
pub fn hook_key(key: u32, down: bool, alt: bool) -> bool {
    thread_local! {
        static GATE: Cell<Gate> = const { Cell::new(Gate { taken: 0, passed: 0, windows_has: false, at: 0 }) };
    }
    // The release of Alt is only looked at, never taken.
    if key_bit(key).is_none() && !(is_alt(key) && !down) {
        return false;
    }
    let held = |key: VIRTUAL_KEY| unsafe { GetAsyncKeyState(key.0 as i32) } < 0;
    let now = unsafe { GetTickCount() }.max(1);
    let answering = answering(WAITING.load(Ordering::Relaxed), now);
    let ctx = Ctx {
        on: ON.load(Ordering::Relaxed),
        full_screen: FULL.load(Ordering::Relaxed),
        open: OPEN.load(Ordering::Relaxed),
        answering,
        alt,
        ctrl: held(VK_CONTROL),
        win: held(VK_LWIN) || held(VK_RWIN),
        shift: held(VK_SHIFT),
        now,
    };
    if !answering && down && alt {
        post(Step::Ping);
    }
    let mut gate = GATE.get();
    let take = gate.decide(key, down, ctx, post);
    GATE.set(gate);
    if !answering && !take && down && alt && key == VK_TAB.0 as u32 {
        LET_GO.store(now, Ordering::Relaxed);
    }
    if take && down && key == VK_TAB.0 as u32 {
        // Alt let go with nothing seen in between opens the menu of many programs, and with Shift changes the keyboard language.
        let press = |flags| INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: shell::START, dwFlags: flags, ..Default::default() } } };
        unsafe { SendInput(&[press(Default::default()), press(KEYEVENTF_KEYUP)], size_of::<INPUT>() as i32) };
    }
    take
}

/// Glimt has handled a key.
pub fn answered() {
    WAITING.store(0, Ordering::Relaxed);
}

// ---------- the grid ----------

/// The widest and the narrowest a picture gets, in units. Their height follows.
const WIDEST: f32 = 360.0;
const NARROWEST: f32 = 180.0;
const HIGH: f32 = 0.625;
/// Between the cells, around the picture in a cell, its title above it, and around them all.
const GAP: f32 = 12.0;
const PAD: f32 = 7.0;
const TITLE: f32 = 32.0;
const EDGE: f32 = 18.0;
/// Kept free between the panel and the edge of the screen.
const AIR: f32 = 32.0;

#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Grid {
    pub count: usize,
    pub cols: usize,
    pub rows: usize,
    /// Rows that show at once. The others are scrolled to.
    pub shown: usize,
    pub picture: (f32, f32),
}

/// The largest pictures that show every window on a screen of this many units, and rows to scroll if there are too many.
pub fn layout(count: usize, screen: (f32, f32)) -> Grid {
    let (wide, high) = (screen.0 - 2.0 * (EDGE + AIR), screen.1 - 2.0 * (EDGE + AIR));
    let fit = |room: f32, cell: f32| ((room + GAP) / (cell + GAP)).floor().max(0.0) as usize;
    let of = |picture: f32| {
        let size = (picture, (picture * HIGH).round());
        let (across, down) = (fit(wide, size.0 + 2.0 * PAD), fit(high, size.1 + TITLE + PAD));
        let rows = count.div_ceil(across.max(1)).max(1);
        // As even as the rows can be: five are three and two, not four and one.
        (Grid { count, cols: count.div_ceil(rows).max(1), rows, shown: rows.min(down.max(1)), picture: size }, across > 0 && rows <= down)
    };
    let mut picture = WIDEST;
    while picture > NARROWEST {
        let (grid, all) = of(picture);
        if all {
            return grid;
        }
        picture -= 12.0;
    }
    // Too many for the screen. Never wider or higher than one cell has room for.
    let (grid, _) = of(NARROWEST.min(wide - 2.0 * PAD).min((high - TITLE - PAD) / HIGH).max(40.0).floor());
    let across = fit(wide, grid.picture.0 + 2.0 * PAD).max(1);
    let rows = count.div_ceil(across).max(1);
    Grid { cols: across.min(count.max(1)), rows, shown: rows.min(grid.shown), ..grid }
}

impl Grid {
    fn cell(&self) -> (f32, f32) {
        (self.picture.0 + 2.0 * PAD, self.picture.1 + TITLE + PAD)
    }

    /// The panel, without its shadow.
    pub fn size(&self) -> (f32, f32) {
        let (w, h) = self.cell();
        let along = |n: usize, side: f32| n.max(1) as f32 * (side + GAP) - GAP + 2.0 * EDGE;
        (along(self.cols, w), along(self.shown, h))
    }

    /// How far to the right the cell starts. A row that is not full lies in the middle.
    fn left(&self, i: usize) -> f32 {
        let (cols, step) = (self.cols.max(1), self.cell().0 + GAP);
        let row = i / cols;
        let here = self.count.saturating_sub(row * cols).min(cols);
        EDGE + (cols - here) as f32 * step / 2.0 + (i % cols) as f32 * step
    }

    /// Where window `i` is, counted from the corner of the panel, when `first` is the row at the top. None out of sight.
    pub fn place(&self, i: usize, first: usize) -> Option<Rect> {
        let row = i / self.cols.max(1);
        let (w, h) = self.cell();
        (i < self.count && row >= first && row < first + self.shown).then(|| rect(self.left(i), EDGE + (row - first) as f32 * (h + GAP), w, h))
    }

    /// Where the picture is in that place.
    pub fn picture_in(&self, cell: Rect) -> Rect {
        rect(cell.left + PAD, cell.top + TITLE, self.picture.0, self.picture.1)
    }

    pub fn step(&self, chosen: usize, step: Step) -> usize {
        let (n, cols) = (self.count, self.cols.max(1));
        if n == 0 {
            return 0;
        }
        match step {
            Step::Next | Step::Right => (chosen + 1) % n,
            Step::Back | Step::Left => (chosen + n - 1) % n,
            Step::Up | Step::Down => {
                let rows = n.div_ceil(cols);
                let row = (chosen / cols + if step == Step::Up { rows - 1 } else { 1 }) % rows;
                let from = self.left(chosen);
                (row * cols..n.min((row + 1) * cols)).min_by(|a, b| (self.left(*a) - from).abs().total_cmp(&(self.left(*b) - from).abs())).unwrap_or(chosen)
            }
            Step::Cancel | Step::Ping => chosen,
        }
    }

    /// The row to have at the top so that `chosen` shows, moving as little as can be.
    pub fn reveal(&self, first: usize, chosen: usize) -> usize {
        let row = chosen / self.cols.max(1);
        first.min(row).max((row + 1).saturating_sub(self.shown)).min(self.rows.saturating_sub(self.shown))
    }
}

// ---------- the painting ----------

pub struct Card {
    pub title: String,
    pub icon: Option<ID2D1Bitmap>,
}

/// What the panel shows.
#[derive(Default)]
pub struct Shown {
    pub cards: Vec<Card>,
    pub grid: Grid,
    pub chosen: usize,
    pub first: usize,
}

impl App {
    pub(crate) fn switch_panel(&self, g: &Gfx) -> Hits {
        self.card(g, Kind::Switch);
        let (shown, grid) = (&self.switch, self.switch.grid);
        let mut hits = vec![];
        let round = self.round().min(10.0); // square in Windows 95
        for (i, card) in shown.cards.iter().enumerate() {
            let Some(cell) = grid.place(i, shown.first) else { continue };
            let cell = rect(cell.left + view::SIDE, cell.top + view::TOP, cell.right - cell.left, cell.bottom - cell.top);
            let chosen = i == shown.chosen;
            g.fill(cell, round, if chosen { tone(g.light, 0.22) } else { white(0.05) });
            if chosen {
                g.outline(rect(cell.left + 1.0, cell.top + 1.0, cell.right - cell.left - 2.0, cell.bottom - cell.top - 2.0), (round - 1.0).max(0.0), tone(g.light, 1.0), 2.0);
            }
            let place = grid.picture_in(cell);
            let title = rect(cell.left + PAD + 2.0, cell.top + 3.0, cell.right - cell.left - 2.0 * PAD - 2.0, TITLE - 6.0);
            let text_from = if let Some(icon) = &card.icon {
                g.picture(icon, rect(title.left, cell.top + (TITLE - 18.0) / 2.0, 18.0, 18.0), 0.0, 1.0);
                title.left + 26.0
            } else {
                title.left
            };
            g.text(&card.title, rect(text_from, title.top, title.right - text_from - if chosen { 28.0 } else { 0.0 }, TITLE - 6.0), 12.5, if chosen { 600 } else { 500 }, Align::Left, white(0.95));
            // Under the live picture, and all there is of a window that has none.
            g.fill(place, round * 0.7, white(0.07));
            if let Some(icon) = &card.icon {
                let side = 48.0f32.min(place.bottom - place.top);
                g.picture(icon, rect((place.left + place.right - side) / 2.0, (place.top + place.bottom - side) / 2.0, side, side), 0.0, 0.9);
            }
            if chosen {
                self.button(g, Kind::Switch, &mut hits, rect(cell.right - 30.0, cell.top + 4.0, 24.0, 24.0), "\u{E711}", false, Some(Action::SwitchClose(i)));
            }
            hits.push((cell, Action::Switch(i)));
        }
        if grid.rows > grid.shown {
            let (wide, high) = self.size(Kind::Switch);
            let track = rect(wide - view::SIDE - 11.0, view::TOP + EDGE, 4.0, high - view::TOP - view::SIDE - 2.0 * EDGE);
            let part = (track.bottom - track.top) / grid.rows as f32;
            g.fill(track, 2.0, white(0.1));
            g.fill(rect(track.left, track.top + part * shown.first as f32, 4.0, part * grid.shown as f32), 2.0, white(0.5));
        }
        hits
    }
}

// ---------- while it is open ----------

/// A quick Alt+Tab switches without showing anything.
const AFTER: Duration = Duration::from_millis(80);
/// Without a key or a move of the pointer it closes, whatever happens.
const IDLE: Duration = Duration::from_secs(60);

pub struct Session {
    pub windows: Vec<(HWND, String)>,
    pub chosen: usize,
    /// The window that had the keyboard when it began. It keeps it, since the panel never takes it.
    front: HWND,
    pub since: Instant,
    pub used: Instant,
    /// The screen that it opens on, where the pointer was, and whether the pointer has moved since.
    area: RECT,
    pointer: POINT,
    moved: bool,
    pub shown: bool,
    pictures: Option<shell::Pictures>,
}

/// Whether Alt is down. In a test the test decides.
fn alt_held() -> bool {
    #[cfg(test)]
    return crate::tests::ALT.get();
    #[cfg(not(test))]
    return unsafe { GetAsyncKeyState(VK_MENU.0 as i32) } < 0;
}

fn open_windows() -> Vec<(HWND, String)> {
    #[cfg(test)]
    return crate::tests::LISTED.with_borrow(|windows| windows.iter().map(|w| (*w, String::new())).collect());
    #[cfg(not(test))]
    return shell::app_windows();
}

/// A test has made-up windows.
fn alive(window: HWND) -> bool {
    cfg!(test) || unsafe { IsWindow(Some(window)).as_bool() && IsWindowVisible(window).as_bool() }
}

fn owner(window: HWND) -> HWND {
    let root = unsafe { GetAncestor(window, GA_ROOTOWNER) };
    if root.is_invalid() { window } else { root }
}

/// The one in front first, and those that stay on top last: they lie above the others without having been used.
/// What is left is in the order in which it was used, as far as Windows tells.
fn in_order(mut windows: Vec<(HWND, String)>, front: HWND) -> (Vec<(HWND, String)>, bool) {
    windows.sort_by_key(|w| (w.0 != front, unsafe { GetWindowLongW(w.0, GWL_EXSTYLE) } as u32 & WS_EX_TOPMOST.0 != 0));
    let listed = windows.first().is_some_and(|w| w.0 == front);
    (windows, listed)
}

/// The work area of the screen where the pointer is.
fn screen_at(at: POINT) -> RECT {
    let mut monitor = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    if !cfg!(test) && unsafe { GetMonitorInfoW(MonitorFromPoint(at, MONITOR_DEFAULTTONEAREST), &mut monitor) }.as_bool() {
        monitor.rcWork
    } else {
        RECT { left: 0, top: 0, right: 1920, bottom: 1040 }
    }
}

impl Glimt {
    /// A step from the hook, posted at `tick`.
    pub(crate) fn switch_key(&mut self, step: usize, tick: u32) -> After {
        let Some(step) = STEPS.get(step).copied() else { return After::Nothing };
        // A slow moment alone loses no press: only one that Windows has overtaken, or a very old one.
        if step == Step::Ping || !self.app.state.alt_tab || outdated(tick, LET_GO.load(Ordering::Relaxed), unsafe { GetTickCount() }) {
            return After::Nothing;
        }
        if self.switching.is_none() {
            if matches!(step, Step::Next | Step::Back) {
                self.switch_begin(step);
            }
        } else if step == Step::Cancel {
            self.switch_end();
        } else if let Some(s) = &mut self.switching {
            s.used = Instant::now();
            // Before the panel is laid out there are no rows, so every step is one along.
            let grid = if s.shown { self.app.switch.grid } else { Grid { count: s.windows.len(), cols: s.windows.len(), ..Default::default() } };
            let to = grid.step(s.chosen, step);
            self.switch_choose(to);
        }
        After::Nothing
    }

    fn switch_begin(&mut self, step: Step) {
        let front = crate::front_window();
        let (windows, listed) = in_order(open_windows(), owner(front));
        let count = windows.len();
        if count == 0 {
            return;
        }
        // The one before: the second, or the first if what is in front is not among them.
        let chosen = match step {
            Step::Back => count - 1,
            _ => usize::from(listed) % count,
        };
        self.end_glance();
        Kind::ALL.into_iter().filter(|k| k.is_popup()).for_each(|kind| self.close(kind));
        let pointer = crate::pointer_now();
        self.switching = Some(Session { windows, chosen, front, since: Instant::now(), used: Instant::now(), area: screen_at(pointer), pointer, moved: false, shown: false, pictures: None });
        OPEN.store(true, Ordering::Relaxed);
        _ = unsafe { SetTimer(Some(self.surfaces[0].window), crate::SWITCH, 15, None) };
    }

    /// Every few milliseconds while it is open. Only Alt seen let go finishes; all that is odd cancels.
    pub(crate) fn switch_tick(&mut self) -> After {
        let front = crate::front_window();
        let ours = self.kind_of(front).is_some();
        let Some(s) = &mut self.switching else {
            _ = unsafe { KillTimer(Some(self.surfaces[0].window), crate::SWITCH) };
            return After::Nothing;
        };
        let alt = alt_held();
        // For a moment nothing, or Windows itself, has the keyboard: also on the lock screen and when Windows asks for an administrator.
        if front.is_invalid() || !cfg!(test) && shell::is_passing(front) {
            if !alt {
                self.switch_end();
            }
            return After::Nothing;
        }
        if front != s.front && !ours && owner(front) != s.front {
            // Another window has come, for some other reason than the one before being closed.
            let before = s.front;
            s.front = front;
            if alive(before) && !self.surfaces.iter().any(|x| x.window == before) {
                self.switch_end();
                return After::Nothing;
            }
        }
        let Some(s) = &self.switching else { return After::Nothing };
        if self.full_screen || s.used.elapsed() >= IDLE {
            self.switch_end();
        } else if !alt {
            return self.switch_pick();
        } else if !s.shown {
            if s.since.elapsed() >= AFTER {
                self.switch_layout();
            }
        } else if let Some(i) = s.windows.iter().position(|w| !alive(w.0)) {
            self.switch_remove(i);
        }
        After::Nothing
    }

    /// Closes the panel and brings the chosen window forward.
    pub(crate) fn switch_pick(&mut self) -> After {
        let window = self.switching.as_ref().and_then(|s| s.windows.get(s.chosen)).map(|w| w.0);
        self.switch_end();
        window.filter(|w| alive(*w)).map_or(After::Nothing, After::Switch)
    }

    /// Forgets the session. The panel is closed by `switch_end` or by whoever closed it.
    pub(crate) fn switch_forget(&mut self) {
        if self.switching.take().is_some() {
            OPEN.store(false, Ordering::Relaxed);
            _ = unsafe { KillTimer(Some(self.surfaces[0].window), crate::SWITCH) };
        }
    }

    /// Cancels, if it is open.
    pub(crate) fn switch_end(&mut self) {
        let shown = self.switching.as_ref().is_some_and(|s| s.shown);
        self.switch_forget();
        if shown {
            self.close(Kind::Switch);
            self.update_shown();
            self.start_moving();
            self.draw();
        }
    }

    /// Shows the panel, or lays it out again after a window has gone.
    fn switch_layout(&mut self) {
        let zoom = self.zoom(Kind::Switch);
        let Some(s) = &mut self.switching else { return };
        let (area, chosen) = (s.area, s.chosen);
        s.shown = true;
        s.pictures = None;
        let windows = s.windows.clone();
        let grid = layout(windows.len(), ((area.right - area.left) as f32 / zoom, (area.bottom - area.top) as f32 / zoom));
        let mut icons = std::collections::HashMap::new();
        let cards = windows.iter().map(|(window, program)| {
            let icon = self.app.items.iter().find(|item| item.windows.contains(window)).and_then(|item| item.big.clone())
                .or_else(|| icons.entry(program.as_str()).or_insert_with(|| if program.is_empty() { None } else { self.app.icon(&self.g, program, (48.0 * zoom).round()) }).clone());
            Card { title: media::title_of(*window), icon }
        }).collect();
        let first = grid.reveal(self.app.switch.first, chosen);
        self.app.switch = Shown { cards, grid, chosen, first };
        let (w, h) = self.pixels(Kind::Switch);
        let surface = self.surface(Kind::Switch);
        let middle = |from: i32, to: i32, size: i32| from + (to - from - size) / 2;
        (surface.at, surface.visible, surface.from, surface.snapshot, surface.stale) = ((middle(area.left, area.right, w), middle(area.top, area.bottom, h)), true, None, None, true);
        let window = surface.window;
        if !cfg!(test) {
            // Above the dock and the island, which are on top as well.
            _ = unsafe { SetWindowPos(window, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE) };
        }
        self.update_shown();
        self.draw();
        self.switch_pictures();
        self.start_moving();
    }

    /// The live pictures of the windows that are in sight, over their places.
    fn switch_pictures(&mut self) {
        let (zoom, at) = (self.zoom(Kind::Switch), self.surface(Kind::Switch).at);
        let Some(s) = &mut self.switching else { return };
        s.pictures = None; // the old ones go first
        if cfg!(test) {
            return;
        }
        let shown = &self.app.switch;
        let places: Vec<(HWND, RECT)> = s.windows.iter().enumerate().filter_map(|(i, w)| {
            let r = shown.grid.picture_in(shown.grid.place(i, shown.first)?);
            let to = |from: i32, units: f32| from + (units * zoom) as i32;
            Some((w.0, RECT { left: to(at.0, r.left + view::SIDE), top: to(at.1, r.top + view::TOP), right: to(at.0, r.right + view::SIDE), bottom: to(at.1, r.bottom + view::TOP) }))
        }).collect();
        s.pictures = shell::Pictures::new(&places, self.app.rounded()).ok();
        self.fade_pictures();
    }

    /// The pictures come when their frames are almost in place.
    pub(crate) fn switch_fade(&mut self) {
        let t = self.surface(Kind::Switch).progress.at;
        if let Some(pictures) = self.switching.as_ref().and_then(|s| s.pictures.as_ref()) {
            pictures.show((t - 0.6) / 0.4);
        }
    }

    pub(crate) fn switch_choose(&mut self, chosen: usize) {
        let Some(s) = &mut self.switching else { return };
        if chosen >= s.windows.len() || chosen == s.chosen {
            return;
        }
        s.chosen = chosen;
        if !s.shown {
            return;
        }
        self.app.switch.chosen = chosen;
        let first = self.app.switch.grid.reveal(self.app.switch.first, chosen);
        let scrolled = std::mem::replace(&mut self.app.switch.first, first) != first;
        self.stale(Kind::Switch);
        self.draw();
        if scrolled {
            self.switch_pictures();
        }
    }

    pub(crate) fn switch_close(&mut self, i: usize) {
        let Some(window) = self.switching.as_ref().and_then(|s| s.windows.get(i)).map(|w| w.0) else { return };
        if !cfg!(test) {
            shell::close(window); // it goes from the panel when it is gone, since its program may ask first
        }
    }

    /// A window in the panel has gone.
    pub(crate) fn switch_remove(&mut self, i: usize) {
        let Some(s) = &mut self.switching else { return };
        if i >= s.windows.len() {
            return;
        }
        s.windows.remove(i);
        s.chosen = (s.chosen - usize::from(i < s.chosen)).min(s.windows.len().saturating_sub(1));
        if s.windows.is_empty() {
            self.switch_end();
        } else if s.shown {
            self.switch_layout();
        }
    }

    /// Pointing marks, but only once the pointer moves: a panel that opens under it must not change the choice.
    pub(crate) fn switch_pointed(&mut self, (x, y): (i32, i32)) {
        let now = crate::pointer_now();
        let Some(s) = &mut self.switching else { return };
        if !s.moved && now.x == s.pointer.x && now.y == s.pointer.y {
            return;
        }
        (s.moved, s.used) = (true, Instant::now());
        let zoom = self.zoom(Kind::Switch);
        let (x, y) = (x as f32 / zoom, y as f32 / zoom);
        self.point_at(Some((Kind::Switch, x, y)));
        if let Some((_, Action::Switch(i) | Action::SwitchClose(i))) = self.hit(Kind::Switch, x, y) {
            self.switch_choose(i);
        }
    }

    /// The middle button closes the window under the pointer.
    pub(crate) fn switch_middle(&mut self, (x, y): (i32, i32)) {
        let zoom = self.zoom(Kind::Switch);
        if let Some((_, Action::Switch(i) | Action::SwitchClose(i))) = self.hit(Kind::Switch, x as f32 / zoom, y as f32 / zoom) {
            self.switch_close(i);
        }
    }
}

/// What the island says when the switch is turned with a command.
pub fn state_line(on: bool) -> &'static str {
    if on { t("Glimts Alt+Tab är på") } else { t("Glimts Alt+Tab är av") }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_picture_is_inside() {
        for screen in [(1920.0, 1040.0), (1280.0, 680.0), (3440.0, 1400.0), (1080.0, 1880.0), (640.0, 440.0), (320.0, 200.0)] {
            let mut last = WIDEST;
            for count in 1..=60 {
                let grid = layout(count, screen);
                let (w, h) = grid.size();
                assert!(w <= screen.0 && h <= screen.1, "{count} on {screen:?}: {grid:?} is {w}x{h}");
                assert!(grid.picture.0 <= last, "pictures only get smaller: {count} on {screen:?}");
                assert!(grid.cols * grid.rows >= count && grid.shown >= 1 && grid.shown <= grid.rows);
                last = grid.picture.0;
                let mut first = 0;
                let mut before: Option<Rect> = None;
                for i in 0..count {
                    first = grid.reveal(first, i);
                    let r = grid.place(i, first).expect("revealed");
                    assert!(r.left >= 0.0 && r.top >= 0.0 && r.right <= w + 0.1 && r.bottom <= h + 0.1, "{i} of {count} on {screen:?}");
                    // In reading order, and never on top of each other.
                    if let Some(b) = before.filter(|_| i % grid.cols != 0) {
                        assert!(r.left >= b.right, "{i} of {count}");
                    }
                    before = Some(r);
                }
            }
        }
        let grid = layout(2, (1920.0, 1040.0));
        assert!(grid.cols == 2 && grid.picture.0 == WIDEST, "{grid:?}");
        assert_eq!((layout(5, (1600.0, 1040.0)).cols, layout(5, (1600.0, 1040.0)).rows), (3, 2));
        let many = layout(60, (1280.0, 680.0));
        assert!(many.picture.0 == NARROWEST && many.rows > many.shown, "{many:?}");
    }

    #[test]
    fn steps_wrap_and_keep_the_column() {
        let grid = Grid { count: 7, cols: 4, rows: 2, shown: 2, picture: (200.0, 125.0) };
        let go = |from, step| grid.step(from, step);
        assert_eq!((go(6, Step::Next), go(0, Step::Back), go(3, Step::Right), go(4, Step::Left)), (0, 6, 4, 3));
        // The second row of three lies between the columns of the first.
        assert_eq!((go(0, Step::Down), go(3, Step::Down), go(4, Step::Up), go(6, Step::Up)), (4, 6, 0, 2));
        assert_eq!((go(1, Step::Up), go(5, Step::Down)), (go(1, Step::Down), go(5, Step::Up)), "up from the top is the bottom");
        let one = Grid { count: 3, cols: 3, rows: 1, shown: 1, ..grid };
        assert_eq!((one.step(1, Step::Up), one.step(1, Step::Down)), (1, 1));
        assert_eq!(Grid::default().step(0, Step::Next), 0);
        let long = Grid { count: 40, cols: 4, rows: 10, shown: 3, ..grid };
        assert_eq!((long.reveal(0, 0), long.reveal(0, 39), long.reveal(7, 0), long.reveal(2, 9), long.reveal(9, 39)), (0, 7, 0, 2, 7));
    }

    const ALL: Ctx = Ctx { on: true, full_screen: false, open: true, answering: true, alt: true, ctrl: false, win: false, shift: false, now: 0 };

    #[test]
    fn only_alt_tab_is_taken() {
        let tab = VK_TAB.0 as u32;
        let takes = |key: u32, ctx: Ctx| Gate::default().decide(key, true, ctx, |_| true);
        assert!(takes(tab, ALL) && takes(VK_ESCAPE.0 as u32, ALL) && takes(VK_LEFT.0 as u32, ALL));
        // Closed: only Tab. Never Alt itself, whatever is going on.
        let closed = Ctx { open: false, ..ALL };
        assert!(takes(tab, closed) && !takes(VK_ESCAPE.0 as u32, closed) && !takes(VK_UP.0 as u32, closed));
        for key in [VK_MENU, VK_LMENU, VK_RMENU, VK_SHIFT, VK_F4, VK_SPACE] {
            assert!(!takes(key.0 as u32, ALL), "{key:?}");
        }
        // Off, a game, no answer, no Alt, AltGr (which is Ctrl and Alt) and the Windows key: all to Windows.
        for ctx in [Ctx { on: false, ..ALL }, Ctx { full_screen: true, ..ALL }, Ctx { answering: false, ..ALL }, Ctx { alt: false, ..ALL }, Ctx { ctrl: true, ..ALL }, Ctx { win: true, ..ALL }] {
            for key in [tab, VK_ESCAPE.0 as u32, VK_DOWN.0 as u32] {
                assert!(!takes(key, ctx), "{ctx:?}");
            }
        }
        let mut step = None;
        Gate::default().decide(tab, true, Ctx { shift: true, ..ALL }, |s| {
            step = Some(s);
            true
        });
        assert_eq!(step, Some(Step::Back));
        assert!(!Gate::default().decide(tab, true, ALL, |_| false), "not handed over, so Windows gets it");
        assert!(answering(0, 5000) && answering(4800, 5000) && !answering(4600, 5000) && answering(u32::MAX - 100, 100));
    }

    #[test]
    fn one_switcher_for_each_hold_of_alt() {
        let (tab, alt) = (VK_TAB.0 as u32, VK_LMENU.0 as u32);
        let slow = Ctx { answering: false, ..ALL };
        let press = |gate: &mut Gate, key: u32, ctx: Ctx| {
            let taken = gate.decide(key, true, ctx, |_| true);
            gate.decide(key, false, ctx, |_| true);
            taken
        };
        let mut gate = Gate::default();
        assert!(press(&mut gate, tab, ALL));
        assert!(!press(&mut gate, tab, slow), "Glimt stops answering: Windows takes over");
        assert!(!press(&mut gate, tab, ALL) && !press(&mut gate, VK_LEFT.0 as u32, ALL), "and keeps the rest of the hold");
        assert!(!gate.decide(alt, false, ALL, |_| true), "Alt is never taken");
        assert!(press(&mut gate, tab, ALL), "a new hold");
        // The release of Alt missed: a Tab without Alt, or a long silence, forgets.
        assert!(!press(&mut gate, tab, slow) && !press(&mut gate, tab, Ctx { alt: false, ..ALL }) && press(&mut gate, tab, ALL));
        assert!(!press(&mut gate, tab, slow) && !press(&mut gate, tab, Ctx { now: HOLD, ..ALL }));
        assert!(press(&mut gate, tab, Ctx { now: 2 * HOLD + 1, ..ALL }));
    }

    #[test]
    fn only_an_overtaken_or_very_old_step_is_dropped() {
        assert!(!outdated(1000, 0, 1900) && !outdated(1000, 900, 1900), "slow, but nothing went to Windows since");
        assert!(outdated(1000, 1400, 1900) && outdated(1000, 0, 2501));
        assert!(!outdated(u32::MAX - 100, 0, 500) && outdated(u32::MAX - 100, 50, 500));
    }

    #[test]
    fn no_program_gets_half_a_key() {
        let keys = [VK_TAB, VK_LEFT, VK_UP, VK_RIGHT, VK_DOWN, VK_ESCAPE, VK_MENU, VK_LMENU].map(|k| k.0 as u32);
        let mut seed = 12345u32;
        let mut dice = move |n: u32| {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            seed % n
        };
        for _ in 0..2000 {
            let mut gate = Gate::default();
            // What the programs under Glimt believe is held down.
            let mut theirs = [false; 8];
            let mut mine = [false; 8];
            // Windows has had a Tab in this hold of Alt.
            let mut its = false;
            for _ in 0..60 {
                let k = dice(8) as usize;
                // A key can only be let go when it is down.
                let down = !mine[k] || dice(2) == 0;
                mine[k] = down;
                let mut chance = |one_in: u32| dice(one_in) == 0;
                let ctx = Ctx { on: !chance(6), full_screen: chance(6), open: chance(2), answering: !chance(6), alt: !chance(3), ctrl: chance(6), win: chance(8), shift: chance(3), now: 0 };
                let posts = !chance(5);
                let taken = gate.decide(keys[k], down, ctx, |_| posts);
                assert!(k < 6 || !taken, "Alt was taken");
                if down && taken {
                    assert!(ctx.on && !ctx.full_screen && ctx.answering && ctx.alt && posts);
                }
                if !taken {
                    assert!(down || theirs[k], "a release without its press");
                    theirs[k] = down;
                }
                if (k >= 6 && !down) || (k == 0 && down && !ctx.alt) {
                    its = false;
                }
                assert!(!(its && down && taken), "two switchers in one hold of Alt");
                its |= k == 0 && down && ctx.alt && !taken;
                if !down {
                    assert!(!theirs[k], "a press without its release, key {k}");
                }
            }
        }
    }

    /// Pictures of the panel in glass, Windows 95 and a light style, with made-up windows.
    #[test]
    fn the_panel_is_drawn() {
        use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
        _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let mut g = Gfx::new().unwrap();
        g.screen = (1600.0, 900.0);
        g.load_wallpaper(&crate::sys::wallpaper_path());
        g.set_hour(16.7);
        const NAMES: [&str; 8] = ["Anteckningar – Handla till helgen.txt", "Utforskaren", "Webbläsare – Recept på kanelbullar och ett namn som är alldeles för långt för sin ruta", "Kalkylblad – Budget", "Rymdresan", "Kommandotolken", "Ritprogram – skiss.png", "Musikspelare"];
        let programs = ["notepad.exe", "explorer.exe", "regedit.exe", r"System32\mmc.exe", r"System32\charmap.exe", r"System32\cmd.exe", r"System32\mstsc.exe", r"System32\control.exe"];
        let mut app = App::new(crate::logic::State::new(), crate::sys::now());
        let icons: Vec<Option<ID2D1Bitmap>> = programs.iter().map(|p| app.icon(&g, &format!(r"C:\Windows\{p}"), 48.0)).collect();
        for (style, look) in [("glas", 0), ("95", crate::look::named("Windows 95").unwrap()), ("ljus", crate::look::named("Soft").unwrap())] {
            app.state.look = look;
            for (count, chosen) in [(2, 1), (7, 1), (24, 13)] {
                let grid = layout(count, (1600.0, 860.0));
                let cards = (0..count).map(|i| Card { title: NAMES[i % 8].into(), icon: icons[i % 8].clone() }).collect();
                app.switch = Shown { cards, grid, chosen, first: grid.reveal(0, chosen) };
                let (w, h) = app.size(Kind::Switch);
                g.origin = (800.0 - w / 2.0, 450.0 - h / 2.0);
                let mut hits = vec![];
                let file = format!("glimt-alttab-{style}-{count}.png");
                g.canvas(w as i32, h as i32, 1.0, |g| hits = app.paint(g, Kind::Switch), |_, pixels| save_png(&g.images, &file, w as u32, h as u32, pixels)).unwrap();
                assert!(hits.iter().all(|(r, _)| r.left >= 0.0 && r.top >= 0.0 && r.right <= w && r.bottom <= h), "everything fits in {file}");
                assert!(hits.iter().any(|h| h.1 == Action::Switch(chosen)) && hits.iter().filter(|h| matches!(h.1, Action::SwitchClose(_))).count() == 1, "{file}");
            }
        }
    }

    #[test]
    fn the_state_line_says_which() {
        assert!(state_line(true) != state_line(false) && state_line(true).contains("Alt+Tab"));
    }
}
