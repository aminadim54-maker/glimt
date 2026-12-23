//! Drawing with Direct2D on a device of its own in software: no graphics driver is loaded, which keeps memory low.
//! The simpler way, `CreateDCRenderTarget`, waits for a thread of Windows itself, which stood in line for up to half a second when
//! other programs had much to do.

#[path = "liquid.rs"]
mod liquid;
pub use liquid::Order;

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ffi::c_void;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_WARP;
use windows::Win32::Graphics::Direct3D11::{D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_CREATE_DEVICE_SINGLETHREADED, D3D11_SDK_VERSION, D3D11CreateDevice, ID3D11Device};
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Dxgi::IDXGIDevice3;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::Win32::UI::WindowsAndMessaging::{HICON, ULW_ALPHA, UpdateLayeredWindow};
use windows::core::{BOOL, HSTRING, Interface, PCWSTR, Result, w};
use windows_numerics::{Matrix3x2, Vector2};

use crate::logic::{Rgb, light_color, light_side};
use crate::sys::top_down_bitmap;

pub type Rect = D2D_RECT_F;

/// Below this alpha a pixel is not seen, but it would still catch the pointer.
const FAINT: u8 = 20;

/// Makes faint pixels fully clear, except inside `keep`, given in the units of `scale`. Some places catch clicks with one step of alpha on purpose.
pub fn clear_faint(pixels: &mut [u8], width: usize, keep: &[Rect], scale: f32) {
    if width == 0 {
        return;
    }
    let keep: Vec<[usize; 4]> = keep.iter().map(|r| [r.left, r.top, r.right, r.bottom].map(|v| (v * scale).max(0.0).round() as usize)).collect();
    for (y, line) in pixels.chunks_exact_mut(width * 4).enumerate() {
        let inside: Vec<(usize, usize)> = keep.iter().filter(|k| k[1] <= y && y < k[3]).map(|k| (k[0], k[2])).collect();
        for (x, pixel) in line.chunks_exact_mut(4).enumerate() {
            if pixel[3] != 0 && pixel[3] < FAINT && !inside.iter().any(|&(left, right)| left <= x && x < right) {
                pixel.fill(0);
            }
        }
    }
}

pub fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect { left: x, top: y, right: x + w, bottom: y + h }
}

pub fn contains(r: &Rect, x: f32, y: f32) -> bool {
    x >= r.left && x < r.right && y >= r.top && y < r.bottom
}

pub type Color = D2D1_COLOR_F;

pub const fn white(a: f32) -> Color {
    Color { r: 1.0, g: 1.0, b: 1.0, a }
}

/// White that stays white in every theme, for words on a picture.
pub const fn bright(a: f32) -> Color {
    Color { r: 0.999, g: 0.999, b: 0.999, a }
}

/// Words on something in the colour of the desktop.
pub const INK: Color = Color { r: 0.05, g: 0.06, b: 0.09, a: 1.0 };

/// What the colours of a part become in the style that it wears. Everything is written as if it lay on dark glass: white words,
/// `Gfx::light` for what is chosen, and `INK` on top of that.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Theme {
    pub ink: Rgb,
    pub accent: Rgb,
    pub on_accent: Rgb,
}

pub fn tone([r, g, b]: Rgb, a: f32) -> Color {
    Color { r, g, b, a }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Align {
    Left,
    Center,
    Right,
    /// Several lines from the top left corner.
    Page,
}

const PIXELS: D2D1_PIXEL_FORMAT = D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED };

/// The same glass with a dark veil over what is bright, so that white words can be read on it.
fn shaded(finish: liquid::Finish, ambient: f32) -> liquid::Finish {
    let shade = 0.42 * smooth(0.22, 0.80, ambient);
    let mix = |c: Color| {
        let a = c.a + (1.0 - c.a) * shade;
        let at = |from: f32, dark: f32| if a > 0.0 { (from * c.a * (1.0 - shade) + dark * shade) / a } else { 0.0 };
        Color { r: at(c.r, 0.05), g: at(c.g, 0.055), b: at(c.b, 0.07), a }
    };
    liquid::Finish { top: mix(finish.top), bottom: mix(finish.bottom), ..finish }
}

fn smooth(from: f32, to: f32, x: f32) -> f32 {
    let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

impl Picture {
    /// A piece of it.
    pub fn part(&self, x: u32, y: u32, width: u32, height: u32) -> Picture {
        let pixels = (y..y + height).flat_map(|row| {
            let from = ((row * self.width + x) * 4) as usize;
            &self.pixels[from..from + width as usize * 4]
        }).copied().collect();
        Picture { width, height, pixels }
    }
}

pub struct Gfx {
    factory: ID2D1Factory,
    /// Both are the same: what paints, and what chooses the canvas for it.
    target: ID2D1RenderTarget,
    context: ID2D1DeviceContext,
    device: IDXGIDevice3,
    write: IDWriteFactory,
    /// Whether the Windows 11 fonts for text and symbols are installed.
    modern: bool,
    symbols: bool,
    pub images: IWICImagingFactory,
    fonts: RefCell<HashMap<(u32, i32, u8, bool), IDWriteTextFormat>>,
    wallpaper: Option<ID2D1Bitmap>,
    /// What the wallpaper here was made from, for the one who puts windows on it.
    pub backdrop: Option<std::sync::Arc<Backdrop>>,
    /// The soft and the sharp one with the windows that lie behind the glass, once there has been one.
    over: [Option<ID2D1Bitmap>; 2],
    /// What clear glass shows of the windows behind it, for each surface.
    fine: HashMap<usize, Fine>,
    /// Some of them were thrown away since `lost_behind` was asked, and have to be made again.
    lost: bool,
    /// The surface that is painted now.
    pub surface: Cell<Option<usize>>,
    /// For each of them, whether what lies behind it is bright, and how far its glass has come from dark to light.
    days: HashMap<usize, (bool, f32)>,
    /// Windows can lie behind what is painted now, and not only the wallpaper.
    pub windows: Cell<bool>,
    /// Something of what lies behind has been painted.
    pub glassy: Cell<bool>,
    /// Screen size and the position of the surface being drawn, in unscaled units.
    pub screen: (f32, f32),
    pub origin: (f32, f32),
    /// Where the surface lies on the canvas. Only the test picture uses anything but zero.
    pub offset: (f32, f32),
    /// Places drawn almost clear on purpose, so that the user can drag by them. See `catch`.
    catches: RefCell<Vec<Rect>>,
    /// The glass of the surface that is painted is drawn by the graphics card in a window under it, so it is left out here.
    pub hollow: Cell<bool>,
    /// Every piece of glass that has been painted, or left out, since this was emptied.
    pub orders: RefCell<Vec<Order>>,
    /// What is painted now is shown this large, about this point.
    pressed: Cell<(f32, f32, f32)>,
    /// See `smaller`: where it is drawn, and how large.
    small: Cell<(f32, f32, f32)>,
    /// Set by a test that wants to know which texts are cut or lie on each other. Those are kept in `bad_texts`.
    #[cfg(test)]
    pub hears: Cell<bool>,
    #[cfg(test)]
    pub bad_texts: RefCell<Vec<String>>,
    /// The texts on the canvas that is painted: where the ink of each is, and whether it was cut.
    #[cfg(test)]
    said: RefCell<Vec<(String, Rect, bool)>>,
    pub light: Rgb,
    pub side: f32,
    /// How dark the glass is, 1 for the usual look.
    pub tint: f32,
    /// The wallpaper with its details left, for glass that bends it. None while no style does.
    sharp: Option<ID2D1Bitmap>,
    /// The style bends the wallpaper, so a sharper copy of it is worth its memory.
    pub bends: bool,
    /// Only the wallpaper lies behind what is painted now, so the glass can be clear: what moves there is seen at once.
    pub clear: Cell<bool>,
    /// Words and symbols get a soft shadow, because nothing lies between them and the wallpaper.
    pub floating: Cell<bool>,
    pub light_shadow: Cell<bool>,
    /// How round the corners are: 1 as they are written, 0 for right angles. Circles stay round.
    pub corners: Cell<f32>,
    pub theme: Cell<Option<Theme>>,
    /// Words are written like in an old terminal.
    pub typed: Cell<bool>,
    /// For the few words that are not in the usual letters.
    pub face: Cell<Face>,
    /// The latest canvases, the oldest first: making a new one for every picture takes as long as much of the painting.
    /// The small ones are those of the widgets, which are painted again and again, so they live on.
    canvases: RefCell<Vec<Canvas>>,
    /// How many canvases have been made, for the tests.
    #[cfg(test)]
    pub made: Cell<u32>,
    rims: RefCell<Vec<(liquid::Lens, ID2D1Bitmap)>>,
    bevels: RefCell<Vec<(liquid::Bevel, ID2D1Bitmap)>>,
    curves: RefCell<Vec<(liquid::Curve, liquid::Bends)>>,
    /// Those with no live picture behind them.
    pieces: Pieces,
    /// See `kept`.
    kept: RefCell<Option<(Looks, ID2D1Bitmap)>>,
    /// See `lamps`.
    lamps: std::cell::OnceCell<Option<ID2D1Bitmap>>,
    /// See `emblem`.
    emblem: std::cell::OnceCell<Option<ID2D1Bitmap>>,
    /// See `depth_card`.
    depth_card: std::cell::OnceCell<Option<ID2D1Bitmap>>,
    /// The file that the wallpaper was read from, when it was written, and the size it was read in.
    read: Option<(String, Option<std::time::SystemTime>, (u32, u32))>,
    /// Counts the wallpapers.
    turn: u32,
}

/// Finished pieces of glass: their form, how they are finished and where on the screen they lie.
type Pieces = RefCell<Vec<((liquid::Curve, liquid::Finish, (f32, f32)), ID2D1Bitmap)>>;

/// Live windows behind one surface: the picture, and what it covers of the screen in pixels.
pub(crate) struct Fine {
    picture: Picture,
    crisp: Option<Picture>,
    covers: [f32; 4],
    /// What each piece of glass made of it: its form, and where it lies.
    pieces: Pieces,
}

/// Both come with every Windows 11.
#[derive(Clone, Copy, PartialEq)]
pub enum Face {
    Plain,
    Poster,
    Hand,
}

/// Everything that small pictures of docks take their look from, and where they lie.
#[derive(PartialEq)]
struct Looks {
    turn: u32,
    light: Rgb,
    theme: Option<Theme>,
    numbers: [f32; 12],
}

struct Canvas {
    size: (i32, i32),
    /// What is painted on, and what it is copied to so that the pixels can be read.
    drawn: ID2D1Bitmap1,
    read: ID2D1Bitmap1,
    /// The finished picture as the windows take it.
    picture: Dib,
    painted: Instant,
}

/// A bitmap of BGRA rows from the top, with a DC to paint on it. It stays chosen there: to choose one takes a lock that all programs share,
/// and one that gets no processor can hold it for seconds. `UpdateLayeredWindow` takes it as well, so a picture still waits then, only once instead of three times.
pub struct Dib {
    pub dc: HDC,
    bitmap: HBITMAP,
    old: HGDIOBJ,
    bits: *mut u8,
    pub wide: i32,
    pub high: i32,
}

impl Dib {
    pub fn new(wide: i32, high: i32) -> Option<Dib> {
        unsafe {
            let dc = CreateCompatibleDC(None);
            if dc.is_invalid() {
                return None;
            }
            let mut bits: *mut c_void = std::ptr::null_mut();
            let Ok(bitmap) = CreateDIBSection(Some(dc), &top_down_bitmap(wide, high), DIB_RGB_COLORS, &mut bits, None, 0) else {
                _ = DeleteDC(dc);
                return None;
            };
            let old = SelectObject(dc, bitmap.into());
            Some(Dib { dc, bitmap, old, bits: bits as *mut u8, wide, high })
        }
    }

    pub fn pixels(&self) -> &[u8] {
        // SAFETY: the bitmap is wide * high * 4 bytes and lives as long as this.
        unsafe { std::slice::from_raw_parts(self.bits, self.wide as usize * self.high as usize * 4) }
    }

    pub fn pixels_mut(&mut self) -> &mut [u8] {
        // SAFETY: as above, and nothing else holds them while this borrow does.
        unsafe { std::slice::from_raw_parts_mut(self.bits, self.wide as usize * self.high as usize * 4) }
    }
}

impl Drop for Dib {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            _ = DeleteObject(self.bitmap.into());
            _ = DeleteDC(self.dc);
        }
    }
}

/// Up to this many bytes a canvas is small.
const SMALL: i32 = 1 << 20;
/// What is painted every second, such as the clock on a screen with a large scale, has a canvas that is as good as new.
const LATELY: Duration = Duration::from_millis(1500);

fn bytes(canvas: &Canvas) -> i32 {
    canvas.size.0 * canvas.size.1 * 4
}

/// The canvas for a side of what changes its size all the time. A new canvas as large as the screen takes a fortieth of a second to make, so not each size gets its own.
pub fn roomy(side: i32) -> i32 {
    (side as u32).next_multiple_of(64) as i32
}

/// Whether there is memory for a picture of so many bytes, and for what is painted on it. Windows takes the whole drawing away for good
/// when it gets no memory, see `lost`, so as much is asked for first in a way that only fails.
fn spare(bytes: usize) -> Result<()> {
    #[cfg(test)]
    if tests::CARELESS.get() {
        return Ok(());
    }
    let mut room: Vec<u8> = vec![];
    room.try_reserve_exact(bytes + (32 << 20)).map_err(|_| E_OUTOFMEMORY)?;
    drop(std::hint::black_box(room));
    Ok(())
}

/// Gives a see-through window its place and its picture.
fn hang(window: HWND, at: (i32, i32), size: (i32, i32), picture: HDC, opacity: f32) -> Result<()> {
    unsafe { UpdateLayeredWindow(window, None, Some(&POINT { x: at.0, y: at.1 }), Some(&SIZE { cx: size.0, cy: size.1 }), Some(picture), Some(&POINT::default()), COLORREF(0), Some(&blend(opacity)), ULW_ALPHA) }
}

/// The four panes of Windows, among the symbols although the icon font has none like it.
pub const PANES: &str = "\u{F8FE}";

