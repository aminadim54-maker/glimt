//! The card that comes out of the island when headphones connect: drawn earbuds, a ring around each side that fills to its level,
//! the name and a button to disconnect.
use super::*;
use super::mac_icons::{circle, rounded, stroke};

/// What a thing looks like, as far as a drawing cares.
#[derive(Clone, Copy, PartialEq, Default, Debug)]
pub enum Shape {
    Buds,
    Headphones,
    Speaker,
    #[default]
    Other,
}

impl Shape {
    /// From whether each side tells its level, what it is called and what it says that it is.
    pub fn of(name: &str, class: Option<(i32, i32)>, battery: Option<Battery>) -> Shape {
        let name = name.to_lowercase();
        let has = |words: &[&str]| words.iter().any(|word| name.contains(word));
        let says = |minors: &[i32]| matches!(class, Some((4, minor)) if minors.contains(&minor)); // 4 is sound and picture
        if battery.is_some_and(|b| b.left.or(b.right).is_some()) {
            Shape::Buds
        } else if has(&["buds", "pods", "earbud", "earphone", "in-ear", "wf-"]) {
            // Some call their large ones by the name of the small ones, and then add this.
            if has(&["max"]) { Shape::Headphones } else { Shape::Buds }
        } else if says(&[5, 7, 10]) || has(&["speaker", "högtalare", "soundbar"]) {
            Shape::Speaker
        } else if says(&[1, 6]) || has(&["headphone", "hörlur", "kopfhörer"]) {
            Shape::Headphones
        } else {
            // Hands free alone may well be a car.
            Shape::Other
        }
    }
}

/// The thing that has just been connected, or disconnected, and when.
pub struct Card {
    pub device: crate::net::Device,
    pub since: Instant,
}

/// From then on nothing in the card moves.
pub const REST: f32 = 1.6;

/// How far a spring has come that is let go after a quarter of a second. A little past the end, and at rest before 1 s.
fn sprung(seconds: f32) -> f32 {
    let t = seconds - 0.25;
    if t <= 0.0 { 0.0 } else { 1.0 - (-9.0 * t).exp() * ((9.0 * t).cos() + (9.0 * t).sin()) }
}

/// Where everything in the card is at one moment.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Scene {
    /// How much of the case is seen, and how far it has sunk.
    pub case: f32,
    pub drop: f32,
    /// How far the two have come from the case to their places, and how much of them is seen.
    pub rise: f32,
    pub buds: f32,
    /// How much of the rings and of what is written under them is seen, and the share of its level that a ring has reached.
    pub words: f32,
    pub fill: f32,
    /// The size of a thing that comes alone, of the size it ends with.
    pub solo: f32,
}

/// The case is there first, then the two rise out of it, and then the rings fill.
pub fn scene(seconds: f32) -> Scene {
    if seconds >= REST {
        return Scene { case: 0.0, drop: 6.0, rise: 1.0, buds: 1.0, words: 1.0, fill: 1.0, solo: 1.0 };
    }
    let part = |from: f32, to: f32| ((seconds - from) / (to - from)).clamp(0.0, 1.0);
    let sink = part(0.35, 0.75);
    Scene { case: (1.0 - sink) * (1.0 - sink), drop: 6.0 * sink, rise: sprung(seconds - 0.10), buds: part(0.35, 0.45), words: part(0.45, 0.65), fill: sprung(seconds - 0.20), solo: 0.6 + 0.4 * sprung(seconds) }
}

// ---------- drawings ----------

type Points = Vec<(f32, f32)>;

/// Draws in a square that is 1 wide and 1 high, seen as far as `a` says. The other side is the same in a mirror.
struct Pen<'a> {
    g: &'a Gfx,
    r: Rect,
    mirrored: bool,
    a: f32,
}

