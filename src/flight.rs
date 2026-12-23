//! Windows on their way to and from the dock, drawn by the graphics card. One picture is taken of the window, and every frame is a single
//! drawing of it on a bent mesh. Doing it with many living slices of the window costs Windows itself more than there is time for.
//! The pictures only live on the graphics card, and are gone when the window is back.

use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use windows::Graphics::Capture::*;
use windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
use windows::Graphics::DirectX::DirectXPixelFormat;
use windows::Security::Authorization::AppCapabilityAccess::AppCapabilityAccessStatus;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct3D::{D3D_DRIVER_TYPE_HARDWARE, D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST};
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::DirectComposition::*;
use windows::Win32::Graphics::Dwm::{DWMWA_EXTENDED_FRAME_BOUNDS, DwmFlush, DwmGetWindowAttribute};
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::Graphics::Gdi::{MONITOR_DEFAULTTONEAREST, MonitorFromRect};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
use windows::Win32::System::WinRT::Direct3D11::{CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess};
use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{Interface, Result, factory, s, w};

const CORNERS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/flight-corners"));
const PICTURE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/flight-picture"));
/// As many corners as the finest mesh has.
const MOST: usize = 6 * 256;
/// Pictures of minimised windows that are kept, so that they can come back in the same way. Also the most that are kept at all.
const KEPT: usize = 2;
/// Nothing is kept on the graphics card for longer than this without a flight.
const REST: Duration = Duration::from_secs(5 * 60);

/// A corner of the mesh: where it is on the screen in pixels, and which part of the window it shows, from 0 to 1.
#[repr(C)]
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Corner {
    pub place: [f32; 2],
    pub at: [f32; 2],
}

pub struct Gpu {
    device: ID3D11Device,
    /// Two windows can fly at the same time, but only one of them is drawn at a time.
    context: Mutex<ID3D11DeviceContext>,
    maker: IDirect3DDevice,
    corners: ID3D11VertexShader,
    picture: ID3D11PixelShader,
    layout: ID3D11InputLayout,
    sampler: ID3D11SamplerState,
    kept: Mutex<Vec<(isize, Taken)>>,
    /// What is being taken before anybody has asked for it, and since when.
    ahead: Mutex<Vec<(isize, Instant, Arc<OnceLock<Option<Taken>>>)>>,
}

/// A picture of a window, and what it covered of the screen.
#[derive(Clone)]
pub struct Taken {
    view: ID3D11ShaderResourceView,
    pub covers: RECT,
}

// SAFETY: everything in it may be used from any thread. The device and the shaders are made for that, the capture takes its own lock in the
// device, and the context, which is not, lies behind a lock here.
unsafe impl Send for Gpu {}
unsafe impl Sync for Gpu {}

/// A test asks for the next frame by a name, and finds it here.
#[cfg(test)]
pub static WANTED: Mutex<Option<u32>> = Mutex::new(None);
#[cfg(test)]
#[allow(clippy::type_complexity)]
pub static PICTURED: Mutex<Option<(u32, u32, u32, Vec<u8>)>> = Mutex::new(None);

static GPU: Mutex<Option<Arc<Gpu>>> = Mutex::new(None);
static USED: Mutex<Option<Instant>> = Mutex::new(None);

fn used() {
    *USED.lock().unwrap() = Some(Instant::now());
}

/// Lets the device and every picture go when they are not wanted, or have not been used for a while. Never waits for the one that is being made.
pub fn rest(wanted: bool) {
    if !wanted || USED.lock().unwrap().is_some_and(|at| at.elapsed() > REST) {
        if let Ok(mut gpu) = GPU.try_lock() {
            *gpu = None;
        }
    }
    // A window that came back in another way than from the dock no longer looks as its picture. `FLYING` covers the moment between the picture and the minimising.
    if crate::shell::FLYING.load(std::sync::atomic::Ordering::Relaxed) == 0 && let Ok(gpu) = GPU.try_lock() && let Some(gpu) = &*gpu {
        gpu.kept.lock().unwrap().retain(|(w, _)| unsafe { IsIconic(HWND(*w as _)) }.as_bool());
    }
}

