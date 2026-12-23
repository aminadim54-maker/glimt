//! The clock that stands in the picture: the wallpaper draws the time once a minute, and the scene lays it in where only its sky is painted,
//! so that the mountains, or the shark, pass in front of the digits. The clock widget gives way while it does.

use crate::draw::{Gfx, rect, white};
use crate::logic::{CLOCKS, State};
use crate::wallpaper::{Painter, SCENES, Show};
use windows::Win32::Foundation::SYSTEMTIME;
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
use windows::core::Result;

/// The wallpapers that have something for the time to stand behind.
pub const FITS: [&str; 5] = ["Toppar", "Dalen", "Horisont", "Höstdal", "Hajen"];

/// The texture with the time. Its digits stand in the middle and are `FACE_INK` of its height, which the shader counts on.
pub const SIZE: (u32, u32) = (1536, 480);
/// The slot of `timeFace` in wallpaper.hlsl.
const SLOT: u32 = 7;

pub fn fits(scene: &str) -> bool {
    FITS.contains(&scene)
}

/// Whether the wallpaper shows the clock itself. The style is the last among the clocks.
pub fn wanted(state: &State, scene: &str) -> bool {
    state.clock == CLOCKS && fits(scene)
}

/// The time as white ink on nothing, as rows of BGRA pixels.
pub fn pixels(g: &Gfx, hour: u16, minute: u16) -> Result<Vec<u8>> {
    let (wide, high) = (SIZE.0 as i32, SIZE.1 as i32);
    let time = format!("{hour:02}:{minute:02}");
    g.canvas(wide, high, 1.0, |g| _ = g.centred(&time, rect(0.0, -35.0, wide as f32, high as f32), 534.0, 700, 0.0, &[(0.0, 0.0, white(1.0))]), |_, pixels| Ok(pixels.to_vec()))
}

/// What the wallpaper process keeps of the clock.
#[derive(Default)]
pub struct Face {
    g: Option<Gfx>,
    /// The minute that is in the texture, None for no clock.
    last: Option<u16>,
}

impl Face {
    /// Draws the time again when the minute or the style has changed, and takes it away when it is not wanted.
    /// `on` is that the user has chosen this clock.
    pub fn keep(&mut self, painter: &Painter, scene: &str, on: bool, now: &SYSTEMTIME) -> Result<()> {
        let minute = (on && fits(scene)).then(|| now.wHour * 60 + now.wMinute);
        // Set before the drawing, so that a failure is tried again the next minute and not for every picture.
        if std::mem::replace(&mut self.last, minute) == minute {
            return Ok(());
        }
        if minute.is_none() {
            self.g = None; // it takes memory for nothing until the clock is wanted again
            return painter.show_at(SLOT, 1, 1, &[0; 4]);
        }
        if self.g.is_none() {
            // Drawing text needs COM, and a scene without maps has not asked for it.
            _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
            self.g = Some(Gfx::new()?);
        }
        let drawn = pixels(self.g.as_ref().unwrap(), now.wHour, now.wMinute);
        if drawn.is_err() {
            self.g = None; // a new one the next time
        }
        painter.show_at(SLOT, SIZE.0, SIZE.1, &drawn?)
    }
}

impl crate::Glimt {
    /// The clock widget gives way while the wallpaper shows the time, and is back as soon as no wallpaper of Glimt's runs.
    pub fn hide_clock(&mut self) {
        let running = self.wallpaper.as_mut().is_some_and(|process| matches!(process.try_wait(), Ok(None)));
        let behind = running && matches!(&self.shows, Some(Show::Scene(scene)) if wanted(&self.app.state, SCENES[*scene]));
        let visible = self.app.state.clock > 0 && !behind;
        if std::mem::replace(&mut self.surface(crate::view::Kind::Clock).visible, visible) != visible {
            self.stale(crate::view::Kind::Clock);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_time_is_drawn_for_the_wallpapers_that_can_show_it() {
        let mut state = State::new();
        let plain = crate::wallpaper::look_of(&state, "Toppar");
        assert!(!wanted(&state, "Toppar"));
        state.clock = CLOCKS;
        assert!(FITS.iter().all(|scene| wanted(&state, scene) && SCENES.contains(scene)) && !wanted(&state, "Norrsken"));
        assert_eq!(crate::wallpaper::look_of(&state, "Toppar"), plain + 216, "nothing else in the look changes");
        assert!(State::parse(&state.to_text()).clock == CLOCKS);
        // On a thread of its own, which has not asked for COM, as in the process of the wallpaper.
        std::thread::spawn(|| {
            _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
            let g = Gfx::new().unwrap();
            let (wide, high) = (SIZE.0 as usize, SIZE.1 as usize);
            for (hour, minute) in [(0, 0), (8, 0), (11, 11), (20, 26), (23, 59)] {
                let drawn = pixels(&g, hour, minute).unwrap();
                let ink: Vec<(usize, usize)> = (0..wide * high).filter(|i| drawn[i * 4 + 3] > 128).map(|i| (i % wide, i / wide)).collect();
                let (top, bottom) = (ink.iter().map(|p| p.1).min().unwrap(), ink.iter().map(|p| p.1).max().unwrap() + 1);
                let (left, right) = (ink.iter().map(|p| p.0).min().unwrap(), ink.iter().map(|p| p.0).max().unwrap() + 1);
                let part = ink.len() as f32 / (wide * high) as f32;
                assert!((0.08..0.5).contains(&part) && left > 8 && right < wide - 8 && top > 8 && bottom < high - 8, "{hour}:{minute} {part} {left}..{right} {top}..{bottom}");
                assert!((top + bottom).abs_diff(high) <= 12 && ((bottom - top) as f32 / high as f32 - 0.81).abs() < 0.03, "the shader counts on the digits' place: {top}..{bottom}");
            }
        }).join().unwrap();
    }
}