impl Pen<'_> {
    fn size(&self) -> f32 {
        self.r.right - self.r.left
    }

    fn at(&self, points: &[(f32, f32)]) -> Points {
        points.iter().map(|&(x, y)| (self.r.left + if self.mirrored { 1.0 - x } else { x } * self.size(), self.r.top + y * self.size())).collect()
    }

    fn faded(&self, color: Color) -> Color {
        Color { a: color.a * self.a, ..color }
    }

    // Never a plain fill of the style: it takes the style's corners and would be square where they are.
    fn fill(&self, points: &[(f32, f32)], top: Color, bottom: Color) {
        self.g.shape(&self.at(points), self.faded(top), self.faded(bottom), false);
    }

    fn shade(&self, points: &[(f32, f32)], from: (f32, f32), to: (f32, f32), color: Color) {
        let ends = self.at(&[from, to]);
        self.g.shade(&self.at(points), ends[0], ends[1], self.faded(color));
    }

    fn glow(&self, x: f32, y: f32, radius: f32, color: Color) {
        let middle = self.at(&[(x, y)])[0];
        self.g.glow(middle.0, middle.1, radius * self.size(), self.faded(color));
    }

    /// The shadow of what stands on something: round seen from above, and so flat seen from here.
    fn ground(&self, x: f32, y: f32, radius: f32, strong: f32) {
        let (px, py) = self.at(&[(x, y)])[0];
        self.g.transformed((px, py), (1.0, 0.32), (0.0, 0.0), 0.0, || self.glow(x, y, radius, tone([0.0; 3], strong)));
    }

    /// The thin line around a part, which keeps white things visible on white.
    fn edge(&self, points: &[(f32, f32)], strong: f32) {
        self.g.shape_line(&self.at(points), self.faded(tone([0.08, 0.10, 0.14], strong)), (self.size() * 0.016).max(0.75));
    }
}

/// A closed line that runs softly through these points.
fn soft(points: &[(f32, f32)]) -> Points {
    let n = points.len();
    (0..n).flat_map(|i| {
        let [a, b, c, d] = [points[(i + n - 1) % n], points[i], points[(i + 1) % n], points[(i + 2) % n]];
        (0..8).map(move |s| {
            let t = s as f32 / 8.0;
            let along = |a: f32, b: f32, c: f32, d: f32| 0.5 * (2.0 * b + (c - a) * t + (2.0 * a - 5.0 * b + 4.0 * c - d) * t * t + (3.0 * b - a - 3.0 * c + d) * t * t * t);
            (along(a.0, b.0, c.0, d.0), along(a.1, b.1, c.1, d.1))
        })
    }).collect()
}

/// An oval that leans by so many degrees.
fn oval(x: f32, y: f32, wide: f32, high: f32, degrees: f32) -> Points {
    let (sin, cos) = degrees.to_radians().sin_cos();
    (0..40).map(|i| i as f32 * std::f32::consts::TAU / 40.0).map(|turn| {
        let (u, v) = (wide * turn.cos(), high * turn.sin());
        (x + u * cos - v * sin, y + u * sin + v * cos)
    }).collect()
}

/// The left one, with its soft tip to the right and its short stem down.
fn bud(d: &Pen) {
    d.ground(0.41, 0.945, 0.24, 0.34);
    // Head and stem are one piece, so no line runs between them.
    let body = soft(&[(0.45, 0.08), (0.63, 0.13), (0.72, 0.28), (0.68, 0.45), (0.56, 0.53), (0.485, 0.61), (0.475, 0.74), (0.47, 0.875), (0.45, 0.925), (0.39, 0.94), (0.33, 0.925), (0.31, 0.875), (0.30, 0.70), (0.285, 0.55), (0.21, 0.42), (0.20, 0.27), (0.29, 0.13)]);
    d.fill(&body, hex(0xfdfeff), hex(0xdde1e8));
    d.shade(&body, (0.74, 0.62), (0.38, 0.30), tone([0.10, 0.14, 0.24], 0.26));
    d.shade(&body, (0.47, 0.75), (0.34, 0.75), tone([0.10, 0.14, 0.24], 0.16));
    d.shade(&body, (0.14, 0.14), (0.50, 0.46), white(0.9));
    d.fill(&stroke(&[(0.345, 0.61), (0.352, 0.84)], 0.030), white(0.95), white(0.35));
    d.fill(&stroke(&[(0.350, 0.900), (0.430, 0.900)], 0.034), hex(0xb9c0cb), hex(0x848d9b));
    d.fill(&oval(0.335, 0.215, 0.085, 0.030, -42.0), hex(0x2c313b), hex(0x555d6b));
    d.glow(0.45, 0.18, 0.11, white(1.0));
    d.edge(&body, 0.36);
    let tip = oval(0.685, 0.345, 0.125, 0.180, -18.0);
    d.fill(&tip, hex(0xf4f6f9), hex(0xbfc6d1));
    d.shade(&tip, (0.74, 0.56), (0.66, 0.30), tone([0.10, 0.14, 0.24], 0.22));
    d.edge(&tip, 0.36);
    let opening = oval(0.737, 0.338, 0.060, 0.118, -18.0);
    d.fill(&opening, hex(0x171a20), hex(0x424955));
    d.edge(&opening, 0.45);
    d.glow(0.722, 0.29, 0.045, white(0.40));
}