impl Gfx {
    pub fn new() -> Result<Self> {
        unsafe {
            let factory: ID2D1Factory1 = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let mut device = None;
            // Its own threads make large panels three to six times quicker to draw, so they are not turned off.
            D3D11CreateDevice(None, D3D_DRIVER_TYPE_WARP, HMODULE::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_SINGLETHREADED, None, D3D11_SDK_VERSION, Some(&mut device), None, None)?;
            let device: IDXGIDevice3 = device.ok_or(E_POINTER)?.cast()?;
            let context = factory.CreateDevice(&device)?.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
            let target: ID2D1RenderTarget = context.cast()?;
            target.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            let write: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            // Smooth in both directions, with a little extra contrast for light text on dark glass.
            target.SetTextRenderingParams(&write.CreateCustomRenderingParams(1.6, 0.7, 0.0, DWRITE_PIXEL_GEOMETRY_FLAT, DWRITE_RENDERING_MODE_NATURAL_SYMMETRIC)?);
            let mut fonts = None;
            write.GetSystemFontCollection(&mut fonts, false)?;
            let exists = |name: PCWSTR| {
                let (mut index, mut found) = (0, BOOL(0));
                fonts.as_ref().is_some_and(|f| f.FindFamilyName(name, &mut index, &mut found).is_ok()) && found.as_bool()
            };
            let (modern, symbols) = (exists(w!("Segoe UI Variable Text")), exists(w!("Segoe Fluent Icons")));
            Ok(Gfx {
                factory: factory.cast()?,
                target,
                context,
                device,
                write,
                modern,
                symbols,
                images: CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?,
                fonts: Default::default(),
                wallpaper: None,
                backdrop: None,
                over: [None, None],
                fine: HashMap::new(),
                lost: false,
                surface: Cell::new(None),
                days: HashMap::new(),
                windows: Cell::new(false),
                glassy: Cell::new(false),
                screen: (1.0, 1.0),
                origin: (0.0, 0.0),
                offset: (0.0, 0.0),
                catches: RefCell::new(vec![]),
                hollow: Cell::new(false),
                orders: Default::default(),
                pressed: Cell::new((0.0, 0.0, 1.0)),
                small: Cell::new((0.0, 0.0, 1.0)),
                #[cfg(test)]
                hears: Cell::default(),
                #[cfg(test)]
                bad_texts: RefCell::default(),
                #[cfg(test)]
                said: RefCell::default(),
                light: [1.0; 3],
                side: 0.0,
                tint: 1.0,
                sharp: None,
                bends: false,
                clear: Cell::new(false),
                floating: Cell::new(false),
                light_shadow: Cell::new(false),
                corners: Cell::new(1.0),
                theme: Cell::new(None),
                typed: Cell::new(false), face: Cell::new(Face::Plain),
                rims: Default::default(),
                bevels: Default::default(),
                curves: Default::default(),
                pieces: Default::default(),
                kept: Default::default(),
                lamps: Default::default(),
                emblem: Default::default(),
                depth_card: Default::default(),
            read: None,
            turn: 0,
            canvases: RefCell::new(vec![]),
            #[cfg(test)]
            made: Cell::new(0),
            })
        }
    }

    pub fn set_hour(&mut self, hour: f32) {
        (self.light, self.side) = (light_color(hour), light_side(hour));
    }

    // ---------- canvases ----------

    fn new_canvas(&self, width: i32, height: i32) -> Result<Canvas> {
        #[cfg(test)]
        self.made.set(self.made.get() + 1);
        spare(width as usize * height as usize * 12)?;
        unsafe {
            let size = D2D_SIZE_U { width: width as u32, height: height as u32 };
            let bitmap = |options| self.context.CreateBitmap(size, None, 0, &D2D1_BITMAP_PROPERTIES1 { pixelFormat: PIXELS, dpiX: 96.0, dpiY: 96.0, bitmapOptions: options, ..Default::default() });
            let (drawn, read) = (bitmap(D2D1_BITMAP_OPTIONS_TARGET)?, bitmap(D2D1_BITMAP_OPTIONS_CPU_READ | D2D1_BITMAP_OPTIONS_CANNOT_DRAW)?);
            Ok(Canvas { size: (width, height), drawn, read, picture: Dib::new(width, height).ok_or(E_OUTOFMEMORY)?, painted: Instant::now() })
        }
    }

    /// Runs `paint` on a new canvas of the given pixel size, then hands over the finished bitmap.
    pub fn canvas<R>(&self, width: i32, height: i32, scale: f32, paint: impl FnOnce(&Self), finish: impl FnOnce(HDC, &mut [u8]) -> Result<R>) -> Result<R> {
        unsafe {
            let found = self.canvases.borrow().iter().position(|c| c.size == (width, height));
            let kept = found.map(|i| self.canvases.borrow_mut().remove(i));
            let mut canvas = match kept {
                Some(canvas) => canvas,
                None => self.new_canvas(width, height)?,
            };
            crate::mark();
            let result = (|| {
                self.context.SetTarget(&canvas.drawn);
                self.target.SetDpi(96.0 * scale, 96.0 * scale);
                self.target.BeginDraw();
                self.target.Clear(Some(&Color::default()));
                self.reset_transform();
                crate::mark();
                paint(self);
                #[cfg(test)]
                self.look_for_bad_texts(width, height);
                crate::mark();
                let painted = self.target.EndDraw(None, None);
                self.context.SetTarget(None); // or it would live on when it is given back
                painted?;
                canvas.read.CopyFromBitmap(None, &canvas.drawn, None)?;
                let from = canvas.read.Map(D2D1_MAP_OPTIONS_READ)?;
                _ = GdiFlush();
                let (line, dc, pixels) = (width as usize * 4, canvas.picture.dc, canvas.picture.pixels_mut());
                // SAFETY: a line in `from` can be longer than one in the picture, never shorter.
                for (y, to) in pixels.chunks_exact_mut(line).enumerate() {
                    std::ptr::copy_nonoverlapping(from.bits.add(y * from.pitch as usize), to.as_mut_ptr(), line);
                }
                canvas.read.Unmap()?;
                crate::mark();
                finish(dc, pixels)
            })();
            canvas.painted = Instant::now();
            let mut canvases = self.canvases.borrow_mut();
            canvases.push(canvas);
            // At most eight small ones, 4 MB of them in all, and three large ones.
            loop {
                let (count, all) = canvases.iter().map(bytes).filter(|b| *b <= SMALL).fold((0, 0), |(count, all), b| (count + 1, all + b));
                let small = count > 8 || all > 4 * SMALL;
                if !small && canvases.len() - count <= 3 {
                    break;
                }
                let Some(oldest) = canvases.iter().position(|c| (bytes(c) <= SMALL) == small) else { break };
                canvases.remove(oldest);
                if !small {
                    self.device.Trim(); // or a note that is pulled larger takes 400 MB on the way, see `rest`
                }
            }
            result
        }
    }

    /// Paints on top of what `dc` already holds in `piece`: nothing is cleared. 0, 0 is the corner of the piece.
    pub fn onto(&self, dc: HDC, piece: RECT, paint: impl FnOnce(&Self)) -> Result<()> {
        let (wide, high) = (piece.right - piece.left, piece.bottom - piece.top);
        self.canvas(roomy(wide), roomy(high), 1.0, paint, |from, _| unsafe {
            GdiAlphaBlend(dc, piece.left, piece.top, wide, high, from, 0, 0, wide, high, blend(1.0)).ok()?;
            _ = GdiFlush(); // the pixels of `dc` are read straight after
            Ok(())
        })
    }

    /// Gives back the memory of the large canvases that are not painted on any more: Start, the settings, Alt+Tab. For when nothing moves.
    pub fn rest(&self) {
        self.give_back(LATELY);
        unsafe { self.device.Trim() }; // it keeps the memory of what is gone for what may come
    }

    /// Whether Windows has taken the drawing away, which it does for good when memory runs out in the middle of it.
    /// Nothing that was made with it can be used by a new one.
    pub fn lost(&self) -> bool {
        self.device.cast::<ID3D11Device>().is_ok_and(|device| unsafe { device.GetDeviceRemovedReason() }.is_err())
    }

    fn give_back(&self, unused: Duration) {
        self.canvases.borrow_mut().retain(|c| bytes(c) <= SMALL || c.painted.elapsed() < unused);
    }

    pub fn show(&self, window: HWND, at: (i32, i32), size: (i32, i32), scale: f32, opacity: f32, paint: impl FnOnce(&Self)) -> Result<()> {
        self.canvas(size.0, size.1, scale, paint, |dc, _| hang(window, at, size, dc, opacity))
    }

    /// As `show`, for a window that gets another size with every move of the pointer.
    pub fn show_pulled(&self, window: HWND, at: (i32, i32), size: (i32, i32), paint: impl FnOnce(&Self)) -> Result<()> {
        self.canvas(roomy(size.0), roomy(size.1), 1.0, paint, |dc, _| hang(window, at, size, dc, 1.0))
    }

    /// As `show`, for a window with places that answer clicks, which `paint` gives back.
    /// Windows lets a click through a layered window only where nothing at all is drawn, so faint shadows and glows
    /// outside those places would catch clicks that belong to the window behind. They are made fully clear.
    pub fn show_clear(&self, window: HWND, at: (i32, i32), size: (i32, i32), scale: f32, opacity: f32, paint: impl FnOnce(&Self) -> Vec<Rect>) -> Result<()> {
        let keep = RefCell::new(vec![]);
        self.catches.borrow_mut().clear();
        self.canvas(size.0, size.1, scale, |g| *keep.borrow_mut() = [paint(g), g.catches.take()].concat(), |dc, pixels| {
            clear_faint(pixels, size.0 as usize, &keep.borrow(), scale);
            crate::mark();
            hang(window, at, size, dc, opacity)
        })
    }

    /// A place that is not seen but catches the pointer, to drag by.
    pub fn catch(&self, r: Rect) {
        if self.small.get().2 < 1.0 {
            return; // a small picture of it is nothing to drag
        }
        self.fill(r, 0.0, Color { r: 1.0, g: 1.0, b: 1.0, a: 0.006 });
        self.keep(r);
    }

    /// Keeps what is drawn in `r` catching the pointer, however faint: a card of very clear glass, for example.
    pub fn keep(&self, r: Rect) {
        self.catches.borrow_mut().push(r);
    }

    /// Moves and fades what the window already shows, which is far cheaper than painting it again.
    pub fn fade(window: HWND, at: (i32, i32), opacity: f32) -> Result<()> {
        unsafe { UpdateLayeredWindow(window, None, Some(&POINT { x: at.0, y: at.1 }), None, None, None, COLORREF(0), Some(&blend(opacity)), ULW_ALPHA) }
    }

    fn reset_transform(&self) {
        unsafe { self.target.SetTransform(&self.base()) }
    }

    fn base(&self) -> Matrix3x2 {
        let (x, y, size) = self.small.get();
        Matrix3x2::scale(size, size) * Matrix3x2::translation(self.offset.0 + x, self.offset.1 + y)
    }

    /// Pixels per unit of what is being painted.
    pub fn zoom(&self) -> f32 {
        let (mut across, mut down) = (96.0, 96.0);
        unsafe { self.target.GetDpi(&mut across, &mut down) };
        across / 96.0
    }

    /// Everything that `paint` draws, at another place and size.
    pub fn smaller(&self, x: f32, y: f32, size: f32, paint: impl FnOnce()) {
        self.small.set((x, y, size));
        self.reset_transform();
        paint();
        self.small.set((0.0, 0.0, 1.0));
        self.reset_transform();
    }

    /// Compress the artwork around its centre without changing hit testing or
    /// the size and position of the sampled glass in the cache.
    pub fn elastic(&self, r: Rect, scale: f32, paint: impl FnOnce()) {
        if scale == 1.0 {
            return paint();
        }
        let x = (1. - scale) * (r.left + r.right) * 0.5;
        let y = (1. - scale) * (r.top + r.bottom) * 0.5;
        let change = Matrix3x2::scale(scale, scale) * Matrix3x2::translation(x, y) * self.base();
        unsafe { self.target.SetTransform(&change) };
        self.pressed.set(((r.left + r.right) * 0.5, (r.top + r.bottom) * 0.5, scale));
        paint();
        self.pressed.set((0.0, 0.0, 1.0));
        self.reset_transform();
    }

    // ---------- pictures ----------

    /// Decodes and crops an image so that it covers the given size.
    pub fn cover(&self, frame: &IWICBitmapSource, width: u32, height: u32) -> Result<Picture> {
        unsafe {
            let (mut w, mut h) = (0, 0);
            frame.GetSize(&mut w, &mut h)?;
            let factor = (width as f64 / w.max(1) as f64).max(height as f64 / h.max(1) as f64);
            let (sw, sh) = (((w as f64 * factor).round() as u32).max(width), ((h as f64 * factor).round() as u32).max(height));
            // One that has its size already is only read: to scale it to the same size takes longer than that.
            let scaled = if (sw, sh) == (w, h) { frame.clone() } else {
                let scaler = self.images.CreateBitmapScaler()?;
                scaler.Initialize(frame, sw, sh, WICBitmapInterpolationModeHighQualityCubic)?;
                scaler.into()
            };
            let converter = self.images.CreateFormatConverter()?;
            converter.Initialize(&scaled, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom)?;
            let mut pixels = vec![0; (width * height * 4) as usize];
            let part = WICRect { X: ((sw - width) / 2) as i32, Y: ((sh - height) / 2) as i32, Width: width as i32, Height: height as i32 };
            converter.CopyPixels(&part, width * 4, &mut pixels)?;
            Ok(Picture { width, height, pixels })
        }
    }

    pub fn picture_from_file(&self, path: &str, width: u32, height: u32) -> Result<Picture> {
        let frame = unsafe { self.images.CreateDecoderFromFilename(&HSTRING::from(path), None, GENERIC_READ, WICDecodeMetadataCacheOnDemand)?.GetFrame(0)? };
        self.cover(&frame, width, height)
    }

    pub fn picture_from_bytes(&self, bytes: &[u8], width: u32, height: u32) -> Result<Picture> {
        unsafe {
            let stream = self.images.CreateStream()?;
            stream.InitializeFromMemory(bytes)?;
            let frame = self.images.CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?.GetFrame(0)?;
            self.cover(&frame, width, height)
        }
    }

    /// No larger than `most`, and never larger than it was made, which would only blur it.
    pub fn picture_from_icon(&self, icon: HICON, most: u32) -> Result<Picture> {
        let (mut wide, mut high) = (0, 0);
        let source = unsafe { self.images.CreateBitmapFromHICON(icon)? };
        unsafe { source.GetSize(&mut wide, &mut high)? };
        let size = most.min(wide.max(high));
        self.cover(&source, size, size)
    }

