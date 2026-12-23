//! The glass of the dock and the Control Center, drawn by the graphics card in a window of its own right under theirs, so that what moves
//! behind it moves in it at the same time. Windows tells when something has moved, and nothing is done while all is still.
//! `glass.rs` makes the same picture on the processor. That one is used while a surface opens or closes, and where this one cannot be had.

use crate::draw::{Backdrop, Order, Picture};
use crate::glass::{Eyes, Layer, SHARP, grown, layers, sharp_rim, smoke, under};
use std::collections::{HashMap, HashSet};
use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::Security::Authorization::AppCapabilityAccess::AppCapabilityAccessStatus;
use windows::Graphics::Capture::{GraphicsCaptureAccess, GraphicsCaptureAccessKind};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct3D::D3D_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::DirectComposition::*;
use windows::Win32::Graphics::Dwm::{DWMWA_EXTENDED_FRAME_BOUNDS, DwmFlush, DwmGetWindowAttribute};
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::Graphics::Gdi::{MONITOR_DEFAULTTONEAREST, MonitorFromRect};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows::Win32::System::Threading::{CreateEventW, INFINITE, SetEvent, WaitForSingleObject};
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetThreadDpiAwarenessContext};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{Interface, Result, w};

const CORNERS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/lens-corners"));
const COPY: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/lens-copy"));
const SOFTEN: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/lens-soften"));
const GLASS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/lens-glass"));

/// A surface with glass on it: which one, its window, where that lies, and every piece of glass.
#[derive(Clone, PartialEq)]
pub struct Pane {
    pub surface: usize,
    pub window: isize,
    pub at: [i32; 4],
    pub orders: Vec<Order>,
    /// See `glass::softness`.
    pub soft: usize,
    /// The window of the desktop if something moves on it, and otherwise 0. Then the picture of the wallpaper is enough.
    pub desktop: isize,
}

#[derive(Default)]
struct Wish {
    panes: Vec<Pane>,
    screen: (i32, i32),
    wallpaper: Option<Arc<Backdrop>>,
}

struct Shared {
    wish: Mutex<Wish>,
    /// An event of Windows, for a new wish or a new picture of a window.
    wake: isize,
    /// One bit for each surface whose glass is on the screen.
    ready: AtomicU64,
    works: AtomicBool,
}

#[derive(Default)]
pub struct Lens {
    shared: Option<Arc<Shared>>,
}

impl Lens {
    /// The glass there is to be from now on. `tell` is called when one of them can be seen, see `ready`.
    pub fn show(&mut self, panes: Vec<Pane>, screen: (i32, i32), wallpaper: &Option<Arc<Backdrop>>, tell: impl Fn() + Send + 'static) {
        if self.shared.is_none() {
            if panes.is_empty() {
                return;
            }
            let Ok(wake) = (unsafe { CreateEventW(None, false, false, None) }) else { return };
            let shared = Arc::new(Shared { wish: Default::default(), wake: wake.0 as isize, ready: AtomicU64::new(0), works: AtomicBool::new(false) });
            self.shared = Some(shared.clone());
            std::thread::spawn(move || _ = work(&shared, tell));
        }
        let shared = self.shared.as_ref().unwrap();
        let mut wish = shared.wish.lock().unwrap();
        let same = match (&wish.wallpaper, wallpaper) { (Some(a), Some(b)) => Arc::ptr_eq(a, b), (a, b) => a.is_none() && b.is_none() };
        if panes == wish.panes && screen == wish.screen && same {
            return;
        }
        // One that is taken away is not there from this moment on, however long it takes until it has gone.
        shared.ready.fetch_and(panes.iter().fold(0, |all, p| all | 1 << p.surface), Ordering::AcqRel);
        *wish = Wish { panes, screen, wallpaper: wallpaper.clone() };
        drop(wish);
        _ = unsafe { SetEvent(HANDLE(shared.wake as _)) };
    }

    /// It has been seen on this computer, so it can be counted on.
    pub fn works(&self) -> bool {
        self.shared.as_ref().is_some_and(|shared| shared.works.load(Ordering::Relaxed))
    }

    /// The glass of this surface is on the screen, so the surface itself can leave it out.
    pub fn ready(&self, surface: usize) -> bool {
        self.shared.as_ref().is_some_and(|shared| shared.ready.load(Ordering::Acquire) >> surface & 1 == 1)
    }
}

/// What Windows has told since it was looked at last. It tells the thread that asked, in the middle of its waiting.
#[derive(Default)]
struct News {
    /// Something has come, gone or changed its place in the pile, so all windows have to be asked about.
    pile: bool,
    /// These have only moved.
    moved: Vec<isize>,
}

thread_local! {
    static NEWS: RefCell<News> = RefCell::default();
}

extern "system" fn heard(_: HWINEVENTHOOK, event: u32, window: HWND, object: i32, _: i32, _: u32, _: u32) {
    // The pointer and the text cursor move all the time, and so does what lies inside of windows.
    if object != OBJID_WINDOW.0 || unsafe { GetWindowLongPtrW(window, GWL_STYLE) } as u32 & WS_CHILD.0 != 0 {
        return;
    }
    let mut process = 0;
    unsafe { GetWindowThreadProcessId(window, Some(&mut process)) };
    let own = process == std::process::id();
    NEWS.with_borrow_mut(|news| {
        if event != EVENT_OBJECT_LOCATIONCHANGE {
            // Glimt's own come and go too, but it says itself where they are.
            news.pile |= !own || event == EVENT_OBJECT_REORDER;
        } else if !own && !news.moved.contains(&(window.0 as isize)) {
            news.moved.push(window.0 as isize);
        }
    });
}

fn is_news() -> bool {
    NEWS.with_borrow(|news| news.pile || !news.moved.is_empty())
}

/// Follows those that have moved. Says no when all of them have to be asked about, because one has come near that was not there before.
fn follow(pile: &mut [Layer], moved: &[isize], areas: &[[i32; 4]]) -> bool {
    moved.iter().all(|&window| {
        let at = place_of(HWND(window as _));
        match pile.iter_mut().find(|l| l.window == window) {
            Some(layer) => match at {
                Some(at) => {
                    layer.place = at;
                    true
                }
                None => false, // minimised
            },
            None => !at.is_some_and(|r| unsafe { IsWindowVisible(HWND(window as _)) }.as_bool() && areas.iter().any(|a| r[0] < a[2] && r[2] > a[0] && r[1] < a[3] && r[3] > a[1])),
        }
    })
}

/// Where a window is seen. None for one that is minimised or gone.
fn place_of(window: HWND) -> Option<[i32; 4]> {
    let mut r = RECT::default();
    unsafe {
        (!IsIconic(window).as_bool() && DwmGetWindowAttribute(window, DWMWA_EXTENDED_FRAME_BOUNDS, &mut r as *mut _ as _, size_of::<RECT>() as u32).is_ok()).then_some([r.left, r.top, r.right, r.bottom])
    }
}

