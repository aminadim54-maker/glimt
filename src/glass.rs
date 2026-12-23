//! What the windows of other programs look like behind the glass of Glimt. Pictures of them live in memory for a moment, and go nowhere.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};
use windows::Foundation::TypedEventHandler;
use windows::Graphics::Capture::*;
use windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
use windows::Graphics::DirectX::DirectXPixelFormat;
use windows::Security::Authorization::AppCapabilityAccess::AppCapabilityAccessStatus;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_HARDWARE;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute};
use windows::Win32::Graphics::Dxgi::IDXGIDevice;
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
use windows::Win32::System::Threading::SetEvent;
use windows::Win32::System::WinRT::Direct3D11::{CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess};
use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, Interface, Result, factory};

use crate::draw::{Backdrop, Picture, blur};

/// Milliseconds between two looks when a window lies there, and when none does.
const OFTEN: u32 = 100;
const SELDOM: u32 = 400;
/// The same for clear glass, which has to follow what moves behind it, and when nothing there has moved for a while.
const FLUID: u32 = 10; // Windows wakes a thread every 15.6 ms, so asking for 16 gives half as many pictures
const STILL: u32 = 50;
/// Pixels of the screen to one of the picture behind clear glass.
pub const FINE: i32 = 2;
/// Windows further down are hardly seen.
const DEEPEST: usize = 3;
/// How much the soft and the sharp backdrop are blurred, as in `Backdrop::new`.
const BLURS: [usize; 2] = [6, 1];

/// A surface of Glimt with glass: its number, its window, where it lies on the screen, and for clear glass how much
/// what lies behind it is blurred. 0 for glass that only shows the coarse backdrop. The last one is true when the desktop
/// shows through the lens too, because it does not move.
pub type Place = (usize, isize, [i32; 4], usize, bool);

/// How soft the clear glass of a surface is: one more than how far it blurs what lies behind it, and 0 for glass that is not clear.
/// What has words on it is softer. With `clear`, the clearest of the three kinds that the user can choose, the dock does not blur at all.
pub fn softness(kind: crate::view::Kind, clear: bool) -> usize {
    use crate::view::Kind;
    match kind {
        Kind::Dock | Kind::Mixer => if clear { SHARP } else { 2 },
        Kind::Music => LENSES[clear as usize],
        Kind::Search | Kind::Menu | Kind::Notices | Kind::Tray | Kind::Windows => if clear { 6 } else { 9 },
        _ => 0,
    }
}
pub const SHARP: usize = 1;
const LENSES: [usize; 2] = [5, 3];

/// These controls let all the light through, and are lenses with a sharp rim rather than smoked glass.
pub fn sharp_rim(soft: usize) -> bool {
    LENSES.contains(&soft)
}

/// White is what shines the most through smoked glass, so this much of it is taken away, in percent. Dark and middle tones stay as they are.
pub fn smoke(soft: usize) -> u32 {
    if sharp_rim(soft) || soft == SHARP { 0 } else { 20 }
}

/// A finished piece of the soft or the sharp backdrop.
pub struct Piece {
    pub surface: usize,
    pub sharp: bool,
    pub at: (u32, u32),
    pub picture: Picture,
    /// For clear glass: what the picture covers of the screen. The picture is empty when only the desktop lies there.
    pub fine: Option<[i32; 4]>,
    /// The same before it was blurred, for an edge that bends it. The middle of a lens is soft and its edge is sharp.
    pub crisp: Option<Picture>,
}

#[derive(Default)]
struct Wish {
    places: Vec<Place>,
    screen: (i32, i32),
    wallpaper: Option<Arc<Backdrop>>,
    /// The windows are looked at too, and not only the wallpaper.
    windows: bool,
    /// Counts the times that Glimt has thrown its pictures away and needs all of them anew.
    turn: u32,
}

#[derive(Default)]
struct Shared {
    wish: Mutex<Wish>,
    changed: Condvar,
    /// Nothing new is made before Glimt has taken what is here, so a slow painter is never asked for more than it can do.
    done: Mutex<Vec<Piece>>,
    /// See `Glass::took`.
    pace: AtomicU32,
    /// See `Glass::calm`.
    calm: AtomicU64,
}

#[derive(Default)]
pub struct Glass {
    shared: Arc<Shared>,
    started: bool,
}

impl Glass {
    /// Everything is made and sent once more, also what has not changed.
    pub fn again(&self) {
        let mut wish = self.shared.wish.lock().unwrap();
        wish.turn = wish.turn.wrapping_add(1);
        drop(wish);
        self.shared.changed.notify_one();
    }

    /// What there is to look behind from now on. Without places the worker sleeps until there is one.
    pub fn look(&mut self, places: Vec<Place>, screen: (i32, i32), wallpaper: &Option<Arc<Backdrop>>, windows: bool, tell: impl Fn() + Send + 'static) {
        let mut wish = self.shared.wish.lock().unwrap();
        if places.is_empty() && wish.places.is_empty() || places == wish.places && screen == wish.screen && windows == wish.windows && same(&wish.wallpaper, wallpaper) {
            return;
        }
        *wish = Wish { places, screen, wallpaper: wallpaper.clone(), windows, turn: wish.turn };
        drop(wish);
        self.shared.changed.notify_one();
        if !std::mem::replace(&mut self.started, true) {
            let shared = self.shared.clone();
            std::thread::Builder::new().name("glass".into()).spawn(move || work(&shared, tell)).unwrap();
        }
    }

    pub fn take(&self) -> Vec<Piece> {
        std::mem::take(&mut self.shared.done.lock().unwrap())
    }

    /// Another one draws the glass of these surfaces, a bit for each, see `lens.rs`. Here their pictures are only kept fit for when they
    /// are needed again.
    pub fn calm(&self, calm: u64) {
        if self.shared.calm.swap(calm, Ordering::Relaxed) & !calm != 0 {
            self.shared.changed.notify_one();
        }
    }

    /// How long it took to paint what came. At most a tenth of the time goes to it, or a third for clear glass.
    pub fn took(&self, time: Duration) {
        self.shared.pace.store(time.as_millis().min(100) as u32, Ordering::Relaxed);
    }
}

fn same(a: &Option<Arc<Backdrop>>, b: &Option<Arc<Backdrop>>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => Arc::ptr_eq(a, b),
        (a, b) => a.is_none() && b.is_none(),
    }
}

