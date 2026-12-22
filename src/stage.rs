//! The three-dimensional looks of Glimt's Alt+Tab: windows that stand in a room in front of the blurred wallpaper.
//! The keys and the choice stay in `switch.rs`. This only shows them, and whenever it cannot, the grid is shown instead.
//! Pictures of windows live in the graphics card while it is open, and go nowhere. The thread never panics: that would end Glimt.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use windows::Graphics::Capture::*;
use windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
use windows::Graphics::DirectX::DirectXPixelFormat;
use windows::Security::Authorization::AppCapabilityAccess::AppCapabilityAccessStatus;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct3D::{D3D_DRIVER_TYPE_HARDWARE, D3D_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP};
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::DirectComposition::*;
use windows::Win32::Graphics::Dwm::DwmFlush;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::Graphics::Gdi::{MONITOR_DEFAULTTONEAREST, MonitorFromPoint};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
use windows::Win32::System::SystemInformation::GetTickCount;
use windows::Win32::System::WinRT::Direct3D11::{CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess};
use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{Interface, Result, factory};

use crate::draw::Backdrop;
use crate::logic::{self, Feel, Spring};

// ---------- the looks: numbers only, no graphics ----------

pub const LOOKS: usize = 4;
pub const NAMES: [&str; LOOKS] = ["Rutnät", "Omlopp", "Solfjäder", "Kaskad"];
pub const ORBIT: usize = 1;
pub const FAN: usize = 2;
pub const CASCADE: usize = 3;
/// How the windows fly home: quickly, and never past their place.
pub const LAND: Feel = (520.0, 46.0);

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Pose {
    pub at: [f32; 3],
    pub size: [f32; 2],
    pub roll: f32,
    pub yaw: f32,
    pub light: f32,
    pub clear: f32,
}

/// A window as the formulas need it.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Seat {
    pub slot: f32,
    pub shape: (f32, f32),
    pub home: Option<[i32; 4]>,
    /// How much of its picture has come, 0 to 1.
    pub pictured: f32,
}

/// Everything else that decides where the cards are.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Scene {
    pub look: usize,
    pub count: f32,
    pub glide: f32,
    pub open: f32,
    pub top: usize,
    pub area: [i32; 4],
}

impl Scene {
    pub fn stage(&self) -> (f32, f32) {
        ((self.area[2] - self.area[0]).max(1) as f32, (self.area[3] - self.area[1]).max(1) as f32)
    }
}

/// A card to draw: which window, where, how much it is the chosen one, and how far it has lifted off.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Placed {
    pub i: usize,
    pub pose: Pose,
    pub chosen: f32,
    pub lifted: f32,
}

/// The largest 16:9 area in the stage. All lengths are in it.
pub fn inner((wide, high): (f32, f32)) -> (f32, f32) {
    let h = high.min(wide * 9.0 / 16.0);
    (h * 16.0 / 9.0, h)
}

fn eye(stage: (f32, f32)) -> f32 {
    2.2 * inner(stage).1
}

pub fn bump(d: f32) -> f32 {
    let a = (1.0 - d.abs()).clamp(0.0, 1.0);
    a * a * (3.0 - 2.0 * a)
}

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The window's own shape as large as fits the box, never larger than it really is.
fn fit((wide, high): (f32, f32), (bw, bh): (f32, f32)) -> [f32; 2] {
    let k = (bw / wide.max(1.0)).min(bh / high.max(1.0)).min(1.0);
    [wide * k, high * k]
}

/// How far card `slot` is from where the eye is, wrapped as the look wants.
pub fn offset(look: usize, count: f32, slot: f32, glide: f32) -> f32 {
    let (d, n) = (slot - glide, count.max(1.0));
    match look {
        ORBIT => d - n * ((d - n / 2.0) / n).ceil(),
        CASCADE => d - n * ((d + 0.5) / n).floor(),
        _ => d,
    }
}

pub fn pose(look: usize, count: f32, d: f32, shape: (f32, f32), stage: (f32, f32)) -> Pose {
    use std::f32::consts::PI;
    let ((w, h), n, near) = (inner(stage), count.max(1.0), bump(d));
    let front = (0.435 * w, 0.46 * h);
    let between = |(sw, sh): (f32, f32)| (sw + (front.0 - sw) * near, sh + (front.1 - sh) * near);
    match look {
        ORBIT => {
            // The ring opens beside the chosen one when there are many, so its neighbours always stand 28 degrees away.
            let gap = if n > 360.0 / 28.0 { ((28.0 * n - 360.0) / (n - 2.0)).to_radians() } else { 0.0 };
            let phi = gap * d.clamp(-1.0, 1.0) + (2.0 * PI - 2.0 * gap) * d / n;
            let small = (w * (1.9 / n).clamp(0.16, 0.30), h * (2.1 / n).clamp(0.18, 0.32));
            // Few windows make a shallow ring, or the ones behind would be too small to tell apart.
            let deep = (0.2 + 0.11 * n).min(1.0);
            let back = (1.0 - phi.cos()) / 2.0 * deep;
            let (far, z) = (0.9 * h * (1.0 - phi.cos()), 0.9 * h * (1.0 - phi.cos()) * deep);
            // Brought nearer along the line of sight: it stays where it was on the screen and only grows.
            let k = (eye(stage) + z) / (eye(stage) + far);
            Pose { at: [0.50 * w * phi.sin() * k, (0.23 * h - 0.37 * h * phi.cos()) * k, z], size: fit(shape, between(small)), roll: 0.0, yaw: 0.30 * phi.sin(), light: (1.0 - 0.45 * back) * (0.82 + 0.18 * near), clear: 1.0 }
        }
        FAN => {
            let alpha = 42f32.to_radians() * d / (d.abs() + 1.5);
            let r = 1.17 * h + 0.08 * h * near;
            let at = [r * alpha.sin(), -1.25 * h + r * alpha.cos(), 0.9 * h * d.abs() / (d.abs() + 6.0)];
            Pose { at, size: fit(shape, between((0.30 * w, 0.32 * h))), roll: -alpha, yaw: 0.0, light: (1.0 - 0.09 * d.abs()).max(0.45), clear: 1.0 }
        }
        _ => {
            let (e, z) = if d >= 0.0 {
                let e = 10.0 * d / (d + 10.0);
                (e, 0.42 * h * e)
            } else {
                (d, 0.9 * h * d)
            };
            let size = fit(shape, front);
            // Those behind hang by their upper left corner, where the name is, so that a narrow one does not vanish behind a wide one.
            let hang = d.clamp(0.0, 1.0);
            let at = [-0.10 * w + 0.085 * w * e - (front.0 - size[0]) / 2.0 * hang, -0.10 * h + 0.14 * h * e + (front.1 - size[1]) / 2.0 * hang, z];
            let clear = smooth(-0.5, -0.1, d) * (1.0 - smooth(n - 0.9, n - 0.5, d));
            Pose { at, size, roll: 0.0, yaw: 0.0, light: 1.0 - 0.5 * z.max(0.0) / (2.96 * h), clear }
        }
    }
}

/// Where the glide is going. It is never taken modulo the number of windows, so that steps add up.
pub fn aim(look: usize, count: usize, goal: f32, chosen: usize) -> f32 {
    if look == FAN || count == 0 {
        return chosen as f32;
    }
    let (n, k) = (count as f32, chosen as f32 - goal);
    goal + k - n * ((k - n / 2.0) / n).ceil()
}

/// Over the real window, or where there is none: a faded small card where it will stand.
pub fn home(seat: &Seat, area: [i32; 4], pose: &Pose) -> Pose {
    let Some([left, top, right, bottom]) = seat.home else {
        return Pose { size: [pose.size[0] * 0.7, pose.size[1] * 0.7], clear: 0.0, ..*pose };
    };
    let middle = |a: i32, b: i32| (a as f32 + b as f32) / 2.0;
    let at = [middle(left, right) - middle(area[0], area[2]), middle(area[1], area[3]) - middle(top, bottom), 0.0];
    Pose { at, size: [(right - left) as f32, (bottom - top) as f32], roll: 0.0, yaw: 0.0, light: 1.0, clear: seat.pictured }
}

/// How far a card has lifted off. The chosen one leaves first, the far ones a moment later.
pub fn opened(open: f32, d: f32) -> f32 {
    (1.25 * open - 0.25 * d.abs().min(4.0) / 4.0).clamp(0.0, 1.0)
}

pub fn between(home: &Pose, pose: &Pose, t: f32) -> Pose {
    let l = |a: f32, b: f32| a * (1.0 - t) + b * t;
    let at = [l(home.at[0], pose.at[0]), l(home.at[1], pose.at[1]), l(home.at[2], pose.at[2])];
    Pose { at, size: [l(home.size[0], pose.size[0]), l(home.size[1], pose.size[1])], roll: l(home.roll, pose.roll), yaw: l(home.yaw, pose.yaw), light: l(home.light, pose.light), clear: l(home.clear, pose.clear) }
}

/// The ways the width and the height of a card point.
fn sides(pose: &Pose) -> ([f32; 3], [f32; 3]) {
    let ((rs, rc), (ys, yc)) = (pose.roll.sin_cos(), pose.yaw.sin_cos());
    ([rc * yc, rs * yc, ys], [-rs, rc, 0.0])
}

/// Upper left, upper right, lower left, lower right, in pixels from the upper left corner of the stage.
pub fn corners(pose: &Pose, stage: (f32, f32)) -> [(f32, f32); 4] {
    let ((right, up), far) = (sides(pose), eye(stage));
    [(-1.0, 1.0), (1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)].map(|(x, y)| {
        let p: [f32; 3] = std::array::from_fn(|i| pose.at[i] + right[i] * x * pose.size[0] / 2.0 + up[i] * y * pose.size[1] / 2.0);
        let s = far / (far + p[2]).max(1.0);
        (stage.0 / 2.0 + p[0] * s, stage.1 / 2.0 - p[1] * s)
    })
}

/// What to draw, the furthest first.
pub fn arrange(scene: &Scene, seats: &[Seat]) -> Vec<Placed> {
    let (stage, h) = (scene.stage(), inner(scene.stage()).1);
    let mut all: Vec<(f32, Placed)> = seats.iter().enumerate().map(|(i, seat)| {
        let d = offset(scene.look, scene.count, seat.slot, scene.glide);
        let goal = pose(scene.look, scene.count, d, seat.shape, stage);
        let t = opened(scene.open, d);
        let mut now = between(&home(seat, scene.area, &goal), &goal, t);
        if i != scene.top {
            now.clear *= smooth(0.0, 0.25, t);
        }
        // It begins in the order of the desktop and ends in the order of the look.
        let rank = if i == scene.top { 0.0 } else { 1.0 + i as f32 };
        (goal.at[2] * t + rank * 0.02 * h * (1.0 - t), Placed { i, pose: now, chosen: bump(d), lifted: t })
    }).collect();
    all.sort_by(|a, b| b.0.total_cmp(&a.0));
    all.into_iter().map(|a| a.1).collect()
}

