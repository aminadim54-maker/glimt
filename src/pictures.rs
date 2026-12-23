//! The user's own pictures as wallpapers. They are copied to Glimt's folder, and Windows shows them by itself, so they cost nothing.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;
use windows::core::{Error, HSTRING, PCWSTR, PWSTR, Result, w};

use crate::film::is_film;
use crate::draw::{Gfx, Picture, save_png};
use crate::{settings, sys, wallpaper};

const THUMB: (u32, u32) = (376, 212);
/// What the file dialog offers. Windows can read the last ones if it has got the extensions for them.
pub const KINDS: PCWSTR = w!("*.jpg;*.jpeg;*.png;*.bmp;*.webp;*.gif;*.tif;*.tiff;*.heic;*.avif;*.jxl;*.mp4;*.m4v;*.mov;*.wmv;*.mkv;*.webm;*.avi");
/// The earlier wallpaper: how it was laid out, and then for each screen its name, the picture and Glimt's copy of it.
const BEFORE: &str = "wallpaper-before.txt";

/// Microsoft's own pictures are not Glimt's to ship: the last one is read from the user's Windows, and the older styles bring none.
pub const CLASSICS: [(&str, &str, &[u8]); 2] = [
    ("Windows 95", "Teal.bmp", include_bytes!("../bilder/teal.bmp")),
    ("Windows 11", "Bloom.jpg", &[]),
];

/// The wallpaper that comes with a style, for who has asked for that.
pub fn paired(on: bool, style: &str) -> Option<usize> {
    CLASSICS.iter().position(|classic| on && classic.0 == style)
}

pub fn classic_bytes(i: usize) -> Option<std::borrow::Cow<'static, [u8]>> {
    let (_, _, image) = *CLASSICS.get(i)?;
    if !image.is_empty() { return Some(image.into()); }
    let root = PathBuf::from(std::env::var_os("WINDIR")?);
    std::fs::read(root.join(r"Web\Wallpaper\Windows\img0.jpg")).ok().map(Into::into)
}

fn classic(folder: &Path, i: usize) -> Result<()> {
    use std::io::Write;
    let bytes = classic_bytes(i).ok_or(E_FAIL)?;
    let dir = home(folder);
    std::fs::create_dir_all(&dir).map_err(|_| E_ACCESSDENIED)?;
    let name = CLASSICS[i].1;
    for n in 0..100 {
        let path = dir.join(if n == 0 { name.into() } else { format!("{n}-{name}") });
        if path.exists() {
            if std::fs::read(&path).ok().as_deref() == Some(bytes.as_ref()) { return show(folder, &path); }
            continue;
        }
        let mut file = std::fs::File::create_new(&path).map_err(|_| E_ACCESSDENIED)?;
        file.write_all(&bytes).map_err(|_| E_FAIL)?;
        drop(file);
        return show(folder, &path);
    }
    Err(E_FAIL.into())
}

pub enum Job {
    Classic(usize),
    Add(Vec<PathBuf>),
    Use(PathBuf),
    Back,
    Remove(PathBuf),
    /// One of the pictures that Glimt makes itself, by its place in `wallpaper::stills`.
    Still(usize),
}

fn home(folder: &Path) -> PathBuf {
    folder.join("bakgrunder")
}

/// Only the one in use is kept here. The others are painted when somebody wants them.
fn stills(folder: &Path) -> PathBuf {
    folder.join("stilla")
}

/// Which of Glimt's own pictures Windows shows.
pub fn still_now(folder: &Path) -> Option<usize> {
    let shown = PathBuf::from(sys::wallpaper_path());
    if !shown.parent()?.to_string_lossy().eq_ignore_ascii_case(&stills(folder).to_string_lossy()) {
        return None;
    }
    let (family, number) = shown.file_stem()?.to_str()?.split_once('-')?;
    let wanted = (family.parse().ok()?, number.parse().ok()?);
    wallpaper::stills().iter().position(|still| *still == wanted)
}

/// Painted before the Glimt that runs was put where it is, so maybe by an older one that drew it otherwise.
pub fn outdated(picture: &Path) -> bool {
    std::env::current_exe().is_ok_and(|glimt| older(picture, &glimt))
}

fn older(picture: &Path, than: &Path) -> bool {
    let changed = |file: &Path| file.metadata().and_then(|about| about.modified()).ok();
    changed(picture).zip(changed(than)).is_some_and(|(picture, than)| picture < than)
}

