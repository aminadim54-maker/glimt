//! The user's own films as wallpapers, played over and over by Windows' own player on the graphics card.

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_HARDWARE;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::LibraryLoader::{LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW};
use windows::core::{BSTR, HSTRING, IUnknown, Interface, Result, implement, w};

use crate::draw::{Gfx, save_png};
use crate::{sound, wallpaper};

/// What Windows can play, some of them only if it has got the extensions for them. A film that cannot be played is turned away when it is added.
const KINDS: [&str; 7] = ["mp4", "m4v", "mov", "wmv", "mkv", "webm", "avi"];

pub fn is_film(file: &Path) -> bool {
    file.extension().is_some_and(|e| KINDS.contains(&e.to_string_lossy().to_lowercase().as_str()))
}

const READY: u32 = 1;
const BROKEN: u32 = 2;

#[implement(IMFMediaEngineNotify)]
struct Ear(Arc<AtomicU32>);

impl IMFMediaEngineNotify_Impl for Ear_Impl {
    fn EventNotify(&self, event: u32, _: usize, _: u32) -> Result<()> {
        match MF_MEDIA_ENGINE_EVENT(event as i32) {
            MF_MEDIA_ENGINE_EVENT_FIRSTFRAMEREADY => _ = self.0.fetch_or(READY, Relaxed),
            MF_MEDIA_ENGINE_EVENT_ERROR => _ = self.0.fetch_or(BROKEN, Relaxed),
            _ => {}
        }
        Ok(())
    }
}

pub struct Film {
    pub device: ID3D11Device,
    pub context: ID3D11DeviceContext,
    engine: IMFMediaEngine,
    heard: Arc<AtomicU32>,
    pub size: (u32, u32),
    playing: std::cell::Cell<bool>,
}

impl Drop for Film {
    fn drop(&mut self) {
        _ = unsafe { self.engine.Shutdown() };
    }
}