fn work(shared: &Shared, tell: impl Fn()) {
    _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    // Windows draws a yellow frame around what is looked at, unless it has said that it need not. Then the glass shows only the wallpaper.
    let mut allowed = None;
    let (mut told, mut last_turn) = (Instant::now(), 0);
    let mut eyes: Option<Eyes> = None;
    let mut before: HashMap<(usize, bool), ((u32, u32), Vec<u8>)> = HashMap::new();
    let mut fluid: HashMap<usize, Picture> = HashMap::new();
    // What each of them was made from, so that nothing is made again from the same.
    let mut made: HashMap<usize, ((i32, i32), [i32; 4], usize, Vec<Layer>, bool)> = HashMap::new();
    let mut rested: HashMap<usize, Instant> = HashMap::new();
    let (mut seen_last, mut moved_last, mut base) = (Instant::now(), Instant::now(), None);
    loop {
        let (places, screen, wallpaper, windows, turn) = {
            let mut wish = shared.wish.lock().unwrap();
            while wish.places.is_empty() {
                // The graphics card gets its memory back.
                (eyes, base) = (None, None);
                before.clear();
                fluid.clear();
                made.clear();
                wish = shared.changed.wait(wish).unwrap();
            }
            (wish.places.clone(), wish.screen, wish.wallpaper.clone(), wish.windows, wish.turn)
        };
        let windows = windows && *allowed.get_or_insert_with(|| GraphicsCaptureAccess::RequestAccessAsync(GraphicsCaptureAccessKind::Borderless).and_then(|asked| asked.join()).is_ok_and(|said| said == AppCapabilityAccessStatus::Allowed));
        if crate::shell::FLYING.load(Ordering::Relaxed) > 0 {
            std::thread::sleep(Duration::from_millis(15)); // a window that flies needs the graphics card more
            continue;
        }
        let began = Instant::now();
        let calm = shared.calm.load(Ordering::Relaxed);
        // Glimt can have been too busy to hear that something is ready. Nothing new is made until it has been taken, so it is told again.
        if shared.done.lock().unwrap().is_empty() {
            told = Instant::now();
        } else if told.elapsed() > Duration::from_millis(200) {
            told = Instant::now();
            tell();
        }
        if std::mem::replace(&mut last_turn, turn) != turn {
            before.clear();
            fluid.clear();
            made.clear();
        }
        if !same(&base, &wallpaper) {
            before.clear();
            fluid.clear();
            made.clear();
            base = wallpaper.clone();
        }
        let layers = if windows { layers(&places.iter().map(|p| p.2).collect::<Vec<_>>()) } else { vec![] };
        let behind: Vec<(usize, [i32; 4], usize, Vec<Layer>)> = places.iter().map(|(surface, window, place, soft, _)| (*surface, *place, *soft, under(&layers, *window, *place))).collect();
        let wanted: HashSet<isize> = behind.iter().flat_map(|b| b.3.iter().map(|l| l.window)).collect();
        if !wanted.is_empty() {
            seen_last = Instant::now();
        } else if seen_last.elapsed() > Duration::from_secs(20) {
            eyes = None;
        }
        if let Some(wallpaper) = &wallpaper && shared.done.lock().unwrap().is_empty() {
            // A new driver takes the card away without a word.
            if eyes.as_ref().is_some_and(|eyes| unsafe { eyes.device.GetDeviceRemovedReason() }.is_err()) {
                eyes = None;
            }
            if !wanted.is_empty() && eyes.is_none() {
                eyes = Eyes::new().ok();
            }
            if let Some(eyes) = &mut eyes {
                eyes.see(&wanted);
            }
            let mut pieces = vec![];
            before.retain(|key, _| behind.iter().any(|b| b.0 == key.0));
            made.retain(|key, _| behind.iter().any(|b| b.0 == *key));
            fluid.retain(|key, _| behind.iter().any(|b| b.0 == *key && b.2 > 0));
            for (surface, place, soft, layers) in &behind {
                let fresh = layers.iter().any(|l| eyes.as_ref().is_some_and(|eyes| eyes.fresh.contains(&l.window)));
                if *soft > 0 && calm >> *surface & 1 == 1 && fluid.contains_key(surface) && rested.get(surface).is_some_and(|at: &Instant| at.elapsed() < Duration::from_millis(380)) {
                    // What was new now is still to be made then.
                    if fresh {
                        made.remove(surface);
                    }
                    continue;
                }
                let alone = places.iter().any(|p| p.0 == *surface && p.4); // the wallpaper is a picture too
                let from = (screen, *place, *soft, layers.clone(), alone);
                if *soft > 0 {
                    rested.insert(*surface, Instant::now());
                }
                if made.get(surface) == Some(&from) && !fresh {
                    continue;
                }
                made.insert(*surface, from);
                let mut look = |area: [i32; 4], level: u32, fits: bool| -> Vec<(Picture, [i32; 4])> {
                    let Some(eyes) = &mut eyes else { return vec![] };
                    layers.iter().rev().filter_map(|l| eyes.strip(l.window, l.place, area, level, fits).unwrap_or_else(|_| {
                        made.remove(surface); // tried again at the next look
                        None
                    })).collect()
                };
                if *soft > 0 {
                    let seen = look(grown(*place, *soft), FINE.ilog2(), false);
                    let (picture, covers, crisp) = if seen.is_empty() && !alone { (Picture { width: 0, height: 0, pixels: vec![] }, *place, None) } else { compose_fine(wallpaper, screen, *place, &seen, *soft) };
                    if fluid.get(surface).is_some_and(|b| (b.width, b.height) == (picture.width, picture.height) && alike(&b.pixels, &picture.pixels)) {
                        continue;
                    }
                    moved_last = Instant::now();
                    fluid.insert(*surface, Picture { pixels: picture.pixels.clone(), ..picture });
                    pieces.push(Piece { surface: *surface, sharp: true, at: (0, 0), picture, fine: Some(covers), crisp });
                    continue;
                }
                for (sharp, base) in [(false, Some(&wallpaper.soft)), (true, wallpaper.sharp.as_ref())] {
                    let Some(base) = base else { continue };
                    let (key, soft) = ((*surface, sharp), BLURS[sharp as usize]);
                    // Pixels of the screen to one of the backdrop, and how many of them around the surface are blurred into it.
                    let scale = [screen.0 as f32 / base.width.max(1) as f32, screen.1 as f32 / base.height.max(1) as f32];
                    let more = scale.map(|s| ((beside(soft) + 2) as f32 * s).ceil() as i32);
                    let seen = look([place[0] - more[0], place[1] - more[1], place[2] + more[0], place[3] + more[1]], (scale[0] as u32).max(1).ilog2(), true);
                    let seen: Vec<_> = seen.iter().map(|(picture, at)| (picture, *at)).collect();
                    let (at, picture) = compose(base, screen, *place, &seen, soft);
                    if before.get(&key).is_some_and(|b| b.0 == at && alike(&b.1, &picture.pixels)) {
                        continue;
                    }
                    // The first one is sent even if nothing lies there: Glimt can have an old picture of that place.
                    before.insert(key, (at, picture.pixels.clone()));
                    pieces.push(Piece { surface: *surface, sharp, at, picture, fine: None, crisp: None });
                }
            }
            if !pieces.is_empty() {
                *shared.done.lock().unwrap() = pieces;
                tell();
            }
        }
        let paint = shared.pace.load(Ordering::Relaxed);
        let awake = |p: &&Place| calm >> p.0 & 1 == 0;
        let pause = if places.iter().filter(awake).count() == 0 {
            400
        } else if places.iter().filter(awake).any(|p| p.3 > 0) {
            // It takes in a window that is pulled behind it at once, but costs next to nothing while all is still.
            if moved_last.elapsed() < Duration::from_millis(600) { FLUID.max(paint * 3) } else { STILL }
        } else if wanted.is_empty() { SELDOM } else { OFTEN.max(paint * 10) };
        let wish = shared.wish.lock().unwrap();
        if wish.places == places {
            _ = shared.changed.wait_timeout(wish, Duration::from_millis(pause as u64).saturating_sub(began.elapsed()));
        } else {
            drop(wish);
            std::thread::sleep(Duration::from_millis(if places.iter().any(|p| p.3 > 0) { 8 } else { 30 })); // something moves
        }
    }
}

