//! Ljudkullar: soft hills along the lower edge of the screen that move with what the computer is playing.
//! A thread of its own listens, works out the hills and paints them into the widget's window, so that the other windows never wait for it.

use std::arch::x86_64::*;
use std::ffi::c_void;
use std::f32::consts::TAU;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{HWND, POINT, RECT, SIZE};
use windows::Win32::Graphics::Dwm::DwmFlush;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree};
use windows::Win32::UI::WindowsAndMessaging::{ULW_ALPHA, UPDATELAYEREDWINDOWINFO, UpdateLayeredWindowIndirect};
use windows::core::{GUID, Result};

use crate::logic::Rgb;
use crate::sys::top_down_bitmap;

/// Units from the lower edge to the top of the window. The hills reach `TOP` of them at most.
pub const HIGH: f32 = 180.0;
const TOP: f32 = 170.0;
const BANDS: usize = 24;
/// The range of the bands.
const LOWEST: f32 = 40.0;
const HIGHEST: f32 = 12_000.0;
/// Samples looked at each time, and with zeros after them so that low notes are placed well.
const SIZE_OF: usize = 1024;
const PADDED: usize = 4096;
/// Back, middle, front.
const LAYERS: usize = 3;
/// Below this nothing is said to play.
const SILENCE: f32 = 0.001;
const FRAME: Duration = Duration::from_millis(33);

/// The session the hills listen in. They make no sound, so they are no program to turn up or down.
pub const LISTENS: GUID = GUID::from_u128(0xd3de6e89_791d_43e1_bb23_145f7e5c57d4);

type Bands = [f32; BANDS];
/// Where the window is and how large, in pixels, and how many pixels a unit is.
pub type Place = ((i32, i32), (i32, i32), f32);

// ---------- listening to the numbers ----------

/// In place, for a length that is a power of two.
fn fft(re: &mut [f32], im: &mut [f32]) {
    let n = re.len();
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j |= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        let (step_im, step_re) = (-TAU / len as f32).sin_cos();
        for start in (0..n).step_by(len) {
            let (mut turn_re, mut turn_im) = (1.0, 0.0);
            for a in start..start + len / 2 {
                let b = a + len / 2;
                let (x, y) = (re[b] * turn_re - im[b] * turn_im, re[b] * turn_im + im[b] * turn_re);
                (re[b], im[b]) = (re[a] - x, im[a] - y);
                (re[a], im[a]) = (re[a] + x, im[a] + y);
                (turn_re, turn_im) = (turn_re * step_re - turn_im * step_im, turn_re * step_im + turn_im * step_re);
            }
        }
        len *= 2;
    }
}

fn band_edge(i: usize) -> f32 {
    LOWEST * (HIGHEST / LOWEST).powf(i as f32 / BANDS as f32)
}

/// How loud each band is, in decibels where a full sine is 0. High notes are lifted a little, because music has less of them.
fn bands(samples: &[f32; SIZE_OF], rate: f32) -> Bands {
    let (mut re, mut im) = (vec![0.0; PADDED], vec![0.0; PADDED]);
    for (i, sample) in samples.iter().enumerate() {
        re[i] = sample * (0.5 - 0.5 * (TAU * i as f32 / SIZE_OF as f32).cos());
    }
    fft(&mut re, &mut im);
    let wide = rate / PADDED as f32;
    std::array::from_fn(|i| {
        let (low, high) = (band_edge(i), band_edge(i + 1));
        let first = (low / wide).ceil() as usize;
        let last = ((high / wide) as usize).max(first).min(PADDED / 2);
        let power = (first.min(last)..=last).map(|b| re[b] * re[b] + im[b] * im[b]).fold(0.0, f32::max);
        let tilt = 3.0 * ((low * high).sqrt().max(100.0) / 1000.0).log2();
        10.0 * (power / (SIZE_OF as f32 / 4.0).powi(2) + 1e-12).log10() + tilt
    })
}

// ---------- the hills ----------