/// Made once and then ready, because it takes longer than anybody waits for a click.
pub fn gpu() -> Result<Arc<Gpu>> {
    used();
    let mut gpu = GPU.lock().unwrap();
    if let Some(gpu) = &*gpu && unsafe { gpu.device.GetDeviceRemovedReason() }.is_ok() {
        return Ok(gpu.clone());
    }
    // Windows would draw a yellow frame around a window that is looked at without this.
    if !GraphicsCaptureAccess::RequestAccessAsync(GraphicsCaptureAccessKind::Borderless)?.join().is_ok_and(|said| said == AppCapabilityAccessStatus::Allowed) {
        return Err(E_ACCESSDENIED.into());
    }
    let new = Arc::new(Gpu::new()?);
    *gpu = Some(new.clone());
    Ok(new)
}

/// The same, but only when it is ready. Nobody waits for it: the first window flies in the older way if it has to.
pub fn ready() -> Option<Arc<Gpu>> {
    let gpu = GPU.try_lock().ok()?;
    used();
    gpu.clone().filter(|gpu| unsafe { gpu.device.GetDeviceRemovedReason() }.is_ok())
}

impl Gpu {
    fn new() -> Result<Gpu> {
        unsafe {
            let (mut device, mut context) = (None, None);
            D3D11CreateDevice(None, D3D_DRIVER_TYPE_HARDWARE, HMODULE::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT, None, D3D11_SDK_VERSION, Some(&mut device), None, Some(&mut context))?;
            let device: ID3D11Device = device.unwrap();
            let context: ID3D11DeviceContext = context.unwrap();
            // Drawn by the processor it would be slower than the old way.
            if device.cast::<IDXGIDevice>()?.GetAdapter()?.cast::<IDXGIAdapter1>()?.GetDesc1()?.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0 {
                return Err(E_FAIL.into());
            }
            // The capture works on threads of its own with the same device.
            _ = context.cast::<ID3D11Multithread>()?.SetMultithreadProtected(true);
            let maker = CreateDirect3D11DeviceFromDXGIDevice(&device.cast::<IDXGIDevice>()?)?.cast()?;
            let (mut corners, mut picture, mut layout, mut sampler) = (None, None, None, None);
            device.CreateVertexShader(CORNERS, None, Some(&mut corners))?;
            device.CreatePixelShader(PICTURE, None, Some(&mut picture))?;
            let part = |name, offset| D3D11_INPUT_ELEMENT_DESC { SemanticName: name, SemanticIndex: 0, Format: DXGI_FORMAT_R32G32_FLOAT, InputSlot: 0, AlignedByteOffset: offset, InputSlotClass: D3D11_INPUT_PER_VERTEX_DATA, InstanceDataStepRate: 0 };
            device.CreateInputLayout(&[part(s!("POSITION"), 0), part(s!("TEXCOORD"), 8)], CORNERS, Some(&mut layout))?;
            // A window that is pressed together to an icon would flicker without its smaller copies.
            device.CreateSamplerState(&D3D11_SAMPLER_DESC { Filter: D3D11_FILTER_ANISOTROPIC, AddressU: D3D11_TEXTURE_ADDRESS_CLAMP, AddressV: D3D11_TEXTURE_ADDRESS_CLAMP, AddressW: D3D11_TEXTURE_ADDRESS_CLAMP, MaxAnisotropy: 8, ComparisonFunc: D3D11_COMPARISON_NEVER, MaxLOD: f32::MAX, ..Default::default() }, Some(&mut sampler))?;
            Ok(Gpu { device, context: Mutex::new(context), maker, corners: corners.unwrap(), picture: picture.unwrap(), layout: layout.unwrap(), sampler: sampler.unwrap(), kept: Default::default(), ahead: Default::default() })
        }
    }

    fn watch(&self, window: HWND, frames: i32) -> Result<(Direct3D11CaptureFramePool, GraphicsCaptureSession)> {
        let item: GraphicsCaptureItem = unsafe { factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()?.CreateForWindow(window)? };
        let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(&self.maker, DirectXPixelFormat::B8G8R8A8UIntNormalized, frames, item.Size()?)?;
        let session = pool.CreateCaptureSession(&item)?;
        session.SetIsBorderRequired(false)?;
        session.SetIsCursorCaptureEnabled(false)?;
        session.StartCapture()?;
        Ok((pool, session))
    }