    /// The same picture in another size.
    /// The icon as a thick piece lit from above: its own shape in a darker colour underneath, a bright upper edge and a shaded lower one.
    pub fn deep(&self, icon: &Picture) -> Result<Picture> {
        let size = icon.width as usize;
        let thick = (size / 7).max(2);
        let small = size - thick;
        let face = self.resized(icon, small as u32, small as u32)?;
        let at = |x: isize, y: isize| -> [f32; 4] {
            if x < 0 || y < 0 || x >= small as isize || y >= small as isize {
                return [0.0; 4];
            }
            let i = (y as usize * small + x as usize) * 4;
            std::array::from_fn(|k| face.pixels[i + k] as f32)
        };
        let (left, reach) = ((thick / 2) as isize, (size as isize / 14).max(1));
        let mut pixels = vec![0u8; size * size * 4];
        for (i, pixel) in pixels.chunks_mut(4).enumerate() {
            let (x, y) = ((i % size) as isize - left, (i / size) as isize);
            let mut out = [0f32; 4];
            for down in (0..=thick as isize).rev() {
                let mut p = at(x, y - down);
                if down > 0 {
                    let dark = 0.34 + 0.22 * (1.0 - down as f32 / thick as f32);
                    (0..3).for_each(|k| p[k] *= dark);
                } else {
                    // How much the edge leans towards the light decides how bright it is.
                    let lean = (at(x, y + reach)[3] - at(x, y - reach)[3] + 0.5 * (at(x + reach, y)[3] - at(x - reach, y)[3])) / 255.0;
                    let fall = 1.0 - y as f32 / small as f32;
                    let (bright, shine) = (0.84 + 0.26 * fall + 0.20 * lean.min(0.0), p[3] * (0.46 * lean.max(0.0) + 0.10 * fall * fall));
                    (0..3).for_each(|k| p[k] = (p[k] * bright + shine).min(p[3]));
                }
                let over = 1.0 - p[3] / 255.0;
                (0..4).for_each(|k| out[k] = p[k] + out[k] * over);
            }
            (0..4).for_each(|k| pixel[k] = out[k].round().clamp(0.0, 255.0) as u8);
        }
        Ok(Picture { width: icon.width, height: icon.width, pixels })
    }

    /// An icon in one of the looks of `view::ICON_LOOKS`: thick, glossy like glass, cold and grey, soft and pale, or floating over its shadow.
    pub fn styled(&self, icon: &Picture, look: usize) -> Result<Picture> {
        let size = icon.width as usize;
        match look {
            1 => return self.deep(icon),
            5 => return self.floating(icon),
            _ => {}
        }
        let mut pixels = icon.pixels.clone();
        for (i, pixel) in pixels.chunks_mut(4).enumerate() {
            let a = pixel[3] as f32;
            if a == 0.0 {
                continue;
            }
            let [b, g, r] = [pixel[0] as f32, pixel[1] as f32, pixel[2] as f32];
            let grey = 0.114 * b + 0.587 * g + 0.299 * r;
            let (x, y) = ((i % size) as f32 / size as f32, (i / size) as f32 / size as f32);
            let out = match look {
                // Glossy: livelier colours, and a curved shine over the upper half, as on glass in the sun.
                2 => {
                    let shine = {
                        let (dx, dy) = ((x - 0.5) / 0.62, (y - 0.10) / 0.46);
                        (1.0 - (dx * dx + dy * dy)).clamp(0.0, 1.0).powf(0.6) * (1.0 - smooth(0.40, 0.52, y))
                    };
                    let lively = |c: f32| grey + (c - grey) * 1.22;
                    [lively(b), lively(g), lively(r)].map(|c| c * (0.94 + 0.10 * (1.0 - y)) + a * 0.42 * shine)
                }
                // Cold: grey with a touch of blue, as in an office in the morning.
                3 => [grey * 1.04 + a * 0.035, grey * 0.99 + a * 0.012, grey * 0.94],
                // Soft: pale and calm.
                _ => [b, g, r].map(|c| (grey + (c - grey) * 0.55) * 0.74 + a * 0.24),
            };
            (0..3).for_each(|k| pixel[k] = out[k].clamp(0.0, a) as u8);
        }
        Ok(Picture { width: icon.width, height: icon.height, pixels })
    }

    /// The icon a little smaller and higher, with a soft shadow on the ground below it.
    fn floating(&self, icon: &Picture) -> Result<Picture> {
        let size = icon.width as usize;
        let small = (size as f32 * 0.86).round() as usize;
        let face = self.resized(icon, small as u32, small as u32)?;
        let (left, top) = ((size - small) / 2, (size - small) / 2 - (size / 32).max(1));
        let (drop, blur) = ((size as f32 * 0.075).round() as usize, (size / 20).max(1));
        // The shadow is the shape of the icon, blurred twice across and twice down.
        let mut shade = vec![0f32; size * size];
        for y in 0..small {
            for x in 0..small {
                let (to_x, to_y) = (left + x, top + y + drop);
                if to_y < size {
                    shade[to_y * size + to_x] = face.pixels[(y * small + x) * 4 + 3] as f32;
                }
            }
        }
        for _ in 0..2 {
            for across in [true, false] {
                let before = shade.clone();
                for y in 0..size {
                    for x in 0..size {
                        let (mut sum, mut many) = (0.0, 0.0);
                        for d in -(blur as isize)..=blur as isize {
                            let (sx, sy) = if across { (x as isize + d, y as isize) } else { (x as isize, y as isize + d) };
                            if (0..size as isize).contains(&sx) && (0..size as isize).contains(&sy) {
                                sum += before[sy as usize * size + sx as usize];
                                many += 1.0;
                            }
                        }
                        shade[y * size + x] = sum / many;
                    }
                }
            }
        }
        let mut pixels = vec![0u8; size * size * 4];
        for y in 0..size {
            for x in 0..size {
                let under = shade[y * size + x] * 0.42;
                let mut out = [0.0, 0.0, 0.0, under];
                if (left..left + small).contains(&x) && (top..top + small).contains(&y) {
                    let at = ((y - top) * small + (x - left)) * 4;
                    let p: [f32; 4] = std::array::from_fn(|k| face.pixels[at + k] as f32);
                    let over = 1.0 - p[3] / 255.0;
                    out = std::array::from_fn(|k| p[k] + out[k] * over);
                }
                (0..4).for_each(|k| pixels[(y * size + x) * 4 + k] = out[k].round().clamp(0.0, 255.0) as u8);
            }
        }
        Ok(Picture { width: icon.width, height: icon.width, pixels })
    }

    pub fn resized(&self, picture: &Picture, width: u32, height: u32) -> Result<Picture> {
        let source = unsafe { self.images.CreateBitmapFromMemory(picture.width, picture.height, &GUID_WICPixelFormat32bppPBGRA, picture.width * 4, &picture.pixels)? };
        self.cover(&source, width, height)
    }

    /// A picture of the user's own as an icon of this size, whatever shape it has. A file with several sizes gives its largest.
    pub fn own_icon(&self, path: &str, size: u32) -> Result<Picture> {
        unsafe {
            let file = self.images.CreateDecoderFromFilename(&HSTRING::from(path), None, GENERIC_READ, WICDecodeMetadataCacheOnDemand)?;
            let measure = |frame: &IWICBitmapFrameDecode| {
                let (mut wide, mut high) = (0, 0);
                _ = frame.GetSize(&mut wide, &mut high);
                (wide, high)
            };
            let frame = (0..file.GetFrameCount()?).filter_map(|i| file.GetFrame(i).ok()).max_by_key(|frame| measure(frame).0).ok_or(windows::core::Error::empty())?;
            let (wide, high) = measure(&frame);
            let less = (512.0 / wide.max(high).max(1) as f32).min(1.0);
            let (wide, high) = (((wide as f32 * less) as u32).max(1), ((high as f32 * less) as u32).max(1));
            let picture = self.cover(&frame, wide, high)?;
            // In the middle of a square, because icons are square.
            let side = wide.max(high);
            let mut square = Picture { width: side, height: side, pixels: vec![0; (side * side * 4) as usize] };
            for y in 0..high {
                let (from, to) = ((y * wide * 4) as usize, (((y + (side - high) / 2) * side + (side - wide) / 2) * 4) as usize);
                square.pixels[to..to + (wide * 4) as usize].copy_from_slice(&picture.pixels[from..from + (wide * 4) as usize]);
            }
            self.resized(&self.fitted(square), size, size)
        }
    }

    /// An icon as macOS shows them: as large as its place however much room its maker left around it, and with round corners if it is a plain square.
    pub fn fitted(&self, icon: Picture) -> Picture {
        let (w, h) = (icon.width as usize, icon.height as usize);
        let seen = |x: usize, y: usize| icon.pixels[(y * w + x) * 4 + 3] > 40;
        let rows: Vec<usize> = (0..h).filter(|y| (0..w).any(|x| seen(x, *y))).collect();
        let columns: Vec<usize> = (0..w).filter(|x| (0..h).any(|y| seen(*x, y))).collect();
        let (Some(top), Some(bottom), Some(left), Some(right)) = (rows.first(), rows.last(), columns.first(), columns.last()) else { return icon };
        // A very small one would only become blurred.
        let (wide, high) = (right - left + 1, bottom - top + 1);
        let side = wide.max(high).max(w.min(h) * 6 / 10);
        let mut square = Picture { width: side as u32, height: side as u32, pixels: vec![0; side * side * 4] };
        let (dx, dy) = ((side - wide) / 2, (side - high) / 2);
        for y in 0..high {
            let (from, to) = (((top + y) * w + left) * 4, ((dy + y) * side + dx) * 4);
            square.pixels[to..to + wide * 4].copy_from_slice(&icon.pixels[from..from + wide * 4]);
        }
        let Ok(mut picture) = self.resized(&square, icon.width, icon.height) else { return icon };
        let edge = (w / 24).max(1);
        let solid = |x: usize, y: usize| picture.pixels[(y * w + x) * 4 + 3] > 200;
        if w == h && w > 2 * edge && [(edge, edge), (w - 1 - edge, edge), (edge, h - 1 - edge), (w - 1 - edge, h - 1 - edge)].iter().all(|(x, y)| solid(*x, *y)) {
            let (half, radius) = (w as f32 / 2.0, w as f32 * 0.225);
            for (i, pixel) in picture.pixels.chunks_exact_mut(4).enumerate() {
                let out = |n: usize| ((n as f32 + 0.5 - half).abs() - half + radius).max(0.0);
                let left = (radius - out(i % w).hypot(out(i / w)) + 0.5).clamp(0.0, 1.0);
                pixel.iter_mut().for_each(|c| *c = (*c as f32 * left) as u8);
            }
        }
        picture
    }

    pub fn bitmap(&self, picture: &Picture) -> Result<ID2D1Bitmap> {
        self.bitmap_of(picture.width, picture.height, &picture.pixels)
    }

    /// The same from pixels that are not a picture of their own, so that they are not copied first.
    pub fn bitmap_of(&self, width: u32, height: u32, pixels: &[u8]) -> Result<ID2D1Bitmap> {
        if pixels.len() < (width * height * 4) as usize {
            return Err(E_INVALIDARG.into());
        }
        spare(pixels.len())?;
        let properties = D2D1_BITMAP_PROPERTIES { pixelFormat: PIXELS, dpiX: 96.0, dpiY: 96.0 };
        let size = D2D_SIZE_U { width, height };
        unsafe { self.target.CreateBitmap(size, Some(pixels.as_ptr() as *const c_void), width * 4, &properties) }
    }

    // shortcut: assumes the "Fill" mode on the main screen
    pub fn load_wallpaper(&mut self, path: &str) {
        let (width, height) = self.small_screen();
        let file = Some((path.to_string(), std::fs::metadata(path).and_then(|m| m.modified()).ok(), (width, height)));
        if self.read == file {
            return; // it takes 40 ms, and most often only the dock has changed
        }
        self.set_wallpaper(self.picture_from_file(path, width, height).ok());
        self.read = file.filter(|_| self.wallpaper.is_some());
    }

    /// Enough pixels for something that is blurred anyway, or more for glass that shows details.
    pub fn small_screen(&self) -> (u32, u32) {
        let wide = if self.bends { 3 * SOFT } else { SOFT };
        (wide, ((wide as f32 * self.screen.1 / self.screen.0) as u32).max(1))
    }

    /// None for a plain colour or an unreadable picture: the dark tint alone still works.
    pub fn set_wallpaper(&mut self, picture: Option<Picture>) {
        self.set_backdrop(picture.map(Backdrop::new));
    }

    pub fn set_backdrop(&mut self, backdrop: Option<Backdrop>) {
        (self.read, self.turn) = (None, self.turn.wrapping_add(1));
        let bitmap = |picture: &Picture| self.bitmap(picture).ok();
        (self.wallpaper, self.sharp) = backdrop.as_ref().map_or((None, None), |b| (bitmap(&b.soft), b.sharp.as_ref().and_then(bitmap)));
        self.rims.get_mut().clear();
        self.pieces.get_mut().clear();
        self.backdrop = backdrop.map(Into::into);
        self.forget_behind();
    }

    /// How light it is behind a surface, from 0 to 1. Small spots do not count.
    pub fn light_of(&self, surface: usize) -> Option<f32> {
        let picture = &self.fine.get(&surface)?.picture;
        let (mut total, mut many) = (0u64, 0u64);
        for p in picture.pixels.chunks_exact(4).step_by(13) {
            total += 72 * p[0] as u64 + 715 * p[1] as u64 + 213 * p[2] as u64;
            many += 1;
        }
        Some(total as f32 / (255_000 * many.max(1)) as f32)
    }

    /// Only the wallpaper lies behind the glass again.
    pub fn forget_behind(&mut self) {
        self.over = [None, None];
        self.fine.clear();
        self.lost = true;
    }

    /// Whether something that was behind the glass is gone, once.
    pub fn lost_behind(&mut self) -> bool {
        std::mem::take(&mut self.lost)
    }

    /// 0 for dark glass with white words and 1 for light glass with dark ones, for the surface that is painted now.
    pub fn day(&self) -> f32 {
        self.surface.get().and_then(|surface| self.days.get(&surface)).map_or(0.0, |day| day.1 * day.1 * (3.0 - 2.0 * day.1))
    }

    /// Lets the glass that is on its way from one to the other go on, and says which surfaces that was.
    pub fn turn(&mut self, seconds: f32) -> Vec<usize> {
        self.days.iter_mut().filter_map(|(surface, (bright, at))| {
            let goal = *bright as u8 as f32;
            (*at != goal).then(|| {
                *at = if goal > *at { (*at + seconds / 0.2).min(1.0) } else { (*at - seconds / 0.2).max(0.0) };
                *surface
            })
        }).collect()
    }

    /// What is behind has to be clearly brighter or darker before the glass changes, or it would flicker at the border between them.
    fn look_at_day(&mut self, surface: usize, picture: &Picture) {
        let total: u64 = picture.pixels.chunks_exact(4 * 7).map(|p| 72 * p[0] as u64 + 715 * p[1] as u64 + 213 * p[2] as u64).sum();
        let light = total as f32 / (255_000.0 * (picture.pixels.len() / 28).max(1) as f32);
        let first = !self.days.contains_key(&surface);
        let (bright, at) = self.days.entry(surface).or_default();
        *bright = light > if *bright { 0.44 } else { 0.56 };
        if first {
            *at = *bright as u8 as f32;
        }
    }

    /// A surface that is not looked behind any more must not come back with an old picture.
    pub fn keep_behind(&mut self, surfaces: &[usize]) {
        let before = self.fine.len();
        self.fine.retain(|surface, _| surfaces.contains(surface));
        self.lost |= self.fine.len() != before;
        self.days.retain(|surface, _| surfaces.contains(surface));
    }

