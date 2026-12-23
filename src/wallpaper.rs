//! Moving wallpapers behind the desktop icons, drawn by the graphics card in a process of their own.
//! Glimt ends that process during games, which gives back all of its memory, and whenever another wallpaper program is running.

use std::cell::Cell;
use std::ffi::c_void;
use std::path::PathBuf;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::Globalization::{GEO_LATITUDE, GetGeoInfoEx, GetUserDefaultGeoName};
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::Storage::Xps::{PRINT_WINDOW_FLAGS, PrintWindow};
use windows::Win32::System::Power::{POWERBROADCAST_SETTING, RegisterPowerSettingNotification};
use windows::Win32::System::SystemServices::GUID_CONSOLE_DISPLAY_STATE;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_RBUTTON};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, Interface, PCWSTR, Result, w};

use crate::draw::{Gfx, Picture, save_png};
use crate::logic::{light_color, Rgb};
use crate::film::Film;
use crate::{sound, sys};

pub const SCENES: [&str; 52] = ["Norrsken", "Horisont", "Silke", "Eldflugor", "Rymden", "Svart hål", "Neonstad", "Regn", "Sakura", "Paradis", "Lava", "Snöstuga", "Krom", "Pastell", "Kod", "Planeten", "Sommaräng", "Bläck", "Dimskog", "Ögat", "Blomman", "Glastangenter", "Regnväg", "Stad från ovan", "Bladverk", "Rymdfönster", "Röd skog", "Drömträdet", "Band", "Flytande guld", "Splittrad ring", "Svärdet", "Skuggan", "Veck", "Dalen", "Pappersvågor", "Pixelträdgård", "Djungel", "Impasto", "Höstdal", "Solnedgång", "Toppar", "Glaskulor", "Pixelstad", "Pixelhav", "Pixelrymd", "Pixelvinter", "Pixelfall", "Hajen", "Räfflat ljus", "Julgran", "Årstider"];
/// Desktops saved with a wallpaper that Glimt no longer has get the first one instead.
pub fn still_here(name: &str) -> &str {
    if matches!(name, "Manet" | "Fyren") { SCENES[0] } else { name }
}

/// How many pictures each family of stills has. Their shaders come after the scenes. Only add at the end, because saved desktops know them by number.
/// Cloth, petals, light, hills, glass and waves were added last, and are shown first.
pub const STILLS: [usize; 20] = [6, 8, 4, 6, 5, 5, 4, 5, 5, 8, 6, 6, 5, 5, 5, 4, 5, 5, 8, 6];
const NEWEST: usize = 12;
/// What each family is called.
pub const FAMILIES: [&str; STILLS.len()] = ["Band", "Bergskedjor", "Dyner", "Planetens kant", "Räfflat glas", "Höjdkurvor", "Kuber", "Papperslager", "Kulor", "Mjuka färger", "Bergssjö", "Ovan molnen", "Draperier", "Kronblad", "Strålar", "Mjuka kullar", "Glasvågor", "Färgvågor", "Pixelsjö", "Kallt ljus"];
/// The kinds of wallpapers to choose between in the settings. The first one is for all of them.
pub const KINDS: [&str; 8] = ["Alla", "Natur", "Kallt", "Stad", "Rymden", "Abstrakt", "Motiv", "Pixlar"];

/// One wallpaper in the settings: a scene, or a family of stills with all its colours.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Motif {
    Live(usize),
    Still(usize),
}

impl Motif {
    pub fn name(self) -> &'static str {
        match self {
            Motif::Live(scene) => SCENES[scene],
            Motif::Still(family) => FAMILIES[family],
        }
    }

    /// Its place in `KINDS`.
    pub fn kind(self) -> usize {
        match self {
            Motif::Live(scene) => match SCENES[scene] {
                "Räfflat ljus" | "Silke" | "Krom" | "Veck" => 2,
                "Neonstad" | "Regn" | "Regnväg" | "Stad från ovan" | "Solnedgång" => 3,
                "Rymden" | "Svart hål" | "Planeten" | "Rymdfönster" => 4,
                "Pastell" | "Bläck" | "Band" | "Flytande guld" | "Splittrad ring" | "Pappersvågor" | "Impasto" | "Glaskulor" => 5,
                "Kod" | "Ögat" | "Blomman" | "Glastangenter" | "Svärdet" | "Skuggan" => 6,
                name if name.starts_with("Pixel") => 7,
                _ => 1,
            },
            Motif::Still(1 | 2 | 10 | 11) => 1,
            Motif::Still(4 | 19) => 2,
            Motif::Still(3) => 4,
            Motif::Still(18) => 7,
            Motif::Still(_) => 5,
        }
    }
}

/// The colours to choose wallpapers by: what they are called, and the dot.
pub const COLOURS: [(&str, u32); 7] = [("Röda", 0xe5484d), ("Orange och gula", 0xf5a623), ("Gröna", 0x46a758), ("Blå", 0x3b82f6), ("Lila och rosa", 0xc061cb), ("Mörka", 0x15161a), ("Ljusa", 0xf2f2f2)];
const DARKEST: usize = 5;

/// How much of each of `COLOURS` a small BGRA picture has. A hue counts with how strong it is (saturation times lightness),
/// so a clear blue light in the dark is more than the dark around it.
pub fn hues(pixels: &[u8]) -> [f32; COLOURS.len()] {
    let mut all = [0.0; COLOURS.len()];
    // Every seventh dot is enough to know a colour by, and it moves on by row. All of them held up the settings for a quarter of a second.
    let each = 7.0 * 4.0 / pixels.len().max(4) as f32;
    for p in pixels.chunks_exact(4).step_by(7) {
        let [b, g, r] = [p[0], p[1], p[2]].map(|c| c as f32 / 255.0);
        let (high, low) = (r.max(g).max(b), r.min(g).min(b));
        let strong = high - low;
        if strong > 0.0 {
            let turn = 60.0 * if high == r { (g - b) / strong } else if high == g { 2.0 + (b - r) / strong } else { 4.0 + (r - g) / strong };
            let hue = match turn.rem_euclid(360.0) { h if h < 15.0 || h >= 340.0 => 0, h if h < 68.0 => 1, h if h < 170.0 => 2, h if h < 255.0 => 3, _ => 4 };
            all[hue] += strong * each;
        }
        all[DARKEST + (high + low > 1.0) as usize] += each;
    }
    all
}

/// The one of `COLOURS` that a picture is. Only one without a clear hue is dark or light.
pub fn main_hue(all: &[f32; COLOURS.len()]) -> usize {
    const CLEAR: f32 = 0.05;
    let hue = (0..DARKEST).max_by(|a, b| all[*a].total_cmp(&all[*b])).unwrap_or(0);
    if all[hue] >= CLEAR { hue } else if all[DARKEST] >= all[DARKEST + 1] { DARKEST } else { DARKEST + 1 }
}

/// Every wallpaper of one kind, or all of them, with those that belong together beside each other.
pub fn motifs(kind: usize) -> Vec<Motif> {
    let mut all: Vec<Motif> = (0..SCENES.len()).map(Motif::Live).chain((0..STILLS.len()).map(Motif::Still)).filter(|motif| kind == 0 || motif.kind() == kind).collect();
    all.sort_by_key(|motif| motif.kind());
    all
}

/// All of them side by side, `SHEET` in a row, in the order of `stills`.
pub const STILL_SHEET: &[u8] = include_bytes!("../bilder/stilla.jpg");
pub const SHEET: usize = 8;
/// The size of `STILL_SHEET`, half of what `tests::look` draws.
pub const SHEET_SIZE: (u32, u32) = (1920, 1890);
/// Small pictures of them for the settings.
pub const PICTURES: [&[u8]; SCENES.len()] = [include_bytes!("../bilder/norrsken.jpg"), include_bytes!("../bilder/horisont.jpg"), include_bytes!("../bilder/silke.jpg"), include_bytes!("../bilder/eldflugor.jpg"), include_bytes!("../bilder/rymden.jpg"), include_bytes!("../bilder/svart-hal.jpg"), include_bytes!("../bilder/neonstad.jpg"), include_bytes!("../bilder/regn.jpg"), include_bytes!("../bilder/sakura.jpg"), include_bytes!("../bilder/paradis.jpg"), include_bytes!("../bilder/lava.jpg"), include_bytes!("../bilder/snostuga.jpg"), include_bytes!("../bilder/krom.jpg"), include_bytes!("../bilder/pastell.jpg"), include_bytes!("../bilder/kod.jpg"), include_bytes!("../bilder/planeten.jpg"), include_bytes!("../bilder/sommarang.jpg"), include_bytes!("../bilder/black.jpg"), include_bytes!("../bilder/dimskog.jpg"), include_bytes!("../bilder/ogat.jpg"), include_bytes!("../bilder/blomman.jpg"), include_bytes!("../bilder/glastangenter.jpg"), include_bytes!("../bilder/regnvag.jpg"), include_bytes!("../bilder/stad-fran-ovan.jpg"), include_bytes!("../bilder/bladverk.jpg"), include_bytes!("../bilder/rymdfonster.jpg"), include_bytes!("../bilder/rod-skog.jpg"), include_bytes!("../bilder/dromtradet.jpg"), include_bytes!("../bilder/band.jpg"), include_bytes!("../bilder/flytande-guld.jpg"), include_bytes!("../bilder/splittrad-ring.jpg"), include_bytes!("../bilder/svardet.jpg"), include_bytes!("../bilder/skuggan.jpg"), include_bytes!("../bilder/veck.jpg"), include_bytes!("../bilder/dalen.jpg"), include_bytes!("../bilder/pappersvagor.jpg"), include_bytes!("../bilder/pixeltradgard.jpg"), include_bytes!("../bilder/djungel.jpg"), include_bytes!("../bilder/impasto.jpg"), include_bytes!("../bilder/hostdal.jpg"), include_bytes!("../bilder/solnedgang.jpg"), include_bytes!("../bilder/toppar.jpg"), include_bytes!("../bilder/glaskulor.jpg"), include_bytes!("../bilder/pixelstad.jpg"), include_bytes!("../bilder/pixelhav.jpg"), include_bytes!("../bilder/pixelrymd.jpg"), include_bytes!("../bilder/pixelvinter.jpg"), include_bytes!("../bilder/pixelfall.jpg"), include_bytes!("../bilder/hajen.jpg"), include_bytes!("../bilder/rafflat-ljus.jpg"), include_bytes!("../bilder/julgran.jpg"), include_bytes!("../bilder/arstider.jpg")];
const FRAME: Duration = Duration::from_millis(33);
/// While the pointer moves over the desktop.
const QUICK: Duration = Duration::from_millis(16);

// ---------- painting ----------

#[repr(C)]
struct Now {
    size: [f32; 2],
    time: f32,
    hour: f32,
    light: Rgb,
    passed: f32,
    touch: Touch,
    /// How light it is, and how far its colours are turned, in radians.
    look: [f32; 4],
}

// The graphics card takes it in pieces of 16 bytes.
const _: () = assert!(size_of::<Now>().is_multiple_of(16));

/// How many of the latest presses are kept, and how many marks in all.
pub const PRESSES: usize = 16;
pub const MARKS: usize = 64;
/// How far the pointer moves before a drag leaves the next point, in heights. Half of it is within the reach of a finger on the drops of Bladverk.
// shortcut: the points are 1.68 heights of drags in all and the oldest go at once, keep more when a scene shows it
const STEP: f32 = 0.035;
/// Seconds for a mark that is not there, or for a button that was never let go.
const NEVER: f32 = 99.0;
/// How long Windows may take to see a press that Glimt has already told about.
const SEEN_WITHIN: f32 = 0.3;

/// What the user does to the picture. Places are in heights of the screen, counted upwards.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Touch {
    pointer: [f32; 2],
    spot: [f32; 2],
    since: f32,
    alive: f32,
    before: [f32; 2],
    /// Water that gathers under the pointer in the rain, and how much.
    blob: [f32; 2],
    mass: f32,
    /// 1 while the button is down after a press on the empty desktop.
    held: f32,
    /// Where it was let go, and how many seconds ago.
    freed_at: [f32; 2],
    freed: f32,
    /// How many seconds of the scene pass in a second, so that a scene can tell what it looked like at a mark.
    pace: f32,
    /// x, y, age in seconds and what it is, newest first. The first `PRESSES` are presses (1, or 2 once it became a drag), the rest are points along drags (0).
    marks: [[f32; 4]; MARKS],
}

impl Default for Touch {
    fn default() -> Self {
        Touch { pointer: [0.0; 2], spot: [0.0; 2], since: 0.0, alive: 0.0, before: [0.0; 2], blob: [0.0; 2], mass: 0.0, held: 0.0, freed_at: [0.0; 2], freed: NEVER, pace: 1.0, marks: [[0.0, 0.0, NEVER, 0.0]; MARKS] }
    }
}