/// Highest and lowest that the loudest sound can be taken for, and how far below it a hill begins.
const QUIETEST_TOP: f32 = -32.0;
const RANGE: f32 = 34.0;
const FLOOR: f32 = -62.0;

/// Spreads a band to those beside it: `fall` is how much is left one band away, and `blur` evens it out.
fn broaden(mut v: Bands, fall: f32, blur: usize) -> Bands {
    for i in 1..BANDS {
        v[i] = v[i].max(v[i - 1] * fall);
    }
    for i in (0..BANDS - 1).rev() {
        v[i] = v[i].max(v[i + 1] * fall);
    }
    for _ in 0..blur {
        let from = v;
        v = std::array::from_fn(|i| 0.25 * from[i.saturating_sub(1)] + 0.5 * from[i] + 0.25 * from[(i + 1).min(BANDS - 1)]);
    }
    v
}

/// Height, how broad, and how long it takes up and down, in seconds. Back, middle, front.
const SHAPE: [(f32, f32, usize, f32, f32); LAYERS] = [(1.0, 0.74, 3, 0.10, 0.34), (0.80, 0.62, 2, 0.065, 0.27), (0.62, 0.45, 1, 0.035, 0.21)];

/// The automatic level and the weight of the hills. All are from 0 to 1.
struct Hill {
    top: f32,
    now: [Bands; LAYERS],
}

impl Hill {
    fn new() -> Self {
        Self { top: QUIETEST_TOP, now: [[0.0; BANDS]; LAYERS] }
    }

    /// `heard` is None in silence.
    fn step(&mut self, heard: Option<Bands>, dt: f32) {
        let wanted: Bands = heard.map_or([0.0; BANDS], |db| {
            let peak = db.iter().fold(f32::MIN, |a, &b| a.max(b));
            self.top = peak.max(self.top - 4.0 * dt).max(QUIETEST_TOP);
            let bottom = (self.top - RANGE).max(FLOOR);
            db.map(|d| ((d - bottom) / (self.top - bottom)).clamp(0.0, 1.0).powf(1.8))
        });
        for (now, (height, fall, blur, up, down)) in self.now.iter_mut().zip(SHAPE) {
            for (now, wanted) in now.iter_mut().zip(broaden(wanted, fall, blur)) {
                let wanted = wanted * height;
                let time = if wanted > *now { up } else { down };
                *now += (wanted - *now) * (1.0 - (-dt / time).exp());
                // The last bit goes at an even pace, so that it does come to nothing.
                *now = (*now - 0.08 * dt).max(0.0);
            }
        }
    }

    fn flat(&self) -> bool {
        self.now.iter().flatten().all(|&v| v == 0.0)
    }

    /// The height of each layer in pixels at every other column of the screen, and one past the last: low notes in the middle
    /// and high ones towards both sides.
    fn columns(&self, wide: usize, scale: f32, into: &mut [Vec<f32>; LAYERS]) {
        // The layers behind reach a little further out, so that their tops do not hide behind those in front.
        for ((into, now), reach) in into.iter_mut().zip(&self.now).zip([0.84, 0.93, 1.0]) {
            into.clear();
            into.extend((0..=wide / 2).map(|x| {
                let out = ((2.0 * x as f32 + 0.5) / wide as f32 * 2.0 - 1.0).abs();
                curve(now, out * reach * (BANDS - 1) as f32) * TOP * scale
            }));
        }
    }
}

/// A smooth line through the bands (Catmull-Rom), the same to both sides of the first one, and never below zero.
fn curve(v: &Bands, at: f32) -> f32 {
    let i = (at as usize).min(BANDS - 2);
    let t = (at - i as f32).clamp(0.0, 1.0);
    let get = |i: isize| v[i.unsigned_abs().min(BANDS - 1)];
    let [a, b, c, d] = [-1, 0, 1, 2].map(|k| get(i as isize + k));
    (b + 0.5 * t * (c - a + t * (2.0 * a - 5.0 * b + 4.0 * c - d + t * (3.0 * (b - c) + d - a)))).max(0.0)
}