    /// What a window looks like right now. A browser needs up to a tenth of a second to answer.
    pub fn take(&self, window: HWND) -> Result<Taken> {
        // A window that forbids pictures of itself would fly as an empty sheet.
        let mut hidden = 0u32;
        if unsafe { GetWindowDisplayAffinity(window, &mut hidden) }.is_ok() && hidden != 0 {
            return Err(E_ACCESSDENIED.into());
        }
        let covers = bounds(window)?;
        let (pool, session) = self.watch(window, 1)?;
        let since = Instant::now();
        let taken = loop {
            if let Ok(frame) = pool.TryGetNextFrame() {
                break self.keep(&frame, covers);
            }
            // Nobody waits longer than this for a window to answer. The older way needs no picture.
            if since.elapsed() > Duration::from_millis(120) {
                break Err(E_ABORT.into());
            }
            std::thread::sleep(Duration::from_millis(1));
        };
        _ = session.Close();
        _ = pool.Close();
        taken
    }

    /// Flies once where nobody sees it. The first time takes the graphics card a tenth of a second longer than the others.
    pub fn rehearse(self: &Arc<Gpu>) -> Result<()> {
        let (mut all, mut view) = (None, None);
        let about = D3D11_TEXTURE2D_DESC { Width: 64, Height: 64, MipLevels: 0, ArraySize: 1, Format: DXGI_FORMAT_B8G8R8A8_UNORM, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 }, Usage: D3D11_USAGE_DEFAULT, BindFlags: (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32, CPUAccessFlags: 0, MiscFlags: D3D11_RESOURCE_MISC_GENERATE_MIPS.0 as u32 };
        unsafe {
            self.device.CreateTexture2D(&about, None, Some(&mut all))?;
            self.device.CreateShaderResourceView(&all.unwrap(), None, Some(&mut view))?;
        }
        let covers = RECT { left: 0, top: 0, right: 64, bottom: 64 };
        let taken = Taken { view: view.unwrap(), covers };
        self.small(&taken)?;
        let stage = Stage::new(self.clone(), covers)?; // it is never shown
        let corner = |x: f32, y: f32| Corner { place: [x * 64.0, y * 64.0], at: [x, y] };
        for _ in 0..2 {
            stage.draw(&taken, &[corner(0.0, 0.0), corner(1.0, 0.0), corner(0.0, 1.0)], 1.0, true)?;
        }
        Ok(())
    }

    /// Takes the picture that is likely to be asked for next, so that it is there when it is.
    pub fn prepare(self: &Arc<Gpu>, window: HWND) {
        let cell = Arc::new(OnceLock::new());
        let mut ahead = self.ahead.lock().unwrap();
        ahead.clear();
        let mut kept = self.kept.lock().unwrap();
        let many = kept.len().saturating_sub(KEPT - 1);
        kept.drain(..many); // this one is the other
        drop(kept);
        ahead.push((window.0 as isize, Instant::now(), cell.clone()));
        drop(ahead);
        let (gpu, window) = (self.clone(), window.0 as isize);
        std::thread::spawn(move || {
            _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
            _ = cell.set(gpu.take(HWND(window as _)).ok());
        });
    }

    /// The picture that was taken ahead if there is a fresh one, and otherwise a new one.
    pub fn take_soon(&self, window: HWND) -> Result<Taken> {
        let ahead = self.ahead.lock().unwrap().pop();
        if let Some((_, since, cell)) = ahead.filter(|a| a.0 == window.0 as isize && a.1.elapsed() < Duration::from_millis(700)) {
            while cell.get().is_none() && since.elapsed() < Duration::from_millis(900) {
                std::thread::sleep(Duration::from_millis(1));
            }
            if let Some(Some(taken)) = cell.get() && bounds(window).is_ok_and(|now| now == taken.covers) {
                return Ok(taken.clone());
            }
        }
        self.take(window)
    }