/// Smaller differences are not worth painting for.
fn alike(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a.abs_diff(*b) <= 3)
}

// ---------- which windows ----------

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Layer {
    pub window: isize,
    pub place: [i32; 4],
    /// Of another program. Those of Glimt only tell where in the pile they lie.
    pub foreign: bool,
}

/// Every window that can be seen, from the top of the pile to the desktop.
/// Those of others only when they lie near one of `areas`, because asking about every window takes long.
pub fn layers(areas: &[[i32; 4]]) -> Vec<Layer> {
    unsafe extern "system" fn each(window: HWND, out: LPARAM) -> BOOL {
        let out = unsafe { &mut *(out.0 as *mut (Vec<Layer>, Vec<[i32; 4]>)) };
        unsafe {
            if !IsWindowVisible(window).as_bool() || IsIconic(window).as_bool() {
                return true.into();
            }
            if crate::wallpaper::is_desktop(window) {
                return false.into();
            }
            let mut process = 0;
            GetWindowThreadProcessId(window, Some(&mut process));
            let foreign = process != std::process::id();
            // With the frame that cannot be seen, so never too small.
            let mut around = RECT::default();
            if foreign && GetWindowRect(window, &mut around).is_ok() && !out.1.iter().any(|a| around.left < a[2] && around.right > a[0] && around.top < a[3] && around.bottom > a[1]) {
                return true.into();
            }
            let (mut cloaked, mut r, mut hidden) = (0u32, RECT::default(), 0u32);
            _ = DwmGetWindowAttribute(window, DWMWA_CLOAKED, &mut cloaked as *mut _ as _, 4);
            _ = GetWindowDisplayAffinity(window, &mut hidden); // a program that wants nobody to take its picture
            // One that is there without being seen, as the overlay of a graphics card lies over the whole screen. What it holds is grey.
            let (mut opacity, mut how) = (255u8, LAYERED_WINDOW_ATTRIBUTES_FLAGS::default());
            if foreign && GetLayeredWindowAttributes(window, None, Some(&mut opacity), Some(&mut how)).is_ok() && how.contains(LWA_ALPHA) && opacity < 10 {
                return true.into();
            }
            let through = GetWindowLongPtrW(window, GWL_EXSTYLE) as u32 & WS_EX_TRANSPARENT.0 != 0;
            if foreign && (cloaked != 0 || hidden != 0 || through) || DwmGetWindowAttribute(window, DWMWA_EXTENDED_FRAME_BOUNDS, &mut r as *mut _ as _, size_of::<RECT>() as u32).is_err() {
                return true.into();
            }
            out.0.push(Layer { window: window.0 as isize, place: [r.left, r.top, r.right, r.bottom], foreign });
        }
        true.into()
    }
    let mut out: (Vec<Layer>, Vec<[i32; 4]>) = (vec![], areas.to_vec());
    _ = unsafe { EnumWindows(Some(each), LPARAM(&mut out as *mut _ as isize)) };
    out.0
}

/// The ones that show through a surface, the nearest first.
pub fn under(layers: &[Layer], surface: isize, place: [i32; 4]) -> Vec<Layer> {
    let mut found = vec![];
    for layer in layers.iter().skip_while(|l| l.window != surface && surface != 0).filter(|l| l.foreign) {
        let [left, top, right, bottom] = layer.place;
        if left < place[2] && right > place[0] && top < place[3] && bottom > place[1] {
            found.push(*layer);
            if found.len() == DEEPEST || left <= place[0] && top <= place[1] && right >= place[2] && bottom >= place[3] {
                break;
            }
        }
    }
    found
}

// ---------- what they look like ----------

pub struct Eyes {
    pub device: ID3D11Device,
    pub context: ID3D11DeviceContext,
    /// An event of Windows that is set when there is a new picture of any of them.
    pub wake: Option<isize>,
    maker: IDirect3DDevice,
    looks: HashMap<isize, Looking>,
    /// Those that could not be looked at, and since when. They are tried again after a while.
    refused: HashMap<isize, Instant>,
    /// Where strips of windows are made smaller and fetched, by their size. Making them anew takes longer than using them.
    strips: Vec<((u32, u32, u32), Strip)>,
    /// The windows that had something new at the latest look.
    fresh: HashSet<isize>,
    /// Not looked at this time, though it is wanted. For what always moves, such as a wallpaper.
    pub skip: Option<isize>,
    /// Of these only a part is needed: left, top, right and bottom in their own pixels.
    pub parts: HashMap<isize, [i32; 4]>,
}

struct Strip {
    small: ID3D11Texture2D,
    view: ID3D11ShaderResourceView,
    near: ID3D11Texture2D,
}

struct Looking {
    pool: Direct3D11CaptureFramePool,
    session: GraphicsCaptureSession,
    size: (i32, i32),
    /// The latest whole picture. It stays on the graphics card, because a window that is only moved gives no new one.
    whole: Option<ID3D11Texture2D>,
    since: Instant,
}

impl Drop for Looking {
    fn drop(&mut self) {
        _ = self.session.Close();
        _ = self.pool.Close();
    }
}

impl Eyes {
    /// There is something new of this window, or no picture at all yet.
    pub fn is_fresh(&self, window: isize) -> bool {
        self.fresh.contains(&window)
    }

    /// The latest picture of a window, on the graphics card.
    pub fn whole(&self, window: isize) -> Option<&ID3D11Texture2D> {
        self.looks.get(&window)?.whole.as_ref()
    }

    /// Windows will not let this one be looked at.
    pub fn is_refused(&self, window: isize) -> bool {
        self.refused.get(&window).is_some_and(|since| since.elapsed() < Duration::from_secs(5))
    }

    /// Begins anew with a window, which gives a whole new picture of it.
    pub fn forget(&mut self, window: isize) {
        self.looks.remove(&window);
    }

    /// Looks at nothing any more, and gives the memory back.
    pub fn rest(&mut self) {
        self.looks.clear();
        self.refused.clear();
        self.parts.clear();
        self.strips.clear();
    }

    pub fn new() -> Result<Eyes> {
        unsafe {
            let (mut device, mut context) = (None, None);
            D3D11CreateDevice(None, D3D_DRIVER_TYPE_HARDWARE, HMODULE::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_PREVENT_INTERNAL_THREADING_OPTIMIZATIONS, None, D3D11_SDK_VERSION, Some(&mut device), None, Some(&mut context))?;
            let device: ID3D11Device = device.unwrap();
            let maker = CreateDirect3D11DeviceFromDXGIDevice(&device.cast::<IDXGIDevice>()?)?.cast()?;
            Ok(Eyes { device, context: context.unwrap(), wake: None, maker, looks: HashMap::new(), refused: HashMap::new(), strips: vec![], fresh: HashSet::new(), skip: None, parts: HashMap::new() })
        }
    }