// ---------- painting ----------

/// How solid a layer is at its bottom and at its top, and how much white is in it. Back, middle, front.
const LOOK: [(f32, f32, f32); LAYERS] = [(0.10, 0.46, 0.0), (0.13, 0.56, 0.08), (0.18, 0.68, 0.18)];

/// Fills `pixels`, `wide` a row, premultiplied BGRA, with the hills, whose heights `Hill::columns` gives. Only rows that have
/// something, now or last time (`before`), are touched. Gives back the first row that has something now.
/// Every other column is worked out, and those between are the mean of their neighbours, which does not show on curves this soft.
/// Four columns at a time (SSE2, which every 64-bit computer has), as the program is built for size and nothing is made fast by itself.
fn paint(pixels: &mut [u32], wide: usize, hills: &[Vec<f32>; LAYERS], light: Rgb, before: usize) -> usize {
    let high = pixels.len() / wide;
    let tallest = hills.iter().flatten().fold(0.0f32, |a, &b| a.max(b));
    let first = high - (tallest.ceil() as usize).min(high);
    pixels[before.min(first) * wide..first * wide].fill(0);
    // For each column of each layer: the height, one over it, and how much the hill is there at all, so that a low one is faint.
    let columns: [Vec<[[f32; 4]; 3]>; LAYERS] = std::array::from_fn(|l| {
        hills[l].chunks(4).map(|four| {
            let h: [f32; 4] = std::array::from_fn(|i| four.get(i).copied().unwrap_or(0.0));
            [h, h.map(|h| 1.0 / h.max(1.0)), h.map(|h| (h / 22.0).min(1.0))]
        }).collect()
    });
    let light = [light[2] * 255.0, light[1] * 255.0, light[0] * 255.0]; // blue first, as the pixels have it
    let mut half = vec![0u32; columns[0].len() * 4 + 1];
    for row in first..high {
        let y = (high - 1 - row) as f32;
        for (i, four) in half.chunks_exact_mut(4).enumerate() {
            four.copy_from_slice(&blend([&columns[0][i], &columns[1][i], &columns[2][i]], y, light));
        }
        spread(&half, &mut pixels[row * wide..][..wide]);
    }
    first
}

/// The pixels of a whole row from every other one.
fn spread(half: &[u32], line: &mut [u32]) {
    let eights = line.len() / 8;
    for (i, eight) in line.chunks_exact_mut(8).enumerate() {
        let from = &half[4 * i..][..5];
        // SAFETY: SSE2 is part of x86-64, and the four values from the first and from the second are in `from`, and eight in `eight`.
        unsafe {
            let (here, next) = (_mm_loadu_si128(from.as_ptr().cast()), _mm_loadu_si128(from[1..].as_ptr().cast()));
            let between = _mm_avg_epu8(here, next);
            _mm_storeu_si128(eight.as_mut_ptr().cast(), _mm_unpacklo_epi32(here, between));
            _mm_storeu_si128(eight[4..].as_mut_ptr().cast(), _mm_unpackhi_epi32(here, between));
        }
    }
    for (x, pixel) in line.iter_mut().enumerate().skip(8 * eights) {
        let [a, b] = [half[x / 2], half[x.div_ceil(2)]].map(u32::to_le_bytes);
        *pixel = u32::from_le_bytes(std::array::from_fn(|c| (a[c] as u16 + b[c] as u16).div_ceil(2) as u8));
    }
}

