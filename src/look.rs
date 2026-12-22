//! Styles for the dock, which the island wears too. Each differs in how it is built, not only in its colours: its outline, what it is made of,
//! what an app stands on and how an open one is marked. Everything here is drawn by Glimt.

use crate::draw::{Color, Gfx, INK, Rect, Theme, rect, tone, white};
use crate::logic::Rgb;

const fn c(hex: u32, a: f32) -> Color {
    Color { r: (hex >> 16 & 255) as f32 / 255.0, g: (hex >> 8 & 255) as f32 / 255.0, b: (hex & 255) as f32 / 255.0, a }
}
const NONE: Color = c(0, 0.0);

#[derive(Clone, Copy, PartialEq)]
pub enum Parts {
    /// One sheet behind everything.
    Whole,
    /// One sheet, with a field of its own for the symbols at the end.
    Tray,
    /// One for Start and search, one for the apps and one for the symbols.
    Three,
    /// No sheet, only a tile behind each button.
    Loose,
}

/// The outline of a sheet.
#[derive(Clone, Copy, PartialEq)]
pub enum Shape {
    Round,
    /// Two corners are cut off.
    Cut,
    /// A shelf seen from the front and above, that the icons stand on.
    Shelf,
    /// A compact band with smaller icons and a single-line clock.
    Slim,
    /// Only a line below the icons.
    Line,
    /// A grey box that stands out, lit from the top left.
    Box,
}

/// What a sheet is made of.
#[derive(Clone, Copy, PartialEq)]
pub enum Made {
    Plain,
    /// The upper half shines.
    Gloss,
    /// Thick glass that bends the light along its edge.
    Lens,
    /// Bands of light along the upper and lower edge, like Windows XP.
    Bands,
    Wood,
    /// The lines of an old screen.
    Lines,
    /// Ruled like a page to write on.
    Ruled,
}

/// What lies around a sheet.
#[derive(Clone, Copy, PartialEq)]
pub enum Around {
    Nothing,
    Shadow,
    /// A hard black copy, a little to the side.
    Copy,
    /// Light in the colour of the desktop.
    Glow,
}