fn work(shared: &Shared, tell: impl Fn()) -> Result<()> {
    unsafe {
        _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        // Without this Windows draws a yellow frame around what is looked at, see `glass.rs`.
        if !GraphicsCaptureAccess::RequestAccessAsync(GraphicsCaptureAccessKind::Borderless)?.join().is_ok_and(|said| said == AppCapabilityAccessStatus::Allowed) {
            return Ok(());
        }
        let mut lasting = 0u32;
        let mut real = false;
        loop {
            while shared.wish.lock().unwrap().panes.is_empty() {
                WaitForSingleObject(HANDLE(shared.wake as _), INFINITE);
            }
            // The graphics card can be taken away, by a new driver for example. Then all of it is made once more, less often the more it fails.
            let began = Instant::now();
            let ended = look(shared, &tell);
            shared.ready.store(0, Ordering::Release);
            real |= shared.works.swap(false, Ordering::Relaxed);
            tell();
            if ended.is_ok() {
                lasting = 0; // glass that is wanted again does not have to wait
                continue;
            }
            lasting = if began.elapsed() > Duration::from_secs(60) { 0 } else { lasting + 1 };
            // While a driver is replaced Windows offers a stand-in card, so it is only given up if there never was a real one.
            if !real && ended.as_ref().is_err_and(|e| e.code() == E_NOTIMPL) {
                return ended; // there is no card that can do it
            }
            std::thread::sleep(Duration::from_secs((1 << lasting.min(6)) - 1).max(Duration::from_millis(300)));
        }
    }
}

/// What tells that windows have moved, for as long as there is glass that looks at them. Removed on the thread that set them, as Windows wants.
struct Hooks(Vec<HWINEVENTHOOK>);

impl Hooks {
    fn set() -> Hooks {
        let all = [(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND), (EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZEEND), (EVENT_OBJECT_SHOW, EVENT_OBJECT_REORDER), (EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_LOCATIONCHANGE), (EVENT_OBJECT_CLOAKED, EVENT_OBJECT_UNCLOAKED)];
        Hooks(all.map(|(first, last)| unsafe { SetWinEventHook(first, last, None, Some(heard), 0, 0, WINEVENT_OUTOFCONTEXT) }).to_vec())
    }
}

impl Drop for Hooks {
    fn drop(&mut self) {
        self.0.iter().for_each(|&hook| _ = unsafe { UnhookWinEvent(hook) });
    }
}

fn look(shared: &Shared, tell: &impl Fn()) -> Result<()> {
    let mut hooks = None;
    let wake = HANDLE(shared.wake as _);
    let mut eyes = Eyes::new()?;
    eyes.wake = Some(shared.wake);
    let card = Card::new(&eyes.device, &eyes.context)?;
    card.is_real()?;
    let mut stages: Vec<Stage> = vec![];
    let (mut wall, mut wallpaper) = (None::<ID3D11ShaderResourceView>, None::<Arc<Backdrop>>);
    let (mut pile, mut piled, mut active) = (vec![], None::<Instant>, Instant::now());
    let mut looked: Vec<[i32; 4]> = vec![];
    let mut saving = (Instant::now(), on_battery());
    let mut rest = 0;
    let mut desktop_seen = Instant::now();
    let mut last_screen = (0, 0);
    // Glass that did not come to its place is made anew, but not all the time: how often that has been, and when it was.
    let mut fallen: HashMap<usize, (u32, Instant)> = HashMap::new();
    loop {
        wait(wake, rest);
        if saving.0.elapsed() > Duration::from_secs(5) {
            saving = (Instant::now(), on_battery());
        }
        let (panes, screen, now) = {
            let wish = shared.wish.lock().unwrap();
            (wish.panes.clone(), wish.screen, wish.wallpaper.clone())
        };
        stages.retain(|s| panes.iter().any(|p| (p.surface, p.window) == (s.surface, s.under)));
        if std::mem::replace(&mut last_screen, screen) != screen {
            eyes.rest(); // after a change of the screen the pictures of windows can stop coming
        }
        if panes.is_empty() {
            if rest == 60_000 {
                return Ok(()); // nobody has wanted glass for a minute, so the graphics card is given back too
            }
            // What moves does not matter as long as there is no glass.
            piled = None; // nothing is heard from now on
            hooks = None;
            NEWS.take();
            eyes.rest();
            rest = 60_000;
            continue;
        }
        // A new driver takes the card away without a word while all is still.
        unsafe { card.device.GetDeviceRemovedReason() }?;
        hooks.get_or_insert_with(Hooks::set);
        let new_wall = !match (&wallpaper, &now) { (Some(a), Some(b)) => Arc::ptr_eq(a, b), (a, b) => a.is_none() && b.is_none() };
        if new_wall {
            wall = now.as_ref().map(|b| card.picture(b.sharp.as_ref().unwrap_or(&b.soft))).transpose()?;
            wallpaper = now;
        }
        let places: Vec<[i32; 4]> = panes.iter().map(|p| p.at).collect();
        // Asking about every window takes longer than drawing the glass, so it is only done when something has happened. Now and then
        // also without that, for what Windows does not tell.
        let news = NEWS.take();
        if news.pile || looked != places || piled.is_none_or(|p| p.elapsed() > Duration::from_millis(1500)) || !follow(&mut pile, &news.moved, &places) {
            pile = layers(&places);
            (piled, looked) = (Some(Instant::now()), places);
        }
        let mut desktop = 0;
        let behind: Vec<Vec<Layer>> = panes.iter().map(|p| {
            let glass = glass_of(p);
            let mut all = under(&pile, p.window, glass);
            // What moves on the desktop costs something as long as it is looked at, so it is not when nobody can see it.
            let hidden = all.iter().any(|l| l.place[0] <= glass[0] && l.place[1] <= glass[1] && l.place[2] >= glass[2] && l.place[3] >= glass[3]);
            if p.desktop != 0 && !hidden && let Some(place) = place_of(HWND(p.desktop as _)) {
                desktop = p.desktop;
                all.push(Layer { window: p.desktop, place, foreign: true });
                // Only the strip behind the glass is copied. When that grows there has to be a whole new picture.
                let need = grown(p.at, p.soft);
                let need = [need[0] - place[0], need[1] - place[1], need[2] - place[0], need[3] - place[1]];
                let have = eyes.parts.get(&p.desktop).copied();
                let all = have.map_or(need, |h| [h[0].min(need[0]), h[1].min(need[1]), h[2].max(need[2]), h[3].max(need[3])]);
                if have != Some(all) {
                    eyes.parts.insert(p.desktop, all);
                    eyes.forget(p.desktop);
                }
            }
            all
        }).collect();
        // Sixty times a second is as much as such a wallpaper moves, and without a cable less has to do.
        let pause = Duration::from_millis(if saving.1 { 50 } else { 15 });
        let too_soon = desktop != 0 && desktop_seen.elapsed() < pause;
        eyes.skip = too_soon.then_some(desktop);
        let wanted: HashSet<isize> = behind.iter().flatten().map(|l| l.window).collect();
        eyes.see(&wanted, &wanted, false, [0, 0]);
        if desktop != 0 && eyes.is_fresh(desktop) {
            desktop_seen = Instant::now();
        }
        let mut drawn = false;
        for (pane, behind) in panes.iter().zip(behind) {
            let i = match stages.iter().position(|s| s.surface == pane.surface) {
                Some(i) => i,
                None if fallen.get(&pane.surface).is_some_and(|f| f.1.elapsed() < Duration::from_secs(1 << f.0.min(5))) => continue,
                None => {
                    stages.push(Stage::new(&card, pane)?);
                    stages.len() - 1
                }
            };
            let stage = &mut stages[i];
            let key = (pane.clone(), behind);
            if (!new_wall || pane.desktop != 0) && stage.made.as_ref() == Some(&key) && !key.1.iter().any(|l| eyes.is_fresh(l.window)) {
                stage.stay_under();
                continue;
            }
            // Nothing is shown before there is something to show, and never when Windows does not let the desktop be looked at. Its own
            // glass lets what moves there through, and a copy would stand still.
            if pane.desktop != 0 && (wall.is_none() || stage.made.is_none()) && key.1.iter().any(|l| l.window == pane.desktop && (eyes.is_refused(l.window) || eyes.whole(l.window).is_none())) {
                stage.stay_under();
                continue;
            }
            // Not before every window behind it has been seen once either, or the wallpaper would flash there. Its own glass is right until then.
            if stage.made.is_none() && key.1.iter().any(|l| eyes.whole(l.window).is_none() && eyes.is_fresh(l.window)) {
                stage.stay_under();
                continue;
            }
            stage.fit(&card, pane.at)?;
            let seen: Vec<(ID3D11ShaderResourceView, [f32; 2], [i32; 4])> = key.1.iter().rev().filter_map(|l| {
                let (view, size) = card.view(eyes.whole(l.window)?).ok()?;
                Some((view, size, l.place))
            }).collect();
            card.paint(&stage.target, pane, screen, wall.as_ref(), &seen, &mut stage.scene)?;
            unsafe { stage.chain.Present(0, DXGI_PRESENT(0)).ok()? };
            #[cfg(test)]
            tests::SHOWN.lock().unwrap().push((Instant::now(), key.1.iter().map(|l| l.place).collect()));
            stage.stay_under();
            stage.made = Some(key);
            drawn = true;
        }
        // Glass that lies anywhere else than under its surface cannot be seen, so the surface has to paint its own again.
        let mut news = false;
        stages.retain(|stage| {
            let gone = stage.lost.is_some_and(|since| since.elapsed() > Duration::from_millis(150));
            if gone {
                shared.ready.fetch_and(!(1 << stage.surface), Ordering::AcqRel);
                let before = fallen.get(&stage.surface).filter(|f| f.1.elapsed() < Duration::from_secs(120)).map_or(0, |f| f.0 + 1);
                fallen.insert(stage.surface, (before, Instant::now()));
                news = true;
            }
            !gone
        });
        // Those that are seen for the first time, if they still are wanted.
        {
            let wish = shared.wish.lock().unwrap();
            for stage in &mut stages {
                let bit = 1u64 << stage.surface;
                if wish.panes.iter().any(|p| p.surface == stage.surface) && stage.made.is_some() && shared.ready.load(Ordering::Acquire) & bit == 0 {
                    if !stage.shown {
                        stage.shown = true;
                        stage.appear();
                    }
                    if stage.lost.is_some() {
                        continue;
                    }
                    shared.ready.fetch_or(bit, Ordering::AcqRel);
                    shared.works.store(true, Ordering::Relaxed);
                    news = true;
                }
            }
        }
        if news {
            _ = unsafe { DwmFlush() };
            tell();
        }
        if drawn {
            active = Instant::now();
        }
        if drawn && let Some(stage) = stages.first() {
            // Once for each time that the screen is drawn. What happens meanwhile is in the next one.
            stage.next_frame(saving.1);
            rest = 0;
        } else {
            // The first pictures of a window come without a word.
            let restless = stages.iter().any(|s| s.lost.is_some() || s.made.is_none()) || panes.len() != stages.len();
            rest = if restless { 50 } else if too_soon { pause.saturating_sub(desktop_seen.elapsed()).as_millis() as u32 + 1 } else if active.elapsed() < Duration::from_millis(60) { 4 } else { 1500 };
        }
    }
}