fn inside(corners: &[(f32, f32); 4], (x, y): (f32, f32)) -> bool {
    let [a, b, d, c] = *corners; // around it
    let side = |p: (f32, f32), q: (f32, f32)| (q.0 - p.0) * (y - p.1) - (q.1 - p.1) * (x - p.0);
    let all = [side(a, b), side(b, c), side(c, d), side(d, a)];
    all.iter().all(|s| *s >= 0.0) || all.iter().all(|s| *s <= 0.0)
}

/// The window whose card is on top at this point of the stage.
pub fn hit(scene: &Scene, seats: &[Seat], point: (f32, f32)) -> Option<usize> {
    arrange(scene, seats).iter().rev().find(|c| c.pose.clear >= 0.5 && inside(&corners(&c.pose, scene.stage()), point)).map(|c| c.i)
}

/// The middle of the pill with the title, on the screen.
pub fn pill(look: usize, area: [i32; 4]) -> (i32, i32) {
    let (w, h) = inner(((area[2] - area[0]) as f32, (area[3] - area[1]) as f32));
    let aside = if look == CASCADE { -0.10 * w } else { 0.0 };
    ((area[0] + area[2]) / 2 + aside as i32, (area[1] + area[3]) / 2 + (if look == ORBIT { 0.42 } else { 0.40 } * h) as i32)
}

// ---------- what the main thread says ----------

