//! Styles for the dock. The ideas come from the pictures of the themes in Windows 11 Taskbar Styler; everything here is drawn by Glimt.

use crate::draw::{Color, Gfx, Rect, rect, white};
use crate::logic::Rgb;

const fn c(hex: u32, a: f32) -> Color {
    Color { r: (hex >> 16 & 255) as f32 / 255.0, g: (hex >> 8 & 255) as f32 / 255.0, b: (hex & 255) as f32 / 255.0, a }
}
const NONE: Color = c(0, 0.0);

#[derive(Clone, Copy, PartialEq)]
pub enum Parts {
    /// One sheet behind everything.
    Whole,
    /// One behind the programs and one behind the symbols at the end.
    Two,
    /// No sheet, only a tile behind each button.
    Loose,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Mark {
    Line,
    Dot,
    Wide,
    /// Like `Wide`, but on the other side.
    Above,
}

#[derive(Clone, Copy)]
pub struct Look {
    pub name: &'static str,
    pub parts: Parts,
    pub top: Color,
    pub bottom: Color,
    /// The upper half shines, like in Windows Vista.
    pub gloss: bool,
    /// The tiles stand out of the sheet like soft plastic or clay, lit from the top left.
    pub raised: bool,
    pub edge: Color,
    pub radius: f32,
    pub tile: Color,
    pub tile_edge: Color,
    pub tile_radius: f32,
    /// The tiles are only for programs, not for the symbols at the end.
    pub only_apps: bool,
    /// Behind the program in front.
    pub front: Color,
    pub front_edge: Color,
    pub start: Color,
    pub mark: Mark,
    /// The colour of the day if it has none.
    pub mark_color: Color,
    pub ink: Rgb,
}

const WHITE: Rgb = [1.0, 1.0, 1.0];
const DARK: Rgb = [0.07, 0.08, 0.11];

const BASE: Look = Look {
    name: "Glimt",
    parts: Parts::Whole,
    top: NONE,
    bottom: NONE,
    gloss: false,
    raised: false,
    edge: NONE,
    radius: 8.0,
    tile: NONE,
    tile_edge: NONE,
    tile_radius: 8.0,
    only_apps: false,
    front: NONE,
    front_edge: NONE,
    start: NONE,
    mark: Mark::Dot,
    mark_color: c(0xffffff, 0.85),
    ink: WHITE,
};

const fn sheet(name: &'static str, color: Color, radius: f32) -> Look {
    Look { name, top: color, bottom: color, radius, ..BASE }
}

/// From one colour at the top to another at the bottom.
const fn shade(name: &'static str, top: Color, bottom: Color, radius: f32) -> Look {
    Look { name, top, bottom, radius, ..BASE }
}

/// The first is Glimt's own glass, which is drawn in another way.
pub const LOOKS: [Look; 61] = [
    BASE,
    sheet("TranslucentTaskbar", NONE, 0.0),
    Look { parts: Parts::Two, edge: c(0xffffff, 0.08), ..sheet("DockLike", c(0x1b2032, 0.90), 8.0) },
    Look { front: c(0xffffff, 0.14), mark: Mark::Wide, mark_color: c(0x4cc2ff, 1.0), ..sheet("SimplyTransparent", c(0x000000, 0.18), 0.0) },
    Look { parts: Parts::Loose, tile: c(0x2a1c17, 0.86), tile_edge: c(0xffffff, 0.10), front: c(0x5a4034, 0.95), ..sheet("Squircle", NONE, 8.0) },
    Look { parts: Parts::Loose, tile: c(0x17131b, 0.88), tile_radius: 7.0, front: c(0x3a3142, 0.95), mark: Mark::Line, ..sheet("Matter", NONE, 7.0) },
    Look { tile: c(0x3f83f3, 0.75), tile_radius: 3.0, front: c(0x163f9c, 1.0), start: c(0x3f9a3c, 1.0), edge: c(0x7db1ff, 0.7), mark_color: NONE, ..shade("WinXP", c(0x4a8ff5, 1.0), c(0x1c4fc0, 1.0), 0.0) },
    Look { tile: c(0x2c2c30, 0.95), tile_radius: 22.0, front_edge: c(0x6fb7e8, 1.0), ..sheet("Bubbles", c(0x0b0b0d, 0.92), 22.0) },
    Look { tile: c(0x393052, 0.85), tile_radius: 7.0, front: c(0x26233a, 1.0), front_edge: c(0xebbcba, 1.0), ink: [0.88, 0.85, 0.95], mark_color: c(0xebbcba, 1.0), ..sheet("RosePine", c(0x232136, 0.62), 10.0) },
    Look { gloss: true, front: c(0xffffff, 0.16), front_edge: c(0xffffff, 0.30), tile_radius: 4.0, edge: c(0xffffff, 0.35), mark: Mark::Line, ..shade("WinVista", c(0x707c88, 0.82), c(0x0a0d12, 0.94), 0.0) },
    Look { tile: c(0x8d2b33, 0.55), tile_radius: 4.0, front: c(0xa8323a, 0.95), front_edge: c(0xff6b6b, 0.9), mark: Mark::Line, mark_color: c(0xff8a80, 1.0), ..sheet("CleanSlate", c(0x551920, 0.92), 0.0) },
    Look { front: c(0x5fd0d8, 0.95), tile_radius: 2.0, mark: Mark::Wide, mark_color: c(0x5fd0d8, 1.0), ..sheet("Lucent", c(0x0c1a2b, 0.35), 0.0) },
    Look { front: c(0xffffff, 0.10), tile_radius: 4.0, mark: Mark::Line, mark_color: c(0x60cdff, 1.0), edge: c(0xffffff, 0.06), ..sheet("SunValley", c(0x1d2b40, 0.94), 0.0) },
    Look { front: c(0xffffff, 0.12), tile_radius: 5.0, mark: Mark::Line, ..sheet("SunValley (Legacy)", c(0x24344f, 0.86), 6.0) },
    Look { tile: c(0x474747, 0.95), tile_radius: 5.0, front: c(0x6a6a6a, 1.0), mark: Mark::Above, ..sheet("BottomDensy", c(0x000000, 0.97), 0.0) },
    Look { parts: Parts::Two, ink: DARK, mark_color: c(0x222222, 0.75), edge: c(0xffffff, 0.5), ..sheet("TaskbarXII", c(0xf2e6dc, 0.78), 5.0) },
    Look { parts: Parts::Loose, tile: c(0x000000, 1.0), tile_radius: 22.0, ink: [0.96, 0.78, 0.20], mark: Mark::Line, mark_color: c(0xffb02e, 1.0), ..sheet("xdark", NONE, 22.0) },
    Look { gloss: true, tile: c(0xffffff, 0.14), tile_edge: c(0xffffff, 0.28), tile_radius: 3.0, only_apps: true, front: c(0xcfe4f7, 0.42), front_edge: c(0xffffff, 0.7), edge: c(0xffffff, 0.4), ..shade("Windows7", c(0x6b7a8c, 0.72), c(0x141b24, 0.82), 0.0) },
    Look { tile: c(0xffffff, 0.07), tile_radius: 2.0, front: c(0x3f6fd0, 0.95), mark: Mark::Line, ..shade("Aeris", c(0x43309c, 0.94), c(0x241d7a, 0.96), 0.0) },
    Look { front: c(0x86612a, 0.95), tile_radius: 2.0, mark: Mark::Above, mark_color: c(0xe0a040, 1.0), edge: c(0xffffff, 0.08), ..sheet("Plasma", c(0x2b2f36, 0.98), 0.0) },
    Look { ink: DARK, edge: c(0xffffff, 0.8), front: c(0xffffff, 0.55), mark_color: c(0x2b4a7a, 0.9), ..shade("WindowGlass", c(0xdfe9f8, 0.72), c(0xb9cbe8, 0.72), 14.0) },
    Look { parts: Parts::Two, tile: c(0xffffff, 0.92), tile_radius: 10.0, only_apps: true, edge: c(0xffffff, 0.25), front: c(0xffffff, 1.0), front_edge: c(0xffb27a, 1.0), ..sheet("Surface", c(0xffffff, 0.18), 14.0) },
    Look { front: c(0x2a2211, 1.0), mark: Mark::Wide, mark_color: c(0xe3b341, 1.0), tile_radius: 4.0, ..sheet("Oversimplified", c(0x060606, 0.97), 0.0) },
    Look { edge: c(0xff7ab8, 0.45), mark_color: c(0xff8fc4, 1.0), ..shade("Luminosity", c(0x4a1740, 0.72), c(0x1a0a1c, 0.88), 6.0) },
    Look { parts: Parts::Two, ink: DARK, front: c(0xffffff, 0.8), mark: Mark::Line, mark_color: c(0xc46a1c, 1.0), edge: c(0xffffff, 0.6), tile_radius: 5.0, ..sheet("LayerMicaUI", c(0xe6eeec, 0.92), 6.0) },
    Look { front: c(0xffffff, 0.12), mark: Mark::Line, mark_color: c(0x7fc4ff, 1.0), ..shade("Fluid", c(0x164795, 0.96), c(0x10356f, 0.96), 0.0) },
    Look { mark: Mark::Line, mark_color: c(0xffffff, 0.45), ..sheet("TintedGlass", c(0x08080c, 0.62), 0.0) },
    Look { ink: DARK, front: c(0x000000, 0.09), mark_color: c(0x222222, 0.8), tile_radius: 6.0, ..sheet("TaskbarToStatusbar", c(0xffffff, 1.0), 0.0) },
    Look { parts: Parts::Two, edge: c(0xffffff, 0.12), mark_color: c(0x60cdff, 1.0), ..sheet("UltraWideFriendly", c(0x2c1c26, 0.74), 10.0) },
    Look { parts: Parts::Two, edge: c(0xffffff, 0.60), front: c(0xffffff, 0.22), tile_radius: 18.0, ..shade("LiquidGlass2", c(0xffffff, 0.30), c(0xffffff, 0.10), 22.0) },
    Look { edge: c(0x6f95d8, 0.35), front: c(0xffffff, 0.10), ..sheet("LiquidGlass (Legacy)", c(0x0a1630, 0.84), 12.0) },
    sheet("Borderless", c(0x1e3150, 0.96), 6.0),
    Look { parts: Parts::Loose, tile: c(0x0d1729, 0.92), tile_edge: c(0x5c7bb0, 0.25), tile_radius: 5.0, front: c(0x25406e, 0.95), mark: Mark::Line, ..sheet("Command Center", NONE, 5.0) },
    Look { edge: c(0xffffff, 0.22), mark: Mark::Wide, ..shade("FluentGlass", c(0x6a4a8a, 0.36), c(0x2a1c50, 0.52), 10.0) },
    Look { parts: Parts::Loose, tile: c(0x1b3346, 0.72), tile_edge: c(0xcfeaff, 0.42), tile_radius: 12.0, front: c(0x3f6d8c, 0.85), front_edge: c(0xffffff, 0.8), ..sheet("OS26 Liquid Glass", NONE, 12.0) },
    shade("FrostyGlass", c(0x8fa0dd, 0.18), c(0xc3a3d0, 0.42), 6.0),
    Look { edge: c(0xffffff, 0.22), ..shade("FrostedAcrylic", c(0xe8cf86, 0.46), c(0xb58a3c, 0.52), 4.0) },
    Look { tile: c(0x1d2328, 0.84), tile_radius: 22.0, front: c(0x4b5c68, 0.95), edge: c(0xffffff, 0.25), ..sheet("Pills", c(0xdfe8ec, 0.42), 10.0) },
    Look { front: c(0x081019, 1.0), tile_radius: 12.0, mark_color: c(0x8fb4d8, 0.9), ..sheet("Blob", c(0x182c42, 0.97), 0.0) },
    Look { tile: c(0x2e2e2e, 0.62), tile_edge: c(0x9b9b9b, 0.95), tile_radius: 0.0, front: c(0x4b4b4b, 0.75), front_edge: c(0xffffff, 1.0), edge: c(0x0a0a0a, 1.0), mark_color: c(0x7cc04a, 1.0), ..sheet("Minecraft Hotbar", c(0x1a1a1a, 0.70), 0.0) },
    Look { tile: c(0xe9edf1, 0.96), tile_radius: 12.0, only_apps: true, front: c(0xffffff, 1.0), edge: c(0xffffff, 0.10), ..sheet("One UI 8.5", c(0x11161b, 0.72), 22.0) },
    // Glimt's own.
    Look { tile: c(0xffffff, 0.06), tile_radius: 9.0, front: c(0xffffff, 0.16), edge: c(0xffffff, 0.14), mark: Mark::Line, ..shade("Graphite", c(0x3a3c42, 0.95), c(0x17181b, 0.97), 13.0) },
    Look { edge: c(0xffe3ec, 0.55), front: c(0xffffff, 0.26), tile_radius: 12.0, mark_color: c(0xffd9e6, 1.0), ..shade("Rosé", c(0xe58fb0, 0.62), c(0x8f4a78, 0.72), 20.0) },
    Look { edge: c(0xf2cf7a, 0.95), front: c(0x3a2c0c, 1.0), front_edge: c(0xf2cf7a, 0.8), tile_radius: 8.0, ink: [0.97, 0.87, 0.62], mark: Mark::Line, mark_color: c(0xf2cf7a, 1.0), ..shade("Gold", c(0x1c1708, 0.96), c(0x0b0903, 0.98), 12.0) },
    Look { front: c(0xff6a1a, 0.30), edge: c(0xff7a2a, 0.55), tile_radius: 10.0, mark: Mark::Wide, mark_color: c(0xff8a3a, 1.0), ..shade("Ember", c(0x2a0f08, 0.94), c(0x5c1a08, 0.94), 16.0) },
    Look { ink: DARK, edge: c(0xffffff, 0.75), front: c(0xffffff, 0.70), tile_radius: 14.0, mark_color: c(0x1f7a5c, 1.0), ..shade("Mint", c(0xc9f5e2, 0.90), c(0x93dcc0, 0.90), 22.0) },
    Look { edge: c(0x8fe0ff, 0.35), front: c(0x5fc8ff, 0.28), tile_radius: 10.0, mark: Mark::Line, mark_color: c(0x8fe0ff, 1.0), ..shade("Ocean", c(0x0b4a78, 0.90), c(0x041c38, 0.95), 16.0) },
    Look { parts: Parts::Loose, ink: DARK, tile: c(0xffc6e2, 0.94), tile_radius: 22.0, front: c(0xb8e6ff, 1.0), front_edge: c(0xffffff, 1.0), mark_color: c(0xff5fa8, 1.0), ..sheet("Candy", NONE, 22.0) },
    Look { tile: c(0x1b1b1d, 1.0), tile_edge: c(0xffffff, 0.06), tile_radius: 3.0, front: c(0xd02030, 0.92), mark: Mark::Above, mark_color: c(0xff4050, 1.0), ..shade("Carbon", c(0x111113, 0.98), c(0x050506, 0.99), 4.0) },
    Look { ink: DARK, edge: c(0x000000, 0.10), front: c(0x000000, 0.08), tile_radius: 6.0, mark: Mark::Line, mark_color: c(0xc4542c, 1.0), ..sheet("Paper", c(0xf7f2e8, 0.98), 10.0) },
    Look { parts: Parts::Two, edge: c(0x8c9cff, 0.30), front: c(0x8c9cff, 0.24), tile_radius: 10.0, mark_color: c(0xb9c4ff, 1.0), ..shade("Midnight", c(0x11163a, 0.94), c(0x070918, 0.97), 18.0) },
    Look { edge: c(0x35ffd0, 1.0), front: c(0x35ffd0, 0.16), front_edge: c(0xff3fb4, 1.0), tile_radius: 6.0, mark: Mark::Wide, mark_color: c(0xff3fb4, 1.0), ..sheet("Neon Edge", c(0x05070d, 0.90), 8.0) },
    Look { tile: c(0x000000, 0.16), tile_radius: 7.0, front: c(0xffdfae, 0.28), edge: c(0xe0a868, 0.60), ink: [1.0, 0.93, 0.82], mark_color: c(0xffd9a0, 1.0), ..shade("Wood", c(0x8a5630, 0.97), c(0x4e2c16, 0.98), 9.0) },
    Look { parts: Parts::Two, gloss: true, edge: c(0xffb0b8, 0.50), front: c(0xffffff, 0.24), tile_radius: 12.0, mark_color: c(0xffffff, 0.95), ..shade("Cherry", c(0xc81e3c, 0.92), c(0x6c0a1e, 0.95), 20.0) },
    Look { gloss: true, ink: DARK, edge: c(0xffffff, 0.95), front: c(0xffffff, 0.60), tile_radius: 12.0, mark_color: c(0x2a6f9c, 1.0), ..shade("Ice", c(0xeafaff, 0.78), c(0xa9d9f2, 0.74), 18.0) },
    Look { ink: [0.35, 1.0, 0.50], edge: c(0x35ff70, 0.55), front: c(0x35ff70, 0.16), front_edge: c(0x35ff70, 0.9), tile_radius: 0.0, mark: Mark::Line, mark_color: c(0x35ff70, 1.0), ..sheet("Terminal", c(0x010602, 0.96), 0.0) },
    // Kinds of design: soft plastic, clay, cards in a grid, glass that floats in the room and loud colours.
    Look { ink: DARK, raised: true, tile: c(0xe3e8ef, 1.0), tile_radius: 12.0, only_apps: true, front: c(0xd5dce7, 1.0), mark_color: c(0x6a7bff, 1.0), ..sheet("Neumorphism", c(0xe3e8ef, 0.97), 20.0) },
    Look { parts: Parts::Loose, ink: DARK, raised: true, tile: c(0xd9c8ff, 1.0), tile_radius: 16.0, front: c(0xffc4dd, 1.0), mark_color: c(0x7a4cff, 1.0), ..sheet("Clay", NONE, 16.0) },
    Look { parts: Parts::Two, tile: c(0x23232b, 1.0), tile_edge: c(0xffffff, 0.06), tile_radius: 10.0, front: c(0x34343f, 1.0), front_edge: c(0xb4a0ff, 0.9), mark: Mark::Line, mark_color: c(0xb4a0ff, 1.0), edge: c(0xffffff, 0.07), ..sheet("Bento", c(0x111116, 0.96), 16.0) },
    Look { edge: c(0xffffff, 0.45), tile: c(0xffffff, 0.10), tile_radius: 20.0, front: c(0xffffff, 0.26), front_edge: c(0xffffff, 0.55), ..shade("Spatial", c(0xffffff, 0.22), c(0xffffff, 0.08), 26.0) },
    Look { ink: DARK, tile: c(0xfff04a, 1.0), tile_edge: c(0x161616, 1.0), tile_radius: 10.0, only_apps: true, front: c(0x5ef2c2, 1.0), front_edge: c(0x161616, 1.0), edge: c(0x161616, 1.0), mark: Mark::Wide, mark_color: c(0x161616, 1.0), ..shade("Maximal", c(0xff3d8b, 0.98), c(0xff9a3d, 0.98), 14.0) },
];

impl Look {
    /// The same style without its sheet or without what is behind the icons.
    pub fn without(mut self, sheet: bool, tiles: bool) -> Look {
        if tiles {
            (self.tile, self.tile_edge, self.front, self.front_edge, self.start) = (NONE, NONE, NONE, NONE, NONE);
        }
        if sheet {
            (self.top, self.bottom, self.edge) = (NONE, NONE, NONE);
            if self.ink == DARK {
                self.ink = WHITE; // it was made for a light sheet
            }
        }
        self
    }