/// The speed, light and colour that the user has chosen for this wallpaper, see `look_of`.
static LOOK_NOW: AtomicUsize = AtomicUsize::new(LOOK_PLAIN);
const LOOK_PLAIN: usize = 1 + 3;
/// Normal speed and light, colours as they are, not mirrored, not in letters.
pub const PLAIN_LOOK: [usize; 5] = [1, 1, 0, 0, 0];
const SPEEDS: [f32; 3] = [0.5, 1.0, 2.0];
const LIGHTS: [f32; 3] = [0.7, 1.0, 1.25];

/// What the user has chosen for the live wallpaper that is on, in one number.
pub fn look_of(state: &crate::logic::State, scene: &str) -> usize {
    let [speed, light, hue, mirror, letters] = state.scene_looks.get(scene).copied().unwrap_or(PLAIN_LOOK);
    // Which scene it is does not matter here: the wallpaper knows that itself, also while another one is tried.
    speed + 3 * light + 9 * hue + 54 * mirror + 108 * letters + 216 * (state.clock == crate::logic::CLOCKS) as usize
}

/// A click on the desktop that has not been drawn yet.
static CLICKED: AtomicBool = AtomicBool::new(false);

impl Touch {
    /// The same, in a picture that is turned right to left. `wide` is the width in heights.
    fn mirrored(self, wide: f32) -> Touch {
        let flip = |[x, y]: [f32; 2]| [wide - x, y];
        let marks = self.marks.map(|[x, y, age, kind]| [wide - x, y, age, kind]);
        Touch { pointer: flip(self.pointer), spot: flip(self.spot), before: flip(self.before), blob: flip(self.blob), freed_at: flip(self.freed_at), marks, ..self }
    }

    /// Follow the pointer and react once to a press, even if it becomes a selection drag.
    fn follow(&mut self, size: (i32, i32), time: f32, hand: &mut Hand) -> bool {
        let mut at = POINT::default();
        // Windows reads the buttons as they sit on the mouse, also when the user has swapped them.
        let button = if unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0 { VK_RBUTTON } else { VK_LBUTTON };
        let (_, down, front) = unsafe { (GetCursorPos(&mut at), GetAsyncKeyState(button.0 as i32) < 0, GetForegroundWindow()) };
        let goal = [at.x as f32 / size.1 as f32, 1.0 - at.y as f32 / size.1 as f32];
        let side = |x: f32| x * size.1 as f32 / size.0 as f32;
        let (press, pressed) = (CLICKED.swap(false, Relaxed), !std::mem::replace(&mut hand.was_down, down) && down);
        let way = self.step(goal, press, down, time, &mut hand.waiting);
        // Without Glimt's own mouse there is no word about presses, so the desktop in front has to do. That only rings.
        let click = !press && pressed && self.since > 0.3 && is_desktop(front);
        if click {
            (self.spot, self.since) = (goal, 0.0);
        }
        if press || click {
            sound::touched(side(goal[0]));
        }
        let speed = (way * (1.0 - (-time * 9.0).exp()) / time.max(0.001)).min(4.0);
        sound::pulled(if self.held > 0.0 { speed } else { 0.0 }, side(self.pointer[0]));
        way > 0.002 || self.since < 3.0 || self.held > 0.0 || self.mass > 0.0 || self.freed < 3.0
    }

    /// One picture's worth of time. `goal` is where the mouse is, `press` that it has just gone down on the empty desktop
    /// and `down` that the button is down. `waiting` is what is left of the time to see a press. Returns how far behind the pointer was.
    fn step(&mut self, goal: [f32; 2], press: bool, down: bool, time: f32, waiting: &mut f32) -> f32 {
        if self.alive == 0.0 {
            *self = Touch { pointer: goal, since: NEVER, alive: 1.0, ..*self };
        }
        // A press is where the mouse is, however far behind the soft pointer is, or it would pull what was only clicked.
        if press {
            self.pointer = goal;
        }
        let part = 1.0 - (-time * 9.0).exp();
        let way = [goal[0] - self.pointer[0], goal[1] - self.pointer[1]];
        self.before = self.pointer;
        self.pointer = [self.pointer[0] + way[0] * part, self.pointer[1] + way[1] * part];
        self.since += time;
        self.freed = (self.freed + time).min(NEVER);
        self.marks.iter_mut().for_each(|mark| mark[2] = (mark[2] + time).min(NEVER));
        let was = self.held > 0.0;
        if press {
            (self.spot, self.since, *waiting) = (goal, 0.0, SEEN_WITHIN);
            self.marks[..PRESSES].rotate_right(1);
            self.marks[0] = [goal[0], goal[1], 0.0, 1.0];
        }
        let held = down && (was || *waiting > 0.0);
        // The press may be told about before Windows has seen it, or the button may be up again already.
        let tapped = *waiting > 0.0 && !held && *waiting <= time;
        *waiting = if held { 0.0 } else { (*waiting - time).max(0.0) };
        if held && !press {
            let [x, y, age, _] = self.marks[PRESSES];
            let last = if age < self.marks[0][2] { [x, y] } else { [self.marks[0][0], self.marks[0][1]] };
            let far = [goal[0] - last[0], goal[1] - last[1]];
            let long = far[0].hypot(far[1]);
            for k in 1..=((long / STEP) as usize).min(MARKS - PRESSES) {
                let along = k as f32 * STEP / long;
                self.marks[PRESSES..].rotate_right(1);
                self.marks[PRESSES] = [last[0] + far[0] * along, last[1] + far[1] * along, 0.0, 0.0];
                self.marks[0][3] = 2.0;
            }
        }
        if was && !held || tapped {
            (self.freed_at, self.freed) = (self.pointer, 0.0);
            // A last point where a drag was let go. Its age says for how long, also when there have been other presses since.
            if self.marks[0][3] == 2.0 {
                self.marks[PRESSES..].rotate_right(1);
                self.marks[PRESSES] = [self.pointer[0], self.pointer[1], 0.0, 3.0];
            }
        }
        self.hold(held, time);
        way[0].abs() + way[1].abs()
    }

    /// Water gathers as long as the button is down. Let go, it runs down the glass and gets smaller on the way.
    fn hold(&mut self, held: bool, time: f32) {
        self.held = held as u8 as f32;
        if held {
            (self.blob, self.mass) = (self.pointer, (self.mass + time * 0.7).clamp(0.25, 1.0));
        } else if self.mass > 0.0 {
            self.blob[1] -= time * (0.10 + 0.55 * self.mass);
            self.mass = if self.blob[1] < -0.1 { 0.0 } else { (self.mass - time * 0.22).max(0.0) };
        }
    }
}

/// What the process remembers about the button from picture to picture.
#[derive(Default)]
struct Hand {
    was_down: bool,
    waiting: f32,
}

pub struct Painter {
    pub device: ID3D11Device,
    context: ID3D11DeviceContext,
    now: ID3D11Buffer,
    picture: ID3D11PixelShader,
    stir: ID3D11PixelShader,
    /// The trail of the pointer, now and in the picture before.
    trail: [(ID3D11RenderTargetView, ID3D11ShaderResourceView); 2],
    /// Which of them is the newest, and how many seconds nothing has been pulled.
    turn: Cell<(usize, f32)>,
}

/// The trail is soft, so it can be small.
const TRAIL: (u32, u32) = (480, 270);
/// After this many seconds nothing is left of it.
const CALM: f32 = 9.0;

/// The maps of the earth, Mars and the moon that a scene reads, each with the texture slot that the shader has it in.
fn maps(scene: usize) -> &'static [(u32, &'static [u8])] {
    const DAY: (u32, &[u8]) = (1, include_bytes!("../bilder/jord-dag.jpg"));
    const NIGHT: (u32, &[u8]) = (2, include_bytes!("../bilder/jord-natt.jpg"));
    const CLOUDS: (u32, &[u8]) = (3, include_bytes!("../bilder/jord-moln.jpg"));
    const NEAR: (u32, &[u8]) = (4, include_bytes!("../bilder/jord-natt-nara.jpg"));
    const MARS: (u32, &[u8]) = (5, include_bytes!("../bilder/mars.jpg"));
    const MOON: (u32, &[u8]) = (6, include_bytes!("../bilder/mane.jpg"));
    let name = SCENES.get(scene).copied().unwrap_or_else(|| FAMILIES[scene - SCENES.len()]);
    match name {
        "Rymdfönster" => &[DAY, NIGHT, CLOUDS],
        "Planetens kant" => &[DAY, NIGHT, CLOUDS, NEAR, MARS],
        "Horisont" | "Eldflugor" | "Snöstuga" | "Röd skog" | "Drömträdet" | "Toppar" | "Bergskedjor" | "Dyner" | "Bergssjö" | "Ovan molnen" => &[MOON],
        _ => &[],
    }
}

/// A JPEG as rows of pixels: its width and height, whether it is grey with one byte a pixel (else it is RGBA), and the pixels.
fn decoded(images: &IWICImagingFactory, file: &[u8]) -> Result<(u32, u32, bool, Vec<u8>)> {
    unsafe {
        let stream = images.CreateStream()?;
        stream.InitializeFromMemory(file)?;
        let frame = images.CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?.GetFrame(0)?;
        let grey = frame.GetPixelFormat()? == GUID_WICPixelFormat8bppGray;
        let converter = images.CreateFormatConverter()?;
        converter.Initialize(&frame, if grey { &GUID_WICPixelFormat8bppGray } else { &GUID_WICPixelFormat32bppRGBA }, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom)?;
        let (mut width, mut height) = (0, 0);
        converter.GetSize(&mut width, &mut height)?;
        let row = width * if grey { 1 } else { 4 };
        let mut pixels = vec![0; (row * height) as usize];
        converter.CopyPixels(std::ptr::null(), row, &mut pixels)?;
        Ok((width, height, grey, pixels))
    }
}

/// Puts the maps in their slots, with all their smaller copies, and the sampler that goes round the ball with them. `paint` never touches these.
fn bind(device: &ID3D11Device, context: &ID3D11DeviceContext, maps: &[(u32, &[u8])]) -> Result<()> {
    unsafe {
        let mut round = None;
        let about = D3D11_SAMPLER_DESC { Filter: D3D11_FILTER_ANISOTROPIC, MaxAnisotropy: 8, AddressU: D3D11_TEXTURE_ADDRESS_WRAP, AddressV: D3D11_TEXTURE_ADDRESS_CLAMP, AddressW: D3D11_TEXTURE_ADDRESS_CLAMP, MaxLOD: f32::MAX, ..Default::default() };
        device.CreateSamplerState(&about, Some(&mut round))?;
        context.PSSetSamplers(1, Some(&[round]));
        if maps.is_empty() {
            return Ok(());
        }
        // Decoding needs COM. A thread that has it already, of either kind, keeps what it has.
        _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let images: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let one_channel = device.CheckFormatSupport(DXGI_FORMAT_R8_UNORM)? & D3D11_FORMAT_SUPPORT_MIP_AUTOGEN.0 as u32 != 0;
        for &(slot, file) in maps {
            let (width, height, grey, mut pixels) = decoded(&images, file)?;
            if grey && !one_channel {
                pixels = pixels.iter().flat_map(|&v| [v, v, v, 255]).collect();
            }
            let single = grey && one_channel;
            let about = D3D11_TEXTURE2D_DESC { Width: width, Height: height, MipLevels: 0, ArraySize: 1, Format: if single { DXGI_FORMAT_R8_UNORM } else { DXGI_FORMAT_R8G8B8A8_UNORM }, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 }, Usage: D3D11_USAGE_DEFAULT, BindFlags: (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32, MiscFlags: D3D11_RESOURCE_MISC_GENERATE_MIPS.0 as u32, ..Default::default() };
            let (mut texture, mut view) = (None, None);
            device.CreateTexture2D(&about, None, Some(&mut texture))?;
            let texture: ID3D11Texture2D = texture.unwrap();
            context.UpdateSubresource(&texture, 0, None, pixels.as_ptr() as *const c_void, width * if single { 1 } else { 4 }, 0);
            device.CreateShaderResourceView(&texture, None, Some(&mut view))?;
            context.GenerateMips(view.as_ref());
            context.PSSetShaderResources(slot, Some(&[view]));
        }
        Ok(())
    }
}

impl Painter {
    pub fn new(scene: usize) -> Result<Self> {
        Self::from_code(COMPILED[scene], maps(scene))
    }