    /// Windows lie behind a part of the glass, or have left it.
    pub fn put_behind(&mut self, piece: &crate::glass::Piece) {
        if let Some(covers) = piece.fine {
            if piece.picture.width > 0 {
                self.look_at_day(piece.surface, &piece.picture);
                let picture = Picture { pixels: piece.picture.pixels.clone(), ..piece.picture };
                self.fine.insert(piece.surface, Fine { picture, crisp: piece.crisp.as_ref().map(|c| Picture { pixels: c.pixels.clone(), ..*c }), covers: covers.map(|n| n as f32), pieces: Default::default() });
            } else {
                self.fine.remove(&piece.surface);
                self.days.remove(&piece.surface); // the dark glass is painted again, and its words are white
            }
            return;
        }
        let Some(backdrop) = &self.backdrop else { return };
        let Some(whole) = (if piece.sharp { backdrop.sharp.as_ref() } else { Some(&backdrop.soft) }) else { return };
        let ((x, y), picture, which) = (piece.at, &piece.picture, piece.sharp as usize);
        if x + picture.width > whole.width || y + picture.height > whole.height {
            return; // made for the wallpaper before this one
        }
        if self.over[which].is_none() {
            self.over[which] = self.bitmap(whole).ok();
        }
        if let Some(over) = &self.over[which] {
            let to = D2D_RECT_U { left: x, top: y, right: x + picture.width, bottom: y + picture.height };
            _ = unsafe { over.CopyFromMemory(Some(&to), picture.pixels.as_ptr() as *const c_void, picture.width * 4) };
        }
    }

    /// Only the desktop image belongs in the gallery, even when glass shows other windows.
    pub fn wallpaper_preview(&self) -> Option<&ID2D1Bitmap> {
        self.sharp.as_ref().or(self.wallpaper.as_ref())
    }

    fn over(&self, sharp: bool) -> Option<&ID2D1Bitmap> {
        self.glassy.set(true);
        self.over[sharp as usize].as_ref().filter(|_| self.windows.get()).or(if sharp { self.sharp.as_ref() } else { self.wallpaper.as_ref() })
    }

    // ---------- shapes ----------

    fn themed(&self, color: Color) -> Color {
        let Some(theme) = self.theme.get() else { return color };
        let is = |other: Rgb| [color.r, color.g, color.b] == other;
        if is([1.0; 3]) {
            tone(theme.ink, color.a)
        } else if is(self.light) {
            tone(theme.accent, color.a)
        } else if is([INK.r, INK.g, INK.b]) {
            tone(theme.on_accent, color.a)
        } else {
            color
        }
    }

    /// Draws something with colours and corners of its own in the middle of a part that has others.
    pub fn plain(&self, theme: Option<Theme>, corners: f32, paint: impl FnOnce()) {
        let before = (self.theme.replace(theme), self.corners.replace(corners));
        paint();
        (self.theme.set(before.0), self.corners.set(before.1));
    }

    fn solid(&self, color: Color) -> Result<ID2D1SolidColorBrush> {
        unsafe { self.target.CreateSolidColorBrush(&self.themed(color), None) }
    }