/// Posted to the main window with what has happened in WPARAM and the turn in LPARAM.
pub const NEWS: u32 = WM_APP + 27;
pub const READY: usize = 1;
pub const GONE: usize = 2;
pub const FAILED: usize = 3;

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Phase {
    #[default]
    Idle,
    Warm,
    Shown,
    Ending,
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Style {
    /// Corners of the cards, in units.
    pub round: f32,
    pub bevel: bool,
    pub rim: [f32; 3],
    /// A plain colour behind instead of the blurred wallpaper.
    pub flat: Option<[f32; 3]>,
    /// Pixels to a unit.
    pub unit: f32,
    pub wide_glow: bool,
}

#[derive(Clone, Default)]
pub struct Guest {
    pub window: isize,
    pub home: Option<[i32; 4]>,
    pub shape: (f32, f32),
    pub capture: bool,
    /// 96 x 96 premultiplied BGRA, or empty.
    pub icon: Arc<Vec<u8>>,
}

#[derive(Clone, Default)]
pub struct Wish {
    pub turn: u32,
    pub phase: Phase,
    pub look: usize,
    pub stage: isize,
    pub main: isize,
    pub area: [i32; 4],
    pub guests: Vec<Guest>,
    pub chosen: usize,
    pub goal: f32,
    /// In front on the real desktop when all are home; and the window to wait for in an ending, or 0.
    pub top: usize,
    pub target: isize,
    /// The ending has no flight: the chosen one has no place to land.
    pub stay: bool,
    pub pointed: Option<usize>,
    pub style: Style,
    pub backdrop: Option<Arc<Backdrop>>,
    pub pace: f32,
    /// A look is chosen, so the device is kept ready.
    pub keep: bool,
}

#[derive(Default)]
pub struct Shared {
    wish: Mutex<Wish>,
    changed: Condvar,
    version: AtomicU32,
    started: AtomicBool,
    ready: AtomicBool,
    broken: AtomicBool,
    lost: AtomicBool,
    pulse: AtomicU32,
    glide: AtomicU32,
    beat: AtomicU32,
    /// When the first picture of a window came, for the test by hand.
    #[cfg(test)]
    got: AtomicU32,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, Wish> {
        self.wish.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub fn set(&self, change: impl FnOnce(&mut Wish)) {
        let mut wish = self.lock();
        let was = wish.phase;
        change(&mut wish);
        if was == Phase::Idle && wish.phase != Phase::Idle {
            // The thread may have slept long, and is not stuck for that.
            self.pulse.store(unsafe { GetTickCount() }, Relaxed);
            self.glide.store(wish.goal.to_bits(), Relaxed);
        }
        self.version.fetch_add(1, Relaxed);
        drop(wish);
        self.changed.notify_all();
    }
}

#[cfg(not(test))]
pub fn shared() -> &'static Shared {
    static SHARED: std::sync::LazyLock<Shared> = std::sync::LazyLock::new(Default::default);
    &SHARED
}

/// Each test has its own.
#[cfg(test)]
pub fn shared() -> &'static Shared {
    thread_local!(static SHARED: &'static Shared = Box::leak(Default::default()));
    SHARED.with(|s| *s)
}

// Usable without a thread or a graphics card, for the test of the session.
#[cfg(test)]
thread_local!(pub static PRETEND: std::cell::Cell<bool> = const { std::cell::Cell::new(false) });

/// Changes the wish, and starts the thread the first time. Never in a test.
pub fn set(change: impl FnOnce(&mut Wish)) {
    let shared = shared();
    shared.set(change);
    if !cfg!(test) && shared.lock().keep && !shared.started.swap(true, Relaxed) {
        std::thread::spawn(move || work(shared));
    }
}

pub fn wish() -> Wish {
    shared().lock().clone()
}

/// Makes the device ahead of time, on the thread.
pub fn warm() {
    set(|w| w.keep = true);
}

pub fn usable() -> bool {
    #[cfg(test)]
    return PRETEND.get();
    #[cfg(not(test))]
    {
        let shared = shared();
        shared.ready.load(Relaxed) && !shared.broken.load(Relaxed) && unsafe { GetSystemMetrics(SM_REMOTESESSION) } == 0
    }
}

/// `hit` with the wish and the glide of this moment.
pub fn pointed_at((x, y): (i32, i32)) -> Option<usize> {
    let wish = wish();
    let seats: Vec<Seat> = wish.guests.iter().enumerate().map(|(i, g)| Seat { slot: i as f32, shape: g.shape, home: g.home, pictured: 1.0 }).collect();
    let glide = f32::from_bits(shared().glide.load(Relaxed));
    hit(&Scene { look: wish.look, count: seats.len() as f32, glide, open: 1.0, top: wish.top, area: wish.area }, &seats, (x as f32, y as f32))
}

/// The main thread lives.
pub fn beat() {
    shared().beat.store(unsafe { GetTickCount() }, Relaxed);
}

/// How long the thread has been silent, in milliseconds.
pub fn silent() -> u32 {
    if cfg!(test) {
        return 0;
    }
    let pulse = shared().pulse.load(Relaxed);
    unsafe { GetTickCount() }.wrapping_sub(pulse)
}

/// The thread gave up because main was away. Takes the flag.
pub fn lost() -> bool {
    shared().lost.swap(false, Relaxed)
}

/// No more looks in this run.
pub fn broken() {
    shared().broken.store(true, Relaxed);
}

// ---------- the graphics ----------

/// One card as the shader draws it.
pub struct Sheet {
    pub pose: Pose,
    pub chosen: f32,
    pub lifted: f32,
    /// How much of the picture shows over the plate.
    pub fresh: f32,
    pub picture: Option<ID3D11ShaderResourceView>,
    pub icon: Option<ID3D11ShaderResourceView>,
}

#[repr(C)]
struct Constants([[f32; 4]; 7]);

pub struct Gpu {
    pub device: ID3D11Device,
    pub context: ID3D11DeviceContext,
    maker: IDirect3DDevice,
    corners: ID3D11VertexShader,
    picture: ID3D11PixelShader,
    constants: ID3D11Buffer,
    sampler: ID3D11SamplerState,
    blend: ID3D11BlendState,
    both_sides: ID3D11RasterizerState,
}

fn missing() -> windows::core::Error {
    E_FAIL.into()
}

impl Gpu {
    /// Err without a real graphics card.
    pub fn new() -> Result<Gpu> {
        unsafe {
            let (mut device, mut context) = (None, None);
            D3D11CreateDevice(None, D3D_DRIVER_TYPE_HARDWARE, HMODULE::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT, None, D3D11_SDK_VERSION, Some(&mut device), None, Some(&mut context))?;
            let (device, context): (ID3D11Device, ID3D11DeviceContext) = (device.ok_or_else(missing)?, context.ok_or_else(missing)?);
            let dxgi: IDXGIDevice = device.cast()?;
            if dxgi.GetAdapter()?.cast::<IDXGIAdapter1>()?.GetDesc1()?.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0 {
                return Err(missing());
            }
            // The capture uses the device from its own threads.
            _ = context.cast::<ID3D11Multithread>()?.SetMultithreadProtected(true);
            let maker = CreateDirect3D11DeviceFromDXGIDevice(&dxgi)?.cast()?;
            let (mut corners, mut picture, mut constants, mut sampler, mut blend, mut both_sides) = (None, None, None, None, None, None);
            device.CreateVertexShader(include_bytes!(concat!(env!("OUT_DIR"), "/stage-corners")), None, Some(&mut corners))?;
            device.CreatePixelShader(include_bytes!(concat!(env!("OUT_DIR"), "/stage-picture")), None, Some(&mut picture))?;
            device.CreateBuffer(&D3D11_BUFFER_DESC { ByteWidth: size_of::<Constants>() as u32, Usage: D3D11_USAGE_DYNAMIC, BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32, CPUAccessFlags: D3D11_CPU_ACCESS_WRITE.0 as u32, ..Default::default() }, None, Some(&mut constants))?;
            let clamp = D3D11_TEXTURE_ADDRESS_CLAMP;
            device.CreateSamplerState(&D3D11_SAMPLER_DESC { Filter: D3D11_FILTER_ANISOTROPIC, AddressU: clamp, AddressV: clamp, AddressW: clamp, MaxAnisotropy: 8, ComparisonFunc: D3D11_COMPARISON_NEVER, MaxLOD: f32::MAX, ..Default::default() }, Some(&mut sampler))?;
            let mut over = D3D11_BLEND_DESC::default();
            over.RenderTarget[0] = D3D11_RENDER_TARGET_BLEND_DESC { BlendEnable: true.into(), SrcBlend: D3D11_BLEND_ONE, DestBlend: D3D11_BLEND_INV_SRC_ALPHA, BlendOp: D3D11_BLEND_OP_ADD, SrcBlendAlpha: D3D11_BLEND_ONE, DestBlendAlpha: D3D11_BLEND_INV_SRC_ALPHA, BlendOpAlpha: D3D11_BLEND_OP_ADD, RenderTargetWriteMask: D3D11_COLOR_WRITE_ENABLE_ALL.0 as u8 };
            device.CreateBlendState(&over, Some(&mut blend))?;
            // A turned card would be culled by the default state.
            device.CreateRasterizerState(&D3D11_RASTERIZER_DESC { FillMode: D3D11_FILL_SOLID, CullMode: D3D11_CULL_NONE, DepthClipEnable: true.into(), ..Default::default() }, Some(&mut both_sides))?;
            Ok(Gpu {
                corners: corners.ok_or_else(missing)?,
                picture: picture.ok_or_else(missing)?,
                constants: constants.ok_or_else(missing)?,
                sampler: sampler.ok_or_else(missing)?,
                blend: blend.ok_or_else(missing)?,
                both_sides: both_sides.ok_or_else(missing)?,
                device,
                context,
                maker,
            })
        }
    }

    /// Lets go of what is no longer used. The card would otherwise keep it until it is used again, and that can be hours.
    fn rest(&self, trim: bool) {
        unsafe {
            self.context.ClearState();
            self.context.Flush();
            if trim && let Ok(device) = self.device.cast::<IDXGIDevice3>() {
                device.Trim();
            }
        }
    }

    /// An empty texture that can have its smaller copies made, and its view.
    fn blank(&self, (width, height): (u32, u32)) -> Result<(ID3D11Texture2D, ID3D11ShaderResourceView)> {
        let about = D3D11_TEXTURE2D_DESC { Width: width.max(1), Height: height.max(1), MipLevels: 0, ArraySize: 1, Format: DXGI_FORMAT_B8G8R8A8_UNORM, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 }, Usage: D3D11_USAGE_DEFAULT, BindFlags: (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32, CPUAccessFlags: 0, MiscFlags: D3D11_RESOURCE_MISC_GENERATE_MIPS.0 as u32 };
        let (mut texture, mut view) = (None, None);
        unsafe {
            self.device.CreateTexture2D(&about, None, Some(&mut texture))?;
            let texture = texture.ok_or_else(missing)?;
            self.device.CreateShaderResourceView(&texture, None, Some(&mut view))?;
            Ok((texture, view.ok_or_else(missing)?))
        }
    }

    /// A texture with its smaller copies, from BGRA pixels.
    pub fn texture(&self, pixels: &[u8], size: (u32, u32)) -> Result<ID3D11ShaderResourceView> {
        if pixels.len() < (size.0 * size.1 * 4) as usize {
            return Err(missing());
        }
        let (texture, view) = self.blank(size)?;
        unsafe {
            self.context.UpdateSubresource(&texture, 0, None, pixels.as_ptr() as _, size.0 * 4, 0);
            self.context.GenerateMips(&view);
        }
        Ok(view)
    }

    /// A small copy, no wider than `cap`, of a texture that has its smaller copies. None when it is small enough.
    fn shrink(&self, view: &ID3D11ShaderResourceView, cap: u32) -> Result<Option<ID3D11ShaderResourceView>> {
        unsafe {
            let from: ID3D11Texture2D = view.GetResource()?.cast()?;
            let mut about = D3D11_TEXTURE2D_DESC::default();
            from.GetDesc(&mut about);
            let level = (0..about.MipLevels.saturating_sub(1)).find(|l| about.Width >> l <= cap).unwrap_or(0);
            if level == 0 {
                return Ok(None);
            }
            let (small, small_view) = self.blank((about.Width >> level, about.Height >> level))?;
            self.context.CopySubresourceRegion(&small, 0, 0, 0, 0, &from, level, None);
            self.context.GenerateMips(&small_view);
            Ok(Some(small_view))
        }
    }

    /// The part of `from` that is picture, as a texture of its own; made small at once unless `cap` is 0.
    /// It is written over the `last` one if that is as large: a live window gives thirty pictures a second, of up to 20 MB each.
    fn keep(&self, from: &ID3D11Texture2D, content: (i32, i32), cap: u32, last: Option<&ID3D11ShaderResourceView>) -> Result<ID3D11ShaderResourceView> {
        let mut about = D3D11_TEXTURE2D_DESC::default();
        unsafe { from.GetDesc(&mut about) };
        // The window can have become smaller than the picture it is drawn in.
        let size = ((content.0.max(1) as u32).min(about.Width), (content.1.max(1) as u32).min(about.Height));
        let again = last.and_then(|view| {
            let texture: ID3D11Texture2D = unsafe { view.GetResource() }.ok()?.cast().ok()?;
            unsafe { texture.GetDesc(&mut about) };
            ((about.Width, about.Height) == size).then(|| (texture, view.clone()))
        });
        let (large, view) = if let Some(again) = again { again } else { self.blank(size)? };
        unsafe {
            let part = D3D11_BOX { left: 0, top: 0, front: 0, right: size.0, bottom: size.1, back: 1 };
            self.context.CopySubresourceRegion(&large, 0, 0, 0, 0, from, 0, Some(&part));
            self.context.GenerateMips(&view);
        }
        Ok(if cap == 0 { view } else { self.shrink(&view, cap)?.unwrap_or(view) })
    }

    fn watch(&self, window: isize) -> Result<Looking> {
        let item: GraphicsCaptureItem = unsafe { factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()?.CreateForWindow(HWND(window as _))? };
        let size = item.Size()?;
        let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(&self.maker, DirectXPixelFormat::B8G8R8A8UIntNormalized, 1, size)?;
        let session = pool.CreateCaptureSession(&item)?;
        let look = Looking { pool, session, size: (size.Width, size.Height), since: Instant::now(), last: None };
        look.session.SetIsBorderRequired(false)?;
        look.session.SetIsCursorCaptureEnabled(false)?;
        look.session.StartCapture()?;
        Ok(look)
    }

    /// The next picture of a window, if one has come. See `keep` for `cap` and `last`.
    fn next(&self, look: &mut Looking, cap: u32, last: Option<&ID3D11ShaderResourceView>) -> Result<Option<ID3D11ShaderResourceView>> {
        let Ok(frame) = look.pool.TryGetNextFrame() else { return Ok(None) };
        let now = frame.ContentSize()?;
        let from: ID3D11Texture2D = unsafe { frame.Surface()?.cast::<IDirect3DDxgiInterfaceAccess>()?.GetInterface()? };
        let picture = self.keep(&from, (now.Width, now.Height), cap, last);
        frame.Close()?;
        look.last = Some(Instant::now());
        if (now.Width, now.Height) != look.size && now.Width > 0 && now.Height > 0 {
            look.size = (now.Width, now.Height);
            look.pool.Recreate(&self.maker, DirectXPixelFormat::B8G8R8A8UIntNormalized, 1, now)?;
        }
        picture.map(Some)
    }

    /// One frame onto anything: the swap chain on the screen, or a canvas in a test. The backdrop first, then the sheets in their order.
    #[allow(clippy::too_many_arguments)]
    pub fn draw(&self, onto: &ID3D11Texture2D, stage: (f32, f32), backdrop: Option<&ID3D11ShaderResourceView>, open: f32, clear: f32, style: &Style, sheets: &[Sheet]) -> Result<()> {
        let c = &self.context;
        let mut target = None;
        unsafe {
            self.device.CreateRenderTargetView(onto, None, Some(&mut target))?;
            let target = target.ok_or_else(missing)?;
            c.ClearRenderTargetView(&target, &[0.0; 4]);
            c.OMSetRenderTargets(Some(&[Some(target)]), None);
            c.RSSetViewports(Some(&[D3D11_VIEWPORT { Width: stage.0, Height: stage.1, MaxDepth: 1.0, ..Default::default() }]));
            c.RSSetState(&self.both_sides);
            c.OMSetBlendState(&self.blend, None, u32::MAX);
            c.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP);
            c.VSSetShader(&self.corners, None);
            c.PSSetShader(&self.picture, None);
            c.VSSetConstantBuffers(0, Some(&[Some(self.constants.clone())]));
            c.PSSetConstantBuffers(0, Some(&[Some(self.constants.clone())]));
            c.PSSetSamplers(0, Some(&[Some(self.sampler.clone())]));
        }
        let room = |margin: f32| [2.0 / stage.0, 2.0 / stage.1, eye(stage), margin];
        let sheet = |constants: Constants, textures: [Option<ID3D11ShaderResourceView>; 2]| -> Result<()> {
            unsafe {
                let mut map = D3D11_MAPPED_SUBRESOURCE::default();
                c.Map(&self.constants, 0, D3D11_MAP_WRITE_DISCARD, 0, Some(&mut map))?;
                (map.pData as *mut Constants).write(constants);
                c.Unmap(&self.constants, 0);
                c.PSSetShaderResources(0, Some(&textures));
                c.Draw(4, 0);
            }
            Ok(())
        };
        let fade = smooth(0.0, 1.0, open) * clear;
        if fade > 0.0 {
            let (colour, light, pictured) = match (style.flat, backdrop) {
                (Some(flat), _) => (flat, 0.55, 0.0),
                (None, Some(_)) => ([0.0; 3], 0.42, 1.0),
                (None, None) => ([0.06, 0.07, 0.10], 1.0, 0.0),
            };
            let full = [[0.0, 0.0, 0.0, fade], [1.0, 0.0, 0.0, stage.0 / 2.0], [0.0, 1.0, 0.0, stage.1 / 2.0], room(0.0), [0.0, light, pictured, 0.0], [colour[0], colour[1], colour[2], 0.0], [0.0; 4]];
            sheet(Constants(full), [backdrop.cloned(), None])?;
        }
        let margin = style.unit * if style.bevel { 4.0 } else if style.wide_glow { 48.0 } else { 34.0 };
        for s in sheets.iter().filter(|s| s.pose.clear * clear > 0.001) {
            let (right, up) = sides(&s.pose);
            let [x, y, z] = s.pose.at;
            let icon = if s.icon.is_some() { (48.0 * style.unit).min(s.pose.size[1] * 0.3).min(s.pose.size[0] * 0.3) } else { 0.0 };
            let constants = [
                [x, y, z, s.pose.clear * clear],
                [right[0], right[1], right[2], s.pose.size[0] / 2.0],
                [up[0], up[1], up[2], s.pose.size[1] / 2.0],
                room(margin),
                [style.round * style.unit * s.lifted, s.pose.light, s.fresh, 1.0],
                [style.rim[0], style.rim[1], style.rim[2], s.chosen],
                [s.lifted, 0.0, style.bevel as u8 as f32, icon],
            ];
            sheet(Constants(constants), [s.picture.clone(), s.icon.clone()])?;
        }
        unsafe {
            c.PSSetShaderResources(0, Some(&[None, None]));
            c.OMSetRenderTargets(Some(&[None]), None);
        }
        Ok(())
    }
}