    /// Waits until a window that has come back looks as it did, because many programs are empty until they have painted themselves again.
    /// Says whether it did in time. It may well look different now, so nobody waits for ever.
    pub fn until_back(&self, window: HWND, before: &Taken, most: Duration, current: &impl Fn() -> bool) -> bool {
        let since = Instant::now();
        let Ok(wanted) = self.small(before) else { return false };
        let Ok((pool, session)) = self.watch(window, 2) else { return false };
        let (mut back, mut last) = (false, None::<Instant>);
        // One that has painted something and then rests is ready too, even if it looks different now.
        while !back && current() && since.elapsed() < most && last.is_none_or(|last| last.elapsed() < Duration::from_millis(110)) {
            match pool.TryGetNextFrame() {
                Ok(frame) => {
                    last = Some(Instant::now());
                    back = self.keep(&frame, before.covers).and_then(|now| self.small(&now)).is_ok_and(|now| resembles(&wanted, &now));
                    #[cfg(test)]
                    println!("    a frame after {} ms: {back}", since.elapsed().as_millis());
                }
                Err(_) => std::thread::sleep(Duration::from_millis(2)),
            }
        }
        _ = session.Close();
        _ = pool.Close();
        back
    }

    /// The part of a window that lies on the main screen, `size` large. For wallpapers that cannot be copied in another way.
    pub fn copy(&self, window: HWND, (wide, high): (u32, u32)) -> Result<crate::draw::Picture> {
        let taken = self.take(window)?;
        let screen = unsafe { (GetSystemMetrics(SM_CXSCREEN) as f32, GetSystemMetrics(SM_CYSCREEN) as f32) };
        let (w, h, pixels) = self.smaller(&taken, |about, level| about.Width >> level <= ((taken.covers.right - taken.covers.left) as f32 / screen.0 * wide as f32 * 1.5) as u32)?;
        let step = (w as f32 / (taken.covers.right - taken.covers.left).max(1) as f32, h as f32 / (taken.covers.bottom - taken.covers.top).max(1) as f32);
        let mut out = Vec::with_capacity((wide * high * 4) as usize);
        for y in 0..high {
            for x in 0..wide {
                let at = |n: u32, all: u32, screen: f32, from: i32, step: f32, most: u32| (((n as f32 + 0.5) / all as f32 * screen - from as f32) * step - 0.5).clamp(0.0, most as f32 - 1.0);
                let (px, py) = (at(x, wide, screen.0, taken.covers.left, step.0, w), at(y, high, screen.1, taken.covers.top, step.1, h));
                let of = |x: u32, y: u32, c: usize| pixels[((y.min(h - 1) * w + x.min(w - 1)) * 4) as usize + c] as f32;
                let (l, t, u, v) = (px as u32, py as u32, px.fract(), py.fract());
                out.extend([0, 1, 2].map(|c| ((of(l, t, c) * (1.0 - u) + of(l + 1, t, c) * u) * (1.0 - v) + (of(l, t + 1, c) * (1.0 - u) + of(l + 1, t + 1, c) * u) * v) as u8));
                out.push(255);
            }
        }
        Ok(crate::draw::Picture { width: wide, height: high, pixels: out })
    }

    /// A very small copy that can be compared.
    fn small(&self, taken: &Taken) -> Result<(u32, u32, Vec<u8>)> {
        self.smaller(taken, |about, level| about.Width >> level <= 96)
    }

    /// The first of the smaller copies that is small enough.
    fn smaller(&self, taken: &Taken, enough: impl Fn(&D3D11_TEXTURE2D_DESC, u32) -> bool) -> Result<(u32, u32, Vec<u8>)> {
        unsafe {
            let all: ID3D11Texture2D = taken.view.GetResource()?.cast()?;
            let mut about = D3D11_TEXTURE2D_DESC::default();
            all.GetDesc(&mut about);
            let level = (0..about.MipLevels).find(|l| enough(&about, *l)).unwrap_or(0);
            let (wide, high) = ((about.Width >> level).max(1), (about.Height >> level).max(1));
            let mut copy = None;
            self.device.CreateTexture2D(&D3D11_TEXTURE2D_DESC { Width: wide, Height: high, MipLevels: 1, ArraySize: 1, Usage: D3D11_USAGE_STAGING, BindFlags: 0, CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32, MiscFlags: 0, ..about }, None, Some(&mut copy))?;
            let copy: ID3D11Texture2D = copy.unwrap();
            let context = self.context.lock().unwrap();
            context.CopySubresourceRegion(&copy, 0, 0, 0, 0, &all, level, None);
            let mut map = D3D11_MAPPED_SUBRESOURCE::default();
            context.Map(&copy, 0, D3D11_MAP_READ, 0, Some(&mut map))?;
            let rows = (0..high).flat_map(|y| std::slice::from_raw_parts((map.pData as *const u8).add((y * map.RowPitch) as usize), wide as usize * 4).to_vec()).collect();
            context.Unmap(&copy, 0);
            Ok((wide, high, rows))
        }
    }