    fn from_code(code: [&[u8]; 3], maps: &[(u32, &[u8])]) -> Result<Self> {
        unsafe {
            let (mut device, mut context) = (None, None);
            D3D11CreateDevice(None, D3D_DRIVER_TYPE_HARDWARE, HMODULE::default(), D3D11_CREATE_DEVICE_SINGLETHREADED | D3D11_CREATE_DEVICE_PREVENT_INTERNAL_THREADING_OPTIMIZATIONS, None, D3D11_SDK_VERSION, Some(&mut device), None, Some(&mut context))?;
            let (device, context): (ID3D11Device, ID3D11DeviceContext) = (device.unwrap(), context.unwrap());
            let (mut corners, mut picture, mut now) = (None, None, None);
            device.CreateVertexShader(code[0], None, Some(&mut corners))?;
            device.CreatePixelShader(code[1], None, Some(&mut picture))?;
            let about = D3D11_BUFFER_DESC { ByteWidth: size_of::<Now>() as u32, BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32, ..Default::default() };
            device.CreateBuffer(&about, None, Some(&mut now))?;
            let mut stir = None;
            device.CreatePixelShader(code[2], None, Some(&mut stir))?;
            let small = D3D11_TEXTURE2D_DESC { Width: TRAIL.0, Height: TRAIL.1, MipLevels: 1, ArraySize: 1, Format: DXGI_FORMAT_R16G16B16A16_FLOAT, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 }, Usage: D3D11_USAGE_DEFAULT, BindFlags: (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32, ..Default::default() };
            let layer = || -> Result<_> {
                let (mut texture, mut onto, mut from) = (None, None, None);
                device.CreateTexture2D(&small, None, Some(&mut texture))?;
                let texture: ID3D11Texture2D = texture.unwrap();
                device.CreateRenderTargetView(&texture, None, Some(&mut onto))?;
                device.CreateShaderResourceView(&texture, None, Some(&mut from))?;
                let onto: ID3D11RenderTargetView = onto.unwrap();
                context.ClearRenderTargetView(&onto, &[0.0; 4]);
                Ok((onto, from.unwrap()))
            };
            let trail = [layer()?, layer()?];
            let mut soft = None;
            let about = D3D11_SAMPLER_DESC { Filter: D3D11_FILTER_MIN_MAG_LINEAR_MIP_POINT, AddressU: D3D11_TEXTURE_ADDRESS_CLAMP, AddressV: D3D11_TEXTURE_ADDRESS_CLAMP, AddressW: D3D11_TEXTURE_ADDRESS_CLAMP, MaxLOD: f32::MAX, ..Default::default() };
            device.CreateSamplerState(&about, Some(&mut soft))?;
            context.PSSetSamplers(0, Some(&[soft]));
            bind(&device, &context, maps)?;
            context.VSSetShader(corners.as_ref(), None);
            context.PSSetConstantBuffers(0, Some(&[now.clone()]));
            context.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            Ok(Painter { device, context, now: now.unwrap(), picture: picture.unwrap(), stir: stir.unwrap(), trail, turn: Cell::new((0, CALM)) })
        }
    }

    /// `passed` is the time in seconds since the picture before.
    pub fn paint(&self, onto: &ID3D11Texture2D, size: (u32, u32), time: f32, hour: f32, (touch, passed): (Touch, f32), look: [f32; 4]) -> Result<()> {
        unsafe {
            let mut view = None;
            self.device.CreateRenderTargetView(onto, None, Some(&mut view))?;
            let now = Now { size: [size.0 as f32, size.1 as f32], time, hour, light: light_color(hour), passed, touch, look };
            self.context.UpdateSubresource(&self.now, 0, None, &now as *const _ as *const c_void, 0, 0);
            let area = |size: (u32, u32)| self.context.RSSetViewports(Some(&[D3D11_VIEWPORT { Width: size.0 as f32, Height: size.1 as f32, MaxDepth: 1.0, ..Default::default() }]));
            let (newest, calm) = self.turn.get();
            let calm = if touch.held > 0.0 || touch.mass > 0.0 { 0.0 } else { calm + passed };
            let trail = if calm < CALM {
                let next = 1 - newest;
                area(TRAIL);
                self.context.PSSetShaderResources(0, Some(&[None])); // never read and written at once
                self.context.OMSetRenderTargets(Some(&[Some(self.trail[next].0.clone())]), None);
                self.context.PSSetShaderResources(0, Some(&[Some(self.trail[newest].1.clone())]));
                self.context.PSSetShader(&self.stir, None);
                self.context.Draw(3, 0);
                self.turn.set((next, calm));
                Some(next)
            } else {
                if self.turn.replace((newest, CALM)).1 < CALM {
                    self.trail.iter().for_each(|t| self.context.ClearRenderTargetView(&t.0, &[0.0; 4]));
                }
                None
            };
            area(size);
            self.context.OMSetRenderTargets(Some(&[view]), None);
            self.context.PSSetShaderResources(0, Some(&[trail.map(|i| self.trail[i].1.clone())]));
            self.context.PSSetShader(&self.picture, None);
            self.context.Draw(3, 0);
            Ok(())
        }
    }
}

/// What a window shows. `pixels` is stretched to the size of the window.
pub fn chain(device: &ID3D11Device, window: HWND, pixels: (u32, u32)) -> Result<IDXGISwapChain1> {
    let about = DXGI_SWAP_CHAIN_DESC1 {
        Width: pixels.0,
        Height: pixels.1,
        Format: DXGI_FORMAT_B8G8R8A8_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
        BufferCount: 2,
        Scaling: DXGI_SCALING_STRETCH,
        SwapEffect: DXGI_SWAP_EFFECT_FLIP_DISCARD,
        ..Default::default()
    };
    unsafe {
        let factory: IDXGIFactory2 = device.cast::<IDXGIDevice>()?.GetAdapter()?.GetParent()?;
        factory.CreateSwapChainForHwnd(device, window, &about, None, None)
    }
}

/// Something to paint on that nobody sees.
pub fn canvas(device: &ID3D11Device, size: (u32, u32)) -> Result<ID3D11Texture2D> {
    let about = D3D11_TEXTURE2D_DESC { Width: size.0, Height: size.1, MipLevels: 1, ArraySize: 1, Format: DXGI_FORMAT_B8G8R8A8_UNORM, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 }, Usage: D3D11_USAGE_DEFAULT, BindFlags: D3D11_BIND_RENDER_TARGET.0 as u32, ..Default::default() };
    let mut canvas = None;
    unsafe { device.CreateTexture2D(&about, None, Some(&mut canvas))? };
    Ok(canvas.unwrap())
}

/// What is on a canvas, as rows of BGRA pixels.
pub fn read_back(device: &ID3D11Device, context: &ID3D11DeviceContext, canvas: &ID3D11Texture2D, size: (u32, u32)) -> Result<Vec<u8>> {
    let (mut about, mut copy) = (D3D11_TEXTURE2D_DESC::default(), None);
    unsafe {
        canvas.GetDesc(&mut about);
        let readable = D3D11_TEXTURE2D_DESC { Usage: D3D11_USAGE_STAGING, BindFlags: 0, CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32, ..about };
        device.CreateTexture2D(&readable, None, Some(&mut copy))?;
        let copy: ID3D11Texture2D = copy.unwrap();
        context.CopyResource(&copy, canvas);
        let mut map = D3D11_MAPPED_SUBRESOURCE::default();
        context.Map(&copy, 0, D3D11_MAP_READ, 0, Some(&mut map))?;
        let rows = std::slice::from_raw_parts(map.pData as *const u8, (map.RowPitch * size.1) as usize);
        let pixels = rows.chunks(map.RowPitch as usize).flat_map(|row| &row[..size.0 as usize * 4]).copied().collect();
        context.Unmap(&copy, 0);
        Ok(pixels)
    }
}

impl Painter {
    /// Puts a picture of BGRA pixels in a texture slot of its own, which `paint` never touches.
    pub fn show_at(&self, slot: u32, width: u32, height: u32, bgra: &[u8]) -> Result<()> {
        let about = D3D11_TEXTURE2D_DESC { Width: width, Height: height, MipLevels: 1, ArraySize: 1, Format: DXGI_FORMAT_B8G8R8A8_UNORM, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 }, Usage: D3D11_USAGE_DEFAULT, BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32, ..Default::default() };
        let data = D3D11_SUBRESOURCE_DATA { pSysMem: bgra.as_ptr() as *const c_void, SysMemPitch: width * 4, SysMemSlicePitch: 0 };
        let (mut texture, mut view) = (None, None);
        assert!(bgra.len() == (width * height * 4) as usize);
        unsafe {
            self.device.CreateTexture2D(&about, Some(&data), Some(&mut texture))?;
            self.device.CreateShaderResourceView(&texture.unwrap(), None, Some(&mut view))?;
            self.context.PSSetShaderResources(slot, Some(&[view]));
        }
        Ok(())
    }

    /// One picture as rows of BGRA pixels.
    pub fn still(&self, size: (u32, u32), time: f32, hour: f32) -> Result<Vec<u8>> {
        self.touched(size, time, hour, Touch::default())
    }

    fn touched(&self, size: (u32, u32), time: f32, hour: f32, touch: Touch) -> Result<Vec<u8>> {
        self.pulled(size, time, hour, &[touch], [1.0, 0.0, 0.0, 0.0])
    }

    /// The picture after all of these, one every thirtieth of a second.
    fn pulled(&self, size: (u32, u32), time: f32, hour: f32, touches: &[Touch], look: [f32; 4]) -> Result<Vec<u8>> {
        let canvas = canvas(&self.device, size)?;
        for touch in touches {
            self.paint(&canvas, size, time, hour, (*touch, 1.0 / 30.0), look)?;
        }
        read_back(&self.device, &self.context, &canvas, size)
    }
}

/// Writes a scene, as it looks right now, to a picture that fills the main screen.
pub fn save_picture(scene: usize, file: &str) -> Result<()> {
    let now = sys::now();
    _ = unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    let (width, height) = screen();
    let size = (width as u32, height as u32);
    let pixels = Painter::new(scene)?.still(size, 60.0, hour(scene, &now))?;
    save_png(&Gfx::new()?.images, file, size.0, size.1, &pixels)
}

/// The hour that a scene is painted at. For the seasons it is the time of the year where the user lives.
pub fn hour(scene: usize, now: &SYSTEMTIME) -> f32 {
    if SCENES[scene] == "Årstider" {
        static SOUTH: OnceLock<bool> = OnceLock::new(); // this is asked for every picture
        return season(now, *SOUTH.get_or_init(|| {
            let mut region = [0; 16];
            unsafe { GetUserDefaultGeoName(&mut region) > 0 && south(PCWSTR(region.as_ptr())) }
        }));
    }
    now.wHour as f32 + now.wMinute as f32 / 60.0 + now.wSecond as f32 / 3600.0
}

/// 0 is the middle of winter and 12 the middle of summer.
fn season(now: &SYSTEMTIME, south: bool) -> f32 {
    ((now.wMonth as f32 - 1.0 + (now.wDay as f32 - 15.0) / 31.0) * 2.0 + if south { 12.0 } else { 0.0 }).rem_euclid(24.0)
}

/// Whether a region of Windows, such as AU, lies south of the equator.
fn south(region: PCWSTR) -> bool {
    let mut degrees = [0; 32];
    unsafe { GetGeoInfoEx(region, GEO_LATITUDE, Some(&mut degrees)) > 0 && degrees[0] == b'-' as u16 }
}

/// Family and number of every still, mixed so that neighbours differ.
pub fn stills() -> Vec<(usize, usize)> {
    let of = |families: std::ops::Range<usize>| (0..8).flat_map(move |n| families.clone().filter(move |family| n < STILLS[*family]).map(move |family| (family, n)));
    of(NEWEST..STILLS.len()).chain(of(0..NEWEST)).collect()
}

/// Writes a still that fills the main screen.
pub fn save_still(family: usize, number: usize, file: &str) -> Result<()> {
    unsafe {
        _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }
    let (width, height) = screen();
    let size = (width as u32, height as u32);
    let pixels = Painter::new(SCENES.len() + family)?.still(size, number as f32, 12.0)?;
    save_png(&Gfx::new()?.images, file, size.0, size.1, &pixels)
}

/// Every scene and family of stills as build.rs compiled it: the corners, the picture and the trail.
const COMPILED: [[&[u8]; 3]; SCENES.len() + STILLS.len()] = include!(concat!(env!("OUT_DIR"), "/scenes.rs"));

// ---------- the layer behind the icons ----------

/// The window to live in and the window to lie right below, if any.
fn place() -> Result<(HWND, Option<HWND>)> {
    unsafe extern "system" fn visit(window: HWND, data: LPARAM) -> BOOL {
        unsafe {
            if FindWindowExW(Some(window), None, w!("SHELLDLL_DefView"), None).is_ok() {
                *(data.0 as *mut HWND) = FindWindowExW(None, Some(window), w!("WorkerW"), None).unwrap_or_default();
            }
        }
        true.into()
    }
    unsafe {
        const MAKE_WALLPAPER_LAYER: u32 = 0x052C; // not documented, but what every wallpaper program uses
        let desktop = FindWindowW(w!("Progman"), None)?;
        _ = SendMessageTimeoutW(desktop, MAKE_WALLPAPER_LAYER, WPARAM(0xD), LPARAM(1), SMTO_NORMAL, 1000, None);
        // Newer Windows 11 keeps icons and wallpaper as children of one window, older versions use a window of its own.
        if GetWindowLongW(desktop, GWL_EXSTYLE) as u32 & WS_EX_NOREDIRECTIONBITMAP.0 != 0 {
            return Ok((desktop, Some(FindWindowExW(Some(desktop), None, w!("SHELLDLL_DefView"), None)?)));
        }
        let mut layer = HWND::default();
        _ = EnumWindows(Some(visit), LPARAM(&mut layer as *mut _ as isize));
        if layer.is_invalid() { Err(E_FAIL.into()) } else { Ok((layer, None)) }
    }
}

