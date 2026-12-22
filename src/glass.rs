//! What the windows of other programs look like behind the glass of Glimt. Pictures of them live in memory for a moment, and go nowhere.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};
use windows::Graphics::Capture::*;
use windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
use windows::Graphics::DirectX::DirectXPixelFormat;
use windows::Graphics::SizeInt32;
use windows::Security::Authorization::AppCapabilityAccess::AppCapabilityAccessStatus;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_HARDWARE;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute};
use windows::Win32::Graphics::Dxgi::IDXGIDevice;
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
use windows::Win32::System::WinRT::Direct3D11::{CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess};
use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, Interface, Result, factory};

use crate::draw::{Backdrop, Picture, blur};

/// Milliseconds between two looks when a window lies there, and when none does.
const OFTEN: u32 = 100;
const SELDOM: u32 = 400;
/// Windows further down are hardly seen.
const DEEPEST: usize = 3;
/// How much the soft and the sharp backdrop are blurred, as in `Backdrop::new`.
const BLURS: [usize; 2] = [6, 1];

/// A surface of Glimt with glass: its number, its window, and where it lies on the screen.
pub type Place = (usize, isize, [i32; 4]);

/// A finished piece of the soft or the sharp backdrop.
pub struct Piece {
    pub surface: usize,
    pub sharp: bool,
    pub at: (u32, u32),
    pub picture: Picture,
}

#[derive(Default)]
struct Wish {
    places: Vec<Place>,
    screen: (i32, i32),
    wallpaper: Option<Arc<Backdrop>>,
}

#[derive(Default)]
struct Shared {
    wish: Mutex<Wish>,
    changed: Condvar,
    /// Nothing new is made before Glimt has taken what is here, so a slow painter is never asked for more than it can do.
    done: Mutex<Vec<Piece>>,
    /// See `Glass::took`.
    pace: AtomicU32,
}

#[derive(Default)]
pub struct Glass {
    shared: Arc<Shared>,
    started: bool,
}