/// What an app stands on.
#[derive(Clone, Copy, PartialEq)]
pub enum Tile {
    Plain,
    /// A place in a row of frames without gaps.
    Slot,
    /// The key of a keyboard.
    Key,
    /// Stands out when its app is open and is pressed in when it is in front.
    Box,
    Bubble,
    /// Leans to the side.
    Slant,
    /// Cut out of the sheet.
    Hollow,
    /// Lit from the top left, with a soft shadow.
    Soft,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Mark {
    Nothing,
    Line,
    Dot,
    Wide,
    Ring,
    Corners,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Field {
    Soft,
    /// White, for a style from the time when all of them were.
    White,
    Under,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Logo {
    Blue,
    Flag,
    /// In the ink of the style.
    Ink,
}

/// What Start, the settings, the menus and the widgets lie on in a style: its colour, its edge, how round it is and the colour of the words.
#[derive(Clone, Copy)]
pub struct Card {
    pub back: Color,
    pub edge: Color,
    pub edge_wide: f32,
    pub radius: f32,
    pub ink: Rgb,
}

const fn card(back: Color, edge: Color, edge_wide: f32, radius: f32, ink: Rgb) -> Card {
    Card { back, edge, edge_wide, radius, ink }
}

#[derive(Clone, Copy)]
pub struct Look {
    pub name: &'static str,
    /// Place in `GROUPS`.
    pub group: usize,
    pub parts: Parts,
    pub shape: Shape,
    pub made: Made,
    pub around: Around,
    pub top: Color,
    pub bottom: Color,
    pub edge: Color,
    pub edge_wide: f32,
    pub radius: f32,
    pub tiles: Tile,
    pub tile: Color,
    pub tile_edge: Color,
    pub tile_radius: f32,
    /// The tiles are only for apps, not for the symbols at the end.
    pub only_apps: bool,
    /// Behind the app in front.
    pub front: Color,
    pub front_edge: Color,
    pub mark: Mark,
    pub ink: Rgb,
    /// What is chosen, marked or lit, until the user picks a colour. Without one it is the light of the day.
    pub accent: Option<Rgb>,
    pub card: Card,
    pub logo: Logo,
    pub field: Field,
    /// Words look like those in a terminal.
    pub typed: bool,
}

const WHITE: Rgb = [1.0, 1.0, 1.0];
/// Not quite `INK`, which becomes something else in a theme.
pub const DARK: Rgb = [0.07, 0.08, 0.11];
const SLATE: Rgb = [0.22, 0.26, 0.34];
const PLUM: Rgb = [0.24, 0.16, 0.38];
const CREAM: Rgb = [1.0, 0.93, 0.82];
const GREEN: Rgb = [0.35, 1.0, 0.50];

const fn rgb(hex: u32) -> Option<Rgb> {
    let color = c(hex, 1.0);
    Some([color.r, color.g, color.b])
}
const FLAG: [Color; 4] = [c(0xf0553a, 1.0), c(0x7cbb42, 1.0), c(0x2f9be8, 1.0), c(0xfbbd1f, 1.0)];

const BASE: Look = Look {
    name: "Glimt",
    group: 0,
    parts: Parts::Whole,
    shape: Shape::Round,
    made: Made::Plain,
    around: Around::Nothing,
    top: NONE,
    bottom: NONE,
    edge: NONE,
    edge_wide: 1.0,
    radius: 16.0,
    tiles: Tile::Plain,
    tile: NONE,
    tile_edge: NONE,
    tile_radius: 8.0,
    only_apps: false,
    front: NONE,
    front_edge: NONE,
    mark: Mark::Line,
    ink: WHITE,
    accent: None,
    card: card(c(0x15171c, 0.94), c(0xffffff, 0.09), 1.0, 16.0, WHITE),
    logo: Logo::Blue,
    field: Field::Soft,
    typed: false,
};

const fn sheet(name: &'static str, group: usize, top: Color, bottom: Color, radius: f32) -> Look {
    Look { name, group, top, bottom, radius, ..BASE }
}

/// The kinds that the settings sort the styles in, four of each.
pub const GROUPS: [&str; 7] = ["Glas", "Som Windows", "Enkelt", "Rutor", "Djup", "Djärvt", "Frutiger"];

/// The first is Glimt's own glass, which is drawn in another way.
pub const LOOKS: [Look; 28] = [
    BASE,
    Look { card: card(c(0x1d222c, 0.66), c(0xffffff, 0.36), 1.2, 26.0, WHITE), made: Made::Lens, edge: c(0xffffff, 0.62), tile_radius: 18.0, front: c(0xffffff, 0.24), mark: Mark::Dot, ..sheet("Liquid Glass", 0, c(0xffffff, 0.26), c(0xffffff, 0.10), 22.0) },
    Look { card: card(c(0x121726, 0.84), c(0xffffff, 0.16), 1.0, 20.0, WHITE), parts: Parts::Three, edge: c(0xffffff, 0.16), front: c(0xffffff, 0.16), tile_radius: 9.0, ..sheet("Glass Islands", 0, c(0x1a2136, 0.70), c(0x0e1220, 0.78), 14.0) },
    Look { card: card(c(0x18223a, 0.82), c(0xffffff, 0.26), 1.0, 28.0, WHITE), parts: Parts::Loose, tiles: Tile::Bubble, tile: c(0x24304c, 0.66), tile_edge: c(0xffffff, 0.30), tile_radius: 18.0, front: c(0x3d5688, 0.80), mark: Mark::Ring, ..sheet("Bubbles", 0, NONE, NONE, 22.0) },
    // Like Windows, now and then.
    Look { accent: rgb(0x4cc2ff), card: card(c(0x202329, 0.97), c(0xffffff, 0.09), 1.0, 9.0, WHITE), edge: c(0xffffff, 0.09), front: c(0xffffff, 0.10), tile_radius: 5.0, ..sheet("Windows 11", 1, c(0x20232b, 0.88), c(0x1b1e25, 0.92), 8.0) },
    Look { accent: rgb(0x8fd0ff), card: card(c(0x223247, 0.88), c(0xffffff, 0.42), 1.0, 8.0, WHITE), made: Made::Gloss, edge: c(0xffffff, 0.45), tile: c(0xffffff, 0.12), tile_edge: c(0xffffff, 0.30), tile_radius: 3.0, only_apps: true, front: c(0xcfe4f7, 0.46), front_edge: c(0xffffff, 0.85), mark: Mark::Nothing, logo: Logo::Flag, field: Field::White, ..sheet("Windows 7", 1, c(0x447cb2, 0.54), c(0x081e3e, 0.78), 6.0) },
    Look { accent: rgb(0x2a62d8), card: card(c(0xece9d8, 1.0), c(0x1f55d0, 1.0), 3.0, 8.0, DARK), parts: Parts::Tray, made: Made::Bands, tile: c(0x3c81f0, 1.0), tile_edge: c(0x8db9ff, 0.55), tile_radius: 3.0, only_apps: true, front: c(0x1a49ad, 1.0), front_edge: c(0x0e2f7a, 1.0), mark: Mark::Nothing, logo: Logo::Flag, field: Field::White, ..sheet("Windows XP", 1, c(0x3a80f2, 1.0), c(0x1941a5, 1.0), 0.0) },
    Look { accent: rgb(0x000080), card: card(c(0xc3c3c3, 1.0), NONE, 0.0, 0.0, [0.0, 0.0, 0.0]), parts: Parts::Tray, shape: Shape::Box, tiles: Tile::Box, tile: c(0xc3c3c3, 1.0), tile_radius: 0.0, only_apps: true, front: c(0xdedede, 1.0), mark: Mark::Nothing, ink: [0.0, 0.0, 0.0], logo: Logo::Flag, field: Field::White, ..sheet("Windows 95", 1, c(0xc3c3c3, 1.0), c(0xc3c3c3, 1.0), 0.0) },
    // As little as possible.
    Look { mark: Mark::Dot, ..sheet("Bare", 2, NONE, NONE, 0.0) },
    Look { card: card(c(0x15171c, 0.94), c(0xffffff, 0.40), 1.0, 5.0, WHITE), shape: Shape::Line, mark: Mark::Wide, field: Field::Under, logo: Logo::Ink, ..sheet("Line", 2, c(0xffffff, 0.55), c(0xffffff, 0.55), 0.0) },
    Look { card: card(c(0x0b0c10, 0.95), c(0xffffff, 0.07), 1.0, 16.0, WHITE), shape: Shape::Slim, mark: Mark::Dot, logo: Logo::Ink, ..sheet("Slim", 2, c(0x0b0c10, 0.86), c(0x0b0c10, 0.86), 9.0) },
    Look { accent: rgb(0xc4442c), card: card(c(0xfcf9f1, 1.0), c(0x000000, 0.10), 1.0, 4.0, DARK), made: Made::Ruled, around: Around::Shadow, ink: DARK, front: c(0xffe36b, 0.85), tile_radius: 2.0, logo: Logo::Ink, field: Field::Under, ..sheet("Paper", 2, c(0xfdfaf2, 1.0), c(0xf6f0e2, 1.0), 2.0) },
    // Every app on something of its own.
    Look { card: card(c(0x15171e, 0.97), c(0xffffff, 0.09), 1.0, 20.0, WHITE), parts: Parts::Loose, tile: c(0x15171e, 0.90), tile_edge: c(0xffffff, 0.09), tile_radius: 11.0, front: c(0x343846, 0.96), mark: Mark::Dot, ..sheet("Squircle", 3, NONE, NONE, 11.0) },
    Look { card: card(c(0x17181d, 1.0), c(0xffffff, 0.07), 1.0, 13.0, WHITE), tiles: Tile::Key, tile: c(0x3a3d46, 1.0), tile_radius: 7.0, front: c(0x565b68, 1.0), edge: c(0xffffff, 0.07), mark: Mark::Nothing, logo: Logo::Ink, ..sheet("Keyboard", 3, c(0x14151a, 0.96), c(0x0c0d10, 0.98), 11.0) },
    Look { card: card(c(0x1c1c23, 1.0), c(0xffffff, 0.07), 1.0, 20.0, WHITE), parts: Parts::Three, tile: c(0xffffff, 0.07), tile_edge: c(0xffffff, 0.08), tile_radius: 10.0, front: c(0xffffff, 0.18), front_edge: c(0xffffff, 0.35), around: Around::Shadow, ..sheet("Bento", 3, c(0x24242d, 1.0), c(0x1a1a21, 1.0), 15.0) },
    Look { accent: rgb(0x80d848), card: card(c(0x262626, 0.97), c(0x8f8f8f, 1.0), 3.0, 0.0, WHITE), parts: Parts::Loose, tiles: Tile::Slot, tile: c(0x1c1c1c, 0.66), tile_edge: c(0x8f8f8f, 1.0), tile_radius: 0.0, front: c(0x3b3b3b, 0.75), front_edge: c(0xffffff, 1.0), mark: Mark::Dot, ..sheet("Hotbar", 3, NONE, NONE, 0.0) },
    // With depth.
    Look { card: card(c(0x1b2531, 0.84), c(0xffffff, 0.45), 1.0, 14.0, WHITE), shape: Shape::Shelf, mark: Mark::Dot, edge: c(0xffffff, 0.50), ..sheet("Shelf", 4, c(0xffffff, 0.12), c(0xffffff, 0.40), 10.0) },
    Look { accent: rgb(0x4f5fe8), card: card(c(0xe6ebf2, 1.0), c(0xffffff, 0.9), 1.0, 24.0, SLATE), around: Around::Shadow, ink: SLATE, tiles: Tile::Soft, tile: c(0xe4e9f0, 1.0), tile_radius: 12.0, only_apps: true, front: c(0xcdd6e4, 1.0), mark: Mark::Dot, logo: Logo::Ink, ..sheet("Soft", 4, c(0xe9edf3, 1.0), c(0xdde3ec, 1.0), 20.0) },
    Look { accent: rgb(0x7a4cff), card: card(c(0xf0e8ff, 1.0), c(0xffffff, 0.9), 1.5, 26.0, PLUM), parts: Parts::Loose, tiles: Tile::Soft, ink: PLUM, tile: c(0xdccbff, 1.0), tile_radius: 16.0, front: c(0xffc0da, 1.0), mark: Mark::Dot, logo: Logo::Ink, ..sheet("Clay", 4, NONE, NONE, 16.0) },
    Look { accent: rgb(0xffcf8a), card: card(c(0x3a2212, 1.0), c(0xe6b27a, 0.45), 1.0, 10.0, CREAM), made: Made::Wood, around: Around::Shadow, tiles: Tile::Hollow, tile: c(0x2c1608, 0.55), tile_radius: 8.0, only_apps: true, front: c(0x1a0b03, 0.80), edge: c(0xe6b27a, 0.45), ink: CREAM, mark: Mark::Dot, logo: Logo::Ink, ..sheet("Wood", 4, c(0x99602f, 1.0), c(0x6a3d1b, 1.0), 7.0) },
    // To be seen.
    Look { accent: rgb(0xff5ad1), card: card(c(0x07080e, 0.97), NONE, 2.0, 22.0, WHITE), around: Around::Glow, edge_wide: 2.0, front: c(0xffffff, 0.08), tile_radius: 16.0, mark: Mark::Ring, logo: Logo::Ink, ..sheet("Neon", 5, c(0x05060b, 0.92), c(0x05060b, 0.92), 22.0) },
    Look { accent: rgb(0x35ff70), card: card(c(0x030b05, 0.98), c(0x35ff70, 0.55), 1.0, 0.0, GREEN), made: Made::Lines, ink: GREEN, edge: c(0x35ff70, 0.55), mark: Mark::Corners, logo: Logo::Ink, field: Field::Under, typed: true, ..sheet("Terminal", 5, c(0x020a04, 0.96), c(0x020a04, 0.96), 0.0) },
    Look { accent: rgb(0x111111), card: card(c(0xfff6dc, 1.0), c(0x111111, 1.0), 2.5, 6.0, DARK), around: Around::Copy, edge_wide: 2.5, edge: c(0x111111, 1.0), ink: DARK, tile: c(0xfff04a, 1.0), tile_edge: c(0x111111, 1.0), tile_radius: 4.0, only_apps: true, front: c(0x5ef2c2, 1.0), front_edge: c(0x111111, 1.0), mark: Mark::Nothing, logo: Logo::Ink, field: Field::White, ..sheet("Brutal", 5, c(0xff5c9a, 1.0), c(0xff5c9a, 1.0), 6.0) },
    Look { accent: rgb(0xf7e11b), card: card(c(0x0d1218, 0.98), c(0xf7e11b, 0.90), 1.5, 0.0, WHITE), shape: Shape::Cut, tiles: Tile::Slant, tile: c(0x1d2b36, 0.95), front: c(0xf7e11b, 0.95), edge: c(0xf7e11b, 0.90), edge_wide: 1.5, only_apps: true, mark: Mark::Nothing, logo: Logo::Ink, field: Field::Under, ..sheet("Cyber", 5, c(0x0c1117, 0.94), c(0x121a22, 0.94), 12.0) },
    // Glossy and clean, as computers looked around the year 2007: sky, gel, smoked glass and fresh green.
    Look { accent: rgb(0x2cb7f5), card: card(c(0x0e3556, 0.86), c(0xffffff, 0.52), 1.2, 18.0, WHITE), made: Made::Gloss, around: Around::Shadow, tiles: Tile::Bubble, tile: c(0xe8fbff, 0.20), tile_edge: c(0xffffff, 0.78), tile_radius: 18.0, front: c(0x9feaff, 0.46), front_edge: c(0xffffff, 0.95), edge: c(0xffffff, 0.80), edge_wide: 1.2, mark: Mark::Dot, logo: Logo::Flag, ..sheet("Frutiger Aero", 6, c(0x9fe6ff, 0.64), c(0x168ad0, 0.76), 22.0) },
    Look { accent: rgb(0x2a7de1), card: card(c(0xeef3f8, 0.97), c(0xffffff, 0.9), 1.0, 14.0, DARK), parts: Parts::Loose, made: Made::Gloss, around: Around::Shadow, ink: DARK, tiles: Tile::Bubble, tile: c(0x5aa8ff, 0.58), tile_edge: c(0xffffff, 0.85), tile_radius: 18.0, front: c(0x2f86ff, 0.50), front_edge: c(0xffffff, 0.95), edge: c(0xffffff, 0.92), mark: Mark::Ring, logo: Logo::Ink, field: Field::White, ..sheet("Aqua", 6, c(0xffffff, 0.84), c(0xcfdceb, 0.90), 16.0) },
    Look { accent: rgb(0x3fa9f5), card: card(c(0x10151c, 0.90), c(0xffffff, 0.30), 1.0, 10.0, WHITE), made: Made::Gloss, around: Around::Glow, edge: c(0xffffff, 0.34), tile: c(0xffffff, 0.10), tile_edge: c(0xffffff, 0.30), tile_radius: 4.0, only_apps: true, front: c(0x9fd4ff, 0.30), front_edge: c(0xffffff, 0.75), mark: Mark::Line, logo: Logo::Flag, ..sheet("Vista", 6, c(0x34404e, 0.72), c(0x05080d, 0.86), 6.0) },
    Look { accent: rgb(0x55d16a), card: card(c(0x0d3324, 0.88), c(0xffffff, 0.50), 1.2, 18.0, WHITE), parts: Parts::Three, made: Made::Gloss, around: Around::Shadow, tiles: Tile::Bubble, tile: c(0xf0fff0, 0.20), tile_edge: c(0xffffff, 0.75), tile_radius: 18.0, front: c(0xc8ff9a, 0.44), front_edge: c(0xffffff, 0.95), edge: c(0xffffff, 0.75), edge_wide: 1.2, mark: Mark::Dot, logo: Logo::Flag, ..sheet("Aurora", 6, c(0xbdf58e, 0.64), c(0x1f9a68, 0.76), 22.0) },
];

/// The dock without anything behind it.
pub const BARE: usize = 8;

/// The styles of today, and what those were called in earlier versions that they come nearest to.
const BEFORE: [(&str, &[&str]); 19] = [
    ("Liquid Glass", &["WindowGlass", "LiquidGlass2", "FluentGlass", "OS26 Liquid Glass", "FrostyGlass", "Rosé", "Cherry", "Ice", "Spatial"]),
    ("Glass Islands", &["DockLike", "UltraWideFriendly", "LiquidGlass (Legacy)", "Midnight"]),
    ("Bubbles", &["xdark", "Pills"]),
    ("Windows 11", &["SunValley", "SunValley (Legacy)", "Aeris", "Plasma", "Fluid", "LayerMicaUI"]),
    ("Windows 7", &["WinVista", "Windows7"]),
    ("Windows XP", &["WinXP"]),
    ("Bare", &["TranslucentTaskbar", "SimplyTransparent"]),
    ("Line", &["Lucent"]),
    ("Slim", &["CleanSlate", "BottomDensy", "Oversimplified", "TintedGlass", "Borderless", "Blob"]),
    ("Paper", &["TaskbarXII", "TaskbarToStatusbar"]),
    ("Squircle", &["Matter", "Command Center", "Graphite"]),
    ("Keyboard", &["Carbon"]),
    ("Bento", &["RosePine", "Surface", "One UI 8.5"]),
    ("Hotbar", &["Minecraft Hotbar"]),
    ("Shelf", &["FrostedAcrylic", "Ocean"]),
    ("Soft", &["Neumorphism", "Mint"]),
    ("Clay", &["Candy"]),
    ("Wood", &["Gold"]),
    ("Neon", &["Luminosity", "Ember", "Neon Edge"]),
];

/// The style with this name, also one that has another name now.
pub fn named(name: &str) -> Option<usize> {
    let now = if name == "Maximal" { "Brutal" } else { BEFORE.iter().find(|(_, old)| old.contains(&name)).map_or(name, |b| b.0) };
    LOOKS.iter().position(|look| look.name == now)
}

/// Where the parts of a dock lie.
pub struct Places {
    pub whole: Rect,
    /// Start and search, the apps and the symbols at the end. No apps is an empty one.
    pub parts: [Rect; 3],
    /// It reaches from edge to edge of the screen.
    pub flush: bool,
    /// It lies at the bottom of the screen, so that something can stand on it.
    pub level: bool,
}

impl Look {
    /// The thickness of the dock, including the space kept free for it by Windows.
    pub fn depth(&self) -> f32 {
        if self.shape == Shape::Slim { 32.0 } else { 44.0 }
    }

    /// The same style without what is behind the icons.
    pub fn without_tiles(mut self) -> Look {
        (self.tile, self.tile_edge, self.front, self.front_edge, self.tiles) = (NONE, NONE, NONE, NONE, Tile::Plain);
        self
    }

    pub fn ink(&self, alpha: f32) -> Color {
        tone(self.ink, alpha)
    }

    /// It bends what lies behind it, see `Gfx::lens`.
    pub fn bends(&self) -> bool {
        self.made == Made::Lens
    }

    /// Nothing lies behind the words, or not behind all of them, so they need a shadow.
    pub fn is_airy(&self) -> bool {
        matches!(self.shape, Shape::Line | Shape::Shelf) || self.name == LOOKS[BARE].name
    }

    /// How round `plate` is.
    pub fn plate_radius(&self) -> f32 {
        if self.shape == Shape::Cut { 0.0 } else if self.parts != Parts::Loose { self.radius } else if self.tiles == Tile::Bubble { 19.0 } else { self.tile_radius }
    }

    /// The colours of something in this style, where the words have the colour `ink`. `chosen` is a colour that the user has picked.
    pub fn theme(&self, ink: Rgb, chosen: Option<Rgb>, day: Rgb) -> Theme {
        let accent = readable(chosen.or(self.accent).unwrap_or(day), brightness(ink) < 0.5);
        Theme { ink, accent, on_accent: if brightness(accent) > 0.5 { [INK.r, INK.g, INK.b] } else { WHITE } }
    }

    /// The colour that it has on the whole.
    pub fn colour(&self) -> Option<Rgb> {
        let (a, b) = if self.parts == Parts::Loose { (self.tile, self.tile) } else { (self.top, self.bottom) };
        (a.a.max(b.a) >= 0.1 && self.shape != Shape::Line).then_some([(a.r + b.r) / 2.0, (a.g + b.g) / 2.0, (a.b + b.b) / 2.0])
    }

    /// Whether something in this colour is lost on the plate of the dock and the island. Through a clear one the wallpaper is seen, so nothing is known about that.
    pub fn hides(&self, color: Rgb) -> bool {
        let solid = if self.parts == Parts::Loose { self.tile.a } else { self.top.a.max(self.bottom.a) } >= 0.5;
        solid && self.colour().is_some_and(|plate| (brightness(color) - brightness(plate)).abs() < 0.30)
    }

    // ---------- sheets ----------

    pub fn back(&self, g: &Gfx, places: &Places) {
        let system = places.parts[2];
        match self.parts {
            Parts::Whole => self.sheet(g, places.whole, places.flush, places.level),
            Parts::Tray => {
                self.sheet(g, places.whole, places.flush, places.level);
                if self.shape == Shape::Box {
                    boxed(g, rect(system.left + 2.0, system.top + 4.0, system.right - system.left - 6.0, system.bottom - system.top - 8.0), self.top, false);
                } else {
                    let r = if places.flush { Rect { right: places.whole.right, bottom: places.whole.bottom, ..system } } else { system };
                    g.sheen(r, 0.0, c(0x2aa4f4, 1.0), c(0x0f6fd0, 1.0), false);
                    bands(g, r);
                    g.fill(Rect { right: r.left + 1.0, ..r }, 0.0, c(0x0a3a86, 0.9));
                    g.fill(Rect { left: r.left + 1.0, right: r.left + 2.0, ..r }, 0.0, white(0.4));
                }
            }
            Parts::Three => places.parts.iter().filter(|r| r.right > r.left && r.bottom > r.top).for_each(|r| self.sheet(g, *r, false, places.level)),
            Parts::Loose => {}
        }
    }

    fn sheet(&self, g: &Gfx, r: Rect, flush: bool, level: bool) {
        let (wide, high) = (r.right - r.left, r.bottom - r.top);
        if self.top.a.max(self.bottom.a) == 0.0 {
            return;
        }
        // Clear or dark glass, as the user has chosen.
        let glass = |color: Color| Color { a: if color.a < 1.0 { (color.a * g.tint).min(1.0) } else { 1.0 }, ..color };
        let (top_color, bottom_color) = (glass(self.top), glass(self.bottom));
        match self.shape {
            Shape::Box => return boxed(g, r, self.top, true),
            Shape::Line => return g.fill(rect(r.left, r.bottom - 2.0, wide, 2.0), 1.0, self.top),
            Shape::Cut => {
                let cut = if flush { 0.0 } else { self.radius.min(high / 3.0) };
                let points = [(r.left + cut, r.top), (r.right, r.top), (r.right, r.bottom - cut), (r.right - cut, r.bottom), (r.left, r.bottom), (r.left, r.top + cut)];
                g.shape(&points, top_color, bottom_color, true);
                g.shape_line(&points.map(|(x, y)| (x.clamp(r.left + 0.8, r.right - 0.8), y.clamp(r.top + 0.8, r.bottom - 0.8))), self.edge, self.edge_wide);
                return g.fill(rect(r.left + cut + 8.0, r.top, 34f32.min(wide / 3.0), 3.0), 0.0, self.edge); // a tab on the edge
            }
            Shape::Shelf if level => {
                let (slope, top) = (if flush { 0.0 } else { 12.0 }, r.top + high * 0.66);
                g.shape(&[(r.left + slope, top), (r.right - slope, top), (r.right, r.bottom - 4.0), (r.left, r.bottom - 4.0)], self.top, self.bottom, true);
                g.sheen(rect(r.left, r.bottom - 4.0, wide, 4.0), 0.0, white(0.74), c(0x70849c, 0.80), false);
                g.fill(rect(r.left, r.bottom - 1.0, wide, 1.0), 0.0, c(0x08182d, 0.40));
                return g.fill(rect(r.left + slope, top, wide - 2.0 * slope, 1.0), 0.0, self.edge);
            }
            _ => {}
        }
        let radius = if flush { 0.0 } else { self.radius.min(high.min(wide) / 2.0) };
        if self.made == Made::Lens {
            return g.lens(r, radius);
        }
        match self.around {
            Around::Shadow => g.beside(r, radius, || (1..=7).for_each(|i| {
                let s = i as f32;
                g.fill(rect(r.left - s * 0.6, r.top + 2.0, wide + s * 1.2, high + s * 0.7), radius + s * 0.6, c(0x000000, 0.045));
            })),
            Around::Copy if !flush => g.fill(rect(r.left + 4.0, r.top + 4.0, wide, high), radius, c(0x111111, 1.0)),
            Around::Glow => (1..=8).for_each(|i| {
                let s = i as f32;
                g.outline(rect(r.left - s, r.top - s, wide + 2.0 * s, high + 2.0 * s), radius + s, tone(g.light, 0.30 * (1.0 - s / 9.0).powi(2)), 2.0);
            }),
            _ => {}
        }
        if self.top.a.min(self.bottom.a) < 1.0 {
            g.frost(r, radius);
        }
        g.sheen(r, radius, top_color, bottom_color, self.made == Made::Gloss);
        let paint = || match self.made {
            Made::Plain | Made::Lens => {}
            Made::Gloss => {
                // Reflected strips of light in the Aero glass.
                if wide > high {
                    for (at, span, alpha) in [(0.18, 0.7, 0.08), (0.18, 0.22, 0.07), (0.62, 1.6, 0.05), (0.82, 0.36, 0.06)] {
                        let x = r.left + wide * at;
                        let end = x + (high * span).min(wide * 0.12);
                        let shift = (high * 0.75).min(wide * 0.15);
                        g.shape(&[(x, r.top), (end, r.top), (end - shift, r.bottom), (x - shift, r.bottom)], white(alpha), white(0.0), false);
                    }
                }
                g.fill(rect(r.left, r.top + 1.0, wide, 1.0), 0.0, white(0.44));
            }
            Made::Bands => bands(g, r),
            Made::Wood => {
                // The grain is the same every time, and goes on for as long as the dock does.
                for i in 0..(high / 3.1) as usize {
                    let (y, mut x) = (r.top + 1.6 + i as f32 * 3.1, r.left - (i * 97 % 160) as f32);
                    while x < r.right {
                        let long = 90.0 + (i * 53 % 7) as f32 * 34.0;
                        g.fill(rect(x, y + (i * 31 % 5) as f32 * 0.3, long, 1.0 + (i % 3) as f32 * 0.4), 0.6, if i % 3 == 0 { c(0xffd9a0, 0.10) } else { c(0x2a1204, 0.17) });
                        x += long + 14.0 + (i * 41 % 60) as f32;
                    }
                }
                g.fill(rect(r.left, r.bottom - 2.5, wide, 2.5), 0.0, c(0x1a0a02, 0.5));
            }
            Made::Lines => (0..(high / 3.0) as usize).for_each(|i| g.fill(rect(r.left, r.top + i as f32 * 3.0, wide, 1.0), 0.0, self.ink(0.07))),
            Made::Ruled => {
                (1..(high / 10.0).ceil() as usize).for_each(|i| g.fill(rect(r.left, r.top + i as f32 * 10.0, wide, 1.0), 0.0, c(0x6ea8e0, 0.24)));
            }
        };
        // The grain must not be seen outside of round corners.
        if matches!(self.made, Made::Wood | Made::Gloss) && radius > 0.0 { g.clipped_round(r, radius, paint) } else { g.clipped(r, paint) }
        frame(g, r, radius, if self.around == Around::Glow { tone(g.light, 1.0) } else { self.edge }, self.edge_wide);
    }

    /// The same style on something that stands by itself, such as the island.
    pub fn plate(&self, g: &Gfx, r: Rect) {
        if self.parts != Parts::Loose {
            return self.sheet(g, r, false, false);
        }
        // Without a sheet it is one large tile.
        let wide = r.right - r.left;
        let radius = self.plate_radius();
        if self.tiles == Tile::Soft {
            soft(g, r, radius);
        }
        g.frost(r, radius);
        g.fill(r, radius, Color { a: self.tile.a.max(0.8), ..self.tile });
        match self.tiles {
            Tile::Bubble => g.sheen(r, radius, white(0.14), white(0.0), false),
            Tile::Soft => g.glow_in(r, radius, (r.left + wide * 0.3, r.top), wide * 0.5, white(0.35)),
            _ => {}
        }
        frame(g, r, radius, self.tile_edge, if self.tiles == Tile::Slot { 3.0 } else { 1.0 });
    }

    /// What Start, the settings, the menus and the widgets lie on: the colours, the edge and the light of the style, but none of its patterns, so that it stays calm behind many words.
    pub fn panel(&self, g: &Gfx, r: Rect, radius: f32) {
        let Card { back, edge, edge_wide, .. } = self.card;
        if self.shape == Shape::Box && radius == 0.0 {
            return boxed(g, r, back, true);
        }
        let cut = self.shape == Shape::Cut && radius == self.card.radius;
        Look { shape: if cut { Shape::Cut } else { Shape::Round }, made: if self.made == Made::Lens { Made::Lens } else { Made::Plain }, top: back, bottom: back, edge, edge_wide, radius: if cut { 18.0 } else { radius }, ..*self }.sheet(g, r, false, false);
    }

    // ---------- what is on them ----------

    /// What is behind a button.
    pub fn tile(&self, g: &Gfx, r: Rect, open: bool, front: bool) {
        let (wide, high) = (r.right - r.left, r.bottom - r.top);
        let radius = self.tile_radius.min(wide.min(high) / 2.0);
        let color = if front && self.front.a > 0.0 { self.front } else { self.tile };
        if self.made == Made::Gloss && self.tiles != Tile::Bubble && color.a > 0.0 {
            if open {
                g.sheen(r, 4.0, white(if front { 0.54 } else { 0.24 }), c(0x0e2e4c, 0.24), true);
                g.glow_in(r, 4.0, ((r.left + r.right) * 0.5, r.bottom + 5.0), wide * 0.85, c(0x5bcaff, if front { 0.94 } else { 0.35 }));
                frame(g, r, 4.0, c(0x051832, 0.75), 1.0);
                frame(g, rect(r.left + 1.0, r.top + 1.0, wide - 2.0, high - 2.0), 3.0, white(0.56), 1.0);
            }
            return;
        }
        if self.made == Made::Bands && color.a > 0.0 {
            g.sheen(r, 3.0, if front { c(0x103994, 1.0) } else { c(0x579bff, 1.0) }, color, false);
            frame(g, r, 3.0, c(0x113884, 0.70), 1.0);
            frame(g, rect(r.left + 1.0, r.top + 1.0, wide - 2.0, high - 2.0), 2.0, white(if front { 0.1 } else { 0.4 }), 1.0);
            return;
        }
        match self.tiles {
            Tile::Box => {
                if open {
                    boxed(g, r, color, !front);
                }
                return;
            }
            Tile::Slot => {
                g.fill(r, 0.0, color);
                frame(g, r, 0.0, self.tile_edge, 2.0);
                g.fill(rect(r.left + 2.0, r.top + 2.0, wide - 4.0, 2.0), 0.0, c(0x000000, 0.45));
                if front {
                    frame(g, rect(r.left - 1.0, r.top, wide + 2.0, high), 0.0, self.front_edge, 4.0);
                }
                return;
            }
            Tile::Key => {
                // Pressed down while its app is in front.
                let down = if front { 3.0 } else { 0.0 };
                let times = |by: f32| Color { r: color.r * by, g: color.g * by, b: color.b * by, a: 1.0 };
                g.fill(rect(r.left - 0.5, r.top, wide + 1.0, high + 1.0), radius, c(0x000000, 0.55));
                g.fill(rect(r.left, r.top + down, wide, high - down), radius, times(0.55));
                let face = rect(r.left + 2.0, r.top + down + 0.5, wide - 4.0, high - 6.0);
                g.sheen(face, radius - 1.5, times(1.25), color, false);
                let edge = if front { tone(g.light, 0.9) } else if open { tone(g.light, 0.4) } else { white(0.10) };
                return frame(g, face, radius - 1.5, edge, if front { 1.5 } else { 1.0 });
            }
            Tile::Slant => {
                const LEAN: f32 = 5.0;
                let points = [(r.left + LEAN, r.top + 1.0), (r.right + 1.0, r.top + 1.0), (r.right - LEAN, r.bottom - 1.0), (r.left - 1.0, r.bottom - 1.0)];
                g.shape(&points, color, color, false);
                if open && !front {
                    g.shape_line(&points, self.edge, 1.0);
                }
                return;
            }
            Tile::Hollow => {
                g.fill(r, radius, color);
                g.clipped(Rect { bottom: r.top + high * 0.5, ..r }, || (0..3).for_each(|i| {
                    let i = i as f32;
                    g.outline(rect(r.left + i, r.top + i, wide - 2.0 * i, high), radius, c(0x000000, 0.30 - 0.09 * i), 1.0);
                }));
                return g.clipped(Rect { top: r.bottom - high * 0.35, bottom: r.bottom + 1.0, ..r }, || g.outline(r, radius, c(0xffd9a0, 0.35), 1.0));
            }
            Tile::Soft if color.a > 0.0 => soft(g, r, radius),
            Tile::Bubble => g.frost(r, radius),
            _ => {}
        }
        if color.a > 0.0 {
            g.fill(r, radius, color);
        }
        match self.tiles {
            Tile::Bubble => {
                g.glow_in(r, radius, ((r.left + r.right) / 2.0, r.bottom), wide * 0.6, tone(g.light, 0.28));
                g.sheen(r, radius, white(0.22), white(0.0), false); // light from above, without an edge of its own
            }
            Tile::Soft if color.a > 0.0 => g.glow_in(r, radius, (r.left + wide * 0.3, r.top + high * 0.2), wide * 0.6, white(0.40)),
            _ => {}
        }
        let edge = if front && self.front_edge.a > 0.0 { self.front_edge } else { self.tile_edge };
        frame(g, r, radius, edge, if self.around == Around::Copy { 2.0 } else { 1.0 });
    }

    pub fn start_width(&self) -> f32 {
        if self.made == Made::Bands { 92.0 } else if self.shape == Shape::Box { 80.0 } else { 38.0 }
    }

    /// Behind the button that opens Start. False where the style has nothing of its own there. `whole` is the dock, and `lies` that it does not stand.
    pub fn start(&self, g: &Gfx, r: Rect, whole: Rect, lies: bool) -> bool {
        let (x, y) = ((r.left + r.right) / 2.0, (r.top + r.bottom) / 2.0);
        match (self.made, self.shape) {
            (Made::Bands, _) => {
                let left = if !lies { r.left } else if r.left - whole.left <= 7.1 { whole.left } else { r.left - 6.0 };
                let green = if lies { rect(left, whole.top, r.right + 1.0 - left, whole.bottom - whole.top) } else { r };
                let face = if lies && left <= whole.left + 0.1 { Rect { left: left - 14.0, ..green } } else { green };
                g.clipped(green, || {
                    g.sheen(face, 12.0, c(0x85cb63, 1.0), c(0x277425, 1.0), false);
                    g.glow_in(face, 12.0, (x, y + 15.0), 33.0, c(0x54b635, 0.70));
                    frame(g, face, 12.0, c(0x124b1d, 0.80), 1.5);
                    g.fill(rect(left + 3.0, green.top + 2.0, green.right - left - 12.0, 3.0), 1.5, white(0.44));
                    g.fill(rect(left + 3.0, green.bottom - 4.0, green.right - left - 12.0, 2.0), 1.0, c(0x113414, 0.42));
                });
            }
            (Made::Gloss, _) => {
                let orb = rect(x - 18.0, y - 18.0, 36.0, 36.0);
                g.glow(x, y, 23.0, c(0x79deff, 0.76));
                g.sheen(orb, 18.0, c(0x3078a5, 1.0), c(0x001735, 1.0), false);
                g.glow_in(orb, 18.0, (x, y + 14.0), 19.0, c(0x21cdff, 0.94));
                g.sheen(rect(x - 13.0, y - 16.0, 26.0, 13.0), 6.5, white(0.86), white(0.02), false);
                frame(g, orb, 18.0, c(0x000e26, 0.90), 1.0);
                g.outline(rect(x - 16.5, y - 16.5, 33.0, 33.0), 16.5, white(0.63), 1.0);
            }
            (_, Shape::Box) => boxed(g, rect(r.left, r.top + 2.0, r.right - r.left, r.bottom - r.top - 4.0), self.tile, true),
            _ => return false,
        }
        true
    }

    /// The logo of Windows in the middle of `r`.
    pub fn logo(&self, g: &Gfx, r: Rect) {
        let place = |size: f32| rect((r.left + r.right - size) / 2.0, (r.top + r.bottom - size) / 2.0, size, size);
        match self.logo {
            Logo::Blue if self.tiles == Tile::Bubble => g.flag(place(17.0), [white(0.95); 4]),
            Logo::Blue => g.windows_logo(place(if self.shape == Shape::Shelf { 24.0 } else { 20.0 })),
            Logo::Flag => {
                let xp = self.made == Made::Bands;
                let label = r.right - r.left > 60.0;
                let flag = if label { rect(r.left + 6.0, r.top + 7.0, 22.0, 22.0) } else { place(21.0) };
                // The old flag bends in a wave, with a thin strip of glass between the panes.
                let side = flag.right - flag.left;
                for (i, color) in FLAG.into_iter().enumerate() {
                    let pane = |u: f32, v: f32| {
                        let x = (i % 2) as f32 * 0.53 + 0.47 * u;
                        let y = (i / 2) as f32 * 0.53 + 0.47 * v;
                        (flag.left + side * (0.18 + 0.82 * x - 0.18 * y),
                         flag.top + side * (0.09 + 0.82 * y - 0.085 * (x * std::f32::consts::TAU).sin()))
                    };
                    let points: [_; 14] = std::array::from_fn(|j| if j < 7 { pane(j as f32 / 6.0, 0.0) } else { pane((13 - j) as f32 / 6.0, 1.0) });
                    let shade = |f| Color { r: color.r * f, g: color.g * f, b: color.b * f, a: 1.0 };
                    g.shape(&points, shade(1.25), shade(0.86), false);
                }
                if label {
                    let text = rect(flag.right + 4.0, r.top, r.right - flag.right - 6.0, r.bottom - r.top);
                    if xp {
                        g.text("start", rect(text.left + 1.5, text.top + 1.5, 58.0, 36.0), 21.0, 700, crate::draw::Align::Left, c(0x133d12, 0.84));
                    }
                    g.text(if xp { "start" } else { "Start" }, text, if xp { 21.0 } else { 15.0 }, 700, crate::draw::Align::Left, self.ink(1.0));
                }
            }
            Logo::Ink => g.flag(place(18.0), [self.ink(0.95); 4]),
        }
    }

    /// The search field. Gives the colour of the words in it.
    pub fn field(&self, g: &Gfx, r: Rect, lit: bool, used: bool) -> Rgb {
        let (wide, high) = (r.right - r.left, r.bottom - r.top);
        let inset = if self.shape == Shape::Slim { 2.0 } else { 4.0 };
        let pill = rect(r.left, r.top + inset, wide, high - 2.0 * inset);
        let round = if self.shape == Shape::Shelf { 12.0 } else { self.radius.clamp(5.0, 14.0) };
        let mut focus = (pill, round);
        match self.field {
            Field::Soft if self.made == Made::Lens => {
                g.sheen(pill, round, c(0x0a0e16, 0.34), c(0x0a0e16, 0.22), false);
                frame(g, pill, round, white(if lit { 0.70 } else { 0.26 }), 1.0);
            }
            Field::Soft if self.shape == Shape::Shelf => {
                g.sheen(pill, round, white(0.12), c(0x07121f, 0.22), false);
                frame(g, pill, round, white(if lit { 0.55 } else { 0.29 }), 1.0);
            }
            Field::Soft if self.around == Around::Glow => {
                frame(g, pill, round, tone(g.light, if lit { 1.0 } else { 0.62 }), 1.3);
                g.fill(pill, round, tone(g.light, 0.08));
            }
            Field::Soft if matches!(self.tiles, Tile::Hollow | Tile::Key | Tile::Soft) && self.tile.a > 0.0 => {
                focus = (pill, self.tile_radius);
                self.tile(g, pill, false, false);
                if lit { g.fill(pill, self.tile_radius, self.ink(0.08)); }
            }
            Field::Soft if self.parts == Parts::Loose && self.tile.a > 0.0 => {
                // Among loose tiles it is one of them.
                let tile = if self.tiles == Tile::Slot { rect(r.left, r.top - 4.0, wide, high + 8.0) } else { rect(r.left, r.top + 1.0, wide, high - 2.0) };
                focus = (tile, self.tile_radius);
                self.tile(g, tile, false, false);
                if lit {
                    g.fill(tile, self.tile_radius, self.ink(0.07));
                }
            }
            // Where the dock has no sheet behind it, the field has one of its own.
            Field::Soft => g.fill(pill, round, if self.is_airy() { c(0x0b0c10, if lit { 0.62 } else { 0.50 }) } else { self.ink(if lit { 0.14 } else { 0.08 }) }),
            Field::White if self.made == Made::Gloss => {
                g.sheen(pill, 4.0, c(0xdce9f7, 0.97), white(0.96), false);
                frame(g, pill, 4.0, c(0x0b2548, 0.86), 1.0);
                frame(g, rect(pill.left + 1.0, pill.top + 1.0, wide - 2.0, high - 10.0), 3.0, if lit { c(0x32acff, 0.94) } else { white(0.9) }, 1.0);
            }
            Field::White if self.shape == Shape::Box => boxed(g, pill, white(1.0), false),
            Field::White => {
                let (edge, thick) = if self.around == Around::Copy { (c(0x111111, 1.0), 2.0) } else { (c(0x3a5a8c, 0.9), 1.0) };
                g.fill(pill, 3.0, white(if lit { 1.0 } else { 0.92 }));
                frame(g, pill, 3.0, edge, thick);
            }
            Field::Under => g.fill(rect(r.left + 4.0, r.bottom - 7.0, wide - 8.0, 1.5), 0.0, self.ink(if lit { 0.95 } else { 0.5 })),
        }
        if used && self.field == Field::Soft {
            frame(g, focus.0, focus.1, tone(g.light, 0.85), 1.5);
        }
        if self.field == Field::White { DARK } else { self.ink }
    }

    /// Shows that an app is open, towards the side of the screen that the dock is at, see `State::edge`.
    pub fn mark(&self, g: &Gfx, r: Rect, edge: usize, front: bool) {
        let color = tone(g.light, 1.0);
        let (x, y) = ((r.left + r.right) / 2.0, (r.top + r.bottom) / 2.0);
        let (wide, high) = match self.mark {
            Mark::Nothing => return,
            Mark::Dot => (if front { 12.0 } else { 4.0 }, 4.0),
            Mark::Line => (if front { 16.0 } else { 6.0 }, 3.0),
            Mark::Wide => (if front { 40.0 } else { 18.0 }, if front { 4.0 } else { 3.0 }),
            Mark::Ring => {
                if front {
                    (1..=3).for_each(|i| {
                        let half = 18.0 + i as f32;
                        g.outline(rect(x - half, y - half, 2.0 * half, 2.0 * half), half, Color { a: 0.28 / i as f32, ..color }, 1.5);
                    });
                }
                return g.outline(rect(x - 17.0, y - 17.0, 34.0, 34.0), 17.0, Color { a: if front { 1.0 } else { 0.35 }, ..color }, if front { 2.0 } else { 1.0 });
            }
            Mark::Corners => {
                let (color, long) = (Color { a: if front { 1.0 } else { 0.45 }, ..color }, if front { 8.0 } else { 5.0 });
                for (left, top) in [(true, true), (false, true), (true, false), (false, false)] {
                    let (x, y) = (if left { x - 18.0 } else { x + 18.0 }, if top { y - 18.0 } else { y + 18.0 });
                    g.fill(rect(if left { x } else { x - long }, if top { y } else { y - 1.5 }, long, 1.5), 0.0, color);
                    g.fill(rect(if left { x } else { x - 1.5 }, if top { y } else { y - long }, 1.5, long), 0.0, color);
                }
                return;
            }
        };
        // On a thin line the mark is a piece of it, so it lies at the very edge of the dock.
        let out = if self.mark == Mark::Wide { 4.0 } else { 1.0 };
        let place = match edge {
            0 => rect(x - wide / 2.0, r.bottom - high + out, wide, high),
            1 => rect(x - wide / 2.0, r.top - out, wide, high),
            2 => rect(r.left - out, y - wide / 2.0, high, wide),
            _ => rect(r.right - high + out, y - wide / 2.0, high, wide),
        };
        g.fill(place, high / 2.0, if front { color } else { Color { a: color.a * 0.7, ..color } });
    }

    /// A small dock in this style for the settings, drawn the same way as the real one.
    pub fn sample(&self, g: &Gfx, r: Rect) {
        const HIGH: f32 = 44.0;
        const STEP: f32 = 40.0;
        let size = (r.bottom - r.top) / HIGH;
        g.plain(Some(Theme { ink: WHITE, ..self.theme(self.ink, None, g.light) }), 1.0, || g.smaller(r.left, r.top, size, || {
            let wide = (r.right - r.left) / size;
            let whole = rect(0.0, (HIGH - self.depth()) / 2.0, wide, self.depth());
            let start_width = self.start_width().min((wide - 110.0).max(36.0));
            let (first, system) = (start_width + 10.0, wide - 48.0);
            let count = ((system - first - 4.0) / STEP).max(1.0) as usize;
            let left = first + (system - first - count as f32 * STEP) / 2.0;
            if self.name == BASE.name {
                g.glass(whole, self.radius);
            } else {
                self.back(g, &Places { whole, parts: [rect(0.0, 0.0, first - 1.0, HIGH), rect(left, 0.0, count as f32 * STEP, HIGH), rect(system + 1.0, 0.0, wide - system - 1.0, HIGH)], flush: false, level: true });
            }
            let tile = |x: f32, open: bool, front: bool| {
                let r = if self.tiles == Tile::Slot { rect(x, 0.0, STEP, HIGH) } else { rect(x + 2.0, 4.0, STEP - 4.0, HIGH - 8.0) };
                self.tile(g, r, open, front);
            };
            let start = rect(5.0, 4.0, start_width, 36.0);
            if !self.start(g, start, whole, true) && !self.only_apps {
                tile(3.0, false, false);
            }
            self.logo(g, if self.shape == Shape::Shelf { Rect { top: 2.0, bottom: 38.0, ..start } } else { start });
            for (i, color) in [0x4cb8f5, 0xffc83d, 0xf0605a, 0x55c46a, 0xb98cf2].into_iter().cycle().take(count).enumerate() {
                let x = left + i as f32 * STEP;
                tile(x, i < 2, i == 1);
                g.fill(rect(x + 9.0, 10.0, 22.0, 22.0), 6.0, c(color, 1.0));
                if i < 2 {
                    self.mark(g, rect(x + 2.0, 4.0, STEP - 4.0, HIGH - 8.0), 0, i == 1);
                }
            }
            if !self.only_apps && self.tiles != Tile::Bubble {
                tile(wide - 43.0, false, false);
            }
            (0..2).for_each(|i| g.fill(rect(wide - 35.0 + i as f32 * 16.0, HIGH / 2.0 - 4.0, 8.0, 8.0), 4.0, self.ink(0.9)));
        }));
    }
}

/// How light a colour looks, from 0 to 1.
pub fn brightness([r, g, b]: Rgb) -> f32 {
    0.30 * r + 0.59 * g + 0.11 * b
}

/// The same colour, as dark or as light as it has to be to be seen on something light or dark.
fn readable(color: Rgb, on_light: bool) -> Rgb {
    let now = brightness(color);
    if on_light && now > 0.42 {
        color.map(|v| v * 0.42 / now)
    } else if !on_light && now < 0.50 {
        let more = (0.62 - now) / (1.0 - now);
        color.map(|v| v + (1.0 - v) * more)
    } else {
        color
    }
}

/// A grey box of an older Windows: it stands out of what is behind it, or is pressed into it.
fn boxed(g: &Gfx, r: Rect, color: Color, out: bool) {
    let (wide, high) = (r.right - r.left, r.bottom - r.top);
    let (light, dark) = if out { (white(1.0), c(0x404040, 1.0)) } else { (c(0x606060, 1.0), white(1.0)) };
    g.fill(r, 0.0, color);
    g.fill(rect(r.left, r.top, wide, 1.5), 0.0, light);
    g.fill(rect(r.left, r.top, 1.5, high), 0.0, light);
    g.fill(rect(r.left, r.bottom - 1.5, wide, 1.5), 0.0, dark);
    g.fill(rect(r.right - 1.5, r.top, 1.5, high), 0.0, dark);
    if out {
        g.fill(rect(r.left + 1.5, r.bottom - 3.0, wide - 3.0, 1.5), 0.0, c(0x8a8a8a, 1.0));
        g.fill(rect(r.right - 3.0, r.top + 1.5, 1.5, high - 3.0), 0.0, c(0x8a8a8a, 1.0));
    }
}

/// The light along the edges of Windows XP.
fn bands(g: &Gfx, r: Rect) {
    let (wide, high) = (r.right - r.left, r.bottom - r.top);
    for (top, thick, color) in [(0.0, 1.5, c(0x0f3a9c, 0.6)), (1.5, 2.5, white(0.42)), (4.0, 3.0, white(0.14)), (high - 5.0, 3.0, c(0x0a2a78, 0.30)), (high - 2.0, 2.0, c(0x071c58, 0.60))] {
        g.fill(rect(r.left, r.top + top, wide, thick), 0.0, color);
    }
}

/// The shadow under something soft, and the light on its upper edge.
fn soft(g: &Gfx, r: Rect, radius: f32) {
    let (wide, high) = (r.right - r.left, r.bottom - r.top);
    for i in 1..=4 {
        let s = i as f32;
        g.fill(rect(r.left + s, r.top + 1.5 * s, wide, high), radius + s, c(0x1a2040, 0.06));
        g.fill(rect(r.left - 0.7 * s, r.top - 0.7 * s, wide, high), radius, c(0xffffff, 0.16));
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
        assert!((0..GROUPS.len()).all(|group| LOOKS.iter().filter(|l| l.group == group).count() == 4) && LOOKS.is_sorted_by_key(|l| l.group));
        assert_eq!(LOOKS[BARE].name, "Bare");
    }

    /// With the colours left out, no two are built the same way.
    #[test]
    fn no_style_is_only_another_colour() {
        let built = |l: &Look| (l.parts as u8, l.shape as u8, l.made as u8, l.around as u8, l.tiles as u8, l.mark as u8, l.name == BASE.name);
        for (i, look) in LOOKS.iter().enumerate() {
            assert!(LOOKS[..i].iter().all(|other| built(other) != built(look)), "{} is like another one", look.name);
        }
    }

    /// `Gfx::themed` would take the ink of a style for something else if it were one of its own colours.
    #[test]
    fn no_ink_is_mistaken_for_another_colour() {
        assert!(LOOKS.iter().flat_map(|l| [l.ink, l.card.ink]).chain([DARK]).all(|ink| ink != [INK.r, INK.g, INK.b]));
    }

    /// Whatever colour is chosen, the words and what is marked can be seen in every style.
    #[test]
    fn everything_can_be_read_in_every_style() {
        let far = |a: Rgb, b: Rgb| (brightness(a) - brightness(b)).abs();
        for look in &LOOKS {
            let back = [look.card.back.r, look.card.back.g, look.card.back.b];
            assert!(far(look.card.ink, back) > 0.45, "{}: words on a panel", look.name);
            for chosen in [None].into_iter().chain((1..=18).map(crate::logic::colour)) {
                let theme = look.theme(look.card.ink, chosen, [1.0, 0.8, 0.5]);
                assert!(far(theme.accent, back) > 0.22, "{}: {:?} on {back:?}", look.name, theme.accent);
                assert!(far(theme.accent, theme.on_accent) > 0.35, "{}: words on {:?}", look.name, theme.accent);
            }
        }
    }

    #[test]
    fn the_colour_of_a_style_is_not_lost_on_its_plate() {
        let lost: Vec<_> = LOOKS.iter().filter(|l| l.accent.is_some() && l.hides(l.theme(l.ink, None, WHITE).accent)).map(|l| l.name).collect();
        assert_eq!(lost, ["Windows XP", "Frutiger Aero", "Aqua", "Aurora"], "these take the ink of their words instead");
    }

    #[test]
    fn styles_of_earlier_versions_are_found() {
        assert!(BEFORE.iter().all(|(now, old)| old.iter().all(|old| named(old).is_some_and(|i| LOOKS[i].name == *now))));
        assert!(LOOKS.iter().enumerate().all(|(i, look)| named(look.name) == Some(i)), "no name of today means another style");
        assert_eq!((named("Maximal").map(|i| LOOKS[i].name), named("nothing like that")), (Some("Brutal"), None));
    }
}