/// In a process of its own, because the code for the graphics card would otherwise stay in memory.
fn use_still(folder: &Path, still: usize) -> Result<()> {
    let (family, number) = *wallpaper::stills().get(still).ok_or(E_INVALIDARG)?;
    let (home, file) = (stills(folder), format!("{family}-{number}.png"));
    std::fs::create_dir_all(&home).map_err(|_| E_ACCESSDENIED)?;
    let picture = home.join(&file);
    let made = std::env::current_exe().and_then(|glimt| std::process::Command::new(glimt).arg("--still").arg(family.to_string()).arg(number.to_string()).arg(&picture).status());
    if !made.is_ok_and(|status| status.success()) {
        return Err(E_FAIL.into());
    }
    show(folder, &picture)?;
    for old in std::fs::read_dir(home).into_iter().flatten().flatten().filter(|old| old.file_name() != file.as_str()) {
        _ = std::fs::remove_file(old.path());
    }
    Ok(())
}

/// What Windows shows for one of the user's own: the picture itself, or one out of the film, which is what is left when the film gives way to a game.
fn shown_as(picture: &Path) -> PathBuf {
    if is_film(picture) { picture.with_file_name("film").join(format!("{}.png", picture.file_name().unwrap_or_default().to_string_lossy())) } else { picture.into() }
}

/// The film that belongs to what Windows shows.
pub fn film_now(folder: &Path) -> Option<PathBuf> {
    film_of(folder, Path::new(&sys::wallpaper_path()))
}

fn film_of(folder: &Path, shown: &Path) -> Option<PathBuf> {
    let film = home(folder).join(shown.file_stem()?);
    (shown_as(&film).to_string_lossy().eq_ignore_ascii_case(&shown.to_string_lossy()) && is_film(&film) && film.is_file()).then_some(film)
}

fn thumb(picture: &Path) -> PathBuf {
    picture.with_file_name("små").join(format!("{}.png", picture.file_name().unwrap_or_default().to_string_lossy()))
}

pub fn can_go_back(folder: &Path) -> bool {
    folder.join(BEFORE).exists()
}

/// The pictures and films in Glimt's folder by name.
pub fn list(folder: &Path) -> Vec<PathBuf> {
    let ours = |p: &PathBuf| p.is_file() && (is_film(p) || p.extension().is_some_and(|e| ["jpg", "jpeg", "png", "bmp"].contains(&e.to_string_lossy().to_lowercase().as_str())));
    let mut found: Vec<PathBuf> = std::fs::read_dir(home(folder)).into_iter().flatten().flatten().map(|f| f.path()).filter(ours).collect();
    found.sort_by_key(|p| p.file_name().unwrap_or_default().to_string_lossy().to_lowercase());
    found
}

/// A small picture for the settings, made once.
pub fn small(g: &Gfx, picture: &Path) -> Result<Picture> {
    let (file, (width, height)) = (thumb(picture), THUMB);
    g.picture_from_file(&file.to_string_lossy(), width, height).or_else(|_| {
        let small = g.picture_from_file(&shown_as(picture).to_string_lossy(), width, height)?;
        _ = std::fs::create_dir_all(file.parent().unwrap_or(picture));
        _ = save_png(&g.images, &file.to_string_lossy(), width, height, &small.pixels);
        Ok(small)
    })
}

/// The earlier picture, for the settings.
pub fn small_before(g: &Gfx, folder: &Path) -> Option<Picture> {
    let text = std::fs::read_to_string(folder.join(BEFORE)).ok()?;
    let (_, picture) = screens(&text).1.into_iter().next()?;
    g.picture_from_file(&picture, THUMB.0, THUMB.1).ok()
}

/// Does the job on a thread of its own and then posts `message` to `window`. WPARAM is how many pictures Windows could not read or use, LPARAM is 1 if Windows shows another wallpaper now.
pub fn start(window: HWND, message: u32, folder: PathBuf, job: Job) {
    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());
    let window = window.0 as isize;
    std::thread::spawn(move || {
        let _turn = ONE_AT_A_TIME.lock();
        _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let one = |result: Result<()>| (result.is_err() as usize, result.is_ok());
        let (failed, shown) = match job {
            Job::Add(files) => add(&folder, &files),
            Job::Classic(i) => one(classic(&folder, i)),
            Job::Use(picture) => one(show(&folder, &picture)),
            Job::Back => one(back(&folder)),
            Job::Still(still) => one(use_still(&folder, still)),
            Job::Remove(picture) => (remove(&folder, &picture).is_err() as usize, false),
        };
        _ = unsafe { PostMessageW(Some(HWND(window as _)), message, WPARAM(failed), LPARAM(shown as isize)) };
    });
}