    fn keep(&self, frame: &Direct3D11CaptureFrame, covers: RECT) -> Result<Taken> {
        unsafe {
            let now = frame.ContentSize()?;
            let from: ID3D11Texture2D = frame.Surface()?.cast::<IDirect3DDxgiInterfaceAccess>()?.GetInterface()?;
            let mut about = D3D11_TEXTURE2D_DESC::default();
            from.GetDesc(&mut about);
            let (wide, high) = ((now.Width.max(1) as u32).min(about.Width), (now.Height.max(1) as u32).min(about.Height));
            let (mut all, mut view) = (None, None);
            self.device.CreateTexture2D(&D3D11_TEXTURE2D_DESC { Width: wide, Height: high, MipLevels: 0, ArraySize: 1, Usage: D3D11_USAGE_DEFAULT, BindFlags: (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32, CPUAccessFlags: 0, MiscFlags: D3D11_RESOURCE_MISC_GENERATE_MIPS.0 as u32, ..about }, None, Some(&mut all))?;
            let all: ID3D11Texture2D = all.unwrap();
            self.device.CreateShaderResourceView(&all, None, Some(&mut view))?;
            let view: ID3D11ShaderResourceView = view.unwrap();
            let context = self.context.lock().unwrap();
            context.CopySubresourceRegion(&all, 0, 0, 0, 0, &from, 0, Some(&D3D11_BOX { left: 0, top: 0, front: 0, right: wide, bottom: high, back: 1 }));
            context.GenerateMips(&view);
            Ok(Taken { view, covers })
        }
    }

    /// Keeps the picture of a window that is minimised, for its way back.
    pub fn remember(&self, window: HWND, taken: &Taken) {
        let mut kept = self.kept.lock().unwrap();
        kept.retain(|(other, _)| *other != window.0 as isize && unsafe { IsWindow(Some(HWND(*other as _))) }.as_bool());
        kept.push((window.0 as isize, taken.clone()));
        let many = kept.len().saturating_sub(KEPT);
        kept.drain(..many);
    }

    /// Gives the picture back, once.
    pub fn recall(&self, window: HWND) -> Option<Taken> {
        let mut kept = self.kept.lock().unwrap();
        let i = kept.iter().position(|(other, _)| *other == window.0 as isize)?;
        Some(kept.remove(i).1)
    }
}

fn bounds(window: HWND) -> Result<RECT> {
    let mut covers = RECT::default();
    unsafe { DwmGetWindowAttribute(window, DWMWA_EXTENDED_FRAME_BOUNDS, &mut covers as *mut _ as _, size_of::<RECT>() as u32)? };
    Ok(covers)
}

/// Whether nearly everything is where it was. A cursor that blinks or a clock may differ, but not a window that is still empty.
fn resembles(a: &(u32, u32, Vec<u8>), b: &(u32, u32, Vec<u8>)) -> bool {
    let same = |x: u32, y: u32| x.abs_diff(y) <= 1;
    if !same(a.0, b.0) || !same(a.1, b.1) {
        return false;
    }
    let (wide, high) = (a.0.min(b.0), a.1.min(b.1));
    let at = |p: &(u32, u32, Vec<u8>), x: u32, y: u32, c: u32| p.2[((y * p.0 + x) * 4 + c) as usize];
    let other = (0..high).flat_map(|y| (0..wide).map(move |x| (x, y))).filter(|&(x, y)| (0..3).any(|c| at(a, x, y, c).abs_diff(at(b, x, y, c)) > 14)).count();
    other * 25 <= (wide * high) as usize
}

/// Where a window flies: only as large as its way, on top of everything or just behind `under`. Clicks go through it.
pub struct Stage {
    gpu: Arc<Gpu>,
    window: HWND,
    area: RECT,
    chain: IDXGISwapChain1,
    /// The screen that it is on, which says when it is ready for the next frame.
    screen: Option<IDXGIOutput>,
    target: ID3D11RenderTargetView,
    mesh: ID3D11Buffer,
    look: ID3D11Buffer,
    _shown: (IDCompositionDevice, IDCompositionTarget, IDCompositionVisual),
}

impl Drop for Stage {
    fn drop(&mut self) {
        _ = unsafe { DestroyWindow(self.window) };
    }
}

impl Stage {
    pub fn new(gpu: Arc<Gpu>, area: RECT) -> Result<Stage> {
        unsafe {
            let (wide, high) = ((area.right - area.left).max(1), (area.bottom - area.top).max(1));
            let style = WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT | WS_EX_LAYERED | WS_EX_NOREDIRECTIONBITMAP;
            let window = CreateWindowExW(style, w!("Static"), None, WS_POPUP, area.left, area.top, wide, high, None, None, None, None)?;
            let made = Self::fill(&gpu, window, (wide as u32, high as u32));
            let (chain, target, mesh, look, shown) = made.inspect_err(|_| _ = DestroyWindow(window))?;
            let on = MonitorFromRect(&area, MONITOR_DEFAULTTONEAREST);
            let screen = gpu.device.cast::<IDXGIDevice>().and_then(|card| card.GetAdapter()).ok().and_then(|card| (0..8).map_while(|i| card.EnumOutputs(i).ok()).find(|o| o.GetDesc().is_ok_and(|about| about.Monitor == on)));
            Ok(Stage { gpu, window, area, chain, screen, target, mesh, look, _shown: shown })
        }
    }