/// Four pixels of the row `y` pixels above the edge, the layers laid over each other from the back.
#[inline(always)]
fn blend(columns: [&[[f32; 4]; 3]; LAYERS], y: f32, light: [f32; 3]) -> [u32; 4] {
    let mut made = [0; 4];
    // SAFETY: SSE2 is part of x86-64, and the loads and the store are of four values that are there, aligned or not.
    unsafe {
        let all = |v: f32| _mm_set1_ps(v);
        let (zero, one) = (all(0.0), all(1.0));
        let (mut b, mut g, mut r, mut a) = (zero, zero, zero, zero);
        for ([h, per, there], (bottom, top, white)) in columns.into_iter().zip(LOOK) {
            // The part of the pixel that lies under the edge of the hill makes it smooth.
            let part = _mm_min_ps(_mm_max_ps(_mm_sub_ps(_mm_loadu_ps(h.as_ptr()), all(y)), zero), one);
            if _mm_movemask_ps(_mm_cmpgt_ps(part, zero)) == 0 {
                continue;
            }
            // From 0 at the bottom to 1 at the top of the hill.
            let t = _mm_min_ps(_mm_mul_ps(all(y + 0.5), _mm_loadu_ps(per.as_ptr())), one);
            let solid = _mm_add_ps(all(bottom), _mm_mul_ps(all(top - bottom), _mm_mul_ps(t, t)));
            let alpha = _mm_mul_ps(solid, _mm_mul_ps(part, _mm_loadu_ps(there.as_ptr())));
            // The very crest is a little lighter, which keeps the hills apart.
            let white = _mm_add_ps(all(white), _mm_mul_ps(_mm_max_ps(_mm_sub_ps(t, all(0.86)), zero), all(0.35 / 0.14)));
            let keep = _mm_sub_ps(one, alpha);
            let over = |colour: f32, under: __m128| _mm_add_ps(_mm_mul_ps(_mm_add_ps(all(colour), _mm_mul_ps(all(255.0 - colour), white)), alpha), _mm_mul_ps(under, keep));
            (b, g, r) = (over(light[0], b), over(light[1], g), over(light[2], r));
            a = _mm_add_ps(_mm_mul_ps(all(255.0), alpha), _mm_mul_ps(a, keep));
        }
        let low = _mm_or_si128(_mm_cvtps_epi32(b), _mm_slli_epi32(_mm_cvtps_epi32(g), 8));
        let high = _mm_or_si128(_mm_slli_epi32(_mm_cvtps_epi32(r), 16), _mm_slli_epi32(_mm_cvtps_epi32(a), 24));
        _mm_storeu_si128(made.as_mut_ptr().cast(), _mm_or_si128(low, high));
    }
    made
}

/// The pixels that go to the window, and the DC that holds them.
struct Canvas {
    dc: HDC,
    bitmap: HBITMAP,
    old: HGDIOBJ,
    bits: *mut u32,
    wide: usize,
    high: usize,
}

impl Canvas {
    fn new((wide, high): (i32, i32)) -> Result<Self> {
        unsafe {
            let dc = CreateCompatibleDC(None);
            let mut bits: *mut c_void = std::ptr::null_mut();
            let bitmap = match CreateDIBSection(Some(dc), &top_down_bitmap(wide, high), DIB_RGB_COLORS, &mut bits, None, 0) {
                Ok(bitmap) => bitmap,
                Err(error) => {
                    _ = DeleteDC(dc);
                    return Err(error);
                }
            };
            Ok(Self { dc, bitmap, old: SelectObject(dc, bitmap.into()), bits: bits.cast(), wide: wide as usize, high: high as usize })
        }
    }

    fn pixels(&mut self) -> &mut [u32] {
        // SAFETY: the DIB section has this many pixels and lives as long as `self`.
        unsafe { std::slice::from_raw_parts_mut(self.bits, self.wide * self.high) }
    }

    /// Puts the rows from `from` on the screen, or all of it when `from` is 0.
    fn show(&self, window: HWND, at: (i32, i32), from: usize) {
        let (at, size, zero) = (POINT { x: at.0, y: at.1 }, SIZE { cx: self.wide as i32, cy: self.high as i32 }, POINT::default());
        let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
        let dirty = RECT { left: 0, top: from as i32, right: size.cx, bottom: size.cy };
        let info = UPDATELAYEREDWINDOWINFO {
            cbSize: size_of::<UPDATELAYEREDWINDOWINFO>() as u32,
            pptDst: &at,
            psize: &size,
            hdcSrc: self.dc,
            pptSrc: &zero,
            pblend: &blend,
            dwFlags: ULW_ALPHA,
            prcDirty: if from == 0 { std::ptr::null() } else { &dirty },
            ..Default::default()
        };
        // SAFETY: everything that `info` points to outlives the call.
        _ = unsafe { UpdateLayeredWindowIndirect(window, &info) };
    }
}

impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            _ = DeleteObject(self.bitmap.into());
            _ = DeleteDC(self.dc);
        }
    }
}

// ---------- the sound ----------

/// What goes to the default output, read back from it (loopback). Never a microphone.
struct Source {
    client: IAudioClient,
    capture: IAudioCaptureClient,
    id: String,
    rate: f32,
    channels: usize,
}

fn output() -> Result<(IMMDevice, String)> {
    unsafe {
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let device = devices.GetDefaultAudioEndpoint(eRender, eMultimedia)?;
        let letters = device.GetId()?;
        let id = letters.to_string().unwrap_or_default();
        CoTaskMemFree(Some(letters.0 as _));
        Ok((device, id))
    }
}

impl Source {
    fn open() -> Result<Self> {
        unsafe {
            let (device, id) = output()?;
            let client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;
            let format = client.GetMixFormat()?;
            let (rate, channels, bits) = ((*format).nSamplesPerSec, (*format).nChannels as usize, (*format).wBitsPerSample);
            let started = client.Initialize(AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK | AUDCLNT_SESSIONFLAGS_DISPLAY_HIDE, 2_000_000, 0, format, Some(&LISTENS));
            CoTaskMemFree(Some(format as _));
            started?;
            _ = client.GetService::<IAudioSessionControl>().and_then(|session| session.SetGroupingParam(&LISTENS, std::ptr::null()));
            // Windows mixes in 32-bit floats, and nothing else is understood here.
            if bits != 32 || channels == 0 {
                return Err(windows::Win32::Foundation::E_NOTIMPL.into());
            }
            let capture: IAudioCaptureClient = client.GetService()?;
            client.Start()?;
            Ok(Self { client, capture, id, rate: rate as f32, channels })
        }
    }

    /// Moves what has come since last time into `ring`, mixed to one channel. False if nothing came.
    fn read(&self, ring: &mut [f32; SIZE_OF]) -> Result<bool> {
        let mut came = false;
        unsafe {
            while self.capture.GetNextPacketSize()? > 0 {
                let (mut data, mut frames, mut flags) = (std::ptr::null_mut(), 0, 0);
                self.capture.GetBuffer(&mut data, &mut frames, &mut flags, None, None)?;
                let silent = flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0;
                // SAFETY: the buffer holds `frames` frames of `channels` floats until it is released.
                let samples = (!silent).then(|| std::slice::from_raw_parts(data as *const f32, frames as usize * self.channels));
                let keep = (frames as usize).min(SIZE_OF);
                ring.copy_within(keep.., 0);
                for (i, into) in ring[SIZE_OF - keep..].iter_mut().enumerate() {
                    let frame = frames as usize - keep + i;
                    *into = samples.map_or(0.0, |s| s[frame * self.channels..][..self.channels].iter().sum::<f32>() / self.channels as f32);
                }
                self.capture.ReleaseBuffer(frames)?;
                came = true;
            }
        }
        Ok(came)
    }
}

impl Drop for Source {
    fn drop(&mut self) {
        _ = unsafe { self.client.Stop() };
    }
}

// ---------- the thread ----------

struct Shared {
    stop: AtomicBool,
    light: AtomicU32,
}

fn packed(light: Rgb) -> u32 {
    let [r, g, b] = light.map(|c| (c.clamp(0.0, 1.0) * 255.0) as u32);
    r << 16 | g << 8 | b
}

/// The thread while it listens. It is kept until it has ended, so that there are never two that paint.
pub struct Hills {
    pub place: Place,
    shared: Arc<Shared>,
    thread: std::thread::JoinHandle<()>,
}