/// Where a pane has glass, without the see-through strip above a dock. Two pixels inside, so that a window which only touches it does not count.
fn glass_of(pane: &Pane) -> [i32; 4] {
    let [left, top, right, bottom] = pane.orders.iter().fold([f32::MAX, f32::MAX, f32::MIN, f32::MIN], |all, order| {
        let [x, y, w, h] = order.place;
        [all[0].min(x), all[1].min(y), all[2].max(x + w), all[3].max(y + h)]
    });
    [(left as i32 + 2).max(pane.at[0]), (top as i32 + 2).max(pane.at[1]), (right as i32 - 2).min(pane.at[2]), (bottom as i32 - 2).min(pane.at[3])]
}

/// Until something is heard that has to do with the glass, or the time is up. Windows also tells of every step of the pointer, and that is
/// no reason to do anything.
fn wait(wake: HANDLE, most: u32) {
    let began = Instant::now();
    loop {
        unsafe {
            let mut message = MSG::default();
            while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                DispatchMessageW(&message);
            }
            let left = most.saturating_sub(began.elapsed().as_millis() as u32);
            if is_news() && most < 60_000 || MsgWaitForMultipleObjectsEx(Some(&[wake]), left, QS_ALLINPUT, MWMO_INPUTAVAILABLE).0 != WAIT_OBJECT_0.0 + 1 || left == 0 {
                return;
            }
        }
    }
}

fn on_battery() -> bool {
    let mut power = SYSTEM_POWER_STATUS::default();
    unsafe { GetSystemPowerStatus(&mut power) }.is_ok() && power.ACLineStatus == 0
}

// ---------- drawing ----------

/// The numbers of the shader, in the same order.
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Numbers {
    area: [f32; 4],
    place: [f32; 4],
    shape: [f32; 4],
    light: [f32; 4],
    top: [f32; 4],
    bottom: [f32; 4],
    view: [f32; 4],
    more: [f32; 4],
    spot: [f32; 4],
    part: [f32; 4],
    weights: [[f32; 4]; 4],
}

const WHOLE: ([f32; 4], [f32; 4]) = ([-1.0, 1.0, 1.0, -1.0], [0.0, 0.0, 1.0, 1.0]);

/// A picture on the graphics card that can be drawn on and looked at.
struct Sheet {
    size: (u32, u32),
    #[cfg(test)]
    all: ID3D11Texture2D,
    target: ID3D11RenderTargetView,
    view: ID3D11ShaderResourceView,
}

pub(crate) struct Card {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    corners: ID3D11VertexShader,
    copy: ID3D11PixelShader,
    soften: ID3D11PixelShader,
    glass: ID3D11PixelShader,
    sampler: ID3D11SamplerState,
    over: ID3D11BlendState,
    flat: ID3D11RasterizerState,
    numbers: ID3D11Buffer,
}