    #[allow(clippy::type_complexity)]
    unsafe fn fill(gpu: &Gpu, window: HWND, (wide, high): (u32, u32)) -> Result<(IDXGISwapChain1, ID3D11RenderTargetView, ID3D11Buffer, ID3D11Buffer, (IDCompositionDevice, IDCompositionTarget, IDCompositionVisual))> {
        unsafe {
            _ = SetLayeredWindowAttributes(window, COLORREF(0), 255, LWA_ALPHA);
            let card = gpu.device.cast::<IDXGIDevice>()?;
            let factory: IDXGIFactory2 = card.GetAdapter()?.GetParent()?;
            let about = DXGI_SWAP_CHAIN_DESC1 { Width: wide, Height: high, Format: DXGI_FORMAT_B8G8R8A8_UNORM, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 }, BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT, BufferCount: 2, Scaling: DXGI_SCALING_STRETCH, SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL, AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED, ..Default::default() };
            let chain = factory.CreateSwapChainForComposition(&gpu.device, &about, None)?;
            let back: ID3D11Texture2D = chain.GetBuffer(0)?;
            let (mut target, mut mesh, mut look) = (None, None, None);
            gpu.device.CreateRenderTargetView(&back, None, Some(&mut target))?;
            let buffer = |size: usize, bind: D3D11_BIND_FLAG| D3D11_BUFFER_DESC { ByteWidth: size as u32, Usage: D3D11_USAGE_DYNAMIC, BindFlags: bind.0 as u32, CPUAccessFlags: D3D11_CPU_ACCESS_WRITE.0 as u32, ..Default::default() };
            gpu.device.CreateBuffer(&buffer(MOST * size_of::<Corner>(), D3D11_BIND_VERTEX_BUFFER), None, Some(&mut mesh))?;
            gpu.device.CreateBuffer(&buffer(16, D3D11_BIND_CONSTANT_BUFFER), None, Some(&mut look))?;
            let shows: IDCompositionDevice = DCompositionCreateDevice(&card)?;
            let place = shows.CreateTargetForHwnd(window, true)?;
            let visual = shows.CreateVisual()?;
            visual.SetContent(&chain)?;
            place.SetRoot(&visual)?;
            shows.Commit()?;
            Ok((chain, target.unwrap(), mesh.unwrap(), look.unwrap(), (shows, place, visual)))
        }
    }

    /// How many frames have been on the screen, for a test.
    #[cfg(test)]
    pub fn seen(&self) -> (u32, u32) {
        let mut about = DXGI_FRAME_STATISTICS::default();
        let count = unsafe { self.chain.GetLastPresentCount() }.unwrap_or(0);
        _ = unsafe { self.chain.GetFrameStatistics(&mut about) };
        (count, about.PresentCount)
    }

    pub fn appear(&self, under: Option<HWND>) {
        _ = unsafe { SetWindowPos(self.window, under, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW) };
    }