/// Windows that act as wallpaper right now: Glimt's own and one from another program, such as Wallpaper Engine or Lively.
pub fn running() -> (Option<HWND>, Option<HWND>) {
    struct Look {
        explorer: u32,
        own: Option<HWND>,
        other: Option<HWND>,
    }
    unsafe extern "system" fn child(window: HWND, data: LPARAM) -> BOOL {
        let look = unsafe { &mut *(data.0 as *mut Look) };
        let mut process = 0;
        unsafe { GetWindowThreadProcessId(window, Some(&mut process)) };
        if process != look.explorer && unsafe { IsWindowVisible(window) }.as_bool() && covers_screen(window) {
            let mut name = [0u16; 32];
            let length = unsafe { GetClassNameW(window, &mut name) } as usize;
            if String::from_utf16_lossy(&name[..length]) == "GlimtWallpaper" { _ = look.own.get_or_insert(window) /* the topmost, while two of them change places */ } else { _ = look.other.get_or_insert(window) }
        }
        true.into()
    }
    let mut look = Look { explorer: 0, own: None, other: None };
    unsafe {
        if let Ok(desktop) = FindWindowW(w!("Progman"), None) {
            GetWindowThreadProcessId(desktop, Some(&mut look.explorer));
            // The windows of the desktop are asked for by their class, instead of asking every window of the computer for its class.
            let data = LPARAM(&mut look as *mut _ as isize);
            let mut worker = None;
            while let Ok(next) = FindWindowExW(None, worker, w!("WorkerW"), None) {
                _ = EnumChildWindows(Some(next), Some(child), data);
                worker = Some(next);
            }
            _ = EnumChildWindows(Some(desktop), Some(child), data);
        }
    }
    (look.own, look.other)
}

fn screen() -> (i32, i32) {
    unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) }
}

fn covers_screen(window: HWND) -> bool {
    let mut r = RECT::default();
    let size = screen();
    unsafe { GetWindowRect(window, &mut r) }.is_ok() && r.left <= 0 && r.top <= 0 && r.right >= size.0 && r.bottom >= size.1
}

/// A small copy of what a wallpaper window shows on the main screen, for the glass.
pub fn capture(window: HWND, width: i32, height: i32) -> Option<Picture> {
    const WITH_GRAPHICS_CARD: PRINT_WINDOW_FLAGS = PRINT_WINDOW_FLAGS(2);
    unsafe {
        let mut r = RECT::default();
        if IsHungAppWindow(window).as_bool() || GetWindowRect(window, &mut r).is_err() {
            return None;
        }
        let (size, desktop) = (screen(), GetDC(None));
        let (large, small) = (CreateCompatibleDC(Some(desktop)), CreateCompatibleDC(Some(desktop)));
        let (from, to) = (CreateCompatibleBitmap(desktop, r.right - r.left, r.bottom - r.top), CreateCompatibleBitmap(desktop, width, height));
        let (old_from, old_to) = (SelectObject(large, from.into()), SelectObject(small, to.into()));
        let mut pixels = vec![0u8; (width * height * 4) as usize];
        let mut done = PrintWindow(window, large, WITH_GRAPHICS_CARD).as_bool();
        SetStretchBltMode(small, HALFTONE);
        done &= StretchBlt(small, 0, 0, width, height, Some(large), -r.left, -r.top, size.0, size.1, SRCCOPY).as_bool();
        (SelectObject(large, old_from), SelectObject(small, old_to));
        done &= GetDIBits(desktop, to, 0, height as u32, Some(pixels.as_mut_ptr() as *mut c_void), &mut sys::top_down_bitmap(width, height), DIB_RGB_COLORS) == height;
        _ = (DeleteObject(from.into()), DeleteObject(to.into()), DeleteDC(large), DeleteDC(small));
        ReleaseDC(None, desktop);
        // Some programs refuse and leave it black.
        if !done || pixels.chunks(4).all(|p| p[0].max(p[1]).max(p[2]) == 0) {
            return None;
        }
        pixels.chunks_mut(4).for_each(|p| p[3] = 255);
        Some(Picture { width: width as u32, height: height as u32, pixels })
    }
}

// ---------- the process ----------

/// Tells the window how it should sound, with what `loudness` says.
pub const SOUND: u32 = WM_APP;
/// A click on the empty desktop.
pub const CLICK: u32 = WM_APP + 1;
/// Fade away and end.
pub const LEAVE: u32 = WM_APP + 2;
/// A new number from `look_of`.
pub const LOOK: u32 = WM_APP + 3;
static LEAVING: AtomicBool = AtomicBool::new(false);
/// The screen is turned off, so nobody sees what moves.
pub static DARK: AtomicBool = AtomicBool::new(false);
/// How long one wallpaper takes to become another.
const FADE: f32 = 0.9;

/// All that the user has chosen about the sound, in one number.
pub fn loudness(state: &crate::logic::State) -> usize {
    state.sound as usize | (!state.no_effects as usize) << 1 | state.volume << 2
}

/// What lies behind the icons and moves.
#[derive(Clone, PartialEq, Debug)]
pub enum Show {
    /// One of Glimt's own, by its place in `SCENES`.
    Scene(usize),
    /// A film of the user's.
    Film(PathBuf),
}

pub fn start(show: &Show, sound: usize, look: usize) -> std::io::Result<std::process::Child> {
    let mut process = std::process::Command::new(std::env::current_exe()?);
    match show {
        Show::Scene(scene) => process.arg("--wallpaper").arg(scene.to_string()),
        Show::Film(file) => process.arg("--film").arg(file),
    };
    process.args([std::process::id() as usize, sound, look].map(|n| n.to_string())).spawn()
}

pub fn is_desktop(window: HWND) -> bool {
    let mut name = [0u16; 32];
    let length = unsafe { GetClassNameW(window, &mut name) } as usize;
    matches!(String::from_utf16_lossy(&name[..length]).as_str(), "Progman" | "WorkerW")
}

/// Nobody sees the wallpaper, or the widgets on it, behind a maximised window or when the computer is locked.
pub fn covered() -> bool {
    let front = unsafe { GetForegroundWindow() };
    front.is_invalid() || covered_by(front)
}

/// Whether this window in front hides the desktop of the main screen: maximised there, or over all of it.
/// Once all is minimised Windows may leave the keyboard with a minimised window, which still says that it is maximised.
pub fn covered_by(front: HWND) -> bool {
    if unsafe { IsIconic(front) }.as_bool() {
        return false;
    }
    unsafe { IsZoomed(front) }.as_bool() && unsafe { MonitorFromWindow(front, MONITOR_DEFAULTTONEAREST) == MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY) } || sys::fills_screen(front)
}

/// On battery the wallpaper moves half as often, and only answers the mouse as quickly as before.
fn on_battery() -> bool {
    let mut power = windows::Win32::System::Power::SYSTEM_POWER_STATUS::default();
    unsafe { windows::Win32::System::Power::GetSystemPowerStatus(&mut power) }.is_ok() && power.ACLineStatus == 0
}

/// The user is at the desktop or in one of Glimt's own windows, such as the settings where the sound is turned on.
fn in_focus(glimt: u32) -> bool {
    let (front, mut process) = (unsafe { GetForegroundWindow() }, 0);
    unsafe { GetWindowThreadProcessId(front, Some(&mut process)) };
    process == glimt || is_desktop(front)
}

/// Two thirds is enough for soft pictures and more than halves the graphics memory. Others have outlines.
pub fn sharpness((width, height): (u32, u32), scene: usize) -> (u32, u32) {
    if matches!(SCENES[scene], "Neonstad" | "Regn" | "Sakura" | "Paradis" | "Snöstuga" | "Kod" | "Krom" | "Lava" | "Planeten" | "Sommaräng" | "Dimskog" | "Ögat" | "Blomman" | "Glastangenter" | "Stad från ovan" | "Bladverk" | "Rymdfönster" | "Röd skog" | "Drömträdet" | "Band" | "Splittrad ring" | "Svärdet" | "Pixelträdgård" | "Pixelstad" | "Pixelhav" | "Pixelrymd" | "Pixelvinter" | "Pixelfall" | "Hajen" | "Räfflat ljus" | "Julgran") { (width, height) } else { (width * 2 / 3, height * 2 / 3) }
}

/// Asks Windows to tell the window when the screen goes dark. It answers at once with how it is now.
pub(crate) fn follow_screen(window: HWND) -> Result<()> {
    unsafe { RegisterPowerSettingNotification(HANDLE(window.0), &GUID_CONSOLE_DISPLAY_STATE, DEVICE_NOTIFY_WINDOW_HANDLE)? };
    Ok(())
}

/// Whether the screen is dark, if that is what the message is about.
pub(crate) unsafe fn dark(message: u32, wparam: WPARAM, lparam: LPARAM) -> Option<bool> {
    if message != WM_POWERBROADCAST || wparam.0 as u32 != PBT_POWERSETTINGCHANGE || lparam.0 == 0 {
        return None;
    }
    let setting = unsafe { &*(lparam.0 as *const POWERBROADCAST_SETTING) };
    (setting.PowerSetting == GUID_CONSOLE_DISPLAY_STATE).then(|| setting.Data[0] == 0)
}