impl Card {
    fn new(device: &ID3D11Device, context: &ID3D11DeviceContext) -> Result<Card> {
        unsafe {
            let (mut corners, mut sampler, mut over, mut flat, mut numbers) = (None, None, None, None, None);
            device.CreateVertexShader(CORNERS, None, Some(&mut corners))?;
            let picture = |code: &[u8]| -> Result<ID3D11PixelShader> {
                let mut shader = None;
                device.CreatePixelShader(code, None, Some(&mut shader))?;
                Ok(shader.unwrap())
            };
            device.CreateSamplerState(&D3D11_SAMPLER_DESC { Filter: D3D11_FILTER_MIN_MAG_LINEAR_MIP_POINT, AddressU: D3D11_TEXTURE_ADDRESS_CLAMP, AddressV: D3D11_TEXTURE_ADDRESS_CLAMP, AddressW: D3D11_TEXTURE_ADDRESS_CLAMP, MaxAnisotropy: 1, ComparisonFunc: D3D11_COMPARISON_NEVER, MaxLOD: f32::MAX, ..Default::default() }, Some(&mut sampler))?;
            let mut blend = D3D11_BLEND_DESC::default();
            blend.RenderTarget[0] = D3D11_RENDER_TARGET_BLEND_DESC { BlendEnable: true.into(), SrcBlend: D3D11_BLEND_ONE, DestBlend: D3D11_BLEND_INV_SRC_ALPHA, BlendOp: D3D11_BLEND_OP_ADD, SrcBlendAlpha: D3D11_BLEND_ONE, DestBlendAlpha: D3D11_BLEND_INV_SRC_ALPHA, BlendOpAlpha: D3D11_BLEND_OP_ADD, RenderTargetWriteMask: 15 };
            device.CreateBlendState(&blend, Some(&mut over))?;
            device.CreateRasterizerState(&D3D11_RASTERIZER_DESC { FillMode: D3D11_FILL_SOLID, CullMode: D3D11_CULL_NONE, DepthClipEnable: true.into(), ..Default::default() }, Some(&mut flat))?;
            device.CreateBuffer(&D3D11_BUFFER_DESC { ByteWidth: size_of::<Numbers>() as u32, Usage: D3D11_USAGE_DYNAMIC, BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32, CPUAccessFlags: D3D11_CPU_ACCESS_WRITE.0 as u32, ..Default::default() }, None, Some(&mut numbers))?;
            Ok(Card { device: device.clone(), context: context.clone(), corners: corners.unwrap(), copy: picture(COPY)?, soften: picture(SOFTEN)?, glass: picture(GLASS)?, sampler: sampler.unwrap(), over: over.unwrap(), flat: flat.unwrap(), numbers: numbers.unwrap() })
        }
    }

    /// Windows has a graphics card made of software for computers without one. That would be slower than the older way.
    /// No more than one picture is kept waiting for a real one either, so that a slow card shows fewer of them instead of late ones.
    fn is_real(&self) -> Result<()> {
        unsafe {
            let device = self.device.cast::<IDXGIDevice1>()?;
            if device.GetAdapter()?.GetDesc()?.VendorId == 0x1414 {
                return Err(E_NOTIMPL.into());
            }
            device.SetMaximumFrameLatency(1)
        }
    }

    fn picture(&self, picture: &Picture) -> Result<ID3D11ShaderResourceView> {
        let about = D3D11_TEXTURE2D_DESC { Width: picture.width, Height: picture.height, MipLevels: 1, ArraySize: 1, Format: DXGI_FORMAT_B8G8R8A8_UNORM, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 }, Usage: D3D11_USAGE_DEFAULT, BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32, ..Default::default() };
        let first = D3D11_SUBRESOURCE_DATA { pSysMem: picture.pixels.as_ptr() as _, SysMemPitch: picture.width * 4, SysMemSlicePitch: 0 };
        let mut all = None;
        unsafe { self.device.CreateTexture2D(&about, Some(&first), Some(&mut all))? };
        Ok(self.view(&all.unwrap())?.0)
    }

    fn view(&self, all: &ID3D11Texture2D) -> Result<(ID3D11ShaderResourceView, [f32; 2])> {
        unsafe {
            let (mut about, mut view) = (D3D11_TEXTURE2D_DESC::default(), None);
            all.GetDesc(&mut about);
            self.device.CreateShaderResourceView(all, None, Some(&mut view))?;
            Ok((view.unwrap(), [about.Width as f32, about.Height as f32]))
        }
    }

    fn sheet(&self, size: (u32, u32)) -> Result<Sheet> {
        unsafe {
            let (mut all, mut target) = (None, None);
            self.device.CreateTexture2D(&D3D11_TEXTURE2D_DESC { Width: size.0, Height: size.1, MipLevels: 1, ArraySize: 1, Format: DXGI_FORMAT_B8G8R8A8_UNORM, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 }, Usage: D3D11_USAGE_DEFAULT, BindFlags: (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32, ..Default::default() }, None, Some(&mut all))?;
            let all: ID3D11Texture2D = all.unwrap();
            self.device.CreateRenderTargetView(&all, None, Some(&mut target))?;
            Ok(Sheet { size, view: self.view(&all)?.0, target: target.unwrap(), #[cfg(test)] all })
        }
    }

    fn draw(&self, target: &ID3D11RenderTargetView, size: (u32, u32), with: &ID3D11PixelShader, over: bool, from: [Option<&ID3D11ShaderResourceView>; 2], numbers: &Numbers) -> Result<()> {
        unsafe {
            let context = &self.context;
            let mut map = D3D11_MAPPED_SUBRESOURCE::default();
            context.Map(&self.numbers, 0, D3D11_MAP_WRITE_DISCARD, 0, Some(&mut map))?;
            std::ptr::copy_nonoverlapping(numbers, map.pData as *mut Numbers, 1);
            context.Unmap(&self.numbers, 0);
            // What is drawn on may not be looked at any more.
            context.PSSetShaderResources(0, Some(&[None, None]));
            context.OMSetRenderTargets(Some(&[Some(target.clone())]), None);
            context.OMSetBlendState(over.then_some(&self.over), None, u32::MAX);
            context.RSSetState(&self.flat);
            context.RSSetViewports(Some(&[D3D11_VIEWPORT { Width: size.0 as f32, Height: size.1 as f32, MaxDepth: 1.0, ..Default::default() }]));
            context.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP);
            context.VSSetShader(&self.corners, None);
            context.PSSetShader(with, None);
            let all = [Some(self.numbers.clone())];
            context.VSSetConstantBuffers(0, Some(&all));
            context.PSSetConstantBuffers(0, Some(&all));
            context.PSSetSamplers(0, Some(&[Some(self.sampler.clone())]));
            context.PSSetShaderResources(0, Some(&from.map(|view| view.cloned())));
            context.Draw(4, 0);
            Ok(())
        }
    }

    /// Every piece of glass of a surface, with the windows that lie behind it, the furthest first.
    #[allow(clippy::type_complexity)]
    fn paint(&self, target: &ID3D11RenderTargetView, pane: &Pane, screen: (i32, i32), wall: Option<&ID3D11ShaderResourceView>, windows: &[(ID3D11ShaderResourceView, [f32; 2], [i32; 4])], scene: &mut Vec<Sheet>) -> Result<()> {
        const FINE: i32 = crate::glass::FINE;
        let [left, top, right, bottom] = grown(pane.at, pane.soft);
        let half = (((right - left).max(FINE) / FINE) as u32, ((bottom - top).max(FINE) / FINE) as u32);
        if scene.first().is_none_or(|sheet| sheet.size != half) {
            *scene = (0..3).map(|_| self.sheet(half)).collect::<Result<_>>()?;
        }
        let view = [left as f32, top as f32, (half.0 as i32 * FINE) as f32, (half.1 as i32 * FINE) as f32];
        let spot = |[l, t, r, b]: [f32; 4]| [(l - view[0]) / view[2] * 2.0 - 1.0, 1.0 - (t - view[1]) / view[3] * 2.0, (r - view[0]) / view[2] * 2.0 - 1.0, 1.0 - (b - view[1]) / view[3] * 2.0];
        unsafe { self.context.ClearRenderTargetView(&scene[0].target, &[0.0, 0.0, 0.0, 1.0]) };
        if let Some(wall) = wall {
            let part = [view[0] / screen.0 as f32, view[1] / screen.1 as f32, (view[0] + view[2]) / screen.0 as f32, (view[1] + view[3]) / screen.1 as f32];
            self.draw(&scene[0].target, half, &self.copy, false, [Some(wall), None], &Numbers { spot: WHOLE.0, part, ..Default::default() })?;
        }
        for (window, size, place) in windows {
            let place = place.map(|n| n as f32);
            let part = [0.0, 0.0, (place[2] - place[0]) / size[0], (place[3] - place[1]) / size[1]];
            self.draw(&scene[0].target, half, &self.copy, true, [Some(window), None], &Numbers { spot: spot(place), part, ..Default::default() })?;
        }
        let mut soft = 0;
        if pane.soft > SHARP {
            let weights = weights(pane.soft - 1);
            for (from, to, way, smoke) in [(0, 1, [1.0 / half.0 as f32, 0.0], smoke(pane.soft) as f32 / 100.0), (1, 2, [0.0, 1.0 / half.1 as f32], 0.0)] {
                self.draw(&scene[to].target, half, &self.soften, false, [Some(&scene[from].view), None], &Numbers { spot: WHOLE.0, part: WHOLE.1, light: [way[0], way[1], 0.0, 0.0], more: [1.0, 0.0, 0.0, smoke], weights, ..Default::default() })?;
            }
            soft = 2;
        }
        unsafe { self.context.ClearRenderTargetView(target, &[0.0; 4]) };
        let area = [pane.at[0] as f32, pane.at[1] as f32, (pane.at[2] - pane.at[0]).max(1) as f32, (pane.at[3] - pane.at[1]).max(1) as f32];
        for order in &pane.orders {
            let [x, y, w, h] = order.place;
            let to = |px: f32, py: f32| ((px - area[0]) / area[2] * 2.0 - 1.0, 1.0 - (py - area[1]) / area[3] * 2.0);
            let (from, end) = (to(x - 1.0, y - 1.0), to(x + w + 1.0, y + h + 1.0));
            let numbers = Numbers { area, place: order.place, shape: order.shape, light: order.light, top: order.top, bottom: order.bottom, view, more: [order.shown, (pane.soft == SHARP) as u8 as f32, sharp_rim(pane.soft) as u8 as f32, 0.0], spot: [from.0, from.1, end.0, end.1], part: WHOLE.1, ..Default::default() };
            self.draw(target, (area[2] as u32, area[3] as u32), &self.glass, true, [Some(&scene[soft].view), Some(&scene[0].view)], &numbers)?;
        }
        Ok(())
    }
}