struct Looking {
    pool: Direct3D11CaptureFramePool,
    session: GraphicsCaptureSession,
    size: (i32, i32),
    since: Instant,
    last: Option<Instant>,
}

impl Drop for Looking {
    fn drop(&mut self) {
        _ = self.session.Close();
        _ = self.pool.Close();
    }
}

struct Card {
    window: isize,
    slot: Spring,
    fresh: Spring,
    picture: Option<ID3D11ShaderResourceView>,
    /// The picture is as large as the window.
    large: bool,
    look: Option<Looking>,
    refused: bool,
    icon: Option<ID3D11ShaderResourceView>,
}

/// What the thread keeps of one Alt+Tab between frames. All of it goes when that is over.
struct Play {
    turn: u32,
    cards: Vec<Card>,
    glide: Spring,
    open: Spring,
    count: Spring,
    backdrop: Option<(Arc<Backdrop>, ID3D11ShaderResourceView)>,
    last: Instant,
    /// The goal, and since when it has been that.
    goal: (f32, Instant),
    ended: Option<Instant>,
    fade: Option<Instant>,
    /// The version of the wish that the last frame showed.
    drawn: Option<u32>,
    told: bool,
}

impl Play {
    fn new(wish: &Wish) -> Play {
        Play { turn: wish.turn, cards: vec![], glide: Spring::resting(wish.goal), open: Spring::default(), count: Spring::resting(wish.guests.len() as f32), backdrop: None, last: Instant::now(), goal: (wish.goal, Instant::now()), ended: None, fade: None, drawn: None, told: false }
    }

    /// Cards are matched by their window, so that one that closes leaves and the others close the gap smoothly.
    fn follow(&mut self, gpu: &Gpu, wish: &Wish) {
        if self.cards.len() != wish.guests.len() || self.cards.iter().zip(&wish.guests).any(|(c, g)| c.window != g.window) {
            let mut old: Vec<Card> = std::mem::take(&mut self.cards);
            let chosen = wish.guests.get(wish.chosen).map(|g| g.window);
            // As main does with its goal: by how far the chosen window has moved in the list.
            let shift = old.iter().position(|c| Some(c.window) == chosen).map_or(0.0, |was| wish.chosen as f32 - was as f32);
            self.glide.at += shift;
            self.cards = wish.guests.iter().enumerate().map(|(i, g)| match old.iter().position(|c| c.window == g.window) {
                Some(at) => {
                    let mut card = old.swap_remove(at);
                    card.slot.at += shift;
                    card
                }
                None => Card { window: g.window, slot: Spring::resting(i as f32), fresh: Spring::default(), picture: None, large: false, look: None, refused: !g.capture, icon: gpu.texture(&g.icon, (96, 96)).ok() },
            }).collect();
        }
        for (card, guest) in self.cards.iter_mut().zip(&wish.guests) {
            if card.icon.is_none() && !guest.icon.is_empty() {
                card.icon = gpu.texture(&guest.icon, (96, 96)).ok();
            }
        }
    }

    /// Begins, polls and ends the captures. True when a new picture has come.
    fn captures(&mut self, gpu: &Gpu, wish: &Wish) -> bool {
        let n = self.cards.len();
        let mut near: Vec<(f32, usize)> = (0..n).map(|i| (offset(wish.look, n as f32, i as f32, wish.goal).abs(), i)).collect();
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        // While the glide moves nothing is made live, as it would be for a window that is only passing. What is live stays so until it is far away.
        let still = self.goal.1.elapsed() >= Duration::from_millis(120) && wish.phase == Phase::Shown;
        let cap = if n > 12 { 960 } else { 1280 };
        let (mut open, mut new) = (self.cards.iter().filter(|c| c.look.is_some()).count(), false);
        for (rank, &(distance, i)) in near.iter().enumerate() {
            let Some(card) = self.cards.get_mut(i) else { continue };
            let live = if wish.phase == Phase::Ending { i == wish.chosen } else { distance <= 1.5 && (still || card.large) };
            if !live && card.large && let Some(picture) = &card.picture {
                if let Ok(Some(small)) = gpu.shrink(picture, cap) {
                    card.picture = Some(small);
                }
                (card.large, card.look) = (false, None);
            }
            let wanted = live && (!card.large || card.look.is_none()) || card.picture.is_none();
            // Before the stage is shown only the nearest, so that a quick Alt+Tab costs almost nothing.
            if wanted && card.look.is_none() && !card.refused && open < 8 && wish.phase != Phase::Ending && (wish.phase == Phase::Shown || rank < 3 || i == wish.top) {
                match gpu.watch(card.window) {
                    Ok(look) => {
                        card.look = Some(look);
                        open += 1;
                    }
                    Err(_) => card.refused = true,
                }
            }
            let Some(look) = &mut card.look else { continue };
            if live && look.last.is_some_and(|l| l.elapsed() < Duration::from_millis(33)) {
                continue;
            }
            match gpu.next(look, if live { 0 } else { cap }, card.picture.as_ref().filter(|_| live)) {
                Ok(Some(picture)) => {
                    (card.picture, card.large, new) = (Some(picture), live, true);
                    if !live {
                        card.look = None;
                    }
                }
                Ok(None) if card.picture.is_none() && look.since.elapsed() > Duration::from_millis(400) => (card.look, card.refused) = (None, true),
                Ok(None) => {}
                Err(_) => (card.look, card.refused) = (None, true),
            }
        }
        new
    }
}

enum Frame {
    /// Draw the next one.
    Moving,
    /// Nothing to do until something changes, or for a moment.
    Still,
    /// The ending is over.
    Gone,
}

/// The swap chain on the stage window. It outlives an Alt+Tab by half a minute.
struct Screen {
    window: isize,
    size: (u32, u32),
    chain: IDXGISwapChain1,
    _composition: (IDCompositionDevice, IDCompositionTarget, IDCompositionVisual),
    /// The screen it is on, to wait for.
    output: Option<IDXGIOutput>,
    monitor: isize,
}

impl Screen {
    fn new(gpu: &Gpu, window: isize, size: (u32, u32), middle: POINT) -> Result<Screen> {
        unsafe {
            let dxgi: IDXGIDevice = gpu.device.cast()?;
            let adapter = dxgi.GetAdapter()?;
            let maker: IDXGIFactory2 = adapter.GetParent()?;
            let about = DXGI_SWAP_CHAIN_DESC1 { Width: size.0, Height: size.1, Format: DXGI_FORMAT_B8G8R8A8_UNORM, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 }, BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT, BufferCount: 2, Scaling: DXGI_SCALING_STRETCH, SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL, AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED, ..Default::default() };
            let chain = maker.CreateSwapChainForComposition(&gpu.device, &about, None)?;
            let composition: IDCompositionDevice = DCompositionCreateDevice(&dxgi)?;
            let target = composition.CreateTargetForHwnd(HWND(window as _), true)?;
            let visual = composition.CreateVisual()?;
            visual.SetContent(&chain)?;
            target.SetRoot(&visual)?;
            composition.Commit()?;
            let monitor = MonitorFromPoint(middle, MONITOR_DEFAULTTONEAREST);
            let output = (0..).map_while(|i| adapter.EnumOutputs(i).ok()).find(|o| o.GetDesc().is_ok_and(|d| d.Monitor == monitor));
            Ok(Screen { window, size, chain, _composition: (composition, target, visual), output, monitor: monitor.0 as isize })
        }
    }

    fn present(&self) -> Result<()> {
        unsafe { self.chain.Present(0, DXGI_PRESENT(0)).ok() }
    }

    /// Waits until the screen is ready for the next frame.
    fn wait(&self) {
        let began = Instant::now();
        if self.output.as_ref().is_none_or(|o| unsafe { o.WaitForVBlank() }.is_err()) || began.elapsed() < Duration::from_micros(200) {
            let flushed = unsafe { DwmFlush() }.is_ok();
            if !flushed || began.elapsed() < Duration::from_millis(1) {
                std::thread::sleep(Duration::from_millis(8)); // the screen is off: never spin
            }
        }
    }
}

fn post(main: isize, what: usize, turn: u32) {
    _ = unsafe { PostMessageW(Some(HWND(main as _)), NEWS, WPARAM(what), LPARAM(turn as isize)) };
}

/// Whether the window to land on is really in front.
fn arrived(target: isize) -> bool {
    let front = unsafe { GetForegroundWindow() };
    target == 0 || front.0 as isize == target || unsafe { GetAncestor(front, GA_ROOTOWNER) }.0 as isize == target
}

