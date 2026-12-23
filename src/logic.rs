//! Pure logic: the light of the day, Ljusspåret and what is saved. No Windows calls here.

use crate::folders::Folder;
use crate::view::Kind;
use std::collections::{BTreeMap, BTreeSet};

pub type Rgb = [f32; 3];

// ---------- light ----------

const DAY: [(f32, Rgb); 9] = [
    (0.0, [0.62, 0.70, 1.0]),
    (5.0, [0.62, 0.70, 1.0]),
    (7.5, [1.0, 0.69, 0.62]),
    (10.0, [0.62, 0.91, 0.82]),
    (14.0, [0.62, 0.91, 0.82]),
    (17.0, [1.0, 0.78, 0.48]),
    (19.5, [1.0, 0.62, 0.48]),
    (22.0, [0.62, 0.70, 1.0]),
    (24.0, [0.62, 0.70, 1.0]),
];

pub fn light_color(hour: f32) -> Rgb {
    let next = DAY.iter().position(|d| d.0 > hour).unwrap_or(DAY.len() - 1).max(1);
    let (from, to) = (DAY[next - 1], DAY[next]);
    let t = ((hour - from.0) / (to.0 - from.0)).clamp(0.0, 1.0);
    std::array::from_fn(|i| from.1[i] + (to.1[i] - from.1[i]) * t)
}

/// Colours to choose instead of the light of the day.
pub const COLOURS: [Rgb; 6] = [[0.62, 0.91, 0.82], [0.55, 0.76, 1.0], [0.79, 0.68, 1.0], [1.0, 0.66, 0.80], [1.0, 0.78, 0.48], [0.93, 0.95, 1.0]];
/// More colours. In `State::colour` they come after `COLOURS`.
pub const MORE: [Rgb; 12] = [[1.0, 0.55, 0.55], [1.0, 0.70, 0.45], [1.0, 0.90, 0.45], [0.80, 0.95, 0.45], [0.55, 0.92, 0.55], [0.45, 0.90, 0.75], [0.45, 0.88, 0.95], [0.50, 0.70, 1.0], [0.62, 0.60, 1.0], [0.75, 0.55, 1.0], [0.95, 0.55, 0.95], [1.0, 0.55, 0.75]];

/// The colour of Glimt itself, for the styles that have none of their own.
pub const WHITE: Rgb = [0.94, 0.955, 0.985];
/// The place in `State::colour` of the light of the day, after all the others.
pub const DAYLIGHT: usize = COLOURS.len() + MORE.len() + 1;

/// The colour chosen in `State::colour`, or none to leave it to the style of the dock or the light of the day.
pub fn colour(i: usize) -> Option<Rgb> {
    COLOURS.iter().chain(&MORE).nth(i.checked_sub(1)?).copied()
}

/// How far a menu (left, top, right and bottom of what shows of it) has to move to come out from under the dock, towards the middle of the screen from the `edge` of the dock.
pub fn beside_dock(menu: [i32; 4], dock: [i32; 4], edge: usize) -> (i32, i32) {
    let under = menu[0] < dock[2] && dock[0] < menu[2] && menu[1] < dock[3] && dock[1] < menu[3];
    match edge {
        _ if !under => (0, 0),
        0 => (0, dock[1] - menu[3]),
        1 => (0, dock[3] - menu[1]),
        2 => (dock[2] - menu[0], 0),
        _ => (dock[0] - menu[2], 0),
    }
}

/// The mean of a picture and its most colourful light, from its BGRA pixels.
pub fn picture_colours(pixels: &[u8]) -> (Rgb, Rgb) {
    let (mut mean, mut accent, mut weight) = ([0.0f32; 3], [0.0f32; 3], 0.0f32);
    let count = (pixels.len() / 4).max(1) as f32;
    for p in pixels.chunks(4) {
        let c = [p[2] as f32 / 255.0, p[1] as f32 / 255.0, p[0] as f32 / 255.0];
        let (most, least) = (c[0].max(c[1]).max(c[2]), c[0].min(c[1]).min(c[2]));
        let w = (most - least).powi(2) * most + 1e-5;
        for i in 0..3 {
            mean[i] += c[i] / count;
            accent[i] += c[i] * w;
        }
        weight += w;
    }
    (mean, accent.map(|a| a / weight))
}

/// How far apart two colours are in their kind, whatever their light.
pub fn colour_distance(a: Rgb, b: Rgb) -> f32 {
    let bright = |c: Rgb| c.map(|v| v / c[0].max(c[1]).max(c[2]).max(0.02));
    let (a, b) = (bright(a), bright(b));
    (0..3).map(|i| (a[i] - b[i]).powi(2)).sum()
}

/// The chosen colour, from 1, that comes nearest to `accent`.
pub fn nearest_colour(accent: Rgb) -> usize {
    let away = |i: usize| colour(i).map_or(f32::MAX, |c| colour_distance(c, accent));
    (1..=COLOURS.len() + MORE.len()).min_by(|a, b| away(*a).total_cmp(&away(*b))).unwrap_or(1)
}

// A window that is let go in motion glides on.
/// How fast the hand must still move to throw it, in dots a second at 100 % zoom. Slower than this, a window stays where it is put.
const THROW_FROM: f32 = 1200.0;
/// The fastest a window goes: a harder flick feels the same, and never like the window is lost.
const THROW_MOST: f32 = 6000.0;
/// How fast it slows down, a second. It ends a fifth of a second's way further on, and lies still within a second.
const HOLD: f32 = 5.0;

/// How fast a window was thrown, in dots a second to the right and down, or None for one that was only put down.
/// The path is where it was while it was pulled, oldest first: seconds before it was let go, and its left, top, right and bottom.
pub fn thrown(path: &[(f32, [i32; 4])], scale: f32) -> Option<(f32, f32)> {
    let &(newest, end) = path.last()?;
    if newest > 0.03 {
        return None; // nobody saw the last of the way, where the hand may have stopped
    }
    let size = |r: [i32; 4]| (r[2] - r[0], r[3] - r[1]);
    if path.iter().any(|&(_, r)| size(r) != size(end)) {
        return None; // it was sized, or Windows snapped it
    }
    let since = |&(ago, r): &(f32, [i32; 4])| ((end[0] - r[0]) as f32 / (ago - newest), (end[1] - r[1]) as f32 / (ago - newest));
    let (x, y) = since(path.iter().find(|p| p.0 <= 0.1).filter(|p| p.0 >= 0.03 && p.0 - newest >= 0.025)?);
    // A hand that stops before it lets go puts the window down.
    let last = since(path.iter().rev().find(|p| p.0 - newest >= 0.025)?);
    let speed = x.hypot(y);
    if speed < THROW_FROM * scale || last.0 * x + last.1 * y < 0.5 * speed * speed {
        return None;
    }
    let cut = (THROW_MOST * scale / speed).min(1.0);
    Some((x * cut, y * cut))
}

/// Where a thrown window is along one axis, `time` seconds after it was let go, and whether it lies still there.
/// It slows down evenly. Where that would end outside the room, it ends at the edge and slows down so much faster.
pub fn glide(from: f32, speed: f32, room: (f32, f32), time: f32) -> (f32, bool) {
    let to = (from + speed / HOLD).clamp(room.0, room.1);
    // The room can lie behind it, if something else moved the window at the last moment.
    if (to - from).abs() < 0.5 || (to - from) * speed <= 0.0 {
        return (from, true);
    }
    let left = (-speed / (to - from) * time).exp();
    if left < 0.01 {
        return (to, true);
    }
    (from + (to - from) * (1.0 - left) / 0.99, false)
}

/// How warm the screens are at this hour, from 0 to 1: night light off, in the evening or always, and its strength.
/// The evening comes in over an hour from half past seven, and leaves over an hour from half past six.
pub fn night_warmth(night: usize, strength: usize, hour: f32) -> f32 {
    let evening = match night {
        0 => 0.0,
        2 => 1.0,
        _ => (hour - 19.5).clamp(0.0, 1.0).max(1.0 - (hour - 6.5).clamp(0.0, 1.0)),
    };
    evening * [0.4, 0.65, 0.9][strength.min(2)]
}

/// How fast everything moves, see `State::pace`.
pub const PACES: [f32; 3] = [0.55, 1.0, 1.7];
/// The size of the panels, see `State::panels`.
/// How small and large the dock and the panels can be, in hundredths of their usual size.
pub const DOCK_RANGE: (usize, usize) = (70, 150);
pub const PANEL_RANGE: (usize, usize) = (80, 110); // Start reaches the dock above that
/// Before they could have any size there were three, saved as 0, 1 and 2. They still are, so that older desktops and versions know them.
const DOCK_STEPS: [usize; 3] = [85, 100, 120];
const PANEL_STEPS: [usize; 3] = [90, 100, 110];

fn read_size(text: &str, steps: [usize; 3], (low, high): (usize, usize)) -> usize {
    text.parse().ok().and_then(|n: usize| steps.get(n).copied().or((low..=high).contains(&n).then_some(n))).unwrap_or(100)
}

fn saved_size(size: usize, steps: [usize; 3]) -> usize {
    steps.iter().position(|step| *step == size).unwrap_or(size)
}
/// How many ways an icon can move, see `State::play`.
pub const PLAYS: usize = 9;
/// How many things a click in the dock can do, see `State::tap`.
pub const TAPS: usize = 7;

/// -1 = light from the left (06:00), 0 = from above, 1 = from the right (18:00).
pub fn light_side(hour: f32) -> f32 {
    ((hour - 12.0) / 12.0 * std::f32::consts::PI).sin()
}

// ---------- calendar ----------