/// The same softness as `draw::blur` has, which goes over the picture three times: how much each neighbour counts, from the middle and out.
fn weights(radius: usize) -> [[f32; 4]; 4] {
    let radius = radius.min(4) as i32; // no more of them fit
    let mut all = vec![0.0f32; 33];
    all[16] = 1.0;
    for _ in 0..3 {
        all = (0..33).map(|i| (-radius..=radius).filter_map(|d| all.get((i + d) as usize)).sum::<f32>() / (2 * radius + 1) as f32).collect();
    }
    std::array::from_fn(|a| std::array::from_fn(|b| all[16 + a * 4 + b]))
}

// ---------- the window it is seen in ----------

/// Right under the window of the surface. Clicks go through it.
struct Stage {
    surface: usize,
    under: isize,
    window: HWND,
    at: [i32; 4],
    chain: IDXGISwapChain1,
    target: ID3D11RenderTargetView,
    screen: Option<IDXGIOutput>,
    scene: Vec<Sheet>,
    /// What is on it now.
    made: Option<(Pane, Vec<Layer>)>,
    shown: bool,
    lost: Option<Instant>,
    _seen: (IDCompositionDevice, IDCompositionTarget, IDCompositionVisual),
}

impl Drop for Stage {
    fn drop(&mut self) {
        _ = unsafe { DestroyWindow(self.window) };
    }
}