/// The box they lie in, closed.
fn box_of_two(d: &Pen) {
    d.ground(0.5, 0.85, 0.44, 0.34);
    let body = rounded(&[(0.14, 0.22, 0.24), (0.86, 0.22, 0.24), (0.86, 0.84, 0.30), (0.14, 0.84, 0.30)]);
    d.fill(&body, hex(0xfdfeff), hex(0xced3dc));
    d.shade(&body, (0.90, 0.84), (0.46, 0.46), tone([0.10, 0.14, 0.24], 0.20));
    d.shade(&body, (0.20, 0.24), (0.46, 0.52), white(0.9));
    d.fill(&stroke(&[(0.145, 0.43), (0.855, 0.43)], 0.016), hex(0x9aa3af), hex(0x9aa3af));
    d.glow(0.5, 0.58, 0.10, Color { a: 0.55, ..hex(0x58d26b) });
    d.fill(&circle(0.5, 0.58, 0.030), hex(0x6fe07f), hex(0x3bbd52));
    d.edge(&body, 0.34);
}

fn headphones(d: &Pen) {
    d.ground(0.5, 0.91, 0.46, 0.30);
    let arc: Points = (0..=18).map(|i| (180.0 + i as f32 * 10.0).to_radians()).map(|turn| (0.5 + 0.32 * turn.cos(), 0.50 + 0.38 * turn.sin())).collect();
    let band = stroke(&arc, 0.075);
    d.fill(&band, hex(0xeef0f4), hex(0xa9b1bd));
    d.edge(&band, 0.36);
    // A cushion towards the head and a shell outside it, on both sides.
    for side in [false, true] {
        let turn = |points: Points| -> Points { if side { points.into_iter().map(|(x, y)| (1.0 - x, y)).rev().collect() } else { points } };
        let cushion = turn(rounded(&[(0.24, 0.49, 0.07), (0.37, 0.49, 0.07), (0.37, 0.85, 0.07), (0.24, 0.85, 0.07)]));
        d.fill(&cushion, hex(0x565d6a), hex(0x2a2e36));
        d.edge(&cushion, 0.40);
        let shell = turn(rounded(&[(0.08, 0.44, 0.13), (0.29, 0.44, 0.11), (0.29, 0.90, 0.11), (0.08, 0.90, 0.13)]));
        d.fill(&shell, hex(0xfdfeff), hex(0xc3c9d3));
        d.shade(&shell, if side { (0.70, 0.80) } else { (0.34, 0.80) }, if side { (0.86, 0.60) } else { (0.16, 0.60) }, tone([0.10, 0.14, 0.24], 0.18));
        d.edge(&shell, 0.36);
    }
    d.glow(0.15, 0.54, 0.09, white(0.95));
    d.glow(0.77, 0.54, 0.09, white(0.95));
}