fn frame(gpu: &Gpu, screen: &mut Option<Screen>, play: &mut Play, shared: &Shared, wish: &Wish, version: u32) -> Result<Frame> {
    play.follow(gpu, wish);
    if wish.goal != play.goal.0 {
        play.goal = (wish.goal, Instant::now());
    }
    let new = play.captures(gpu, wish);
    #[cfg(test)]
    if new {
        _ = shared.got.compare_exchange(0, unsafe { GetTickCount() }, Relaxed, Relaxed);
    }
    if wish.phase == Phase::Warm {
        return Ok(Frame::Still);
    }
    let size = ((wish.area[2] - wish.area[0]).max(1) as u32, (wish.area[3] - wish.area[1]).max(1) as u32);
    let middle = POINT { x: (wish.area[0] + wish.area[2]) / 2, y: (wish.area[1] + wish.area[3]) / 2 };
    let monitor = unsafe { MonitorFromPoint(middle, MONITOR_DEFAULTTONEAREST) }.0 as isize;
    if screen.as_ref().is_none_or(|s| s.window != wish.stage || s.size != size || s.monitor != monitor) {
        *screen = None; // a window has one target, so the old one goes first
        *screen = Some(Screen::new(gpu, wish.stage, size, middle)?);
        play.drawn = None;
    }
    let Some(screen) = screen.as_ref() else { return Err(missing()) };
    if !play.told {
        play.last = Instant::now();
    }
    let time = play.last.elapsed().as_secs_f32().min(0.034) * wish.pace.max(0.1);
    play.last = Instant::now();
    let ending = wish.phase == Phase::Ending;
    if ending {
        play.ended.get_or_insert_with(Instant::now);
    }
    let n = play.cards.len();
    let mut moving = play.glide.step(wish.goal, logic::SOFT, time);
    moving |= play.count.step(n as f32, logic::SOFT, time);
    // Without a flight it all fades where it is.
    let goal = if ending && !wish.stay { 0.0 } else { 1.0 };
    moving |= play.open.step(goal, if ending { LAND } else { logic::SOFT }, time);
    for (i, card) in play.cards.iter_mut().enumerate() {
        moving |= card.slot.step(i as f32, logic::SOFT, time);
        moving |= card.fresh.step(card.picture.is_some() as u8 as f32, logic::QUICK, time);
    }
    shared.glide.store(play.glide.at.to_bits(), Relaxed);
    let (mut clear, mut grow) = (1.0, 1.0);
    if ending {
        if wish.stay {
            let gone = play.ended.map_or(0.0, |e| e.elapsed().as_secs_f32() / 0.16);
            (clear, grow) = (1.0 - gone.min(1.0), 1.0 + 0.04 * gone.min(1.0));
            if gone >= 1.0 {
                play.fade.get_or_insert_with(Instant::now);
            }
        } else if play.open.at <= 0.003 && (arrived(wish.target) || play.ended.is_some_and(|e| e.elapsed() > Duration::from_millis(450))) {
            play.fade.get_or_insert_with(Instant::now);
        }
        if let Some(fade) = play.fade {
            clear *= (1.0 - fade.elapsed().as_secs_f32() / 0.09).max(0.0);
        }
        moving = true;
    }
    if !moving && !new && play.drawn == Some(version) {
        return Ok(Frame::Still);
    }
    if let Some(picture) = &wish.backdrop
        && play.backdrop.as_ref().is_none_or(|b| !Arc::ptr_eq(&b.0, picture))
    {
        play.backdrop = Some((picture.clone(), gpu.texture(&picture.soft.pixels, (picture.soft.width, picture.soft.height))?));
    }
    let seats: Vec<Seat> = play.cards.iter().zip(&wish.guests).map(|(c, g)| Seat { slot: c.slot.at, shape: g.shape, home: g.home, pictured: c.fresh.at }).collect();
    let scene = Scene { look: wish.look, count: play.count.at, glide: play.glide.at, open: play.open.at.clamp(0.0, 1.0), top: wish.top, area: wish.area };
    let sheets: Vec<Sheet> = arrange(&scene, &seats).into_iter().filter_map(|placed| {
        let card = play.cards.get(placed.i)?;
        let (mut pose, mut chosen) = (placed.pose, placed.chosen);
        if wish.pointed == Some(placed.i) {
            chosen = chosen.max(0.5);
        }
        if placed.i == wish.chosen {
            pose.size = pose.size.map(|s| s * grow);
        }
        Some(Sheet { pose, chosen, lifted: placed.lifted, fresh: card.fresh.at.clamp(0.0, 1.0), picture: card.picture.clone(), icon: card.icon.clone() })
    }).collect();
    let back: ID3D11Texture2D = unsafe { screen.chain.GetBuffer(0)? };
    gpu.draw(&back, (size.0 as f32, size.1 as f32), play.backdrop.as_ref().map(|b| &b.1), scene.open, clear, &wish.style, &sheets)?;
    screen.present()?;
    play.drawn = Some(version);
    if !play.told {
        play.told = true;
        post(wish.main, READY, wish.turn);
    }
    screen.wait();
    if ending && clear <= 0.0 {
        return Ok(Frame::Gone);
    }
    Ok(if moving { Frame::Moving } else { Frame::Still })
}

/// Main is away: nothing of Glimt may lie over the screen.
fn let_go(gpu: &Gpu, screen: &Screen, window: isize) {
    if let Ok(back) = unsafe { screen.chain.GetBuffer::<ID3D11Texture2D>(0) } {
        _ = gpu.draw(&back, (screen.size.0 as f32, screen.size.1 as f32), None, 0.0, 0.0, &Style::default(), &[]);
        _ = screen.present();
    }
    // At alpha 0 the clicks go through.
    _ = unsafe { SetLayeredWindowAttributes(HWND(window as _), COLORREF(0), 0, LWA_ALPHA) };
}

