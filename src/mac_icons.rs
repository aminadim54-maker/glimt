//! The icons in the dock that are Glimt's own: the files, the settings, the downloads, the trash, Start and the quick settings. They are drawn here in the manner of macOS,
//! and a picture of the user's own in the folder `icons` is shown instead of the drawn one.
use super::*;

pub(super) const FILES: usize = 0;
pub(super) const SETTINGS: usize = 1;
pub(super) const DOWNLOADS: usize = 2;
pub(super) const TRASH: usize = 3;
pub(super) const FULL_TRASH: usize = 4;
pub(super) const START: usize = 5;
pub(super) const QUICK: usize = 6;
/// What the pictures are called, as .png or .ico.
const NAMES: [&str; 7] = ["files", "settings", "downloads", "trash", "trash-full", "start", "quick"];
/// As large as the icons of the apps beside them.
const SIZE: f32 = 30.0;

type Points = Vec<(f32, f32)>;

/// The pictures of the user's own, and what they were read from.
#[derive(Default)]
pub struct Own {
    pictures: [Option<ID2D1Bitmap>; 7],
    seen: Option<(Vec<Option<std::time::SystemTime>>, u32)>,
}

impl Own {
    /// Reads them again when one has come, gone or changed, or when the dock has another size. True if there is something new to show.
    pub fn read(&mut self, g: &Gfx, folder: &std::path::Path, scale: f32) -> bool {
        let size = (SIZE * scale).round().max(1.0) as u32;
        let files = NAMES.map(|name| ["png", "ico"].map(|ending| folder.join(format!("{name}.{ending}"))));
        // Hardly anybody has such a folder, and then this is all that is asked.
        let there = folder.is_dir();
        let times: Vec<_> = files.iter().flatten().map(|file| there.then(|| file.metadata().ok()?.modified().ok()).flatten()).collect();
        if self.seen.as_ref().is_some_and(|seen| seen.0 == times && (seen.1 == size || times.iter().all(Option::is_none))) {
            return false;
        }
        let had = self.pictures.iter().any(Option::is_some);
        // The files grow under the pointer like the apps, whose pictures are made for that size.
        let grown = (size as f32 * RISEN / ICON).round() as u32;
        let size_of = |icon: usize| if icon == FILES || icon == START { grown } else { size };
        self.pictures = std::array::from_fn(|i| files[i].iter().filter(|_| there).find_map(|file| g.bitmap(&g.own_icon(file.to_str()?, size_of(i)).ok()?).ok()));
        self.seen = Some((times, size));
        had || self.pictures.iter().any(Option::is_some)
    }

    pub(super) fn draw(&self, g: &Gfx, area: Rect, which: usize) {
        let r = rect((area.left + area.right - SIZE) * 0.5, (area.top + area.bottom - SIZE) * 0.5 - 1.0, SIZE, SIZE);
        // One picture of the trash is enough for both.
        if let Some(own) = self.pictures[which].as_ref().or(self.pictures[TRASH].as_ref().filter(|_| which == FULL_TRASH)) {
            return g.icon(own, r);
        }
        let d = Pen { g, r };
        match which {
            FILES => folder(&d),
            SETTINGS => settings(&d),
            DOWNLOADS => downloads(&d),
            START => start(&d),
            QUICK => quick(&d),
            _ => trash(&d, which == FULL_TRASH),
        }
    }
}

/// Draws in a square that is 1 wide and 1 high.
struct Pen<'a> {
    g: &'a Gfx,
    r: Rect,
}

impl Pen<'_> {
    fn at(&self, points: &[(f32, f32)]) -> Points {
        points.iter().map(|(x, y)| (self.r.left + x * SIZE, self.r.top + y * SIZE)).collect()
    }

    fn fill(&self, points: &[(f32, f32)], top: Color, bottom: Color) {
        self.g.shape(&self.at(points), top, bottom, false);
    }

    /// Several outlines as one shape: what lies inside another is a hole.
    fn cut(&self, all: &[Points], top: Color, bottom: Color) {
        self.g.shapes(&all.iter().map(|points| self.at(points)).collect::<Vec<_>>(), top, bottom);
    }

    fn line(&self, points: &[(f32, f32)], color: Color, width: f32) {
        self.g.shape_line(&self.at(points), color, width * SIZE);
    }

    /// A colour that fades out from one point to another, only inside this shape.
    fn shade(&self, points: &[(f32, f32)], from: (f32, f32), to: (f32, f32), color: Color) {
        let ends = self.at(&[from, to]);
        self.g.shade(&self.at(points), ends[0], ends[1], color);
    }

    fn glow(&self, x: f32, y: f32, radius: f32, color: Color) {
        self.g.glow(self.r.left + x * SIZE, self.r.top + y * SIZE, radius * SIZE, color);
    }
}