fn speaker(d: &Pen) {
    d.ground(0.5, 0.93, 0.40, 0.34);
    let body = rounded(&[(0.23, 0.07, 0.17), (0.77, 0.07, 0.17), (0.77, 0.93, 0.17), (0.23, 0.93, 0.17)]);
    d.fill(&body, hex(0x626977), hex(0x2a2d35));
    d.shade(&body, (0.23, 0.07), (0.62, 0.52), white(0.22));
    d.fill(&circle(0.5, 0.63, 0.19), hex(0xe4e8ee), hex(0x8f97a3));
    d.fill(&circle(0.5, 0.63, 0.14), hex(0x14161b), hex(0x383d47));
    d.fill(&circle(0.5, 0.63, 0.045), hex(0x666e7c), hex(0x3a404b));
    d.fill(&circle(0.5, 0.26, 0.085), hex(0xb9c0cb), hex(0x767f8d));
    d.fill(&circle(0.5, 0.26, 0.050), hex(0x1d2027), hex(0x3d424b));
    d.glow(0.45, 0.57, 0.07, white(0.45));
    d.edge(&body, 0.30);
    // A light rim as well, or it would be lost on a dark card.
    d.g.shape_line(&d.at(&rounded(&[(0.245, 0.085, 0.16), (0.755, 0.085, 0.16), (0.755, 0.915, 0.16), (0.245, 0.915, 0.16)])), d.faded(white(0.24)), (d.size() * 0.014).max(0.7));
}

/// The colours are the thing's own, whatever the style around it is.
fn draw_in(g: &Gfx, r: Rect, mirrored: bool, a: f32, paint: impl FnOnce(&Pen)) {
    if a > 0.0 {
        g.plain(None, 1.0, || paint(&Pen { g, r, mirrored, a }));
    }
}

/// A square picture of the thing. `right` is the one for the right ear.
pub fn glyph(g: &Gfx, r: Rect, shape: Shape, right: bool, a: f32) {
    draw_in(g, r, right && shape == Shape::Buds, a, |d| match shape {
        Shape::Buds => bud(d),
        Shape::Headphones => headphones(d),
        Shape::Speaker => speaker(d),
        Shape::Other => {}
    });
}

/// How full a side is, as a ring around it that starts at the top. `part` is of the whole way.
fn ring(g: &Gfx, (x, y): (f32, f32), radius: f32, part: f32, colour: Color, track: Color) {
    const HALF: f32 = 2.5;
    let whole = [circle(x, y, radius + HALF), circle(x, y, radius - HALF)];
    g.shapes(&whole, track, track);
    // So close to the top again the two round ends would lie on each other.
    if part > 0.985 {
        g.shapes(&whole, colour, colour);
    } else if part > 0.004 {
        let steps = (part * 60.0).ceil() as usize;
        let along: Points = (0..=steps).map(|i| (part * i as f32 / steps as f32 - 0.25) * std::f32::consts::TAU).map(|turn| (x + radius * turn.cos(), y + radius * turn.sin())).collect();
        g.shape(&stroke(&along, 2.0 * HALF), colour, colour, false);
    }
}

/// A small picture of the card, for the page about what is new.
pub fn sample(g: &Gfx, r: Rect, battery: Battery) {
    g.fill(r, 18.0, Color { r: 0.05, g: 0.06, b: 0.09, a: 0.96 });
    for (right, percent) in [(false, battery.left), (true, battery.right)] {
        let (x, y, percent) = ((r.left + r.right) / 2.0 + if right { 38.0 } else { -38.0 }, r.top + 36.0, percent.unwrap_or(0));
        ring(g, (x, y), 25.0, percent as f32 / 100.0, hex(0x7fd88f), white(0.14));
        glyph(g, rect(x - 19.0, y - 19.0, 38.0, 38.0), Shape::Buds, right, 1.0);
        g.text(&format!("{percent}%"), rect(x - 34.0, r.top + 66.0, 68.0, 16.0), 12.0, 600, Align::Center, white(1.0));
    }
}

// ---------- the card ----------

impl App {
    /// The card, while the island or the menu bar is about the thing that has just been connected.
    pub fn buds_shown(&self) -> Option<&Card> {
        let card = self.buds.as_ref().filter(|b| b.device.connected && b.device.shape != Shape::Other)?;
        let peek = self.peek.as_ref().filter(|p| p.notice.as_ref().is_some_and(|n| n.app == "Bluetooth" && n.target.is_empty() && n.title == card.device.name))?;
        let up = if self.state.mac() { peek.until > Instant::now() || self.pointed(Kind::Island, &self.buds_place()) } else { peek.card };
        up.then_some(card)
    }