/// The thread. It sleeps while nothing is asked of it.
pub fn work(shared: &'static Shared) {
    _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    // Without this Windows draws a yellow frame around every window.
    if !GraphicsCaptureAccess::RequestAccessAsync(GraphicsCaptureAccessKind::Borderless).and_then(|asked| asked.join()).is_ok_and(|said| said == AppCapabilityAccessStatus::Allowed) {
        shared.broken.store(true, Relaxed);
        return;
    }
    let mut gpu: Option<Gpu> = None;
    let mut screen: Option<Screen> = None;
    let mut play: Option<Play> = None;
    // The turn that is over, finished or failed.
    let mut done = 0;
    let mut failures = 0;
    loop {
        let (wish, version) = {
            let mut wish = shared.lock();
            loop {
                if wish.phase != Phase::Idle && wish.turn != done {
                    break;
                }
                // To give things back takes a moment, and main must not wait for it: never while the wish is locked.
                if let Some(old) = play.take() {
                    drop(wish);
                    drop(old);
                    if let Some(gpu) = &gpu {
                        gpu.rest(false);
                    }
                    wish = shared.lock();
                    continue;
                }
                if !wish.keep {
                    shared.ready.store(false, Relaxed);
                    if screen.is_some() || gpu.is_some() {
                        drop(wish);
                        (screen, gpu) = (None, None);
                        wish = shared.lock();
                        continue;
                    }
                } else if gpu.is_none() && !shared.broken.load(Relaxed) {
                    break;
                }
                if screen.is_some() {
                    let (next, waited) = shared.changed.wait_timeout(wish, Duration::from_secs(30)).unwrap_or_else(|p| p.into_inner());
                    wish = next;
                    if waited.timed_out() {
                        drop(wish);
                        screen = None;
                        if let Some(gpu) = &gpu {
                            gpu.rest(true);
                        }
                        wish = shared.lock();
                    }
                } else {
                    wish = shared.changed.wait(wish).unwrap_or_else(|p| p.into_inner());
                }
            }
            (wish.clone(), shared.version.load(Relaxed))
        };
        shared.pulse.store(unsafe { GetTickCount() }, Relaxed);
        let asked = wish.phase != Phase::Idle && wish.turn != done;
        let mut failed = false;
        if gpu.is_none() {
            gpu = Gpu::new().ok();
            shared.ready.store(gpu.is_some(), Relaxed);
            failed = gpu.is_none();
        }
        if asked && let Some(gpu) = &gpu {
            if play.as_ref().is_none_or(|p| p.turn != wish.turn) {
                play = Some(Play::new(&wish));
            }
            // Only while shown: the timer of main dies with the session, and an ending must not be taken for a hung main.
            if wish.phase == Phase::Shown && unsafe { GetTickCount() }.wrapping_sub(shared.beat.load(Relaxed)) as i32 > 700 {
                if let Some(screen) = &screen {
                    let_go(gpu, screen, wish.stage);
                }
                shared.lost.store(true, Relaxed);
                done = wish.turn;
                continue;
            }
            let Some(now) = &mut play else { continue };
            match frame(gpu, &mut screen, now, shared, &wish, version) {
                Ok(Frame::Moving) => {}
                Ok(Frame::Still) => {
                    let guard = shared.lock();
                    if shared.version.load(Relaxed) == version {
                        // Also how often the captures are polled.
                        _ = shared.changed.wait_timeout(guard, Duration::from_millis(if wish.phase == Phase::Warm { 5 } else { 16 }));
                    }
                }
                Ok(Frame::Gone) => {
                    failures = 0;
                    done = wish.turn;
                    post(wish.main, GONE, wish.turn);
                }
                Err(_) => failed = true,
            }
        }
        if failed {
            (play, screen, gpu) = (None, None, None);
            shared.ready.store(false, Relaxed);
            failures += 1;
            if failures >= 3 {
                shared.broken.store(true, Relaxed);
            }
            // The next Alt+Tab asks for the device again.
            shared.lock().keep = false;
            if asked {
                done = wish.turn;
                post(wish.main, FAILED, wish.turn);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const STAGES: [(f32, f32); 5] = [(2560.0, 1440.0), (1920.0, 1080.0), (1366.0, 768.0), (1080.0, 1920.0), (3440.0, 1440.0)];
    const SHAPES: [(f32, f32); 3] = [(2560.0, 1440.0), (1600.0, 1200.0), (810.0, 1440.0)];

    fn seats(n: usize, shape: (f32, f32)) -> Vec<Seat> {
        (0..n).map(|i| Seat { slot: i as f32, shape, home: None, pictured: 1.0 }).collect()
    }

    fn scene(look: usize, n: usize, glide: f32, (w, h): (f32, f32)) -> Scene {
        Scene { look, count: n as f32, glide, open: 1.0, top: 0, area: [0, 0, w as i32, h as i32] }
    }

    fn box_of(c: &[(f32, f32); 4]) -> [f32; 4] {
        c.iter().fold([f32::MAX, f32::MAX, f32::MIN, f32::MIN], |b, p| [b[0].min(p.0), b[1].min(p.1), b[2].max(p.0), b[3].max(p.1)])
    }

    fn area_of([a, b, c, d]: [(f32, f32); 4]) -> f32 {
        let around = [a, b, d, c];
        (0..4).map(|i| around[i].0 * around[(i + 1) % 4].1 - around[(i + 1) % 4].0 * around[i].1).sum::<f32>().abs() / 2.0
    }

    fn middle(c: &[(f32, f32); 4]) -> (f32, f32) {
        (c.iter().map(|p| p.0).sum::<f32>() / 4.0, c.iter().map(|p| p.1).sum::<f32>() / 4.0)
    }

    /// The part of the box of a card that no nearer one lies over, and a point of it.
    fn free(cards: &[[(f32, f32); 4]]) -> (f32, Option<(f32, f32)>) {
        let [l, t, r, b] = box_of(&cards[0]);
        let points: Vec<(f32, f32)> = (0..40).flat_map(|x| (0..40).map(move |y| (l + (r - l) * (x as f32 + 0.5) / 40.0, t + (b - t) * (y as f32 + 0.5) / 40.0))).filter(|p| !cards[1..].iter().any(|c| inside(c, *p))).collect();
        let own: Vec<(f32, f32)> = points.iter().copied().filter(|p| inside(&cards[0], *p)).collect();
        (points.len() as f32 / 1600.0, own.get(own.len() / 2).copied())
    }

    #[test]
    fn every_card_is_on_the_stage() {
        for look in 1..LOOKS {
            for stage in STAGES {
                for n in [1, 2, 3, 7, 25] {
                    for chosen in [0, 1.min(n - 1), n / 2, n - 1] {
                        for shape in SHAPES {
                            let s = scene(look, n, chosen as f32, stage);
                            let cards = arrange(&s, &seats(n, shape));
                            let what = format!("look {look}, {n} windows of {shape:?} on {stage:?}, {chosen} chosen");
                            let front = cards.last().unwrap();
                            assert!(front.i == chosen && front.pose.light == 1.0 && front.chosen == 1.0, "{what}: {front:?}");
                            let spare = (stage.0 * 0.02, stage.1 * 0.02);
                            assert!(corners(&front.pose, stage).iter().all(|p| p.0 >= spare.0 && p.0 <= stage.0 - spare.0 && p.1 >= spare.1 && p.1 <= stage.1 - spare.1), "{what}");
                            let size = area_of(corners(&front.pose, stage));
                            for card in cards.iter().filter(|c| c.pose.clear > 0.5) {
                                let c = corners(&card.pose, stage);
                                assert!(area_of(c) <= size + 1.0, "{what}: {} is larger", card.i);
                                let all = if (stage.0 / stage.1 - 16.0 / 9.0).abs() < 0.01 { c.to_vec() } else { vec![middle(&c)] };
                                assert!(all.iter().all(|p| p.0 >= 0.0 && p.0 <= stage.0 && p.1 >= 0.0 && p.1 <= stage.1), "{what}: {} at {c:?}", card.i);
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn nothing_jumps() {
        let stage = STAGES[0];
        for look in 1..LOOKS {
            for n in [2, 3, 7, 25] {
                let mut before: Vec<((f32, f32), f32)> = vec![];
                for step in 0..=200 * n {
                    let glide = step as f32 * 0.01;
                    let mut now = vec![((0.0, 0.0), 0.0); n];
                    for card in arrange(&scene(look, n, glide, stage), &seats(n, SHAPES[0])) {
                        now[card.i] = (middle(&corners(&card.pose, stage)), card.pose.clear);
                    }
                    for (i, (a, b)) in before.iter().zip(&now).enumerate() {
                        let moved = (a.0.0 - b.0.0).hypot(a.0.1 - b.0.1);
                        assert!(a.1 < 0.05 && b.1 < 0.05 || moved < 0.06 * stage.1 && (a.1 - b.1).abs() < 0.2, "look {look}, {n} windows, glide {glide}, card {i}: {a:?} -> {b:?}");
                    }
                    before = now;
                }
            }
        }
    }

    #[test]
    fn steps_add_up() {
        for look in [ORBIT, CASCADE] {
            for n in [1, 2, 3, 7, 25] {
                let (mut goal, mut chosen) = (0.0, 0);
                for _ in 0..n + 2 {
                    chosen = (chosen + 1) % n;
                    goal = aim(look, n, goal, chosen);
                }
                if n > 1 {
                    assert_eq!((goal, chosen), ((n + 2) as f32, 2 % n), "{n}");
                }
                for to in 0..n {
                    assert!((aim(look, n, goal, to) - goal).abs() <= n as f32 / 2.0);
                }
            }
        }
        assert_eq!(aim(FAN, 7, 6.0, 1), 1.0);
        let (mut spring, mut goal, mut last) = (Spring::default(), 0.0, 0.0);
        for frame in 0..240 {
            if frame % 4 == 0 && goal < 5.0 {
                goal += 1.0;
            }
            spring.step(goal, logic::SOFT, 1.0 / 120.0);
            assert!(spring.at >= last - 0.01, "back at frame {frame}: {last} -> {}", spring.at);
            last = spring.at;
        }
        assert_eq!(spring.at, 5.0);
    }

    #[test]
    fn the_pointer_finds_the_card_on_top() {
        let stage = STAGES[0];
        for look in 1..LOOKS {
            let (s, seats) = (scene(look, 7, 2.0, stage), seats(7, SHAPES[0]));
            let cards = arrange(&s, &seats);
            let chosen = corners(&cards[6].pose, stage);
            assert_eq!(hit(&s, &seats, middle(&chosen)), Some(2), "look {look}");
            assert_eq!(hit(&s, &seats, (2.0, 2.0)), None);
            let next = cards.iter().position(|c| c.i == 3).unwrap();
            let shown: Vec<_> = cards[next..].iter().map(|c| corners(&c.pose, stage)).collect();
            assert_eq!(hit(&s, &seats, free(&shown).1.expect("some of the neighbour shows")), Some(3), "look {look}");
            // Before they have lifted off, all but the top one are gone.
            let closed = Scene { open: 0.0, ..s };
            for card in arrange(&closed, &seats).iter().filter(|c| c.i != 0) {
                assert_ne!(hit(&closed, &seats, middle(&corners(&card.pose, stage))), Some(card.i));
            }
        }
    }

    #[test]
    fn cards_fly_from_home_and_back() {
        let (stage, area) = (STAGES[0], [2560, 0, 5120, 1440]);
        let seat = Seat { slot: 0.0, shape: (800.0, 600.0), home: Some([2660, 100, 3460, 700]), pictured: 1.0 };
        for look in 1..LOOKS {
            let goal = pose(look, 5.0, 2.0, seat.shape, stage);
            let start = home(&seat, area, &goal);
            assert!(between(&start, &goal, 0.0) == start && between(&start, &goal, 1.0) == goal);
            let c = corners(&start, stage);
            assert!((c[0].0 - 100.0).abs() < 0.5 && (c[0].1 - 100.0).abs() < 0.5 && (c[3].0 - 900.0).abs() < 0.5 && (c[3].1 - 700.0).abs() < 0.5, "{c:?}");
            assert_eq!(home(&Seat { home: None, ..seat }, area, &goal).clear, 0.0);
            assert_eq!(home(&Seat { pictured: 0.0, ..seat }, area, &goal).clear, 0.0);
        }
        for d in -12..=12 {
            assert_eq!((opened(0.0, d as f32), opened(1.0, d as f32)), (0.0, 1.0));
        }
    }

    #[test]
    fn one_and_two_windows() {
        let stage = STAGES[0];
        for look in 1..LOOKS {
            let one = arrange(&scene(look, 1, 0.0, stage), &seats(1, SHAPES[0]));
            let stepped = arrange(&scene(look, 1, aim(look, 1, 0.0, 0), stage), &seats(1, SHAPES[0]));
            assert!(one.len() == 1 && stepped == one, "look {look}");
            let two = arrange(&scene(look, 2, 0.0, stage), &seats(2, SHAPES[0]));
            let part = free(&[corners(&two[0].pose, stage), corners(&two[1].pose, stage)]).0;
            assert!(part >= 0.25, "look {look}: {part} of the other one shows");
        }
    }

    #[test]
    fn twenty_five_can_be_told_apart() {
        let stage = STAGES[0];
        for look in 1..LOOKS {
            let cards: Vec<_> = arrange(&scene(look, 25, 12.0, stage), &seats(25, SHAPES[0])).iter().map(|c| corners(&c.pose, stage)).collect();
            // The cards of the cascade are told apart by their title strips, which are not much of a card.
            let part = if look == CASCADE { 0.12 } else { 0.3 };
            let told = (0..cards.len()).filter(|i| free(&cards[*i..]).0 >= part).count();
            assert!(told >= 5, "look {look}: {told}");
        }
    }

    // ---------- with the graphics card, and made-up windows only ----------

    fn gpu() -> Option<Gpu> {
        _ = unsafe { CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED) };
        Gpu::new().map_err(|error| println!("no graphics card to try on: {error}")).ok()
    }

    /// Flat windows with a title strip, a side bar, a block of colour and a name.
    fn made_up(gpu: &Gpu, g: &crate::draw::Gfx) -> Vec<(ID3D11ShaderResourceView, (f32, f32))> {
        use crate::draw::{Align, rect, white};
        use crate::view::hex;
        const NAMES: [&str; 8] = ["Anteckningar", "Utforskaren", "Webbläsare – Recept", "Kalkylblad – Budget", "Rymdresan", "Kommandotolken", "Ritprogram – skiss", "Musikspelare"];
        const SHAPES: [(i32, i32); 3] = [(1280, 800), (1920, 1080), (800, 1000)];
        const PAGES: [(u32, u32); 8] = [(0xf4f4f6, 0x3b7ddd), (0xffffff, 0xe0a030), (0xfbf6ee, 0xc8553d), (0xf7faf7, 0x2e9e5b), (0x10142a, 0x7b5cd6), (0x0c0c0c, 0x3ddc97), (0xeceef2, 0xd9467a), (0x18181c, 0x22b8c8)];
        NAMES.iter().enumerate().map(|(i, name)| {
            let ((w, h), (page, block)) = (SHAPES[i % 3], PAGES[i]);
            let dark = page & 0xff < 0x80;
            let ink = if dark { white(0.85) } else { hex(0x20242c) };
            let pixels = g.canvas(w, h, 1.0, |g| {
                let (w, h) = (w as f32, h as f32);
                g.fill(rect(0.0, 0.0, w, h), 0.0, hex(page));
                g.fill(rect(0.0, 0.0, w, 64.0), 0.0, hex(if dark { 0x26272e } else { 0xdfe2ea }));
                g.text(name, rect(24.0, 0.0, w - 200.0, 64.0), 30.0, 600, Align::Left, ink);
                (0..3).for_each(|b| g.fill(rect(w - 150.0 + b as f32 * 46.0, 22.0, 20.0, 20.0), 4.0, hex(if dark { 0x6a6d78 } else { 0x9aa0ae })));
                g.fill(rect(0.0, 64.0, w * 0.2, h - 64.0), 0.0, hex(if dark { 0x1d1e24 } else { 0xe9ebf0 }));
                (0..7).for_each(|line| g.fill(rect(w * 0.03, 110.0 + line as f32 * 58.0, w * 0.12, 16.0), 8.0, hex(0x8a8f9c)));
                g.fill(rect(w * 0.26, 120.0, w * 0.68, h * 0.34), 14.0, hex(block));
                (0..5).for_each(|line| g.fill(rect(w * 0.26, h * 0.34 + 180.0 + line as f32 * 40.0, w * (0.66 - 0.07 * (line % 3) as f32), 14.0), 7.0, hex(if dark { 0x555a66 } else { 0xb8bdc8 })));
            }, |_, pixels| Ok(pixels.to_vec())).unwrap();
            (gpu.texture(&pixels, (w as u32, h as u32)).unwrap(), (w as f32, h as f32))
        }).collect()
    }

    #[test]
    fn the_looks_are_drawn() {
        use crate::draw::{Gfx, save_png};
        use crate::switch::{Card, Shown};
        use crate::view::{App, Kind};
        let Some(gpu) = gpu() else { return };
        let mut g = Gfx::new().unwrap();
        g.screen = (1600.0, 900.0);
        g.set_hour(16.7);
        let windows = made_up(&gpu, &g);
        const TITLES: [&str; 8] = ["Anteckningar", "Utforskaren", "Webbläsare – Recept", "Kalkylblad – Budget", "Rymdresan", "Kommandotolken", "Ritprogram – skiss", "Musikspelare"];
        let mut app = App::new(logic::State::new(), crate::sys::now());
        let (stage, area) = ((1600.0f32, 900.0f32), [0, 0, 1600, 900]);
        // A made-up wallpaper: a dusk with a warm light low down.
        let wallpaper: Vec<u8> = (0..180).flat_map(|y| (0..320).flat_map(move |x| {
            let (u, v) = (x as f32 / 320.0, y as f32 / 180.0);
            let warm = (-((u - 0.68).powi(2) * 9.0 + (v - 0.8).powi(2) * 16.0)).exp();
            [(110.0 - 40.0 * v + 10.0 * warm) as u8, (45.0 + 40.0 * v + 70.0 * warm) as u8, (35.0 + 30.0 * u + 150.0 * warm) as u8, 255]
        })).collect();
        let backdrop = gpu.texture(&wallpaper, (320, 180)).unwrap();
        let onto = crate::wallpaper::canvas(&gpu.device, (1600, 900)).unwrap();
        let drawn = |open: f32, style: &Style, sheets: &[Sheet]| {
            gpu.draw(&onto, stage, Some(&backdrop), open, 1.0, style, sheets).unwrap();
            crate::wallpaper::read_back(&gpu.device, &gpu.context, &onto, (1600, 900)).unwrap()
        };
        let pixel = |p: &[u8], x: f32, y: f32| <[u8; 4]>::try_from(&p[(y as usize * 1600 + x as usize) * 4..][..4]).unwrap();
        let empty = drawn(1.0, &Style::default(), &[]);
        let usual = Style { round: 10.0, rim: g.light, unit: 1.0, ..Default::default() };
        let old = Style { bevel: true, rim: [0.0, 0.0, 0.5], flat: Some([0.0, 0.5, 0.5]), round: 0.0, ..usual.clone() };
        let seven = Style { wide_glow: true, rim: crate::look::LOOKS[crate::look::named("Windows 7").unwrap()].accent.unwrap_or(g.light), round: 6.0, ..usual.clone() };
        let mut cases = vec![];
        for (look, name) in [(ORBIT, "omlopp"), (FAN, "solfjader"), (CASCADE, "kaskad")] {
            for (n, chosen) in [(1, 0), (2, 1), (3, 1), (7, 1), (25, 12)] {
                cases.push((look, n, chosen, 1.0, &usual, 0, format!("glimt-stage-{name}-{n}.png")));
            }
            cases.push((look, 7, 1, 0.5, &usual, 0, format!("glimt-stage-{name}-7-in.png")));
        }
        cases.push((CASCADE, 7, 1, 1.0, &old, crate::look::named("Windows 95").unwrap(), "glimt-stage-kaskad-7-95.png".into()));
        cases.push((FAN, 7, 1, 1.0, &seven, crate::look::named("Windows 7").unwrap(), "glimt-stage-solfjader-7-7.png".into()));
        for (look, n, chosen, open, style, worn, file) in cases {
            // Spread over the stage as windows lie on a desktop.
            let seats: Vec<Seat> = (0..n).map(|i| {
                let (w, h) = windows[i % 8].1;
                let (w, h) = ((w * 0.45) as i32, (h * 0.45) as i32);
                let (x, y) = (60 + (i as i32 * 397) % (1500 - w).max(1), 40 + (i as i32 * 211) % (820 - h).max(1));
                Seat { slot: i as f32, shape: windows[i % 8].1, home: Some([x, y, x + w, y + h]), pictured: ((i + 1) % 5 != 0 || i == chosen) as u8 as f32 }
            }).collect();
            let scene = Scene { look, count: n as f32, glide: chosen as f32, open, top: 0, area };
            let icon = |i: usize| gpu.texture(&[60 + 20 * i as u8, 140, 230, 255].repeat(96 * 96), (96, 96)).unwrap();
            let sheets: Vec<Sheet> = arrange(&scene, &seats).into_iter().map(|c| {
                let fresh = seats[c.i].pictured;
                Sheet { pose: c.pose, chosen: c.chosen, lifted: c.lifted, fresh, picture: (fresh > 0.0).then(|| windows[c.i % 8].0.clone()), icon: Some(icon(c.i % 8)) }
            }).collect();
            let mut pixels = drawn(open, style, &sheets);
            if open == 1.0 {
                assert!(pixels.chunks(4).all(|p| p[3] == 255), "{file}: all of it is covered");
                let front = corners(&sheets.last().unwrap().pose, stage);
                let at = middle(&front);
                assert_ne!(pixel(&pixels, at.0, at.1), pixel(&empty, at.0, at.1), "{file}: the chosen one is there");
                for (x, y) in [(1.0, 1.0), (1598.0, 1.0), (1.0, 898.0), (1598.0, 898.0)] {
                    assert!(style.flat.is_some() || pixel(&pixels, x, y)[..3].iter().all(|c| *c < 77), "{file}: {:?} at {x} {y}", pixel(&pixels, x, y));
                }
                // The pill with the title, as Glimt paints it over the stage.
                app.state.look = worn;
                app.switch = Shown { cards: (0..n).map(|i| Card { title: TITLES[i % 8].into(), icon: None }).collect(), chosen, look, ..Default::default() };
                let (w, h) = app.size(Kind::Switch);
                let (x, y) = pill(look, area);
                let (x, y) = (x - w as i32 / 2, y - crate::view::TOP as i32 - 20);
                g.origin = (x as f32, y as f32);
                g.canvas(w as i32, h as i32, 1.0, |g| _ = app.paint(g, Kind::Switch), |_, over| {
                    for (row, line) in over.chunks(w as usize * 4).enumerate() {
                        for (column, p) in line.chunks(4).enumerate() {
                            let (px, py) = (x + column as i32, y + row as i32);
                            if (0..1600).contains(&px) && (0..900).contains(&py) {
                                let under = &mut pixels[(py * 1600 + px) as usize * 4..][..3];
                                (0..3).for_each(|c| under[c] = (p[c] as u32 + under[c] as u32 * (255 - p[3] as u32) / 255).min(255) as u8);
                            }
                        }
                    }
                    Ok(())
                }).unwrap();
            }
            // Half-way the stage is see-through: laid over the wallpaper, as over the screen.
            if open < 1.0 {
                for (i, p) in pixels.chunks_mut(4).enumerate() {
                    let under = &wallpaper[(i / 1600 / 5 * 320 + i % 1600 / 5) * 4..][..4];
                    let through = 255 - p[3] as u32;
                    (0..4).for_each(|c| p[c] = (p[c] as u32 + under[c] as u32 * through / 255).min(255) as u8);
                }
            }
            save_png(&g.images, &file, 1600, 900, &pixels).unwrap();
        }
        // Not lifted off at all: only the windows, and the desktop around them.
        let seats = [Seat { slot: 0.0, shape: (800.0, 600.0), home: Some([200, 100, 1000, 700]), pictured: 1.0 }];
        let sheets: Vec<Sheet> = arrange(&Scene { look: ORBIT, count: 1.0, glide: 0.0, open: 0.0, top: 0, area }, &seats).into_iter().map(|c| Sheet { pose: c.pose, chosen: c.chosen, lifted: c.lifted, fresh: 1.0, picture: Some(windows[0].0.clone()), icon: None }).collect();
        let first = drawn(0.0, &usual, &sheets);
        assert!(pixel(&first, 1.0, 1.0)[3] == 0 && pixel(&first, 198.0, 98.0)[3] == 0 && pixel(&first, 201.0, 101.0)[3] == 255 && pixel(&first, 1002.0, 702.0)[3] == 0);
    }

    /// What it costs on this computer with 25 large windows. Says only numbers.
    #[test]
    #[ignore]
    fn how_heavy() {
        use windows::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
        use windows::Win32::System::Threading::GetCurrentProcess;
        let Some(gpu) = gpu() else { return };
        let memory = || unsafe {
            let mut about = PROCESS_MEMORY_COUNTERS::default();
            _ = GetProcessMemoryInfo(GetCurrentProcess(), &mut about, size_of::<PROCESS_MEMORY_COUNTERS>() as u32);
            about.PagefileUsage / (1 << 20)
        };
        let before = memory();
        let pixels = vec![140u8; 2560 * 1440 * 4];
        let began = Instant::now();
        let small: Vec<_> = (0..25).map(|_| {
            let large = gpu.texture(&pixels, (2560, 1440)).unwrap();
            let from: ID3D11Texture2D = unsafe { large.GetResource() }.unwrap().cast().unwrap();
            gpu.keep(&from, (2560, 1440), 960, None).unwrap()
        }).collect();
        println!("25 pictures of 2560x1440 made small: {:.1} ms each", began.elapsed().as_secs_f32() * 1000.0 / 25.0);
        let onto = crate::wallpaper::canvas(&gpu.device, (2560, 1440)).unwrap();
        let (seats, style) = (seats(25, (2560.0, 1440.0)), Style { round: 10.0, unit: 1.33, ..Default::default() });
        for look in 1..LOOKS {
            let began = Instant::now();
            for f in 0..120 {
                let sheets: Vec<Sheet> = arrange(&scene(look, 25, f as f32 / 10.0, (2560.0, 1440.0)), &seats).into_iter().map(|c| Sheet { pose: c.pose, chosen: c.chosen, lifted: 1.0, fresh: 1.0, picture: Some(small[c.i].clone()), icon: None }).collect();
                gpu.draw(&onto, (2560.0, 1440.0), Some(&small[0]), 1.0, 1.0, &style, &sheets).unwrap();
            }
            _ = crate::wallpaper::read_back(&gpu.device, &gpu.context, &onto, (2560, 1440)).unwrap();
            println!("look {look}: {:.2} ms a frame", began.elapsed().as_secs_f32() * 1000.0 / 120.0);
        }
        let all = memory();
        gpu.rest(true);
        let kept = memory();
        drop(small);
        gpu.rest(true);
        println!("{before} MB before, {all} MB with all of it, {kept} MB when it rests, {} MB without the pictures", memory());
    }

    /// The stage on the real screen for about three seconds, with three windows of its own. Run by hand:
    /// `stage::tests::stage_for_real --exact --ignored --nocapture`. Pixels of the screen are only compared in memory.
    #[test]
    #[ignore]
    fn stage_for_real() {
        use windows::Win32::Graphics::Gdi::*;
        use windows::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext};
        use windows::core::w;
        static CLICKS: AtomicU32 = AtomicU32::new(0);
        static WHEELS: AtomicU32 = AtomicU32::new(0);
        static NEWS_GOT: [AtomicU32; 4] = [const { AtomicU32::new(0) }; 4];
        unsafe extern "system" fn proc(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
            unsafe {
                match message {
                    WM_PAINT => {
                        let mut paint = PAINTSTRUCT::default();
                        let dc = BeginPaint(window, &mut paint);
                        let mut r = RECT::default();
                        _ = GetClientRect(window, &mut r);
                        let brush = CreateSolidBrush(COLORREF(GetWindowLongPtrW(window, GWLP_USERDATA) as u32));
                        FillRect(dc, &r, brush);
                        FillRect(dc, &RECT { left: 40, top: 40, right: r.right / 2, bottom: r.bottom / 2 }, HBRUSH(GetStockObject(WHITE_BRUSH).0));
                        _ = DeleteObject(brush.into());
                        _ = EndPaint(window, &paint);
                        LRESULT(0)
                    }
                    WM_LBUTTONUP => {
                        CLICKS.fetch_add(1, Relaxed);
                        LRESULT(0)
                    }
                    WM_MOUSEWHEEL => {
                        WHEELS.fetch_add(1, Relaxed);
                        LRESULT(0)
                    }
                    WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
                    NEWS => {
                        if let Some(got) = NEWS_GOT.get(wparam.0) {
                            got.store(GetTickCount().max(1), Relaxed);
                        }
                        LRESULT(0)
                    }
                    _ => DefWindowProcW(window, message, wparam, lparam),
                }
            }
        }
        unsafe {
            _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            _ = CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED);
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), lpszClassName: w!("GlimtStageTry"), hCursor: LoadCursorW(None, IDC_ARROW).unwrap(), ..Default::default() });
            let pump = |millis: u64| {
                let until = Instant::now() + Duration::from_millis(millis);
                let mut message = MSG::default();
                while Instant::now() < until {
                    while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                        DispatchMessageW(&message);
                    }
                    shared().beat.store(GetTickCount(), Relaxed);
                    std::thread::sleep(Duration::from_millis(1));
                }
            };
            let mut monitor = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            let mut pointer = POINT::default();
            _ = GetCursorPos(&mut pointer);
            assert!(GetMonitorInfoW(MonitorFromPoint(pointer, MONITOR_DEFAULTTONEAREST), &mut monitor).as_bool());
            let r = monitor.rcMonitor;
            let (sw, sh) = (r.right - r.left, r.bottom - r.top);
            // Topmost, so that nothing of anyone else lies over them.
            let windows: Vec<HWND> = [0x00_90_50_20u32, 0x00_30_80_30, 0x00_30_40_a0].into_iter().enumerate().map(|(i, colour)| {
                let i = i as i32;
                let window = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW, w!("GlimtStageTry"), w!("Glimt – provfönster"), WS_OVERLAPPEDWINDOW | WS_VISIBLE, r.left + sw / 12 + i * sw * 3 / 10, r.top + sh / 6 + i * sh / 12, sw / 4, sh / 3, None, None, None, None).unwrap();
                SetWindowLongPtrW(window, GWLP_USERDATA, colour as isize);
                _ = InvalidateRect(Some(window), None, true);
                window
            }).collect();
            pump(400);
            let stage = CreateWindowExW(WS_EX_NOREDIRECTIONBITMAP | WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, w!("GlimtStageTry"), None, WS_POPUP, r.left, r.top, sw, sh, None, None, None, None).unwrap();
            SetLayeredWindowAttributes(stage, COLORREF(0), 255, LWA_ALPHA).unwrap();
            let guests: Vec<Guest> = windows.iter().map(|w| {
                let (seen, _) = crate::shell::seen(*w).unwrap();
                Guest { window: w.0 as isize, home: Some([seen.left, seen.top, seen.right, seen.bottom]), shape: ((seen.right - seen.left) as f32, (seen.bottom - seen.top) as f32), capture: true, icon: Default::default() }
            }).collect();
            // What is on the screen where the windows are, with the pixels kept in memory only.
            let looked = |guests: &[Guest]| -> Vec<u8> {
                let mut all = vec![];
                for [l, t, right, bottom] in guests.iter().filter_map(|g| g.home) {
                    let (wide, high) = (right - l, bottom - t);
                    let screen = GetDC(None);
                    let dc = CreateCompatibleDC(Some(screen));
                    let bitmap = CreateCompatibleBitmap(screen, wide, high);
                    let old = SelectObject(dc, bitmap.into());
                    _ = BitBlt(dc, 0, 0, wide, high, Some(screen), l, t, SRCCOPY | CAPTUREBLT);
                    SelectObject(dc, old);
                    let mut about = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: wide, biHeight: -high, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
                    let mut pixels = vec![0u8; (wide * high * 4) as usize];
                    GetDIBits(dc, bitmap, 0, high as u32, Some(pixels.as_mut_ptr() as _), &mut about, DIB_RGB_COLORS);
                    all.extend(pixels);
                    _ = DeleteObject(bitmap.into());
                    _ = DeleteDC(dc);
                    ReleaseDC(None, screen);
                }
                all
            };
            let differ = |a: &[u8], b: &[u8]| {
                let far = a.chunks(4).zip(b.chunks(4)).filter(|(a, b)| (0..3).any(|c| a[c].abs_diff(b[c]) > 24)).count();
                format!("{:.2} % of the pixels differ", far as f32 * 100.0 / (a.len() / 4).max(1) as f32)
            };
            let desktop = looked(&guests);
            let shared = shared();
            std::thread::spawn(move || work(shared));
            let began = GetTickCount();
            shared.set(|w| w.keep = true);
            while !shared.ready.load(Relaxed) && GetTickCount().wrapping_sub(began) < 5000 {
                pump(5);
            }
            println!("the device was ready after {} ms", GetTickCount().wrapping_sub(began));
            assert!(shared.ready.load(Relaxed), "no device, or capture without a frame is not allowed");
            let area = [r.left, r.top, r.right, r.bottom];
            let began = GetTickCount();
            let list = guests.clone();
            shared.set(|w| *w = Wish { turn: 1, phase: Phase::Warm, look: ORBIT, stage: stage.0 as isize, main: stage.0 as isize, area, guests: list, chosen: 1, goal: 1.0, keep: true, ..Default::default() });
            pump(80);
            // Slow at first, so that the first frame can be looked at before it has moved.
            let style = Style { round: 10.0, rim: [0.5, 0.75, 1.0], unit: sh as f32 / 1080.0, ..Default::default() };
            let asked = GetTickCount();
            shared.set(|w| (w.phase, w.pace, w.style) = (Phase::Shown, 0.1, style));
            while NEWS_GOT[READY].load(Relaxed) == 0 && GetTickCount().wrapping_sub(asked) < 2000 {
                pump(1);
            }
            let ready = NEWS_GOT[READY].load(Relaxed);
            assert!(ready != 0, "no first frame: CreateTargetForHwnd on a window of another thread may have failed (broken {})", shared.broken.load(Relaxed));
            println!("first frame {} ms after asking, {} ms after Alt+Tab; first picture of a window after {} ms", ready.wrapping_sub(asked), ready.wrapping_sub(began), shared.got.load(Relaxed).wrapping_sub(began) as i32);
            _ = ShowWindow(stage, SW_SHOWNOACTIVATE);
            _ = SetWindowPos(stage, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            _ = DwmFlush();
            println!("the first frame against the desktop: {}", differ(&desktop, &looked(&guests)));
            shared.set(|w| w.pace = 1.0);
            pump(700);
            let points: Vec<POINT> = (1..10).flat_map(|x| (1..10).map(move |y| POINT { x: r.left + sw * x / 10, y: r.top + sh * y / 10 })).collect();
            let ours = |points: &[POINT]| points.iter().filter(|p| WindowFromPoint(**p) == stage).count();
            println!("the stage has the pointer at {} of {} points", ours(&points), points.len());
            for chosen in [2, 0] {
                shared.set(|w| (w.goal, w.chosen) = (aim(ORBIT, 3, w.goal, chosen), chosen));
                pump(500);
            }
            let style = GetWindowLongW(stage, GWL_EXSTYLE) as u32;
            SetWindowLongW(stage, GWL_EXSTYLE, (style | WS_EX_TRANSPARENT.0) as i32);
            println!("with WS_EX_TRANSPARENT added, without SetWindowPos: {} points left", ours(&points));
            let ended = GetTickCount();
            shared.set(|w| (w.phase, w.top, w.target) = (Phase::Ending, 0, 1)); // a window that never comes in front, so the last frame is held
            pump(380);
            println!("the last frame against the desktop: {}", differ(&desktop, &looked(&guests)));
            while NEWS_GOT[GONE].load(Relaxed) == 0 && GetTickCount().wrapping_sub(ended) < 2000 {
                pump(5);
            }
            println!("gone {} ms after the ending began; {} clicks and {} turns of the wheel reached the stage", NEWS_GOT[GONE].load(Relaxed).wrapping_sub(ended) as i32, CLICKS.load(Relaxed), WHEELS.load(Relaxed));
            shared.set(|w| w.phase = Phase::Idle);
            _ = SetLayeredWindowAttributes(stage, COLORREF(0), 0, LWA_ALPHA);
            SetWindowLongW(stage, GWL_EXSTYLE, style as i32);
            println!("at alpha 0: {} points still with the stage", ours(&points));
            _ = DestroyWindow(stage);
            windows.into_iter().for_each(|w| _ = DestroyWindow(w));
            shared.set(|w| w.keep = false);
            pump(200);
        }
    }
}