    pub fn see(&mut self, wanted: &HashSet<isize>) {
        self.looks.retain(|window, _| wanted.contains(window));
        self.fresh.clear();
        for &window in wanted {
            if !self.looks.contains_key(&window) && !self.is_refused(window) {
                match self.begin(window) {
                    Ok(look) => _ = self.looks.insert(window, look),
                    Err(_) => _ = self.refused.insert(window, Instant::now()),
                }
            }
            if self.looks.get(&window).is_some_and(|look| look.whole.is_none() && look.since.elapsed() < Duration::from_secs(1)) {
                self.fresh.insert(window); // until the first picture has come, but not for ever
            } else if self.skip == Some(window) {
                continue;
            }
            let part = self.parts.get(&window).copied();
            if let Some(Ok(true)) = self.looks.get_mut(&window).map(|look| look.next(&self.device, &self.context, &self.maker, part)) {
                self.fresh.insert(window);
            }
        }
    }

    /// The part of a window that lies within `area`, halved `level` times, and what it covers of the screen. The graphics card makes it smaller,
    /// so only a few pixels have to be fetched from it. With `fits` the picture fills the window whatever its size is.
    fn strip(&mut self, window: isize, place: [i32; 4], area: [i32; 4], level: u32, fits: bool) -> Result<Option<(Picture, [i32; 4])>> {
        let Some((whole, drawn)) = self.looks.get(&window).and_then(|look| Some((look.whole.clone()?, look.size))) else { return Ok(None) };
        self.part(&whole, drawn, place, area, level, fits)
    }

    fn part(&mut self, whole: &ID3D11Texture2D, drawn: (i32, i32), place: [i32; 4], area: [i32; 4], level: u32, fits: bool) -> Result<Option<(Picture, [i32; 4])>> {
        unsafe {
            let mut about = D3D11_TEXTURE2D_DESC::default();
            whole.GetDesc(&mut about);
            // Where it begins and ends in the picture, and on the screen.
            let within = |from: i32, to: i32, start: i32, end: i32, most: u32, drawn: i32| {
                let drawn = drawn.min(most as i32); // the first picture of a window that has grown is still as small as before
                let scale = if fits { drawn as f32 / (end - start).max(1) as f32 } else { 1.0 };
                let most = if fits { drawn } else { (most as i32).min(end - start) }.max(0);
                let [from, to] = [from, to].map(|at| (((at - start) as f32 * scale).round() as i32).clamp(0, most) >> level << level);
                // The last pixels of a window that cannot be halved so many times are like those before them.
                let last = if fits && to + (1 << level) > most { end } else { start + (to as f32 / scale).round() as i32 };
                (from, to, start + (from as f32 / scale).round() as i32, last)
            };
            let (x, y) = (within(area[0], area[2], place[0], place[2], about.Width, drawn.0), within(area[1], area[3], place[1], place[3], about.Height, drawn.1));
            if x.1 <= x.0 || y.1 <= y.0 {
                return Ok(None);
            }
            let size = ((x.1 - x.0) as u32, (y.1 - y.0) as u32, level);
            if !self.strips.iter().any(|s| s.0 == size) {
                if self.strips.len() >= 24 {
                    self.strips.remove(0);
                }
                let (mut small, mut view, mut near) = (None, None, None);
                self.device.CreateTexture2D(&D3D11_TEXTURE2D_DESC { Width: size.0, Height: size.1, MipLevels: level + 1, ArraySize: 1, Usage: D3D11_USAGE_DEFAULT, BindFlags: (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32, CPUAccessFlags: 0, MiscFlags: D3D11_RESOURCE_MISC_GENERATE_MIPS.0 as u32, ..about }, None, Some(&mut small))?;
                let small: ID3D11Texture2D = small.unwrap();
                self.device.CreateShaderResourceView(&small, None, Some(&mut view))?;
                self.device.CreateTexture2D(&D3D11_TEXTURE2D_DESC { Width: size.0 >> level, Height: size.1 >> level, MipLevels: 1, ArraySize: 1, Usage: D3D11_USAGE_STAGING, BindFlags: 0, CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32, MiscFlags: 0, ..about }, None, Some(&mut near))?;
                self.strips.push((size, Strip { small, view: view.unwrap(), near: near.unwrap() }));
            }
            let Strip { small, view, near } = &self.strips.iter().find(|s| s.0 == size).unwrap().1;
            let part = D3D11_BOX { left: x.0 as u32, top: y.0 as u32, front: 0, right: x.1 as u32, bottom: y.1 as u32, back: 1 };
            self.context.CopySubresourceRegion(small, 0, 0, 0, 0, whole, 0, Some(&part));
            self.context.GenerateMips(view);
            self.context.CopySubresourceRegion(near, 0, 0, 0, 0, small, level, None);
            let mut map = D3D11_MAPPED_SUBRESOURCE::default();
            self.context.Map(near, 0, D3D11_MAP_READ, 0, Some(&mut map))?;
            let (wide, high) = (size.0 >> level, size.1 >> level);
            let mut pixels = Vec::with_capacity((wide * high * 4) as usize);
            for row in 0..high as usize {
                pixels.extend_from_slice(std::slice::from_raw_parts((map.pData as *const u8).add(row * map.RowPitch as usize), wide as usize * 4));
            }
            self.context.Unmap(near, 0);
            Ok(Some((Picture { width: wide, height: high, pixels }, [x.2, y.2, x.3, y.3])))
        }
    }

    fn begin(&self, window: isize) -> Result<Looking> {
        let item: GraphicsCaptureItem = unsafe { factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()?.CreateForWindow(HWND(window as _))? };
        let size = item.Size()?;
        // With a single picture Windows makes the next one only when this one has been given back, so it never works for nothing.
        let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(&self.maker, DirectXPixelFormat::B8G8R8A8UIntNormalized, 1, size)?;
        if let Some(wake) = self.wake {
            pool.FrameArrived(&TypedEventHandler::new(move |_, _| {
                _ = unsafe { SetEvent(HANDLE(wake as _)) };
                Ok(())
            }))?;
        }
        let session = pool.CreateCaptureSession(&item)?;
        let look = Looking { pool, session, size: (size.Width, size.Height), whole: None, since: Instant::now() };
        look.session.SetIsBorderRequired(false)?;
        look.session.SetIsCursorCaptureEnabled(false)?;
        look.session.StartCapture()?;
        Ok(look)
    }
}

impl Looking {
    /// Keeps the next picture, and says whether there was one. There is if the window has changed.
    fn next(&mut self, device: &ID3D11Device, context: &ID3D11DeviceContext, maker: &IDirect3DDevice, part: Option<[i32; 4]>) -> Result<bool> {
        let Ok(frame) = self.pool.TryGetNextFrame() else { return Ok(false) };
        let now = frame.ContentSize()?;
        self.keep(&frame, device, context, part)?;
        frame.Close()?;
        if (now.Width, now.Height) != self.size && now.Width > 0 && now.Height > 0 {
            self.size = (now.Width, now.Height);
            self.pool.Recreate(maker, DirectXPixelFormat::B8G8R8A8UIntNormalized, 1, now)?;
        }
        Ok(true)
    }