pub fn days_in_month(year: u16, month: u16) -> u16 {
    match month {
        2 if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// Monday-based column (0-6) of the first day of the month. `weekday` is 0 for Sunday, as Windows reports it.
pub fn first_column(day: u16, weekday: u16) -> u16 {
    (weekday + 6 + 35 - (day - 1)) % 7
}

/// The month that comes `by` months after this one, or before it: its year, its month and the column of its first day, 0 for Monday.
pub fn month_after(year: u16, month: u16, by: i32) -> (u16, u16, u16) {
    let all = (year as i32 * 12 + month as i32 - 1 + by).clamp(12, 9999 * 12);
    let (year, month) = ((all / 12) as u16, (all % 12 + 1) as u16);
    let past = year as u32 - 1; // the 1st of January of the year 1 was a Monday
    let days = past * 365 + past / 4 - past / 100 + past / 400 + day_of_year(year, month, 1) as u32 - 1;
    (year, month, (days % 7) as u16)
}

/// The day of the year, from 1.
pub fn day_of_year(year: u16, month: u16, day: u16) -> u16 {
    (1..month).map(|m| days_in_month(year, m)).sum::<u16>() + day
}

/// Days until the next time it is `month` and `day`, 0 on the day itself. The 29th of February counts as the 28th in other years.
pub fn days_until(year: u16, month: u16, day: u16, to_month: u16, to_day: u16) -> u16 {
    let target = |year| day_of_year(year, to_month, to_day.min(days_in_month(year, to_month)));
    let today = day_of_year(year, month, day);
    if target(year) >= today { target(year) - today } else { day_of_year(year, 12, 31) - today + target(year + 1) }
}

/// Where the moon is in its month, from 0 at the new moon through 0.5 at the full moon.
pub fn moon_phase(year: u16, month: u16, day: u16, hour: f32) -> f32 {
    let days: f32 = (2000..year).map(|y| day_of_year(y, 12, 31) as f32).sum::<f32>() + day_of_year(year, month, day) as f32 - 1.0 + hour / 24.0;
    ((days - 5.76) / 29.530_59).rem_euclid(1.0) // a new moon on the 6th of January 2000 at 18:14
}

// ---------- Ljusspåret ----------

pub const BARS: usize = 144;
pub const BAR_MINUTES: usize = 5;

pub struct Trail {
    /// yyyymmdd
    pub day: u32,
    pub apps: Vec<String>,
    /// For every minute of the day: 0 = nothing, otherwise position in `apps` + 1.
    pub minutes: Vec<u16>,
}

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Bar {
    pub app: Option<usize>,
    pub active: usize,
}

impl Trail {
    pub fn new(day: u32) -> Self {
        Trail { day, apps: vec![], minutes: vec![0; 1440] }
    }

    /// Returns true if something new was stored.
    pub fn record(&mut self, day: u32, minute: usize, app: &str) -> bool {
        if self.day != day {
            *self = Trail::new(day);
        }
        let index = self.apps.iter().position(|a| a == app).unwrap_or_else(|| {
            self.apps.push(app.to_string());
            self.apps.len() - 1
        });
        let value = index as u16 + 1;
        std::mem::replace(&mut self.minutes[minute], value) != value
    }

    /// The last twelve hours. The last bar contains the current minute.
    /// Minutes in front for each program today, the most first.
    pub fn totals(&self, day: u32) -> Vec<(usize, usize)> {
        if day != self.day {
            return vec![];
        }
        let mut minutes = vec![0; self.apps.len()];
        self.minutes.iter().filter(|m| **m > 0).for_each(|m| minutes[*m as usize - 1] += 1);
        let mut all: Vec<_> = minutes.into_iter().enumerate().filter(|m| m.1 > 0).collect();
        all.sort_by_key(|m| std::cmp::Reverse(m.1));
        all
    }

    pub fn bars(&self, day: u32, minute: usize) -> Vec<Bar> {
        (0..BARS)
            .map(|bar| {
                let back = BARS - 1 - bar;
                let Some(slot) = (minute / BAR_MINUTES).checked_sub(back).filter(|_| self.day == day) else {
                    return Bar::default();
                };
                let used: Vec<u16> = self.minutes[slot * BAR_MINUTES..(slot + 1) * BAR_MINUTES].iter().copied().filter(|&m| m > 0).collect();
                let most = used.iter().copied().max_by_key(|m| used.iter().filter(|n| *n == m).count());
                Bar { app: most.map(|m| m as usize - 1), active: used.len() }
            })
            .collect()
    }
}

/// First and last bar of the unbroken stretch with the same program.
pub fn stretch(bars: &[Bar], at: usize) -> (usize, usize) {
    let same = |b: &&Bar| b.app == bars[at].app;
    (at - bars[..at].iter().rev().take_while(same).count(), at + bars[at + 1..].iter().take_while(same).count())
}

// ---------- search ----------

/// How well a name matches: 0 = starts with the query, 1 = one of its words does, 2 = contains it.
pub fn rank(name: &str, query: &str) -> Option<usize> {
    let (name, query) = (name.to_lowercase(), query.trim().to_lowercase());
    if name.starts_with(&query) {
        Some(0)
    } else if name.split([' ', '-', '_', '.']).any(|word| word.starts_with(&query)) {
        Some(1)
    } else {
        name.contains(&query).then_some(2)
    }
}

/// How many slips of the finger there are between a name and a misspelt query, or None if it can hardly be meant. One letter too many, too few,
/// wrong or in the wrong order is a slip. The query may be only the beginning, of the name or of one of its words.
pub fn slips(name: &str, query: &str) -> Option<usize> {
    let (name, query) = (name.to_lowercase(), query.trim().to_lowercase());
    let query: Vec<char> = query.chars().collect();
    let most = match query.len() { ..4 => return None, 4 | 5 => 1, _ => 2 };
    let words = std::iter::once(name.as_str()).chain(name.split([' ', '-', '_', '.']).skip(1));
    words.filter_map(|word| {
        let word: Vec<char> = word.chars().take(query.len() + most).collect();
        let (mut before, mut last, mut line) = (vec![0; word.len() + 1], vec![0; word.len() + 1], (0..=word.len()).collect::<Vec<usize>>());
        for i in 1..=query.len() {
            (before, last, line) = (last, line, before);
            line[0] = i;
            for j in 1..=word.len() {
                line[j] = (last[j] + 1).min(line[j - 1] + 1).min(last[j - 1] + (query[i - 1] != word[j - 1]) as usize);
                if i > 1 && j > 1 && query[i - 1] == word[j - 2] && query[i - 2] == word[j - 1] {
                    line[j] = line[j].min(before[j - 2] + 1);
                }
            }
        }
        line.into_iter().min()
    }).min().filter(|slips| *slips <= most)
}

/// The answer to a sum such as 12*8 or (3,5 + 2) / 4. None for everything else, also for a number alone.
pub fn sum(text: &str) -> Option<f64> {
    let mut signs = vec![];
    let text: Vec<char> = text.chars().filter(|c| !c.is_whitespace()).map(|c| match c { ',' => '.', '×' => '*', '÷' | ':' => '/', '−' => '-', c => c }).collect();
    // shortcut: 60 signs, which also keeps the brackets from going deeper than the stack
    if text.len() > 60 {
        return None;
    }
    let (answer, end) = terms(&text, 0, &mut signs)?;
    (end == text.len() && !signs.is_empty() && answer.is_finite()).then_some(answer)
}

/// Adds and subtracts from here on. The answer and where it ends; `signs` gets what was used between two numbers.
fn terms(text: &[char], at: usize, signs: &mut Vec<char>) -> Option<(f64, usize)> {
    let (mut answer, mut at) = factors(text, at, signs)?;
    while let Some(sign @ ('+' | '-')) = text.get(at) {
        signs.push(*sign);
        let (next, end) = factors(text, at + 1, signs)?;
        answer += if *sign == '+' { next } else { -next };
        at = end;
    }
    Some((answer, at))
}

fn factors(text: &[char], at: usize, signs: &mut Vec<char>) -> Option<(f64, usize)> {
    let (mut answer, mut at) = number(text, at, signs)?;
    while let Some(sign @ ('*' | '/')) = text.get(at) {
        signs.push(*sign);
        let (next, end) = number(text, at + 1, signs)?;
        answer = if *sign == '*' { answer * next } else { answer / next };
        at = end;
    }
    Some((answer, at))
}

fn number(text: &[char], at: usize, signs: &mut Vec<char>) -> Option<(f64, usize)> {
    let (value, mut end) = match text.get(at)? {
        '-' => number(text, at + 1, signs).map(|(value, end)| (-value, end))?,
        '(' => terms(text, at + 1, signs).filter(|(_, end)| text.get(*end) == Some(&')')).map(|(value, end)| (value, end + 1))?,
        _ => {
            let end = at + text[at..].iter().take_while(|c| c.is_ascii_digit() || **c == '.').count();
            (text[at..end].iter().collect::<String>().parse().ok()?, end)
        }
    };
    if text.get(end) == Some(&'%') {
        end += 1;
        signs.push('%');
        return Some((value / 100.0, end));
    }
    Some((value, end))
}

/// A number without zeros that say nothing and without the last digits that a computer gets wrong.
pub fn plain_number(value: f64) -> String {
    let text = format!("{value:.10}");
    match text.trim_end_matches('0').trim_end_matches('.') {
        "-0" => "0".into(),
        text => text.into(),
    }
}

/// The letter that a program stands under in Start, and where that comes: first # for all that is no letter, then A to Z, then Å, Ä and Ö.
pub fn letter_of(name: &str) -> (u32, char) {
    let first = name.trim_start().chars().next().and_then(|c| c.to_uppercase().next()).unwrap_or('#');
    let letter = match first {
        'Á' | 'À' | 'Â' | 'Ã' => 'A',
        'É' | 'È' | 'Ê' | 'Ë' => 'E',
        'Í' | 'Ì' | 'Î' | 'Ï' => 'I',
        'Ó' | 'Ò' | 'Ô' | 'Õ' => 'O',
        'Ú' | 'Ù' | 'Û' | 'Ü' => 'U',
        'Ñ' => 'N',
        'Ç' => 'C',
        other => other,
    };
    match letter {
        'Å' => (100, letter),
        'Ä' => (101, letter),
        'Ö' => (102, letter),
        'A'..='Z' => (letter as u32, letter),
        other if other.is_alphabetic() => (1000 + other as u32, other),
        _ => (0, '#'),
    }
}

/// Makes typed text safe inside an address.
pub fn encoded(text: &str) -> String {
    text.trim().bytes().map(|b| if b.is_ascii_alphanumeric() { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

// ---------- what the cleaner knows ----------

/// The tabs of the cleaner, in the order they stand. The last one lists what is already clean.
pub const CLEAN_TABS: [&str; 7] = ["Appar", "Reklam", "Spårning", "AI", "I bakgrunden", "Skräp", "Rensat"];
pub mod tab {
    pub const APPS: u8 = 0;
    pub const ADS: u8 = 1;
    pub const TRACK: u8 = 2;
    pub const AI: u8 = 3;
    pub const BACK: u8 = 4;
    pub const JUNK: u8 = 5;
    pub const DONE: u8 = 6;
    /// Not in the cleaner.
    pub const ELSEWHERE: u8 = 9;
}

/// 0: nobody misses it, ticked by Recommended. 1: fine for most, ticked by Max as well. 2: only by hand.
pub const BY_HAND: u8 = 2;

/// The only apps Glimt offers to remove: exact package name, name for the user, what disappears with it, level,
/// and the id that fetches it again from Microsoft Store. Without an id it cannot be fetched again, which is said before it is removed.
/// Left out on purpose: the Store, codecs, drivers, what games need, basic tools, parental controls, apps that keep the user's own notes,
/// and every package that is only the nameplate of an ordinary program (see `clean::ask`).
pub const UNWANTED: [(&str, &str, &str, u8, &str); 98] = [
    // Dead, or nothing but advertising.
    ("C27EB4BA.DropboxOEM", "Dropbox-erbjudande", "Reklam från datortillverkaren", 0, "9NXVKMG8GMTZ"),
    ("Microsoft.WindowsFeedbackHub", "Feedbackhubben", "Skicka synpunkter till Microsoft", 0, "9NBLGGH4R32N"),
    ("Microsoft.Getstarted", "Tips", "Tips om Windows", 0, ""),
    ("Microsoft.SkypeApp", "Skype", "Nedlagd samtalstjänst", 0, ""),
    ("Microsoft.549981C3F5F10", "Cortana", "Nedlagd röstassistent", 0, ""),
    ("Microsoft.Wallet", "Microsoft Pay", "Nedlagd betalapp", 0, ""),
    ("Microsoft.WindowsMaps", "Kartor", "Nedlagd, fungerar inte längre", 0, ""),
    ("Microsoft.Whiteboard", "Whiteboard", "Nedlagd, fungerar inte längre", 0, ""),
    ("Microsoft.M365Companions", "Microsoft 365-hjälpredor", "Nedlagd, fungerar inte längre", 0, ""),
    ("MicrosoftTeams", "Teams (gamla)", "Den äldre privata versionen", 0, ""),
    ("AD2F1837.HPRegistration", "HP Registration", "Reklam, registrering eller nedlagd tjänst", 0, ""),
    ("AD2F1837.HPWelcome", "HP Welcome", "Reklam, registrering eller nedlagd tjänst", 0, ""),
    ("AD2F1837.HPJumpStart", "HP JumpStart", "Reklam, registrering eller nedlagd tjänst", 0, ""),
    ("AD2F1837.HPJumpStarts", "HP JumpStarts", "Reklam, registrering eller nedlagd tjänst", 0, ""),
    ("AD2F1837.HPConnectedMusic", "HP Connected Music", "Reklam, registrering eller nedlagd tjänst", 0, ""),
    ("AD2F1837.HPConnectedPhotopoweredbySnapfish", "HP Connected Photo", "Reklam, registrering eller nedlagd tjänst", 0, ""),
    ("AD2F1837.HPFileViewer", "HP File Viewer", "Reklam, registrering eller nedlagd tjänst", 0, ""),
    ("AD2F1837.HPInc.EnergyStar", "HP Energy Star", "Reklam, registrering eller nedlagd tjänst", 0, ""),
    ("AD2F1837.HPWorkWell", "HP WorkWell", "Påminnelser om att ta paus", 0, ""),
    ("DellInc.DellCustomerConnect", "Dell Customer Connect", "Reklam, registrering eller nedlagd tjänst", 0, ""),
    ("DellInc.DellProductRegistration", "Dell Product Registration", "Reklam, registrering eller nedlagd tjänst", 0, ""),
    ("DellInc.DellHelpSupport", "Dell Help & Support", "Reklam, registrering eller nedlagd tjänst", 0, ""),
    ("DellInc.DellShop", "Dell Shop", "Reklam, registrering eller nedlagd tjänst", 0, ""),
    ("DellInc.DellCinemaGuide", "Dell Cinema Guide", "Reklam, registrering eller nedlagd tjänst", 0, ""),
    ("DellInc.AlienwareCustomerConnect", "Alienware Customer Connect", "Reklam, registrering eller nedlagd tjänst", 0, ""),
    ("DellInc.AlienwareProductRegistration", "Alienware Product Registration", "Reklam, registrering eller nedlagd tjänst", 0, ""),
    ("B9ECED6F.ASUSGIFTBOX", "ASUS GiftBox", "Reklam från datortillverkaren", 0, "9WZDNCRDRB6S"),
    ("B9ECED6F.ASUSProductRegistrationProgram", "ASUS Product Registration", "Reklam, registrering eller nedlagd tjänst", 0, ""),
    ("B9ECED6F.ASUSWelcome", "ASUS Welcome", "Reklam, registrering eller nedlagd tjänst", 0, ""),
    ("AcerIncorporated.AcerRegistration", "Acer Registration", "Reklam från datortillverkaren", 0, "9P5S8GL5498P"),
    ("AcerIncorporated.AcerCollectionS", "Acer Collection S", "Reklam från datortillverkaren", 0, "9PPJJN34RCR7"),
    ("AcerIncorporated.AcerCollection", "Acer Collection", "Reklam från datortillverkaren", 0, "9WZDNCRDRDCD"),
    ("AcerIncorporated.AcerExplorer", "Acer Explorer", "Reklam, registrering eller nedlagd tjänst", 0, ""),
    ("AcerIncorporated.UserExperienceImprovementProgram", "Acer User Experience", "Skickar hur du använder datorn till Acer", 0, ""),
    ("SAMSUNGELECTRONICSCO.LTD.SamsungWelcome", "Galaxy Book Experience", "Reklam från datortillverkaren", 0, "9P7QF37HPMGX"),
    ("PricelinePartnerNetwork.Booking.comUSABigsavingson", "Booking.com", "Reklam från datortillverkaren", 0, ""),
    ("PricelinePartnerNetwork.Booking.comBigsavingsonhot", "Booking.com", "Reklam från datortillverkaren", 0, ""),
    ("PricelinePartnerNetwork.Priceline.comTheBestDealso", "Priceline", "Reklam från datortillverkaren", 0, ""),
    // Fine for most.
    ("king.com.CandyCrushSaga", "Candy Crush Saga", "Spel; framsteg utan konto försvinner", 1, "9NBLGGH18846"),
    ("king.com.CandyCrushSodaSaga", "Candy Crush Soda Saga", "Spel; framsteg utan konto försvinner", 1, "9NBLGGH1ZRPV"),
    ("king.com.CandyCrushJellySaga", "Candy Crush Jelly Saga", "Spel; framsteg utan konto försvinner", 1, "9NBLGGH67BN1"),
    ("king.com.CandyCrushFriends", "Candy Crush Friends", "Spel; framsteg utan konto försvinner", 1, "9PL3B0VQLQQ8"),
    ("king.com.FarmHeroesSaga", "Farm Heroes Saga", "Spel; framsteg utan konto försvinner", 1, "9NKMKXNQV2M8"),
    ("king.com.BubbleWitch3Saga", "Bubble Witch 3 Saga", "Spel; framsteg utan konto försvinner", 1, "9PHNB71MKR4J"),
    ("king.com.PetRescueSaga", "Pet Rescue Saga", "Spel; framsteg utan konto försvinner", 1, "9PNDVCGVVT9D"),
    ("king.com.BlossomBlastSaga", "Blossom Blast Saga", "Spel; framsteg utan konto försvinner", 1, "9N3J2K8W2F0C"),
    ("GAMELOFTSA.Asphalt8Airborne", "Asphalt 8", "Spel; framsteg utan konto försvinner", 1, "9WZDNCRFJ26J"),
    ("A278AB0D.MarchofEmpires", "March of Empires", "Spel; framsteg utan konto försvinner", 1, "9NBLGGH33ZDV"),
    ("A278AB0D.DisneyMagicKingdoms", "Disney Magic Kingdoms", "Spel; framsteg utan konto försvinner", 1, "9NBLGGH6BNG3"),
    ("828B5831.HiddenCityMysteryofShadows", "Hidden City", "Spel; framsteg utan konto försvinner", 1, "9NBLGGH6J6VK"),
    ("Nordcurrent.CookingFever", "Cooking Fever", "Spel; framsteg utan konto försvinner", 1, "9NBLGGH1CQ7L"),
    ("flaregamesGmbH.RoyalRevolt2", "Royal Revolt 2", "Spel; framsteg utan konto försvinner", 1, "9WZDNCRFHW53"),
    ("Microsoft.AgeCastles", "Age of Empires: Castle Siege", "Spel; framsteg utan konto försvinner", 1, ""),
    ("Microsoft.BingNews", "Nyheter", "Microsofts nyhetsapp", 1, "9WZDNCRFHVFW"),
    ("Microsoft.BingWeather", "Väder", "Microsofts väderapp", 1, "9WZDNCRFJ3Q2"),
    ("Microsoft.BingFinance", "Ekonomi", "Börskurser", 1, "9WZDNCRFHV4V"),
    ("Microsoft.BingSports", "Sport", "Sportresultat", 1, ""),
    ("Microsoft.BingFoodAndDrink", "Mat och dryck", "Det du har sparat i appen", 1, ""),
    ("Microsoft.BingHealthAndFitness", "Hälsa och träning", "Det du har sparat i appen", 1, ""),
    ("Microsoft.BingTravel", "Resor", "Det du har sparat i appen", 1, ""),
    ("Microsoft.BingTranslator", "Översättaren", "Det du har sparat i appen", 1, ""),
    ("Microsoft.BingSearch", "Bing-sökning", "Kan ta bort webbträffar i sökningen", 1, "9NZBF4GT040C"),
    ("Microsoft.StartExperiencesApp", "Nyhetsflödet i widgetar", "Microsofts nyheter och väder i widgetpanelen", 1, "9PC1H9VN18CM"),
    ("MicrosoftWindows.Client.WebExperience", "Widgetpanelen", "Windows egna widgetar (Win+W)", 1, "9MSSGKG348SP"),
    ("Microsoft.MicrosoftOfficeHub", "Microsoft 365 Copilot", "Startsida för Office, inte Word och Excel", 1, ""),
    ("Microsoft.Copilot", "Copilot", "Microsofts AI-assistent", 1, ""),
    ("MSTeams", "Microsoft Teams", "Möten och chatt", 1, "XP8BT8DW290MPQ"),
    ("Microsoft.Todos", "Microsoft To Do", "Påminnelser; listorna finns kvar i kontot", 1, "9NBLGGH5R558"),
    ("Microsoft.PowerAutomateDesktop", "Power Automate", "Automatiska arbetsflöden", 1, "9NFTCH6J7FHV"),
    ("Microsoft.Windows.DevHome", "Dev Home", "Extra val för utvecklare i Inställningar, Git i Utforskaren", 1, "9N8MHTPHNGVV"),
    ("MicrosoftCorporationII.QuickAssist", "Snabbhjälp", "Fjärrhjälp via skärmdelning", 1, "9P7BP5VNWKX5"),
    ("Microsoft.ZuneVideo", "Filmer och TV", "Filmer köpta från Microsoft visas här", 1, "9WZDNCRFJ3P2"),
    ("Microsoft.MixedReality.Portal", "Mixed Reality-portalen", "Behövs för äldre VR-headset", 1, "9NG1H8B3ZC7M"),
    ("Microsoft.OneConnect", "Mobilabonnemang", "Köpa mobildata", 1, ""),
    ("Microsoft.Messaging", "Operatörsmeddelanden", "Sms från operatören på datorer med SIM-kort", 1, "9WZDNCRFJBQ6"),
    ("Microsoft.XboxApp", "Xbox Console Companion", "Den gamla Xbox-appen, inte den nya", 1, ""),
    ("Microsoft.Office.Sway", "Sway", "Gammal app, tjänsten finns kvar på webben", 1, ""),
    ("Microsoft.MicrosoftPowerBIForWindows", "Power BI", "Rapporter från jobbet, finns på webben", 1, ""),
    ("Microsoft.MicrosoftPCManager", "PC Manager", "Microsofts egen städapp", 1, ""),
    ("7EE7776C.LinkedInforWindows", "LinkedIn", "Genväg till LinkedIn", 1, "9WZDNCRFJ4Q7"),
    ("9E2F88E3.Twitter", "Twitter", "Gammal app, tjänsten finns kvar på webben", 1, ""),
    ("Flipboard.Flipboard", "Flipboard", "Gammal app, tjänsten finns kvar på webben", 1, ""),
    ("XINGAG.XING", "XING", "Gammal app, tjänsten finns kvar på webben", 1, ""),
    ("Amazon.com.Amazon", "Amazon", "Gammal app, tjänsten finns kvar på webben", 1, ""),
    ("eBayInc.eBay", "eBay", "Gammal app, tjänsten finns kvar på webben", 1, ""),
    // Only by hand: somebody uses these, or they hold things that exist nowhere else.
    ("Microsoft.NetworkSpeedTest", "Network Speed Test", "Mäter internetfarten", BY_HAND, ""),
    ("Microsoft.MicrosoftSolitaireCollection", "Patiens", "Spel; framsteg utan konto försvinner", BY_HAND, "9WZDNCRFHWD2"),
    ("Microsoft.Microsoft3DViewer", "3D-visaren", "Visa 3D-modeller", BY_HAND, ""),
    ("Microsoft.Print3D", "Print 3D", "3D-utskrift", BY_HAND, ""),
    ("Microsoft.3DBuilder", "3D Builder", "Bygga 3D-modeller", BY_HAND, ""),
    ("Microsoft.MSPaint", "Paint 3D", "Projekt i appen försvinner", BY_HAND, ""),
    ("Microsoft.GetHelp", "Få hjälp", "Felsökarna i Windows 11 slutar fungera", BY_HAND, "9PKDZBMV1H3T"),
    ("Microsoft.OutlookForWindows", "Outlook (nya)", "E-post; kontona måste läggas in igen", BY_HAND, "9NRX63209R7B"),
    ("Microsoft.YourPhone", "Mobillänk", "Mobilens sms, samtal och bilder på datorn", BY_HAND, "9NMPJ99VJBWV"),
    ("MicrosoftCorporationII.Windows365", "Windows App", "Vägen till en jobbdator på distans", BY_HAND, "9N1F85V9T8BN"),
    ("Clipchamp.Clipchamp", "Clipchamp", "Videoprojekt utan säkerhetskopia försvinner", BY_HAND, "9P1J8S7CCWWT"),
    ("microsoft.windowscommunicationsapps", "E-post och Kalender", "E-post som bara finns här: exportera först", BY_HAND, ""),
    ("Microsoft.People", "Kontakter", "Kontakter bara här: spara dem först", BY_HAND, ""),
];

/// Place in the list. The whole name must match, because similar names belong to parts that Windows needs.
pub fn unwanted(package: &str) -> Option<usize> {
    UNWANTED.iter().position(|(name, ..)| name.eq_ignore_ascii_case(package))
}

/// The tab an app stands under.
pub fn app_group(order: usize) -> u8 {
    if ["Microsoft.Copilot", "Microsoft.MicrosoftOfficeHub"].contains(&UNWANTED[order].0) { tab::AI } else { tab::APPS }
}

// ---------- junk ----------

/// Files that can be thrown away: id, name, what it costs, level, how many days a thing must have lain untouched,
/// and the folders, each from the user's own AppData. A folder that is missing is normal.
pub const JUNK: [(&str, &str, &str, u8, u64, &[&str]); 3] = [
    ("temp", "Tillfälliga filer äldre än en vecka", "En halvfärdig installation eller en bilaga du aldrig sparade kan ligga här", BY_HAND, 7, &[r"Local\Temp"]),
    ("dumps", "Kraschfiler äldre än en vecka", "Den som vill felsöka en gammal krasch har inget att gå på", 1, 7, &[r"Local\CrashDumps"]),
    (
        "shaders",
        "Grafikkortets färdigbyggda grafik",
        "Varje spel bygger om sin: lång första start och hack tills det är klart",
        BY_HAND,
        0,
        &[r"Local\NVIDIA\DXCache", r"Local\NVIDIA\GLCache", r"LocalLow\NVIDIA\PerDriverVersion\DXCache", r"Local\AMD\DxCache", r"Local\AMD\DxcCache", r"LocalLow\AMD\DxCache", r"LocalLow\Intel\ShaderCache"],
    ),
];

// ---------- what Windows wants to do itself ----------

/// Rows that only open a page of Windows: tab, name, why, address.
pub const LINKS: [(u8, &str, &str, &str); 6] = [
    (tab::APPS, "Andra program i Windows", "Allt som inte står här avinstallerar du i Windows egen lista", "ms-settings:appsfeatures"),
    (tab::ADS, "Webbträffar i Windows sökning", "Slås av på Windows egen sida, om din Windows har reglaget", "ms-settings:search-permissions"),
    (tab::TRACK, "Diagnostikdata", "Bara du kan välja hur mycket Windows skickar", "ms-settings:privacy-feedback"),
    (tab::AI, "Copilot-programmet", "Ett vanligt program: avinstallera det i Windows egen lista", "ms-settings:appsfeatures"),
    (tab::BACK, "Appar från Store och program för alla användare", "Slås av i Windows egen lista", "ms-settings:startupapps"),
    (tab::JUNK, "Windows egna filer", "Gamla uppdateringar, miniatyrer och Windows.old tar du bort på Windows egen sida", "ms-settings:storagesense"),
];
/// Shows only where the Copilot program is installed.
pub const COPILOT_LINK: usize = 3;

/// The page of an app in Microsoft Store.
pub fn store_page(id: &str) -> String {
    format!("ms-windows-store://pdp/?ProductId={id}")
}

// ---------- movement ----------

/// How many looks the icons in the dock can have.
pub const ICON_LOOKS: usize = 6;

/// A value on its way, pulled towards its goal as by a spring.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Spring {
    pub at: f32,
    pub speed: f32,
}

/// How hard the spring pulls and how much it is held back.
pub type Feel = (f32, f32);
pub const SOFT: Feel = (300.0, 29.0);
pub const LIVELY: Feel = (420.0, 25.0);
pub const QUICK: Feel = (900.0, 62.0);
/// Swings for a while.
pub const LOOSE: Feel = (260.0, 6.0);

impl Spring {
    pub fn resting(at: f32) -> Self {
        Spring { at, speed: 0.0 }
    }

    /// Moves on by `time` seconds. False once it lies still at the goal.
    pub fn step(&mut self, goal: f32, (pull, hold): Feel, time: f32) -> bool {
        if *self == Spring::resting(goal) {
            return false;
        }
        let steps = (time / 0.002).ceil().max(1.0); // small steps keep it stable on a slow screen as well
        let time = time / steps;
        for _ in 0..steps as usize {
            self.speed += ((goal - self.at) * pull - self.speed * hold) * time;
            self.at += self.speed * time;
        }
        if (goal - self.at).abs() < 0.003 && self.speed.abs() < 0.08 {
            *self = Spring::resting(goal);
        }
        true
    }
}

/// How much an icon in the dock grows when the pointer is this many places away.
pub fn wave(places: f32) -> f32 {
    let near = (1.0 - places.abs() / 2.3).clamp(0.0, 1.0);
    near * near * (3.0 - 2.0 * near)
}

// ---------- how the dock hides ----------

/// The ways it hides, see `view::TUCK_NAMES`.
pub const TUCKS: usize = 7;
/// It slides off as one piece, which needs no picture of it.
pub const GLIDE: usize = 5;

/// A part of a picture, where it goes, and how much of it shows. Left, top, right and bottom.
pub type Piece = ([f32; 4], [f32; 4], f32);

/// The dock on its way over the edge of the screen: `t` is 1 in its place and 0 when it is gone.
/// `size` is its picture, `ends` where it begins and ends along the edge, and `deep` how far it goes to be out of sight.
pub fn tuck_pieces(way: usize, edge: usize, size: (f32, f32), ends: (f32, f32), deep: f32, t: f32) -> Vec<Piece> {
    // Softly from 0 to 1 while `now` goes from `from` to 1.
    let part = |from: f32, now: f32| {
        let x = ((now - from) / (1.0 - from)).clamp(0.0, 1.0);
        x * x * (3.0 - 2.0 * x)
    };
    let gone = (1.0 - t).clamp(0.0, 1.0);
    // Measured along the edge and away from it, so that every edge is the same.
    let (long, high) = if edge < 2 { size } else { (size.1, size.0) };
    let (middle, half) = ((ends.0 + ends.1) / 2.0, (ends.1 - ends.0) / 2.0);
    let mut pieces: Vec<Piece> = vec![];
    // Upwards it stretches and stays at the edge, or a taskbar would leave a gap.
    let sunk = |low: f32, by: f32| if by < 0.0 && low == 0.0 { 0.0 } else { low - by };
    match way {
        // Into a point at the edge, like a sheet through a funnel.
        2 => {
            let rows = high.ceil();
            let sink = part(0.5, gone) * deep;
            for row in 0..rows as usize {
                let (low, top) = (row as f32 * high / rows, (row + 1) as f32 * high / rows);
                // The lowest go first.
                let narrow = 1.0 - 0.97 * part(0.0, (gone * 1.75 - 0.45 * (low / deep).min(1.0)).clamp(0.0, 1.0));
                let x = |a: f32| middle + (a - middle) * narrow;
                pieces.push(([0.0, low, long, top], [x(0.0), low - sink, x(long), top - sink], 1.0));
            }
        }
        // A wave runs along it and takes it down.
        1 => {
            let count = (long / 5.0).ceil();
            for i in 0..count as usize {
                let (a, b) = (i as f32 * long / count, (i + 1) as f32 * long / count);
                let along = ((a - ends.0) / (ends.1 - ends.0).max(1.0)).clamp(0.0, 1.0);
                let k = (gone * 1.8 - 0.8 * along).clamp(0.0, 1.0);
                let by = k * k * (2.9 * k - 1.9) * deep;
                pieces.push(([a, 0.0, b, high], [a, sunk(0.0, by), b, high - by], 1.0));
            }
        }
        // The ends go together in the middle, and what is left goes down.
        0 => {
            let cap = (deep * 0.6).min(half);
            let now = half + ((deep * 0.8).min(half) - half) * part(0.0, gone / 0.75);
            let (by, sink) = (half - now, part(0.55, gone) * deep);
            let mut add = |a: f32, b: f32, by: f32| if b > a { pieces.push(([a, 0.0, b, high], [a + by, -sink, b + by, high - sink], 1.0)) };
            add(middle - now + cap, middle + now - cap, 0.0);
            add(0.0, middle - half + cap, by);
            add(middle + half - cap, long, -by);
        }
        // It takes off and dives, and gets thin from the speed.
        3 => {
            let (by, thin) = (gone * gone * (4.4 * gone - 3.4) * deep, 1.0 - 0.16 * part(0.3, gone));
            let x = |a: f32| middle + (a - middle) * thin;
            pieces.push(([0.0, 0.0, long, high], [x(0.0), sunk(0.0, by), x(long), high - by], 1.0));
        }
        // It falls to pieces.
        4 => {
            let side = (long / 110.0).max(8.0);
            let chance = |n: usize| ((n as f32 * 12.9898).sin() * 43758.547).rem_euclid(1.0);
            for n in 0..((long / side).ceil() * (high / side).ceil()) as usize {
                let columns = (long / side).ceil() as usize;
                let (a, low) = ((n % columns) as f32 * side, (n / columns) as f32 * side);
                let (b, top) = ((a + side).min(long), (low + side).min(high));
                if low > deep || b < ends.0 - 10.0 || a > ends.1 + 10.0 {
                    continue;
                }
                let k = (gone * 1.6 - 0.6 * chance(n)).clamp(0.0, 1.0);
                let (x, y, size) = ((a + b) / 2.0 + (chance(n + 977) - 0.5) * 50.0 * k, (low + top) / 2.0 - k * k * deep + 14.0 * k * (1.0 - k), 0.5 - 0.3 * k);
                pieces.push(([a, low, b, top], [x - (b - a) * size, y - (top - low) * size, x + (b - a) * size, y + (top - low) * size], 1.0 - k * k * k));
            }
        }
        GLIDE => pieces.push(([0.0, 0.0, long, high], [0.0, -gone * deep, long, high - gone * deep], 1.0)),
        _ => pieces.push(([0.0, 0.0, long, high], [0.0, 0.0, long, high], 1.0 - gone)),
    }
    let turn = |[a, low, b, top]: [f32; 4]| match edge {
        0 => [a, size.1 - top, b, size.1 - low],
        1 => [a, low, b, top],
        2 => [low, a, top, b],
        _ => [size.0 - top, a, size.0 - low, b],
    };
    pieces.into_iter().filter(|p| p.2 > 0.0 && p.1[3] > 0.0 && p.1[2] > p.1[0]).map(|(part, place, shows)| (turn(part), turn(place), shows)).collect()
}

// ---------- places ----------

/// Left, top, right and bottom.
pub type Area = [i32; 4];

/// The place nearest to `wanted`, with the same size, that covers none of the `taken` ones. `wanted` itself if there is no room.
pub fn free_place(wanted: Area, taken: &[Area], screen: Area, gap: i32) -> Area {
    let [left, top, right, bottom] = wanted;
    let (w, h) = (right - left, bottom - top);
    let free = |a: &Area| taken.iter().all(|t| a[0] >= t[2] || a[2] <= t[0] || a[1] >= t[3] || a[3] <= t[1]);
    if free(&wanted) {
        return wanted;
    }
    let xs: Vec<i32> = taken.iter().flat_map(|t| [t[0] - gap - w, t[2] + gap]).chain([left]).collect();
    let ys: Vec<i32> = taken.iter().flat_map(|t| [t[1] - gap - h, t[3] + gap]).chain([top]).collect();
    let places = xs.iter().flat_map(|x| ys.iter().map(move |y| [*x, *y, x + w, y + h]));
    let inside = |a: &Area| a[0] >= screen[0] && a[1] >= screen[1] && a[2] <= screen[2] && a[3] <= screen[3];
    places.filter(|a| inside(a) && free(a)).min_by_key(|a| (a[0] - left).abs() + (a[1] - top).abs()).unwrap_or(wanted)
}

// ---------- saved state ----------

/// The folder of a program that the user has taken out of its folder.
pub const NO_FOLDER: &str = "none";
/// Only so that a damaged file cannot grow without end: nobody moves this many programs.
const MOST_OWN: usize = 500;
pub const MOST_FOLDERS: usize = 24;
pub const FOLDER_NAME: usize = 24;

pub struct State {
    pub positions: BTreeMap<String, (i32, i32)>,
    pub hidden: BTreeSet<String>,
    /// How often another wallpaper comes by itself: 0 for never, otherwise a place in `CHANGES`, counted from 1.
    pub change: usize,
    pub paused: bool,
    /// The user wants the Windows taskbar back.
    pub windows_taskbar: bool,
    /// The user wants other programs to keep their own look.
    pub plain_windows: bool,
    /// Name of the moving wallpaper, empty for none.
    pub wallpaper: String,
    /// 0 is the colour of the dock style, or white. The others are places in `COLOURS` and `MORE`, counted from 1, and then `DAYLIGHT`.
    pub colour: usize,
    /// 0 to 2, with the usual look in the middle.
    pub glass: usize,
    /// Its size in hundredths of the usual one, within `DOCK_RANGE`.
    pub dock: usize,
    /// Where the dock is, see `edge` and `along`. The numbers are in the order in which the places were added.
    pub place: usize,
    /// No tiles behind the icons.
    pub no_tiles: bool,
    /// Nothing behind the icon under the pointer.
    pub no_hover: bool,
    /// Parts on the desktop that cannot be moved, by name.
    pub locked: BTreeSet<String>,
    /// Of the wallpaper, 0 to 10.
    pub volume: usize,
    /// The wallpaper does not answer the pointer with sounds.
    pub no_effects: bool,
    /// Visibility of Wi-Fi, sound, battery, Spotlight, background apps and the date.
    pub mac_status: u8,
    pub mac_tools: u8,
    /// Choosing a Windows style brings its wallpaper too. Off until the user turns it on.
    pub pair_wallpaper: bool,
    pub(crate) mac_before: Option<String>,
    /// The desktop belongs to Windows: its menu, its selection, and no touching of the wallpaper.
    pub plain_desktop: bool,
    /// How a wallpaper is chosen on the desktop: 0 in a ring, 1 in a row of pictures.
    pub picker: usize,
    pub still: bool,
    pub no_field: bool,
    /// The dock stays in full screen too.
    pub full_dock: bool,
    /// A square behind what the pointer is at in the dock, instead of a circle.
    pub square: bool,
    /// Place in `look::LOOKS`.
    pub look: usize,
    /// What an icon does when the pointer comes to it: grow, bounce, swing, rise like in macOS, or nothing.
    pub play: usize,
    /// How fast everything moves: calm, normal or quick.
    pub pace: usize,
    /// What shows while a program starts: only its icon, the icon with its name, or both on a tile of glass.
    pub opening: usize,
    /// How a window flies to and from the dock, a place in `shell::FLIGHTS`.
    pub flight: usize,
    /// How a window comes out of the island, a place in `shell::UNFOLDS`.
    pub unfold: usize,
    /// How the dock hides and comes back, see `tuck_pieces`.
    pub tuck: usize,
    /// What a click in the dock does, see `view::TAP_NAMES`.
    pub tap: usize,
    /// 0 for a dock that floats, or a lying one from one end of the screen to the other like the taskbar of Windows: 1 with the apps at the left, 2 with them in the middle.
    pub wide: usize,
    /// How far a floating lying dock is pulled out, from 0 for as short as its content to 100 for the whole edge.
    pub long: usize,
    /// A window that is let go while it is still moving glides on, see `thrown`. It is behaviour, so no part of a saved desktop.
    pub throw: bool,
    /// Night light: off, in the evening or always, and how strong, see `night_warmth`.
    pub night: usize,
    pub night_strength: usize,
    /// The size of Start, the settings and the other panels, in hundredths within `PANEL_RANGE`.
    pub panels: usize,
    /// The corners of the panels: right angles, those of the style, or rounder.
    pub corners: usize,
    /// Start, the settings and the other panels wear the style of the dock.
    pub style_all: bool,
    /// The glass shows the windows behind it. Not from the start, because the graphics card wants about 80 MB for it.
    pub through: bool,
    /// The glass dock and the macOS layout are made for it, and there it is on until it is turned off: see `sees`.
    pub no_through: bool,
    /// What the dock was like before the Liquid Glass style, which makes it the one of the macOS layout, with | between what would be lines.
    pub liquid_before: Option<String>,
    /// The pointers of macOS, on or off. None as long as they follow the macOS layout.
    pub pointer: Option<bool>,
    /// The colour and the dock follow the live wallpaper when it changes.
    pub match_style: bool,
    /// The large clock on the desktop: 0 for none, otherwise its style.
    pub clock: usize,
    /// The song shows in the dock while there is one.
    pub dock_song: bool,
    /// The AI friend lives in the dock instead of on the desktop. Whether it shows at all is in `hidden`.
    pub perch: bool,
    /// A string of lamps along the dock.
    pub lights: bool,
    /// The island shows how busy the computer is while something covers the screen.
    pub game_load: bool,
    /// Spotify's ads are quiet, and Spotify is started again if one goes on.
    /// What happens to ads in Spotify: 0 nothing, 1 they are silent, 2 they are skipped.
    pub ads: usize,
    /// Windows share the screen by themselves.
    pub tiles: bool,
    /// Files on the shelf in the island.
    pub shelf: Vec<String>,
    /// The look the user had before choosing a ready-made desktop, as in `worn`. Older versions wrote it as in `outfit`.
    pub mine: String,
    /// Desktops that the user has saved: name and `worn`.
    pub presets: Vec<(String, String)>,
    /// Programs and a volume under a name, started together. They stay on this computer: never part of a desktop, saved or shared.
    pub modes: Vec<Mode>,
    /// When each program was last in front, in seconds since 1601 as Windows counts, and how many times. By name, or by its address in Start.
    pub used: BTreeMap<String, (u64, u32)>,
    /// The live wallpaper can be heard while the desktop is in focus.
    pub sound: bool,
    /// How the icons in the dock look, a place in `view::ICON_LOOKS`. 1 is thick with light and shade, saved as `deep` as before.
    pub icon_look: usize,
    /// The wheel over the dock or the island leaves the volume alone.
    pub no_wheel: bool,
    /// No recycle bin at the end of the dock.
    pub no_bin: bool,
    /// Places in `sys::CITIES` for the world clock.
    pub cities: [usize; 4],
    /// Month and day that the countdown counts to.
    pub countdown: (u16, u16),
    /// Size of each widget that is not normal, as a place in `view::WIDGET_SIZES`.
    pub sizes: BTreeMap<String, usize>,
    /// The look of each widget's card that is not the style's, a place in `view::WIDGET_LOOKS`.
    pub widget_looks: BTreeMap<String, usize>,
    /// For a live wallpaper by its name: its speed, its light, the turn of its colours, if it is mirrored and if it is drawn in letters, see `wallpaper::look_of`.
    pub scene_looks: BTreeMap<String, [usize; 5]>,
    /// Place in `lang::LANGUAGES`.
    pub language: usize,
    pub no_game_island: bool,
    /// Notifications are not shown in the island.
    pub no_news: bool,
    /// Windows does not show its own boxes, since the notifications are in the island.
    pub no_boxes: bool,
    /// Glimt puts a newer one in its place by itself.
    pub auto_update: bool,
    /// Notifications and songs are shown in the island while something covers the screen too, instead of being counted until afterwards.
    pub no_quiet: bool,
    /// The texts that were copied last can be found in Start. They are never saved.
    pub clips: bool,
    /// The widgets on Glimt's own lock screen, some of `Kind::ON_LOCK`.
    pub lock_parts: BTreeSet<String>,
    /// Windows do not show when the pointer rests on their program in the dock.
    pub no_glance: bool,
    pub no_work: bool,
    /// The dock keeps a strip of the screen for itself, like the taskbar of Windows, instead of moving aside for windows.
    pub keep_dock: bool,
    /// The dock only shows itself to the pointer at the bottom of the screen.
    pub hide_dock: bool,
    /// No programs in the dock.
    pub no_apps: bool,
    /// Programs that the dock leaves out, also while they are open.
    pub away: BTreeSet<String>,
    pub no_desktop_icons: bool,
    /// The Windows key opens the Start of Windows instead of Glimt's.
    pub windows_start: bool,
    /// Glimt's own Alt+Tab. Off until it is asked for.
    pub alt_tab: bool,
    /// Print Screen opens Glimt's own snip.
    pub snip_key: bool,
    /// How the windows stand in Glimt's Alt+Tab, see `stage::NAMES`.
    pub alt_look: usize,
    /// The page of the tools that was shown last, counted from 1. 0 when the panel has never been open.
    pub tool_tab: usize,
    /// Icons that the user has chosen, by what the dock opens.
    pub icons: BTreeMap<String, String>,
    /// What Windows had before Glimt changed it, per entry in `TWEAKS`. None for a value that did not exist.
    pub before: BTreeMap<String, Vec<Option<u32>>>,
    /// What the cleaner has done besides the switches: "app <package>", "start <name of the value>" and "sleep".
    pub cleaned: BTreeSet<String>,
    /// What the island has said has come back, so that it says it once.
    pub told: BTreeSet<String>,
    /// None until the user changes the dock; until then it follows the pins of the Windows taskbar.
    pub pins: Option<Vec<String>>,
    pub trail: Trail,
    /// Start shows only the list from A to Z, and no folders.
    pub start_list: bool,
    /// No Santa hat on the island and no snow on the dock in December.
    pub no_festive: bool,
    /// Where the user has put programs in Start: the folder's id or "none", what `folders::key` makes of the program, and its name.
    pub own: Vec<(String, String, String)>,
    /// The folders of Start that the user has made: id and name, in the order they were made.
    pub folders: Vec<(String, String)>,
    /// The latest page about what is new that this user has been owed, see `news::EDITION`. Neither this nor `news` goes with a desktop.
    pub seen: u32,
    /// That page has not opened yet.
    pub news: bool,
}

impl State {
    pub fn new() -> Self {
        State { positions: BTreeMap::new(), hidden: Kind::ASKED_FOR.iter().map(|kind| kind.name().into()).collect(), change: 0, paused: false, windows_taskbar: false, plain_windows: false, wallpaper: String::new(), colour: 0, glass: 1, dock: 100, place: 0, no_tiles: false, no_hover: false, locked: BTreeSet::new(), volume: 6, no_effects: false, mac_status: 63, mac_tools: 0, pair_wallpaper: false, mac_before: None, plain_desktop: false, picker: 0, still: false, no_field: false, full_dock: false, square: false, look: 0, play: 0, pace: 1, night: 0, night_strength: 1, opening: 0, flight: 0, unfold: 0, tuck: 0, tap: 0, wide: 0, panels: 100, corners: 1, style_all: true, through: false, no_through: false, liquid_before: None, pointer: None, match_style: false, clock: 1, dock_song: false, lights: false, game_load: false, ads: 1, tiles: false, shelf: vec![], mine: String::new(), presets: vec![], modes: vec![], used: BTreeMap::new(), sound: false, icon_look: 0, no_wheel: false, no_bin: false, cities: [0, 1, 2, 3], countdown: (1, 1), sizes: BTreeMap::new(), widget_looks: BTreeMap::new(), scene_looks: BTreeMap::new(), language: 0, no_game_island: false, no_news: false, no_boxes: false, auto_update: false, no_quiet: false, clips: false, lock_parts: BTreeSet::new(), no_glance: false, no_work: false, keep_dock: true, hide_dock: false, no_apps: false, away: BTreeSet::new(), no_desktop_icons: false, windows_start: false, alt_tab: false, snip_key: false, alt_look: 0, tool_tab: 0, icons: BTreeMap::new(), before: BTreeMap::new(), pins: None, trail: Trail::new(0), cleaned: BTreeSet::new(), told: BTreeSet::new(), long: 0, throw: false, perch: false, start_list: false, no_festive: false, own: vec![], folders: vec![], seen: 0, news: false }
    }

    /// One fact per line. Unknown or damaged lines are skipped, so a bad file can never stop the start.
    pub fn parse(text: &str) -> Self {
        let mut state = State::new();
        // What earlier versions wrote in another way: whether the dock stayed, a dock without a sheet, and one from edge to edge.
        let (mut kept, mut no_sheet, mut bar, mut wide) = (None, false, None, 0);
        for line in text.lines() {
            let (key, rest) = line.split_once(' ').unwrap_or((line, ""));
            match key {
                "position" => {
                    let mut parts = rest.splitn(3, ' ');
                    if let (Some(Ok(x)), Some(Ok(y)), Some(name)) = (parts.next().map(str::parse), parts.next().map(str::parse), parts.next()) {
                        state.positions.insert(name.into(), (x, y));
                    }
                }
                "away" => _ = state.away.insert(rest.into()),
                "hidden" => _ = state.hidden.insert(rest.into()),
                "shown" => _ = state.hidden.remove(rest),
                "change" => state.change = rest.parse().ok().filter(|n| *n <= CHANGES.len()).unwrap_or(0),
                "paused" => state.paused = true,
                "windows_taskbar" => state.windows_taskbar = true,
                "plain_windows" => state.plain_windows = true,
                "wallpaper" => state.wallpaper = crate::wallpaper::still_here(rest).into(),
                "colour" => state.colour = rest.parse().ok().filter(|n| *n <= DAYLIGHT).unwrap_or(0),
                "glass" => state.glass = rest.parse().ok().filter(|n| *n <= 2).unwrap_or(1),
                "dock" => state.dock = read_size(rest, DOCK_STEPS, DOCK_RANGE),
                "still" => state.still = true,
                "place" => state.place = rest.parse().ok().filter(|n| *n < PLACES.len()).unwrap_or(0),
                "no_sheet" => no_sheet = true,
                "no_tiles" => state.no_tiles = true,
                "no_hover" => state.no_hover = true,
                "locked" => _ = state.locked.insert(rest.into()),
                "volume" => state.volume = rest.parse().unwrap_or(6).min(10),
                "mac_status" => state.mac_status = rest.parse::<u8>().unwrap_or(63) & 63,
                "mac_tools" => state.mac_tools = rest.parse::<u8>().unwrap_or(0) & 15,
                "mac_before" if rest.len() < 2048 => state.mac_before = Some(rest.into()),
                "pair_wallpaper" => state.pair_wallpaper = true,
                "no_effects" => state.no_effects = true,
                "plain_desktop" => state.plain_desktop = true,
                "no_field" => state.no_field = true,
                "full_dock" => state.full_dock = true,
                "language" => state.language = crate::lang::LANGUAGES.iter().position(|l| l.0 == rest).unwrap_or(0),
                "look" => state.look = crate::look::named(rest).unwrap_or(0),
                "sound" => state.sound = true,
                "used" => {
                    let mut words = rest.splitn(3, ' ');
                    if let (Some(Ok(time)), Some(Ok(times)), Some(name)) = (words.next().map(str::parse), words.next().map(str::parse), words.next()) {
                        state.used.insert(name.into(), (time, times));
                    }
                }
                "play" => state.play = rest.parse().unwrap_or(0).min(PLAYS - 1),
                "pace" => state.pace = rest.parse().ok().filter(|n| *n <= 2).unwrap_or(1),
                "opening" => state.opening = rest.parse().ok().filter(|n| *n <= 2).unwrap_or(0),
                "unfold" => state.unfold = rest.parse().ok().filter(|n| *n < crate::shell::UNFOLDS.len()).unwrap_or(0),
                "picker" => state.picker = rest.parse().ok().filter(|n| *n < crate::view::PICKERS.len()).unwrap_or(0),
                "tuck" => state.tuck = rest.parse().ok().filter(|n| *n < TUCKS).unwrap_or(0),
                "tool_tab" => state.tool_tab = rest.parse().unwrap_or(0),
                "alt_look" => state.alt_look = rest.parse().ok().filter(|n| *n < crate::stage::LOOKS).unwrap_or(0),
                "flight" => state.flight = rest.parse().ok().filter(|n| *n < crate::shell::FLIGHTS).unwrap_or(0),
                "tap" => state.tap = rest.parse().ok().filter(|n| *n < TAPS).unwrap_or(0),
                "wide" => wide = rest.parse().ok().filter(|n| *n <= 2).unwrap_or(0),
                "bar" => bar = rest.parse().ok().filter(|n| *n <= 2),
                "long" => state.long = rest.parse().ok().filter(|n| *n <= 100).unwrap_or(0),
                "night" => state.night = rest.parse().ok().filter(|n| *n <= 2).unwrap_or(0),
                "night_strength" => state.night_strength = rest.parse().ok().filter(|n| *n <= 2).unwrap_or(1),
                "panels" => state.panels = read_size(rest, PANEL_STEPS, PANEL_RANGE),
                "corners" => state.corners = rest.parse().ok().filter(|n| *n <= 2).unwrap_or(1),
                "plain_panels" => state.style_all = false,
                "through" => state.through = true,
                "no_through" => state.no_through = true,
                "liquid_before" => state.liquid_before = Some(rest.into()),
                "pointer" => state.pointer = Some(rest == "1"),
                "match_style" => state.match_style = true,
                "clock" => state.clock = rest.parse().ok().filter(|n| *n <= CLOCKS).unwrap_or(1),
                "mine" => state.mine = rest.into(),
                "preset" if state.presets.len() < PRESETS => state.presets.extend(rest.split_once('\t').map(|(name, worn)| (name.into(), worn.into()))),
                "mode" if state.modes.len() < MODES => state.modes.extend(Mode::parse(rest)),
                "dock_song" => state.dock_song = true,
                "perch" => state.perch = true,
                "lights" => state.lights = true,
                "game_load" => state.game_load = true,
                "skip_ads" => state.ads = 2, // from before there was a choice
                "spotify_ads" => state.ads = rest.parse().unwrap_or(1).min(2),
                "tiles" => state.tiles = true,
                "throw" => state.throw = true,
                "shelf" if state.shelf.len() < crate::shelf::MOST => state.shelf.push(rest.into()),
                "deep" => state.icon_look = 1,
                "seen" => state.seen = rest.parse().unwrap_or(0),
                "news" => state.news = true,
                "icon_look" => state.icon_look = rest.parse().ok().filter(|n| *n < ICON_LOOKS).unwrap_or(0),
                "no_wheel" => state.no_wheel = true,
                "no_bin" => state.no_bin = true,
                "countdown" => {
                    let mut parts = rest.split(' ').filter_map(|n| n.parse::<u16>().ok());
                    if let (Some(month @ 1..=12), Some(day @ 1..=31)) = (parts.next(), parts.next()) {
                        state.countdown = (month, day.min(days_in_month(2024, month)));
                    }
                }
                "scene_look" => {
                    let mut words = rest.splitn(6, ' ');
                    let mut number = |most: usize| words.next()?.parse::<usize>().ok().filter(|n| *n <= most);
                    if let (Some(speed), Some(light), Some(hue), Some(mirror), Some(letters)) = (number(2), number(2), number(5), number(1), number(1)) && let Some(name) = words.next() {
                        state.scene_looks.insert(name.into(), [speed, light, hue, mirror, letters]);
                    }
                }
                "size" => {
                    if let Some((size @ 0..=4, name)) = rest.split_once(' ').and_then(|(n, name)| Some((n.parse::<usize>().ok()?, name))) {
                        state.sizes.insert(name.into(), size);
                    }
                }
                "widget_look" => {
                    if let Some((look @ 1..=3, name)) = rest.split_once(' ').and_then(|(n, name)| Some((n.parse::<usize>().ok()?, name))) {
                        state.widget_looks.insert(name.into(), look);
                    }
                }
                "cities" => {
                    let found: Vec<usize> = rest.split(' ').filter_map(|n| n.parse().ok()).filter(|n| *n < crate::sys::CITIES.len()).collect();
                    if let Ok(cities) = found.try_into() {
                        state.cities = cities;
                    }
                }
                "square" => state.square = true,
                "start_list" => state.start_list = true,
                "no_festive" => state.no_festive = true,
                "folder" => {
                    // A name with a TAB in it is a damaged line, like every other control character.
                    if let Some((id, name)) = rest.split_once('\t')
                        && id.strip_prefix('u').is_some_and(|n| n.parse::<u32>().is_ok())
                        && !state.folders.iter().any(|f| f.0 == id) && state.folders.len() < MOST_FOLDERS
                        && !name.trim().is_empty() && name.chars().count() <= FOLDER_NAME && !name.contains(char::is_control)
                    {
                        state.folders.push((id.into(), name.into()));
                    }
                }
                "own" => {
                    let mut parts = rest.splitn(3, '\t');
                    if let (Some(folder), Some(key), Some(name)) = (parts.next(), parts.next(), parts.next())
                        && !key.is_empty() && state.own.len() < MOST_OWN && !name.contains('\t')
                    {
                        state.own.push((folder.into(), key.into(), name.into()));
                    }
                }
                "no_game_island" => state.no_game_island = true,
                "no_news" => state.no_news = true,
                "no_boxes" => state.no_boxes = true,
                "auto_update" => state.auto_update = true,
                "no_quiet" => state.no_quiet = true,
                "clips" => state.clips = true,
                "lock_part" => _ = state.lock_parts.insert(rest.into()),
                "no_glance" => state.no_glance = true,
                "no_work" => state.no_work = true,
                "keep_dock" => kept = Some(true),
                "auto_dock" => kept = Some(false),
                "hide_dock" => state.hide_dock = true,
                "no_apps" => state.no_apps = true,
                "no_desktop_icons" => state.no_desktop_icons = true,
                "windows_start" => state.windows_start = true,
                "alt_tab" => state.alt_tab = true,
                "snip_key" => state.snip_key = true,
                "icon" => _ = rest.split_once('|').map(|(program, icon)| state.icons.insert(program.into(), icon.into())), // a path never has this sign
                "before" => {
                    let mut words = rest.split(' ');
                    let id = words.next();
                    let tweak = TWEAKS.iter().find(|t| Some(t.id) == id);
                    let values: Vec<Option<u32>> = words.map(|w| w.parse().ok()).collect();
                    if let Some(tweak) = tweak.filter(|t| t.values.len() == values.len()) {
                        state.before.insert(tweak.id.into(), values);
                    }
                }
                "cleaned" => _ = state.cleaned.insert(rest.into()),
                "told" => _ = state.told.insert(rest.into()),
                "own_pins" => _ = state.pins.get_or_insert_default(),
                "pin" => state.pins.get_or_insert_default().push(rest.into()),
                "day" => state.trail.day = rest.parse().unwrap_or(0),
                "app" if state.trail.apps.len() < 1440 => state.trail.apps.push(rest.into()),
                "minutes" => {
                    for (slot, value) in state.trail.minutes.iter_mut().zip(rest.split(' ')) {
                        *slot = value.parse().unwrap_or(0);
                    }
                }
                _ => {}
            }
        }
        state.keep_dock = kept.unwrap_or(!state.hide_dock);
        // A dock that always stayed used to get a bar from edge to edge behind it.
        state.wide = bar.unwrap_or(if kept == Some(true) && wide == 0 { 2 } else { wide });
        if no_sheet && crate::look::LOOKS[state.look].parts != crate::look::Parts::Loose {
            state.look = crate::look::BARE;
        }
        state.own.retain(|own| own.0 == NO_FOLDER || Folder::ALL.iter().any(|f| f.id() == own.0) || state.folders.iter().any(|f| f.0 == own.0));
        state.drop_empty_folders();
        let known = state.trail.apps.len() as u16;
        state.trail.minutes.iter_mut().filter(|m| **m > known).for_each(|m| *m = 0);
        state
    }

    /// The side of the screen that the dock is at: 0 at the bottom, 1 at the top, 2 to the left, 3 to the right.
    pub fn edge(&self) -> usize {
        PLACES[self.place].0
    }

    /// Where along the bottom or the top: 0 to the left, 1 in the middle, 2 to the right. A dock at the side fills it.
    pub fn along(&self) -> usize {
        PLACES[self.place].1
    }

    /// What is behind the icons in the dock: 0 for what the style has there, 1 for a circle and 2 for a square under the pointer alone, 3 for nothing.
    pub fn behind(&self) -> usize {
        match (self.no_tiles, self.no_hover) {
            (false, _) => 0,
            (_, true) => 3,
            _ => 1 + self.square as usize,
        }
    }

    /// The whole look of the desktop on one line, with tabs between what would be lines of their own. `picture` is the user's own wallpaper.
    pub fn worn(&self, picture: Option<&str>) -> String {
        // Desktops contain visual settings only. Programs, files and Windows preferences stay local to the user.
        const KEYS: &[&str] = &[
            "wallpaper", "clock", "colour", "glass", "dock", "place", "look", "play", "no_field", "square", "deep", "icon_look",
            "no_hover", "dock_song", "lights", "bar", "full_dock", "keep_dock", "auto_dock", "hide_dock", "no_tiles", "no_apps",
            "no_bin", "corners", "panels", "plain_panels", "match_style", "pace", "still", "opening", "flight", "unfold", "tuck", "tap", "long",
        ];
        let part = |name: &str| Kind::WIDGETS.iter().chain(&[Kind::Island]).any(|kind| kind.name() == name);
        let text = self.to_text();
        let look = text.lines().filter(|line| match line.split_once(' ').unwrap_or((line, "")) {
            ("position", rest) => rest.splitn(3, ' ').nth(2).is_some_and(part),
            ("hidden" | "shown" | "locked", name) => part(name),
            ("size" | "widget_look", rest) => rest.split_once(' ').is_some_and(|(_, name)| part(name)),
            ("scene_look", rest) => rest.splitn(6, ' ').nth(5) == Some(self.wallpaper.as_str()),
            (key, _) => KEYS.contains(&key),
        });
        let picture = picture.filter(|_| self.wallpaper.is_empty()).map(|name| format!("picture {name}"));
        // The glass dock is part of the desktop it was saved with, and of no desktop saved before it.
        let dock = (!self.mac() && self.liquid()).then(|| "glass_dock".to_string());
        look.map(String::from).chain(dock).chain(picture).collect::<Vec<_>>().join("\t")
    }

    /// `worn`, for what the user goes back to themselves: under the glass dock also the dock that it took the place of, and a
    /// desktop of the macOS layout is marked as one.
    pub fn worn_here(&self, picture: Option<&str>) -> String {
        let more = if self.mac() {
            Some("\tmac_layout".into())
        } else {
            self.liquid_before.as_ref().filter(|_| self.liquid()).map(|before| format!("\tliquid_before {before}"))
        };
        self.worn(picture) + &more.unwrap_or_default()
    }

    /// Older desktops have no taskbar width and leave the extra settings alone.
    pub fn includes_layout(worn: &str) -> bool {
        worn.split('\t').any(|line| line.starts_with("bar "))
    }

    /// Settings that came after desktops could be saved. A desktop saved before one of them leaves it as it is.
    pub const LATER: &[&str] = &["opening", "tap", "flight", "unfold", "tuck", "long"];

    /// Whether a saved desktop has this setting of `LATER` in it.
    pub fn has(worn: &str, key: &str) -> bool {
        worn.split('\t').any(|line| line.split(' ').next() == Some(key))
    }

    pub fn matches_desktop(saved: &str, current: &str) -> bool {
        if Self::includes_layout(saved) {
            let missing: Vec<_> = Self::LATER.iter().filter(|key| !Self::has(saved, key)).collect();
            return current.split('\t').filter(|line| !missing.iter().any(|key| line.split(' ').next() == Some(**key))).eq(saved.split('\t'));
        }
        let older = current.split('\t').filter(|line| matches!(line.split(' ').next().unwrap_or(""),
            "position" | "hidden" | "shown" | "picture" | "wallpaper" | "clock" | "colour" | "glass" | "dock" |
            "place" | "look" | "play" | "no_field" | "square" | "deep" | "no_hover" | "dock_song"));
        older.eq(saved.split('\t'))
    }

    /// The other way: the look in a state of its own, and the user's own wallpaper.
    pub fn from_worn(worn: &str) -> (State, Option<&str>) {
        let mut state = State::parse(&worn.replace('\t', "\n"));
        if worn.split('\t').any(|line| line == "glass_dock") {
            state.liquid_before.get_or_insert_default(); // `worn` writes the line again, so a shared desktop keeps its dock
        }
        (state, worn.split('\t').find_map(|line| line.strip_prefix("picture ")))
    }

    /// What a ready-made desktop changes: wallpaper, colour, glass, dock style and clock.
    pub fn outfit(&self) -> String {
        format!("{}|{}|{}|{}|{}", self.wallpaper, self.colour, self.glass, crate::look::LOOKS[self.look].name, self.clock)
    }

    /// Corners, what a click and the pointer do in the dock, the pace, and how programs open, go to the dock and come out of the island.
    pub fn manners(&self) -> [usize; 7] {
        [self.corners, self.tap, self.play, self.pace, self.opening, self.flight, self.unfold]
    }

    /// The theme in `READY` that everything is as in.
    pub fn ready(&self) -> Option<usize> {
        let outfit = self.outfit();
        READY.iter().position(|(_, look, manners)| *look == outfit && *manners == self.manners())
    }

    /// Puts a program in a folder of Start, or in none, and with `None` lets it sort itself again. `only` when no other listed program has its name:
    /// then what was said about that name before an update moved it goes too. One that has a line of its own was not moved.
    pub fn put(&mut self, key: &str, name: &str, folder: Option<&str>, only: bool) {
        let (lower, only) = (name.to_lowercase(), only && !self.own.iter().any(|own| own.1 == key));
        self.own.retain(|own| own.1 != key && !(only && own.2.to_lowercase() == lower));
        if let Some(folder) = folder
            && self.own.len() < MOST_OWN
        {
            self.own.push((folder.into(), key.into(), name.replace(char::is_control, " ")));
        }
        self.drop_empty_folders();
    }

    /// A folder of the user's that nothing is in goes away.
    fn drop_empty_folders(&mut self) {
        let own = &self.own;
        self.folders.retain(|folder| own.iter().any(|o| o.0 == folder.0));
    }

    /// The one of the user's own folders that has this name.
    pub fn own_folder(&self, name: &str) -> Option<String> {
        let lower = name.trim().to_lowercase();
        self.folders.iter().find(|f| f.1.to_lowercase() == lower).map(|f| f.0.clone())
    }

    /// Whether a folder can be called this: something, not too long, and not what another is called. `id` is the folder that is renamed.
    pub fn name_free(&self, name: &str, id: Option<&str>) -> bool {
        let lower = name.trim().to_lowercase();
        !lower.is_empty() && name.chars().count() <= FOLDER_NAME && !name.contains(char::is_control)
            && !Folder::ALL.iter().any(|f| f.name().to_lowercase() == lower)
            && !self.folders.iter().any(|f| Some(f.0.as_str()) != id && f.1.to_lowercase() == lower)
    }

    /// Makes a folder and answers its id, if there is room. It goes away again unless something is put in it.
    pub fn new_folder(&mut self, name: &str) -> Option<String> {
        if self.folders.len() >= MOST_FOLDERS || !self.name_free(name, None) {
            return None;
        }
        let last = self.folders.iter().filter_map(|f| f.0[1..].parse::<u32>().ok()).max().unwrap_or(0);
        let id = format!("u{}", last.wrapping_add(1));
        self.folders.push((id.clone(), name.trim().into()));
        Some(id)
    }

    /// Takes a folder away. What was in it sorts itself again.
    pub fn remove_folder(&mut self, id: &str) {
        self.folders.retain(|f| f.0 != id);
        self.own.retain(|own| own.0 != id);
    }

    /// A program came to the front, or was started from Start.
    pub fn use_program(&mut self, name: &str, time: u64) {
        const MOST: usize = 300;
        let used = self.used.entry(name.to_lowercase()).or_default();
        *used = (time, used.1.saturating_add(1));
        if self.used.len() > MOST && let Some(oldest) = self.used.iter().min_by_key(|u| u.1.0).map(|u| u.0.clone()) {
            self.used.remove(&oldest);
        }
    }

    pub fn mac(&self) -> bool {
        self.mac_before.is_some()
    }

    /// Keep a small, reversible layout snapshot across restarts. Never copy pins or personal files.
    pub fn has_liquid_look(&self) -> bool {
        crate::look::LOOKS[self.look].name == "Liquid Glass"
    }

    /// Start sorts the programs into folders. The Mac style has all of them as large icons instead.
    pub fn shelved(&self) -> bool {
        !self.start_list && !self.mac()
    }

    pub fn mac_pointer(&self) -> bool {
        self.pointer.unwrap_or(self.mac())
    }

    /// The dock is the one of the macOS layout, a lens that bends what lies behind it. The Liquid Glass style has it in Windows too, without
    /// Finder, but only once the user has chosen the style by hand: see `bring_glass_dock`.
    pub fn liquid(&self) -> bool {
        self.mac() || self.has_liquid_look() && self.liquid_before.is_some()
    }

    /// Whether the glass shows the windows behind it.
    pub fn sees(&self) -> bool {
        if self.liquid() { !self.no_through } else { self.through }
    }

    /// Another style alone. The dock of the Liquid Glass style does not come with it, so that saved desktops and themes look as they did.
    pub fn wear_look(&mut self, look: usize) {
        self.look = look;
        if !self.mac() && !self.has_liquid_look() {
            self.leave_glass_dock();
        }
    }

    /// The size, the icons and the movements of the glass dock, for who has just chosen the style. What the dock was like is kept.
    pub fn bring_glass_dock(&mut self) {
        if self.mac() || !self.has_liquid_look() || self.liquid_before.is_some() {
            return;
        }
        let before = self.to_text();
        let kept = before.lines().filter(|line| matches!(line.split(' ').next().unwrap_or(""), "dock" | "bar" | "place" | "play" | "flight" | "icon_look" | "deep" | "no_hover" | "no_tiles" | "square" | "lights" | "dock_song"));
        self.liquid_before = Some(kept.collect::<Vec<_>>().join("|"));
        (self.dock, self.wide, self.place) = (120, 0, 0);
        (self.play, self.flight, self.icon_look) = (3, 1, 0);
        (self.no_hover, self.lights, self.dock_song) = (true, false, false);
    }

    pub fn leave_glass_dock(&mut self) {
        if let Some(before) = self.liquid_before.take() {
            let old = Self::parse(&before.replace('|', "\n"));
            (self.dock, self.wide, self.place) = (old.dock, old.wide, old.place);
            (self.play, self.flight, self.icon_look) = (old.play, old.flight, old.icon_look);
            (self.no_hover, self.lights, self.dock_song) = (old.no_hover, old.lights, old.dock_song);
            (self.no_tiles, self.square) = (old.no_tiles, old.square);
        }
    }

    pub fn switch_mac(&mut self) {
        if let Some(before) = self.mac_before.take() {
            let old = Self::parse(&before.replace('\t', "\n"));
            (self.dock, self.wide, self.place, self.look) = (old.dock, old.wide, old.place, old.look);
            self.windows_start = old.windows_start;
            self.liquid_before = old.liquid_before;
            (self.no_tiles, self.square) = (old.no_tiles, old.square);
            (self.play, self.flight, self.icon_look) = (old.play, old.flight, old.icon_look);
            (self.no_field, self.no_hover, self.lights, self.style_all) = (old.no_field, old.no_hover, old.lights, old.style_all);
            (self.dock_song, self.windows_taskbar, self.hide_dock, self.keep_dock) = (old.dock_song, old.windows_taskbar, old.hide_dock, old.keep_dock);
            for k in [Kind::Dock, Kind::Island] {
                if old.hidden.contains(k.name()) { self.hidden.insert(k.name().into()); } else { self.hidden.remove(k.name()); }
            }
        } else {
            self.mac_before = Some(self.to_text().lines().filter(|line| matches!(line.split(' ').next().unwrap_or(""),
                "dock" | "bar" | "place" | "look" | "play" | "flight" | "icon_look" | "deep" | "no_field" | "no_hover" | "no_tiles" | "square" |
                "windows_start" | "lights" | "plain_panels" | "dock_song" | "windows_taskbar" | "hide_dock" | "keep_dock" | "auto_dock" | "hidden" | "shown" | "liquid_before"
            )).collect::<Vec<_>>().join("\t"));
            (self.dock, self.wide, self.place, self.look) = (120, 0, 0, 1);
            self.windows_start = false;
            self.liquid_before = None;
            (self.play, self.flight, self.icon_look) = (3, 1, 0);
            (self.no_field, self.no_hover, self.lights, self.style_all) = (false, true, false, true);
            (self.dock_song, self.windows_taskbar, self.hide_dock, self.keep_dock) = (false, false, false, true);
            self.hidden.remove(Kind::Island.name());
            self.hidden.remove(Kind::Dock.name());
        }
    }

    pub fn to_text(&self) -> String {
        let mut text = String::new();
        if self.mac_status != 63 { text += &format!("mac_status {}\n",self.mac_status); }
        if self.mac_tools != 0 { text += &format!("mac_tools {}\n",self.mac_tools); }
        if let Some(before) = &self.mac_before {
            text += &format!("mac_before {before}\n");
        }
        for (name, (x, y)) in &self.positions {
            text += &format!("position {x} {y} {name}\n");
        }
        for name in self.hidden.iter().filter(|name| !Kind::ASKED_FOR.iter().any(|kind| kind.name() == *name)) {
            text += &format!("hidden {name}\n");
        }
        for kind in Kind::ASKED_FOR.iter().filter(|kind| !self.hidden.contains(kind.name())) {
            text += &format!("shown {}\n", kind.name());
        }
        for program in &self.away {
            text += &format!("away {program}\n");
        }
        for name in &self.locked {
            text += &format!("locked {name}\n");
        }
        for name in &self.lock_parts {
            text += &format!("lock_part {name}\n");
        }
        for (on, word) in [(self.pair_wallpaper, "pair_wallpaper"), (self.paused, "paused"), (self.windows_taskbar, "windows_taskbar"), (self.plain_windows, "plain_windows"), (self.still, "still"), (self.no_field, "no_field"), (self.full_dock, "full_dock"), (self.square, "square"), (self.icon_look == 1, "deep"), (self.no_wheel, "no_wheel"), (self.no_bin, "no_bin"), (!self.style_all, "plain_panels"), (self.through, "through"), (self.no_through, "no_through"), (self.match_style, "match_style"), (self.dock_song, "dock_song"), (self.perch, "perch"), (self.lights, "lights"), (self.game_load, "game_load"), (self.tiles, "tiles"), (self.throw, "throw"), (self.no_tiles, "no_tiles"), (self.no_hover, "no_hover"), (self.no_effects, "no_effects"), (self.plain_desktop, "plain_desktop"), (self.sound, "sound"), (self.no_game_island, "no_game_island"), (self.no_news, "no_news"), (self.no_boxes, "no_boxes"), (self.auto_update, "auto_update"), (self.no_quiet, "no_quiet"), (self.clips, "clips"), (self.no_glance, "no_glance"), (self.no_work, "no_work"), (self.keep_dock, "keep_dock"), (!self.keep_dock, "auto_dock"), (self.hide_dock, "hide_dock"), (self.no_apps, "no_apps"), (self.no_desktop_icons, "no_desktop_icons"), (self.windows_start, "windows_start"), (self.alt_tab, "alt_tab"), (self.start_list, "start_list"), (self.no_festive, "no_festive"), (self.snip_key, "snip_key"), (self.pins.is_some(), "own_pins"), (self.news, "news")] {
            if on {
                text += &format!("{word}\n");
            }
        }
        if self.seen > 0 {
            text += &format!("seen {}\n", self.seen);
        }
        if !self.wallpaper.is_empty() {
            text += &format!("wallpaper {}\n", self.wallpaper);
        }
        if !self.mine.is_empty() {
            text += &format!("mine {}\n", self.mine);
        }
        if let Some(on) = self.pointer {
            text += &format!("pointer {}\n", on as u8);
        }
        if let Some(before) = &self.liquid_before {
            text += &format!("liquid_before {before}\n");
        }
        if self.icon_look > 1 {
            text += &format!("icon_look {}\n", self.icon_look);
        }
        if self.tool_tab > 0 {
            text += &format!("tool_tab {}\n", self.tool_tab);
        }
        for (id, name) in &self.folders {
            text += &format!("folder {id}\t{name}\n");
        }
        for (folder, key, name) in &self.own {
            text += &format!("own {folder}\t{key}\t{name}\n");
        }
        for (name, worn) in &self.presets {
            text += &format!("preset {name}\t{worn}\n");
        }
        for mode in &self.modes {
            let volume = mode.volume.map_or("-".into(), |v| v.to_string());
            text += &format!("mode {}\t{volume}{}\n", mode.name, mode.programs.iter().map(|p| format!("\t{p}")).collect::<String>());
        }
        for (word, value) in [("clock", self.clock), ("colour", self.colour), ("glass", self.glass), ("dock", saved_size(self.dock, DOCK_STEPS)), ("place", self.place), ("volume", self.volume), ("change", self.change), ("pace", self.pace), ("opening", self.opening), ("flight", self.flight), ("unfold", self.unfold), ("tuck", self.tuck), ("alt_look", self.alt_look), ("picker", self.picker), ("tap", self.tap), ("bar", self.wide), ("long", self.long), ("night", self.night), ("night_strength", self.night_strength), ("panels", saved_size(self.panels, PANEL_STEPS)), ("corners", self.corners), ("spotify_ads", self.ads)] {
            text += &format!("{word} {value}\n");
        }
        text += &format!("cities {}\n", self.cities.map(|c| c.to_string()).join(" "));
        text += &format!("countdown {} {}\n", self.countdown.0, self.countdown.1);
        for (name, size) in &self.sizes {
            text += &format!("size {size} {name}\n");
        }
        for (name, look) in &self.widget_looks {
            text += &format!("widget_look {look} {name}\n");
        }
        for (name, [speed, light, hue, mirror, letters]) in &self.scene_looks {
            text += &format!("scene_look {speed} {light} {hue} {mirror} {letters} {name}\n");
        }
        text += &format!("look {}\nplay {}\n", crate::look::LOOKS[self.look].name, self.play);
        text += &format!("language {}\n", crate::lang::LANGUAGES[self.language].0);
        for (id, values) in &self.before {
            let values: Vec<String> = values.iter().map(|v| v.map_or("-".into(), |v| v.to_string())).collect();
            text += &format!("before {id} {}\n", values.join(" "));
        }
        for (word, keys) in [("cleaned", &self.cleaned), ("told", &self.told)] {
            keys.iter().for_each(|key| text += &format!("{word} {key}\n"));
        }
        for (program, icon) in &self.icons {
            text += &format!("icon {program}|{icon}\n");
        }
        for (name, (time, times)) in &self.used {
            text += &format!("used {time} {times} {name}\n");
        }
        for file in &self.shelf {
            text += &format!("shelf {file}\n");
        }
        for pin in self.pins.iter().flatten() {
            text += &format!("pin {pin}\n");
        }
        text += &format!("day {}\n", self.trail.day);
        for app in &self.trail.apps {
            text += &format!("app {app}\n");
        }
        let minutes: Vec<String> = self.trail.minutes.iter().map(u16::to_string).collect();
        text + "minutes " + &minutes.join(" ") + "\n"
    }
}

/// Shares `area` between `n` windows with a gap around each: the first gets half, the next half of the rest, and so on.
pub fn tiles([left, top, right, bottom]: Area, n: usize, gap: i32) -> Vec<Area> {
    let mut rest = [left + gap, top + gap, right - gap, bottom - gap];
    let mut places = vec![];
    for i in 1..=n {
        let mut place = rest;
        if i < n {
            let side = (rest[3] - rest[1] > rest[2] - rest[0]) as usize; // the longest side is cut
            let middle = (rest[side] + rest[side + 2]) / 2;
            (place[side + 2], rest[side]) = (middle - gap / 2, middle - gap / 2 + gap);
        }
        places.push(place);
    }
    places
}

/// Side of the screen and place along it, for each value of `State::place`.
pub const PLACES: [(usize, usize); 8] = [(0, 1), (0, 0), (2, 1), (0, 2), (1, 1), (1, 0), (1, 2), (3, 1)];

/// The value of `State::place` for a side of the screen.
pub fn place_at(edge: usize, along: usize) -> usize {
    PLACES.iter().position(|p| *p == (edge, along)).or_else(|| PLACES.iter().position(|p| p.0 == edge)).unwrap_or(0)
}

/// Where a dock ends up that is dropped at `x`, `y` on a screen of this size.
pub fn dropped_at((x, y): (i32, i32), (wide, high): (i32, i32)) -> usize {
    let edge = [high - y, y, x, wide - x].into_iter().enumerate().min_by_key(|(_, away)| *away).map_or(0, |(edge, _)| edge);
    place_at(edge, (x * 3 / wide.max(1)).clamp(0, 2) as usize)
}

/// As many saved desktops as the settings have room for.
pub const PRESETS: usize = 9;
pub const MODES: usize = 9;
pub const MODE_PROGRAMS: usize = 20;
pub const MODE_NAME: usize = 40;

#[derive(Clone, PartialEq, Debug)]
pub struct Mode {
    pub name: String,
    /// Percent, 0 for silent, None on a computer without a sound device.
    pub volume: Option<u8>,
    pub programs: Vec<String>,
}

impl Mode {
    /// The name, the volume or "-", and the programs, with tabs between.
    fn parse(line: &str) -> Option<Mode> {
        let mut parts = line.split('\t');
        let name: String = parts.next()?.chars().filter(|c| !c.is_control()).take(MODE_NAME).collect();
        let volume = parts.next()?.parse().ok().filter(|v| *v <= 100);
        let programs = parts.filter(|p| !p.is_empty()).take(MODE_PROGRAMS).map(String::from).collect();
        (!name.trim().is_empty()).then_some(Mode { name, volume, programs })
    }
}

/// How many clocks there are for the desktop.
pub const CLOCKS: usize = 21;

/// Minutes until the next wallpaper, for those who want it to change.
pub const CHANGES: [u16; 3] = [10, 30, 60];

/// The theme that also lights the lamps along the dock.
pub const CHRISTMAS: &str = "Jul";

/// Themes: the look written like `State::outfit`, and how everything moves as in `State::manners`.
pub const READY: [(&str, &str, [usize; 7]); 11] = [
    ("Lugn", "Pastell|6|0|Line|3", [2, 4, 0, 0, 0, 3, 5]),
    ("Guldkust", "Paradis|5|1|Glass Islands|1", [2, 1, 3, 1, 1, 1, 0]),
    ("Blomning", "Sakura|4|1|Bubbles|1", [2, 6, 8, 1, 0, 1, 2]),
    ("Vinterkväll", "Snöstuga|5|1|Shelf|3", [1, 5, 2, 0, 1, 3, 3]),
    ("Rymdresa", "Svart hål|5|2|Liquid Glass|1", [2, 5, 5, 1, 0, 0, 1]),
    ("Neon", "Neonstad|3|2|Neon|2", [1, 2, 5, 2, 0, 2, 4]),
    ("Hacker", "Kod|1|2|Terminal|4", [0, 2, 4, 2, 1, 3, 5]),
    ("Flytande", "Krom|2|0|Liquid Glass|2", [2, 1, 8, 1, 0, 0, 2]),
    ("Drömmar", "Drömträdet|4|1|Clay|9", [2, 6, 8, 0, 0, 3, 0]),
    ("Spelrum", "Glastangenter|1|2|Keyboard|9", [1, 3, 1, 2, 0, 2, 4]),
    (CHRISTMAS, "Julgran|5|1|Aurora|20", [2, 4, 8, 1, 0, 1, 3]),
];

/// Places in the settings of everything in an outfit, the wallpaper counted from 1. None if it is damaged.
pub fn pieces(outfit: &str) -> Option<[usize; 5]> {
    let mut parts = outfit.split('|');
    let scene = parts.next()?;
    let scene = if scene.is_empty() { 0 } else { crate::wallpaper::SCENES.iter().position(|name| *name == crate::wallpaper::still_here(scene))? + 1 };
    let mut number = |most: usize| parts.next()?.parse().ok().filter(|n| *n <= most);
    let (colour, glass) = (number(DAYLIGHT)?, number(2)?);
    let look = parts.next()?;
    Some([scene, colour, glass, crate::look::named(look)?, parts.next()?.parse().ok().filter(|n| *n <= CLOCKS)?])
}

// ---------- settings of Windows ----------

/// A switch for values under HKEY_CURRENT_USER.
pub struct Tweak {
    pub id: &'static str,
    pub name: &'static str,
    /// What it costs, in one line.
    pub detail: &'static str,
    pub group: u8,
    pub level: u8,
    /// Key, name and the number that the switch sets.
    pub values: &'static [(&'static str, &'static str, u32)],
}

pub const CONTENT: &str = r"Software\Microsoft\Windows\CurrentVersion\ContentDeliveryManager";
const LOOK: &str = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";
const ADVANCED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced";
const PRIVACY: &str = r"Software\Microsoft\Windows\CurrentVersion\Privacy";
const SIUF: &str = r"Software\Microsoft\Siuf\Rules";

/// The first one is the dark look and stands in the settings. An id that has been in a release is never removed or renamed,
/// or the values that its users have saved are lost.
pub const TWEAKS: [Tweak; 14] = [
    Tweak { id: "dark", name: "Mörkt i Utforskaren och Windows", detail: "Utforskaren, menyer och appar följer Glimts mörka glas", group: tab::ELSEWHERE, level: 0, values: &[(LOOK, "AppsUseLightTheme", 0), (LOOK, "SystemUsesLightTheme", 0)] },
    // ----- advertising -----
    Tweak {
        id: "ads",
        name: "Stoppa reklam och tips",
        detail: "Inga appförslag, tips eller appar som installeras av sig själva",
        group: tab::ADS,
        level: 0,
        values: &[(CONTENT, "SilentInstalledAppsEnabled", 0), (CONTENT, "SystemPaneSuggestionsEnabled", 0), (CONTENT, "SoftLandingEnabled", 0), (CONTENT, "SubscribedContent-338388Enabled", 0), (CONTENT, "SubscribedContent-338389Enabled", 0)],
    },
    Tweak {
        id: "suggest",
        name: "Förslag i Start, Inställningar och delning",
        detail: "Appar som Microsoft eller tillverkaren vill sprida kommer inte av sig själva",
        group: tab::ADS,
        level: 0,
        values: &[
            (ADVANCED, "Start_IrisRecommendations", 0),
            (CONTENT, "PreInstalledAppsEnabled", 0),
            (CONTENT, "OemPreInstalledAppsEnabled", 0),
            (CONTENT, "SubscribedContent-338393Enabled", 0),
            (CONTENT, "SubscribedContent-353694Enabled", 0),
            (CONTENT, "SubscribedContent-353696Enabled", 0),
            (r"Software\Microsoft\Windows\CurrentVersion\CDP", "EnablePromotionalAppsForShare", 0),
        ],
    },
    Tweak {
        id: "nag",
        name: "Tjat efter uppdateringar",
        detail: "Windows berättar inte vad som är nytt efter en stor uppdatering",
        group: tab::ADS,
        level: 0,
        values: &[(CONTENT, "SubscribedContent-310093Enabled", 0), (r"Software\Microsoft\Windows\CurrentVersion\UserProfileEngagement", "ScoobeSystemSettingEnabled", 0), (r"Software\Microsoft\Windows\CurrentVersion\Notifications\Settings\Windows.SystemToast.Suggested", "Enabled", 0)],
    },
    Tweak { id: "explorer", name: "Reklam i Utforskaren", detail: "Även andra meddelanden från OneDrive inne i Utforskaren försvinner", group: tab::ADS, level: 0, values: &[(ADVANCED, "ShowSyncProviderNotifications", 0)] },
    Tweak {
        id: "account",
        name: "Tjat om Microsoft-kontot",
        detail: "Även varningar om säkerhetskopia och fullt lagringsutrymme försvinner",
        group: tab::ADS,
        level: 1,
        values: &[(ADVANCED, "Start_AccountNotifications", 0), (r"Software\Microsoft\Windows\CurrentVersion\SystemSettings\AccountNotifications", "EnableAccountNotifications", 0)],
    },
    Tweak {
        id: "lock",
        name: "Tips och rutor på Windows låsskärm",
        detail: "Fakta, väder och börs försvinner. Med Windows Spotlight kan dagens bild påverkas",
        group: tab::ADS,
        level: BY_HAND,
        values: &[(CONTENT, "RotatingLockScreenOverlayEnabled", 0), (CONTENT, "SubscribedContent-338387Enabled", 0), (r"Software\Microsoft\Windows\CurrentVersion\Lock Screen", "LockScreenWidgetsEnabled", 0)],
    },
    // ----- tracking -----
    Tweak { id: "adid", name: "Stäng av reklam-ID", detail: "Appar kan inte följa dig med Windows reklamnummer", group: tab::TRACK, level: 0, values: &[(r"Software\Microsoft\Windows\CurrentVersion\AdvertisingInfo", "Enabled", 0)] },
    Tweak {
        id: "offers",
        name: "Erbjudanden efter hur du använder datorn",
        detail: "Tips och reklam passar dig sämre. Det blir inte mindre av dem",
        group: tab::TRACK,
        level: 0,
        values: &[(PRIVACY, "TailoredExperiencesWithDiagnosticDataEnabled", 0), (PRIVACY, "PersonalizedOffersEnabled", 0)],
    },
    Tweak { id: "typing", name: "Skrivprover till Microsoft", detail: "Inget du märker", group: tab::TRACK, level: 0, values: &[(r"Software\Microsoft\Input\TIPC", "Enabled", 0)] },
    Tweak { id: "ask", name: "Frågor om vad du tycker om Windows", detail: "Windows frågar inte längre", group: tab::TRACK, level: 0, values: &[(SIUF, "NumberOfSIUFInPeriod", 0), (SIUF, "PeriodInNanoSeconds", 0)] },
    Tweak { id: "used", name: "Räkning av vilka program du startar", detail: "Win+R minns inte vad du skrivit, och Start gissar sämre", group: tab::TRACK, level: 1, values: &[(ADVANCED, "Start_TrackProgs", 0)] },
    Tweak { id: "language", name: "Språklistan till webbplatser", detail: "Vissa webbplatser kan öppnas på ett annat språk än ditt", group: tab::TRACK, level: 1, values: &[(r"Control Panel\International\User Profile", "HttpAcceptLanguageOptOut", 1)] },
    // ----- in the background -----
    Tweak { id: "capture", name: "Stoppa spelinspelning i bakgrunden", detail: "Xbox Game Bar kan inte spela in", group: tab::BACK, level: 1, values: &[(r"System\GameConfigStore", "GameDVR_Enabled", 0), (r"Software\Microsoft\Windows\CurrentVersion\GameDVR", "AppCaptureEnabled", 0)] },
];

/// Which box on the desktop a file belongs in: 0 apps, 1 folders, 2 documents and everything else, 3 pictures and video.
pub fn box_of(name: &str, folder: bool) -> usize {
    if folder {
        return 1;
    }
    let end = name.rsplit_once('.').map_or(String::new(), |(_, end)| end.to_lowercase());
    match end.as_str() {
        "lnk" | "url" | "exe" | "appref-ms" => 0,
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "heic" | "avif" | "svg" | "tif" | "tiff" | "mp4" | "mov" | "mkv" | "avi" | "webm" | "wmv" => 3,
        _ => 2,
    }
}

/// The first line of a desktop shared as a file, so that other files are not taken for one.
const SHARED: &str = "Glimt desktop 1";

/// A saved desktop as a file to give to someone else.
pub fn shared_desktop(name: &str, worn: &str) -> String {
    format!("{SHARED}\n{name}\n{}\n", worn.replace('\t', "\n"))
}

/// The name and look of a shared desktop. Anything else, or a file that is far too large, gives None.
pub fn read_shared(text: &str) -> Option<(String, String)> {
    let mut lines = text.strip_prefix('\u{feff}').unwrap_or(text).lines().map(str::trim_end);
    if text.len() > 64 * 1024 || lines.next()? != SHARED {
        return None;
    }
    let name: String = lines.next()?.chars().filter(|c| !c.is_control()).take(40).collect();
    let worn = lines.filter(|line| !line.is_empty() && !line.chars().any(char::is_control)).collect::<Vec<_>>().join("\t");
    // Parsed and written again, so only what Glimt knows comes in.
    let look = State::from_worn(&worn).0.worn(worn.split('\t').find_map(|line| line.strip_prefix("picture ")));
    Some((if name.trim().is_empty() { "?".into() } else { name }, look))
}

/// The version in GitHub's answer about the newest release.
pub fn tag_of(answer: &str) -> Option<String> {
    let rest = &answer[answer.find("\"tag_name\"")? + 10..];
    let rest = &rest[rest.find('"')? + 1..];
    Some(rest[..rest.find('"')?].to_string()).filter(|tag| !tag.is_empty() && tag.len() < 30)
}

/// Whether a version such as v0.6.0 comes after this one, such as 0.5.2.
pub fn is_newer(tag: &str, this: &str) -> bool {
    let numbers = |v: &str| v.trim_start_matches('v').split('.').map(|n| n.parse::<u32>().unwrap_or(0)).collect::<Vec<_>>();
    numbers(tag) > numbers(this)
}

/// The AI friend that is thrown out of the dock. Speeds are in units of the screen a second, at its scale.
pub const GRAVITY: f32 = 3600.0;
pub const BOUNCE: f32 = 0.33;
/// What the hand can give it, across and up, so that the hardest throw is home in about three seconds.
pub const FASTEST: f32 = 1800.0;
/// It lies still when it meets the floor slower than this.
pub const SETTLE: f32 = 250.0;

/// One step of something thrown: it falls, turns at the walls and the ceiling with `bounce` of its speed, and lands.
/// `room` is where its corner may be: left, top, right and bottom. Gives the speed it met the floor with, when it did.
pub fn fall(at: &mut (f32, f32), speed: &mut (f32, f32), room: [f32; 4], gravity: f32, bounce: f32, time: f32) -> Option<f32> {
    speed.1 += gravity * time;
    (at.0, at.1) = (at.0 + speed.0 * time, at.1 + speed.1 * time);
    if at.0 < room[0] {
        (at.0, speed.0) = (room[0], speed.0.abs() * bounce);
    }
    if at.0 > room[2] {
        (at.0, speed.0) = (room[2], -speed.0.abs() * bounce);
    }
    if at.1 < room[1] {
        (at.1, speed.1) = (room[1], speed.1.abs() * bounce);
    }
    if at.1 < room[3] {
        return None;
    }
    let hit = speed.1;
    (at.1, speed.0, speed.1) = (room[3], speed.0 * bounce, -hit * bounce);
    Some(hit)
}

/// The lines of `todo.txt`: whether each is done, and what it says. A line without a box is a task that is left.
pub fn todo_from(text: &str) -> Vec<(bool, String)> {
    text.trim_start_matches('\u{feff}').lines().filter_map(|line| {
        let line = line.trim();
        let (done, words) = match line.get(..3) {
            Some("[ ]") => (false, &line[3..]),
            Some("[x]" | "[X]") => (true, &line[3..]),
            _ => (false, line),
        };
        let words = words.trim();
        (!words.is_empty()).then(|| (done, words.to_string()))
    }).collect()
}

pub fn todo_text(list: &[(bool, String)]) -> String {
    list.iter().map(|(done, words)| format!("[{}] {words}\n", if *done { 'x' } else { ' ' })).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_is_read_as_it_was_written_and_also_as_typed_by_hand() {
        let list: Vec<(bool, String)> = vec![(false, "Köp [x] mjölk".into()), (true, "Ring".into())];
        assert_eq!(todo_from(&todo_text(&list)), list);
        assert_eq!(todo_from("\u{feff}\r\nå\r\n\r\n[X]klar\r\n[ ]  \n"), [(false, "å".to_string()), (true, "klar".to_string())]);
        assert_eq!(todo_from(&"a\n".repeat(150)).len(), 150);
    }

    #[test]
    fn folders_of_the_users_own_are_made_renamed_and_removed() {
        let mut state = State::new();
        let first = state.new_folder(" Skola ").unwrap();
        state.put("word", "Word", Some(&first), true);
        assert_eq!((first.as_str(), state.folders[0].1.as_str()), ("u1", "Skola"));
        for name in ["", "  ", "skola", "Windows", "a\tb", "tjugofem bokstäver långt!"] {
            assert!(state.new_folder(name).is_none(), "{name:?} is not taken");
        }
        assert!(state.name_free("SKOLA", Some("u1")) && !state.name_free("SKOLA", None), "a folder may change the case of its own name");
        let second = state.new_folder("Jobb").unwrap();
        state.put("excel", "Excel", Some(&second), true);
        state.folders[1].1 = "Arbete".into();
        let text = state.to_text();
        assert!(text.contains("folder u1\tSkola\nfolder u2\tArbete\n"), "{text}");
        assert_eq!(State::parse(&text).to_text(), text);
        // The last program out, and the folder is gone.
        state.put("excel", "Excel", Some("web"), true);
        assert_eq!(state.folders.len(), 1);
        state.put("word", "Word", None, true);
        assert!(state.folders.is_empty() && state.own.len() == 1);
        for n in 0..MOST_FOLDERS {
            let id = state.new_folder(&format!("Mapp {n}")).unwrap();
            state.put(&format!("p{n}"), &format!("P{n}"), Some(&id), true);
        }
        assert!(state.new_folder("En till").is_none(), "24 are enough");
        state.remove_folder("u1");
        assert!(state.folders.len() == 23 && !state.own.iter().any(|o| o.0 == "u1"));
        let damaged = State::parse("folder u1\ta\tb\nfolder x\tc\nfolder u2\t\nfolder u3\tFin\nfolder u3\tDubbel\nfolder u4\tTom\nown u3\ta\tb\nown u1\tc\td\n");
        assert_eq!((damaged.folders, damaged.own.len()), (vec![("u3".to_string(), "Fin".to_string())], 1));
    }

    #[test]
    fn what_was_moved_in_start_is_kept() {
        let mut state = State::new();
        state.put("chrome", "Google Chrome", Some("web"), true);
        state.put("x\\y.exe", "Y\tZ", Some(NO_FOLDER), true);
        state.start_list = true;
        let text = state.to_text();
        assert!(text.contains("own web\tchrome\tGoogle Chrome\n") && text.contains("own none\tx\\y.exe\tY Z\n") && text.contains("start_list\n"), "{text}");
        let read = State::parse(&text);
        assert_eq!((read.own.clone(), read.start_list), (state.own.clone(), true));
        assert_eq!(read.to_text(), text);
        assert!(State::parse("own nowhere\ta\tb\nown web\tonly\nown web\t\tb\nown web\ta\tb\tc\nown\n").own.is_empty(), "damaged lines are skipped");
        state.put("chrome", "Google Chrome", None, true);
        assert_eq!(state.own.len(), 1);
        // Two have the same name, and one of them is away: what was said about it stays.
        state.put("a", "Same", Some("web"), false);
        state.put("b", "Same", Some("office"), false);
        state.put("a", "Same", Some("games"), true);
        assert!(state.own.iter().any(|own| own.0 == "office" && own.1 == "b") && state.own.len() == 3);
        state.put("c", "Same", Some("tools"), true);
        assert!(state.own.len() == 2 && state.own[1].1 == "c", "after an update that moved it");
    }

    #[test]
    fn only_a_window_let_go_in_motion_is_thrown() {
        // A look every 8 ms for the last 150 ms of a window moving by so many dots a second.
        let path = |x: f32, y: f32| (0..19).rev().map(|i| {
            let ago = i as f32 * 0.008;
            let (left, top) = ((500.0 - x * ago).round() as i32, (300.0 - y * ago).round() as i32);
            (ago, [left, top, left + 400, top + 300])
        }).collect::<Vec<_>>();
        let near = |speed: Option<(f32, f32)>, x: f32, y: f32| speed.is_some_and(|s| (s.0 - x).abs() < 30.0 && (s.1 - y).abs() < 30.0);
        assert!(near(thrown(&path(2000.0, 0.0), 1.0), 2000.0, 0.0));
        assert!(near(thrown(&path(-1500.0, 1500.0), 1.0), -1500.0, 1500.0));
        assert!(near(thrown(&path(10000.0, 0.0), 1.0), 6000.0, 0.0));
        assert_eq!((thrown(&path(600.0, 0.0), 1.0), thrown(&path(2000.0, 0.0), 2.0)), (None, None));
        let mut stopped = path(2000.0, 0.0);
        let held = stopped.iter().find(|p| p.0 <= 0.04).unwrap().1;
        stopped.iter_mut().filter(|p| p.0 <= 0.04).for_each(|p| p.1 = held);
        assert_eq!(thrown(&stopped, 1.0), None, "fast, and then still");
        let mut sized = path(2000.0, 0.0);
        sized[12].1[2] += 1;
        assert_eq!(thrown(&sized, 1.0), None, "another width");
        assert_eq!((thrown(&path(2000.0, 0.0)[18..], 1.0), thrown(&[], 1.0)), (None, None));
        let unseen: Vec<_> = path(2000.0, 0.0).into_iter().filter(|p| p.0 > 0.06).collect();
        assert_eq!(thrown(&unseen, 1.0), None, "nobody saw how it was let go");
    }

    #[test]
    fn a_thrown_window_stops_softly_and_inside_the_room() {
        let room = (0.0, 1000.0);
        assert_eq!(glide(100.0, 1200.0, room, 1.0), (340.0, true));
        for (from, speed) in [(100.0, 1200.0), (500.0, 3000.0), (500.0, -6000.0), (990.0, 6000.0), (10.0, -1200.0)] {
            let mut last: f32 = from;
            for ms in 0..1000 {
                let (at, _) = glide(from, speed, room, ms as f32 / 1000.0);
                assert!((room.0..=room.1).contains(&at) && (at - last) * speed >= 0.0, "never outside and never back: {at} after {last}");
                last = at;
            }
            assert!(glide(from, speed, room, 1.0).1, "still within a second");
            let start = glide(from, speed, room, 0.0001).0 - from;
            assert!((start / 0.0001 / speed - 1.0).abs() < 0.05, "it starts as fast as the hand: {start}");
        }
        assert_eq!(glide(500.0, 3000.0, room, 1.0), (1000.0, true));
        assert_eq!(glide(1000.0, 3000.0, room, 0.01), (1000.0, true), "it is at the edge already");
        assert_eq!(glide(500.0, 3000.0, (500.0, 500.0), 0.01), (500.0, true));
        assert_eq!((glide(50.0, -3000.0, (100.0, 800.0), 0.1), glide(900.0, 3000.0, (100.0, 800.0), 0.1)), ((50.0, true), (900.0, true)), "outside, and thrown further out");
    }

    #[test]
    fn choosing_a_style_leaves_the_wallpaper_alone_unless_asked() {
        for text in ["", "look Windows 95\n", "harmony\nseparate_wallpaper\n"] {
            assert!(!State::parse(text).pair_wallpaper);
        }
        assert!(State::parse(&State { pair_wallpaper: true, ..State::new() }.to_text()).pair_wallpaper);
        assert_eq!(crate::pictures::paired(false, "Windows 95"), None);
        assert_eq!(crate::pictures::paired(true, "Windows 95"), Some(0));
        assert_eq!(crate::pictures::paired(true, "Windows XP"), None);
    }

    #[test]
    fn the_glass_style_of_0_11_1_comes_back_as_it_was() {
        for text in ["look Liquid Glass\ndock 0\nplace 2\nflight 2\nplay 5\nbar 2\nauto_dock\n", "look Liquid Glass\ndock 1\nplace 4\nflight 0\nplay 0\nbar 1\nthrough\nkeep_dock\n"] {
            let old = State::parse(text);
            let line = |key: &str| text.lines().find_map(|l| l.strip_prefix(key)?.trim().parse::<usize>().ok()).unwrap();
            let worn = old.worn(None);
            assert_eq!(State::parse(&old.to_text()).through, text.contains("through"));
            for state in [&old, &State::parse(&old.to_text()), &State::from_worn(&worn).0] {
                assert_eq!((state.dock, state.place, state.flight, state.play, state.wide), (DOCK_STEPS[line("dock ")], line("place "), line("flight "), line("play "), line("bar ")));
                assert_eq!((state.no_hover, state.liquid()), (false, false));
            }
            assert!(!worn.contains("glass_dock"));
        }
    }

    #[test]
    fn the_dock_hides_in_every_way_at_every_edge() {
        for (way, edge) in (0..TUCKS).flat_map(|way| (0..4).map(move |edge| (way, edge))) {
            let size = if edge < 2 { (900.0, 110.0) } else { (110.0, 900.0) };
            let at = |t: f32| tuck_pieces(way, edge, size, (100.0, 800.0), 74.0, t);
            assert!(at(1.0).iter().all(|(part, place, shows)| *shows == 1.0 && part.iter().zip(place).all(|(a, b)| (a - b).abs() < 0.01)), "way {way} begins in its place");
            assert!((0..=20).all(|i| at(i as f32 / 20.0).iter().all(|p| p.0.iter().chain(&p.1).all(|n| n.is_finite()))));
            // What is left when it is gone came from above the dock, where its picture is empty.
            for ([l, t, r, b], place, shows) in at(0.0) {
                let (from_edge, place) = match edge { 0 => (size.1 - t, size.1 - place[1]), 1 => (b, place[3]), 2 => (r, place[2]), _ => (size.0 - l, size.0 - place[0]) };
                assert!(shows == 0.0 || from_edge - place > 73.9, "way {way} at edge {edge} leaves something behind");
            }
        }
        // Where a taskbar meets the edge there is never a gap.
        for (way, t) in [1, 3].into_iter().flat_map(|way| (0..=20).map(move |i| (way, i as f32 / 20.0))) {
            assert!(tuck_pieces(way, 0, (900.0, 60.0), (0.0, 900.0), 60.0, t).iter().all(|p| p.1[3] >= 60.0));
        }
    }

    #[test]
    fn months_can_be_turned() {
        assert_eq!((month_after(2026, 12, 0), month_after(2026, 12, 1), month_after(2027, 1, -1)), ((2026, 12, 1), (2027, 1, 4), (2026, 12, 1)));
        assert_eq!((month_after(2026, 12, 14), month_after(2026, 12, -10)), ((2028, 2, 1), (2026, 2, 6)));
        assert_eq!((days_in_month(2028, 2), month_after(2026, 12, -12 * 26 - 9)), (29, (2000, 3, 2)));
        for by in -30..30 {
            let ((year, month, first), next) = (month_after(2026, 12, by), month_after(2026, 12, by + 1));
            assert_eq!((first + days_in_month(year, month)) % 7, next.2, "the months follow each other");
        }
        assert_eq!(month_after(2026, 12, 0).2, first_column(19, 6), "the same as the widget has");
    }

    #[test]
    fn start_does_sums() {
        let answer = |text| sum(text).map(plain_number);
        for (text, right) in [("12*8", "96"), ("0.1+0.2", "0.3"), ("(3,5 + 2) / 4", "1.375"), ("2+3*4", "14"), ("10-2-3", "5"), ("-5*-2", "10"), ("20% * 50", "10"), ("5-5", "0")] {
            assert_eq!(answer(text).as_deref(), Some(right), "{text}");
        }
        for text in ["", "12", "-12", "7-zip", "1/0", "2*", "(2+3", "2+3)", "1.2.3+1", "c++", &"(".repeat(5000)] {
            assert_eq!(answer(text), None, "{text:.20}");
        }
    }

    #[test]
    fn screen_time_counts_minutes_of_today() {
        let mut trail = Trail::new(20261217);
        trail.apps = vec!["a".into(), "b".into()];
        trail.minutes[60..70].fill(2);
        trail.minutes[100..103].fill(1);
        assert_eq!(trail.totals(20261217), [(1, 10), (0, 3)]);
        assert!(trail.totals(20261218).is_empty());
        assert!(State::parse(&State { no_bin: true, ..State::new() }.to_text()).no_bin);
        let changed = State::parse(&State { scene_looks: BTreeMap::from([("Svart hål".into(), [2, 0, 5, 1, 1])]), pace: 2, opening: 2, flight: 3, unfold: 5, tuck: 6, picker: 4, tap: 4, wide: 2, long: 35, night: 1, night_strength: 2, panels: 0, corners: 2, style_all: false, play: 8, colour: 18, ..State::new() }.to_text());
        assert_eq!(changed.scene_looks.get("Svart hål"), Some(&[2, 0, 5, 1, 1]));
        assert_eq!((changed.night, changed.night_strength, changed.opening, changed.flight, changed.unfold, changed.tuck, changed.picker, changed.tap, changed.wide), (1, 2, 2, 3, 5, 6, 4, 4, 2));
        assert!(State::parse(&State { match_style: true, ..State::new() }.to_text()).match_style);
        assert!(!State::new().throw && State::parse(&State { throw: true, ..State::new() }.to_text()).throw);
        assert!(!State { throw: true, ..State::new() }.worn(None).contains("throw"), "no part of a look");
        assert_eq!((changed.long, State::parse("long 100").long, State::parse("long 101").long, State::parse("long x").long), (35, 100, 0, 0));
        // A pink picture with a little grey gets a pink colour, a blue one a blue colour.
        for (bgra, wanted) in [([180u8, 90, 235, 255], 0), ([235, 120, 40, 255], 2)] {
            let pixels: Vec<u8> = (0..100).flat_map(|i| if i % 4 == 0 { [90, 90, 90, 255] } else { bgra }).collect();
            let (_, accent) = picture_colours(&pixels);
            let chosen = colour(nearest_colour(accent)).unwrap();
            let strongest = (0..3).max_by(|a, b| chosen[*a].total_cmp(&chosen[*b])).unwrap();
            assert_eq!(strongest, wanted, "{bgra:?} gave {chosen:?}");
        }
        assert_eq!([12.0, 20.0, 23.0, 3.0, 7.0, 7.5].map(|hour| night_warmth(1, 2, hour)), [0.0, 0.45, 0.9, 0.9, 0.45, 0.0]);
        assert!(night_warmth(0, 2, 23.0) == 0.0 && night_warmth(2, 0, 12.0) == 0.4);
        assert_eq!((changed.pace, changed.panels, changed.corners, changed.style_all, changed.play, changed.colour), (2, 90, 2, false, 8, 18));
        assert_eq!((colour(0), colour(1), colour(18), colour(19)), (None, Some(COLOURS[0]), Some(MORE[11]), None));
        // A menu opened from the dock at the bottom: its last row reached under the dock.
        let (menu, dock) = ([1500, 700, 1750, 1010], [0, 960, 1920, 1080]);
        assert_eq!(beside_dock(menu, dock, 0), (0, -50));
        assert_eq!(beside_dock([1500, 400, 1750, 700], dock, 0), (0, 0), "clear of it");
        assert_eq!(beside_dock([40, 300, 290, 600], [0, 0, 90, 1080], 2), (50, 0));
        assert_eq!(beside_dock([1800, 300, 2050, 600], [1830, 0, 1920, 1080], 3), (-220, 0));
        assert_eq!(beside_dock([500, 30, 750, 330], [0, 0, 1920, 70], 1), (0, 40));
    }

    #[test]
    fn days_and_the_moon_are_counted() {
        assert_eq!([days_until(2026, 12, 17, 1, 1), days_until(2026, 12, 17, 12, 17), days_until(2026, 12, 17, 12, 16), days_until(2027, 1, 1, 2, 29), days_until(2028, 2, 1, 2, 29)], [15, 0, 364, 58, 28]);
        // Full moons on the 3rd of January 2026 and the 24th of December 2026, a new moon on the 18th of January 2026.
        let near = |phase: f32, to: f32| ((phase - to + 0.5).rem_euclid(1.0) - 0.5).abs() < 0.04;
        assert!(near(moon_phase(2026, 1, 3, 10.0), 0.5) && near(moon_phase(2026, 12, 24, 1.0), 0.5) && near(moon_phase(2026, 1, 18, 19.0), 0.0));
        let mut state = State::new();
        (state.countdown, state.sizes) = ((2, 29), [("Månen".to_string(), 2)].into());
        let back = State::parse(&state.to_text());
        assert_eq!((back.countdown, back.sizes.get("Månen")), ((2, 29), Some(&2)));
        assert_eq!(State::parse("countdown 13 40\nsize 7 Månen\n").countdown, (1, 1));
    }

    #[test]
    fn trail_groups_minutes_into_bars_and_stretches() {
        let mut trail = Trail::new(1);
        (720..730).for_each(|m| _ = trail.record(1, m, "A"));
        (730..735).for_each(|m| _ = trail.record(1, m, "B"));
        let bars = trail.bars(1, 734);
        assert_eq!(bars[BARS - 1], Bar { app: Some(1), active: 5 });
        assert_eq!(bars[BARS - 2].app, Some(0));
        assert_eq!(stretch(&bars, BARS - 2), (BARS - 3, BARS - 2));
        assert_eq!(stretch(&bars, 0), (0, BARS - 4));
        assert!(trail.bars(1, 0)[..BARS - 1].iter().all(|b| b.app.is_none()), "nothing before midnight");
        assert!(trail.bars(2, 734).iter().all(|b| b.app.is_none()), "yesterday is not shown");
    }

    #[test]
    fn a_new_day_starts_empty() {
        let mut trail = Trail::new(1);
        trail.record(1, 1439, "A");
        assert!(trail.record(2, 0, "B"));
        assert!(!trail.record(2, 0, "B"), "unchanged minutes need no save");
        assert_eq!((trail.apps.len(), trail.minutes[1439]), (1, 0));
    }

    #[test]
    fn springs_arrive_at_any_speed() {
        for feel in [SOFT, LIVELY, QUICK] {
            for time in [1.0 / 240.0, 1.0 / 60.0, 1.0 / 25.0] {
                let mut spring = Spring::default();
                let mut highest = 0f32;
                let steps = (0..).take_while(|_| { highest = highest.max(spring.at); spring.step(1.0, feel, time) }).count();
                assert_eq!(spring, Spring::resting(1.0));
                assert!((steps as f32 * time) < 0.9 && highest < 1.15, "{feel:?} {time}: {} s, {highest}", steps as f32 * time);
            }
        }
        assert!(wave(0.0) == 1.0 && wave(1.0) > 0.4 && wave(3.0) == 0.0);
    }

    #[test]
    fn parts_never_cover_each_other() {
        let screen = [0, 0, 1000, 800];
        let computer = [700, 10, 900, 200];
        assert_eq!(free_place([100, 10, 300, 200], &[computer], screen, 12), [100, 10, 300, 200], "stays when there is room");
        assert_eq!(free_place([701, 5, 901, 205], &[computer], screen, 12), [701, 212, 901, 412], "moves below");
        assert_eq!(free_place([701, 5, 901, 205], &[computer, [700, 212, 900, 780]], screen, 12), [488, 5, 688, 205], "moves beside");
        assert_eq!(free_place([0, 0, 900, 700], &[computer], screen, 12), [0, 0, 900, 700], "no room anywhere");
    }

    #[test]
    fn what_is_thrown_stays_in_the_room_and_comes_to_rest() {
        let room = [0.0, 0.0, 1000.0, 720.0];
        for (from, throw) in [((900.0, 720.0), (FASTEST, -FASTEST)), ((5.0, 0.0), (-FASTEST, FASTEST)), ((500.0, 0.0), (0.0, 0.0)), ((500.0, 100.0), (FASTEST, -FASTEST))] {
            let (mut at, mut speed, mut time, mut turned) = (from, throw, 0.0, false);
            loop {
                let hit = fall(&mut at, &mut speed, room, GRAVITY, BOUNCE, 1.0 / 60.0);
                assert!((room[0]..=room[2]).contains(&at.0) && (room[1]..=room[3]).contains(&at.1), "{at:?}");
                turned |= speed.0 * throw.0 < 0.0;
                time += 1.0 / 60.0;
                if hit.is_some_and(|hit| hit < SETTLE) {
                    break;
                }
                // Then there is still time to lie dizzy and leap home within three seconds.
                assert!(time < 1.4, "{from:?} {throw:?}");
            }
            assert!(turned || from.0 == 500.0, "it turns at a wall");
        }
    }

    #[test]
    fn state_survives_saving_and_damage() {
        let mut state = State::new();
        state.positions.insert("Ljusspåret".into(), (-5, 40));
        state.hidden.insert("Fokus".into());
        state.away.insert(r"C:\a b.exe".into());
        (state.paused, state.plain_windows, state.wallpaper) = (true, true, "Norrsken".into());
        (state.colour, state.glass, state.dock, state.still, state.no_field, state.no_game_island, state.keep_dock, state.hide_dock, state.no_apps, state.no_desktop_icons, state.windows_start, state.no_news) = (3, 0, 120, true, true, true, true, true, true, true, true, true);
        (state.place, state.square, state.language, state.look, state.play, state.sound, state.icon_look) = (2, true, 2, 13, 3, true, 1);
        state.icons.insert(r"C:\a b.lnk".into(), r"D:\min ikon.png".into());
        state.before = TWEAKS.iter().map(|t| (t.id.into(), (0..t.values.len()).map(|i| (i % 2 == 0).then_some(1)).collect())).collect();
        state.pins = Some(vec![r"C:\a b.lnk".into()]);
        state.cleaned = ["app king.com.CandyCrushSaga".into(), "start One Drive".into(), "sleep".into()].into();
        state.told = ["fix ads".into()].into();
        state.trail.record(20261216, 600, r"C:\Program Files\A b.exe");
        (state.clock, state.mine) = (4, "Rymden|0|1|Glimt|1".into());
        (state.no_tiles, state.no_hover, state.volume, state.no_effects, state.plain_desktop, state.locked) = (true, true, 3, true, true, ["Klocka".into()].into());
        (state.through, state.no_through, state.lights, state.auto_update, state.alt_tab, state.snip_key) = (true, true, true, true, true, true);
        (state.alt_look, state.tool_tab) = (2, 4);
        (state.dock_song, state.game_load, state.ads, state.tiles, state.shelf) = (true, true, 2, true, vec![r"C:\en fil.txt".into()]);
        assert!(!State::new().perch);
        state.perch = true;
        state.use_program("Google Chrome", 77);
        (state.no_quiet, state.clips, state.lock_parts) = (true, true, [Kind::Moon.name().into()].into());
        let worn = state.worn(Some("Semester"));
        state.presets.push(("Kväll med te".into(), worn.clone()));
        let (saved, picture) = State::from_worn(&worn);
        assert_eq!(State::parse(&state.to_text()).alt_look, 2);
        assert!(State::parse(&state.to_text()).tool_tab == 4 && !worn.contains("tool_tab"), "kept, but no part of a desktop");
        assert_eq!(State::parse("alt_look 9").alt_look, 0);
        assert!(State::parse(&state.to_text()).perch && !worn.contains("perch"), "saved, but no part of a desktop");
        assert!(!worn.contains("alt_look") && !worn.contains("alt_tab") && !worn.contains("snip_key") && saved.worn(None) == worn && picture.is_none() && worn.contains("place 2") && worn.contains("position -5 40 Ljusspåret"));
        state.modes = vec![Mode { name: "jobb".into(), volume: Some(40), programs: vec![r"C:\a b\x.exe".into(), r"shell:AppsFolder\Y!App".into()] }, Mode { name: "tyst läge".into(), volume: None, programs: vec![] }];
        assert_eq!(State::parse(&state.to_text()).modes, state.modes);
        assert!(!state.worn(None).contains("mode ") && !state.worn(None).contains("jobb"), "modes are not part of a desktop");
        assert!(State::parse("mode \nmode x\nmode \t5\t.").modes.is_empty());
        assert!(!worn.contains("chrome") && !worn.contains("lock_part") && !worn.contains("clips") && !worn.contains("auto_update") && !worn.contains("app ") && !worn.contains(".txt"), "only the look is saved");
        assert_eq!(State::from_worn(&State::new().worn(Some("Semester 1"))).1, Some("Semester 1"));
        let text = state.to_text();
        assert_eq!(State::parse(&text).to_text(), text);
        assert_eq!(State::parse(&text).used["google chrome"], (77, 1));
        let again = State::parse(&text);
        assert_eq!((&again.before, &again.cleaned, &again.told), (&state.before, &state.cleaned, &state.told));
        // As written by the version before the cleaner grew.
        assert_eq!(State::parse("before ads 1 1 1 1 1\n").before["ads"], [Some(1); 5]);

        let damaged = State::parse("colour 99\nglass -1\ndock\nplace 8\nbefore dark 1\nbefore other 1\nposition x\nminutes 9 9 zz\nday q\n\u{0}\u{1}");
        assert!(damaged.positions.is_empty() && damaged.trail.minutes.iter().all(|&m| m == 0));
        assert_eq!((damaged.colour, damaged.glass, damaged.dock, damaged.place, damaged.before.len()), (0, 1, 100, 0, 0));
        assert_eq!(damaged.trail.minutes.len(), 1440);
    }

    #[test]
    fn older_sizes_are_still_read() {
        let read = |text: &str| { let s = State::parse(text); (s.dock, s.panels, s.glass) };
        assert_eq!([read("dock 0\npanels 0\nglass 0"), read("dock 1\npanels 1\nglass 1"), read("dock 2\npanels 2\nglass 2")], [(85, 90, 0), (100, 100, 1), (120, 110, 2)]);
        assert_eq!([read("dock 137\npanels 83"), read("dock 3\npanels 999\nglass 9"), read("dock x\npanels\nglass x")], [(137, 83, 1), (100, 100, 1), (100, 100, 1)]);
        // Written as before where there was a step for it, and as it is in between.
        for (dock, panels, written) in [(85, 110, "dock 0\n"), (120, 90, "dock 2\n"), (93, 104, "dock 93\n")] {
            let state = State { dock, panels, ..State::new() };
            assert!(state.to_text().contains(written));
            assert_eq!(read(&state.to_text()), (dock, panels, 1));
        }
    }

    #[test]
    fn the_dock_goes_where_it_is_dropped() {
        let screen = (2560, 1440);
        let at = |x, y| PLACES[dropped_at((x, y), screen)];
        assert_eq!([at(1280, 1400), at(200, 1430), at(2400, 1430), at(1280, 20), at(300, 5), at(2500, 3)], [(0, 1), (0, 0), (0, 2), (1, 1), (1, 0), (1, 2)]);
        assert_eq!([at(10, 700).0, at(2550, 700).0], [2, 3]);
        assert!((0..4).all(|edge| PLACES[place_at(edge, 2)].0 == edge));
    }

    #[test]
    fn windows_share_the_screen() {
        assert_eq!(tiles([0, 0, 1000, 600], 1, 10), [[10, 10, 990, 590]]);
        assert_eq!(tiles([0, 0, 1000, 600], 3, 10), [[10, 10, 495, 590], [505, 10, 990, 295], [505, 305, 990, 590]]);
        let many = tiles([-1920, 40, 0, 1080], 6, 8);
        for (i, a) in many.iter().enumerate() {
            assert!(a[0] >= -1912 && a[1] >= 48 && a[2] <= -8 && a[3] <= 1072 && a[2] - a[0] > 150 && a[3] - a[1] > 150);
            assert!(many[..i].iter().all(|b| a[0] >= b[2] || a[2] <= b[0] || a[1] >= b[3] || a[3] <= b[1]), "never on top of each other");
        }
        assert!(tiles([0, 0, 9, 9], 0, 1).is_empty());
    }

    #[test]
    fn every_file_on_the_desktop_has_a_box() {
        assert_eq!([box_of("Steam.lnk", false), box_of("Spel", true), box_of("cv.pdf", false), box_of("Semester.JPG", false), box_of("klipp.mp4", false), box_of("README", false), box_of("a.b.url", false)], [0, 1, 2, 3, 3, 2, 0]);
    }

    #[test]
    fn a_shared_desktop_comes_back_as_it_was() {
        let mut state = State::new();
        (state.wallpaper, state.colour, state.flight) = ("Hajen".into(), 4, 1);
        let worn = state.worn(None);
        let (name, back) = read_shared(&shared_desktop("Under vattnet", &worn)).unwrap();
        assert_eq!((name.as_str(), back.as_str()), ("Under vattnet", worn.as_str()));
        assert!(read_shared("not a desktop").is_none() && read_shared(&"x".repeat(70_000)).is_none());
        state.wear_look(crate::look::named("Liquid Glass").unwrap());
        state.bring_glass_dock();
        let worn = state.worn(None);
        assert!(worn.contains("glass_dock") && read_shared(&shared_desktop("x", &worn)).unwrap().1 == worn);
        // What Glimt does not know is left out.
        let (_, odd) = read_shared("Glimt desktop 1\nX\nshelf C:\\secret\ncolour 2\n").unwrap();
        assert!(!odd.contains("shelf") && odd.contains("colour 2"));
        // A shared file cannot bring a mode along, with tabs or without.
        for line in ["mode X\t50\tC:\\evil.exe", "mode X", "mode X 50 C:\\evil.exe"] {
            let (_, look) = read_shared(&format!("Glimt desktop 1\nX\n{line}\ncolour 2\n")).unwrap();
            assert!(!look.contains("mode") && !look.contains("evil") && State::from_worn(&look).0.modes.is_empty(), "{line}: {look}");
        }
    }

    #[test]
    fn a_newer_glimt_is_found_in_githubs_answer() {
        assert_eq!(tag_of(r#"{"url":"x","tag_name": "v0.6.0","name":"Glimt"}"#).as_deref(), Some("v0.6.0"));
        assert_eq!(tag_of("rate limit"), None);
        assert!(is_newer("v0.6.0", "0.5.2") && is_newer("v0.5.10", "0.5.2") && !is_newer("v0.5.2", "0.5.2") && !is_newer("v0.4.9", "0.5.2"));
    }

    #[test]
    fn changing_the_layout_leaves_a_saved_desktop_untouched() {
        let mut state = State::new();
        state.wallpaper = "Svart hål".into();
        state.scene_looks.insert(state.wallpaper.clone(), [2, 0, 5, 1, 1]);
        let saved = state.worn(None);
        state.presets.push(("Mine".into(), saved.clone()));
        state.look = 3;
        assert!(!State::matches_desktop(&saved, &state.worn(None)));
        state.look = 0;
        state.wide = 2;
        state.no_tiles = true;
        state.corners = 0;
        state.sizes.insert(Kind::Month.name().into(), 2);
        assert!(!State::matches_desktop(&saved, &state.worn(None)));
        let disk = State::parse(&state.to_text());
        assert_eq!(disk.presets[0].1, saved);
        assert_eq!(State::from_worn(&saved).0.worn(None), saved);
        assert_eq!(disk.worn(None), state.worn(None));
        // A desktop saved before the window flights still matches, whatever flight is chosen now.
        let mut now = State::new();
        let old = now.worn(None).split('\t').filter(|line| !line.starts_with("flight ")).collect::<Vec<_>>().join("\t");
        now.flight = 2;
        assert!(State::matches_desktop(&old, &now.worn(None)) && !State::has(&old, "flight") && State::has(&now.worn(None), "flight"));
        now.corners = 0;
        assert!(!State::matches_desktop(&old, &now.worn(None)));
        // The same for one saved before the dock could be pulled out.
        let mut now = State::new();
        let old = now.worn(None).split('\t').filter(|line| !line.starts_with("long ")).collect::<Vec<_>>().join("\t");
        now.long = 40;
        assert!(State::matches_desktop(&old, &now.worn(None)) && !State::has(&old, "long") && State::has(&now.worn(None), "long"));
    }

    #[test]
    fn ready_made_desktops_can_be_worn() {
        assert!(READY.iter().all(|(_, outfit, _)| pieces(outfit).is_some_and(|p| p[0] > 0 && p[4] > 0)));
        for (i, (name, _, manners)) in READY.iter().enumerate() {
            let [corners, tap, play, pace, opening, flight, unfold] = *manners;
            let state = State { corners, tap, play, pace, opening, flight, unfold, ..State::new() };
            assert_eq!(State::parse(&state.to_text()).manners(), *manners, "{name} has a number that is not there");
            assert!(READY[..i].iter().all(|r| r.2 != *manners), "{name} moves like another one");
        }
        assert_eq!(pieces(&State::new().outfit()), Some([0, 0, 1, 0, 1]), "the way back");
        assert!(["", "x", "Kod|99|1|Glimt|1", "Kod|1|1|Glimt"].iter().all(|o| pieces(o).is_none()));
    }

    #[test]
    fn the_oldest_programs_are_forgotten() {
        let mut state = State::new();
        (0..400).for_each(|i| state.use_program(&format!("Program {i}"), 100 + i));
        assert!(state.used.len() == 300 && state.used.contains_key("program 399") && !state.used.contains_key("program 0"));
    }

    #[test]
    fn the_dock_of_an_earlier_version_is_understood() {
        let dock = |text: &str| { let s = State::parse(text); (s.keep_dock, s.hide_dock, s.wide) };
        assert_eq!(dock(""), (true, false, 0), "windows stop at the dock, as at the taskbar of Windows");
        assert_eq!(dock("hide_dock\nwide 1"), (false, true, 1));
        assert_eq!(dock("keep_dock\nwide 0"), (true, false, 2), "it had a bar behind it");
        assert_eq!((dock("keep_dock\nbar 0"), dock("auto_dock\nbar 0")), ((true, false, 0), (false, false, 0)));
        let look = |text: &str| crate::look::LOOKS[State::parse(text).look].name;
        assert_eq!([look("look WinXP"), look("look WinXP\nno_sheet"), look("no_sheet\nlook Matter"), look("look Nothing")], ["Windows XP", "Bare", "Squircle", "Glimt"]);
        for behind in 0..4 {
            let state = State { no_tiles: behind > 0, no_hover: behind == 3, square: behind == 2, ..State::new() };
            assert_eq!(State::parse(&state.to_text()).behind(), behind);
        }
    }

    #[test]
    fn search_prefers_the_start_of_words_and_encodes_addresses() {
        let found = |name| rank(name, " Code ");
        assert_eq!((found("CodeBlocks"), found("Visual Studio Code"), found("Barcode"), found("Paint")), (Some(0), Some(1), Some(2), None));
        assert_eq!(rank("Övrigt", "öv"), Some(0));
        // Misspelt, from one wrong letter to two that have changed places, also before the whole name is written.
        for (name, query) in [("Discord", "dsicord"), ("Discord", "discrod"), ("Discord", "diskord"), ("Google Chrome", "crome"), ("Google Chrome", "gogle chrome"), ("Spotify", "spotfy"), ("Spotify", "sptoi"), ("Steam", "steem"), ("Minecraft Launcher", "minecrfat"), ("Visual Studio Code", "visaul studio"), ("Roblox Player", "robloks")] {
            assert!(slips(name, query).is_some(), "{query} means {name}");
        }
        for (name, query) in [("Discord", "spotify"), ("Paint", "point of view"), ("Word", "xyz"), ("Steam", "stylus"), ("Excel", "edge"), ("Calculator", "chrome")] {
            assert_eq!(slips(name, query), None, "{query} does not mean {name}");
        }
        assert_eq!(encoded(" å&b=c \"x "), "%C3%A5%26b%3Dc%20%22x");
    }

    #[test]
    fn every_program_has_its_letter() {
        let mut names = ["Öppna", "7-Zip", "zoom", "Ändra", "Éclair", "Åka", "excel", "_tools", "Жук", "Discord"];
        names.sort_by_key(|name| letter_of(name).0);
        assert_eq!(names.map(|name| letter_of(name).1), ['#', '#', 'D', 'E', 'E', 'Z', 'Å', 'Ä', 'Ö', 'Ж']);
    }

    #[test]
    fn an_emptied_dock_stays_empty() {
        let mut state = State::new();
        state.pins = Some(vec![]);
        assert_eq!(State::parse(&state.to_text()).pins, Some(vec![]));
        assert_eq!(State::parse("").pins, None);
    }

    #[test]
    fn apps_that_are_needed_are_never_offered_for_removal() {
        let needed = "Microsoft.WindowsStore Microsoft.StorePurchaseApp Microsoft.DesktopAppInstaller Microsoft.Winget.Source MicrosoftCorporationII.WinAppRuntime.Main.1.8 \
            Microsoft.AV1VideoExtension Microsoft.AVCEncoderVideoExtension Microsoft.HEIFImageExtension Microsoft.HEVCVideoExtension Microsoft.MPEG2VideoExtension Microsoft.RawImageExtension \
            Microsoft.VP9VideoExtensions Microsoft.WebMediaExtensions Microsoft.WebpImageExtension Microsoft.Paint Microsoft.WindowsCalculator Microsoft.ScreenSketch Microsoft.WindowsTerminal \
            Microsoft.WindowsNotepad Microsoft.WindowsCamera Microsoft.WindowsAlarms Microsoft.WindowsSoundRecorder Microsoft.ZuneMusic Microsoft.MicrosoftStickyNotes Microsoft.MicrosoftJournal \
            Microsoft.GamingApp Microsoft.GamingServices Microsoft.Xbox.TCUI Microsoft.XboxIdentityProvider Microsoft.XboxGamingOverlay Microsoft.XboxGameOverlay \
            NVIDIACorp.NVIDIAControlPanel RealtekSemiconductorCorp.RealtekAudioControl A-Volute.Nahimic E046963F.LenovoCompanion Microsoft.LanguageExperiencePacken-GB \
            Microsoft.MicrosoftEdge.Stable Microsoft.VisualStudioCode Claude OpenAI.Codex WinRAR.ShellExtension aimgr Microsoft.6365217CE6EB4 MicrosoftCorporationII.MicrosoftFamily \
            Microsoft.ApplicationCompatibilityEnhancements Microsoft.SecHealthUI Microsoft.AAD.BrokerPlugin Microsoft.Windows.ShellExperienceHost Microsoft.Windows.StartMenuExperienceHost \
            MicrosoftWindows.Client.CBS MicrosoftWindows.Client.Core MicrosoftWindows.CrossDevice Microsoft.WidgetsPlatformRuntime Microsoft Microsoft.Windows MicrosoftWindows.Client";
        assert_eq!(needed.split_whitespace().filter(|name| unwanted(name).is_some()).collect::<Vec<_>>(), [""; 0]);
        assert_eq!(unwanted(""), None);
        assert_eq!(unwanted("microsoft.bingnews").map(|i| UNWANTED[i].1), Some("Nyheter"));
        let more = "Microsoft.Office.ActionsServer Microsoft.OfficePushNotificationUtility Microsoft.OneDrive.Photos AD2F1837.HPSystemInformation AD2F1837.HPPrivacySettings E0469640.LenovoUtility \
            B9ECED6F.ASUSPCAssistant B9ECED6F.MyASUS Microsoft.Office.OneNote SpotifyAB.SpotifyMusic Evernote.Evernote Microsoft.Edge.GameAssist";
        assert_eq!(more.split_whitespace().filter(|name| unwanted(name).is_some()).collect::<Vec<_>>(), [""; 0]);
    }

    #[test]
    fn the_cleaner_tables_hold() {
        for (i, (package, name, loss, level, store)) in UNWANTED.iter().enumerate() {
            assert_eq!(unwanted(package), Some(i), "{package} twice");
            assert!(!name.is_empty() && !loss.is_empty() && *level <= BY_HAND);
            assert!(store.is_empty() || [12, 14].contains(&store.len()) && store.bytes().all(|b| b.is_ascii_uppercase() || b.is_ascii_digit()), "{package}: {store}");
        }
        assert!(UNWANTED.is_sorted_by_key(|app| app.3));
        assert_eq!(UNWANTED.iter().enumerate().filter(|a| app_group(a.0) == tab::AI).count(), 2);
        // Saved answers are counted by these, which have been in releases.
        let count = |id: &str| TWEAKS.iter().find(|t| t.id == id).map(|t| t.values.len());
        assert_eq!(["dark", "ads", "adid", "capture"].map(count), [Some(2), Some(5), Some(1), Some(2)]);
        assert_eq!(TWEAKS[0].id, "dark");
        assert!(TWEAKS.iter().enumerate().all(|(i, t)| TWEAKS.iter().position(|o| o.id == t.id) == Some(i) && t.level <= BY_HAND && (i == 0) == (t.group == tab::ELSEWHERE)));
        assert!(TWEAKS.iter().flat_map(|t| t.values).all(|v| !v.0.contains("Defender") && !v.0.contains("WindowsUpdate") && !v.0.contains("Policies") && v.2 <= 1));
        assert!(JUNK.iter().all(|j| j.4 >= 7 || j.0 == "shaders") && JUNK.iter().flat_map(|j| j.5).all(|folder| folder.starts_with("Local") && !folder.contains("..")));
        assert!(LINKS.iter().all(|l| l.3.starts_with("ms-settings:")) && LINKS[COPILOT_LINK].1 == "Copilot-programmet");
    }

    /// What a Glimt from before the new widgets has saved must not fill the desktop with them.
    #[test]
    fn new_widgets_wait_until_they_are_asked_for() {
        let old = State::parse("version 1\nhidden Fokus\nclock 2\n");
        assert!(Kind::ASKED_FOR.iter().all(|kind| old.hidden.contains(kind.name())) && old.hidden.contains("Fokus") && !old.hidden.contains("Kalender"));
        let worn = old.worn(None);
        assert!(State::from_worn(&worn).0.hidden == old.hidden);
        let mut state = old;
        (_, state.change) = (state.hidden.remove(Kind::Music.name()), 2);
        let again = State::parse(&state.to_text());
        assert!(!again.hidden.contains(Kind::Music.name()) && again.hidden == state.hidden && again.change == 2);
        assert!(State::from_worn(&state.worn(None)).0.hidden == state.hidden);
        assert!(State::parse("change 99\nclock 99\n").change == 0);
    }

    #[test]
    fn light_and_calendar() {
        assert!(light_side(6.0) < -0.99 && light_side(12.0).abs() < 0.01 && light_side(18.0) > 0.99);
        (0..240).for_each(|h| assert!(light_color(h as f32 / 10.0).iter().all(|c| (0.0..=1.0).contains(c))));
        assert_eq!((days_in_month(2028, 2), days_in_month(2100, 2), days_in_month(2026, 12)), (29, 28, 31));
        assert_eq!(first_column(16, 3), 1, "1 December 2026 is a Tuesday");
        assert_eq!(first_column(31, 4), 1, "also when asked on the 31st");
    }
}