/// A single picture becomes the wallpaper at once.
fn add(folder: &Path, files: &[PathBuf]) -> (usize, bool) {
    let Ok(g) = Gfx::new() else { return (files.len(), false) };
    let added: Vec<PathBuf> = files.iter().filter_map(|file| import(&g, folder, file).ok()).collect();
    let shown = files.len() == 1 && added.first().is_some_and(|picture| show(folder, picture).is_ok());
    (if files.len() == 1 { !shown as usize } else { files.len() - added.len() }, shown)
}

/// Copies what every Windows can show as it is. The rest, and photos that lie on their side, are written as PNG.
fn import(g: &Gfx, folder: &Path, file: &Path) -> Result<PathBuf> {
    const LARGEST: u64 = 7680;
    let home = home(folder);
    std::fs::create_dir_all(&home).map_err(|_| E_ACCESSDENIED)?;
    let kind = file.extension().unwrap_or_default().to_string_lossy().to_lowercase();
    let name = file.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    let free = |kind: &str| (1..).map(|n| home.join(if n == 1 { format!("{name}.{kind}") } else { format!("{name} ({n}).{kind}") })).find(|p| !p.exists()).unwrap();
    if is_film(file) {
        let film = free(&kind);
        let write = || {
            std::fs::create_dir_all(home.join("film")).map_err(|_| E_ACCESSDENIED)?;
            std::fs::copy(file, &film).map_err(|_| E_ACCESSDENIED)?;
            make_poster(&film, &shown_as(&film))?;
            small(g, &film)
        };
        return write().map(|_| film.clone()).inspect_err(|_| _ = (std::fs::remove_file(&film), std::fs::remove_file(shown_as(&film))));
    }
    let frame = unsafe { g.images.CreateDecoderFromFilename(&HSTRING::from(file.as_os_str()), None, GENERIC_READ, WICDecodeMetadataCacheOnDemand)?.GetFrame(0)? };
    let turn = turned(&frame);
    let plain = turn == WICBitmapTransformRotate0 && matches!(kind.as_str(), "jpg" | "jpeg" | "png" | "bmp");
    let kind = if plain { kind.as_str() } else { "png" };
    let picture = free(kind);
    let write = || unsafe {
        if plain {
            std::fs::copy(file, &picture).map_err(|_| E_ACCESSDENIED)?;
        } else {
            let (mut width, mut height) = (0, 0);
            frame.GetSize(&mut width, &mut height)?;
            let most = (width.max(height) as u64).max(LARGEST);
            let fit = |side: u32| (side as u64 * LARGEST / most).max(1) as u32;
            let whole = g.cover(&frame, fit(width), fit(height))?;
            let flat = g.images.CreateBitmapFromMemory(whole.width, whole.height, &GUID_WICPixelFormat32bppPBGRA, whole.width * 4, &whole.pixels)?;
            let turner = g.images.CreateBitmapFlipRotator()?;
            turner.Initialize(&flat, turn)?;
            turner.GetSize(&mut width, &mut height)?;
            let mut pixels = vec![0; width as usize * height as usize * 4];
            turner.CopyPixels(std::ptr::null(), width * 4, &mut pixels)?;
            save_png(&g.images, &picture.to_string_lossy(), width, height, &pixels)?;
        }
        small(g, &picture) // also proves that all of it can be read
    };
    if let Err(error) = write() {
        _ = std::fs::remove_file(&picture); // half of a copy
        return Err(error);
    }
    Ok(picture)
}

/// In a process of its own: the player is large, and a damaged film must not take Glimt with it.
#[cfg(not(test))]
fn make_poster(film: &Path, poster: &Path) -> Result<()> {
    let made = std::env::current_exe().and_then(|glimt| std::process::Command::new(glimt).arg("--poster").arg(film).arg(poster).status());
    if made.is_ok_and(|status| status.success()) { Ok(()) } else { Err(E_FAIL.into()) }
}

/// The tests are another program.
#[cfg(test)]
fn make_poster(film: &Path, poster: &Path) -> Result<()> {
    crate::film::poster(film, &poster.to_string_lossy())
}