    pub fn ink(&self, alpha: f32) -> Color {
        let [r, g, b] = self.ink;
        Color { r, g, b, a: alpha }
    }

    /// For something that stands on a tile, which can be light in a dark dock.
    pub fn on_tile(&self, alpha: f32) -> Color {
        let light = self.only_apps && self.tile.a > 0.5;
        if light { Color { r: DARK[0], g: DARK[1], b: DARK[2], a: alpha } } else { self.ink(alpha) }
    }

    pub fn back(&self, g: &Gfx, r: Rect) {
        if self.top.a.max(self.bottom.a) > 0.0 {
            if self.top.a.min(self.bottom.a) < 1.0 {
                g.frost(r, self.radius);
            }
            g.sheen(r, self.radius, self.top, self.bottom, self.gloss);
        }
        frame(g, r, self.radius, self.edge, 1.0);
    }

    /// From edge to edge of the screen, on top of a picture of what is behind.
    pub fn bar(&self, g: &Gfx, r: Rect) {
        if self.parts == Parts::Whole {
            g.sheen(r, 0.0, self.top, self.bottom, self.gloss);
            frame(g, r, 0.0, self.edge, 1.0);
        }
    }

    /// What is behind a button. `size` is 1 in the dock and smaller in the samples.
    pub fn tile(&self, g: &Gfx, r: Rect, front: bool, size: f32) {
        let radius = (self.tile_radius * size).min((r.bottom - r.top).min(r.right - r.left) / 2.0);
        let color = if front && self.front.a > 0.0 { self.front } else { self.tile };
        let (wide, high) = (r.right - r.left, r.bottom - r.top);
        if self.raised && color.a > 0.0 {
            for i in 1..=4 {
                let s = i as f32 * size;
                g.fill(rect(r.left + s, r.top + 1.5 * s, wide, high), radius + s, c(0x1a2040, 0.05)); // a soft shadow below
                g.fill(rect(r.left - 0.6 * s, r.top - 0.6 * s, wide, high), radius, c(0xffffff, 0.10)); // light on the upper edge
            }
        }
        if color.a > 0.0 {
            g.fill(r, radius, color);
        }
        if self.raised && color.a > 0.0 {
            g.clipped(r, || g.glow(r.left + wide * 0.3, r.top + high * 0.25, wide * 0.6, white(0.35)));
        }
        let edge = if front && self.front_edge.a > 0.0 { self.front_edge } else { self.tile_edge };
        frame(g, r, radius, edge, if front { 2.0 } else { 1.0 } * size);
    }