/// Draws until Glimt ends, the screen changes or the desktop disappears. Glimt starts it again if it is still wanted.
// shortcut: the main screen only, start one for each screen when somebody asks for it
pub fn run(glimt: u32, show: Show, sound: usize, look: usize) -> Result<()> {
    unsafe extern "system" fn on_message(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        if message == SOUND {
            sound::set(wparam.0);
        }
        if let Some(dark) = unsafe { dark(message, wparam, lparam) } {
            DARK.store(dark, Relaxed);
        }
        if message == LOOK {
            LOOK_NOW.store(wparam.0, Relaxed);
        }
        if message == CLICK {
            CLICKED.store(true, Relaxed);
        }
        if message == LEAVE {
            LEAVING.store(true, Relaxed);
            sound::set(0);
        }
        unsafe { DefWindowProcW(window, message, wparam, lparam) }
    }
    unsafe {
        _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        // The wallpaper gives way to everything else, the dock and games first.
        _ = windows::Win32::System::Threading::SetPriorityClass(windows::Win32::System::Threading::GetCurrentProcess(), windows::Win32::System::Threading::BELOW_NORMAL_PRIORITY_CLASS);
        let (process, glimt) = (glimt, OpenProcess(PROCESS_SYNCHRONIZE, false, glimt)?);
        let (parent, above) = place()?;
        let size = screen();
        let instance: HINSTANCE = GetModuleHandleW(None)?.into();
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(on_message), hInstance: instance, lpszClassName: w!("GlimtWallpaper"), ..Default::default() });
        let window = CreateWindowExW(WS_EX_LAYERED | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TRANSPARENT, w!("GlimtWallpaper"), w!(""), WS_POPUP, 0, 0, size.0, size.1, None, None, Some(instance), None)?;
        SetLayeredWindowAttributes(window, COLORREF(0), 0, LWA_ALPHA)?;

        let full = (size.0 as u32, size.1 as u32);
        let (painter, pixels) = match &show {
            Show::Scene(scene) => (Ok(Painter::new(*scene)?), sharpness(full, *scene)),
            Show::Film(file) => {
                let film = Film::open(file)?;
                let pixels = film.sharpness(full);
                (Err(film), pixels)
            }
        };
        let chain = chain(match &painter { Ok(painter) => &painter.device, Err(film) => &film.device }, window, pixels)?;

        SetWindowLongW(window, GWL_STYLE, WS_CHILD.0 as i32);
        SetParent(window, Some(parent))?;
        let mut corner = [POINT::default()]; // the desktop may begin on a screen to the left
        MapWindowPoints(None, Some(parent), &mut corner);
        let arrive = |away: i32| SetWindowPos(window, Some(above.unwrap_or(HWND_TOP)), corner[0].x, corner[0].y - away, size.0, size.1, SWP_NOACTIVATE | SWP_SHOWWINDOW);
        // Windows may show the first picture of a window solid, so that one is drawn where nobody sees it. After being entirely transparent it does so again, hence the 1 below.
        arrive(20_000)?;
        const THERE: u32 = 6;

        LOOK_NOW.store(look, Relaxed);
        sound::set(sound);
        if let Show::Scene(scene) = show {
            sound::start(scene);
        }
        _ = follow_screen(window);
        let mut message = MSG::default();
        let (mut frame, mut hidden, mut busy, mut battery) = (0u32, false, false, false);
        let (mut touch, mut last, mut hand) = (Touch::default(), Instant::now(), Hand::default());
        // The wallpapers before this one lie below it until it covers them.
        let below = |message: u32| {
            let mut older = Some(window);
            while let Ok(found) = FindWindowExW(Some(parent), older, w!("GlimtWallpaper"), None) {
                _ = PostMessageW(Some(found), message, WPARAM(0), LPARAM(0));
                older = Some(found);
            }
        };
        let (mut seen, mut changed) = (0.0f32, Instant::now());
        // Seconds of the scene, which go faster or slower than real ones.
        let mut clock = 0.0f32;
        let mut face = crate::behind::Face::default();
        while IsWindow(Some(window)).as_bool() && screen() == size {
            if frame.is_multiple_of(15) || hidden {
                hidden = covered() || DARK.load(Relaxed);
                battery = on_battery();
                sound::FOCUS.store(!hidden && in_focus(process), Relaxed);
            }
            if let Err(film) = &painter {
                film.play(!hidden)?;
                film.sound()?;
                if (!hidden || frame <= THERE) && film.paint(&chain.GetBuffer(0)?, pixels, frame <= THERE)? {
                    chain.Present(0, DXGI_PRESENT(0)).ok()?;
                }
            } else if let Ok(painter) = &painter && (!hidden || frame <= THERE) {
                let hour = if let Show::Scene(scene) = &show { hour(*scene, &sys::now()) } else { 12.0 };
                let passed = last.elapsed().as_secs_f32().min(0.1);
                let look = LOOK_NOW.load(Relaxed);
                if let Show::Scene(scene) = &show {
                    _ = face.keep(painter, SCENES[*scene], look / 216 % 2 == 1, &sys::now()); // a clock that fails never ends the wallpaper
                }
                touch.pace = SPEEDS[look % 3];
                busy = touch.follow(size, passed, &mut hand);
                last = Instant::now();
                clock = (clock + passed * SPEEDS[look % 3]) % 36000.0;
                let mirror = look / 54 % 2;
                let look = [LIGHTS[look / 3 % 3], (look / 9 % 6) as f32 * std::f32::consts::TAU / 6.0, mirror as f32, (look / 108 % 2) as f32];
                let touch = if mirror == 1 { touch.mirrored(size.0 as f32 / size.1 as f32) } else { touch };
                painter.paint(&chain.GetBuffer(0)?, pixels, clock, hour, (touch, passed), look)?;
                chain.Present(0, DXGI_PRESENT(0)).ok()?;
            }
            if frame == 0 {
                SetLayeredWindowAttributes(window, COLORREF(0), 1, LWA_ALPHA)?; // the new parent took it away
                below(SOUND);
            }
            if frame == THERE {
                arrive(0)?;
            }
            if frame <= THERE {
                changed = Instant::now();
            }
            let leaving = LEAVING.load(Relaxed);
            let goal = if leaving { 0.0 } else { 1.0 };
            let fading = seen != goal;
            if fading {
                let step = changed.elapsed().as_secs_f32() / FADE;
                seen = if leaving { (seen - step).max(0.0) } else { (seen + step).min(1.0) };
                SetLayeredWindowAttributes(window, COLORREF(0), ((seen * seen * (3.0 - 2.0 * seen) * 255.0) as u8).max(1), LWA_ALPHA)?;
                if leaving {
                    below(LEAVE);
                } else if seen == 1.0 {
                    below(WM_CLOSE);
                }
            } else if leaving {
                return Ok(());
            }
            changed = Instant::now();
            frame = frame.wrapping_add(1);
            let next = Instant::now() + if fading { QUICK } else if hidden { Duration::from_millis(400) } else if busy || painter.is_err() && !battery { QUICK } else if battery { FRAME * 2 } else { FRAME };
            // The desktop waits for this window's answers, so messages are handled during the pause as well.
            while let wait = next.saturating_duration_since(Instant::now()) && !wait.is_zero() {
                if MsgWaitForMultipleObjects(Some(&[glimt]), false, wait.as_millis() as u32 + 1, QS_ALLINPUT) == WAIT_OBJECT_0 {
                    return Ok(());
                }
                while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                    DispatchMessageW(&message);
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "../build.rs"]
#[allow(dead_code)]
mod build;

#[cfg(test)]
mod tests {
    use super::*;
    use windows::core::s;

    const PLAIN: [f32; 4] = [1.0, 0.0, 0.0, 0.0];

    /// A scene as it stands in the file GLIMT_HLSL, to try it without building Glimt, or else the one that was built in.
    fn compiled(scene: usize) -> [Vec<u8>; 3] {
        let Ok(file) = std::env::var("GLIMT_HLSL") else { return COMPILED[scene].map(Vec::from) };
        let source = std::fs::read_to_string(file).unwrap();
        [(s!("corners"), s!("vs_4_0")), (s!("picture"), s!("ps_4_0")), (s!("stir"), s!("ps_4_0"))].map(|(entry, target)| build::compile(&source, scene, entry, target))
    }

    fn painter(scene: usize) -> Painter {
        let code = compiled(scene);
        Painter::from_code([&code[0], &code[1], &code[2]], maps(scene)).unwrap()
    }

    /// The scenes in GLIMT_LOOK, as in 24,25, or all the live ones.
    fn wanted() -> Vec<usize> {
        std::env::var("GLIMT_LOOK").map_or_else(|_| (0..SCENES.len()).collect(), |list| list.split(',').map(|n| n.parse().unwrap()).collect())
    }

    /// The time stands behind the mountains and behind the shark: laid into the sky alone, so that what stands in front cuts it.
    /// The pictures are glimt-bakom-*.png. GLIMT_HLSL tries another file.
    #[test]
    fn the_clock_stands_behind() {
        use crate::behind::{self, SIZE as FACE};
        _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let g = Gfx::new().unwrap();
        const SIZE: (u32, u32) = (960, 540);
        // Where each scene puts the digits, as in the shader: their middle, their height and how far right of the middle of the screen.
        const PLACED: [(&str, f32, f32, f32); 5] = [("Toppar", 0.80, 0.26, 0.0), ("Dalen", 0.77, 0.26, 0.04), ("Horisont", 0.66, 0.29, 0.0), ("Höstdal", 0.845, 0.22, 0.08), ("Hajen", 0.50, 0.30, 0.0)];
        assert!(PLACED.iter().map(|p| p.0).eq(behind::FITS));
        for (name, middle, high, aside) in PLACED {
            let scene = SCENES.iter().position(|s| *s == name).unwrap();
            let painter = painter(scene);
            let shark = name == "Hajen";
            for (hour, minute, time) in [(8, 0, 60.0), (11, 11, 0.0), (20, 26, 35.0), (20, 26, 105.0)] {
                if !shark && time == 105.0 {
                    continue;
                }
                let face = behind::pixels(&g, hour, minute).unwrap();
                let still = || painter.still(SIZE, time, hour as f32 + minute as f32 / 60.0).unwrap();
                painter.show_at(7, 1, 1, &[0; 4]).unwrap();
                let without = still();
                painter.show_at(7, FACE.0, FACE.1, &face).unwrap();
                let with = still();
                let file = format!("glimt-bakom-{name}-{hour:02}{minute:02}{}.png", if shark { format!("-{time}") } else { String::new() });
                save_png(&g.images, &file, SIZE.0, SIZE.1, &with).unwrap();
                // The ink of the texture that a dot of the screen shows, the same way as `behindClock` reckons it.
                let wide = SIZE.0 as f32 / SIZE.1 as f32;
                let tall = high / 0.81;
                let small = (wide * 0.94 / (3.2 * tall)).min(1.0);
                let (across, tall) = (3.2 * tall * small, tall * small);
                let ink = |x: u32, y: u32| {
                    let p = ((x as f32 + 0.5) / SIZE.1 as f32, 1.0 - (y as f32 + 0.5) / SIZE.1 as f32);
                    let uv = ((p.0 - wide * (0.5 + aside)) / across + 0.5, (middle - p.1) / tall + 0.5);
                    if !(0.0..1.0).contains(&uv.0) || !(0.0..1.0).contains(&uv.1) {
                        return (0, 0);
                    }
                    let at = ((uv.0 * FACE.0 as f32) as usize, (uv.1 * FACE.1 as f32) as usize);
                    (face[(at.1 * FACE.0 as usize + at.0) * 4 + 3], at.0)
                };
                // The digits and the colon are the runs of columns with ink in them.
                let mut runs: Vec<(usize, usize)> = vec![];
                for x in (0..FACE.0 as usize).filter(|x| (0..FACE.1 as usize).any(|y| face[(y * FACE.0 as usize + x) * 4 + 3] > 128)) {
                    match runs.last_mut() {
                        Some(run) if x <= run.1 + 2 => run.1 = x,
                        _ => runs.push((x, x)),
                    }
                }
                let mut seen = vec![(0u32, 0u32); runs.len()];
                let changed = |x: u32, y: u32| (0..3).any(|c| with[((y * SIZE.0 + x) * 4 + c) as usize].abs_diff(without[((y * SIZE.0 + x) * 4 + c) as usize]) > 10);
                // Höstdal's lake shows the sky once more, below the shore.
                let lowest = if name == "Höstdal" { (SIZE.1 as f32 * (1.0 - 0.37)) as u32 } else { SIZE.1 };
                for y in 0..lowest {
                    for x in 0..SIZE.0 {
                        let (alpha, column) = ink(x, y);
                        if alpha > 220 && let Some(run) = runs.iter().position(|r| (r.0..=r.1).contains(&column)) {
                            seen[run].0 += changed(x, y) as u32;
                            seen[run].1 += 1;
                        }
                        if changed(x, y) {
                            let near = (-2..=2).any(|d: i32| (-2..=2).any(|e: i32| ink(x.saturating_add_signed(d), y.saturating_add_signed(e)).0 > 0));
                            assert!(near, "{file}: something else than the digits changed at {x},{y}");
                        }
                    }
                }
                let parts: Vec<u32> = seen.iter().map(|s| s.0 * 100 / s.1.max(1)).collect();
                println!("{file}: seen of each sign, in percent: {parts:?}");
                if !shark {
                    assert!(seen.len() == 5 && [0, 1, 3, 4].iter().all(|&i| parts[i] >= 60), "{file}: too much of a digit is hidden: {parts:?}");
                }
            }
        }
    }

    #[test]
    fn it_hears_whether_the_screen_is_dark() {
        use std::sync::atomic::AtomicI32;
        static HEARD: AtomicI32 = AtomicI32::new(-1);
        unsafe extern "system" fn on_message(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
            if let Some(dark) = unsafe { dark(message, wparam, lparam) } {
                HEARD.store(dark as i32, Relaxed);
            }
            unsafe { DefWindowProcW(window, message, wparam, lparam) }
        }
        unsafe {
            let instance: HINSTANCE = GetModuleHandleW(None).unwrap().into();
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(on_message), hInstance: instance, lpszClassName: w!("GlimtDarkTest"), ..Default::default() });
            let window = CreateWindowExW(WS_EX_NOACTIVATE, w!("GlimtDarkTest"), w!(""), WS_POPUP, 0, 0, 1, 1, None, None, Some(instance), None).unwrap();
            follow_screen(window).unwrap();
            let (began, mut message) = (Instant::now(), MSG::default());
            while HEARD.load(Relaxed) < 0 && began.elapsed() < Duration::from_secs(5) {
                while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                    DispatchMessageW(&message);
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            assert!(HEARD.load(Relaxed) >= 0, "Windows answers at once");
            for (state, wanted) in [(0, Some(true)), (1, Some(false)), (2, Some(false))] {
                let setting = POWERBROADCAST_SETTING { PowerSetting: GUID_CONSOLE_DISPLAY_STATE, DataLength: 4, Data: [state] };
                let about = LPARAM(&setting as *const _ as isize);
                assert_eq!(dark(WM_POWERBROADCAST, WPARAM(PBT_POWERSETTINGCHANGE as usize), about), wanted, "on or only dimmed is not dark");
                assert_eq!((dark(WM_POWERBROADCAST, WPARAM(4), about), dark(WM_CLOSE, WPARAM(PBT_POWERSETTINGCHANGE as usize), about)), (None, None));
            }
            _ = DestroyWindow(window);
        }
    }

    /// GLIMT_LOOK=24,25 draws those scenes, as large as in GLIMT_SIZE, and the sheet with the stills if it is empty.
    #[test]
    #[ignore = "only for looking at"]
    fn look() {
        _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let images = Gfx::new().unwrap().images.clone();
        let wanted = std::env::var("GLIMT_LOOK").unwrap_or_default();
        let size = std::env::var("GLIMT_SIZE").ok().and_then(|s| s.split_once('x').map(|(w, h)| (w.parse().unwrap(), h.parse().unwrap()))).unwrap_or((1600, 900));
        for scene in wanted.split(',').filter_map(|n| n.parse::<usize>().ok()) {
            let painter = painter(scene);
            for number in 0..scene.checked_sub(SCENES.len()).map_or(1, |family| STILLS[family]) {
                let pixels = painter.still(size, if scene < SCENES.len() { 60.0 } else { number as f32 }, 18.0).unwrap();
                save_png(&images, &format!("glimt-look-{scene}-{number}.png"), size.0, size.1, &pixels).unwrap();
            }
        }
        if wanted.is_empty() {
            let (all, (wide, high)) = (stills(), (480, 270));
            let (across, down) = (SHEET as u32 * wide, all.len().div_ceil(SHEET) as u32 * high);
            let mut sheet = vec![0; (across * down * 4) as usize];
            for (i, (family, number)) in all.into_iter().enumerate() {
                let pixels = Painter::new(SCENES.len() + family).unwrap().still((wide, high), number as f32, 12.0).unwrap();
                let left = (i % SHEET) * wide as usize * 4;
                for (y, row) in pixels.chunks(wide as usize * 4).enumerate() {
                    let at = ((i / SHEET) * high as usize + y) * across as usize * 4 + left;
                    sheet[at..at + row.len()].copy_from_slice(row);
                }
            }
            save_png(&images, "glimt-look-sheet.png", across, down, &sheet).unwrap();
        }
    }

    /// A hand in a test: the mouse as `follow` would have heard it, thirty pictures a second.
    #[derive(Default)]
    struct Finger {
        touch: Touch,
        waiting: f32,
    }

    impl Finger {
        /// At rest, far from everything.
        fn new(at: [f32; 2]) -> Self {
            let mut finger = Finger::default();
            finger.go(at, false, false);
            finger
        }

        fn go(&mut self, goal: [f32; 2], press: bool, down: bool) -> Touch {
            self.touch.step(goal, press, down, 1.0 / 30.0, &mut self.waiting);
            self.touch
        }
    }

    #[test]
    fn held_only_after_a_press_on_the_desktop() {
        let at = [0.5, 0.5];
        let mut finger = Finger::new(at);
        // A press on an icon or a window says nothing to the wallpaper, however long the button is down.
        assert!(finger.go(at, false, true).held == 0.0 && finger.go(at, false, true).mass == 0.0);
        finger.go(at, false, false);
        assert!(finger.touch.freed == NEVER);
        // Windows may see the button a little after Glimt has told about it.
        assert!(finger.go(at, true, false).held == 0.0);
        assert!(finger.go(at, false, true).held == 1.0 && finger.go(at, false, true).held == 1.0);
        let let_go = finger.go(at, false, false);
        assert!(let_go.held == 0.0 && let_go.freed == 0.0 && let_go.freed_at == let_go.pointer);
        assert!((finger.go(at, false, false).freed - 1.0 / 30.0).abs() < 1e-5);
        // Down again without a new word: nothing.
        assert!(finger.go(at, false, true).held == 0.0);
        // A tap that is over before anybody could see the button down is let go all the same.
        finger.go(at, false, false);
        finger.go(at, true, false);
        let ages: Vec<f32> = (0..12).map(|_| finger.go(at, false, false).freed).collect();
        assert!(ages.contains(&0.0), "{ages:?}");
    }

    #[test]
    fn marks_are_newest_first_and_grow_old() {
        let mut finger = Finger::new([0.2, 0.2]);
        assert!(finger.touch.marks.iter().all(|m| m[2] == NEVER));
        finger.go([0.2, 0.2], true, true);
        assert_eq!(finger.touch.marks[0], [0.2, 0.2, 0.0, 1.0]);
        // Less than a step leaves nothing, a long way leaves a point for every step.
        finger.go([0.23, 0.2], false, true);
        assert!(finger.touch.marks[PRESSES][2] == NEVER && finger.touch.marks[0][3] == 1.0);
        finger.go([0.31, 0.2], false, true);
        let m = finger.touch.marks;
        assert!((m[PRESSES][0] - 0.305).abs() < 1e-4 && (m[PRESSES + 1][0] - 0.270).abs() < 1e-4 && (m[PRESSES + 2][0] - 0.235).abs() < 1e-4, "{m:?}");
        assert!(m[PRESSES][3] == 0.0 && m[PRESSES + 3][2] == NEVER && m[0][3] == 2.0 && m[0][2] > m[PRESSES][2]);
        // Held still for two seconds: the last point is as old as the release, however long ago the hand moved.
        (0..60).for_each(|_| _ = finger.go([0.31, 0.2], false, true));
        assert!(finger.touch.marks[PRESSES][2] > 1.9);
        finger.go([0.31, 0.2], false, false);
        assert!(finger.touch.marks[PRESSES] == [finger.touch.freed_at[0], finger.touch.freed_at[1], 0.0, 3.0]);
        finger.go([0.6, 0.7], true, true);
        let m = finger.touch.marks;
        assert!(m[0] == [0.6, 0.7, 0.0, 1.0] && m[1][0] == 0.2 && m[1][2] > 2.09 && m[2][2] == NEVER);
        assert!(m[PRESSES][2] == finger.touch.freed && m[PRESSES + 1][2] > 1.9);
        // A very long drag pushes out old points and no presses.
        for i in 0..100 {
            finger.go([0.6 + i as f32 * 0.05, 0.7], false, true);
        }
        let m = finger.touch.marks;
        assert!(m[1][0] == 0.2 && m[MARKS - 1][2] < 4.0 && m[PRESSES..].windows(2).all(|w| w[0][2] <= w[1][2]));
        (0..4000).for_each(|_| _ = finger.go([0.6, 0.7], false, false));
        assert!(finger.touch.marks.iter().all(|m| m[2] == NEVER) && finger.touch.freed == NEVER);
        let turned = finger.touch.mirrored(2.0);
        assert!(turned.marks[0][0] == 2.0 - finger.touch.marks[0][0] && turned.marks[0][1] == 0.7 && turned.freed_at[0] == 2.0 - finger.touch.freed_at[0]);
    }

    fn differing(a: &[u8], b: &[u8], by: u8) -> usize {
        a.chunks(4).zip(b.chunks(4)).filter(|(a, b)| (0..3).any(|i| a[i].abs_diff(b[i]) > by)).count()
    }

    /// Drops that have been burst are gone at once and back before long, and a picture that nobody has pressed on is as it always was.
    #[test]
    fn drops_burst_and_grow_back() {
        _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let (painter, size) = (Painter::new(24).unwrap(), (960, 540));
        let draw = |touch: Touch| painter.touched(size, 60.0, 18.0, touch).unwrap();
        let still = painter.still(size, 60.0, 18.0).unwrap();
        let alive = Finger::new([-9.0, -9.0]).touch;
        assert!(draw(alive) == still, "untouched");
        // Points of a drag all over the middle.
        let dried = |age: f32| {
            let mut touch = alive;
            for (k, mark) in touch.marks[PRESSES..].iter_mut().enumerate() {
                *mark = [0.7 + (k % 8) as f32 * 0.035, 0.4 + (k / 8) as f32 * 0.035, age, 0.0];
            }
            draw(touch)
        };
        let gone = differing(&dried(1.0), &still, 12);
        assert!(gone > 200, "{gone} pixels of drops");
        assert!(differing(&dried(19.0), &still, 12) > gone / 2, "still dry");
        for age in [43.0, 45.0] {
            assert!(differing(&dried(age), &still, 2) == 0, "back after {age} s");
        }
    }

    /// Draws the scenes in GLIMT_LOOK while a hand does what GLIMT_HAND says, and writes glimt-touch-<scene>.png with the pictures it took, two in a row.
    /// Words: `0.8,0.5` go there (in a third of a second while the button is down), `p` press, `r` let go, `1.5` wait so many seconds, `s` take a picture.
    /// The screen is 1.78 wide and 1 high, counted upwards. A picture shows GLIMT_ZOOM of its height around GLIMT_AT, at GLIMT_HOUR.
    #[test]
    #[ignore = "only for looking at"]
    fn touched_look() {
        _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let set = |name: &str, or: &str| std::env::var(name).unwrap_or(or.into());
        let place = |text: &str| text.split_once(',').map(|(x, y)| [x, y].map(|n| n.parse::<f32>().unwrap()));
        let hand = set("GLIMT_HAND", "0.65,0.83 s p 0.1 r s 0.2 s 0.3 s 0.7 s 3 s 0.98,0.62 p 1.05,0.46 s 0.8 s r 0.1 s 0.3 s 1 s 5 s");
        let (zoom, around, hour) = (set("GLIMT_ZOOM", "1").parse::<f32>().unwrap(), place(&set("GLIMT_AT", "0.889,0.5")).unwrap(), set("GLIMT_HOUR", "18").parse::<f32>().unwrap());
        let (size, images) = (((960.0 / zoom) as u32, (540.0 / zoom) as u32), Gfx::new().unwrap().images.clone());
        for scene in wanted() {
            let painter = painter(scene);
            let canvas = canvas(&painter.device, size).unwrap();
            let (mut finger, mut goal, mut down, mut time) = (Finger::new([-9.0, -9.0]), [-9.0, -9.0], false, 60.0);
            let mut shots: Vec<Vec<u8>> = vec![];
            for word in hand.split_whitespace() {
                if word == "s" {
                    let pixels = read_back(&painter.device, &painter.context, &canvas, size).unwrap();
                    let left = ((around[0] * size.1 as f32 - 480.0).max(0.0) as usize).min(size.0 as usize - 960);
                    let top = (((1.0 - around[1]) * size.1 as f32 - 270.0).max(0.0) as usize).min(size.1 as usize - 540);
                    shots.push((top..top + 540).flat_map(|y| &pixels[(y * size.0 as usize + left) * 4..][..960 * 4]).copied().collect());
                    println!("{scene} picture {}: {:.2} s after the press, {:.2} s after it was let go", shots.len(), finger.touch.since, finger.touch.freed);
                    continue;
                }
                let (from, press) = (goal, word == "p");
                down = press || down && word != "r";
                let (frames, to) = match place(word) {
                    Some(to) => (if down { 10 } else { 1 }, to),
                    None => (word.parse::<f32>().map_or(1, |wait| (wait * 30.0).round() as usize), goal),
                };
                for i in 1..=frames {
                    let part = i as f32 / frames as f32;
                    goal = [from[0] + (to[0] - from[0]) * part, from[1] + (to[1] - from[1]) * part];
                    time += 1.0 / 30.0;
                    painter.paint(&canvas, size, time, hour, (finger.go(goal, press, down), 1.0 / 30.0), PLAIN).unwrap();
                }
            }
            let rows = shots.len().div_ceil(2);
            let mut sheet = vec![0u8; 1920 * 4 * 540 * rows];
            for (i, shot) in shots.iter().enumerate() {
                for (y, row) in shot.chunks(960 * 4).enumerate().skip(3) {
                    sheet[((i / 2 * 540 + y) * 1920 + i % 2 * 960) * 4..][..row.len()].copy_from_slice(row);
                }
            }
            save_png(&images, &format!("glimt-touch-{scene}.png"), 1920, 540 * rows as u32, &sheet).unwrap();
        }
    }

    /// What a scene does with a hand, in thousandths of the picture that change: after a press in each of `places` (across, down), at the end of a drag and when it
    /// has just been let go. And how many dots are not as if nothing had happened after a minute and a half.
    fn answers(scene: usize, code: &[Vec<u8>; 3], places: (usize, usize)) -> (Vec<f32>, [f32; 2], usize) {
        const SMALL: (u32, u32) = (480, 270);
        let hand = |to: &[([f32; 2], bool, bool)], looks: &[usize]| {
            // One is touched, the other only pointed at.
            let two = [true, false].map(|touches| {
                let painter = Painter::from_code([&code[0], &code[1], &code[2]], maps(scene)).unwrap();
                let canvas = canvas(&painter.device, SMALL).unwrap();
                (touches, painter, canvas, Finger::new(to[0].0))
            });
            let mut shots = two.map(|(touches, painter, canvas, mut finger)| {
                let mut shots = vec![];
                for (i, (goal, press, down)) in to.iter().enumerate() {
                    let touch = finger.go(*goal, *press && touches, *down && touches);
                    painter.paint(&canvas, SMALL, 60.0 + i as f32 / 30.0, 18.0, (touch, 1.0 / 30.0), PLAIN).unwrap();
                    if looks.contains(&i) {
                        shots.push(read_back(&painter.device, &painter.context, &canvas, SMALL).unwrap());
                    }
                }
                shots
            });
            let plain = std::mem::take(&mut shots[1]);
            shots[0].iter().zip(plain).map(|(a, b)| (differing(a, &b, 10), differing(a, &b, 0))).collect::<Vec<_>>()
        };
        let part = |dots: usize| dots as f32 * 1000.0 / (SMALL.0 * SMALL.1) as f32;
        let presses = (0..places.0 * places.1).map(|n| {
            let at = [(n % places.0) as f32 + 0.5, places.1 as f32 - (n / places.0) as f32 - 0.5];
            let at = [at[0] * 16.0 / 9.0 / places.0 as f32, at[1] / places.1 as f32];
            let path: Vec<_> = (0..90).map(|i| (at, i == 0, i < 3)).collect();
            part(hand(&path, &[4, 9, 18, 40, 89]).iter().map(|d| d.0).max().unwrap())
        }).collect();
        let drag: Vec<_> = (0..90 * 30).map(|i| ([0.45 + 0.8 * (i as f32 / 25.0).min(1.0), 0.6 - 0.25 * (i as f32 / 25.0).min(1.0)], i == 0, i < 30)).collect();
        let after = hand(&drag, &[29, 38, 90 * 30 - 1]);
        (presses, [part(after[0].0), part(after[1].0)], after[2].1)
    }

    /// The numbers for the scenes in GLIMT_LOOK: how many dots differ from the scene that was built in before anybody has touched it, and see `answers`.
    #[test]
    #[ignore = "only for looking at"]
    fn touched_numbers() {
        _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        for scene in wanted() {
            let code = compiled(scene);
            let (new, old) = (Painter::from_code([&code[0], &code[1], &code[2]], maps(scene)).unwrap(), Painter::new(scene).unwrap());
            let unlike = [(60.0, 18.0), (207.0, 12.0), (3000.0, 23.0)].map(|(time, hour)| differing(&new.still((480, 270), time, hour).unwrap(), &old.still((480, 270), time, hour).unwrap(), 0));
            let (presses, drag, left) = answers(scene, &code, (8, 4));
            println!("{scene} {}: untouched {unlike:?} dots differ. Held {:.0}, let go {:.0} thousandths. After 90 s {left} dots differ. Presses, top row first:", SCENES[scene], drag[0], drag[1]);
            presses.chunks(8).for_each(|row| println!("   {}", row.iter().map(|part| format!("{part:>5.0}")).collect::<String>()));
        }
    }

    /// How long the graphics card needs for a picture of the scenes in GLIMT_LOOK on a large screen, and beside it for those that were built in.
    #[test]
    #[ignore = "only for looking at"]
    fn how_heavy() {
        _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        for scene in wanted() {
            let costs = |painter: &Painter| {
                let size = sharpness((2560, 1440), scene);
                let about = D3D11_TEXTURE2D_DESC { Width: size.0, Height: size.1, MipLevels: 1, ArraySize: 1, Format: DXGI_FORMAT_B8G8R8A8_UNORM, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 }, Usage: D3D11_USAGE_DEFAULT, BindFlags: D3D11_BIND_RENDER_TARGET.0 as u32, ..Default::default() };
                let small = D3D11_TEXTURE2D_DESC { Width: 1, Height: 1, Usage: D3D11_USAGE_STAGING, BindFlags: 0, CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32, ..about };
                let (mut onto, mut dot) = (None, None);
                unsafe {
                    painter.device.CreateTexture2D(&about, None, Some(&mut onto)).unwrap();
                    painter.device.CreateTexture2D(&small, None, Some(&mut dot)).unwrap();
                }
                let (onto, dot): (ID3D11Texture2D, ID3D11Texture2D) = (onto.unwrap(), dot.unwrap());
                // One dot is fetched at the end, so that every picture has to be ready.
                let draw = |touch: Touch, many: usize| unsafe {
                    (0..many).for_each(|i| painter.paint(&onto, size, 60.0 + i as f32, 18.0, (touch, 0.03), PLAIN).unwrap());
                    painter.context.CopySubresourceRegion(&dot, 0, 0, 0, 0, &onto, 0, Some(&D3D11_BOX { right: 1, bottom: 1, back: 1, ..Default::default() }));
                    let mut map = D3D11_MAPPED_SUBRESOURCE::default();
                    painter.context.Map(&dot, 0, D3D11_MAP_READ, 0, Some(&mut map)).unwrap();
                    painter.context.Unmap(&dot, 0);
                };
                let time = |touch: Touch| {
                    draw(touch, 5);
                    let began = Instant::now();
                    draw(touch, 40);
                    began.elapsed().as_secs_f32() * 25.0
                };
                let idle = time(Touch { alive: 1.0, ..Default::default() });
                // Pulled about, with every mark in use; just let go; and ten seconds later.
                let mut finger = Finger::new([0.3, 0.3]);
                finger.go([0.3, 0.3], true, true);
                (0..120).for_each(|i| _ = finger.go([0.3 + i as f32 * 0.02, 0.3 + 0.4 * (i % 2) as f32 * 0.1], false, true));
                finger.go([0.9, 0.55], true, true);
                (0..9).for_each(|_| _ = finger.go([0.95, 0.4], false, true));
                let held = time(finger.touch);
                (0..6).for_each(|_| _ = finger.go([0.95, 0.4], false, false));
                let let_go = time(finger.touch);
                (0..300).for_each(|_| _ = finger.go([0.95, 0.4], false, false));
                format!("{idle:>6.2} idle {held:>6.2} held {let_go:>6.2} let go {:>6.2} later", time(finger.touch))
            };
            println!("{scene:>2} {:<18} {} ms, built in {}", SCENES[scene], costs(&painter(scene)), costs(&Painter::new(scene).unwrap()));
        }
    }

    /// Darker is darker, and a turn of the colours changes them but not the light much.
    #[test]
    fn the_user_turns_the_colours_and_the_light() {
        _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let (painter, size) = (Painter::new(0).unwrap(), (320, 180));
        let draw = |light: f32, turn: usize| painter.pulled(size, 60.0, 18.0, &[Touch::default()], [light, turn as f32 * std::f32::consts::TAU / 6.0, 0.0, 0.0]).unwrap();
        let sum = |pixels: &[u8]| pixels.chunks(4).map(|p| p[0] as u64 + p[1] as u64 + p[2] as u64).sum::<u64>();
        let (plain, dark, turned) = (draw(1.0, 0), draw(LIGHTS[0], 0), draw(1.0, 2));
        // A mirrored picture is the plain one turned around, also where it is touched.
        let touch = Touch { pointer: [0.4, 0.5], spot: [0.4, 0.5], since: 0.3, alive: 1.0, ..Default::default() };
        let row = size.0 as usize * 4;
        let flip = |pixels: Vec<u8>| pixels.chunks(row).flat_map(|r| r.chunks(4).rev().flatten().copied().collect::<Vec<_>>()).collect::<Vec<u8>>();
        let touched = painter.pulled(size, 60.0, 18.0, &[touch], [1.0, 0.0, 0.0, 0.0]).unwrap();
        let mirror = |touch: Touch| painter.pulled(size, 60.0, 18.0, &[touch], [1.0, 0.0, 1.0, 0.0]).unwrap();
        let off = touched.iter().zip(&flip(mirror(touch))).filter(|(a, b)| a.abs_diff(**b) > 3).count();
        // And the ripple is where the mouse is on the screen, not where it would be in the turned picture.
        let wide = size.0 as f32 / size.1 as f32;
        let (still, rippled) = (mirror(Touch { alive: 1.0, ..Default::default() }.mirrored(wide)), mirror(touch.mirrored(wide)));
        let columns: Vec<usize> = still.iter().zip(&rippled).enumerate().filter(|(_, (a, b))| a.abs_diff(**b) > 3).map(|(i, _)| i % row / 4).collect();
        let middle = columns.iter().sum::<usize>() / columns.len().max(1);
        assert!(!columns.is_empty() && middle.abs_diff(72) < 25, "the ripple is around column {middle}");
        assert!(touched != plain && off < touched.len() / 1000, "{off} pixels differ");
        // In letters most of it is dark between the signs, and the signs carry the light.
        let letters = painter.pulled(size, 60.0, 18.0, &[Touch::default()], [1.0, 0.0, 0.0, 1.0]).unwrap();
        let blackish = |pixels: &[u8]| pixels.chunks(4).filter(|p| p[0] as u32 + p[1] as u32 + p[2] as u32 <= 30).count();
        assert!(blackish(&letters) > blackish(&plain) + letters.len() / 4 / 3, "{} {}", blackish(&letters), blackish(&plain));
        save_png(&Gfx::new().unwrap().images, "glimt-bakgrund-ascii.png", size.0, size.1, &letters).unwrap();
        assert!(sum(&dark) < sum(&plain) * 8 / 10, "darker");
        assert!(plain != turned && sum(&turned).abs_diff(sum(&plain)) < sum(&plain) / 4, "other colours, about as light");
        let mut both = plain.clone();
        both.extend(turned);
        save_png(&Gfx::new().unwrap().images, "glimt-bakgrund-vriden.png", size.0, size.1 * 2, &both).unwrap();
    }

    /// In a thread where nothing has been prepared, as in a process of its own.
    #[test]
    fn a_still_is_written() {
        let file = std::env::temp_dir().join(format!("glimt-still-{}.png", std::process::id()));
        std::thread::spawn({
            let file = file.to_string_lossy().into_owned();
            move || save_still(4, 2, &file).unwrap()
        }).join().unwrap();
        assert!(std::fs::metadata(&file).unwrap().len() > 100_000);
        _ = std::fs::remove_file(file);
    }

    /// What the maps add to the start of a scene: the milliseconds a painter takes without them and with them.
    #[test]
    #[ignore = "only for timing"]
    fn how_long_a_painter_takes() {
        _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        for scene in wanted() {
            let taken = |maps: &[(u32, &[u8])]| {
                let began = Instant::now();
                (0..5).for_each(|_| _ = Painter::from_code(COMPILED[scene], maps).unwrap());
                began.elapsed().as_secs_f32() * 200.0
            };
            taken(&[]); // the first device of a process is slow to make
            println!("{scene}: {:.0} ms without maps, {:.0} ms with them", taken(&[]), taken(maps(scene)));
        }
    }

    /// What must be true of the maps, also when the files are changed: they lie the right way, and the near one of the lights lies on the whole one.
    #[test]
    fn the_maps_lie_right() {
        _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let images = Gfx::new().unwrap().images.clone();
        let planets = SCENES.len() + FAMILIES.iter().position(|name| *name == "Planetens kant").unwrap();
        let read = |slot: u32| decoded(&images, maps(planets).iter().find(|map| map.0 == slot).unwrap().1).unwrap();
        let (day, night, near) = (read(1), read(2), read(4));
        // The mean colour of the half degree around a place, in a map that covers these degrees from west to east and north to south.
        let around = |map: &(u32, u32, bool, Vec<u8>), (west, east, north, south): (f32, f32, f32, f32), lon: f32, lat: f32| {
            let (width, height, grey, pixels) = map;
            let (bytes, x, y) = (if *grey { 1 } else { 4 }, (lon - west) / (east - west) * *width as f32, (north - lat) / (north - south) * *height as f32);
            let reach = (0.25 * *width as f32 / (east - west)).max(1.0);
            let mut sum = [0.0; 3];
            let mut many = 0.0;
            for row in (y - reach) as usize..=(y + reach) as usize {
                for col in (x - reach) as usize..=(x + reach) as usize {
                    (0..3).for_each(|i| sum[i] += pixels[(row * *width as usize + col) * bytes + i % bytes] as f32);
                    many += 1.0;
                }
            }
            sum.map(|s| s / many)
        };
        const WHOLE: (f32, f32, f32, f32) = (-180.0, 180.0, 90.0, -90.0);
        const NEAR: (f32, f32, f32, f32) = (-12.0, 58.0, 72.0, 14.0);
        let light = |lon, lat| around(&night, WHOLE, lon, lat)[0];
        let dark = [(-150.0, 0.0), (10.0, 23.0), (-35.0, 30.0)].map(|(lon, lat)| light(lon, lat)).into_iter().fold(0.0, f32::max);
        for (town, lon, lat) in [("Cairo", 31.25, 30.05), ("London", -0.12, 51.5), ("Tokyo", 139.7, 35.7), ("New York", -74.0, 40.7)] {
            assert!(light(lon, lat) > dark + 60.0, "{town} {} is much brighter than the dark places {dark}", light(lon, lat));
        }
        let (sand, sea) = (around(&day, WHOLE, 10.0, 23.0), around(&day, WHOLE, -150.0, 0.0));
        assert!(sand[0] > sand[2] && sea[2] > sea[0], "the Sahara is {sand:?} and the Pacific {sea:?}");
        // Coasts of Africa and the Mediterranean, which a mirrored or a moved map does not have there.
        for (lon, lat, land) in [(-20.0, 23.0, false), (-13.0, 23.0, true), (18.0, 34.0, false), (18.0, 28.0, true)] {
            let there = around(&day, WHOLE, lon, lat);
            assert_eq!(there[0] > there[2], land, "{lon} {lat} is {there:?}");
        }
        // Mars: the high ground of Tharsis is much brighter than the dark land in the south of the other side.
        let mars = read(5);
        let (high, low) = (around(&mars, WHOLE, -90.0, 30.0)[0], around(&mars, WHOLE, 90.0, -20.0)[0]);
        assert!(high > low + 60.0, "Tharsis is {high} and the dark land {low}");
        // The moon, in sixteenths of its picture from the lower left: highland below and right of the middle, a sea above and left of it.
        let toppar = SCENES.iter().position(|name| *name == "Toppar").unwrap();
        let moon = decoded(&images, maps(toppar)[0].1).unwrap();
        let (bright, sea) = (around(&moon, (0.0, 16.0, 16.0, 0.0), 11.0, 6.0)[0], around(&moon, (0.0, 16.0, 16.0, 0.0), 7.0, 9.0)[0]);
        assert!(bright > sea + 40.0, "the highland is {bright} and the sea {sea}");
        let near_ = |lon, lat| around(&near, NEAR, lon, lat)[0];
        for (town, lon, lat) in [("Cairo", 31.25, 30.05), ("London", -0.12, 51.5), ("Moscow", 37.6, 55.75)] {
            let (close, whole) = (near_(lon, lat), light(lon, lat));
            assert!(close > near_(20.0, 24.0) + 60.0 && (close - whole).abs() < 70.0, "{town} is {close} in the near map and {whole} in the whole one");
        }
    }

    #[test]
    fn the_seasons_follow_the_calendar() {
        let on = |month, day| season(&SYSTEMTIME { wMonth: month, wDay: day, wHour: 3, ..Default::default() }, false);
        for (month, time) in [(1, 0.0), (4, 6.0), (7, 12.0), (10, 18.0)] {
            let day = SYSTEMTIME { wMonth: month, wDay: 15, ..Default::default() };
            assert_eq!((on(month, 15), season(&day, true)), (time, (time + 12.0) % 24.0), "summer in January south of the equator");
            assert!([on(month, 15), season(&day, true)].contains(&hour(SCENES.len() - 1, &day)));
        }
        assert!([w!("AU"), w!("NZ"), w!("ZA"), w!("AR"), w!("BR")].into_iter().all(south) && ![w!("SE"), w!("US"), w!("IN"), w!("001"), w!("")].into_iter().any(south));
        assert!((22.0..24.0).contains(&on(12, 24)) && on(1, 1) > 23.0 && on(1, 31) < 1.5);
        assert_eq!(hour(0, &SYSTEMTIME { wMonth: 7, wDay: 15, wHour: 3, wMinute: 30, ..Default::default() }), 3.5);
    }

    /// Wide and tall screens, every time of the day, and a computer that has been on for weeks.
    #[test]
    fn every_picture_works_everywhere() {
        _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let mut wrong = vec![];
        for scene in 0..SCENES.len() + STILLS.len() {
            let painter = Painter::new(scene).unwrap();
            let moments: Vec<(f32, f32)> = match scene.checked_sub(SCENES.len()) {
                Some(family) => (0..STILLS[family]).map(|number| (number as f32, 12.0)).collect(),
                None => vec![(0.0, 0.0), (60.0, 12.0), (3_000.0, 23.9), (2_000_000.0, 7.0)],
            };
            for size in [(320, 180), (640, 180), (180, 320), (240, 180)] {
                for &(time, hour) in &moments {
                    let pixels = painter.still(size, time, hour).unwrap();
                    let light: Vec<f32> = pixels.chunks(4).map(|p| (p[0] as f32 + p[1] as f32 + p[2] as f32) / 3.0).collect();
                    let mean = light.iter().sum::<f32>() / light.len() as f32;
                    let spread = (light.iter().map(|l| (l - mean).powi(2)).sum::<f32>() / light.len() as f32).sqrt();
                    if mean < 2.0 || mean > 250.0 || spread < 3.0 {
                        wrong.push(format!("{scene} {size:?} at {time} {hour}: {mean:.1} {spread:.1}"));
                    }
                }
            }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    /// Nothing times infinity, or a power of less than nothing, is no number, and it is painted black. For a third of the time the whole sky above the rainy road was such a hole.
    /// GLIMT_MOMENTS looks at more pictures of each scene.
    #[test]
    fn no_picture_has_holes() {
        _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        const SHAPES: [(u32, u32); 3] = [(480, 270), (270, 480), (960, 270)];
        let many = std::env::var("GLIMT_MOMENTS").map_or(40, |n| n.parse().unwrap());
        let mut wrong = vec![];
        // The other shapes take their time, and are only looked at when many moments are asked for.
        for (scene, small) in (0..SCENES.len() + STILLS.len()).flat_map(|scene| SHAPES[..if many > 40 { 3 } else { 1 }].iter().map(move |small| (scene, *small))) {
            let painter = painter(scene);
            let canvas = canvas(&painter.device, small).unwrap();
            let mut found = vec![];
            let mut look = |what: &str, time: f32, hour: f32, touch: Touch| {
                painter.paint(&canvas, small, time, hour, (touch, 1.0 / 30.0), [-1.0, 0.0, 0.0, 0.0]).unwrap();
                match read_back(&painter.device, &painter.context, &canvas, small).unwrap().chunks(4).filter(|p| p[0] > 0).count() {
                    0 => {}
                    dots => found.push((dots, format!("{what} at {time:.2} s, {hour:.1} h: {dots} dots"))),
                }
            };
            if let Some(family) = scene.checked_sub(SCENES.len()) {
                (0..STILLS[family]).for_each(|number| look("still", number as f32, 12.0, Touch::default()));
            } else {
                // Moments of the first minutes, every hour, and a computer that has been on for long.
                (0..many).for_each(|i| look("left alone", i as f32 * 7.13 + (i % 4 / 3) as f32 * 30_000.0, i as f32 * 5.3 % 24.0, Touch::default()));
                // Pressed here and there, and pulled across.
                let mut finger = Finger::new([0.2, 0.3]);
                for i in 0..many * 5 {
                    let (turn, at) = (i / 25, i % 25);
                    let from = [0.1 + turn as f32 * 0.37 % (small.0 as f32 / small.1 as f32 - 0.17), 0.1 + turn as f32 * 0.29 % 0.8];
                    let far = if turn % 2 == 0 { 0.0 } else { at.min(12) as f32 * 0.05 };
                    finger.go([from[0] + far, from[1] + far * 0.4], at == 0, at < 13);
                    if i % 5 == 1 {
                        look("touched", 60.0 + i as f32 / 30.0, (18 + turn * 5) as f32 % 24.0, finger.touch);
                    }
                }
            }
            if let Some(worst) = found.iter().max_by_key(|f| f.0) {
                wrong.push(format!("{scene} {} {small:?}: {} pictures, the worst {}", SCENES.get(scene).unwrap_or(&"stills"), found.len(), worst.1));
            }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    /// Wherever somebody presses, something happens in the picture within three seconds, and after a while nothing of it is left. The same when the hand is pulled across.
    #[test]
    fn every_scene_answers_the_hand() {
        _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        const SMALL: (u32, u32) = (480, 270);
        let mut wrong = vec![];
        for (scene, name) in SCENES.iter().enumerate() {
            let painter = match Painter::new(scene) {
                Err(error) if error.code() == DXGI_ERROR_UNSUPPORTED => return, // a computer without a graphics card
                painter => painter.unwrap(),
            };
            let canvas = canvas(&painter.device, SMALL).unwrap();
            let paint = |touch: Touch, passed: f32| painter.paint(&canvas, SMALL, 60.0, 18.0, (touch, passed), PLAIN).unwrap();
            let look = || read_back(&painter.device, &painter.context, &canvas, SMALL).unwrap();
            // The same place without anything done there, and the trail of the pointer at rest.
            let untouched = |touch: Touch| {
                paint(Touch { held: 0.0, mass: 0.0, since: NEVER, freed: NEVER, marks: Touch::default().marks, ..touch }, CALM);
                look()
            };
            // How many dots change at most, and how many still are another after a minute and a half.
            let answer = |path: Vec<([f32; 2], bool)>| {
                let mut finger = Finger::new(path[0].0);
                let mut seen = vec![];
                untouched(finger.touch);
                for (i, (at, down)) in path.iter().enumerate() {
                    paint(finger.go(*at, i == 0, *down), 1.0 / 30.0);
                    if [4, 9, 18, 40, 89].contains(&i) {
                        seen.push((look(), finger.touch));
                    }
                }
                let most = seen.iter().map(|(picture, touch)| differing(picture, &untouched(*touch), 10)).max().unwrap();
                let there = path[path.len() - 1].0;
                (0..90 * 30).for_each(|_| _ = finger.go(there, false, false));
                paint(finger.touch, CALM);
                (most, differing(&look(), &untouched(finger.touch), 2))
            };
            let places = [[0.25, 0.3], [0.85, 0.3], [1.5, 0.3], [0.3, 0.75], [0.9, 0.7], [1.5, 0.75]];
            let pressed = places.map(|at| answer((0..90).map(|i| (at, i < 3)).collect()));
            let pulled = answer((0..41).map(|i| ([0.45 + 0.028 * i.min(30) as f32, 0.6 - 0.008 * i.min(30) as f32], i < 30)).collect());
            println!("{scene:>2} {name:<18} pulled {pulled:?}, pressed {pressed:?}");
            // A thousandth of the picture is something that one sees.
            if pressed.iter().filter(|p| p.0 > 130).count() < 4 && pulled.0 < 1_300 {
                wrong.push(format!("{scene} {name} does not answer: pulled {pulled:?}, pressed {pressed:?}"));
            }
            if pulled.1 > 0 || pressed.iter().any(|p| p.1 > 0) {
                wrong.push(format!("{scene} {name} does not come to rest: pulled {pulled:?}, pressed {pressed:?}"));
            }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    /// Draws every scene off screen and writes glimt-bakgrund-*.png.
    #[test]
    fn scenes() {
        _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let painters: Vec<Painter> = match (0..SCENES.len()).map(|scene| {
            let began = Instant::now();
            let painter = Painter::new(scene);
            println!("{} is ready after {} ms", SCENES[scene], began.elapsed().as_millis());
            painter
        }).collect::<Result<_>>() {
            Err(error) if error.code() == DXGI_ERROR_UNSUPPORTED => return, // a computer without a graphics card
            other => other.unwrap(),
        };
        let images = Gfx::new().unwrap().images.clone();
        let size = (1600, 900);
        for (file, scene, touch) in [
            ("eldflugor-pekare", 3, Touch { pointer: [0.9, 0.35], spot: [0.0, 0.0], since: 9.0, alive: 1.0, ..Default::default() }),
        ] {
            let picture = painters[scene].touched(size, 60.0, 13.0, touch).unwrap();
            assert!(picture != painters[scene].still(size, 60.0, 13.0).unwrap(), "{file} answers the pointer");
            save_png(&images, &format!("glimt-bakgrund-{file}.png"), size.0, size.1, &picture).unwrap();
        }
        for (file, scene, hour) in [("norrsken", 0, 23.0), ("horisont", 1, 17.4), ("horisont-dag", 1, 11.0), ("horisont-natt", 1, 1.0), ("silke", 2, 17.0), ("eldflugor", 3, 21.0), ("rymden", 4, 22.0), ("svart-hal", 5, 22.0), ("neonstad", 6, 22.0), ("regn", 7, 22.0), ("sakura", 8, 18.0), ("paradis", 9, 18.0), ("lava", 10, 18.0), ("snostuga", 11, 18.0), ("krom", 12, 18.0), ("pastell", 13, 18.0), ("kod", 14, 18.0), ("planeten", 15, 18.0), ("sommarang", 16, 18.0), ("black", 17, 18.0), ("dimskog", 18, 18.0), ("ogat", 19, 18.0), ("blomman", 20, 18.0), ("glastangenter", 21, 18.0), ("regnvag", 22, 18.0), ("stad-fran-ovan", 23, 18.0), ("bladverk", 24, 18.0), ("rymdfonster", 25, 18.0), ("rod-skog", 26, 18.0), ("dromtradet", 27, 18.0), ("band", 28, 18.0), ("flytande-guld", 29, 18.0), ("splittrad-ring", 30, 18.0), ("svardet", 31, 18.0), ("skuggan", 32, 18.0), ("dalen", 34, 18.0), ("pixeltradgard", 36, 18.0), ("djungel", 37, 18.0), ("hostdal", 39, 18.0), ("solnedgang", 40, 18.0), ("toppar", 41, 18.0), ("pixelstad", 43, 18.0), ("pixelhav", 44, 18.0), ("pixelrymd", 45, 18.0), ("pixelvinter", 46, 18.0), ("pixelfall", 47, 18.0), ("hajen", 48, 13.0), ("rafflat-ljus", 49, 18.0), ("julgran", 50, 21.0), ("arstider", 51, 18.0), ("arstider-vinter", 51, 0.0), ("arstider-var", 51, 6.0), ("arstider-sommar", 51, 12.0)] {
            let shot = |time: f32| painters[scene].still(size, time, hour).unwrap();
            let picture = shot(60.0);
            save_png(&images, &format!("glimt-bakgrund-{file}.png"), size.0, size.1, &picture).unwrap();
            let (low, high) = picture.chunks(4).map(|p| p[1]).fold((255, 0), |(l, h), g| (l.min(g), h.max(g)));
            assert!(high - low > 60, "{file} shows something");
            let moved = picture.iter().zip(shot(70.0)).filter(|(a, b)| a.abs_diff(*b) > 6).count();
            assert!(moved > 1_000, "{file} moves");
        }
    }
}