/// How a photo has to be turned to stand up, as the camera has written it down.
fn turned(frame: &IWICBitmapFrameDecode) -> WICBitmapTransformOptions {
    let written = unsafe { frame.GetMetadataQueryReader() }.ok().and_then(|about| {
        ["/app1/ifd/{ushort=274}", "/ifd/{ushort=274}"].into_iter().find_map(|place| {
            let mut value = Default::default();
            unsafe { about.GetMetadataByName(&HSTRING::from(place), &mut value) }.ok()?;
            u16::try_from(&value).ok()
        })
    });
    let flipped = |turn: WICBitmapTransformOptions| WICBitmapTransformOptions(turn.0 | WICBitmapTransformFlipHorizontal.0);
    match written {
        Some(2) => WICBitmapTransformFlipHorizontal,
        Some(3) => WICBitmapTransformRotate180,
        Some(4) => WICBitmapTransformFlipVertical,
        Some(5) => flipped(WICBitmapTransformRotate270),
        Some(6) => WICBitmapTransformRotate90,
        Some(7) => flipped(WICBitmapTransformRotate90),
        Some(8) => WICBitmapTransformRotate270,
        _ => WICBitmapTransformRotate0,
    }
}

fn is_ours(folder: &Path, picture: &str) -> bool {
    [home(folder), stills(folder)].iter().any(|home| picture.to_lowercase().starts_with(&format!("{}\\", home.to_string_lossy().to_lowercase())))
}

/// Which of the pictures Windows shows.
pub fn now(pictures: &[PathBuf]) -> Option<usize> {
    let shown = sys::wallpaper_path().to_lowercase();
    pictures.iter().position(|p| shown_as(p).to_string_lossy().to_lowercase() == shown)
}

fn desktop() -> Result<IDesktopWallpaper> {
    unsafe { CoCreateInstance(&DesktopWallpaper, None, CLSCTX_ALL) }
}

/// The layout, and the name and picture of each screen.
fn read(desktop: &IDesktopWallpaper) -> Result<(i32, Vec<(String, String)>)> {
    let take = |text: PWSTR| unsafe {
        let words = text.to_string().unwrap_or_default();
        CoTaskMemFree(Some(text.0 as _));
        words
    };
    unsafe {
        let screens = (0..desktop.GetMonitorDevicePathCount()?).filter_map(|i| {
            let name = take(desktop.GetMonitorDevicePathAt(i).ok()?);
            desktop.GetMonitorRECT(&HSTRING::from(&name)).ok()?; // a screen that is not connected has a name, but no place
            let picture = desktop.GetWallpaper(&HSTRING::from(&name)).map(take).unwrap_or_default();
            Some((name, picture))
        }).collect();
        Ok((desktop.GetPosition()?.0, screens))
    }
}

/// Remembers the wallpaper unless it is one of Glimt's. Windows throws its own daily pictures away after a while, so there is a copy of each.
fn remember(folder: &Path, (layout, screens): (i32, Vec<(String, String)>)) -> Result<()> {
    if screens.iter().any(|s| is_ours(folder, &s.1)) {
        return Ok(());
    }
    let mut text = format!("{layout}\n");
    for (i, (name, picture)) in screens.iter().enumerate() {
        let kind = Path::new(picture).extension().map_or("jpg".into(), |e| e.to_string_lossy());
        let copy = folder.join(format!("wallpaper-before-{i}.{kind}")).to_string_lossy().into_owned();
        // After a way back the copy can be what Windows shows.
        let copied = !picture.is_empty() && (picture.eq_ignore_ascii_case(&copy) || std::fs::copy(picture, &copy).is_ok());
        // Windows writes over this one when the wallpaper changes.
        let own = if picture.to_lowercase().contains(r"\microsoft\windows\themes\transcoded") { "" } else { picture };
        text += &format!("{name}\t{own}\t{}\n", if copied { &copy } else { "" });
    }
    std::fs::write(folder.join(BEFORE), text).map_err(|_| E_ACCESSDENIED.into())
}

/// The layout and the picture of each screen, the first one that still exists.
fn screens(text: &str) -> (i32, Vec<(String, String)>) {
    let mut lines = text.lines();
    let layout = lines.next().and_then(|l| l.parse().ok()).unwrap_or(DWPOS_FILL.0);
    (layout, lines.filter_map(|line| {
        let mut parts = line.split('\t');
        let name = parts.next()?.to_string();
        Some((name, parts.find(|p| Path::new(p).is_file()).unwrap_or_default().to_string()))
    }).collect())
}