    /// Shows that a program is open, towards the side of the screen that the dock is at, see `State::edge`.
    pub fn mark(&self, g: &Gfx, r: Rect, edge: usize, front: bool, size: f32, light: Color) {
        let (wide, high) = match self.mark {
            Mark::Dot => (4.0, 4.0),
            Mark::Line => (if front { 16.0 } else { 6.0 }, 3.0),
            Mark::Wide | Mark::Above => (if front { 34.0 } else { 26.0 }, 2.5),
        };
        let (wide, high) = (wide * size, high * size);
        let color = if self.mark_color.a == 0.0 { light } else { self.mark_color };
        let (x, y) = ((r.left + r.right) / 2.0, (r.top + r.bottom) / 2.0);
        let place = match if self.mark == Mark::Above { edge ^ 1 } else { edge } {
            0 => rect(x - wide / 2.0, r.bottom - high, wide, high),
            1 => rect(x - wide / 2.0, r.top, wide, high),
            2 => rect(r.left, y - wide / 2.0, high, wide),
            _ => rect(r.right - high, y - wide / 2.0, high, wide),
        };
        g.fill(place, high / 2.0, if front { color } else { Color { a: color.a * 0.7, ..color } });
    }

    /// Whether Start and the other panels can wear this style: a sheet that shows, and that white text can be read on.
    pub fn for_panels(&self) -> bool {
        self.parts != Parts::Loose && self.top.a.min(self.bottom.a) > 0.3 && self.ink == WHITE
    }