    fn buds_seconds(&self, since: Instant) -> f32 {
        // Without animations everything is where it ends up. The tests draw any moment, whatever this computer says.
        if self.state.still || !cfg!(test) && !sys::animations_on() { REST } else { since.elapsed().as_secs_f32() }
    }

    fn level_colour(&self, percent: u8) -> Color {
        let dark_words = !self.state.mac() && LOOKS[self.state.look].ink[1] < 0.5;
        hex(match (percent, dark_words) {
            (0..=20, false) => MUTED,
            (0..=20, true) => 0xc9302c,
            (21..=40, false) => 0xf5b83d,
            (21..=40, true) => 0x9a6700,
            (_, false) => 0x7fd88f,
            (_, true) => 0x0b5c26,
        })
    }

    /// The same in the island and under the menu bar. `a` is how much of it is seen.
    pub(super) fn buds_card(&self, g: &Gfx, card: &Card, r: Rect, a: f32) -> Hits {
        let mac = self.state.mac();
        let island = self.island_ink();
        let ink = |part: f32| if mac { white(part * a) } else { island(part * a) };
        let device = &card.device;
        let mut hits = vec![];
        g.clipped(r, || {
            if a <= 0.0 {
                return;
            }
            let scene = scene(self.buds_seconds(card.since));
            let button = rect(r.right - 148.0, r.top + 10.0, 100.0, 28.0);
            let offers = device.sound && self.connecting.is_empty();
            let room = if offers { button.left } else { r.right - 40.0 } - r.left - 28.0;
            g.text(&device.name, rect(r.left + 20.0, r.top + 12.0, room.max(0.0), 21.0), 15.5, 700, Align::Left, ink(1.0));
            g.text(t("Ansluten"), rect(r.left + 20.0, r.top + 34.0, room.max(0.0), 16.0), 12.0, 500, Align::Left, Color { a, ..self.level_colour(100) });
            if a > 0.5 {
                self.button(g, Kind::Island, &mut hits, rect(r.right - 40.0, r.top + 12.0, 24.0, 24.0), "\u{E711}", false, Some(Action::PeekAway));
                if offers {
                    self.button(g, Kind::Island, &mut hits, button, t("Koppla från"), false, Some(Action::BudsOff));
                }
            }

            let (middle, y) = ((r.left + r.right) / 2.0, r.top + 96.0);
            let shape = device.shape;
            let buds = shape == Shape::Buds;
            let battery = device.battery.unwrap_or_default();
            let sides = buds && battery.left.or(battery.right).is_some();
            let around = |x: f32, y: f32, size: f32| rect(x - size / 2.0, y - size / 2.0, size, size);
            let put = |x: f32, y: f32, size: f32, right: bool, part: f32| glyph(g, around(x, y, size), shape, right, part * a);
            let level = |x: f32, y: f32, radius: f32, percent: Option<u8>| {
                let part = percent.map_or(0.0, |p| (p as f32 / 100.0 * scene.fill).clamp(0.0, 1.0));
                ring(g, (x, y), radius, part, percent.map_or(white(0.0), |p| Color { a: a * scene.words, ..self.level_colour(p) }), ink(0.14 * scene.words));
            };
            let under = |x: f32, top: f32, text: String| {
                if scene.words > 0.0 {
                    g.text(&text, rect(x - 52.0, top, 104.0, 16.0), 12.5, 600, Align::Center, ink(scene.words));
                }
            };
            if buds {
                let lower = if sides || battery.whole.is_some() { 0.0 } else { 2.0 };
                draw_in(g, around(middle, y + lower + scene.drop, 64.0), false, scene.case * a, box_of_two);
            }
            // From the middle of the case to a place of its own, growing on the way.
            let out = |x: f32| middle + (x - middle) * scene.rise;
            let grown = 0.55 + 0.45 * scene.rise;
            if sides {
                let step = 108.0f32.min((r.right - r.left - 60.0) / 2.0);
                for (right, name, percent) in [(false, "L", battery.left), (true, "R", battery.right)] {
                    let x = middle + if right { step } else { -step } / 2.0;
                    level(x, y, 34.0, percent);
                    // A side that tells nothing may be anywhere, so it is only faint.
                    put(out(x), y, 52.0 * grown, right, scene.buds * if percent.is_some() { 1.0 } else { 0.4 });
                    under(x, r.top + 136.0, percent.map_or_else(|| format!("{name} –"), |p| format!("{name} {p}%")));
                }
            } else if let Some(percent) = battery.whole {
                if buds {
                    // One number for both, so both stand in one ring.
                    level(middle, y - 1.0, 40.0, Some(percent));
                    for (right, to) in [(false, middle - 16.0), (true, middle + 16.0)] {
                        put(out(to), y - 1.0, 50.0 * grown, right, scene.buds);
                    }
                    under(middle, r.top + 139.0, format!("{percent}%"));
                } else {
                    level(middle, y, 34.0, Some(percent));
                    put(middle, y, 50.0 * scene.solo, false, 1.0);
                    under(middle, r.top + 136.0, format!("{percent}%"));
                }
            } else if buds {
                for (right, to) in [(false, middle - 32.0), (true, middle + 32.0)] {
                    put(out(to), y + 2.0, 68.0 * grown, right, scene.buds);
                }
            } else {
                put(middle, y + 2.0, 84.0 * scene.solo, false, 1.0);
            }
        });
        // A click on the rest of it shows the devices. The buttons come first.
        hits.push((r, Action::MacBluetooth));
        hits
    }