/// The corners are given with how round they are. The rest of the way is straight.
pub(super) fn rounded(corners: &[(f32, f32, f32)]) -> Points {
    let n = corners.len();
    (0..n).flat_map(|i| {
        let (x, y, round) = corners[i];
        let towards = |(a, b, _): (f32, f32, f32)| {
            let far = (a - x).hypot(b - y).max(0.0001);
            let part = round.min(far * 0.5) / far;
            (x + (a - x) * part, y + (b - y) * part)
        };
        let (from, to) = (towards(corners[(i + n - 1) % n]), towards(corners[(i + 1) % n]));
        let steps = if round > 0.0 { 8 } else { 0 };
        (0..=steps).map(move |s| {
            let t = if steps == 0 { return (x, y) } else { s as f32 / steps as f32 };
            let (a, b, c) = ((1.0 - t) * (1.0 - t), 2.0 * t * (1.0 - t), t * t);
            (a * from.0 + b * x + c * to.0, a * from.1 + b * y + c * to.1)
        })
    }).collect()
}

/// The shape of every app in macOS, whose corners begin to bend long before they do in a square with round corners.
fn tile(margin: f32) -> Points {
    const BEND: f32 = 0.36;
    let (low, high) = (margin + BEND, 1.0 - margin - BEND);
    (0..4).flat_map(|corner| (0..=12).map(move |s| {
        let angle = (corner as f32 + s as f32 / 12.0) * std::f32::consts::FRAC_PI_2;
        let (x, y) = (angle.cos(), angle.sin());
        let bent = |v: f32| v.signum() * v.abs().powf(2.0 / 2.75) * BEND;
        // The four quarters have their middles in the four corners of a smaller square.
        let (right, down) = (matches!(corner, 0 | 3), matches!(corner, 0 | 1));
        (if right { high } else { low } + bent(x), if down { high } else { low } + bent(y))
    })).collect()
}

pub(super) fn circle(x: f32, y: f32, radius: f32) -> Points {
    (0..32).map(|i| i as f32 * std::f32::consts::TAU / 32.0).map(|a| (x + radius * a.cos(), y + radius * a.sin())).collect()
}

/// A line of this width with round ends.
pub(super) fn stroke(along: &[(f32, f32)], width: f32) -> Points {
    let last = along.len() - 1;
    let angle = |i: usize| {
        let (a, b) = (along[i.saturating_sub(1)], along[(i + 1).min(last)]);
        (b.1 - a.1).atan2(b.0 - a.0)
    };
    let off = |i: usize, turn: f32| {
        let a = angle(i) + turn;
        (along[i].0 + a.cos() * width / 2.0, along[i].1 + a.sin() * width / 2.0)
    };
    let quarter = std::f32::consts::FRAC_PI_2;
    let end = |i: usize, from: f32| (1..8).map(move |s| from + s as f32 / 8.0 * 2.0 * quarter).map(move |turn| (i, turn));
    let mut points: Points = (0..=last).map(|i| off(i, -quarter)).collect();
    points.extend(end(last, -quarter).map(|(i, turn)| off(i, turn)));
    points.extend((0..=last).rev().map(|i| off(i, quarter)));
    points.extend(end(0, quarter).map(|(i, turn)| off(i, turn)));
    points
}

/// The light along the edge of a tile of glass.
fn rim(d: &Pen, strong: f32) {
    d.line(&tile(0.012), white(strong), 0.022);
}

/// The outline of a gear.
fn teeth(count: usize, tip: f32, root: f32) -> Points {
    let step = std::f32::consts::TAU / count as f32;
    (0..count).flat_map(|n| {
        // Rounded at the tip and wider at the root.
        [(-0.30, root), (-0.21, root + (tip - root) * 0.62), (-0.12, tip), (0.12, tip), (0.21, root + (tip - root) * 0.62), (0.30, root)].map(|(along, far)| {
            let angle = (n as f32 + along) * step;
            (0.5 + far * angle.cos(), 0.5 + far * angle.sin())
        })
    }).collect()
}