impl Stage {
    fn new(card: &Card, pane: &Pane) -> Result<Stage> {
        unsafe {
            let at = pane.at;
            let size = ((at[2] - at[0]).max(1), (at[3] - at[1]).max(1));
            let layer = if on_top(HWND(pane.window as _)) { WS_EX_TOPMOST } else { WINDOW_EX_STYLE(0) };
            let window = CreateWindowExW(layer | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT | WS_EX_LAYERED | WS_EX_NOREDIRECTIONBITMAP, w!("Static"), None, WS_POPUP, at[0], at[1], size.0, size.1, None, None, None, None)?;
            let made = (|| -> Result<_> {
                _ = SetLayeredWindowAttributes(window, COLORREF(0), 255, LWA_ALPHA);
                let dxgi = card.device.cast::<IDXGIDevice>()?;
                let factory: IDXGIFactory2 = dxgi.GetAdapter()?.GetParent()?;
                let about = DXGI_SWAP_CHAIN_DESC1 { Width: size.0 as u32, Height: size.1 as u32, Format: DXGI_FORMAT_B8G8R8A8_UNORM, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 }, BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT, BufferCount: 2, Scaling: DXGI_SCALING_STRETCH, SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL, AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED, ..Default::default() };
                let chain = factory.CreateSwapChainForComposition(&card.device, &about, None)?;
                let target = target_of(card, &chain)?;
                let shows: IDCompositionDevice = DCompositionCreateDevice(&dxgi)?;
                let place = shows.CreateTargetForHwnd(window, true)?;
                let visual = shows.CreateVisual()?;
                visual.SetContent(&chain)?;
                place.SetRoot(&visual)?;
                shows.Commit()?;
                Ok((chain, target, (shows, place, visual)))
            })();
            let (chain, target, seen) = made.inspect_err(|_| _ = DestroyWindow(window))?;
            let on = MonitorFromRect(&RECT { left: at[0], top: at[1], right: at[2], bottom: at[3] }, MONITOR_DEFAULTTONEAREST);
            let screen = card.device.cast::<IDXGIDevice>().and_then(|d| d.GetAdapter()).ok().and_then(|a| (0..8).map_while(|i| a.EnumOutputs(i).ok()).find(|o| o.GetDesc().is_ok_and(|about| about.Monitor == on)));
            Ok(Stage { surface: pane.surface, under: pane.window, window, at, chain, target, screen, scene: vec![], made: None, shown: false, lost: None, _seen: seen })
        }
    }

    fn fit(&mut self, card: &Card, at: [i32; 4]) -> Result<()> {
        if at == self.at {
            return Ok(());
        }
        let size = |r: [i32; 4]| ((r[2] - r[0]).max(1), (r[3] - r[1]).max(1));
        let (wide, high) = size(at);
        unsafe {
            if size(at) != size(self.at) {
                // Nothing may hold on to the old ones.
                card.context.OMSetRenderTargets(Some(&[None]), None);
                let old = std::mem::replace(&mut self.target, card.sheet((1, 1))?.target);
                drop(old);
                card.context.ClearState();
                card.context.Flush();
                self.chain.ResizeBuffers(0, wide as u32, high as u32, DXGI_FORMAT_UNKNOWN, DXGI_SWAP_CHAIN_FLAG(0))?;
                self.target = target_of(card, &self.chain)?;
            }
            _ = SetWindowPos(self.window, None, at[0], at[1], wide, high, SWP_NOACTIVATE | SWP_NOZORDER);
        }
        self.at = at;
        Ok(())
    }

    fn appear(&mut self) {
        unsafe {
            _ = ShowWindow(self.window, SW_SHOWNOACTIVATE);
        }
        self.stay_under();
    }

    /// Other windows come in front and are put behind all the time, and nothing may come between the glass and what lies on it.
    /// Remembers since when it has not come to its place.
    fn stay_under(&mut self) {
        if self.shown {
            self.lost = if put_under(self.window, HWND(self.under as _)) { None } else { self.lost.or(Some(Instant::now())) };
        }
    }

    /// Without its cable a computer gets sixty pictures a second and not more, or the battery would pay for them.
    fn next_frame(&self, saving: bool) {
        let began = Instant::now();
        if saving {
            std::thread::sleep(Duration::from_millis(12));
        }
        // A screen that is off answers at once.
        if self.screen.as_ref().is_none_or(|screen| unsafe { screen.WaitForVBlank() }.is_err()) || began.elapsed() < Duration::from_micros(100) {
            _ = unsafe { DwmFlush() };
        }
    }
}