impl Hills {
    pub fn start(window: HWND, place: Place, light: Rgb) -> Self {
        let shared = Arc::new(Shared { stop: AtomicBool::new(false), light: AtomicU32::new(packed(light)) });
        let (own, window) = (shared.clone(), window.0 as isize);
        let thread = std::thread::spawn(move || run(HWND(window as _), place, &own));
        Self { place, shared, thread }
    }

    pub fn ended(&self) -> bool {
        self.thread.is_finished()
    }

    /// Tells it to clear the window and end. Not waited for: painting into the window may need the thread that asks.
    pub fn stop(&self) {
        self.shared.stop.store(true, Relaxed);
    }

    pub fn set_light(&self, light: Rgb) {
        self.shared.light.store(packed(light), Relaxed);
    }
}


fn run(window: HWND, (at, size, scale): Place, shared: &Shared) {
    _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let Ok(mut canvas) = Canvas::new(size) else { return };
    let (mut source, mut ring, mut hill) = (Source::open().ok(), [0.0; SIZE_OF], Hill::new());
    let mut columns: [Vec<f32>; LAYERS] = Default::default();
    let (mut heard, mut looked, mut came, mut last) = (Instant::now(), Instant::now(), Instant::now(), Instant::now());
    // All of the window is sent the first time, as it may still show what an earlier thread left.
    let mut before = 0;
    let mut first_time = true;
    while !shared.stop.load(Relaxed) {
        // Another output gives no error on the old one, so it is asked for now and then.
        if looked.elapsed() > Duration::from_secs(1) {
            looked = Instant::now();
            if source.as_ref().is_some_and(|s| output().map_or(true, |o| o.1 != s.id)) {
                source = None;
            }
            // A program can hold the output for itself, so it is not tried at every picture.
            if source.is_none() {
                source = Source::open().ok();
            }
        }
        match source.as_ref().map(|s| s.read(&mut ring)) {
            Some(Ok(true)) => came = Instant::now(),
            // Nothing comes at all while nothing plays.
            Some(Ok(false)) if came.elapsed() > Duration::from_millis(100) => ring = [0.0; SIZE_OF],
            Some(Err(_)) => source = None,
            _ => {}
        }
        let loud = source.is_some() && ring.iter().any(|s| s.abs() >= SILENCE);
        if loud {
            heard = Instant::now();
        }
        let dt = last.elapsed().as_secs_f32().min(0.1);
        last = Instant::now();
        hill.step(source.as_ref().filter(|_| loud).map(|s| bands(&ring, s.rate)), dt);
        if hill.flat() && heard.elapsed() > Duration::from_secs(2) {
            break;
        }
        // A sound too faint for a hill is only listened to, now and then.
        if hill.flat() && !first_time && before == canvas.high {
            std::thread::sleep(Duration::from_millis(100));
            continue;
        }
        let light = shared.light.load(Relaxed);
        let light = [16, 8, 0].map(|at| (light >> at & 255) as f32 / 255.0);
        hill.columns(canvas.wide, scale, &mut columns);
        let was = if first_time { 0 } else { before };
        let wide = canvas.wide;
        before = paint(canvas.pixels(), wide, &columns, light, was);
        canvas.show(window, at, if first_time { 0 } else { was.min(before).min(canvas.high - 1) });
        first_time = false;
        // Half as often as the screen at 60, and in step with it.
        std::thread::sleep(FRAME.saturating_sub(last.elapsed() + Duration::from_millis(6)));
        _ = unsafe { DwmFlush() };
    }
    drop(source);
    canvas.pixels().fill(0);
    canvas.show(window, at, 0);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::PI;

    fn tone(hertz: f32) -> Bands {
        bands(&std::array::from_fn(|i| 0.5 * (TAU * hertz * i as f32 / 48_000.0).sin()), 48_000.0)
    }

    fn loudest(v: &Bands) -> usize {
        (0..BANDS).max_by(|&a, &b| v[a].total_cmp(&v[b])).unwrap()
    }

    #[test]
    fn a_tone_lands_in_its_band() {
        for hertz in [60.0, 440.0, 8000.0] {
            let found = tone(hertz);
            let right = (0..BANDS).find(|&i| hertz < band_edge(i + 1)).unwrap();
            // A bin is wider than the lowest bands.
            assert!(loudest(&found).abs_diff(right) <= (hertz < 100.0) as usize, "{hertz} Hz: band {} and not {right}: {found:?}", loudest(&found));
            assert!(found[(right + BANDS / 2) % BANDS] < found[right] - 25.0, "{hertz} Hz is not everywhere: {found:?}");
        }
    }

    #[test]
    fn silence_is_flat_and_noise_is_not_blown_up() {
        let mut hill = Hill::new();
        (0..30).for_each(|_| hill.step(Some(tone(440.0)), 0.033));
        assert!(!hill.flat());
        // In about a second.
        (0..36).for_each(|_| hill.step(None, 0.033));
        assert!(hill.flat(), "{:?}", hill.now);
        (0..30).for_each(|_| hill.step(Some(bands(&[0.0; SIZE_OF], 48_000.0)), 0.033));
        let hiss = std::array::from_fn(|i| if i * 7919 % 17 > 8 { 0.0004 } else { -0.0004 });
        (0..30).for_each(|_| hill.step(Some(bands(&hiss, 48_000.0)), 0.033));
        assert!(hill.flat(), "{:?}", hill.now);
    }

    #[test]
    fn the_curve_goes_through_its_bands_and_stays_above_zero() {
        let v: Bands = std::array::from_fn(|i| if i % 5 == 0 { 1.0 } else { 0.0 });
        for i in 0..BANDS {
            assert!((curve(&v, i as f32) - v[i]).abs() < 1e-5, "{i}");
        }
        assert!((0..2300).all(|i| curve(&v, i as f32 / 100.0) >= 0.0));
    }

    #[test]
    fn colour_at_the_bottom_and_nothing_above_the_hill() {
        let hills: [Vec<f32>; LAYERS] = std::array::from_fn(|_| vec![40.5; 4]);
        let mut pixels = vec![0xFFFF_FFFF; 7 * 60];
        assert_eq!(paint(&mut pixels, 7, &hills, [1.0, 0.0, 0.0], 0), 60 - 41);
        let at = |y: usize| pixels[(59 - y) * 7 + 6].to_le_bytes();
        let [b, g, r, a] = at(0);
        assert!(a > 50 && r > 50 && g < r / 2 && b < r / 2, "{:?}", at(0));
        assert!(at(39)[3] > at(0)[3], "strongest at the top");
        assert!(at(40)[3] > 0 && at(40)[3] < at(39)[3], "a part of a pixel");
        assert!(pixels[..(59 - 40) * 7].iter().all(|&p| p == 0));
        let mut wider = vec![0; 21 * 60];
        paint(&mut wider, 21, &std::array::from_fn(|_| vec![40.5; 11]), [1.0, 0.0, 0.0], 0);
        assert!(wider.chunks(21).zip(pixels.chunks(7)).all(|(wide, narrow)| wide.iter().all(|&p| p == narrow[0])));
        // Gone again, also the rows of last time.
        let flat: [Vec<f32>; LAYERS] = std::array::from_fn(|_| vec![0.0; 4]);
        paint(&mut pixels, 7, &flat, [1.0, 0.0, 0.0], 19);
        assert!(pixels.iter().all(|&p| p == 0));
    }

    /// Made-up music: a heavy kick twice a second, a bass line, chords and hats.
    fn music(sample: usize) -> f32 {
        let t = sample as f32 / 48_000.0;
        let beat = (t * 2.0).fract();
        let kick = (TAU * 55.0 * t).sin() * (-beat * 7.0).exp() * 0.8;
        let bass = (TAU * 98.0 * t).sin() * 0.18;
        let chords: f32 = [262.0, 392.0, 659.0, 1047.0, 1568.0].iter().enumerate().map(|(i, f)| (TAU * f * t).sin() * (0.09 - 0.012 * i as f32) * (1.0 + (PI * t * (i + 1) as f32).sin())).sum();
        let noise = ((sample.wrapping_mul(2_654_435_761) >> 12) % 2000) as f32 / 1000.0 - 1.0;
        kick + bass + chords + noise * 0.09 * (-((t * 4.0).fract()) * 5.0).exp() + noise * 0.012
    }

    fn hills_after(frames: usize, wide: usize, scale: f32) -> [Vec<f32>; LAYERS] {
        let (mut hill, mut columns) = (Hill::new(), Default::default());
        for frame in 0..frames {
            let end = 48_000 + frame * 1600;
            hill.step(Some(bands(&std::array::from_fn(|i| music(end - SIZE_OF + i)), 48_000.0)), 1.0 / 30.0);
        }
        hill.columns(wide, scale, &mut columns);
        columns
    }

    #[test]
    fn a_picture_of_the_hills() {
        let (wide, high) = (1280, HIGH as usize);
        // Just after a kick.
        let hills = hills_after(62, wide, 1.0);
        let mut pixels = vec![0; wide * high];
        paint(&mut pixels, wide, &hills, [0.45, 0.68, 1.0], 0);
        let dark: Vec<u8> = pixels.iter().enumerate().flat_map(|(i, &p)| {
            let down = (i / wide) as f32 / high as f32;
            let ground = 0xFF00_0000 | (14.0 + 8.0 * down) as u32 * 0x01_0101 + 0x06;
            let through = 255 - (p >> 24);
            let [p, ground] = [p, ground].map(u32::to_le_bytes);
            std::array::from_fn::<u8, 4, _>(|c| (p[c] as u32 + ground[c] as u32 * through / 255).min(255) as u8)
        }).collect();
        _ = unsafe { CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED) };
        crate::draw::save_png(&crate::draw::Gfx::new().unwrap().images, "glimt-kullar.png", wide as u32, high as u32, &dark).unwrap();
    }

    #[test]
    #[ignore = "to measure with"]
    fn what_the_hills_cost() {
        let (wide, high) = (2560, HIGH as usize);
        let mut hill = Hill::new();
        let samples: Vec<f32> = (0..48_000 * 12).map(music).collect();
        let (mut columns, mut pixels, mut before) = (Default::default(), vec![0; wide * high], 0);
        let began = Instant::now();
        for frame in 0..300 {
            hill.step(Some(bands(samples[frame * 1600..][..SIZE_OF].try_into().unwrap(), 48_000.0)), 1.0 / 30.0);
            hill.columns(wide, 1.0, &mut columns);
            before = paint(&mut pixels, wide, &columns, [0.45, 0.68, 1.0], before);
            std::hint::black_box(&pixels);
        }
        println!("{:.2} ms a picture at {wide} x {high}, the tallest {} rows", began.elapsed().as_secs_f32() * 1000.0 / 300.0, high - before);
    }

    #[test]
    #[ignore = "listens to the real output for two seconds"]
    fn what_is_playing() {
        _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let source = Source::open().unwrap();
        let (mut ring, began, mut best) = ([0.0; SIZE_OF], Instant::now(), (f32::MIN, 0));
        while began.elapsed() < Duration::from_secs(2) {
            std::thread::sleep(FRAME);
            if source.read(&mut ring).unwrap() {
                let found = bands(&ring, source.rate);
                let i = loudest(&found);
                best = if found[i] > best.0 { (found[i], i) } else { best };
            }
        }
        println!("loudest: band {} ({:.0} Hz), {:.0} dB", best.1, band_edge(best.1), best.0);
        let own = std::env::current_exe().unwrap().to_string_lossy().to_lowercase();
        assert!(!crate::shell::sounds().iter().any(|s| s.program.to_lowercase() == own), "who only listens is not among the programs with sound");
    }
}