fn show(folder: &Path, picture: &Path) -> Result<()> {
    let desktop = desktop()?;
    remember(folder, read(&desktop)?)?;
    unsafe {
        desktop.SetWallpaper(None, &HSTRING::from(shown_as(picture).as_os_str()))?;
        desktop.SetPosition(DWPOS_FILL)
    }
}

/// Puts the earlier wallpaper back.
fn back(folder: &Path) -> Result<()> {
    let file = folder.join(BEFORE);
    let (layout, screens) = screens(&std::fs::read_to_string(&file).map_err(|_| Error::from(ERROR_FILE_NOT_FOUND))?);
    let desktop = desktop()?;
    unsafe {
        desktop.SetPosition(DESKTOP_WALLPAPER_POSITION(layout))?;
        let mut worked = screens.is_empty();
        for (name, picture) in &screens {
            // Without a picture there was only a colour. A screen that has been unplugged since then does not matter.
            worked |= desktop.SetWallpaper(&HSTRING::from(name), &HSTRING::from(picture)).is_ok();
        }
        if !worked {
            return Err(E_FAIL.into());
        }
    }
    _ = std::fs::remove_file(file);
    Ok(())
}

/// To the recycle bin. If Windows shows it, the earlier wallpaper comes back first.
fn remove(folder: &Path, picture: &Path) -> Result<()> {
    if now(&[picture.to_path_buf()]).is_some() && can_go_back(folder) {
        back(folder)?;
    }
    // A film is held open until it has faded away, which begins within a second.
    let mut tries = if is_film(picture) { 12 } else { 1 };
    while let Err(error) = settings::recycle(picture) {
        tries -= 1;
        if tries == 0 {
            return Err(error);
        }
        std::thread::sleep(std::time::Duration::from_millis(500));
    }
    if is_film(picture) {
        _ = std::fs::remove_file(shown_as(picture));
    }
    _ = std::fs::remove_file(thumb(picture));
    Ok(())
}

