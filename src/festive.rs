//! Christmas trim for December: a Santa hat on the island and snow along the top of the dock.
//! All of it is still drawing, with no timer and nothing to remember but the switch.

use crate::draw::{Color, Gfx, Rect, rect, white};
use crate::logic::State;
use windows::Win32::Foundation::SYSTEMTIME;

pub fn on(now: &SYSTEMTIME, state: &State) -> bool {
    now.wMonth == 12 && !state.no_festive
}

const fn rgba(r: f32, g: f32, b: f32, a: f32) -> Color {
    Color { r, g, b, a }
}

/// The points along curves that follow one another. Each has two handles and an end, and begins where the one before it ended.
fn curve(from: (f32, f32), parts: &[[(f32, f32); 3]]) -> Vec<(f32, f32)> {
    let mut points = vec![from];
    let mut start = from;
    for &[a, b, end] in parts {
        points.extend((1..=12).map(|i| {
            let t = i as f32 / 12.0;
            let u = 1.0 - t;
            let at = |p0: f32, p1: f32, p2: f32, p3: f32| u * u * u * p0 + 3.0 * u * u * t * p1 + 3.0 * u * t * t * p2 + t * t * t * p3;
            (at(start.0, a.0, b.0, end.0), at(start.1, a.1, b.1, end.1))
        }));
        start = end;
    }
    points
}

/// A Santa hat that sits askew, with the middle of its brim at `(x, y)`. At size 1 it is 25 wide and stands 12 above that point.
pub fn hat(g: &Gfx, x: f32, y: f32, s: f32) {
    let place = |points: &[(f32, f32)], down: f32| points.iter().map(|p| (x + p.0 * s + down * 0.6, y + p.1 * s + down)).collect::<Vec<_>>();
    let dot = |dx: f32, dy: f32, radius: f32, color: Color| g.fill(rect(x + (dx - radius) * s, y + (dy - radius) * s, 2.0 * radius * s, 2.0 * radius * s), radius * s, color);
    let band = |left: f32, top: f32, wide: f32, high: f32, color: Color| g.fill(rect(x + left * s, y + top * s, wide * s, high * s), high * s / 2.0, color);
    // Up from the right of the brim, over the fold, down the hanging end and back along its inner side.
    let cone = curve((9.5, 0.0), &[
        [(7.5, -5.5), (4.5, -11.8), (-1.0, -12.0)],
        [(-7.5, -12.2), (-13.0, -8.0), (-14.8, -2.0)],
        [(-14.0, -1.6), (-12.8, -1.4), (-11.8, -1.8)],
        [(-10.8, -5.2), (-8.8, -7.0), (-6.2, -6.4)],
        [(-7.6, -4.4), (-8.6, -2.4), (-9.0, 0.0)],
    ]);
    g.tilted(-18.0, x, y, || {
        // A soft shadow on what it sits on.
        for down in [0.8, 1.8] {
            g.shape(&place(&cone, down), rgba(0.02, 0.02, 0.06, 0.14), rgba(0.02, 0.02, 0.06, 0.14), false);
            band(-11.5 + down * 0.6, -2.4 + down, 23.0, 6.6, rgba(0.02, 0.02, 0.06, 0.14));
        }
        g.shape(&place(&cone, 0.0), rgba(0.95, 0.20, 0.20, 1.0), rgba(0.62, 0.04, 0.10, 1.0), false);
        // The shade under the fold, and the light along the back of it.
        let fold = curve((-6.4, -6.2), &[[(-4.0, -9.2), (0.0, -10.0), (3.4, -8.0)], [(-0.4, -7.8), (-4.0, -6.0), (-6.8, -3.2)]]);
        g.shape(&place(&fold, 0.0), rgba(0.40, 0.0, 0.07, 0.75), rgba(0.48, 0.0, 0.08, 0.20), false);
        g.line(&place(&curve((6.8, -4.6), &[[(4.4, -9.4), (1.4, -10.6), (-2.6, -10.6)], [(-7.0, -10.4), (-10.2, -8.0), (-12.2, -4.8)]]), 0.0), rgba(1.0, 0.55, 0.50, 0.55), 1.2 * s);
        // The brim: fur, with its shaded side downwards.
        let (shade, fur) = (rgba(0.74, 0.80, 0.93, 1.0), rgba(0.98, 0.985, 1.0, 1.0));
        (0..9).for_each(|i| dot(-9.6 + 2.4 * i as f32, 2.0 + 0.3 * (i as f32 * 2.3).sin(), 1.8, shade));
        band(-11.3, -2.4, 22.6, 5.6, fur);
        (0..9).for_each(|i| dot(-9.6 + 2.4 * i as f32, -1.4 + 0.3 * (i as f32 * 3.7).sin(), 1.6, fur));
        (0..6).for_each(|i| dot(-8.0 + 3.3 * i as f32, 0.2 + 0.9 * (i as f32 * 1.9).sin(), 0.7, white(1.0)));
        // The tassel at the end of the fold.
        let (tx, ty) = (-13.6, -0.6);
        dot(tx + 0.5, ty + 0.9, 3.5, rgba(0.02, 0.02, 0.06, 0.16));
        for i in 0..9 {
            let (sin, cos) = (i as f32 * std::f32::consts::TAU / 9.0).sin_cos();
            dot(tx + 2.5 * cos, ty + 2.5 * sin, 1.25, if sin > 0.2 { shade } else { fur });
        }
        dot(tx, ty, 2.9, fur);
        dot(tx - 0.8, ty - 0.9, 1.3, white(1.0));
    });
}