impl Glass {
    /// What there is to look behind from now on. Without places the worker sleeps until there is one.
    pub fn look(&mut self, places: Vec<Place>, screen: (i32, i32), wallpaper: &Option<Arc<Backdrop>>, tell: impl Fn() + Send + 'static) {
        let mut wish = self.shared.wish.lock().unwrap();
        if places.is_empty() && wish.places.is_empty() || places == wish.places && screen == wish.screen && same(&wish.wallpaper, wallpaper) {
            return;
        }
        *wish = Wish { places, screen, wallpaper: wallpaper.clone() };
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

    /// How long it took to paint what came. At most a tenth of the time goes to it.
    pub fn took(&self, time: Duration) {
        self.shared.pace.store(time.as_millis().min(100) as u32 * 10, Ordering::Relaxed);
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
    if !GraphicsCaptureAccess::RequestAccessAsync(GraphicsCaptureAccessKind::Borderless).and_then(|asked| asked.join()).is_ok_and(|said| said == AppCapabilityAccessStatus::Allowed) {
        return;
    }
    let mut eyes: Option<Eyes> = None;
    let mut before: HashMap<(usize, bool), ((u32, u32), Vec<u8>)> = HashMap::new();
    let (mut seen_last, mut base) = (Instant::now(), None);
    loop {
        let (places, screen, wallpaper) = {
            let mut wish = shared.wish.lock().unwrap();
            while wish.places.is_empty() {
                // The graphics card gets its memory back.
                (eyes, base) = (None, None);
                before.clear();
                wish = shared.changed.wait(wish).unwrap();
            }
            (wish.places.clone(), wish.screen, wish.wallpaper.clone())
        };
        let began = Instant::now();
        if !same(&base, &wallpaper) {
            before.clear();
            base = wallpaper.clone();
        }
        let layers = layers();
        let behind: Vec<(usize, [i32; 4], Vec<Layer>)> = places.iter().map(|(surface, window, place)| (*surface, *place, under(&layers, *window, *place))).collect();
        let wanted: HashSet<isize> = behind.iter().flat_map(|b| b.2.iter().map(|l| l.window)).collect();
        if !wanted.is_empty() {
            seen_last = Instant::now();
        } else if seen_last.elapsed() > Duration::from_secs(20) {
            eyes = None;
        }
        if let Some(wallpaper) = &wallpaper && shared.done.lock().unwrap().is_empty() {
            if !wanted.is_empty() && eyes.is_none() {
                eyes = Eyes::new().ok();
            }
            if let Some(eyes) = &mut eyes {
                eyes.see(&wanted, [screen.0 as u32 / wallpaper.soft.width.max(1), wallpaper.sharp.as_ref().map_or(0, |s| screen.0 as u32 / s.width.max(1))]);
            }
            let mut pieces = vec![];
            before.retain(|key, _| behind.iter().any(|b| b.0 == key.0));
            for (surface, place, layers) in &behind {
                for (sharp, base) in [(false, Some(&wallpaper.soft)), (true, wallpaper.sharp.as_ref())] {
                    let Some(base) = base else { continue };
                    let seen: Vec<(&Picture, [i32; 4])> = layers.iter().rev().filter_map(|l| Some((eyes.as_ref()?.pictures.get(&l.window)?.get(sharp as usize)?, l.place))).collect();
                    let key = (*surface, sharp);
                    let (at, picture) = compose(base, screen, *place, &seen, BLURS[sharp as usize]);
                    if before.get(&key).is_some_and(|b| b.0 == at && alike(&b.1, &picture.pixels)) {
                        continue;
                    }
                    // The first one is sent even if nothing lies there: Glimt can have an old picture of that place.
                    before.insert(key, (at, picture.pixels.clone()));
                    pieces.push(Piece { surface: *surface, sharp, at, picture });
                }
            }
            if !pieces.is_empty() {
                *shared.done.lock().unwrap() = pieces;
                tell();
            }
        }
        let pause = if wanted.is_empty() { SELDOM } else { OFTEN.max(shared.pace.load(Ordering::Relaxed)) };
        let wish = shared.wish.lock().unwrap();
        if wish.places == places {
            _ = shared.changed.wait_timeout(wish, Duration::from_millis(pause as u64).saturating_sub(began.elapsed()));
        } else {
            drop(wish);
            std::thread::sleep(Duration::from_millis(30)); // something moves
        }
    }
}

/// Smaller differences are not worth painting for.
fn alike(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a.abs_diff(*b) <= 3)
}

// ---------- which windows ----------

#[derive(Clone, Copy, PartialEq, Debug)]
struct Layer {
    window: isize,
    place: [i32; 4],
    /// Of another program. Those of Glimt only tell where in the pile they lie.
    foreign: bool,
}

/// Every window that can be seen, from the top of the pile to the desktop.
fn layers() -> Vec<Layer> {
    unsafe extern "system" fn each(window: HWND, out: LPARAM) -> BOOL {
        let out = unsafe { &mut *(out.0 as *mut Vec<Layer>) };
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
            let (mut cloaked, mut r, mut hidden) = (0u32, RECT::default(), 0u32);
            _ = DwmGetWindowAttribute(window, DWMWA_CLOAKED, &mut cloaked as *mut _ as _, 4);
            _ = GetWindowDisplayAffinity(window, &mut hidden); // a program that wants nobody to take its picture
            let through = GetWindowLongPtrW(window, GWL_EXSTYLE) as u32 & WS_EX_TRANSPARENT.0 != 0;
            if foreign && (cloaked != 0 || hidden != 0 || through) || DwmGetWindowAttribute(window, DWMWA_EXTENDED_FRAME_BOUNDS, &mut r as *mut _ as _, size_of::<RECT>() as u32).is_err() {
                return true.into();
            }
            out.push(Layer { window: window.0 as isize, place: [r.left, r.top, r.right, r.bottom], foreign });
        }
        true.into()
    }
    let mut out: Vec<Layer> = vec![];
    _ = unsafe { EnumWindows(Some(each), LPARAM(&mut out as *mut _ as isize)) };
    out
}