    /// Where the card hangs under the menu bar.
    pub(super) fn buds_place(&self) -> Rect {
        rect(self.desktop_size.0 - 352.0, 38.0, 340.0, 158.0)
    }

    pub(super) fn buds_mac(&self, g: &Gfx, hits: &mut Hits) {
        let Some(card) = self.buds_shown() else { return };
        // It slides down into its place.
        let come = sprung(self.buds_seconds(card.since) + 0.25).min(1.0);
        let place = self.buds_place();
        let place = Rect { top: place.top - 12.0 * (1.0 - come), bottom: place.bottom - 12.0 * (1.0 - come), ..place };
        g.control_glass(place, 24.0, None, false);
        // A shade of its own: the glass of the bar cannot know that a white window lies behind it.
        g.fill(place, 24.0, tone([0.05, 0.07, 0.12], 0.68 * come));
        g.keep(place);
        hits.extend(self.buds_card(g, card, place, come));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::net::Device;
    use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};

    #[test]
    fn kinds_are_told_apart() {
        let sides = Some(Battery { left: Some(80), right: None, whole: None });
        let whole = Some(Battery { whole: Some(80), ..Default::default() });
        for (name, class, battery, shape) in [
            ("Vad som helst", Some((4, 5)), sides, Shape::Buds),
            ("Some Buds 3 Pro", Some((4, 1)), whole, Shape::Buds),
            ("WF-1000", None, None, Shape::Buds),
            ("Some Pods Max", Some((4, 6)), None, Shape::Headphones),
            ("Vad som helst", Some((4, 6)), None, Shape::Headphones),
            ("Mina hörlurar", None, None, Shape::Headphones),
            ("Vad som helst", Some((4, 5)), whole, Shape::Speaker),
            ("Högtalare i köket", None, None, Shape::Speaker),
            ("Bil", Some((4, 2)), None, Shape::Other),
            ("Mus", Some((5, 1)), whole, Shape::Other),
        ] {
            assert_eq!(Shape::of(name, class, battery), shape, "{name} {class:?}");
        }
    }

    #[test]
    fn the_card_comes_to_rest() {
        assert_eq!(sprung(0.2), 0.0);
        assert!((0..2000).all(|i| sprung(i as f32 / 1000.0) <= 1.05) && (sprung(1.5) - 1.0).abs() < 0.01);
        let start = scene(0.0);
        assert!(start.case == 1.0 && start.buds == 0.0 && start.rise == 0.0 && start.words == 0.0 && start.fill == 0.0);
        for i in 0..2000 {
            let s = scene(i as f32 / 1000.0);
            assert!([s.case, s.drop, s.rise, s.buds, s.words, s.fill, s.solo].iter().all(|v| *v >= 0.0), "{i}");
            assert!(s.case <= 1.0 && s.buds <= 1.0 && s.words <= 1.0 && s.drop <= 6.0 && s.rise <= 1.05 && s.fill <= 1.05, "{i}");
        }
        // The two are in place by 1.1 s, and the last moment before the rest is already there.
        assert!((scene(1.1).rise - 1.0).abs() < 0.01 && scene(1.1).case == 0.0);
        let (late, rest) = (scene(REST - 0.001), scene(REST));
        assert!((late.rise - rest.rise).abs() < 0.001 && (late.fill - rest.fill).abs() < 0.001 && (late.solo - rest.solo).abs() < 0.001);
        assert_eq!(rest, scene(60.0));
    }