/// Snow that has drifted along the top of the sheet `r`, whose corners are `radius` round.
/// It mounds a little above the edge, hangs a little over it and thins out towards the corners.
pub fn snow(g: &Gfx, r: Rect, radius: f32, now: &SYSTEMTIME) {
    let radius = radius.min((r.bottom - r.top) / 2.0);
    let (first, last) = (r.left + radius * 0.3, r.right - radius * 0.3);
    if last - first < 24.0 {
        return;
    }
    // It gathers through the day, and there is already a good deal in the morning.
    let depth = 4.6 + 1.8 * (now.wHour * 60 + now.wMinute) as f32 / 1440.0;
    let middle = (r.left + r.right) / 2.0;
    // Where the edge of the sheet is: straight, and then down round the corner.
    let edge = |x: f32| {
        let into = (radius - (x - r.left).min(r.right - x)).max(0.0);
        r.top + radius - (radius * radius - into * into).max(0.0).sqrt()
    };
    let fade = |x: f32| {
        let t = ((x - first).min(last - x) / 26.0).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    // Drifts of uneven width and depth, from waves that never fall into step. Counted from the middle, so they stay put while the dock grows.
    let drift = |x: f32, turn: f32| {
        let x = x - middle;
        (0.55 + 0.24 * (x / 19.0 + turn).sin() + 0.15 * (x / 7.6 + 2.3 * turn).sin() + 0.14 * (x / 53.0 + 3.1 * turn).sin()).max(0.06)
    };
    let under = |x: f32| edge(x) + fade(x) * (0.6 + depth * drift(x, 0.4).powf(1.5));
    let steps = ((last - first) / 1.5).ceil() as usize;
    let places: Vec<f32> = (0..=steps).map(|i| first + (last - first) * i as f32 / steps as f32).collect();
    let above: Vec<(f32, f32)> = places.iter().map(|&x| (x, edge(x) - fade(x) * (0.5 + 2.4 * drift(x, 1.9)))).collect();
    let below: Vec<(f32, f32)> = places.iter().map(|&x| (x, under(x))).collect();
    let closed = |lower: &[(f32, f32)]| above.iter().chain(lower.iter().rev()).copied().collect::<Vec<_>>();
    let lowered: Vec<(f32, f32)> = places.iter().map(|&x| (x, under(x) + 1.7 * fade(x))).collect();
    let shade = rgba(0.22, 0.34, 0.62, 0.26);
    g.shape(&closed(&lowered), shade, shade, false);
    g.shape(&closed(&below), rgba(1.0, 1.0, 1.0, 0.98), rgba(0.77, 0.85, 1.0, 0.96), false);
    g.line(&below, rgba(0.56, 0.69, 0.96, 0.55), 0.9);
    g.line(&above, white(0.92), 0.8);
    // A few small lumps that are about to let go.
    let round = |x: f32, y: f32, radius: f32, color: Color| g.fill(rect(x - radius, y - radius, 2.0 * radius, 2.0 * radius), radius, color);
    for i in 0..((last - first) / 58.0) as usize {
        let x = first + 24.0 + 58.0 * i as f32 + 17.0 * (i as f32 * 2.4 + 0.7).sin();
        if fade(x) > 0.7 {
            let (size, y) = (1.3 + 1.1 * (i as f32 * 1.9).sin().abs(), under(x));
            round(x, y + 1.1, size, shade);
            round(x, y, size, rgba(0.86, 0.91, 1.0, 0.98));
            round(x - 0.3, y - 0.4, size * 0.6, white(0.95));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::draw::Picture;
    use crate::logic::{PLACES, place_at};
    use crate::view::{App, Kind};
    use crate::{look, view};
    use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};

    fn day(month: u16, day: u16) -> SYSTEMTIME {
        SYSTEMTIME { wYear: 2026, wMonth: month, wDay: day, wDayOfWeek: 3, wHour: 8, wMinute: 12, ..Default::default() }
    }

    #[test]
    fn only_in_december_and_until_switched_off() {
        let mut state = State::new();
        assert!(on(&day(12, 1), &state) && on(&day(12, 31), &state));
        assert!(!on(&day(11, 30), &state) && !on(&day(1, 1), &state));
        state.no_festive = true;
        assert!(!on(&day(12, 24), &state));
        assert!(State::parse(&state.to_text()).no_festive && !State::parse(&State::new().to_text()).no_festive);
    }

    fn drawn(g: &Gfx, app: &App, kind: Kind) -> (usize, usize, Vec<u8>) {
        let (w, h) = app.size(kind);
        let pixels = g.canvas(w as i32, h as i32, 1.0, |g| _ = app.paint(g, kind), |_, pixels| Ok(pixels.to_vec())).unwrap();
        (w as usize, h as usize, pixels)
    }

    /// Against the same drawing in November: the hat stays at the left end of the pill and the snow along the top of the dock.
    #[test]
    fn the_trim_stays_where_it_belongs() {
        _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let mut g = Gfx::new().unwrap();
        g.screen = (1600.0, 900.0);
        for name in ["Glimt", "Windows 95", "Soft"] {
            let mut state = State::new();
            state.look = look::named(name).unwrap();
            let mut app = App::new(state, day(11, 23));
            let changed = |g: &Gfx, app: &mut App, kind| {
                app.now = day(11, 23);
                let before = drawn(g, app, kind);
                app.now = day(12, 23);
                let after = drawn(g, app, kind);
                let wide = before.0;
                let changed: Vec<(usize, usize)> = (0..before.2.len() / 4).filter(|i| (0..4).any(|c| before.2[i * 4 + c].abs_diff(after.2[i * 4 + c]) > 8)).map(|i| (i % wide, i / wide)).collect();
                assert!(changed.len() > 100, "{name}: {kind:?} has its trim");
                (wide, changed)
            };
            let (wide, hat) = changed(&g, &mut app, Kind::Island);
            // The pill is in the middle of its window, and the hat is at its left end, above its text and its picture.
            let left = wide as f32 / 2.0 - app.pill / 2.0;
            assert!(hat.iter().all(|&(x, y)| (x as f32) > left - 8.0 && (x as f32) < left + 31.0 && y < 22), "{name}: {:?}", hat.iter().fold((999, 0, 0), |a, p| (a.0.min(p.0), a.1.max(p.0), a.2.max(p.1))));
            let top = app.dock_top() as usize;
            let (wide, snow) = changed(&g, &mut app, Kind::Dock);
            assert!(snow.iter().all(|&(x, y)| y + 5 >= top && y <= top + 13 && x + 1 >= view::SIDE as usize && x <= wide - view::SIDE as usize + 1), "{name}: rows {:?}", snow.iter().fold((999, 0), |a, p| (a.0.min(p.1), a.1.max(p.1))));
        }
    }

    /// Island and dock three times as large, over a dark and a light wallpaper, in the styles that differ most.
    #[test]
    fn the_trim_as_it_looks() {
        _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let mut g = Gfx::new().unwrap();
        g.screen = (1600.0, 900.0);
        const ZOOM: f32 = 3.0;
        for (wall_name, wall_file) in [("dark", "svart-hal"), ("light", "pastell")] {
            let file = format!("{}\\bilder\\{wall_file}.jpg", env!("CARGO_MANIFEST_DIR"));
            g.load_wallpaper(&file);
            let wall = g.bitmap(&g.picture_from_file(&file, 1600, 900).unwrap()).unwrap();
            for variant in ["glimt", "glass", "mac", "wide", "95", "islands"] {
                let mut state = State::new();
                match variant {
                    "glass" => {
                        state.look = look::named("Liquid Glass").unwrap();
                        state.bring_glass_dock();
                        assert!(state.liquid());
                    }
                    "mac" => state.switch_mac(),
                    "wide" => (state.wide, state.place) = (2, place_at(PLACES[0].0, 1)),
                    "95" => state.look = look::named("Windows 95").unwrap(),
                    "islands" => state.look = look::named("Glass Islands").unwrap(),
                    _ => {}
                }
                let mut app = App::new(state, day(12, 23));
                if variant == "mac" {
                    app.desktop_size.0 = 720.0;
                }
                if variant == "wide" {
                    app.room = 720.0;
                }
                let ((island_wide, island_high), (dock_wide, dock_high)) = (app.size(Kind::Island), app.size(Kind::Dock));
                let (w, h) = (island_wide.max(dock_wide).ceil(), (island_high + dock_high).ceil() + 8.0);
                let (w_px, h_px) = ((w * ZOOM) as i32, (h * ZOOM) as i32);
                let picture = g.canvas(w_px, h_px, ZOOM, |g| {
                    g.picture(&wall, rect(0.0, 0.0, 1600.0 / 2.0, 900.0 / 2.0), 0.0, 1.0);
                    app.paint(g, Kind::Island);
                    g.smaller(0.0, island_high + 8.0, 1.0, || _ = app.paint(g, Kind::Dock));
                }, |_, pixels| Ok(Picture { width: w_px as u32, height: h_px as u32, pixels: pixels.to_vec() })).unwrap();
                crate::draw::save_png(&g.images, &format!("glimt-jul-{variant}-{wall_name}.png"), picture.width, picture.height, &picture.pixels).unwrap();
            }
        }
    }
}