fn settings(d: &Pen) {
    d.fill(&tile(0.0), tone([0.68, 0.68, 0.71], 1.0), tone([0.36, 0.36, 0.38], 1.0));
    rim(d, 0.24);
    // The small gear lies behind the large one and shows between its spokes.
    d.cut(&[teeth(24, 0.262, 0.218), circle(0.5, 0.5, 0.172)], white(0.48), white(0.40));
    // Three openings, with a spoke between each of them.
    const INSIDE: f32 = 0.292;
    const SPOKE: f32 = 0.030;
    let mut gear = vec![teeth(36, 0.398, 0.342), circle(0.5, 0.5, 0.030)];
    for third in 0..3 {
        let begins = third as f32 * std::f32::consts::TAU / 3.0;
        let turn = |along: f32, off: f32, round: f32| (0.5 + along * begins.cos() - off * begins.sin(), 0.5 + along * begins.sin() + off * begins.cos(), round);
        // In the manner of the first one: from a spoke that points to the right, around to the next.
        let polar = |angle: f32, far: f32, round: f32| turn(far * angle.cos(), far * angle.sin(), round);
        let (slip, third) = ((SPOKE / INSIDE).asin(), std::f32::consts::TAU / 3.0);
        let mut corners = vec![polar(third / 2.0, SPOKE / (third / 2.0).sin() + 0.030, 0.030)];
        corners.push(polar(slip, INSIDE, 0.050));
        corners.extend((2..=12).map(|s| polar(slip + (third - 2.0 * slip) * s as f32 / 14.0, INSIDE, 0.0)));
        corners.push(polar(third - slip, INSIDE, 0.050));
        gear.push(rounded(&corners));
    }
    let lower: Vec<Points> = gear.iter().map(|points| points.iter().map(|(x, y)| (*x, y + 0.014)).collect()).collect();
    d.cut(&lower, tone([0.0; 3], 0.22), tone([0.0; 3], 0.30));
    d.cut(&gear, white(1.0), tone([0.84, 0.84, 0.86], 1.0));
}

/// Glimt's own shark on a pale tile, so that the blue of it stands out.
fn start(d: &Pen) {
    d.fill(&tile(0.0), white(1.0), tone([0.80, 0.88, 0.98], 1.0));
    // A thin line around it, or it would have no edge over a light picture.
    d.line(&tile(0.012), tone([0.16, 0.30, 0.55], 0.20), 0.022);
    rim(d, 0.55);
    let side = SIZE * 0.84;
    d.g.emblem(rect(d.r.left + (SIZE - side) * 0.5, d.r.top + (SIZE - side) * 0.5, side, side));
}

/// Three controls that slide, on a dark tile.
fn quick(d: &Pen) {
    d.fill(&tile(0.0), tone([0.30, 0.32, 0.37], 1.0), tone([0.13, 0.14, 0.17], 1.0));
    rim(d, 0.24);
    for (x, at) in [(0.30, 0.36), (0.50, 0.62), (0.70, 0.44)] {
        d.fill(&stroke(&[(x, 0.24), (x, 0.76)], 0.05), white(0.34), white(0.34));
        d.fill(&stroke(&[(x, at), (x, 0.76)], 0.05), white(0.90), white(0.90));
        d.fill(&circle(x, at + 0.018, 0.085), tone([0.0; 3], 0.28), tone([0.0; 3], 0.28));
        d.fill(&circle(x, at, 0.085), white(1.0), tone([0.84, 0.84, 0.86], 1.0));
    }
}

fn folder(d: &Pen) {
    // The back with its tab, and the front before it.
    let back = rounded(&[(0.0, 0.10, 0.075), (0.37, 0.10, 0.06), (0.45, 0.185, 0.05), (1.0, 0.185, 0.075), (1.0, 0.86, 0.075), (0.0, 0.86, 0.075)]);
    d.fill(&back, tone([0.29, 0.62, 0.91], 1.0), tone([0.22, 0.52, 0.84], 1.0));
    let front = rounded(&[(0.0, 0.275, 0.07), (1.0, 0.275, 0.07), (1.0, 0.92, 0.085), (0.0, 0.92, 0.085)]);
    let shadow: Points = front.iter().map(|(x, y)| (*x, y - 0.014)).collect();
    d.fill(&shadow, tone([0.05, 0.25, 0.50], 0.32), tone([0.05, 0.25, 0.50], 0.0));
    d.fill(&front, tone([0.52, 0.80, 0.98], 1.0), tone([0.27, 0.59, 0.92], 1.0));
    d.fill(&stroke(&[(0.055, 0.288), (0.945, 0.288)], 0.022), white(0.50), white(0.40));
}

fn downloads(d: &Pen) {
    folder(d);
    // Pressed into it: dark, with light on the lower edge.
    for (down, color) in [(0.016, white(0.30)), (0.0, tone([0.11, 0.38, 0.69], 0.88))] {
        let y = 0.605 + down;
        d.cut(&[circle(0.5, y, 0.195), circle(0.5, y, 0.160)], color, color);
        d.fill(&stroke(&[(0.5, y - 0.090), (0.5, y + 0.080)], 0.040), color, color);
        d.fill(&stroke(&[(0.427, y + 0.018), (0.5, y + 0.090), (0.573, y + 0.018)], 0.040), color, color);
    }
}