    fn graphics() -> Gfx {
        _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let mut g = Gfx::new().unwrap();
        g.screen = (1600.0, 900.0);
        g.load_wallpaper(&sys::wallpaper_path());
        g.light = WHITE;
        g
    }

    /// Every drawing, small as in the list and in the island and large, on light and on dark.
    #[test]
    fn headphones_are_drawn() {
        let g = graphics();
        let (w, h) = (1240, 720);
        g.canvas(w, h, 1.0, |g| {
            for (half, ground) in [hex(0xf3f4f6), hex(0x14161c)].into_iter().enumerate() {
                let top = half as f32 * 360.0;
                g.fill(rect(0.0, top, w as f32, 360.0), 0.0, ground);
                let mut x = 10.0;
                for size in [26.0, 44.0, 84.0, 160.0] {
                    glyph(g, rect(x, top + 8.0, size, size), Shape::Buds, false, 1.0);
                    glyph(g, rect(x + size, top + 8.0, size, size), Shape::Buds, true, 1.0);
                    x += 2.0 * size + 24.0;
                }
                draw_in(g, rect(x + 40.0, top + 8.0, 160.0, 160.0), false, 1.0, box_of_two);
                let mut x = 10.0;
                for size in [26.0, 44.0, 84.0, 160.0] {
                    glyph(g, rect(x, top + 184.0, size, size), Shape::Headphones, false, 1.0);
                    glyph(g, rect(x + size + 6.0, top + 184.0, size, size), Shape::Speaker, false, 1.0);
                    x += 2.0 * size + 30.0;
                }
                for (i, size) in [26.0, 44.0, 64.0].into_iter().enumerate() {
                    draw_in(g, rect(x + 20.0 + i as f32 * 60.0, top + 184.0, size, size), false, 1.0, box_of_two);
                }
            }
        }, |_, pixels| save_png(&g.images, "glimt-lurar-glyfer.png", w as u32, h as u32, pixels)).unwrap();
    }