    fn stops(&self, from: Color, to: Color) -> Result<ID2D1GradientStopCollection> {
        let stops = [D2D1_GRADIENT_STOP { position: 0.0, color: self.themed(from) }, D2D1_GRADIENT_STOP { position: 1.0, color: self.themed(to) }];
        unsafe { self.target.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP) }
    }

    /// The shape of everything with corners, as round as `corners` says. Only what is a circle stays as it is.
    fn round(&self, rect: Rect, radius: f32) -> D2D1_ROUNDED_RECT {
        let (wide, high) = (rect.right - rect.left, rect.bottom - rect.top);
        let circle = (wide - high).abs() < 0.6 && radius >= wide / 2.0 - 0.6;
        let radius = if circle { radius } else { (radius * self.corners.get()).clamp(0.0, wide.min(high).max(0.0) / 2.0) };
        D2D1_ROUNDED_RECT { rect, radiusX: radius, radiusY: radius }
    }

    pub fn fill(&self, r: Rect, radius: f32, color: Color) {
        if let Ok(brush) = self.solid(color) {
            unsafe { self.target.FillRoundedRectangle(&self.round(r, radius), &brush) }
        }
    }

    /// A shape with straight sides between these points.
    fn path(&self, points: &[(f32, f32)]) -> Result<ID2D1PathGeometry> {
        self.paths(&[points], D2D1_FIGURE_END_CLOSED)
    }

    fn paths(&self, all: &[&[(f32, f32)]], end: D2D1_FIGURE_END) -> Result<ID2D1PathGeometry> {
        unsafe {
            let path = self.factory.CreatePathGeometry()?;
            let sink = path.Open()?;
            for points in all {
                let points: Vec<Vector2> = points.iter().map(|&(x, y)| Vector2 { x, y }).collect();
                sink.BeginFigure(points[0], D2D1_FIGURE_BEGIN_FILLED);
                sink.AddLines(&points[1..]);
                sink.EndFigure(end);
            }
            sink.Close()?;
            Ok(path)
        }
    }

    /// A colour inside such a shape that fades out from one point to another, in any direction.
    pub fn shade(&self, points: &[(f32, f32)], from: (f32, f32), to: (f32, f32), color: Color) {
        _ = (|| unsafe {
            let ends = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: Vector2 { x: from.0, y: from.1 }, endPoint: Vector2 { x: to.0, y: to.1 } };
            let brush = self.target.CreateLinearGradientBrush(&ends, None, &self.stops(color, Color { a: 0.0, ..color })?)?;
            self.target.FillGeometry(&self.path(points)?, &brush, None);
            Ok::<(), windows::core::Error>(())
        })();
    }

    /// Several such shapes filled as one. What lies inside another is a hole in it.
    pub fn shapes(&self, all: &[Vec<(f32, f32)>], top: Color, bottom: Color) {
        let (first, last) = all.iter().flatten().fold((f32::MAX, f32::MIN), |(a, b), p| (a.min(p.1), b.max(p.1)));
        _ = (|| unsafe {
            let ends = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: Vector2 { x: 0.0, y: first }, endPoint: Vector2 { x: 0.0, y: last } };
            let path = self.paths(&all.iter().map(Vec::as_slice).collect::<Vec<_>>(), D2D1_FIGURE_END_CLOSED)?;
            self.target.FillGeometry(&path, &self.target.CreateLinearGradientBrush(&ends, None, &self.stops(top, bottom)?)?, None);
            Ok::<(), windows::core::Error>(())
        })();
    }

    /// Fills such a shape with a colour that changes from its top to its bottom. With `frost` the blurred wallpaper lies under it.
    pub fn shape(&self, points: &[(f32, f32)], top: Color, bottom: Color, frost: bool) {
        let (first, last) = points.iter().fold((f32::MAX, f32::MIN), |(a, b), p| (a.min(p.1), b.max(p.1)));
        _ = (|| unsafe {
            let path = self.path(points)?;
            if frost && let Some(brush) = self.frost_brush() {
                self.target.FillGeometry(&path, &brush, None);
            }
            let ends = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: Vector2 { x: 0.0, y: first }, endPoint: Vector2 { x: 0.0, y: last } };
            self.target.FillGeometry(&path, &self.target.CreateLinearGradientBrush(&ends, None, &self.stops(top, bottom)?)?, None);
            Ok::<(), windows::core::Error>(())
        })();
    }

    /// A line through the points that does not go back to the first, with round ends.
    pub fn line(&self, points: &[(f32, f32)], color: Color, width: f32) {
        let (Some(&first), Some(&last)) = (points.first(), points.last()) else { return };
        _ = (|| unsafe {
            self.target.DrawGeometry(&self.paths(&[points], D2D1_FIGURE_END_OPEN)?, &self.solid(color)?, width, None);
            Ok::<(), windows::core::Error>(())
        })();
        for (x, y) in [first, last] {
            self.fill(rect(x - width / 2.0, y - width / 2.0, width, width), width / 2.0, color);
        }
    }

    pub fn shape_line(&self, points: &[(f32, f32)], color: Color, width: f32) {
        _ = (|| unsafe {
            self.target.DrawGeometry(&self.path(points)?, &self.solid(color)?, width, None);
            Ok::<(), windows::core::Error>(())
        })();
    }

    /// A short, fading reflection below the contact line on the glass shelf.
    pub fn reflection(&self, area: Rect, floor: f32, paint: impl FnOnce()) {
        _ = (|| unsafe {
            let ends = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                startPoint: Vector2 { x: 0.0, y: floor },
                endPoint: Vector2 { x: 0.0, y: floor + 10.0 },
            };
            let fade = self.target.CreateLinearGradientBrush(&ends, None, &self.stops(white(0.52), white(0.0))?)?;
            let mut layer = D2D1_LAYER_PARAMETERS {
                contentBounds: rect(area.left, floor, area.right - area.left, 10.0),
                opacityBrush: std::mem::ManuallyDrop::new(Some(fade.cast()?)),
                opacity: 1.0,
                maskTransform: Matrix3x2::identity(),
                ..Default::default()
            };
            self.target.PushLayer(&layer, None);
            let flip = Matrix3x2::scale(1.0, -0.75) * Matrix3x2::translation(0.0, floor * 1.75);
            self.target.SetTransform(&(flip * self.base()));
            paint();
            self.reset_transform();
            self.target.PopLayer();
            std::mem::ManuallyDrop::drop(&mut layer.opacityBrush);
            Ok::<(), windows::core::Error>(())
        })();
    }

    /// Four panes in these colours, from the upper left one: the logo of an older Windows, or one in the ink of the dock.
    pub fn flag(&self, r: Rect, colours: [Color; 4]) {
        let pane = (r.right - r.left - 2.0) / 2.0;
        for (i, color) in colours.into_iter().enumerate() {
            self.fill(rect(r.left + (i % 2) as f32 * (pane + 2.0), r.top + (i / 2) as f32 * (pane + 2.0), pane, pane), 1.0, color);
        }
    }

    /// The logo of Windows 11, for the button that opens Start.
    pub fn windows_logo(&self, r: Rect) {
        let (ends, pane) = (D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: Vector2 { x: r.left, y: r.top }, endPoint: Vector2 { x: r.right, y: r.bottom } }, (r.right - r.left - 1.0) / 2.0);
        let colours = self.stops(Color { r: 0.42, g: 0.86, b: 1.0, a: 1.0 }, Color { r: 0.0, g: 0.47, b: 0.83, a: 1.0 });
        let Ok(brush) = colours.and_then(|colours| unsafe { self.target.CreateLinearGradientBrush(&ends, None, &colours) }) else { return };
        for (x, y) in [(r.left, r.top), (r.left + pane + 1.0, r.top), (r.left, r.top + pane + 1.0), (r.left + pane + 1.0, r.top + pane + 1.0)] {
            unsafe { self.target.FillRoundedRectangle(&self.round(rect(x, y, pane, pane), 1.0), &brush) };
        }
    }

    pub fn outline(&self, r: Rect, radius: f32, color: Color, width: f32) {
        if let Ok(brush) = self.solid(color) {
            unsafe { self.target.DrawRoundedRectangle(&self.round(r, radius), &brush, width, None) }
        }
    }

    /// A sheet of glass lit from the current direction of the light.
    pub fn glass(&self, r: Rect, radius: f32) {
        const SHADOW: i32 = 14;
        self.beside(r, radius, || for i in 1..=SHADOW {
            let grow = i as f32;
            let moved = rect(r.left - grow - self.side * 4.0, r.top - grow + 4.0, r.right - r.left + 2.0 * grow, r.bottom - r.top + 2.0 * grow);
            self.fill(moved, radius + grow, Color { a: 0.018, ..Default::default() });
        });
        _ = self.try_glass(r, radius);
    }

    /// Paints a shadow, but not where `r` will cover it: many layers as large as a panel took longer than everything on it.
    pub fn beside(&self, r: Rect, radius: f32, paint: impl Fn()) {
        const FAR: f32 = 64.0;
        let inset = radius * 0.3 + 2.0; // the corners are round
        let (left, top, right, bottom) = (r.left + inset, r.top + inset, r.right - inset, r.bottom - inset);
        if right - left < 40.0 || bottom - top < 40.0 {
            return paint();
        }
        let outside = Rect { left: r.left - FAR, top: r.top - FAR, right: r.right + FAR, bottom: r.bottom + FAR };
        for part in [Rect { bottom: top, ..outside }, Rect { top: bottom, ..outside }, Rect { top, bottom, right: left, ..outside }, Rect { top, bottom, left: right, ..outside }] {
            unsafe {
                // Sides that are not softened meet without a line between them.
                self.target.PushAxisAlignedClip(&part, D2D1_ANTIALIAS_MODE_ALIASED);
                paint();
                self.target.PopAxisAlignedClip();
            }
        }
    }

    /// The blurred wallpaper, as if this place were a window to it.
    pub fn frost(&self, r: Rect, radius: f32) {
        if let Some(brush) = self.frost_brush() {
            unsafe { self.target.FillRoundedRectangle(&self.round(r, radius.min((r.bottom - r.top) / 2.0)), &brush) };
        }
    }

    fn frost_brush(&self) -> Option<ID2D1BitmapBrush> {
        let wallpaper = self.over(false)?;
        self.picture_brush(wallpaper, self.behind(wallpaper), 1.0).ok()
    }

    /// Puts a picture of the whole screen where the screen is, seen from what is painted.
    fn behind(&self, wallpaper: &ID2D1Bitmap) -> Matrix3x2 {
        let size = unsafe { wallpaper.GetSize() };
        let (x, y, small) = self.small.get();
        Matrix3x2::scale(self.screen.0 / size.width, self.screen.1 / size.height) * Matrix3x2::translation(-self.origin.0 - x, -self.origin.1 - y) * Matrix3x2::scale(1.0 / small, 1.0 / small)
    }

    /// Thick, clear glass. What lies behind it is bent along the edge, where the glass is round.
    pub fn lens(&self, r: Rect, radius: f32) {
        let (wide, high) = (r.right - r.left, r.bottom - r.top);
        let radius = radius.min(wide.min(high) / 2.0);
        self.beside(r, radius, || (1..=10).for_each(|i| {
            let s = i as f32;
            self.fill(rect(r.left - s, r.top + 3.0 - s, wide + 2.0 * s, high + 2.0 * s), radius + s, Color { a: 0.016, ..Default::default() });
        }));
        let clear = self.clear.get();
        if !clear {
            self.frost(r, radius);
        }
        if let Some(wallpaper) = self.over(true).or_else(|| self.over(false)) {
            self.bend(wallpaper, self.behind(wallpaper), r, radius, (wide.min(high) * 0.3).min(18.0));
        }
        // Three kinds of glass, as the user has chosen: the first is hardly there.
        let dark = if clear { 0.24 } else { 0.50 } * self.tint.powi(if clear { 3 } else { 1 });
        self.sheen(r, radius, Color { r: 0.05, g: 0.06, b: 0.085, a: dark * 0.85 }, Color { r: 0.035, g: 0.04, b: 0.06, a: (dark * 1.15).min(1.0) }, false);
        self.shine(r, radius);
    }

    /// The glass of the dock in the macOS layout. It bends as much as so low a piece of glass can without showing the same thing twice.
    fn bar_finish(&self, r: Rect) -> liquid::Finish {
        let amount = self.tint.clamp(0.65, 1.35);
        // Clearer or darker, as the user has chosen. Dark is smoke, and never a stronger veil, which would be grey on black.
        let smoke = ((amount - 1.0) / 0.28).clamp(0.0, 1.0);
        let at = |light: f32, dark: f32| light + (dark - light) * smoke;
        // Over black a light veil is nothing but grey, so there is as good as none of it there.
        let seen = 0.12 + 0.88 * smooth(0.02, 0.16, self.ambient_light(r));
        let veil = tone([at(0.60, 0.05), at(0.64, 0.055), at(0.68, 0.07)], at(0.095 * amount.min(1.0) * seen, 0.34));
        // The clearest one has its veil already in what lies behind it, see `glass::compose_fine`.
        let fine = self.surface.get().is_some_and(|surface| self.fine.contains_key(&surface));
        let clear = if fine { ((1.0 - amount) / 0.28).clamp(0.0, 1.0) } else { 0.0 };
        let veil = Color { a: veil.a * (1.0 - clear), ..veil };
        liquid::Finish { fringe: 0.075 - 0.06 * clear, power: 0.90, magnify: 0.10, top: veil, bottom: veil, edge: 0.12, line: 0.48, thick: 0.95 }
    }

    /// A layered HWND is composited over the actual desktop at refresh rate.
    /// Never paint a wallpaper bitmap across the centre of a transparent bar.
    /// Only sample a window when the user has enabled window sampling.
    pub fn glass_bar(&self, r: Rect, radius: f32, cursor: Option<(f32,f32)>, desktop: bool) {
        self.keep(r);
        self.glassy.set(true);
        let radius = radius.min((r.bottom-r.top).min(r.right-r.left)*0.5);
        let amount = self.tint.clamp(0.65,1.35);
        // The macOS layout. Measured on a picture of the real one: next to nothing on the glass, and the same from top to bottom.
        if self.light_shadow.get() {
            self.piece(r, radius, self.bar_finish(r), desktop);
            self.moving_light(r, radius, cursor, self.ambient_light(r));
            return;
        }
        if self.windows.get() && let Some(live) = &self.over[0]
            && let Ok(brush) = self.picture_brush(live,self.behind(live),0.28*amount) {
            unsafe { self.target.FillRoundedRectangle(&self.round(r,radius),&brush) };
        }
        self.rim(r,radius,6.,desktop);
        // Keep the middle neutral so that a bright or dark desktop sets the colour.
        self.sheen(r,radius,white(0.135*amount),Color{r:0.14,g:0.17,b:0.21,a:0.105*amount},false);
        if cursor.is_some() {
            self.moving_light(r, radius, cursor, self.ambient_light(r));
        }
        self.edge_light(r, radius, 0.52);
        self.glint(r, radius, 0.31);
    }

    /// Use a stronger blur behind text.
    pub fn liquid(&self, r: Rect, radius: f32) {
        let radius = radius.min((r.bottom-r.top).min(r.right-r.left)*0.5);
        if self.light_shadow.get() && self.surface.get().is_some_and(|surface| self.fine.contains_key(&surface)) {
            // Words lie on this one, so it is darker than the dock. Over something bright it is milky instead, and the words are dark.
            let shade = ((0.30 + 0.24 * self.ambient_light(r)) * self.tint).clamp(0.2, 0.8);
            let (day, milk) = (self.day(), (0.60 * self.tint).clamp(0.42, 0.80));
            let mix = |dark: Color, light: Color| {
                let at = |a: f32, b: f32| a + (b - a) * day;
                Color { r: at(dark.r, light.r), g: at(dark.g, light.g), b: at(dark.b, light.b), a: at(dark.a, light.a) }
            };
            let (top, bottom) = (mix(tone([0.10, 0.105, 0.125], shade), tone([0.985, 0.99, 1.0], milk)), mix(tone([0.06, 0.065, 0.085], shade), tone([0.955, 0.962, 0.975], milk)));
            self.piece(r, radius, liquid::Finish { fringe: 0.075, power: 0.45, magnify: 0., top, bottom, edge: 0.3, line: 0.56 + 0.30 * day, thick: 0.95 }, false);
            return;
        }
        if let Some(bitmap) = self.over(false)
            && let Ok(brush) = self.picture_brush(bitmap, self.behind(bitmap), 0.75) {
            unsafe { self.target.FillRoundedRectangle(&self.round(r, radius), &brush) };
        }
        if let Some(bitmap) = self.over(true).or_else(|| self.over(false)) {
            self.bend(bitmap, self.behind(bitmap), r, radius, radius.min(6.0));
        }
        let shade = (0.49 * self.tint).clamp(0.10, 0.76);
        self.sheen(r, radius, Color { r:0.11, g:0.13, b:0.17, a:shade*0.88 },
            Color { r:0.055, g:0.07, b:0.095, a:shade }, false);
        self.shine(r, radius);
    }

    /// One lens per control, with the same screen-space image through every lens.
    /// With `dock` it is the glass that the dock is made of.
    pub fn control_glass(&self, r: Rect, radius: f32, pointer: Option<(f32,f32)>, dock: bool) {
        self.keep(r);
        let radius = radius.min((r.bottom-r.top)*0.5);
        if dock {
            let ambient = self.ambient_light(r);
            self.piece(r, radius, shaded(self.bar_finish(r), ambient), true);
            self.moving_light(r, radius, pointer, ambient);
            return;
        }
        let w = r.right-r.left;
        let h = r.bottom-r.top;
        // Thin strokes outside the bevel keep the centre completely clear.
        // A card has none of it, as in macOS.
        for i in 1..=if h > 150. {0} else {4} {
            let b=i as f32-0.5;
            self.outline(rect(r.left-b,r.top-b+0.6,w+2.*b,h+2.*b),radius+b,
                Color{a:0.018*(5.-i as f32),..Default::default()},1.);
        }
        let ambient = self.ambient_light(r);
        let lift = (1.0 - ambient * 2.0).clamp(0.0, 1.0).powf(1.4);
        // Light on a dark desktop, a breath of shade over colours, and more of it over white or the words would be lost.
        // A card is large enough to be read without the shade, except over white.
        let colours = if h > 150. { smooth(0.12, 0.40, ambient) * 0.09 } else { 0. };
        let shade = (0.15 - colours + (0.20 + colours) * smooth(0.74, 0.98, ambient)) * self.tint.clamp(0.65, 1.35);
        // The dark choice takes most of the light away instead of adding to it.
        let lift = 0.64 * lift * (1.0 - 0.7 * ((self.tint - 1.0) / 0.28).clamp(0.0, 1.0));
        let mut top = 0.06 + 0.80 * lift;
        let mut bottom = 0.05 + 0.75 * lift;
        if h > 150. {
            // It is a little lighter than what lies behind it, as long as that is neither black nor white.
            let milk = smooth(0.12, 0.40, ambient) * (1. - smooth(0.74, 0.90, ambient));
            (top, bottom) = (top + (0.97 - top) * milk, bottom + (0.97 - bottom) * milk);
        }
        let (edge, line, thick) = if h > 150. { (1., 1., 0.9) } else { (0.34, 0.66, 0.85) };
        self.piece(r, radius, liquid::Finish {
            fringe: 0.075, power: 1., magnify: 0.26, edge, line, thick,
            top: tone([top, top + 0.006, top + 0.026], shade), bottom: tone([bottom, bottom + 0.004, bottom + 0.021], shade + 0.023),
        }, true);
        self.moving_light(r, radius, pointer, ambient);
    }

    /// The light along the edge of something round and clear, from above at one side and weaker out again at the other.
    fn shine(&self, r: Rect, radius: f32) {
        let (wide, high) = (r.right - r.left, r.bottom - r.top);
        let side = if self.side > 0.0 { (r.right, r.left) } else { (r.left, r.right) };
        _ = (|| unsafe {
            // In the whole shape, so that it has its corners, though it ends near the top.
            let ends = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: Vector2 { x: r.left, y: r.top }, endPoint: Vector2 { x: r.left, y: r.top + (high * 0.5).min(34.0) } };
            self.target.FillRoundedRectangle(&self.round(r, radius), &self.target.CreateLinearGradientBrush(&ends, None, &self.stops(white(0.13), white(0.0))?)?);
            for (from, to, light) in [((side.0, r.top), (r.left + wide / 2.0, r.bottom), 0.95), ((side.1, r.bottom), (r.left + wide / 2.0, r.top), 0.60)] {
                let ends = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: Vector2 { x: from.0, y: from.1 }, endPoint: Vector2 { x: to.0, y: to.1 } };
                for (inset, thick, part) in [(0.6, 1.2, 1.0), (2.4, 2.4, 0.22)] {
                    let brush = self.target.CreateLinearGradientBrush(&ends, None, &self.stops(white(light * part), white(0.05 * part))?)?;
                    self.target.DrawRoundedRectangle(&self.round(rect(r.left + inset, r.top + inset, wide - 2.0 * inset, high - 2.0 * inset), (radius - inset).max(0.0)), &brush, thick, None);
                }
            }
            Ok::<(), windows::core::Error>(())
        })();
    }

    /// Shows a picture along the inside of the edge as far as `deep`. The closer to the edge, the further in lies what is seen.
    fn bend(&self, bitmap: &ID2D1Bitmap, place: Matrix3x2, r: Rect, radius: f32, deep: f32) {
        self.refract(bitmap,place,r,radius,deep,1.);
    }

    fn refract(&self,bitmap:&ID2D1Bitmap,place:Matrix3x2,r:Rect,radius:f32,deep:f32,opacity:f32) {
        const STEP: f32 = 1.5;
        let (half_wide, half_high) = ((r.right - r.left) / 2.0, (r.bottom - r.top) / 2.0);
        let (x, y) = (r.left + half_wide, r.top + half_high);
        for i in (0..(deep / STEP) as usize).rev() {
            let inset = (i as f32 + 0.5) * STEP;
            let near = 1.0 - inset / deep;
            let by = 0.8 * deep * near * near;
            // The picture is made larger to show what lies further in, around the middle of the glass.
            let grow = |half: f32| half / (half - by).max(half * 0.3);
            let bent = place * Matrix3x2::translation(-x, -y) * Matrix3x2::scale(grow(half_wide), grow(half_high)) * Matrix3x2::translation(x, y);
            let Ok(brush) = self.picture_brush(bitmap, bent, opacity * (near * 2.5).min(1.0)) else { return };
            let line = rect(r.left + inset, r.top + inset, 2.0 * (half_wide - inset), 2.0 * (half_high - inset));
            unsafe { self.target.DrawRoundedRectangle(&self.round(line, (radius - inset).max(0.0)), &brush, STEP + 0.4, None) };
        }
    }

    /// A picture that covers the whole place, whatever shape it has.
    pub fn cut_out(&self, bitmap: &ID2D1Bitmap, r: Rect, radius: f32, opacity: f32) {
        let (size, wide, high) = (unsafe { bitmap.GetSize() }, r.right - r.left, r.bottom - r.top);
        let fit = (wide / size.width).max(high / size.height);
        let place = Matrix3x2::scale(fit, fit) * Matrix3x2::translation(r.left + (wide - size.width * fit) / 2.0, r.top + (high - size.height * fit) / 2.0);
        if let Ok(brush) = self.picture_brush(bitmap, place, opacity) {
            unsafe { self.target.FillRoundedRectangle(&self.round(r, radius), &brush) };
        }
    }

    /// A colour that changes from top to bottom. With `gloss` the upper half is brighter, with a sharp limit.
    pub fn sheen(&self, r: Rect, radius: f32, top: Color, bottom: Color, gloss: bool) {
        let radius = radius.min((r.bottom - r.top) / 2.0);
        _ = (|| unsafe {
            let shape = self.round(r, radius);
            let ends = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: Vector2 { x: r.left, y: r.top }, endPoint: Vector2 { x: r.left, y: r.bottom } };
            self.target.FillRoundedRectangle(&shape, &self.target.CreateLinearGradientBrush(&ends, None, &self.stops(top, bottom)?)?);
            if gloss {
                self.clipped(Rect { bottom: (r.top + r.bottom) / 2.0, ..r }, || self.fill(r, radius, white(0.16)));
            }
            Ok::<(), windows::core::Error>(())
        })();
    }

    /// A round light that fades out towards its edge.
    pub fn glow(&self, x: f32, y: f32, radius: f32, color: Color) {
        let ends = D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES { center: Vector2 { x, y }, gradientOriginOffset: Vector2 { x: 0.0, y: 0.0 }, radiusX: radius, radiusY: radius };
        _ = (|| unsafe {
            let brush = self.target.CreateRadialGradientBrush(&ends, None, &self.stops(color, Color { a: 0.0, ..color })?)?;
            self.target.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { x, y }, radiusX: radius, radiusY: radius }, &brush);
            Ok::<(), windows::core::Error>(())
        })();
    }

    /// The same light, but only inside a shape with these corners.
    pub fn glow_in(&self, r: Rect, round: f32, (x, y): (f32, f32), radius: f32, color: Color) {
        let ends = D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES { center: Vector2 { x, y }, gradientOriginOffset: Vector2 { x: 0.0, y: 0.0 }, radiusX: radius, radiusY: radius };
        _ = (|| unsafe {
            let brush = self.target.CreateRadialGradientBrush(&ends, None, &self.stops(color, Color { a: 0.0, ..color })?)?;
            self.target.FillRoundedRectangle(&self.round(r, round), &brush);
            Ok::<(), windows::core::Error>(())
        })();
    }

    /// Turns what `paint` draws around a point.
    pub fn tilted(&self, degrees: f32, x: f32, y: f32, paint: impl FnOnce()) {
        self.transformed((x, y), (1.0, 1.0), (0.0, 0.0), degrees, paint);
    }

    /// Compose with the current transform so the reflection follows the same motion.
    pub fn transformed(&self, (x, y): (f32, f32), scale: (f32, f32), offset: (f32, f32), degrees: f32, paint: impl FnOnce()) {
        let mut previous = Matrix3x2::identity();
        unsafe { self.target.GetTransform(&mut previous) };
        let next = Matrix3x2::translation(-x, -y) * Matrix3x2::scale(scale.0, scale.1)
            * Matrix3x2::rotation_around(degrees, Vector2 { x: 0.0, y: 0.0 })
            * Matrix3x2::translation(x + offset.0, y + offset.1) * previous;
        unsafe { self.target.SetTransform(&next) };
        paint();
        unsafe { self.target.SetTransform(&previous) };
    }


    /// Glass from edge to edge, for a window that Windows itself gives its shape and shadow.
    pub fn sheet(&self, r: Rect) {
        self.fill(r, 0.0, Color { r: 0.1, g: 0.11, b: 0.14, a: 1.0 });
        _ = self.try_glass(r, 0.0);
    }

    fn try_glass(&self, r: Rect, radius: f32) -> Result<()> {
        let (shape, middle) = (self.round(r, radius), (r.left + r.right) / 2.0);
        let half = (r.right - r.left) / 2.0;
        unsafe {
            self.frost(r, radius);
            let tint = self.target.CreateLinearGradientBrush(
                &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: Vector2 { x: middle, y: r.top }, endPoint: Vector2 { x: middle, y: r.bottom } },
                None,
                &self.stops(Color { r: 0.075, g: 0.085, b: 0.11, a: 0.66 * self.tint }, Color { r: 0.055, g: 0.06, b: 0.08, a: 0.74 * self.tint })?,
            )?;
            self.target.FillRoundedRectangle(&shape, &tint);

            let source = Vector2 { x: middle + self.side * half, y: r.top };
            let reach = half.clamp(60.0, 190.0);
            let glow = self.target.CreateRadialGradientBrush(
                &D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES { center: source, radiusX: reach, radiusY: reach, ..Default::default() },
                None,
                &self.stops(tone(self.light, 0.10), tone(self.light, 0.0))?,
            )?;
            self.target.FillRoundedRectangle(&shape, &glow);

            let edge = self.target.CreateLinearGradientBrush(
                &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: source, endPoint: Vector2 { x: middle - self.side * half, y: r.bottom } },
                None,
                &self.stops(tone(self.light, 0.42), white(0.07))?,
            )?;
            let inner = rect(r.left + 0.5, r.top + 0.5, r.right - r.left - 1.0, r.bottom - r.top - 1.0);
            self.target.DrawRoundedRectangle(&self.round(inner, radius - 0.5), &edge, 1.0, None);
        }
        Ok(())
    }

    fn picture_brush(&self, bitmap: &ID2D1Bitmap, transform: Matrix3x2, opacity: f32) -> Result<ID2D1BitmapBrush> {
        let look = D2D1_BITMAP_BRUSH_PROPERTIES { extendModeX: D2D1_EXTEND_MODE_CLAMP, extendModeY: D2D1_EXTEND_MODE_CLAMP, interpolationMode: D2D1_BITMAP_INTERPOLATION_MODE_LINEAR };
        unsafe { self.target.CreateBitmapBrush(bitmap, Some(&look), Some(&D2D1_BRUSH_PROPERTIES { opacity, transform })) }
    }

    /// Parts of a picture that has `scale` pixels to a unit. Their sides are not softened, or lines would show between them.
    pub fn pieces(&self, bitmap: &ID2D1Bitmap, scale: f32, pieces: Vec<crate::logic::Piece>) {
        unsafe {
            self.target.SetAntialiasMode(D2D1_ANTIALIAS_MODE_ALIASED);
            for (part, [left, top, right, bottom], shows) in pieces {
                let [l, t, r, b] = part.map(|n| n * scale);
                self.target.DrawBitmap(bitmap, Some(&Rect { left, top, right, bottom }), shows, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, Some(&Rect { left: l, top: t, right: r, bottom: b }));
            }
            self.target.SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
        }
    }

    pub fn picture(&self, bitmap: &ID2D1Bitmap, r: Rect, radius: f32, opacity: f32) {
        unsafe {
            let size = bitmap.GetSize();
            let place = Matrix3x2::scale((r.right - r.left) / size.width, (r.bottom - r.top) / size.height) * Matrix3x2::translation(r.left, r.top);
            if let Ok(brush) = self.picture_brush(bitmap, place, opacity) {
                self.target.FillRoundedRectangle(&self.round(r, radius), &brush);
            }
        }
    }

    /// A picture that was made for this size gets exactly its own pixels on the screen. In between two pixels it would be blurred.
    pub fn icon(&self, bitmap: &ID2D1Bitmap, r: Rect) {
        let (mut dpi, mut unused, wide) = (0.0, 0.0, unsafe { bitmap.GetSize() }.width);
        unsafe { self.target.GetDpi(&mut dpi, &mut unused) };
        let scale = dpi / 96.0;
        let exact = ((r.right - r.left) * scale - wide).abs() < 0.6;
        self.picture(bitmap, if exact { rect((r.left * scale).round() / scale, (r.top * scale).round() / scale, wide / scale, wide / scale) } else { r }, 0.0, 1.0);
    }

    /// The same in the middle of a place, as large as it was made.
    pub fn small_icon(&self, bitmap: &ID2D1Bitmap, r: Rect) {
        let (mut dpi, mut unused) = (0.0, 0.0);
        unsafe { self.target.GetDpi(&mut dpi, &mut unused) };
        let wide = unsafe { bitmap.GetSize() }.width * 96.0 / dpi;
        self.icon(bitmap, rect((r.left + r.right - wide) / 2.0, (r.top + r.bottom - wide) / 2.0, wide, wide));
    }

    pub fn ring(&self, x: f32, y: f32, radius: f32, part: f32) {
        const STROKE: f32 = 5.0;
        let circle = D2D1_ELLIPSE { point: Vector2 { x: x, y: y }, radiusX: radius, radiusY: radius };
        _ = (|| unsafe {
            self.target.DrawEllipse(&circle, &self.solid(white(0.10))?, STROKE, None);
            if part > 0.001 {
                // Dash lengths are measured in stroke widths.
                let dashes = [part.min(1.0) * std::f32::consts::TAU * radius / STROKE, 1000.0];
                let style = self.factory.CreateStrokeStyle(&D2D1_STROKE_STYLE_PROPERTIES { dashCap: D2D1_CAP_STYLE_ROUND, dashStyle: D2D1_DASH_STYLE_CUSTOM, miterLimit: 10.0, ..Default::default() }, Some(&dashes))?;
                let turn = Matrix3x2::rotation_around(90.0, Vector2 { x: x, y: y }) * self.base();
                self.target.SetTransform(&turn);
                self.target.DrawEllipse(&circle, &self.solid(tone(self.light, 1.0))?, STROKE, &style);
                self.reset_transform();
            }
            Ok::<(), windows::core::Error>(())
        })();
    }

    /// The clock that stands in the wallpaper, for its card in the settings.
    pub fn depth_card(&self, r: Rect, radius: f32) {
        let read = || self.bitmap(&self.picture_from_bytes(include_bytes!("../bilder/klocka-djup.jpg"), 480, 270)?);
        if let Some(bitmap) = self.depth_card.get_or_init(|| read().ok()) {
            self.cut_out(bitmap, r, radius, 1.0);
        }
    }

    /// Glimt's own mark, the one of the program's icon.
    pub fn emblem(&self, r: Rect) {
        let read = || self.bitmap(&self.picture_from_bytes(include_bytes!("../bilder/glimt.ico"), 128, 128)?);
        if let Some(bitmap) = self.emblem.get_or_init(|| read().ok()) {
            self.picture(bitmap, r, 0.0, 1.0);
        }
    }

    /// A cord with lamps that hangs down from `(x, y)` in this many bows to each side. The picture of it is made once, because drawing every lamp takes 15 ms along a whole taskbar.
    pub fn lamps(&self, x: f32, y: f32, bows: usize) {
        let Some(bitmap) = self.lamps.get_or_init(|| self.bitmap(&string_of_lamps()).ok()) else { return };
        let half = bows as f32 * BOW;
        if let Ok(brush) = self.picture_brush(bitmap, Matrix3x2::scale(0.5, 0.5) * Matrix3x2::translation(x, y), 1.0) {
            unsafe {
                brush.SetExtendModeX(D2D1_EXTEND_MODE_WRAP);
                self.target.FillRectangle(&rect(x - half, y, 2.0 * half, BOW_HIGH), &brush);
            }
        }
    }

    /// What `paint` draws in a place, painted once and then only copied until something it takes its look from has changed.
    /// There is room for one, and it may not depend on anything else than what `Looks` holds.
    pub fn kept(&self, r: Rect, paint: impl Fn()) {
        let mut dots = (0.0, 0.0);
        unsafe { self.target.GetDpi(&mut dots.0, &mut dots.1) };
        let scale = dots.0 / 96.0;
        let base = self.base();
        // Whole pixels, so that the copy is as sharp as what it was taken from.
        let px = D2D_RECT_U { left: (r.left * scale).floor().max(0.0) as u32, top: (r.top * scale).floor().max(0.0) as u32, right: (r.right * scale).ceil() as u32, bottom: (r.bottom * scale).ceil() as u32 };
        let place = Rect { left: px.left as f32 / scale, top: px.top as f32 / scale, right: px.right as f32 / scale, bottom: px.bottom as f32 / scale };
        let looks = Looks { turn: self.turn, light: self.light, theme: self.theme.get(), numbers: [self.side, self.tint, self.corners.get(), self.screen.0, self.screen.1, self.origin.0, self.origin.1, place.left, place.top, place.right, place.bottom, scale] };
        let put = |bitmap: &ID2D1Bitmap| unsafe { self.target.DrawBitmap(bitmap, Some(&place), 1.0, D2D1_BITMAP_INTERPOLATION_MODE_NEAREST_NEIGHBOR, None) };
        if let Some((_, bitmap)) = self.kept.borrow().as_ref().filter(|k| k.0 == looks) {
            return put(bitmap);
        }
        // It is painted on an empty place, and what was there is put back under it.
        let copy = || unsafe {
            let bitmap = self.target.CreateBitmap(D2D_SIZE_U { width: px.right - px.left, height: px.bottom - px.top }, None, 0, &D2D1_BITMAP_PROPERTIES { pixelFormat: PIXELS, dpiX: 96.0, dpiY: 96.0 })?;
            bitmap.CopyFromRenderTarget(None, &self.target, Some(&px))?;
            Ok::<_, windows::core::Error>(bitmap)
        };
        let empty = || unsafe {
            self.target.PushAxisAlignedClip(&place, D2D1_ANTIALIAS_MODE_ALIASED);
            self.target.Clear(Some(&Color::default()));
        };
        // Not in a picture that is moved or made smaller, nor where a part of it is cut off.
        let Some(under) = (base == Matrix3x2::identity()).then(copy).and_then(|c| c.ok()) else { return paint() };
        empty();
        paint();
        unsafe { self.target.PopAxisAlignedClip() };
        let made = copy();
        empty();
        put(&under);
        unsafe { self.target.PopAxisAlignedClip() };
        match made {
            Ok(bitmap) => {
                put(&bitmap);
                *self.kept.borrow_mut() = Some((looks, bitmap));
            }
            Err(_) => paint(),
        }
    }

    /// Gives back the memory of what is kept.
    pub fn forget(&self) {
        self.kept.take();
    }

    pub fn clipped(&self, r: Rect, paint: impl FnOnce()) {
        unsafe {
            self.target.PushAxisAlignedClip(&r, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            paint();
            self.target.PopAxisAlignedClip();
        }
    }

    /// The same with corners as round as those of `fill`.
    pub fn clipped_round(&self, r: Rect, radius: f32, paint: impl FnOnce()) {
        let shape = self.round(r, radius);
        let Ok(mask) = (unsafe { self.factory.CreateRoundedRectangleGeometry(&shape) }) else { return };
        let mut layer = D2D1_LAYER_PARAMETERS {
            contentBounds: r,
            geometricMask: std::mem::ManuallyDrop::new(mask.cast().ok()),
            maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
            maskTransform: Matrix3x2::identity(),
            opacity: 1.0,
            ..Default::default()
        };
        unsafe {
            self.target.PushLayer(&layer, None);
            paint();
            self.target.PopLayer();
            std::mem::ManuallyDrop::drop(&mut layer.geometricMask);
        }
    }

    // ---------- text ----------

    pub fn text(&self, text: &str, r: Rect, size: f32, weight: i32, align: Align, color: Color) {
        #[cfg(test)]
        {
            crate::lang::look_for_swedish(text);
            self.hear(text, r, size, weight, align, color.a);
        }
        self.write_text(text, r, size, weight, align, color, false);
    }

    /// Remembers where the ink of a text is, reckoned from its size, and whether it had room.
    #[cfg(test)]
    fn hear(&self, text: &str, r: Rect, size: f32, weight: i32, align: Align, alpha: f32) {
        // What fades away gives place to something else, and the small pictures are not there to be read.
        if !self.hears.get() || text.trim().is_empty() || alpha < 0.25 || self.small.get().2 != 1.0 {
            return;
        }
        let room = r.right - r.left;
        let (ink, cut) = if align == Align::Page {
            let (letters, mut took): (Vec<u16>, _) = (text.encode_utf16().collect(), DWRITE_TEXT_METRICS::default());
            unsafe { self.write.CreateTextLayout(&letters, &self.font(size, weight, align, false).unwrap(), room, 4000.0).unwrap().GetMetrics(&mut took).unwrap() };
            (Rect { right: r.left + took.width, bottom: r.top + took.height, ..r }, took.height > r.bottom - r.top + 1.0)
        } else {
            let (wide, middle) = (self.width(text, size, weight), (r.top + r.bottom) / 2.0);
            let left = match align {
                Align::Center => (r.left + r.right - wide) / 2.0,
                Align::Right => r.right - wide,
                _ => r.left,
            };
            let deep = if text.contains(['g', 'j', 'p', 'q', 'y', 'ç', ',', ';', '(', ')', '|']) { 0.62 } else { 0.42 };
            (Rect { left: left.max(r.left), top: middle - 0.32 * size, right: (left + wide).min(r.right), bottom: middle + deep * size }, wide > room + 0.5)
        };
        self.said.borrow_mut().push((text.into(), ink, cut));
    }

    #[cfg(test)]
    fn look_for_bad_texts(&self, width: i32, height: i32) {
        let (said, mut bad) = (self.said.take(), vec![]);
        for (i, (text, ink, cut)) in said.iter().enumerate() {
            if *cut {
                bad.push(format!("{width}x{height} cut: {text}"));
            }
            for (other, below, _) in &said[..i] {
                let across = ink.right.min(below.right) - ink.left.max(below.left);
                let apart = ink.top.max(below.top) - ink.bottom.min(below.bottom);
                if across > 0.0 && apart < 1.5 && text != other {
                    bad.push(format!("{width}x{height} {apart:.1} apart: {other} | {text}"));
                }
            }
        }
        self.bad_texts.borrow_mut().append(&mut bad);
    }

    /// The room that a line of text takes.
    pub fn width(&self, text: &str, size: f32, weight: i32) -> f32 {
        let text: Vec<u16> = text.encode_utf16().collect();
        let mut room = DWRITE_TEXT_METRICS::default();
        _ = self.font(size, weight, Align::Left, false).and_then(|font| unsafe { self.write.CreateTextLayout(&text, &font, 4000.0, 100.0)?.GetMetrics(&mut room) });
        room.width
    }

    /// The text in two lines that each fit in `wide`, parted between words. The rest of it stays in the second, which ends with dots when it is drawn.
    pub fn two_lines<'a>(&self, text: &'a str, wide: f32, size: f32, weight: i32) -> (&'a str, &'a str) {
        let text = text.trim();
        if self.width(text, size, weight) <= wide {
            return (text, "");
        }
        let at = text.match_indices(char::is_whitespace).map(|m| m.0).take_while(|at| self.width(&text[..*at], size, weight) <= wide).last();
        at.map_or((text, ""), |at| (&text[..at], text[at..].trim_start()))
    }

    /// One line with `gap` between its letters, and what is seen of it exactly in the middle of `r`, whatever room the font leaves beside the first and the last one.
    /// It gets smaller rather than wider than `r`. The colours are painted on top of each other, each with its own offset.
    pub fn centred(&self, text: &str, r: Rect, size: f32, weight: i32, gap: f32, colours: &[(f32, f32, Color)]) -> Result<()> {
        #[cfg(test)]
        crate::lang::look_for_swedish(text);
        let text: Vec<u16> = text.encode_utf16().collect();
        let (wide, high) = (r.right - r.left, r.bottom - r.top);
        let all = DWRITE_TEXT_RANGE { startPosition: 0, length: text.len() as u32 };
        let set = |size: f32| -> Result<(IDWriteTextLayout, f32, f32)> {
            unsafe {
                let layout = self.write.CreateTextLayout(&text, &self.font(size, weight, Align::Left, false)?, 4000.0, high)?;
                layout.cast::<IDWriteTextLayout1>()?.SetCharacterSpacing(0.0, gap * size, 0.0, all)?;
                let ink = layout.GetOverhangMetrics()?; // how far it reaches outside of its box
                Ok((layout, -ink.left, 4000.0 + ink.right))
            }
        };
        let (mut layout, mut from, mut to) = set(size)?;
        if to - from > wide {
            (layout, from, to) = set((size * wide / (to - from) * 10.0).floor() / 10.0)?;
        }
        let x = r.left + (wide - from - to) / 2.0;
        for &(right, down, color) in colours {
            unsafe { self.target.DrawTextLayout(Vector2 { x: x + right, y: r.top + down }, &layout, &self.solid(color)?, D2D1_DRAW_TEXT_OPTIONS_NONE) };
        }
        Ok(())
    }

    /// Symbols from the icon font that ships with Windows 10 and 11.
    pub fn symbol(&self, symbol: &str, r: Rect, size: f32, color: Color) {
        if symbol == PANES {
            let side = size * 0.92;
            return self.flag(rect((r.left + r.right - side) / 2.0, (r.top + r.bottom - side) / 2.0, side, side), [color; 4]);
        }
        self.write_text(symbol, r, size, 400, Align::Center, color, true);
    }

    #[allow(clippy::too_many_arguments)]
    fn write_text(&self, text: &str, r: Rect, size: f32, weight: i32, align: Align, color: Color, symbol: bool) {
        let text: Vec<u16> = text.encode_utf16().collect();
        if self.floating.get() && color.r + color.g + color.b > 1.5
            && let (Ok(font), Ok(brush)) = (self.font(size, weight, align, symbol), self.solid(Color { r: 0.0, g: 0.0, b: 0.04, a: 0.22 * color.a }))
        {
            let shadow = if self.light_shadow.get() {
                &[(0.0,0.6)][..]
            } else { &[(0.0, 1.0), (-0.8, 0.4), (0.8, 0.4), (0.0, 2.0)][..] };
            for &(x,y) in shadow {
                let r = Rect { left: r.left + x, top: r.top + y, right: r.right + x, bottom: r.bottom + y };
                unsafe { self.target.DrawText(&text, &font, &r, &brush, D2D1_DRAW_TEXT_OPTIONS_CLIP, DWRITE_MEASURING_MODE_NATURAL) }
            }
        }
        if let (Ok(font), Ok(brush)) = (self.font(size, weight, align, symbol), self.solid(color)) {
            unsafe { self.target.DrawText(&text, &font, &r, &brush, D2D1_DRAW_TEXT_OPTIONS_CLIP | D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT, DWRITE_MEASURING_MODE_NATURAL) }
        }
    }

    fn font(&self, size: f32, weight: i32, align: Align, symbol: bool) -> Result<IDWriteTextFormat> {
        let typed = self.typed.get() && !symbol;
        let face = if symbol { Face::Plain } else { self.face.get() };
        let key = ((size * 10.0) as u32, weight + typed as i32 + 2 * face as i32, align as u8, symbol);
        if let Some(font) = self.fonts.borrow().get(&key) {
            return Ok(font.clone());
        }
        // Every size has a cut that was drawn for it.
        let family = match (symbol, self.modern) {
            (true, _) => if self.symbols { w!("Segoe Fluent Icons") } else { w!("Segoe MDL2 Assets") },
            _ if face == Face::Poster => w!("Impact"),
            _ if face == Face::Hand => w!("Ink Free"),
            _ if typed => w!("Consolas"),
            (_, false) => w!("Segoe UI"),
            _ if size < 11.5 => w!("Segoe UI Variable Small"),
            _ if size < 20.0 => w!("Segoe UI Variable Text"),
            _ => w!("Segoe UI Variable Display"),
        };
        unsafe {
            let font = self.write.CreateTextFormat(family, None, DWRITE_FONT_WEIGHT(weight), DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, size, w!("sv-SE"))?;
            font.SetTextAlignment(match align {
                Align::Left | Align::Page => DWRITE_TEXT_ALIGNMENT_LEADING,
                Align::Center => DWRITE_TEXT_ALIGNMENT_CENTER,
                Align::Right => DWRITE_TEXT_ALIGNMENT_TRAILING,
            })?;
            if align != Align::Page {
                font.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
                font.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
                let dots = self.write.CreateEllipsisTrimmingSign(&font)?;
                font.SetTrimming(&DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, ..Default::default() }, &dots)?;
            }
            self.fonts.borrow_mut().insert(key, font.clone());
            Ok(font)
        }
    }
}