/// A bin of frosted glass. When there is something in it, old newspapers and photos stand up over the edge.
fn trash(d: &Pen, full: bool) {
    // The opening, seen from a little above, and the front under it.
    let mouth = rounded(&[(0.040, 0.025, 0.105), (0.960, 0.025, 0.105), (0.945, 0.185, 0.105), (0.055, 0.185, 0.105)]);
    let front = rounded(&[(0.047, 0.10, 0.0), (0.060, 0.185, 0.090), (0.940, 0.185, 0.090), (0.953, 0.10, 0.0), (0.850, 1.0, 0.110), (0.150, 1.0, 0.110)]);
    // A soft edge of shadow, without which it would vanish on a white ground.
    let whole = rounded(&[(0.036, 0.020, 0.110), (0.964, 0.020, 0.110), (0.948, 0.17, 0.05), (0.850, 1.0, 0.110), (0.150, 1.0, 0.110), (0.052, 0.17, 0.05)]);
    for (width, dark) in [(0.060, 0.03), (0.036, 0.05), (0.018, 0.07)] {
        d.line(&whole, tone([0.08, 0.09, 0.13], dark), width);
    }
    // The wall at the back is darker, because the light falls on it from the front.
    d.fill(&mouth, tone([0.43, 0.44, 0.46], 0.66), tone([0.60, 0.61, 0.63], 0.60));
    d.line(&mouth, white(0.88), 0.020);
    if full {
        paper(d);
    }
    d.fill(&front, tone([0.70, 0.71, 0.73], 0.74), tone([0.90, 0.905, 0.92], 0.93));
    if full {
        // What lies in it shows through, so blurred that only its colours are left.
        for (x, y, radius, color) in [
            (0.27, 0.34, 0.24, tone([0.30, 0.31, 0.35], 0.20)), (0.44, 0.30, 0.17, tone([0.98, 0.76, 0.12], 0.24)), (0.62, 0.32, 0.20, tone([0.96, 0.32, 0.56], 0.21)),
            (0.78, 0.34, 0.18, tone([0.16, 0.52, 0.96], 0.25)), (0.50, 0.52, 0.30, white(0.20)), (0.33, 0.62, 0.22, tone([0.40, 0.42, 0.48], 0.11)), (0.68, 0.66, 0.20, tone([0.44, 0.46, 0.54], 0.09)),
        ] {
            d.glow(x, y, radius, color);
        }
    }
    // The glass is thicker where it bends: along both sides and at the bottom.
    d.shade(&front, (0.095, 0.55), (0.215, 0.535), white(0.52));
    d.shade(&front, (0.905, 0.55), (0.785, 0.535), white(0.52));
    d.shade(&front, (0.5, 1.0), (0.5, 0.80), white(0.55));
    // Just under the edge it is a little darker.
    d.shade(&front, (0.5, 0.17), (0.5, 0.30), tone([0.20, 0.21, 0.25], 0.16));
    // The floor, and the light on the lower edge.
    let floor = |y: f32, half: f32| -> Points { (0..=12).map(|i| i as f32 / 6.0 - 1.0).map(|t| (0.5 + half * t, y - 0.022 * t.abs().powi(5))).collect() };
    d.fill(&stroke(&floor(0.960, 0.315), 0.013), tone([0.30, 0.31, 0.36], 0.30), tone([0.30, 0.31, 0.36], 0.30));
    d.fill(&stroke(&floor(0.986, 0.300), 0.016), white(0.95), white(0.95));
    // The edge of the opening that is nearest lies before everything.
    let near: Points = (0..=32).map(|i| i as f32 / 32.0).map(|t| {
        let turn = std::f32::consts::PI * (1.0 - t);
        // Flat in the middle and round at the ends.
        let (x, y) = (turn.cos(), turn.sin());
        (0.5 + 0.450 * x.signum() * x.abs().powf(0.34), 0.100 + 0.085 * y.powf(0.60))
    }).collect();
    d.fill(&stroke(&near, 0.028), white(1.0), white(0.98));
}