/// The ones that show through a surface, the nearest first.
fn under(layers: &[Layer], surface: isize, place: [i32; 4]) -> Vec<Layer> {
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

struct Eyes {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    maker: IDirect3DDevice,
    looks: HashMap<isize, Looking>,
    /// The latest picture of each, soft and sharp.
    pictures: HashMap<isize, Vec<Picture>>,
    /// Those that cannot be looked at.
    refused: HashSet<isize>,
}

struct Looking {
    pool: Direct3D11CaptureFramePool,
    session: GraphicsCaptureSession,
    size: (i32, i32),
}

impl Drop for Looking {
    fn drop(&mut self) {
        _ = self.session.Close();
        _ = self.pool.Close();
    }
}

impl Eyes {
    fn new() -> Result<Eyes> {
        unsafe {
            let (mut device, mut context) = (None, None);
            D3D11CreateDevice(None, D3D_DRIVER_TYPE_HARDWARE, HMODULE::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_PREVENT_INTERNAL_THREADING_OPTIMIZATIONS, None, D3D11_SDK_VERSION, Some(&mut device), None, Some(&mut context))?;
            let device: ID3D11Device = device.unwrap();
            let maker = CreateDirect3D11DeviceFromDXGIDevice(&device.cast::<IDXGIDevice>()?)?.cast()?;
            Ok(Eyes { device, context: context.unwrap(), maker, looks: HashMap::new(), pictures: HashMap::new(), refused: HashSet::new() })
        }
    }

    /// `steps` is how many pixels of the screen there are to one of the soft and of the sharp backdrop, 0 for one that is not needed.
    fn see(&mut self, wanted: &HashSet<isize>, steps: [u32; 2]) {
        self.looks.retain(|window, _| wanted.contains(window));
        self.pictures.retain(|window, _| wanted.contains(window));
        for &window in wanted {
            if !self.looks.contains_key(&window) && !self.refused.contains(&window) {
                match self.begin(window) {
                    Ok(look) => _ = self.looks.insert(window, look),
                    Err(_) => _ = self.refused.insert(window),
                }
            }
            if let Some(Ok(Some(pictures))) = self.looks.get_mut(&window).map(|look| look.next(&self.device, &self.context, &self.maker, steps)) {
                self.pictures.insert(window, pictures);
            }
        }
    }

    fn begin(&self, window: isize) -> Result<Looking> {
        let item: GraphicsCaptureItem = unsafe { factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()?.CreateForWindow(HWND(window as _))? };
        let size = item.Size()?;
        // With a single picture Windows makes the next one only when this one has been given back, so it never works for nothing.
        let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(&self.maker, DirectXPixelFormat::B8G8R8A8UIntNormalized, 1, size)?;
        let session = pool.CreateCaptureSession(&item)?;
        let look = Looking { pool, session, size: (size.Width, size.Height) };
        look.session.SetIsBorderRequired(false)?;
        look.session.SetIsCursorCaptureEnabled(false)?;
        look.session.StartCapture()?;
        Ok(look)
    }
}

impl Looking {
    /// The next picture, if the window has changed.
    fn next(&mut self, device: &ID3D11Device, context: &ID3D11DeviceContext, maker: &IDirect3DDevice, steps: [u32; 2]) -> Result<Option<Vec<Picture>>> {
        let Ok(frame) = self.pool.TryGetNextFrame() else { return Ok(None) };
        let now = frame.ContentSize()?;
        let pictures = small(&frame, now, device, context, steps);
        frame.Close()?;
        if (now.Width, now.Height) != self.size && now.Width > 0 && now.Height > 0 {
            self.size = (now.Width, now.Height);
            self.pool.Recreate(maker, DirectXPixelFormat::B8G8R8A8UIntNormalized, 1, now)?;
        }
        pictures.map(Some)
    }
}

/// The graphics card makes the picture smaller, so only a few pixels have to be fetched from it.
fn small(frame: &Direct3D11CaptureFrame, now: SizeInt32, device: &ID3D11Device, context: &ID3D11DeviceContext, steps: [u32; 2]) -> Result<Vec<Picture>> {
    unsafe {
        let from: ID3D11Texture2D = frame.Surface()?.cast::<IDirect3DDxgiInterfaceAccess>()?.GetInterface()?;
        let mut about = D3D11_TEXTURE2D_DESC::default();
        from.GetDesc(&mut about);
        let deepest = about.Width.max(about.Height).max(1).ilog2();
        let (mut all, mut view) = (None, None);
        device.CreateTexture2D(&D3D11_TEXTURE2D_DESC { MipLevels: 0, Usage: D3D11_USAGE_DEFAULT, BindFlags: (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32, CPUAccessFlags: 0, MiscFlags: D3D11_RESOURCE_MISC_GENERATE_MIPS.0 as u32, ..about }, None, Some(&mut all))?;
        let all: ID3D11Texture2D = all.unwrap();
        context.CopySubresourceRegion(&all, 0, 0, 0, 0, &from, 0, None);
        device.CreateShaderResourceView(&all, None, Some(&mut view))?;
        context.GenerateMips(view.as_ref().unwrap());
        let mut pictures = vec![];
        for step in steps.into_iter().filter(|step| *step > 0) {
            let level = step.ilog2().min(deepest);
            let (wide, high) = ((about.Width >> level).max(1), (about.Height >> level).max(1));
            let mut near = None;
            device.CreateTexture2D(&D3D11_TEXTURE2D_DESC { Width: wide, Height: high, MipLevels: 1, Usage: D3D11_USAGE_STAGING, BindFlags: 0, CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32, MiscFlags: 0, ..about }, None, Some(&mut near))?;
            let near: ID3D11Texture2D = near.unwrap();
            context.CopySubresourceRegion(&near, 0, 0, 0, 0, &all, level, None);
            let mut map = D3D11_MAPPED_SUBRESOURCE::default();
            context.Map(&near, 0, D3D11_MAP_READ, 0, Some(&mut map))?;
            // The window can have become smaller than the picture it is drawn in.
            let (w, h) = (((now.Width.max(1) as u32) >> level).clamp(1, wide), ((now.Height.max(1) as u32) >> level).clamp(1, high));
            let mut pixels = Vec::with_capacity((w * h * 4) as usize);
            for row in 0..h as usize {
                pixels.extend_from_slice(std::slice::from_raw_parts((map.pData as *const u8).add(row * map.RowPitch as usize), w as usize * 4));
            }
            context.Unmap(&near, 0);
            pictures.push(Picture { width: w, height: h, pixels });
        }
        Ok(pictures)
    }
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
    let (edge, more) = (2, 3 * soft as i32 + 2);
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
        Some(Piece { surface: 0, sharp, at, picture })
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
        println!("{} windows", layers().iter().filter(|l| l.foreign).count());
        // A window of its own that can hardly be seen, so that the whole way is tried: in the pile, under it, and back with a picture.
        unsafe {
            use windows::core::w;
            let place = [screen.0 / 2, screen.1 / 2, screen.0 / 2 + 200, screen.1 / 2 + 80];
            let own = CreateWindowExW(WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT, w!("Static"), None, WS_POPUP, place[0], place[1], 200, 80, None, None, None, None).unwrap();
            _ = SetLayeredWindowAttributes(own, COLORREF(0), 1, LWA_ALPHA);
            _ = ShowWindow(own, SW_SHOWNOACTIVATE);
            let mut glass = Glass::default();
            glass.look(vec![(7, own.0 as isize, place)], screen, &Some(Arc::new(Backdrop::new(plain(320, 180, [90, 60, 30, 255])))), || {});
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
                glass.look(vec![(0, 0, place)], screen, &wallpaper, move || _ = heard.fetch_add(1, Ordering::Relaxed));
                std::thread::sleep(Duration::from_secs(2));
                let (from, mut pieces) = (time(), 0);
                for turn in 0..400 {
                    pieces += glass.take().len();
                    if moves && turn % 5 == 0 {
                        glass.look(vec![(0, 0, place.map(|n| n + turn % 100))], screen, &wallpaper, || {});
                    }
                    std::thread::sleep(Duration::from_millis(20));
                }
                println!("{name} {what}: {} MB, {:.0} ms in 8 s, told {} times, {pieces} pieces", memory(), time() - from, told.load(Ordering::Relaxed));
                glass.look(vec![], screen, &wallpaper, || {});
                std::thread::sleep(Duration::from_millis(600));
            }
        }
    }
}