    #[test]
    fn the_headphones_card_on_the_island_and_the_menu_bar() {
        let g = graphics();
        let mut app = App::new(State::new(), sys::now());
        app.room = 1600.0;
        let device = |name: &str, shape, battery| {
            let mut device = crate::net::made_up().devices.unwrap().remove(0);
            (device.name, device.shape, device.battery) = (name.into(), shape, battery);
            device
        };
        let level = |left, right, whole| Some(Battery { left, right, whole });
        let arrive = |app: &mut App, device: Device, seconds: f32| {
            let mut notice = Notice::own("Bluetooth", device.name.clone());
            notice.text = t("Ansluten").into();
            app.peek = Some(Peek { notice: Some(notice), icon: None.into(), until: Instant::now() + Duration::from_secs(7), battery: device.battery, card: !app.state.mac() });
            app.buds = Some(Card { device, since: Instant::now() - Duration::from_secs_f32(seconds) });
        };
        let draw = |app: &App, file: &str| {
            let (w, h) = app.size(Kind::Island);
            let mut hits = vec![];
            g.canvas(w as i32, h as i32, 1.0, |g| hits = app.paint(g, Kind::Island), |_, pixels| save_png(&g.images, file, w as u32, h as u32, pixels)).unwrap();
            assert!(hits.iter().all(|(r, _)| r.left >= 0.0 && r.top >= 0.0 && r.right <= w && r.bottom <= h), "{file}");
            hits.into_iter().map(|h| h.1).collect::<Vec<_>>()
        };
        let all = [Action::PeekAway, Action::BudsOff, Action::MacBluetooth];
        let pair = device("Mina hörlurar", Shape::Buds, level(Some(82), Some(64), None));
        (app.open, app.grow, app.pill) = (1.0, 1.0, app.closed_pill());
        for (name, seconds) in [("3", 0.3), ("6", 0.6), ("9", 0.9), ("20", 2.0)] {
            arrive(&mut app, pair.clone(), seconds);
            assert_eq!(draw(&app, &format!("glimt-o-lurar-{name}.png")), all);
        }
        for (file, device) in [
            ("en", device("Mina hörlurar", Shape::Buds, level(Some(18), None, None))),
            ("bada", device("Hörlurar med ett mycket långt namn som inte får plats", Shape::Buds, level(None, None, Some(34)))),
            ("utan", device("Mina hörlurar", Shape::Buds, None)),
            ("over", device("Mina hörlurar", Shape::Headphones, level(None, None, Some(100)))),
            ("hogtalare", device("Högtalare", Shape::Speaker, level(None, None, Some(55)))),
            ("hogtalare-utan", device("Högtalare", Shape::Speaker, None)),
        ] {
            arrive(&mut app, device, 2.0);
            assert_eq!(draw(&app, &format!("glimt-o-lurar-{file}.png")), all);
        }
        for name in ["Windows 95", "Soft", "Line", "Bare"] {
            app.state.look = LOOKS.iter().position(|l| l.name == name).unwrap();
            arrive(&mut app, pair.clone(), 2.0);
            assert_eq!(draw(&app, &format!("glimt-o-lurar-{name}.png")), all, "{name}");
        }
        app.state.look = 0;
        // A thing without sound cannot be told to leave, and a notice about something else takes the place of the card.
        let mut silent = pair.clone();
        silent.sound = false;
        arrive(&mut app, silent, 2.0);
        assert_eq!(draw(&app, "glimt-o-lurar-tyst.png"), [Action::PeekAway, Action::MacBluetooth]);
        app.peek.as_mut().unwrap().notice.as_mut().unwrap().title = "Något annat".into();
        assert!(app.buds_shown().is_none());
        // It shrinks empty, also for a line about something without a card: the song must not flash past in it.
        app.song = Some(crate::media::Song { title: "a".into(), artist: String::new(), playing: true, cover: vec![], source: "x".into(), time: None });
        app.peek.as_mut().unwrap().card = false;
        assert_eq!(draw(&app, "glimt-o-lurar-bort.png"), []);
        app.song = None;
        // In a game there is only the line, with the drawing in it.
        arrive(&mut app, pair.clone(), 2.0);
        app.peek.as_mut().unwrap().card = false;
        app.grow = 0.0;
        assert!(app.buds_shown().is_none());
        draw(&app, "glimt-o-lurar-rad.png");
        // Without animations it is at rest at once.
        app.state.still = true;
        assert_eq!(app.buds_seconds(Instant::now()), REST);
        app.state.still = false;

        // Under the menu bar, over white and over black.
        app.state.switch_mac();
        app.desktop_size = (700.0, 260.0);
        arrive(&mut app, pair.clone(), 2.0);
        assert_eq!(app.size(Kind::Island), (700.0, 208.0));
        let hits = draw(&app, "glimt-mac-lurar.png");
        assert!(all.iter().all(|a| hits.contains(a)));
        g.canvas(1400, 208, 1.0, |g| {
            g.fill(rect(0.0, 0.0, 700.0, 208.0), 0.0, white(1.0));
            g.fill(rect(700.0, 0.0, 700.0, 208.0), 0.0, tone([0.0; 3], 1.0));
            app.paint(g, Kind::Island);
            g.smaller(700.0, 0.0, 1.0, || _ = app.paint(g, Kind::Island));
        }, |_, pixels| save_png(&g.images, "glimt-mac-lurar-grund.png", 1400, 208, pixels)).unwrap();
        app.peek.as_mut().unwrap().until = Instant::now();
        assert!(app.buds_shown().is_none() && app.size(Kind::Island).1 == 30.0, "it leaves when its time is up");
        app.pointer = Some((Kind::Island, 500.0, 100.0));
        assert!(app.buds_shown().is_some(), "but not from under the pointer");
    }
}