    /// Draws one frame and waits until the screen is ready for the next one. With `soft` the sides of the window are smoothed.
    pub fn draw(&self, taken: &Taken, corners: &[Corner], opacity: f32, soft: bool) -> Result<()> {
        let (wide, high) = ((self.area.right - self.area.left).max(1) as f32, (self.area.bottom - self.area.top).max(1) as f32);
        let corners: Vec<Corner> = corners.iter().take(MOST).map(|c| Corner { place: [(c.place[0] - self.area.left as f32) / wide * 2.0 - 1.0, 1.0 - (c.place[1] - self.area.top as f32) / high * 2.0], at: c.at }).collect();
        unsafe {
            {
                let context = self.gpu.context.lock().unwrap();
                let write = |buffer: &ID3D11Buffer, from: *const u8, size: usize| -> Result<()> {
                    let mut map = D3D11_MAPPED_SUBRESOURCE::default();
                    context.Map(buffer, 0, D3D11_MAP_WRITE_DISCARD, 0, Some(&mut map))?;
                    std::ptr::copy_nonoverlapping(from, map.pData as *mut u8, size);
                    context.Unmap(buffer, 0);
                    Ok(())
                };
                write(&self.mesh, corners.as_ptr() as _, corners.len() * size_of::<Corner>())?;
                let look = [opacity.clamp(0.0, 1.0), soft as u8 as f32, 0.0, 0.0];
                write(&self.look, look.as_ptr() as _, 16)?;
                context.ClearRenderTargetView(&self.target, &[0.0; 4]);
                context.OMSetRenderTargets(Some(&[Some(self.target.clone())]), None);
                context.RSSetViewports(Some(&[D3D11_VIEWPORT { Width: wide, Height: high, MaxDepth: 1.0, ..Default::default() }]));
                context.IASetInputLayout(&self.gpu.layout);
                context.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
                context.IASetVertexBuffers(0, 1, Some(&Some(self.mesh.clone())), Some(&(size_of::<Corner>() as u32)), Some(&0));
                context.VSSetShader(&self.gpu.corners, None);
                context.PSSetShader(&self.gpu.picture, None);
                context.PSSetConstantBuffers(0, Some(&[Some(self.look.clone())]));
                context.PSSetSamplers(0, Some(&[Some(self.gpu.sampler.clone())]));
                context.PSSetShaderResources(0, Some(&[Some(taken.view.clone())]));
                context.Draw(corners.len() as u32, 0);
                #[cfg(test)]
                if let Some(wanted) = WANTED.lock().unwrap().take() {
                    let back: ID3D11Texture2D = self.chain.GetBuffer(0)?;
                    let pixels = crate::wallpaper::read_back(&self.gpu.device, &context, &back, (wide as u32, high as u32))?;
                    *PICTURED.lock().unwrap() = Some((wanted, wide as u32, high as u32, pixels));
                }
            }
            // One frame for each time that the screen is drawn, whatever speed it has. Without waiting hundreds would be made that nobody sees.
            self.chain.Present(0, DXGI_PRESENT(0)).ok()?;
            let waited = Instant::now();
            if self.screen.as_ref().is_none_or(|screen| screen.WaitForVBlank().is_err()) || waited.elapsed() < Duration::from_micros(200) {
                return DwmFlush(); // a screen that is off answers at once
            }
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The picture stays over a window that is still empty, and goes when what was there is back, also if a cursor blinks in it.
    #[test]
    fn an_empty_window_is_not_back_yet() {
        let page = |change: &dyn Fn(u32) -> bool| (64, 40, (0..64 * 40u32).flat_map(|i| if change(i) { [0, 0, 0, 255] } else { [(i % 64 * 3) as u8, 120, (i / 64 * 5) as u8, 255] }).collect::<Vec<u8>>());
        let before = page(&|_| false);
        assert!(resembles(&before, &before));
        assert!(resembles(&before, &page(&|i| i == 900 || i == 964)), "a cursor");
        assert!(!resembles(&before, &(64, 40, [57, 57, 59, 255].repeat(64 * 40))), "empty");
        assert!(!resembles(&before, &page(&|i| i > 64 * 20)), "half of it is painted");
        assert!(!resembles(&before, &(32, 40, vec![0; 32 * 40 * 4])), "another size");
    }
}