/// What stands up over the edge of the bin.
fn paper(d: &Pen) {
    let sheet = |points: &[(f32, f32)], top: f32, bottom: f32| d.fill(points, tone([top, top, top + 0.012], 1.0), tone([bottom, bottom, bottom + 0.018], 1.0));
    // A crumpled newspaper, every fold with a light of its own.
    sheet(&[(0.085, 0.17), (0.080, 0.100), (0.115, 0.060), (0.180, 0.045), (0.150, -0.010), (0.205, -0.045), (0.290, -0.030), (0.365, -0.058), (0.375, 0.010), (0.350, 0.050), (0.420, 0.085), (0.435, 0.17)], 0.93, 0.70);
    sheet(&[(0.180, 0.045), (0.150, -0.010), (0.205, -0.045), (0.235, 0.020)], 0.80, 0.66);
    sheet(&[(0.180, 0.045), (0.235, 0.020), (0.265, 0.095), (0.215, 0.17), (0.155, 0.110)], 0.58, 0.44);
    sheet(&[(0.350, 0.050), (0.420, 0.085), (0.435, 0.17), (0.330, 0.17), (0.300, 0.105)], 0.74, 0.55);
    sheet(&[(0.085, 0.17), (0.080, 0.100), (0.115, 0.060), (0.155, 0.110), (0.150, 0.17)], 0.88, 0.72);
    let print = tone([0.13, 0.14, 0.17], 0.62);
    for n in 0..4 {
        let y = -0.012 + n as f32 * 0.021;
        d.fill(&stroke(&[(0.258 + n as f32 * 0.006, y + 0.004), (0.350 - n as f32 * 0.004, y - 0.016)], 0.0095), print, print);
    }
    // Something yellow behind the photo.
    let yellow = rounded(&[(0.395, 0.17, 0.0), (0.425, 0.050, 0.02), (0.490, 0.068, 0.02), (0.560, 0.020, 0.02), (0.575, 0.17, 0.0)]);
    d.fill(&yellow, tone([1.0, 0.86, 0.22], 1.0), tone([0.88, 0.62, 0.04], 1.0));
    d.fill(&[(0.490, 0.068), (0.525, 0.045), (0.515, 0.17), (0.455, 0.17)], tone([0.80, 0.56, 0.02], 0.55), tone([0.80, 0.56, 0.02], 0.55));
    // A blue sheet that has rolled up at the right.
    let blue = rounded(&[(0.785, 0.17, 0.0), (0.800, 0.065, 0.03), (0.868, 0.040, 0.03), (0.895, -0.045, 0.03), (0.950, -0.030, 0.03), (0.946, 0.10, 0.02), (0.920, 0.17, 0.0)]);
    d.fill(&blue, tone([0.36, 0.80, 0.98], 1.0), tone([0.04, 0.42, 0.76], 1.0));
    d.fill(&[(0.868, 0.040), (0.900, -0.030), (0.912, 0.050), (0.885, 0.17), (0.850, 0.17)], tone([0.02, 0.36, 0.68], 0.55), tone([0.02, 0.30, 0.60], 0.60));
    // A photo with a white border, lying askew and a little bent. Its colours run from one side to the other.
    let (corner, along, down) = ((0.565, -0.055), (0.268, 0.085), (-0.085, 0.215));
    let on = |u: f32, v: f32| {
        let bend = -0.030 * (u * std::f32::consts::PI).sin();
        (corner.0 + along.0 * u + down.0 * v, (corner.1 + along.1 * u + down.1 * v + bend).min(0.172))
    };
    let side = |v: f32, from: f32, to: f32| (0..=10).map(move |i| from + (to - from) * i as f32 / 10.0).map(move |u| (u, v));
    let border: Points = side(0.0, 0.0, 1.0).chain(side(1.0, 1.0, 0.0)).map(|(u, v)| on(u, v)).collect();
    d.line(&border, tone([0.05, 0.06, 0.10], 0.20), 0.016);
    d.fill(&border, white(1.0), tone([0.90, 0.90, 0.93], 1.0));
    const COLOURS: [[f32; 3]; 6] = [[0.16, 0.78, 1.0], [0.20, 0.45, 1.0], [0.62, 0.30, 0.96], [1.0, 0.24, 0.52], [1.0, 0.52, 0.18], [1.0, 0.84, 0.26]];
    for n in 0..24 {
        let t = n as f32 / 23.0 * 4.999;
        let (a, b) = (COLOURS[t as usize], COLOURS[t as usize + 1]);
        let mix = |light: f32| tone(std::array::from_fn(|k| (a[k] + (b[k] - a[k]) * t.fract()) * (1.0 - light) + light), 1.0);
        let from = 0.08 + 0.84 * n as f32 / 24.0;
        let strip: Points = side(0.11, from, 0.92).chain(side(1.0, 0.92, from)).map(|(u, v)| on(u, v)).collect();
        d.fill(&strip, mix(0.16), mix(0.0));
    }
}