impl Film {
    /// Comes back when the first picture is there.
    pub fn open(file: &Path) -> Result<Film> {
        unsafe {
            _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            // Some editions of Windows lack it, see build.rs. Fetched by its name alone it would be looked for beside Glimt first.
            LoadLibraryExW(w!("mfplat.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32)?;
            MFStartup(MF_VERSION, MFSTARTUP_FULL)?;
            let (mut device, mut context) = (None, None);
            D3D11CreateDevice(None, D3D_DRIVER_TYPE_HARDWARE, HMODULE::default(), D3D11_CREATE_DEVICE_VIDEO_SUPPORT | D3D11_CREATE_DEVICE_BGRA_SUPPORT, None, D3D11_SDK_VERSION, Some(&mut device), None, Some(&mut context))?;
            let (device, context): (ID3D11Device, ID3D11DeviceContext) = (device.unwrap(), context.unwrap());
            _ = context.cast::<ID3D11Multithread>()?.SetMultithreadProtected(true); // the player has threads of its own
            let (mut token, mut manager, mut about) = (0, None, None);
            MFCreateDXGIDeviceManager(&mut token, &mut manager)?;
            let manager: IMFDXGIDeviceManager = manager.unwrap();
            manager.ResetDevice(&device, token)?;
            MFCreateAttributes(&mut about, 3)?;
            let about: IMFAttributes = about.unwrap();
            let heard = Arc::new(AtomicU32::new(0));
            let ear: IMFMediaEngineNotify = Ear(heard.clone()).into();
            about.SetUnknown(&MF_MEDIA_ENGINE_CALLBACK, &ear)?;
            about.SetUnknown(&MF_MEDIA_ENGINE_DXGI_MANAGER, &manager)?;
            about.SetUINT32(&MF_MEDIA_ENGINE_VIDEO_OUTPUT_FORMAT, DXGI_FORMAT_B8G8R8A8_UNORM.0 as u32)?;
            let maker: IMFMediaEngineClassFactory = CoCreateInstance(&CLSID_MFMediaEngineClassFactory, None, CLSCTX_INPROC_SERVER)?;
            let engine = maker.CreateInstance(0, &about)?;
            let mut film = Film { device, context, engine, heard, size: (0, 0), playing: true.into() };
            film.engine.SetMuted(true)?;
            film.engine.SetLoop(true)?;
            // Opened here and not by its name, which may hold a # or a % that means something else in an address.
            let bytes = MFCreateFile(MF_ACCESSMODE_READ, MF_OPENMODE_FAIL_IF_NOT_EXIST, MF_FILEFLAGS_NONE, &HSTRING::from(file.as_os_str()))?;
            film.engine.cast::<IMFMediaEngineEx>()?.SetSourceFromByteStream(&bytes, &BSTR::from(file.to_string_lossy().as_ref()))?;
            film.engine.Play()?;
            let began = Instant::now();
            while film.heard.load(Relaxed) == 0 && began.elapsed() < Duration::from_secs(10) {
                std::thread::sleep(Duration::from_millis(5));
            }
            let (mut wide, mut high) = (0, 0);
            film.engine.GetNativeVideoSize(Some(&mut wide), Some(&mut high))?;
            if film.heard.load(Relaxed) != READY || wide == 0 || high == 0 {
                return Err(E_FAIL.into()); // also a file with only sound
            }
            film.size = (wide, high);
            Ok(film)
        }
    }

    /// A film smaller than the screen is stretched by the screen, which costs nothing.
    pub fn sharpness(&self, screen: (u32, u32)) -> (u32, u32) {
        let part = cover(self.size, screen);
        let wide = (self.size.0 as f32 * (part.right - part.left)).round() as u32;
        let high = (self.size.1 as f32 * (part.bottom - part.top)).round() as u32;
        if wide < screen.0 { (wide.max(1), high.max(1)) } else { screen }
    }

    /// Nothing is read from the file while it stands still, and its sound is closed. A playing film with sound keeps the computer awake, however quiet it is.
    pub fn play(&self, on: bool) -> Result<()> {
        if self.playing.replace(on) != on {
            unsafe { if on { self.engine.Play()? } else { self.engine.Pause()? } }
        }
        Ok(())
    }

    /// As loud as the user wants the wallpaper, and only at the desktop.
    pub fn sound(&self) -> Result<()> {
        let loud = sound::loud();
        unsafe {
            if self.engine.GetMuted().as_bool() != loud.is_none() {
                self.engine.SetMuted(loud.is_none())?;
            }
            loud.map_or(Ok(()), |loud| self.engine.SetVolume(loud))
        }
    }

    /// False if the film has no new picture yet. `always` paints the one there is again.
    pub fn paint(&self, onto: &ID3D11Texture2D, size: (u32, u32), always: bool) -> Result<bool> {
        if self.heard.load(Relaxed) & BROKEN != 0 {
            return Err(E_FAIL.into());
        }
        unsafe {
            let mut time = 0;
            // Asked for by hand, because "no new picture" is not an error and would be lost.
            let new = (Interface::vtable(&self.engine).OnVideoStreamTick)(self.engine.as_raw(), &mut time) == S_OK;
            if new || always {
                let whole = RECT { left: 0, top: 0, right: size.0 as i32, bottom: size.1 as i32 };
                self.engine.TransferVideoFrame(&onto.cast::<IUnknown>()?, Some(&cover(self.size, size)), &whole, Some(&MFARGB { rgbAlpha: 255, ..Default::default() }))?;
            }
            Ok(new || always)
        }
    }
}

/// The middle of the film that has the shape of the screen.
fn cover(film: (u32, u32), screen: (u32, u32)) -> MFVideoNormalizedRect {
    let more = (film.0 as f32 * screen.1 as f32) / (film.1 as f32 * screen.0 as f32);
    let (wide, high) = if more > 1.0 { (1.0 / more, 1.0) } else { (1.0, more) };
    MFVideoNormalizedRect { left: (1.0 - wide) / 2.0, top: (1.0 - high) / 2.0, right: (1.0 + wide) / 2.0, bottom: (1.0 + high) / 2.0 }
}

/// Writes a picture from the film and ends. Fails if Windows cannot play it.
pub fn save_poster(file: &Path, picture: &str) -> Result<()> {
    std::thread::spawn(|| {
        std::thread::sleep(Duration::from_secs(25));
        std::process::exit(1); // a damaged film can hold up the player for ever
    });
    poster(file, picture)
}

/// One second in, because many films begin with black.
pub fn poster(file: &Path, picture: &str) -> Result<()> {
    let film = Film::open(file)?;
    let size = film.size;
    let canvas = wallpaper::canvas(&film.device, size)?;
    film.paint(&canvas, size, true)?;
    let began = Instant::now();
    while began.elapsed() < Duration::from_secs(1) {
        film.paint(&canvas, size, false)?;
        std::thread::sleep(Duration::from_millis(5));
    }
    let mut pixels = wallpaper::read_back(&film.device, &film.context, &canvas, size)?;
    pixels.chunks_mut(4).for_each(|p| p[3] = 255);
    save_png(&Gfx::new()?.images, picture, size.0, size.1, &pixels)
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// Writes a film with Windows' own encoder. `paint` gets the number of the picture and its pixels.
    pub fn write_film(file: &Path, (wide, high): (u32, u32), rate: u32, seconds: u32, paint: impl Fn(u32, &mut [u8])) -> Result<()> {
        unsafe {
            _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            MFStartup(MF_VERSION, MFSTARTUP_FULL)?;
            let writer = MFCreateSinkWriterFromURL(&HSTRING::from(file.as_os_str()), None, None)?;
            let pair = |a: u32, b: u32| (a as u64) << 32 | b as u64;
            let kind = |format| -> Result<IMFMediaType> {
                let kind = MFCreateMediaType()?;
                kind.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
                kind.SetGUID(&MF_MT_SUBTYPE, format)?;
                kind.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
                kind.SetUINT64(&MF_MT_FRAME_SIZE, pair(wide, high))?;
                kind.SetUINT64(&MF_MT_FRAME_RATE, pair(rate, 1))?;
                kind.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pair(1, 1))?;
                Ok(kind)
            };
            let (out, from) = (kind(&MFVideoFormat_H264)?, kind(&MFVideoFormat_RGB32)?);
            out.SetUINT32(&MF_MT_AVG_BITRATE, wide * high * rate / 10)?;
            from.SetUINT32(&MF_MT_DEFAULT_STRIDE, wide * 4)?; // from the top down
            let stream = writer.AddStream(&out)?;
            writer.SetInputMediaType(stream, &from, None)?;
            writer.BeginWriting()?;
            for i in 0..rate * seconds {
                let buffer = MFCreateMemoryBuffer(wide * high * 4)?;
                let mut at = std::ptr::null_mut();
                buffer.Lock(&mut at, None, None)?;
                paint(i, std::slice::from_raw_parts_mut(at, (wide * high * 4) as usize));
                buffer.Unlock()?;
                buffer.SetCurrentLength(wide * high * 4)?;
                let sample = MFCreateSample()?;
                sample.AddBuffer(&buffer)?;
                sample.SetSampleTime(i as i64 * 10_000_000 / rate as i64)?;
                sample.SetSampleDuration(10_000_000 / rate as i64)?;
                writer.WriteSample(stream, &sample)?;
            }
            writer.Finalize()
        }
    }

    /// GLIMT_FILM=file.mp4 GLIMT_SIZE=1920x1080x60 writes twenty seconds of a live wallpaper.
    #[test]
    #[ignore = "writes a film to measure with"]
    fn a_film_to_measure() {
        let (file, size) = (std::env::var("GLIMT_FILM").unwrap(), std::env::var("GLIMT_SIZE").unwrap());
        let size: Vec<u32> = size.split('x').map(|n| n.parse().unwrap()).collect();
        let painter = wallpaper::Painter::new(0).unwrap();
        write_film(Path::new(&file), (size[0], size[1]), size[2], 20, |i, pixels| pixels.copy_from_slice(&painter.still((size[0], size[1]), i as f32 / size[2] as f32, 22.0).unwrap())).unwrap();
    }

    /// Whether this process has a stream of sound open, which is what keeps a computer awake.
    fn streams_sound() -> bool {
        use windows::Win32::Media::Audio::*;
        unsafe {
            let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).unwrap();
            let Ok(speaker) = all.GetDefaultAudioEndpoint(eRender, eConsole) else { return false };
            let sessions = speaker.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None).unwrap().GetSessionEnumerator().unwrap();
            (0..sessions.GetCount().unwrap()).any(|i| {
                let session: IAudioSessionControl2 = sessions.GetSession(i).unwrap().cast().unwrap();
                session.GetProcessId().is_ok_and(|id| id == std::process::id()) && session.GetState().is_ok_and(|state| state == AudioSessionStateActive)
            })
        }
    }

    /// Plays GLIMT_FILM for fifteen seconds where nobody sees it, or paints the live wallpaper with that number, as often as `wallpaper::run` does.
    #[test]
    #[ignore = "for measuring from outside"]
    fn what_a_film_costs() {
        let what = std::env::var("GLIMT_FILM").unwrap();
        let (began, full) = (Instant::now(), (2560, 1440));
        println!("process {}", std::process::id());
        if let Ok(scene) = what.parse() {
            let (painter, size) = (wallpaper::Painter::new(scene).unwrap(), wallpaper::sharpness(full, scene));
            let canvas = wallpaper::canvas(&painter.device, size).unwrap();
            while began.elapsed() < Duration::from_secs(15) {
                painter.paint(&canvas, size, began.elapsed().as_secs_f32(), 22.0, Default::default(), [1.0, 0.0, 0.0, 0.0]).unwrap();
                unsafe { painter.device.GetImmediateContext().unwrap().Flush() };
                std::thread::sleep(Duration::from_millis(33));
            }
        } else {
            let film = Film::open(Path::new(&what)).unwrap();
            let size = film.sharpness(full);
            let (canvas, mut new) = (wallpaper::canvas(&film.device, size).unwrap(), 0);
            let first = Instant::now();
            while began.elapsed() < Duration::from_secs(15) {
                new += film.paint(&canvas, size, false).unwrap() as u32;
                std::thread::sleep(Duration::from_millis(16));
            }
            println!("sound open: {}", streams_sound());
            film.play(false).unwrap();
            std::thread::sleep(Duration::from_secs(2));
            println!("sound open when it stands still: {}", streams_sound());
            println!("{:.1} pictures a second", new as f32 / first.elapsed().as_secs_f32());
        }
    }

    #[test]
    fn a_film_plays_again_and_again_and_fills_the_screen() {
        let file = std::env::temp_dir().join(format!("glimt film # 100% åäö {}.mp4", std::process::id()));
        // Red to the left, green in the middle and blue to the right, and all of it lighter in the second half.
        write_film(&file, (640, 180), 30, 1, |i, pixels| for (n, p) in pixels.chunks_mut(4).enumerate() {
            let (x, light) = (n % 640, if i < 15 { 120 } else { 250 });
            p.copy_from_slice(&[if x > 480 { light } else { 0 }, if (160..=480).contains(&x) { light } else { 0 }, if x < 160 { light } else { 0 }, 255]);
        }).unwrap();
        let film = Film::open(&file).unwrap();
        assert!(film.size == (640, 180) && film.sharpness((2560, 1440)) == (320, 180) && film.sharpness((160, 90)) == (160, 90));
        let size = (320, 180);
        let canvas = wallpaper::canvas(&film.device, size).unwrap();
        film.paint(&canvas, size, true).unwrap();
        let green = || {
            let pixels = wallpaper::read_back(&film.device, &film.context, &canvas, size).unwrap();
            // Only the middle of a film this wide is seen, so all of it is green.
            for x in [6, 160, 313] {
                let p = &pixels[(90 * 320 + x) * 4..][..3];
                assert!(p[1] > 60 && p[0] < 60 && p[2] < 60, "{x}: {p:?}");
            }
            pixels[(90 * 320 + 160) * 4 + 1]
        };
        let (began, mut new, mut turns, mut before) = (Instant::now(), 0, 0, green());
        while began.elapsed() < Duration::from_millis(2600) {
            new += film.paint(&canvas, size, false).unwrap() as u32;
            let now = green();
            turns += (now.abs_diff(before) > 60) as u32;
            before = now;
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!((30..=95).contains(&new), "about thirty pictures a second, and nothing in between: {new}");
        assert!(turns >= 4, "it begins again: {turns}");
        film.play(false).unwrap();
        std::thread::sleep(Duration::from_millis(200));
        _ = film.paint(&canvas, size, false);
        assert!((0..20).all(|_| { std::thread::sleep(Duration::from_millis(10)); !film.paint(&canvas, size, false).unwrap() }), "it stands still");
        drop(film);
        let broken = file.with_extension("wmv");
        std::fs::write(&broken, b"not a film").unwrap();
        assert!(Film::open(&broken).is_err() && Film::open(Path::new("finns inte.mp4")).is_err());
        _ = (std::fs::remove_file(file), std::fs::remove_file(broken));
    }
}