fn blend(opacity: f32) -> BLENDFUNCTION {
    BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, SourceConstantAlpha: (opacity * 255.0) as u8, AlphaFormat: AC_SRC_ALPHA as u8, ..Default::default() }
}


/// Three box blurs in each direction look like a Gaussian blur.
/// How wide the blurred wallpaper is.
const SOFT: u32 = 320;

/// What glass shows of the wallpaper.
pub struct Backdrop {
    pub soft: Picture,
    pub sharp: Option<Picture>,
}

impl Backdrop {
    /// From a picture as large as `Gfx::small_screen` asks for.
    pub fn new(mut picture: Picture) -> Backdrop {
        if picture.width < 3 * SOFT {
            blur(&mut picture, 6);
            return Backdrop { soft: picture, sharp: None };
        }
        let mut soft = thirds(&picture);
        blur(&mut soft, 6);
        blur(&mut picture, 1);
        Backdrop { soft, sharp: Some(picture) }
    }
}

/// Lamps in the colours of old tree lights: red, gold, green, blue and pink.
pub const LAMPS: [Rgb; 5] = [[1.0, 0.27, 0.22], [1.0, 0.78, 0.30], [0.30, 0.88, 0.42], [0.36, 0.66, 1.0], [1.0, 0.48, 0.78]];
/// How wide each bow of the cord between them is, and how far down its light reaches.
pub const BOW: f32 = 24.0;
const BOW_HIGH: f32 = 16.0;