    /// A small picture of the style for the settings.
    pub fn sample(&self, g: &Gfx, r: Rect, own: bool) {
        let (wide, high) = (r.right - r.left, r.bottom - r.top);
        let small = Look { radius: self.radius * 0.5, ..*self };
        match self.parts {
            _ if own => g.glass(r, 7.0),
            Parts::Whole => small.back(g, r),
            Parts::Two => {
                small.back(g, rect(r.left, r.top, wide * 0.68, high));
                small.back(g, rect(r.left + wide * 0.72, r.top, wide * 0.28, high));
            }
            Parts::Loose => {}
        }
        for (i, color) in [c(0x4cb8f5, 1.0), c(0xffc83d, 1.0), c(0xf0605a, 1.0), c(0x55c46a, 1.0)].into_iter().enumerate() {
            let tile = rect(r.left + 4.0 + i as f32 * 16.0, r.top + 3.0, 15.0, high - 6.0);
            if i == 0 && self.start.a > 0.0 { g.fill(tile, 2.0, self.start) } else { self.tile(g, tile, i == 1, 0.5) }
            let (x, y) = ((tile.left + tile.right) / 2.0, (tile.top + tile.bottom) / 2.0);
            g.fill(rect(x - 4.0, y - 4.5, 8.0, 8.0), 2.0, color);
            if i == 1 {
                self.mark(g, tile, 0, true, 0.5, white(0.9));
            }
        }
        for i in 0..2 {
            let x = r.right - 22.0 + i as f32 * 12.0;
            if !self.only_apps {
                self.tile(g, rect(x - 3.0, r.top + 3.0, 10.0, high - 6.0), false, 0.5);
            }
            g.fill(rect(x, r.top + high / 2.0 - 2.0, 4.0, 4.0), 2.0, self.ink(0.9));
        }
    }
}

fn frame(g: &Gfx, r: Rect, radius: f32, color: Color, wide: f32) {
    if color.a > 0.0 {
        let half = wide / 2.0;
        g.outline(rect(r.left + half, r.top + half, r.right - r.left - wide, r.bottom - r.top - wide), (radius.min((r.bottom - r.top) / 2.0) - half).max(0.0), color, wide);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_style_has_a_name_of_its_own() {
        assert!(LOOKS.iter().enumerate().all(|(i, look)| LOOKS[..i].iter().all(|other| other.name != look.name)));
        assert!(LOOKS.iter().all(|l| l.parts != Parts::Loose || l.tile.a > 0.5), "something has to show");
    }
}