    fn keep(&mut self, frame: &Direct3D11CaptureFrame, device: &ID3D11Device, context: &ID3D11DeviceContext, part: Option<[i32; 4]>) -> Result<()> {
        unsafe {
            let from: ID3D11Texture2D = frame.Surface()?.cast::<IDirect3DDxgiInterfaceAccess>()?.GetInterface()?;
            let (mut about, mut have) = (D3D11_TEXTURE2D_DESC::default(), D3D11_TEXTURE2D_DESC::default());
            from.GetDesc(&mut about);
            if let Some(whole) = &self.whole {
                whole.GetDesc(&mut have);
            }
            if (have.Width, have.Height) != (about.Width, about.Height) {
                let mut whole = None;
                device.CreateTexture2D(&D3D11_TEXTURE2D_DESC { MipLevels: 1, Usage: D3D11_USAGE_DEFAULT, BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32, CPUAccessFlags: 0, MiscFlags: 0, ..about }, None, Some(&mut whole))?;
                self.whole = whole;
            }
            if let Some(whole) = &self.whole {
                match part {
                    Some(part) => {
                        let [left, top, right, bottom] = [0, 1, 2, 3].map(|i| (part[i].max(0) as u32).min(if i % 2 == 0 { about.Width } else { about.Height }));
                        if left < right && top < bottom {
                            context.CopySubresourceRegion(whole, 0, left, top, 0, &from, 0, Some(&D3D11_BOX { left, top, front: 0, right, bottom, back: 1 }));
                        }
                    }
                    None => context.CopyResource(whole, &from),
                }
            }
            Ok(())
        }
    }
}

/// How many pixels beside a surface are blurred into what it lies on.
fn beside(soft: usize) -> i32 {
    3 * soft as i32 + 2
}

/// The piece of a backdrop that a surface lies on, with the windows in their places, the furthest first. Says where it begins.
fn compose(base: &Picture, screen: (i32, i32), place: [i32; 4], windows: &[(&Picture, [i32; 4])], soft: usize) -> ((u32, u32), Picture) {
    let (wide, high) = (base.width as i32, base.height as i32);
    let scale = (screen.0 as f32 / wide as f32, screen.1 as f32 / high as f32);
    let within = |from: i32, to: i32, scale: f32, most: i32, more: i32| {
        let start = ((from as f32 / scale).floor() as i32 - more).clamp(0, most - 1);
        (start, ((to as f32 / scale).ceil() as i32 + more).clamp(start + 1, most))
    };
    // What lies beside it is blurred into it.
    let (edge, more) = (2, beside(soft));
    let (x, y) = (within(place[0], place[2], scale.0, wide, more), within(place[1], place[3], scale.1, high, more));
    let mut picture = base.part(x.0 as u32, y.0 as u32, (x.1 - x.0) as u32, (y.1 - y.0) as u32);
    for (window, [left, top, right, bottom]) in windows {
        let size = ((right - left).max(1) as f32, (bottom - top).max(1) as f32);
        for (row, line) in picture.pixels.chunks_exact_mut(((x.1 - x.0) * 4) as usize).enumerate() {
            let v = ((y.0 as f32 + row as f32 + 0.5) * scale.1 - *top as f32) / size.1;
            if !(0.0..1.0).contains(&v) {
                continue;
            }
            let from = (v * window.height as f32) as usize * window.width as usize;
            for (column, pixel) in line.chunks_exact_mut(4).enumerate() {
                let u = ((x.0 as f32 + column as f32 + 0.5) * scale.0 - *left as f32) / size.0;
                if !(0.0..1.0).contains(&u) {
                    continue;
                }
                let seen = &window.pixels[(from + (u * window.width as f32) as usize) * 4..][..4];
                let rest = 255 - seen[3] as u32;
                for c in 0..3 {
                    pixel[c] = (dimmed(seen[c]) + pixel[c] as u32 * rest / 255).min(255) as u8;
                }
            }
        }
    }
    blur(&mut picture, soft);
    let (inner_x, inner_y) = (within(place[0], place[2], scale.0, wide, edge), within(place[1], place[3], scale.1, high, edge));
    let at = (inner_x.0 as u32, inner_y.0 as u32);
    (at, picture.part(at.0 - x.0 as u32, at.1 - y.0 as u32, (inner_x.1 - inner_x.0) as u32, (inner_y.1 - inner_y.0) as u32))
}

/// What has to be known around a surface, so that what lies beside it is blurred into it.
pub fn grown([left, top, right, bottom]: [i32; 4], soft: usize) -> [i32; 4] {
    let more = (3 * soft.saturating_sub(1) as i32 + 2) * FINE;
    [left - more, top - more, right + more, bottom + more]
}

/// What lies behind clear glass, with the windows in their places, the furthest first. Says what it covers of the screen.
fn compose_fine(base: &Backdrop, screen: (i32, i32), place: [i32; 4], windows: &[(Picture, [i32; 4])], soft: usize) -> (Picture, [i32; 4], Option<Picture>) {
    let area = grown(place, soft);
    let (wide, high) = ((area[2] - area[0]).max(FINE) / FINE, (area[3] - area[1]).max(FINE) / FINE);
    let base = base.sharp.as_ref().unwrap_or(&base.soft);
    let scale = (base.width as f32 / screen.0 as f32, base.height as f32 / screen.1 as f32);
    let mut picture = Picture { width: wide as u32, height: high as u32, pixels: vec![255; (wide * high * 4) as usize] };
    // The place of a pixel in a picture: the one before it, the one after it, and how far it is between them.
    let between = |at: f32, most: u32| {
        let at = (at - 0.5).clamp(0.0, most as f32 - 1.0);
        (at as usize, (at as usize + 1).min(most as usize - 1), at.fract())
    };
    let mix = |p: &Picture, (x, x2, u): (usize, usize, f32), (y, y2, v): (usize, usize, f32), c: usize| {
        let at = |x: usize, y: usize| p.pixels[(y * p.width as usize + x) * 4 + c] as f32;
        (at(x, y) * (1.0 - u) + at(x2, y) * u) * (1.0 - v) + (at(x, y2) * (1.0 - u) + at(x2, y2) * u) * v
    };
    for (row, line) in picture.pixels.chunks_exact_mut(wide as usize * 4).enumerate() {
        let y = area[1] as f32 + (row as f32 + 0.5) * FINE as f32;
        let v = between(y * scale.1, base.height);
        for (column, pixel) in line.chunks_exact_mut(4).enumerate() {
            let u = between((area[0] as f32 + (column as f32 + 0.5) * FINE as f32) * scale.0, base.width);
            (0..3).for_each(|c| pixel[c] = mix(base, u, v, c) as u8);
        }
        for (window, [left, top, right, bottom]) in windows {
            if y < *top as f32 || y >= *bottom as f32 {
                continue;
            }
            let v = between((y - *top as f32) / FINE as f32, window.height);
            for (column, pixel) in line.chunks_exact_mut(4).enumerate() {
                let x = area[0] as f32 + (column as f32 + 0.5) * FINE as f32;
                if x < *left as f32 || x >= *right as f32 {
                    continue;
                }
                let u = between((x - *left as f32) / FINE as f32, window.width);
                let rest = 1.0 - mix(window, u, v, 3) / 255.0;
                (0..3).for_each(|c| pixel[c] = (mix(window, u, v, c) + pixel[c] as f32 * rest).min(255.0) as u8);
            }
        }
    }
    let (lens, smoke) = (sharp_rim(soft), smoke(soft));
    for pixel in picture.pixels.chunks_exact_mut(4) {
        (0..3).for_each(|c| pixel[c] = (pixel[c] as u32 - (pixel[c] as u32).pow(3) / (255 * 255) * smoke / 100) as u8);
    }
    let mut crisp = lens.then(|| Picture { pixels: picture.pixels.clone(), ..picture });
    if soft > SHARP {
        blur(&mut picture, soft - 1);
    }
    // Glass does not make what lies behind it grey. The colours come out a little stronger than they are.
    for pixel in crisp.iter_mut().flat_map(|c| c.pixels.chunks_exact_mut(4)).chain(picture.pixels.chunks_exact_mut(4)) {
        let grey = 0.072 * pixel[0] as f32 + 0.715 * pixel[1] as f32 + 0.213 * pixel[2] as f32;
        (0..3).for_each(|c| pixel[c] = (grey + (pixel[c] as f32 - grey) * 1.28).clamp(0.0, 255.0) as u8);
    }
    if soft == SHARP {
        // Measured on a picture of it over white words on black: white comes through as 0.80 and black as 0.07. Colours have to stay as they
        // are, or the clearest glass would be greyer than the others over a wallpaper.
        for pixel in picture.pixels.chunks_exact_mut(4) {
            let (most, least) = (pixel[0].max(pixel[1]).max(pixel[2]) as f32, pixel[0].min(pixel[1]).min(pixel[2]) as f32);
            let veil = 0.245 * (1.0 - ((most - least) / most.max(48.0) * 1.6).min(1.0));
            (0..3).for_each(|c| pixel[c] = (pixel[c] as f32 + (74.0 - pixel[c] as f32) * veil).round() as u8);
        }
    }
    (picture, [area[0], area[1], area[0] + wide * FINE, area[1] + high * FINE], crisp)
}

/// Clear glass with only the desktop behind it.
#[cfg(test)]
pub fn sample_desktop(backdrop: &Backdrop, surface: usize, screen: (i32, i32), place: [i32; 4], soft: usize) -> Piece {
    let (picture, covers, crisp) = compose_fine(backdrop, screen, place, &[], soft);
    Piece { surface, sharp: true, at: (0, 0), picture, fine: Some(covers), crisp }
}

/// What a window that is not there would look like behind clear glass. The picture has half the size of the window.
#[cfg(test)]
pub fn sample_fine(backdrop: &Backdrop, surface: usize, screen: (i32, i32), place: [i32; 4], window: Picture, at: [i32; 4], soft: usize) -> Piece {
    let (picture, covers, crisp) = compose_fine(backdrop, screen, place, &[(window, at)], soft);
    Piece { surface, sharp: true, at: (0, 0), picture, fine: Some(covers), crisp }
}

/// A white page becomes grey, or white words on the glass could not be read. What is dark stays as it is.
fn dimmed(value: u8) -> u32 {
    let v = value as u32;
    v - v * v * 9 / (255 * 20)
}

/// What a window that is not there would look like behind a surface.
#[cfg(test)]
pub fn sample(backdrop: &Backdrop, screen: (i32, i32), place: [i32; 4], window: &Picture, at: [i32; 4]) -> Vec<Piece> {
    [(false, Some(&backdrop.soft)), (true, backdrop.sharp.as_ref())].into_iter().filter_map(|(sharp, base)| {
        let (at, picture) = compose(base?, screen, place, &[(window, at)], BLURS[sharp as usize]);
        Some(Piece { surface: 0, sharp, at, picture, fine: None, crisp: None })
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plain(width: u32, height: u32, color: [u8; 4]) -> Picture {
        Picture { width, height, pixels: color.repeat((width * height) as usize) }
    }

    #[test]
    fn only_what_lies_under_is_seen() {
        let layer = |window, place, foreign| Layer { window, place, foreign };
        let dock = [100, 900, 900, 1000];
        let pile = [layer(1, [0, 0, 1000, 1000], true), layer(9, dock, false), layer(2, [0, 0, 300, 950], true), layer(3, [0, 0, 500, 500], true), layer(8, dock, false), layer(4, [0, 0, 1000, 1000], true), layer(5, [0, 0, 1000, 1000], true)];
        // Not what lies above it, beside it or under something that covers all of it, and nothing of Glimt itself.
        assert_eq!(under(&pile, 9, dock).iter().map(|l| l.window).collect::<Vec<_>>(), [2, 4]);
        assert!(under(&pile, 7, dock).is_empty(), "a surface that is not there yet");
    }

    /// Without a look at any window the glass still is a lens, and shows the wallpaper through it.
    #[test]
    fn the_desktop_alone_goes_through_the_lens() {
        let mut picture = plain(960, 540, [10, 10, 10, 255]);
        picture.pixels.chunks_exact_mut(4).enumerate().filter(|(i, _)| i % 960 > 480).for_each(|(_, p)| p[..3].fill(200));
        let mut glass = Glass::default();
        glass.look(vec![(4, 0, [700, 900, 1220, 1000], 1, true), (5, 0, [0, 0, 300, 100], 1, false)], (1920, 1080), &Some(Arc::new(Backdrop::new(picture))), false, || {});
        let mut pieces = vec![];
        for _ in 0..200 {
            std::thread::sleep(Duration::from_millis(10));
            pieces.extend(glass.take());
            if pieces.len() >= 2 { break; }
        }
        let of = |surface: usize| pieces.iter().find(|p| p.surface == surface).expect("a picture for each of them");
        let (lens, row) = (&of(4).picture, of(4).picture.width as usize * 4 * 20);
        assert!(lens.pixels[row + 40] < 40 && lens.pixels[row + lens.width as usize * 4 - 40] > 150, "the dark and the light half of the wallpaper");
        assert_eq!(of(5).picture.width, 0, "one over a wallpaper that moves stays clear");
    }

    /// Neither a message that is lost nor pictures that Glimt has thrown away may leave the glass standing still.
    #[test]
    fn the_glass_never_gets_stuck() {
        let mut glass = Glass::default();
        let told = Arc::new(AtomicU32::new(0));
        let heard = told.clone();
        let place = vec![(4, 0, [700, 900, 1220, 1000], 1, true)];
        let wallpaper = Some(Arc::new(Backdrop::new(plain(960, 540, [90, 60, 30, 255]))));
        glass.look(place.clone(), (1920, 1080), &wallpaper, false, move || _ = heard.fetch_add(1, Ordering::Relaxed));
        let until = |what: &dyn Fn() -> bool| (0..300).any(|_| {
            std::thread::sleep(Duration::from_millis(10));
            what()
        });
        // Nobody answers the first time, nor the second.
        assert!(until(&|| told.load(Ordering::Relaxed) >= 3), "told once and never again");
        assert_eq!(glass.take().len(), 1);
        std::thread::sleep(Duration::from_millis(300));
        assert!(glass.take().is_empty(), "nothing has changed, so nothing comes");
        glass.again();
        assert!(until(&|| glass.take().len() == 1), "the same picture comes again when it is asked for");
    }

    #[test]
    fn windows_lie_in_their_places() {
        let base = plain(320, 180, [200, 0, 0, 255]);
        let (screen, dock) = ((2560, 1440), [640, 1360, 1920, 1440]);
        let pixel = |p: &Picture, x: u32, y: u32| p.pixels[((y * p.width + x) * 4) as usize..][..3].to_vec();
        let (at, alone) = compose(&base, screen, dock, &[], 6);
        assert!(at == (78, 168) && (alone.width, alone.height) == (164, 12) && pixel(&alone, 80, 6) == [200, 0, 0]);
        // A white window behind the left half, and one that is clear all over, as round corners are.
        let (white, gone) = (plain(40, 40, [255; 4]), plain(40, 40, [0; 4]));
        let (_, seen) = compose(&base, screen, dock, &[(&white, [0, 0, 1280, 1440]), (&gone, [0, 0, 2560, 1440])], 6);
        let (left, right) = (pixel(&seen, 5, 6), pixel(&seen, 158, 6));
        assert!(right == [200, 0, 0] && left[0] == left[1] && (120..160).contains(&left[1]), "{left:?} {right:?}");
        assert!(alike(&[1, 2], &[4, 2]) && !alike(&[1, 2], &[6, 2]) && !alike(&[1], &[1, 2]));
        // At the corner of the screen and outside of it.
        for place in [[-50, -50, 30, 30], [2540, 1430, 2700, 1500], [3000, 2000, 3100, 2100]] {
            compose(&base, screen, place, &[(&white, [0, 0, 2560, 1440])], 6);
        }
    }

    /// Each pixel of the picture says where it is, so a strip can be asked whether it covers what it says it does.
    #[test]
    fn strips_lie_in_their_places() {
        let Ok(mut eyes) = Eyes::new() else { return }; // a computer without a graphics card
        let pixels: Vec<u8> = (0..256).flat_map(|y| (0..512).flat_map(move |x| [(x / 2) as u8, y as u8, 0, 255])).collect();
        let whole = drawn_on(&eyes, 512, 256, &pixels);
        // As it is, one that Windows makes half as large again, and one that has just grown.
        for (fits, drawn, place) in [(false, (512, 256), [100, 50, 612, 306]), (true, (512, 256), [100, 50, 612, 306]), (true, (512, 256), [100, 50, 868, 434]), (true, (768, 384), [100, 50, 868, 434])] {
            for (level, area) in (0..4).flat_map(|level| [[0, 0, 2000, 2000], [301, 103, 460, 180], [90, 40, 135, 75]].map(|area| (level, area))) {
                let (picture, at) = eyes.part(&whole, drawn, place, area, level, fits).unwrap().unwrap();
                let step = (1 << level) * 3 / 2 + 1;
                for i in 0..4 {
                    let wanted = if i < 2 { area[i].max(place[i]) } else { area[i].min(place[i]) };
                    assert!((at[i] - wanted).abs() <= step, "{at:?} for {area:?} of {place:?}, level {level}");
                }
                for (x, y) in [(0, 0), (picture.width - 1, picture.height - 1)] {
                    let pixel = &picture.pixels[((y * picture.width + x) * 4) as usize..][..2];
                    let on = |n: u32, i: usize, many: u32, most: f32| (at[i] as f32 + (n as f32 + 0.5) * (at[i + 2] - at[i]) as f32 / many as f32 - place[i] as f32) / (place[i + 2] - place[i]) as f32 * most;
                    let (blue, green) = (on(x, 0, picture.width, 256.0), on(y, 1, picture.height, 256.0));
                    assert!((pixel[0] as f32 + 0.5 - blue).abs() < 1.5 && (pixel[1] as f32 + 0.5 - green).abs() < 1.5, "{pixel:?} where {blue} {green} should be, level {level} of {place:?}");
                }
            }
        }
        assert!(eyes.part(&whole, (512, 256), [100, 50, 612, 306], [700, 0, 900, 40], 1, true).unwrap().is_none(), "nothing of it lies there");
    }

    fn drawn_on(eyes: &Eyes, width: u32, height: u32, pixels: &[u8]) -> ID3D11Texture2D {
        use windows::Win32::Graphics::Dxgi::Common::*;
        let mut whole = None;
        let first = D3D11_SUBRESOURCE_DATA { pSysMem: pixels.as_ptr() as _, SysMemPitch: width * 4, SysMemSlicePitch: 0 };
        let about = D3D11_TEXTURE2D_DESC { Width: width, Height: height, MipLevels: 1, ArraySize: 1, Format: DXGI_FORMAT_B8G8R8A8_UNORM, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 }, BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32, ..Default::default() };
        unsafe { eyes.device.CreateTexture2D(&about, Some(&first), Some(&mut whole)) }.unwrap();
        whole.unwrap()
    }

    /// A window of another program is put behind clear glass and moved about. Shows a small window for some seconds.
    #[test]
    #[ignore]
    fn clear_glass_follows_a_real_window() {
        use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
        use windows::core::w;
        let time = || unsafe {
            let [mut a, mut b, mut kernel, mut user] = [FILETIME::default(); 4];
            _ = GetProcessTimes(GetCurrentProcess(), &mut a, &mut b, &mut kernel, &mut user);
            [kernel, user].iter().map(|t| ((t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64) as f64 / 10_000.0).sum::<f64>()
        };
        // The screen may be scaled, and Glimt itself counts in its real pixels.
        unsafe { windows::Win32::UI::HiDpi::SetThreadDpiAwarenessContext(windows::Win32::UI::HiDpi::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
        let script = "Add-Type -AssemblyName System.Windows.Forms; $f = New-Object Windows.Forms.Form; $f.Text = 'GlimtGlassTest'; $f.FormBorderStyle = 'None'; $f.StartPosition = 'Manual'; $f.Left = 200; $f.Top = 200; $f.Width = 900; $f.Height = 300; $f.BackColor = 'Black'; $f.TopMost = $true; $p = New-Object Windows.Forms.Panel; $p.BackColor = 'White'; $p.Left = 400; $p.Width = 100; $p.Height = 300; $f.Controls.Add($p); $t = New-Object Windows.Forms.Timer; $t.Interval = 20000; $t.Add_Tick({ $f.Close() }); $t.Start(); [void]$f.ShowDialog()";
        let mut other = std::process::Command::new("powershell").args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", script]).spawn().unwrap();
        let window = (0..100).find_map(|_| unsafe {
            std::thread::sleep(Duration::from_millis(100));
            FindWindowW(None, w!("GlimtGlassTest")).ok()
        }).expect("the other window");
        std::thread::sleep(Duration::from_millis(500));
        let place = [300, 380, 1000, 480];
        let screen = unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) };
        let own = unsafe {
            let own = CreateWindowExW(WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT, w!("Static"), None, WS_POPUP, place[0], place[1], 700, 100, None, None, None, None).unwrap();
            _ = SetLayeredWindowAttributes(own, COLORREF(0), 1, LWA_ALPHA);
            _ = ShowWindow(own, SW_SHOWNOACTIVATE);
            _ = SetWindowPos(own, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            own
        };
        let mut glass = Glass::default();
        glass.look(vec![(7, own.0 as isize, place, 3, false)], screen, &Some(Arc::new(Backdrop::new(plain(960, 540, [90, 60, 30, 255])))), true, || {});
        // Where the white stripe is in the picture, in pixels of the screen.
        let stripe = |p: &Piece| {
            let from = (p.picture.height / 2 * p.picture.width * 4) as usize;
            let row: Vec<u32> = p.picture.pixels[from..from + p.picture.width as usize * 4].chunks(4).map(|c| c[1] as u32).collect();
            let bright: Vec<usize> = (0..row.len()).filter(|i| row[*i] > 170).collect();
            (!bright.is_empty()).then(|| p.fine.unwrap()[0] + bright.iter().sum::<usize>() as i32 / bright.len() as i32 * FINE)
        };
        let wait = |glass: &Glass, wanted: i32| {
            let began = Instant::now();
            let mut last = None;
            while began.elapsed() < Duration::from_secs(3) {
                for piece in glass.take() {
                    last = stripe(&piece).or(last);
                }
                if last.is_some_and(|at| (at - wanted).abs() <= 6) {
                    return Some(began.elapsed().as_millis());
                }
                std::thread::sleep(Duration::from_millis(1));
            }
            println!("last seen at {last:?}, wanted {wanted}");
            None
        };
        let mut r = RECT::default();
        _ = unsafe { GetWindowRect(window, &mut r) };
        let middle = (r.right - r.left) / 2; // of the stripe, whatever size the other program thinks it has
        let first = wait(&glass, r.left + middle);
        let mut delays = vec![];
        for step in 1..=20 {
            _ = unsafe { SetWindowPos(window, None, r.left + step * 8, r.top, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE) };
            delays.push(wait(&glass, r.left + step * 8 + middle));
        }
        // All still, and then moved all the time.
        _ = unsafe { SetWindowPos(window, None, r.left, r.top, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE) }; // so that it covers all of the place, or what moves behind it would count
        let mut costs = vec![];
        for moves in [false, true] {
            std::thread::sleep(Duration::from_millis(800));
            let (from, mut pieces) = (time(), 0);
            let began = Instant::now();
            for turn in 0.. {
                if began.elapsed() > Duration::from_secs(3) {
                    break;
                }
                pieces += glass.take().len();
                if moves {
                    _ = unsafe { SetWindowPos(window, None, r.left - turn % 40, r.top, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE) };
                }
                std::thread::sleep(Duration::from_millis(4));
            }
            costs.push((moves, time() - from, pieces));
        }
        _ = unsafe { DestroyWindow(own) };
        _ = other.kill();
        println!("first after {first:?} ms, then {delays:?} ms");
        costs.iter().for_each(|(moves, ms, pieces)| println!("moving {moves}: {ms:.0} ms of work in 3 s, {pieces} pictures"));
        assert!(first.is_some() && delays.iter().all(Option::is_some));
        assert!(costs[0].2 <= 3, "nothing is made while all is still: {}", costs[0].2);
    }

    /// Which programs the glass of the dock would show on this computer, by their names only.
    #[test]
    #[ignore]
    fn who_is_seen() {
        let place = unsafe { [GetSystemMetrics(SM_CXSCREEN) / 4, GetSystemMetrics(SM_CYSCREEN) - 150, GetSystemMetrics(SM_CXSCREEN) * 3 / 4, GetSystemMetrics(SM_CYSCREEN)] };
        for layer in layers(&[place]).into_iter().filter(|l| l.foreign) {
            println!("{:?} {:?}", crate::shell::program_behind(unsafe {
                let mut process = 0;
                GetWindowThreadProcessId(HWND(layer.window as _), Some(&mut process));
                process
            }).and_then(|p| p.rsplit('\\').next().map(String::from)), layer.place);
        }
    }

    /// What it costs on this computer, with the windows that are open. Says only numbers.
    #[test]
    #[ignore]
    fn costs() {
        use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
        let time = || unsafe {
            let [mut a, mut b, mut kernel, mut user] = [FILETIME::default(); 4];
            _ = GetProcessTimes(GetCurrentProcess(), &mut a, &mut b, &mut kernel, &mut user);
            [kernel, user].iter().map(|t| ((t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64) as f64 / 10_000.0).sum::<f64>()
        };
        let memory = || unsafe {
            use windows::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
            let mut about = PROCESS_MEMORY_COUNTERS::default();
            _ = GetProcessMemoryInfo(GetCurrentProcess(), &mut about, size_of::<PROCESS_MEMORY_COUNTERS>() as u32);
            about.PagefileUsage / (1 << 20)
        };
        println!("{} MB before", memory());
        let screen = unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) };
        println!("{} windows", layers(&[[0, 0, screen.0, screen.1]]).iter().filter(|l| l.foreign).count());
        // A window of its own that can hardly be seen, so that the whole way is tried: in the pile, under it, and back with a picture.
        unsafe {
            use windows::core::w;
            let place = [screen.0 / 2, screen.1 / 2, screen.0 / 2 + 200, screen.1 / 2 + 80];
            let own = CreateWindowExW(WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT, w!("Static"), None, WS_POPUP, place[0], place[1], 200, 80, None, None, None, None).unwrap();
            _ = SetLayeredWindowAttributes(own, COLORREF(0), 1, LWA_ALPHA);
            _ = ShowWindow(own, SW_SHOWNOACTIVATE);
            let mut glass = Glass::default();
            glass.look(vec![(7, own.0 as isize, place, 0, false)], screen, &Some(Arc::new(Backdrop::new(plain(320, 180, [90, 60, 30, 255])))), true, || {});
            std::thread::sleep(Duration::from_millis(1500));
            glass.take(); // the wallpaper, before there was a picture of the window
            std::thread::sleep(Duration::from_millis(1000));
            let pieces = glass.take();
            _ = DestroyWindow(own);
            let lights: Vec<u8> = pieces.iter().flat_map(|p| p.picture.pixels.chunks(4).map(|c| c[1])).collect();
            println!("{} pieces through a window, green from {:?} to {:?}", pieces.len(), lights.iter().min(), lights.iter().max());
            assert!(pieces.iter().all(|p| p.surface == 7));
        }
        let middle = [screen.0 / 4, screen.1 - 600, screen.0 * 3 / 4, screen.1 - 500];
        for (name, size) in [("soft", (320, 180)), ("sharp", (960, 540))] {
            for (what, moves, place) in [("parked", false, middle), ("moving", true, middle), ("nothing", false, [-900, -900, -800, -800])] {
                let wallpaper = Some(Arc::new(Backdrop::new(plain(size.0, size.1, [90, 60, 30, 255]))));
                let (mut glass, told) = (Glass::default(), Arc::new(AtomicU32::new(0)));
                let heard = told.clone();
                glass.look(vec![(0, 0, place, 0, false)], screen, &wallpaper, true, move || _ = heard.fetch_add(1, Ordering::Relaxed));
                std::thread::sleep(Duration::from_secs(2));
                let (from, mut pieces) = (time(), 0);
                for turn in 0..400 {
                    pieces += glass.take().len();
                    if moves && turn % 5 == 0 {
                        glass.look(vec![(0, 0, place.map(|n| n + turn % 100), 0, false)], screen, &wallpaper, true, || {});
                    }
                    std::thread::sleep(Duration::from_millis(20));
                }
                println!("{name} {what}: {} MB, {:.0} ms in 8 s, told {} times, {pieces} pieces", memory(), time() - from, told.load(Ordering::Relaxed));
                glass.look(vec![], screen, &wallpaper, true, || {});
                std::thread::sleep(Duration::from_millis(600));
            }
        }
    }
}