/// One bow with a lamp for each colour, in twice the size. They fit together without a seam.
fn string_of_lamps() -> Picture {
    let (width, height) = ((BOW * 2.0) as u32 * LAMPS.len() as u32, (BOW_HIGH * 2.0) as u32);
    let mut pixels = Vec::with_capacity((width * height * 4) as usize);
    for (row, col) in (0..height).flat_map(|row| (0..width).map(move |col| (row, col))) {
        let (x, y) = ((col as f32 + 0.5) / 2.0, (row as f32 + 0.5) / 2.0);
        let (lamp, along) = (LAMPS[(x / BOW) as usize], x % BOW / BOW);
        let mut dot = [0.0f32; 4];
        let mut over = |[r, g, b]: Rgb, alpha: f32| {
            let alpha = alpha.clamp(0.0, 1.0);
            dot.iter_mut().zip([b, g, r, 1.0]).for_each(|(d, c)| *d = c * alpha + *d * (1.0 - alpha));
        };
        let from = |dx: f32, dy: f32| (x % BOW - BOW / 2.0 - dx).hypot(y - 5.5 - dy);
        let cord = (y - 1.0 - 13.0 * along * (1.0 - along)).abs() / (1.0 + (13.0 / BOW * (1.0 - 2.0 * along)).powi(2)).sqrt();
        over([0.05, 0.17, 0.09], (0.7 - cord) * 2.0 + 0.5);
        over(lamp, 0.42 * (1.0 - from(0.0, 0.0) / 9.7));
        over(lamp, (2.7 - from(0.0, 0.0)) * 2.0 + 0.5);
        over([1.0; 3], 0.75 * ((0.9 - from(-0.5, -0.7)) * 2.0 + 0.5).clamp(0.0, 1.0));
        pixels.extend(dot.map(|d| (d * 255.0).round() as u8));
    }
    Picture { width, height, pixels }
}

/// A ball of clear glass with the middle of a picture in it: large in its middle, and pressed together towards its edge.
pub fn orb(picture: &Picture, size: u32) -> Picture {
    let (wide, high, half) = (picture.width as f32, picture.height as f32, size as f32 / 2.0);
    let pixel = |x: usize, y: usize, c: usize| picture.pixels[(y.min(picture.height as usize - 1) * picture.width as usize + x.min(picture.width as usize - 1)) * 4 + c] as f32;
    let light = |x: f32, y: f32, at: (f32, f32), far: f32| (-((x - at.0).powi(2) + (y - at.1).powi(2)) / (far * far)).exp();
    let mut pixels = Vec::with_capacity((size * size * 4) as usize);
    for (row, col) in (0..size).flat_map(|row| (0..size).map(move |col| (row, col))) {
        let (x, y) = ((col as f32 + 0.5 - half) / half, (row as f32 + 0.5 - half) / half);
        let out = x.hypot(y);
        let alpha = ((1.0 - out) * half + 0.5).clamp(0.0, 1.0);
        if alpha == 0.0 {
            pixels.extend([0; 4]);
            continue;
        }
        let bent = 0.60 + 0.38 * out.powi(4);
        let (px, py) = ((wide / 2.0 + x * bent * high / 2.0 - 0.5).max(0.0), (high / 2.0 + y * bent * high / 2.0 - 0.5).max(0.0));
        let (left, top, right, down) = (px as usize, py as usize, px.fract(), py.fract());
        // Darker where the glass turns away, and light from above that comes out again below.
        let shade = 1.0 - 0.42 * out.powi(5);
        let edge = ((out - 0.93) / 0.07).clamp(0.0, 1.0) * (0.22 + 0.60 * ((-x * 0.5 - y) / out.max(0.01)).max(0.0) + 0.35 * ((x * 0.5 + y) / out.max(0.01)).max(0.0));
        let shine = (0.72 * light(x, y, (-0.38, -0.56), 0.24) + 0.24 * light(x, y, (0.42, 0.62), 0.30) + edge).min(1.0);
        for c in 0..3 {
            let seen = (pixel(left, top, c) * (1.0 - right) + pixel(left + 1, top, c) * right) * (1.0 - down) + (pixel(left, top + 1, c) * (1.0 - right) + pixel(left + 1, top + 1, c) * right) * down;
            pixels.push(((seen * shade * (1.0 - shine) + 255.0 * shine) * alpha) as u8);
        }
        pixels.push((255.0 * alpha) as u8);
    }
    Picture { width: size, height: size, pixels }
}

/// The same picture with a third of the pixels each way.
fn thirds(picture: &Picture) -> Picture {
    let (wide, width, height) = (picture.width as usize, picture.width as usize / 3, (picture.height as usize / 3).max(1));
    let mut pixels = Vec::with_capacity(width * height * 4);
    for (y, x, c) in (0..height).flat_map(|y| (0..width).flat_map(move |x| (0..4).map(move |c| (y, x, c)))) {
        // The middle one of each nine is enough for something that is blurred next.
        pixels.push(picture.pixels[(((3 * y + 1).min(picture.height as usize - 1)) * wide + 3 * x + 1) * 4 + c]);
    }
    Picture { width: width as u32, height: height as u32, pixels }
}

pub fn blur(picture: &mut Picture, radius: usize) {
    let (w, h) = (picture.width as usize, picture.height as usize);
    for _ in 0..3 {
        for (lines, length, line_step, step) in [(h, w, w * 4, 4), (w, h, 4, w * 4)] {
            let mut line = vec![0u8; length];
            for start in (0..lines).flat_map(|l| (0..4).map(move |c| l * line_step + c)) {
                (0..length).for_each(|i| line[i] = picture.pixels[start + i * step]);
                let at = |i: isize| line[i.clamp(0, length as isize - 1) as usize] as usize;
                let r = radius as isize;
                let mut sum: usize = (-r..=r).map(at).sum();
                for i in 0..length as isize {
                    picture.pixels[start + i as usize * step] = (sum / (2 * radius + 1)) as u8;
                    sum = sum + at(i + r + 1) - at(i - r);
                }
            }
        }
    }
}

pub fn save_png(images: &IWICImagingFactory, path: &str, width: u32, height: u32, pixels: &[u8]) -> Result<()> {
    unsafe {
        let stream = images.CreateStream()?;
        stream.InitializeFromFilename(&HSTRING::from(path), GENERIC_WRITE.0)?;
        let encoder = images.CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null())?;
        encoder.Initialize(&stream, WICBitmapEncoderNoCache)?;
        let mut frame = None;
        encoder.CreateNewFrame(&mut frame, std::ptr::null_mut())?;
        let frame = frame.unwrap();
        frame.Initialize(None)?;
        frame.SetSize(width, height)?;
        let mut format = GUID_WICPixelFormat32bppBGRA;
        frame.SetPixelFormat(&mut format)?;
        frame.WritePixels(height, width * 4, pixels)?;
        frame.Commit()?;
        encoder.Commit()
    }
}