/// Before Glimt's folder goes. A wallpaper that the user has chosen in Windows since then stays.
pub fn leave(folder: &Path) -> Result<()> {
    if can_go_back(folder) && is_ours(folder, &sys::wallpaper_path()) { back(folder) } else { Ok(()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_was_painted_before_is_outdated() {
        let file = |name: &str| std::env::temp_dir().join(format!("glimt-{name}-{}", std::process::id()));
        let (old, new) = (file("old"), file("new"));
        std::fs::File::create(&old).unwrap().set_modified(std::time::SystemTime::now() - std::time::Duration::from_secs(3600)).unwrap();
        std::fs::write(&new, "").unwrap();
        assert!(older(&old, &new) && !older(&new, &old) && !older(&file("none"), &new));
        _ = (std::fs::remove_file(old), std::fs::remove_file(new));
    }

    /// Never touches the wallpaper of this computer.
    #[test]
    fn own_pictures_are_copied_turned_and_remembered() {
        _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let folder = std::env::temp_dir().join(format!("glimt-bilder-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let g = Gfx::new().unwrap();
        // Wide, the left half red and the right half blue.
        let (width, height) = (400u32, 100u32);
        let pixels: Vec<u8> = (0..width * height).flat_map(|i| if i % width < width / 2 { [0, 0, 255, 255] } else { [255, 0, 0, 255] }).collect();
        let source = folder.join("Min bild åäö.png");
        save_png(&g.images, &source.to_string_lossy(), width, height, &pixels).unwrap();
        // The same in a file that Windows does not show by itself, with the mark of a camera that was held on its side.
        let photo = folder.join("foto.tif");
        unsafe {
            let stream = g.images.CreateStream().unwrap();
            stream.InitializeFromFilename(&HSTRING::from(photo.as_os_str()), GENERIC_WRITE.0).unwrap();
            let encoder = g.images.CreateEncoder(&GUID_ContainerFormatTiff, std::ptr::null()).unwrap();
            encoder.Initialize(&stream, WICBitmapEncoderNoCache).unwrap();
            let mut frame = None;
            encoder.CreateNewFrame(&mut frame, std::ptr::null_mut()).unwrap();
            let frame = frame.unwrap();
            frame.Initialize(None).unwrap();
            frame.SetSize(width, height).unwrap();
            frame.SetPixelFormat(&mut GUID_WICPixelFormat32bppBGRA.clone()).unwrap();
            frame.GetMetadataQueryWriter().unwrap().SetMetadataByName(&HSTRING::from("/ifd/{ushort=274}"), &6u16.into()).unwrap();
            frame.WritePixels(height, width * 4, &pixels).unwrap();
            frame.Commit().unwrap();
            encoder.Commit().unwrap();
        }
        let broken = folder.join("trasig.jpg");
        std::fs::write(&broken, b"not a picture").unwrap();

        let first = import(&g, &folder, &source).unwrap();
        let second = import(&g, &folder, &source).unwrap();
        let stands = import(&g, &folder, &photo).unwrap();
        assert!(import(&g, &folder, &broken).is_err() && import(&g, &folder, &folder.join("finns inte.png")).is_err());
        assert!(second.ends_with("Min bild åäö (2).png") && std::fs::read(&first).unwrap() == std::fs::read(&source).unwrap());
        let mut all = list(&folder);
        all.sort();
        let mut wanted = vec![first.clone(), second, stands.clone()];
        wanted.sort();
        assert_eq!(all, wanted, "without the broken one and the small ones");
        let turned = unsafe {
            let (mut w, mut h) = (0, 0);
            g.images.CreateDecoderFromFilename(&HSTRING::from(stands.as_os_str()), None, GENERIC_READ, WICDecodeMetadataCacheOnDemand).unwrap().GetFrame(0).unwrap().GetSize(&mut w, &mut h).unwrap();
            (w, h)
        };
        assert_eq!(turned, (height, width), "it stands up");
        let top = g.picture_from_file(&stands.to_string_lossy(), 100, 400).unwrap().pixels;
        assert!(top[2] > 200 && top[0] < 60, "the left side of a photo like that is up");
        assert!(thumb(&first).exists() && small(&g, &first).unwrap().width == THUMB.0);

        // A film is copied with a picture of it, which is what Windows gets to show.
        let film = folder.join("Min film.mp4");
        crate::film::tests::write_film(&film, (320, 180), 30, 2, |_, pixels| pixels.chunks_mut(4).for_each(|p| p.copy_from_slice(&[0, 0, 240, 255]))).unwrap();
        let copied = import(&g, &folder, &film).unwrap();
        assert!(copied.ends_with("bakgrunder/Min film.mp4") && list(&folder).contains(&copied) && shown_as(&copied).ends_with("bakgrunder/film/Min film.mp4.png") && is_ours(&folder, &shown_as(&copied).to_string_lossy()));
        let poster = small(&g, &copied).unwrap().pixels;
        assert!(poster[2] > 180 && poster[0] < 60 && poster[3] == 255, "it is red: {:?}", &poster[..4]);
        let shown = shown_as(&copied);
        assert_eq!(film_of(&folder, Path::new(&shown.to_string_lossy().to_uppercase())).map(|f| f.exists()), Some(true));
        assert!([&copied, &first, &folder.join("Min film.mp4.png"), Path::new("")].iter().all(|other| film_of(&folder, other).is_none()), "only the picture that belongs to a film plays it");
        let bad = folder.join("trasig.mp4");
        std::fs::write(&bad, b"not a film").unwrap();
        assert!(import(&g, &folder, &bad).is_err() && list(&folder).len() == 4, "nothing is left of it");
        std::fs::remove_file(&copied).unwrap();
        assert!(film_of(&folder, &shown).is_none(), "without the film there is only the picture");

        // The earlier wallpaper: its own file, then the copy of it.
        assert!(!can_go_back(&folder));
        let path = source.to_string_lossy().into_owned();
        remember(&folder, (4, vec![("A".into(), path.clone()), ("B".into(), String::new())])).unwrap();
        let written = || screens(&std::fs::read_to_string(folder.join(BEFORE)).unwrap());
        assert_eq!(written(), (4, vec![("A".into(), path), ("B".into(), String::new())]));
        std::fs::remove_file(&source).unwrap();
        assert!(written().1[0].1.ends_with("wallpaper-before-0.png"));
        remember(&folder, (10, vec![("A".into(), first.to_string_lossy().to_uppercase())])).unwrap();
        assert_eq!(written().0, 4, "Glimt's own picture is not an earlier one");
        assert!(small_before(&g, &folder).is_some() && screens("damaged").1.is_empty());

        // Only looks at what Windows has now.
        let (_, found) = read(&desktop().unwrap()).unwrap();
        println!("screens: {:?}, the same as Windows says otherwise: {}", found.iter().map(|s| Path::new(&s.1).is_file()).collect::<Vec<_>>(), found.iter().any(|s| s.1.eq_ignore_ascii_case(&sys::wallpaper_path())));
        assert!(!found.is_empty());
        std::fs::remove_dir_all(folder).unwrap();
    }
}