fn on_top(window: HWND) -> bool {
    unsafe { GetWindowLongPtrW(window, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 != 0 }
}

/// Puts a window right under another one, if it is not there already. Says whether it is there afterwards.
/// Windows says yes to everything here and does not always do it. One that is put under the lowest of those that stay on top can lose its place
/// among them, and asking for that place again does nothing until it has been given up.
fn put_under(window: HWND, over: HWND) -> bool {
    let there = || on_top(window) == on_top(over) && next_seen(over) == Some(window);
    let put = |after: HWND| _ = unsafe { SetWindowPos(window, Some(after), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE) };
    for _ in 0..4 {
        if there() {
            return true;
        }
        if on_top(over) != on_top(window) {
            put(HWND_NOTOPMOST);
            if on_top(over) {
                put(HWND_TOPMOST);
            }
        }
        put(over);
    }
    there()
}

/// The window that is seen right under another one. There are many between them that are never shown.
fn next_seen(window: HWND) -> Option<HWND> {
    let mut at = window;
    for _ in 0..200 {
        at = unsafe { GetWindow(at, GW_HWNDNEXT) }.ok().filter(|next| !next.is_invalid())?;
        if unsafe { IsWindowVisible(at) }.as_bool() {
            return Some(at);
        }
    }
    None
}

fn target_of(card: &Card, chain: &IDXGISwapChain1) -> Result<ID3D11RenderTargetView> {
    unsafe {
        let (back, mut target): (ID3D11Texture2D, _) = (chain.GetBuffer(0)?, None);
        card.device.CreateRenderTargetView(&back, None, Some(&mut target))?;
        Ok(target.unwrap())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// When each picture was given to Windows, and where the windows were in it.
    #[allow(clippy::type_complexity)]
    pub static SHOWN: Mutex<Vec<(Instant, Vec<[i32; 4]>)>> = Mutex::new(vec![]);

    #[test]
    fn only_what_reaches_the_glass_lies_behind_it() {
        let piece = |place| Order { place, shape: [0.0; 4], light: [0.0; 4], top: [0.0; 4], bottom: [0.0; 4], shown: 1.0 };
        // A dock with names above its glass, and one at the side whose glass goes beyond the screen.
        let pane = |at, place| Pane { surface: 0, window: 0, at, orders: vec![piece(place)], soft: 1, desktop: 0 };
        assert_eq!(glass_of(&pane([0, 962, 1920, 1080], [500.0, 1000.0, 900.0, 70.0])), [502, 1002, 1398, 1068]);
        assert_eq!(glass_of(&pane([0, 0, 300, 1080], [-20.0, 200.0, 90.0, 600.0])), [0, 202, 68, 798]);
    }

    /// What can be seen of the desktop itself, with whatever wallpaper program there is.
    #[test]
    #[ignore]
    fn the_desktop_can_be_looked_at() {
        _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
        let window = unsafe { FindWindowW(w!("Progman"), None) }.unwrap();
        let mut eyes = Eyes::new().unwrap();
        let all = HashSet::from([window.0 as isize]);
        let (began, mut many) = (Instant::now(), 0);
        while began.elapsed() < Duration::from_secs(3) {
            eyes.see(&all, &all, false, [0, 0]);
            many += (eyes.is_fresh(window.0 as isize) && eyes.whole(window.0 as isize).is_some()) as usize;
            std::thread::sleep(Duration::from_millis(4));
        }
        let Some(whole) = eyes.whole(window.0 as isize) else { panic!("nothing of it") };
        let mut about = D3D11_TEXTURE2D_DESC::default();
        unsafe { whole.GetDesc(&mut about) };
        let pixels = crate::wallpaper::read_back(&eyes.device, &eyes.context, whole, (about.Width, about.Height)).unwrap();
        println!("{many} pictures in 3 s, {}x{}, place {:?}", about.Width, about.Height, place_of(window));
        let g = crate::draw::Gfx::new().unwrap();
        crate::draw::save_png(&g.images, "glimt-desktop-seen.png", about.Width, about.Height, &pixels).unwrap();
    }

    /// The graphics card and the processor make the same picture, or everything would jump when one takes over from the other.
    #[test]
    fn both_ways_look_the_same() {
        use crate::draw::{Gfx, rect};
        _ = unsafe { CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED) };
        let Ok(eyes) = Eyes::new() else { return }; // a computer without a graphics card has only one way
        let card = Card::new(&eyes.device, &eyes.context).unwrap();
        let (wide, high, zoom) = (1200, 300, 2.0);
        let mut wall = Picture { width: 960, height: 540, pixels: vec![255; 960 * 540 * 4] };
        for (i, p) in wall.pixels.chunks_exact_mut(4).enumerate() {
            let (x, y) = ((i % 960) as i32, (i / 960) as i32);
            // Soft colours with sharp shapes in them: stripes, a white field and a black one.
            let c = if (x / 40 + y / 60) % 5 == 0 { [250, 250, 250] } else if (x / 70) % 4 == 1 { [0, 0, 0] } else { [(x / 4) as u8, (y / 3) as u8, 120] };
            p[..3].copy_from_slice(&c);
        }
        let backdrop = Backdrop::new(wall);
        let screen = (1920, 1080);
        let at = [300, 700, 300 + wide, 700 + high];
        for (name, soft, tint, control) in [("klart", 1, 0.72, false), ("normalt", 2, 1.0, false), ("reglage", 1, 0.72, true), ("kort", 5, 1.0, true)] {
            let mut g = Gfx::new().unwrap();
            (g.light, g.bends, g.tint) = ([1.0; 3], true, tint);
            g.light_shadow.set(true);
            g.screen = (screen.0 as f32 / zoom, screen.1 as f32 / zoom);
            g.origin = (at[0] as f32 / zoom, at[1] as f32 / zoom);
            g.surface.set(Some(0));
            g.put_behind(&crate::glass::sample_desktop(&backdrop, 0, screen, at, soft));
            let pixels = g.canvas(wide, high, zoom, |g| if control {
                g.control_glass(rect(20., 20., 240., 110.), 26., None, soft == 1);
                g.control_glass(rect(300., 30., 60., 60.), 30., None, soft == 1);
            } else {
                g.glass_bar(rect(20., 40., 540., 60.), 15., None, false);
            }, |_, p| Ok(p.to_vec())).unwrap();
            let orders = g.orders.take();
            assert_eq!(orders.len(), 1 + control as usize);
            let sheet = card.sheet((wide as u32, high as u32)).unwrap();
            let pane = Pane { surface: 0, window: 0, at, orders: orders.clone(), soft, desktop: 0 };
            let wall = card.picture(backdrop.sharp.as_ref().unwrap()).unwrap();
            card.paint(&sheet.target, &pane, screen, Some(&wall), &[], &mut vec![]).unwrap();
            let drawn = crate::wallpaper::read_back(&card.device, &card.context, &sheet.all, sheet.size).unwrap();
            crate::draw::save_png(&g.images, &format!("glimt-mac-kort-{name}.png"), wide as u32, high as u32, &drawn).unwrap();
            crate::draw::save_png(&g.images, &format!("glimt-mac-processor-{name}.png"), wide as u32, high as u32, &pixels).unwrap();
            // Inside of the pieces. Around them there is a shadow that only the surface has.
            let (mut far, mut many, mut worst) = (0u64, 0u64, 0);
            for order in &orders {
                let [x, y, w, h] = order.place;
                let inset = order.shape[0] * 0.3 + 1.0;
                for py in (y - at[1] as f32 + inset) as usize..(y - at[1] as f32 + h - inset) as usize {
                    for px in (x - at[0] as f32 + inset) as usize..(x - at[0] as f32 + w - inset) as usize {
                        for c in 0..3 {
                            let i = (py * wide as usize + px) * 4 + c;
                            let d = pixels[i].abs_diff(drawn[i]);
                            (far, many, worst) = (far + d as u64, many + 1, worst.max(d));
                        }
                    }
                }
            }
            println!("{name}: {:.2} of 255 apart on the average, {worst} at most", far as f32 / many as f32);
            assert!((far as f32) < 2.5 * many as f32, "{name}: {} {many}", far);
        }
    }

    /// The glass comes right under its surface, also when that is the lowest of all windows that stay on top, and comes back from wherever it has
    /// been put. Uses windows that can hardly be seen.
    #[test]
    #[ignore]
    fn the_glass_finds_its_place() {
        unsafe {
            let make = |layer: WINDOW_EX_STYLE| {
                let window = CreateWindowExW(layer | WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT, w!("Static"), None, WS_POPUP, 0, 0, 24, 24, None, None, None, None).unwrap();
                _ = SetLayeredWindowAttributes(window, COLORREF(0), 1, LWA_ALPHA);
                _ = ShowWindow(window, SW_SHOWNOACTIVATE);
                window
            };
            let put = |window: HWND, after: HWND| _ = SetWindowPos(window, Some(after), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            let (mut hard, mut simple, mut lowered, mut slow) = (0, 0, 0, vec![]);
            for round in 0..20 {
                // On a thread of its own, as in Glimt. A thread that already has a window on top gets the next one there too.
                let (say, hear) = std::sync::mpsc::channel();
                std::thread::spawn(move || {
                    say.send(make(WS_EX_TOPMOST).0 as isize).unwrap();
                    let mut message = MSG::default();
                    while GetMessageW(&mut message, None, 0, 0).as_bool() { DispatchMessageW(&message); }
                });
                let (dock, glass) = (HWND(hear.recv().unwrap() as _), make(WINDOW_EX_STYLE(0)));
                assert!(on_top(dock));
                let mut last = dock;
                while let Ok(next) = GetWindow(last, GW_HWNDNEXT) {
                    if !on_top(next) { break; }
                    last = next;
                }
                if last != dock && round % 2 == 0 { put(dock, last); }
                if !on_top(dock) { lowered += 1; }
                // Windows is the least willing with one that has been seen for a moment, as glass that has been painted has.
                std::thread::sleep(Duration::from_millis(60));
                // The simple way, as it was before.
                put(glass, HWND_TOPMOST);
                put(glass, dock);
                simple += !(on_top(glass) && next_seen(dock) == Some(glass)) as u32;
                for lost in [None, Some(HWND_NOTOPMOST), Some(HWND_BOTTOM), Some(HWND_TOPMOST)] {
                    if let Some(place) = lost { put(glass, place); }
                    let since = Instant::now();
                    let mut tries = 1;
                    while !put_under(glass, dock) && since.elapsed() < Duration::from_millis(500) {
                        tries += 1;
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    if tries > 1 { slow.push((tries, since.elapsed().as_millis())); }
                    hard += !put_under(glass, dock) as u32;
                }
                // The dock itself can leave those on top.
                put(dock, HWND_NOTOPMOST);
                hard += !put_under(glass, dock) as u32;
                _ = (DestroyWindow(glass), PostMessageW(Some(dock), WM_CLOSE, WPARAM(0), LPARAM(0)));
            }
            println!("the way before failed {simple} times of 20, this one {hard} times of 100. The dock itself was lowered {lowered} times. More than one go: {slow:?}");
            assert_eq!(hard, 0);
        }
    }

    /// A window of another program is moved about behind the glass. Shows two small windows for some seconds.
    #[test]
    #[ignore]
    fn how_late_is_the_glass() {
        use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
        let time = || unsafe {
            let [mut a, mut b, mut kernel, mut user] = [FILETIME::default(); 4];
            _ = GetProcessTimes(GetCurrentProcess(), &mut a, &mut b, &mut kernel, &mut user);
            [kernel, user].iter().map(|t| ((t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64) as f64 / 10_000.0).sum::<f64>()
        };
        unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
        let script = "Add-Type -AssemblyName System.Windows.Forms; $f = New-Object Windows.Forms.Form; $f.Text = 'GlimtLateTest'; $f.FormBorderStyle = 'None'; $f.StartPosition = 'Manual'; $f.Left = 200; $f.Top = 200; $f.Width = 900; $f.Height = 400; $f.BackColor = 'SteelBlue'; $f.TopMost = $true; $t = New-Object Windows.Forms.Timer; $t.Interval = 20000; $t.Add_Tick({ $f.Close() }); $t.Start(); [void]$f.ShowDialog()";
        let mut other = std::process::Command::new("powershell").args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", script]).spawn().unwrap();
        let window = (0..200).find_map(|_| unsafe {
            std::thread::sleep(Duration::from_millis(100));
            FindWindowW(None, w!("GlimtLateTest")).ok()
        }).expect("the other window");
        std::thread::sleep(Duration::from_millis(700));
        let at = [400, 400, 1100, 520];
        // On a thread that answers Windows, as that of Glimt does.
        let (say, hear) = std::sync::mpsc::channel();
        std::thread::spawn(move || unsafe {
            SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            let own = CreateWindowExW(WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT, w!("Static"), None, WS_POPUP, at[0], at[1], 700, 120, None, None, None, None).unwrap();
            _ = SetLayeredWindowAttributes(own, COLORREF(0), 1, LWA_ALPHA);
            _ = ShowWindow(own, SW_SHOWNOACTIVATE);
            _ = SetWindowPos(own, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            say.send(own.0 as isize).unwrap();
            let mut message = MSG::default();
            while GetMessageW(&mut message, None, 0, 0).as_bool() {
                DispatchMessageW(&message);
            }
        });
        let own = HWND(hear.recv().unwrap() as _);
        let order = Order { place: [410.0, 410.0, 680.0, 100.0], shape: [30.0, 0.9, 0.1, 1.5], light: [0.12, 0.48, 0.95, 0.015], top: [0.0; 4], bottom: [0.0; 4], shown: 1.0 };
        let pane = Pane { surface: 3, window: own.0 as isize, at, orders: vec![order], soft: 1, desktop: 0 };
        let screen = unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) };
        let wall = Some(Arc::new(Backdrop::new(Picture { width: 960, height: 540, pixels: [90, 60, 30, 255].repeat(960 * 540) })));
        let mut lens = Lens::default();
        let began = Instant::now();
        lens.show(vec![pane.clone()], screen, &wall, || {});
        while !lens.ready(3) && began.elapsed() < Duration::from_secs(5) {
            std::thread::sleep(Duration::from_millis(1));
        }
        assert!(lens.ready(3), "it is seen");
        println!("the first one after {} ms", began.elapsed().as_millis());
        std::thread::sleep(Duration::from_millis(900));
        let mut r = RECT::default();
        _ = unsafe { GetWindowRect(window, &mut r) };
        let mut late = vec![];
        for step in 1..=40 {
            // A pause now and then, because the first movement after a rest is the hardest.
            std::thread::sleep(Duration::from_millis(if step % 8 == 0 { 500 } else { 23 }));
            let left = r.left + step * 3;
            let asked = Instant::now();
            _ = unsafe { SetWindowPos(window, None, left, r.top, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE) };
            let moved = Instant::now();
            let mut real = RECT::default(); // on a scaled screen Windows rounds it
            _ = unsafe { windows::Win32::Graphics::Dwm::DwmGetWindowAttribute(window, windows::Win32::Graphics::Dwm::DWMWA_EXTENDED_FRAME_BOUNDS, &mut real as *mut _ as _, size_of::<RECT>() as u32) };
            let left = real.left;
            let seen = loop {
                if let Some(at) = SHOWN.lock().unwrap().iter().rev().find(|s| s.0 >= asked && s.1.iter().any(|p| p[0] == left)).map(|s| s.0) {
                    break Some(at.saturating_duration_since(moved).as_secs_f32() * 1000.0);
                }
                if moved.elapsed() > Duration::from_secs(1) {  break None; }
                std::thread::sleep(Duration::from_micros(300));
            };
            if seen.is_none() {
                let chain: Vec<String> = std::iter::successors(Some(own), |w| next_seen(*w)).take(6).map(|w| { let mut c = [0u16; 40]; let n = unsafe { GetClassNameW(w, &mut c) } as usize; format!("{} {:?} top {}", String::from_utf16_lossy(&c[..n]), place_of(w), on_top(w)) }).collect();
                println!("step {step}: wanted {left}, seen {:?}, ready {}, order {chain:#?}", SHOWN.lock().unwrap().last().map(|s| s.1.clone()), lens.ready(3));
            }
            late.push(seen.expect("it follows"));
        }
        let rests: Vec<String> = late.iter().skip(7).step_by(8).map(|l| format!("{l:.1}")).collect();
        late.sort_by(f32::total_cmp);
        println!("late by {:.1} ms in the middle, {:.1} at most; after a rest {rests:?}", late[late.len() / 2], late[late.len() - 1]);
        let mut costs = vec![];
        for moves in [false, true] {
            std::thread::sleep(Duration::from_millis(900));
            SHOWN.lock().unwrap().clear();
            let (from, began) = (time(), Instant::now());
            for turn in 0.. {
                if began.elapsed() > Duration::from_secs(3) { break; }
                if moves {
                    _ = unsafe { SetWindowPos(window, None, r.left - turn % 40, r.top, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE) };
                }
                std::thread::sleep(Duration::from_millis(4));
            }
            costs.push(SHOWN.lock().unwrap().len());
            println!("moving {moves}: {:.0} ms of the processor in 3 s, {} pictures", time() - from, costs.last().unwrap());
        }
        // Right under the window it belongs to, and back there when something has put it elsewhere.
        let under = next_seen(own).unwrap();
        for place in [HWND_BOTTOM, HWND_NOTOPMOST] {
            _ = unsafe { SetWindowPos(under, Some(place), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE) };
            let since = Instant::now();
            while next_seen(own) != Some(under) && since.elapsed() < Duration::from_secs(3) { std::thread::sleep(Duration::from_millis(1)); }
            println!("moving back to its place took {} ms", since.elapsed().as_millis());
            assert!(next_seen(own) == Some(under) && on_top(under) && lens.ready(3));
        }
        let mut place = RECT::default();
        _ = unsafe { GetWindowRect(under, &mut place) };
        lens.show(vec![], screen, &wall, || {});
        assert!(!lens.ready(3));
        std::thread::sleep(Duration::from_millis(300));
        let gone = !unsafe { IsWindow(Some(under)) }.as_bool();
        _ = unsafe { PostMessageW(Some(own), WM_CLOSE, WPARAM(0), LPARAM(0)) };
        _ = other.kill();
        assert!(place == RECT { left: at[0], top: at[1], right: at[2], bottom: at[3] } && gone, "{place:?} {gone}");
        assert!(costs[0] <= 3, "nothing is drawn while all is still: {}", costs[0]);
    }
}