#[cfg(test)]
mod tests {
    /// One that the font lacks is only an empty box.
    #[test]
    fn the_icon_font_has_every_symbol() {
        _ = unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED) };
        let g = Gfx::new().unwrap();
        if !g.symbols {
            return; // Windows 10, whose font has fewer
        }
        let font = unsafe {
            let (mut fonts, mut index, mut found) = (None, 0, BOOL(0));
            g.write.GetSystemFontCollection(&mut fonts, false).unwrap();
            let fonts = fonts.unwrap();
            fonts.FindFamilyName(w!("Segoe Fluent Icons"), &mut index, &mut found).unwrap();
            fonts.GetFontFamily(index).unwrap().GetFirstMatchingFont(DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL).unwrap()
        };
        let mut seen = 0;
        for file in std::fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/src")).unwrap().flatten().filter(|f| f.path().extension().is_some_and(|e| e == "rs")) {
            let text = std::fs::read_to_string(file.path()).unwrap();
            for code in text.split("\\u{").skip(1).filter_map(|rest| u32::from_str_radix(rest.split('}').next()?, 16).ok()) {
                // The first and the last are the ends of the range, and not symbols.
                if (0xE001..0xF8FE).contains(&code) {
                    assert!(unsafe { font.HasCharacter(code) }.unwrap().as_bool(), "{code:X} in {:?}", file.file_name());
                    seen += 1;
                }
            }
        }
        assert!(seen > 100);
    }

    #[test]
    fn a_faint_shadow_does_not_catch_the_pointer() {
        // Two pixels a line, two lines: a faint one and a clear one, then the same inside a place that catches clicks.
        let mut pixels = vec![9, 9, 9, 8, 50, 50, 50, 200, 9, 9, 9, 1, 0, 0, 0, 0];
        clear_faint(&mut pixels, 2, &[super::rect(0.0, 1.0, 1.0, 1.0)], 1.0);
        assert_eq!(pixels, [0, 0, 0, 0, 50, 50, 50, 200, 9, 9, 9, 1, 0, 0, 0, 0]);
    }

    use super::*;

    /// The snip paints its frame straight onto the still picture, and Microsoft's pages do not say that this keeps what was there.
    #[test]
    fn what_a_dc_holds_stays_under_what_is_painted_onto_it() {
        _ = unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED) };
        let g = Gfx::new().unwrap();
        for alpha in [0u8, 255] {
            unsafe {
                let mut bits: *mut c_void = std::ptr::null_mut();
                let dc = CreateCompatibleDC(None);
                let bitmap = CreateDIBSection(Some(dc), &top_down_bitmap(64, 64), DIB_RGB_COLORS, &mut bits, None, 0).unwrap();
                let old = SelectObject(dc, bitmap.into());
                let pixels = std::slice::from_raw_parts_mut(bits as *mut u8, 64 * 64 * 4);
                pixels.chunks_mut(4).for_each(|p| p.copy_from_slice(&[10, 200, 30, alpha]));
                g.onto(dc, RECT { left: 16, top: 16, right: 48, bottom: 48 }, |g| g.fill(rect(0.0, 0.0, 16.0, 32.0), 0.0, Color { r: 0.0, g: 0.0, b: 0.0, a: 0.45 })).unwrap();
                let at = |x: usize, y: usize| [pixels[(y * 64 + x) * 4], pixels[(y * 64 + x) * 4 + 1], pixels[(y * 64 + x) * 4 + 2]];
                for (x, y) in [(8, 8), (15, 32), (48, 32), (32, 15), (40, 32)] {
                    assert_eq!(at(x, y), [10, 200, 30], "alpha {alpha}: changed at {x}, {y}");
                }
                let dimmed = at(24, 32);
                assert!([5u8, 110, 16].iter().zip(dimmed).all(|(a, b)| a.abs_diff(b) <= 2), "alpha {alpha}: {dimmed:?}");
                SelectObject(dc, old);
                _ = DeleteObject(bitmap.into());
                _ = DeleteDC(dc);
            }
        }
    }

    #[test]
    fn what_is_kept_looks_the_same_and_is_painted_once() {
        use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
        _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let (mut g, times) = (Gfx::new().unwrap(), Cell::new(0));
        let picture = |g: &Gfx, keep: bool| g.canvas(90, 60, 1.5, |g| {
            g.fill(rect(0.0, 0.0, 60.0, 40.0), 0.0, Color { r: 0.2, g: 0.4, b: 0.6, a: 0.5 }); // see-through, so twice would show
            let paint = || {
                times.set(times.get() + 1);
                g.fill(rect(10.3, 8.2, 30.0, 20.0), 6.0, tone(g.light, 0.7));
            };
            if keep { g.kept(rect(5.3, 5.3, 45.0, 30.0), paint) } else { paint() }
        }, |_, pixels| Ok(pixels.to_vec())).unwrap();
        for light in [[1.0, 0.5, 0.2], [0.1, 0.9, 0.3]] {
            g.light = light; // a new look is painted again
            let plain = picture(&g, false);
            times.set(0);
            for _ in 0..3 {
                assert!(picture(&g, true).iter().zip(&plain).all(|(a, b)| a.abs_diff(*b) <= 2));
            }
            assert_eq!(times.get(), 1);
        }
    }

    #[test]
    fn transparent_bar_keeps_the_desktop_visible() {
        use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
        _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let mut g = Gfx::new().unwrap();
        g.screen = (640.,480.);
        g.bends = true;
        g.load_wallpaper(&crate::sys::wallpaper_path());
        for scale in [1.,1.25,1.5,2.] {
            let w = (240.*scale) as i32;
            let h = (80.*scale) as i32;
            for desktop in [false,true] {
                let r = rect(10.,10.,220.,60.);
                g.canvas(w,h,scale,|g| g.glass_bar(r,16.,None,desktop),|_,pixels| {
                    let alpha = |x:i32,y:i32| pixels[((y*w+x)*4+3) as usize];
                    assert_eq!(alpha(0,0),0);
                    assert!((15..100).contains(&alpha(w/2,h/2)), "the centre must show most of the live desktop");
                    assert!(alpha(w/2,(10.*scale) as i32)>alpha(w/2,h/2));
                    Ok(())
                }).unwrap();
            }
        }
    }

    #[test]
    #[ignore = "needs an unobstructed interactive Windows desktop"]
    fn compositor_updates_behind_unchanged_glass() {
        use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
        use windows::Win32::Graphics::Dwm::DwmFlush;
        use windows::Win32::UI::WindowsAndMessaging::*;
        use windows::Win32::UI::HiDpi::*;
        use windows::core::w;
        unsafe {
            _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let previous = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            let g = Gfx::new().unwrap();
            let make = || CreateWindowExW(WS_EX_LAYERED | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
                w!("Static"),None,WS_POPUP,90,90,240,80,None,None,None,None).unwrap();
            let back = make();
            let front = make();
            let paint = |c| g.show(back,(90,90),(240,80),1.,1.,|g|g.fill(rect(0.,0.,240.,80.),0.,tone(c,1.))).unwrap();
            paint([1.,0.,0.]);
            _ = ShowWindow(back,SW_SHOWNOACTIVATE);
            g.show(front,(90,90),(240,80),1.,1.,|g|g.glass_bar(rect(10.,10.,220.,60.),16.,None,false)).unwrap();
            _ = ShowWindow(front,SW_SHOWNOACTIVATE);
            let sample = || {
                _ = DwmFlush();
                _ = DwmFlush();
                let dc = GetDC(None);
                let pixel = GetPixel(dc,210,130).0;
                ReleaseDC(None,dc);
                (pixel&255,(pixel>>8)&255,(pixel>>16)&255)
            };
            let red = sample();
            paint([0.,0.,1.]);
            let blue = sample();
            _ = DestroyWindow(front);
            _ = DestroyWindow(back);
            _ = SetThreadDpiAwarenessContext(previous);
            assert!(red.0>145 && blue.2>145 && red.2<100 && blue.0<100 && red.1>0 && blue.1>0,"{red:?} {blue:?}");
        }
    }

    #[test]
    fn dropping_graphics_releases_the_canvas() {
        use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
        _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let g = Gfx::new().unwrap();
        let of = |side| g.canvas(side, side, 1.0, |_| {}, |dc, _| Ok((dc, unsafe { GetCurrentObject(dc, OBJ_BITMAP) }))).unwrap();
        let (dc, bitmap) = of(32);
        assert!(of(64) != (dc, bitmap) && unsafe { GetCurrentObject(dc, OBJ_BITMAP) } == bitmap && of(32) == (dc, bitmap), "each has its bitmap chosen for good");
        let exists = || unsafe { GetObjectW(bitmap, size_of::<BITMAP>() as i32, Some(&mut BITMAP::default() as *mut _ as _)) != 0 };
        assert!(exists());
        drop(g);
        assert!(!exists());
        assert!(unsafe { GetCurrentObject(dc, OBJ_BITMAP) }.is_invalid());
    }

    thread_local! {
        /// Memory is not asked for before a picture, as it once was.
        pub static CARELESS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }

    /// Runs alone, in a job that allows the program little memory. Without one it stops at 2 GB, and the computer must have more than that to spare.
    #[test]
    #[ignore]
    fn when_memory_runs_out() {
        use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
        let mut now = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
        unsafe { GlobalMemoryStatusEx(&mut now) }.unwrap();
        assert!(now.ullAvailPageFile > 6 << 30, "only {} MB to spare", now.ullAvailPageFile >> 20);
        _ = unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED) };
        let g = Gfx::new().unwrap();
        let paint = |g: &Gfx, side: i32| g.canvas(side, side, 1.0, |g| g.fill(rect(0.0, 0.0, 50.0, 50.0), 4.0, white(1.0)), |_, pixels| Ok(pixels[4 * (25 * side as usize + 25)]));
        // Takes all there is but so many MB, down to the crumbs.
        let take = |left: usize| {
            let mut held: Vec<Vec<u8>> = Vec::with_capacity(200_000);
            for size in [1 << 20, 1 << 16, 1 << 12, 1 << 8] {
                while held.len() < held.capacity() {
                    let mut piece = vec![];
                    if piece.try_reserve_exact(size).is_err() {
                        break;
                    }
                    held.push(std::hint::black_box(piece));
                    assert!(size < 1 << 20 || held.len() < 2000, "no job holds it back");
                }
            }
            drop(held.drain(..left));
            held
        };
        assert_eq!(paint(&g, 100).unwrap(), 255);
        for left in 2..24 {
            let held = take(left);
            assert_eq!(paint(&g, 1500).unwrap_err().code(), E_OUTOFMEMORY, "{left}");
            assert!(!g.lost() && paint(&g, 100).is_ok(), "what has its canvas is drawn all the same, {left}");
            drop(held);
        }
        assert_eq!(paint(&g, 1500).unwrap(), 255, "and the rest as soon as there is memory");
        // Without asking for the memory first the drawing goes for good with some of these amounts left, and `lost` tells.
        let lost: Vec<(usize, Gfx)> = (1..24).filter_map(|left| {
            let g = Gfx::new().unwrap();
            paint(&g, 100).unwrap();
            CARELESS.set(true);
            let held = take(left);
            _ = (paint(&g, 1300), paint(&g, 100));
            drop(held);
            CARELESS.set(false);
            g.lost().then_some((left, g))
        }).collect();
        println!("lost with so many MB left: {:?}", lost.iter().map(|l| l.0).collect::<Vec<_>>());
        assert!(!lost.is_empty() && lost.iter().all(|(_, g)| paint(g, 100).is_err() && paint(g, 200).is_err()));
        assert!(Gfx::new().is_ok_and(|new| !new.lost() && paint(&new, 100).is_ok()), "a new one draws");
    }

    #[test]
    fn small_canvases_live_on_and_large_ones_rest() {
        use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
        _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let g = Gfx::new().unwrap();
        let paint = |width, height| g.canvas(width, height, 1.0, |_| {}, |_, _| Ok(())).unwrap();
        let sizes = || g.canvases.borrow().iter().map(|c| c.size).collect::<Vec<_>>();
        for _ in 0..3 {
            [32, 40, 48, 56, 64].into_iter().for_each(|side| paint(side, side));
            g.rest();
        }
        assert_eq!(g.made.get(), 5, "each is made once");
        paint(600, 600);
        g.rest();
        paint(600, 600);
        assert_eq!(g.made.get(), 6, "a large one that is painted every second lives on too");
        g.give_back(Duration::ZERO);
        paint(600, 600);
        assert_eq!(g.made.get(), 7, "and is given back when it is not");
        g.give_back(Duration::ZERO);
        assert!(g.bitmap_of(4, 4, &[0; 63]).is_err());
        (100..110).for_each(|side| paint(side, side));
        assert_eq!(sizes(), (102..110).map(|side| (side, side)).collect::<Vec<_>>(), "the eight latest");
        (500..505).for_each(|width| paint(width, 500));
        assert_eq!(sizes().len(), 4, "4 MB in all");
        (600..605).for_each(|width| paint(width, 600));
        assert_eq!(sizes().iter().filter(|s| s.1 == 600).map(|s| s.0).collect::<Vec<_>>(), [602, 603, 604]);
        assert_eq!(sizes().len(), 7, "the small ones stay");
    }

    #[test]
    fn blur_keeps_flat_areas_and_softens_edges() {
        let mut flat = Picture { width: 20, height: 10, pixels: vec![90; 800] };
        blur(&mut flat, 3);
        assert!(flat.pixels.iter().all(|&p| p == 90));
        let mut edge = Picture { width: 20, height: 10, pixels: (0..800).map(|i| if i / 4 % 20 < 10 { 0 } else { 200 }).collect() };
        blur(&mut edge, 3);
        assert!((60..140).contains(&edge.pixels[10 * 4]) && edge.pixels[0] < 10);
    }

    #[test]
    fn a_ball_is_round_and_shows_its_picture() {
        let ball = orb(&Picture { width: 40, height: 20, pixels: [0, 0, 200, 255].repeat(800) }, 60);
        let at = |x: usize, y: usize| &ball.pixels[(y * 60 + x) * 4..][..4];
        assert!(at(0, 0) == [0; 4] && at(30, 30)[3] == 255 && at(30, 30)[2] > 180 && at(30, 30)[0] < 40);
        assert!(ball.pixels.chunks(4).all(|p| p[..3].iter().all(|c| *c <= p[3])), "no colour is stronger than it is covered");
    }

    #[test]
    fn glass_turns_light_once_and_stays_so() {
        use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
        _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let mut g = Gfx::new().unwrap();
        g.surface.set(Some(3));
        let grey = |light: u8| Picture { width: 28, height: 20, pixels: vec![light; 28 * 20 * 4] };
        assert_eq!(g.day(), 0.0);
        g.look_at_day(3, &grey(200));
        assert_eq!(g.day(), 1.0, "what opens over something bright is light at once");
        g.look_at_day(3, &grey(128));
        assert!(g.turn(0.05).is_empty() && g.day() == 1.0, "not for so little");
        g.look_at_day(3, &grey(90));
        assert_eq!(g.turn(0.05), [3]);
        assert!(g.day() > 0.0 && g.day() < 1.0);
        for _ in 0..5 {
            g.turn(0.05);
        }
        g.look_at_day(3, &grey(128));
        assert!(g.turn(0.05).is_empty() && g.day() == 0.0);
    }

    #[test]
    fn glass_that_bends_gets_details() {
        let made = |width: u32| Backdrop::new(Picture { width, height: width * 9 / 16, pixels: vec![90; (width * (width * 9 / 16) * 4) as usize] });
        let (plain, bent) = (made(SOFT), made(3 * SOFT));
        assert!(plain.sharp.is_none() && (bent.soft.width, bent.soft.height) == (plain.soft.width, plain.soft.height));
        assert!(bent.sharp.is_some_and(|p| p.width == 960) && bent.soft.pixels.iter().all(|&p| p == 90));
    }
}
