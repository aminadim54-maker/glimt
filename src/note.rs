//! The window to write in. Windows' own text field does the writing, so undo, copying and every keyboard layout work as usual.

use std::cell::RefCell;
use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::time::SystemTime;
use windows::Win32::Foundation::*;
use windows::Win32::Globalization::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::LibraryLoader::*;
use windows::Win32::UI::Controls::RichEdit::*;
use windows::Win32::UI::Controls::{EM_GETMODIFY, EM_SETMODIFY, SetWindowTheme, WM_MOUSELEAVE};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, HSTRING, Interface, PCWSTR, Result, w};

use crate::draw::{Align, Color, Gfx, Rect, contains, rect, roomy, tone, white};
use crate::lang::{fill, t};

// ---------- text files ----------

#[derive(Clone, Copy, PartialEq, Debug)]
enum Code {
    Utf8,
    Utf8Marked,
    Utf16,
    Utf16Swapped,
    /// The old Windows alphabet, which depends on the country.
    Ansi,
}

/// How a file was written, so that saving changes nothing but the words.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Format {
    code: Code,
    /// Lines end the way Windows does it.
    windows: bool,
}

const NEW: Format = Format { code: Code::Utf8, windows: true };
/// More than this makes the text field slow.
const LARGEST: u64 = 20_000_000;

/// The text with single line feeds. None if it is not a text file.
fn decode(bytes: &[u8]) -> Option<(String, Format)> {
    let wide = |swap: bool| {
        let rest = &bytes[2..];
        let units: Vec<u16> = rest.chunks_exact(2).map(|b| if swap { u16::from_be_bytes([b[0], b[1]]) } else { u16::from_le_bytes([b[0], b[1]]) }).collect();
        (rest.len() % 2 == 0).then(|| String::from_utf16(&units).ok()).flatten()
    };
    let (text, code) = match bytes {
        [0xFF, 0xFE, ..] => (wide(false)?, Code::Utf16),
        [0xFE, 0xFF, ..] => (wide(true)?, Code::Utf16Swapped),
        [0xEF, 0xBB, 0xBF, rest @ ..] => (String::from_utf8(rest.to_vec()).ok()?, Code::Utf8Marked),
        _ => match std::str::from_utf8(bytes) {
            Ok(text) => (text.into(), Code::Utf8),
            Err(_) => unsafe {
                let mut units = vec![0u16; bytes.len()];
                let length = MultiByteToWideChar(CP_ACP, MB_ERR_INVALID_CHARS, bytes, Some(&mut units));
                (length > 0).then(|| String::from_utf16(&units[..length as usize]).ok()).flatten().map(|text| (text, Code::Ansi))?
            },
        },
    };
    if text.contains('\0') {
        return None;
    }
    let windows = text.contains("\r\n") || !text.contains('\n');
    Some((text.replace("\r\n", "\n").replace('\r', "\n"), Format { code, windows }))
}

fn encode(text: &str, format: Format) -> Vec<u8> {
    let text = if format.windows { text.replace('\n', "\r\n") } else { text.into() };
    match format.code {
        Code::Utf8 => text.into_bytes(),
        Code::Utf8Marked => [&[0xEF, 0xBB, 0xBF], text.as_bytes()].concat(),
        Code::Utf16 => "\u{FEFF}".encode_utf16().chain(text.encode_utf16()).flat_map(u16::to_le_bytes).collect(),
        Code::Utf16Swapped => "\u{FEFF}".encode_utf16().chain(text.encode_utf16()).flat_map(u16::to_be_bytes).collect(),
        Code::Ansi => unsafe {
            let units: Vec<u16> = text.encode_utf16().collect();
            let mut bytes = vec![0u8; units.len() * 4 + 1];
            let mut missing = BOOL(0);
            let length = WideCharToMultiByte(CP_ACP, WC_NO_BEST_FIT_CHARS, &units, Some(&mut bytes), windows::core::PCSTR::null(), Some(&mut missing));
            bytes.truncate(length as usize);
            // A new letter that the old alphabet lacks must not become a question mark.
            if missing.as_bool() || length == 0 { text.into_bytes() } else { bytes }
        },
    }
}

/// Written to the side first, so a crash or a full disk never leaves half a file behind.
fn write(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut aside = path.as_os_str().to_owned();
    aside.push(".glimt-tmp");
    let aside = PathBuf::from(aside);
    if path.exists() && std::fs::write(&aside, bytes).is_ok() {
        // Keeps the rights and the other properties of the old file.
        let done = unsafe { ReplaceFileW(&HSTRING::from(path), &HSTRING::from(aside.as_path()), None, REPLACE_FILE_FLAGS(0), None, None) };
        if done.is_ok() {
            return Ok(());
        }
    }
    _ = std::fs::remove_file(&aside);
    std::fs::write(path, bytes)
}

fn changed(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

// ---------- the windows ----------

struct Note {
    window: HWND,
    edit: HWND,
    path: PathBuf,
    format: Format,
    /// The note on the desktop. It saves itself.
    home: bool,
    saved: Option<SystemTime>,
    /// Shown after the name.
    message: String,
    /// The last save went wrong. Not read from `message`, which is in the user's language.
    failed: bool,
    modified: bool,
    pointed: Option<Button>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Button {
    Open,
    Save,
    SaveAs,
    Larger,
    Close,
}

/// What the answer to a question leads to.
#[derive(Clone, Copy, PartialEq)]
pub enum Then {
    Overwrite,
    SaveAndClose,
    Discard,
}

thread_local! {
    static NOTES: RefCell<Vec<Note>> = const { RefCell::new(vec![]) };
}

const HEAD: f32 = 50.0;
const EDGE: f32 = 10.0;
const PAGE: crate::logic::Rgb = [0.067, 0.073, 0.094];
const SMALLEST: (f32, f32) = (500.0, 240.0);

/// None while the list is in use. No message may be sent from inside, because Windows may answer with another one.
fn note<R>(window: HWND, run: impl FnOnce(&mut Note) -> R) -> Option<R> {
    NOTES.with(|notes| notes.try_borrow_mut().ok()?.iter_mut().find(|n| n.window == window).map(run))
}

fn scale(window: HWND) -> f32 {
    unsafe { GetDpiForWindow(window) }.max(96) as f32 / 96.0
}

/// Opens a text file in a window of its own, or brings forward the one it already has.
/// `size` is in pixels, and `corner` is the lower right one.
pub fn open(path: &Path, home: bool, corner: Option<(i32, i32)>, size: Option<(i32, i32)>) -> Result<()> {
    let known = NOTES.with(|notes| notes.borrow().iter().find(|n| n.path == path).map(|n| n.window));
    if let Some(window) = known {
        unsafe {
            if IsIconic(window).as_bool() {
                _ = ShowWindow(window, SW_RESTORE);
            }
            _ = SetForegroundWindow(window);
        }
        return Ok(());
    }
    let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let too_large = std::fs::metadata(path).is_ok_and(|m| m.len() > LARGEST);
    let contents = match std::fs::read(path) {
        _ if too_large => Err(fill("{} är för stor för att öppnas här.", &name)),
        Ok(bytes) => decode(&bytes).ok_or(fill("{} är ingen textfil.", &name)),
        Err(error) if home && error.kind() == std::io::ErrorKind::NotFound => Ok((String::new(), NEW)),
        Err(error) => Err(format!("{}\n{error}", fill("Kunde inte öppna {}.", &name))),
    };
    let (text, format) = match contents {
        Ok(contents) => contents,
        Err(text) => {
            crate::tell(t("Öppna textfil"), text);
            return Ok(());
        }
    };
    unsafe {
        let instance: HINSTANCE = GetModuleHandleW(None)?.into();
        // Both are harmless the second time.
        LoadLibraryExW(w!("Msftedit.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32)?;
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(on_message), hInstance: instance, lpszClassName: w!("GlimtNote"), hIcon: LoadIconW(Some(instance), PCWSTR(1 as _)).unwrap_or_default(), hCursor: LoadCursorW(None, IDC_ARROW)?, ..Default::default() });
        // The frame is there for the sake of Windows, which then handles resizing, snapping and the opening animation. It is never seen.
        // Without the maximise box Windows does not blow the note up when it is moved to an edge or clicked twice.
        let style = WS_OVERLAPPEDWINDOW & !WS_MINIMIZEBOX & !WS_MAXIMIZEBOX | WS_CLIPCHILDREN;
        let window = CreateWindowExW(Default::default(), w!("GlimtNote"), &HSTRING::from(title(&name, home)), style, 0, 0, 10, 10, None, None, Some(instance), None)?;
        let zoom = scale(window);
        let area = crate::sys::work_area();
        let (width, height) = size.unwrap_or(((600.0 * zoom) as i32, (440.0 * zoom) as i32));
        let (width, height) = (width.min(area.right - area.left), height.min(area.bottom - area.top));
        let step = 34 * NOTES.with(|notes| notes.borrow().len() as i32 % 8); // a new window does not hide the one before
        let (right, bottom) = corner.unwrap_or(((area.left + area.right + width) / 2, (area.top + area.bottom + height) / 2));
        let x = (right - width + step).min(area.right - width).max(area.left);
        let y = (bottom - height + step).min(area.bottom - height).max(area.top);

        let field = WS_CHILD | WS_VISIBLE | WS_VSCROLL | WINDOW_STYLE((ES_MULTILINE | ES_AUTOVSCROLL | ES_NOHIDESEL) as u32);
        let edit = CreateWindowExW(Default::default(), MSFTEDIT_CLASS, None, field, 0, 0, 10, 10, Some(window), None, Some(instance), None)?;
        _ = SetWindowTheme(edit, w!("DarkMode_Explorer"), None); // only for the colour of the scroll bar
        let send = |message: u32, w: usize, l: isize| SendMessageW(edit, message, Some(WPARAM(w)), Some(LPARAM(l)));
        send(EM_SETTEXTMODE, (TM_PLAINTEXT.0 | TM_MULTILEVELUNDO.0) as usize, 0);
        send(EM_EXLIMITTEXT, 0, i32::MAX as isize);
        send(EM_SETBKGNDCOLOR, 0, number(PAGE).0 as isize);
        let mut look = CHARFORMATW { cbSize: size_of::<CHARFORMATW>() as u32, dwMask: CFM_FACE | CFM_SIZE | CFM_COLOR, yHeight: 235, crTextColor: number([0.95, 0.95, 0.97]), ..Default::default() };
        "Segoe UI".encode_utf16().enumerate().for_each(|(i, unit)| look.szFaceName[i] = unit);
        send(EM_SETCHARFORMAT, SCF_ALL as usize, &look as *const _ as isize);
        set_text(edit, &text);
        send(EM_SETEVENTMASK, 0, ENM_CHANGE as isize);

        for (what, value) in [(DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND.0 as u32), (DWMWA_USE_IMMERSIVE_DARK_MODE, 1), (DWMWA_BORDER_COLOR, number([0.30, 0.31, 0.36]).0)] {
            _ = DwmSetWindowAttribute(window, what, &value as *const _ as *const c_void, 4);
        }
        NOTES.with(|notes| notes.borrow_mut().push(Note { window, edit, path: path.into(), format, home, saved: changed(path), message: String::new(), failed: false, modified: false, pointed: None }));
        SetWindowPos(window, None, x, y, width, height, SWP_NOZORDER | SWP_FRAMECHANGED)?;
        _ = ShowWindow(window, SW_SHOW);
        _ = SetForegroundWindow(window);
        _ = SetFocus(Some(edit));
    }
    Ok(())
}

fn number([r, g, b]: crate::logic::Rgb) -> COLORREF {
    COLORREF((r * 255.0).round() as u32 | ((g * 255.0).round() as u32) << 8 | ((b * 255.0).round() as u32) << 16)
}

fn title(name: &str, home: bool) -> String {
    if home { t("Anteckning").into() } else { name.into() }
}

/// Also forgets what could be undone, because that belonged to another text.
fn set_text(edit: HWND, text: &str) {
    let text: Vec<u16> = text.encode_utf16().chain([0]).collect();
    let how = SETTEXTEX { flags: (ST_DEFAULT | ST_UNICODE) as u32, codepage: 1200 };
    unsafe {
        SendMessageW(edit, EM_SETTEXTEX, Some(WPARAM(&how as *const _ as usize)), Some(LPARAM(text.as_ptr() as isize)));
        SendMessageW(edit, EM_SETMODIFY, Some(WPARAM(0)), Some(LPARAM(0)));
    }
}

/// The text with single line feeds.
fn text_of(edit: HWND) -> String {
    unsafe {
        let length = SendMessageW(edit, WM_GETTEXTLENGTH, None, None).0 as usize;
        let mut units = vec![0u16; length * 2 + 2];
        let how = GETTEXTEX { cb: size_of_val(&units[..]) as u32, flags: GT_DEFAULT, codepage: 1200, ..Default::default() };
        let length = SendMessageW(edit, EM_GETTEXTEX, Some(WPARAM(&how as *const _ as usize)), Some(LPARAM(units.as_mut_ptr() as isize))).0 as usize;
        String::from_utf16_lossy(&units[..length]).replace("\r\n", "\n").replace(['\r', '\u{b}'], "\n")
    }
}

fn is_modified(edit: HWND) -> bool {
    unsafe { SendMessageW(edit, EM_GETMODIFY, None, None).0 != 0 }
}

pub fn windows() -> Vec<HWND> {
    NOTES.with(|notes| notes.try_borrow().map(|notes| notes.iter().map(|n| n.window).collect()).unwrap_or_default())
}

/// A window with words that are not saved anywhere yet. The note on the desktop saves itself first.
pub fn unsaved() -> Option<HWND> {
    let all: Vec<(HWND, HWND, bool)> = NOTES.with(|notes| notes.borrow().iter().map(|n| (n.window, n.edit, n.home)).collect());
    all.into_iter().find(|&(window, edit, home)| is_modified(edit) && !(home && save(window, false))).map(|n| n.0)
}

/// Returns true if the text is safe on disk. A file that someone else has changed is only replaced after a yes.
fn save(window: HWND, overwrite: bool) -> bool {
    let Some((edit, path, format, saved)) = note(window, |n| (n.edit, n.path.clone(), n.format, n.saved)) else { return false };
    if !overwrite && changed(&path).is_some() && changed(&path) != saved {
        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        crate::ask_about_note(window, fill("Skriva över {}?", &name), t("Ett annat program har ändrat filen sedan du öppnade den. Sparar du nu försvinner de ändringarna."), t("Skriv över"), "", Then::Overwrite);
        return false;
    }
    let result = write(&path, &encode(&text_of(edit), format));
    if result.is_ok() {
        unsafe { SendMessageW(edit, EM_SETMODIFY, Some(WPARAM(0)), Some(LPARAM(0))) };
    }
    note(window, |n| match &result {
        Ok(()) => (n.saved, n.modified, n.message, n.failed) = (changed(&path), false, t("Sparad").into(), false),
        Err(error) => (n.message, n.failed) = (fill("Kunde inte spara: {}", &error), true),
    });
    refresh(window);
    result.is_ok()
}

const TEXT_FILES: [COMDLG_FILTERSPEC; 2] = [COMDLG_FILTERSPEC { pszName: w!("Textfiler"), pszSpec: w!("*.txt") }, COMDLG_FILTERSPEC { pszName: w!("Alla filer"), pszSpec: w!("*.*") }];

/// A picture or something that has an icon.
pub fn choose_icon(window: HWND) -> Option<PathBuf> {
    choose_file::<IFileOpenDialog>(window, &FileOpenDialog, "", &[COMDLG_FILTERSPEC { pszName: w!("Bilder och ikoner"), pszSpec: w!("*.png;*.ico;*.jpg;*.jpeg;*.bmp;*.gif;*.webp;*.exe") }])
}

/// One or more pictures for the wallpaper.
pub fn choose_pictures(window: HWND) -> Vec<PathBuf> {
    let name = HSTRING::from(t("Bilder och videor"));
    choose_files::<IFileOpenDialog>(window, &FileOpenDialog, "", &[COMDLG_FILTERSPEC { pszName: PCWSTR(name.as_ptr()), pszSpec: crate::pictures::KINDS }], FOS_ALLOWMULTISELECT).unwrap_or_default()
}

const DESKTOPS: [COMDLG_FILTERSPEC; 1] = [COMDLG_FILTERSPEC { pszName: w!("Glimt"), pszSpec: w!("*.glimt") }];

/// Where to save a desktop to share, named after it.
pub fn choose_place_for_desktop(window: HWND, name: &str) -> Option<PathBuf> {
    let name: String = name.chars().map(|c| if r#"\/:*?"<>|"#.contains(c) { '-' } else { c }).collect();
    choose_file::<IFileSaveDialog>(window, &FileSaveDialog, &format!("{name}.glimt"), &DESKTOPS)
}

/// A desktop that someone has shared.
pub fn choose_desktop(window: HWND) -> Option<PathBuf> {
    choose_file::<IFileOpenDialog>(window, &FileOpenDialog, "", &DESKTOPS)
}

fn choose_file<T: Interface>(window: HWND, kind: &windows::core::GUID, name: &str, kinds: &[COMDLG_FILTERSPEC]) -> Option<PathBuf> {
    choose_files::<T>(window, kind, name, kinds, Default::default())?.pop()
}

fn choose_files<T: Interface>(window: HWND, kind: &windows::core::GUID, name: &str, kinds: &[COMDLG_FILTERSPEC], also: FILEOPENDIALOGOPTIONS) -> Option<Vec<PathBuf>> {
    unsafe {
        let dialog: IFileDialog = CoCreateInstance::<_, T>(kind, None, CLSCTX_INPROC_SERVER).ok()?.cast().ok()?;
        dialog.SetFileTypes(kinds).ok()?;
        if !name.is_empty() {
            let extension = Path::new(name).extension().map_or("txt".into(), |e| e.to_string_lossy().into_owned());
            dialog.SetDefaultExtension(&HSTRING::from(extension)).ok()?;
        }
        dialog.SetFileName(&HSTRING::from(name)).ok()?;
        dialog.SetOptions(dialog.GetOptions().ok()? | FOS_FORCEFILESYSTEM | also).ok()?;
        dialog.Show(Some(window)).ok()?; // also ends here when the user cancels
        let path = |item: IShellItem| {
            let path = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
            let text = path.to_string().ok();
            CoTaskMemFree(Some(path.0 as *const c_void));
            text.map(PathBuf::from)
        };
        if also == FOS_ALLOWMULTISELECT {
            let all = dialog.cast::<IFileOpenDialog>().ok()?.GetResults().ok()?;
            return Some((0..all.GetCount().ok()?).filter_map(|i| path(all.GetItemAt(i).ok()?)).collect());
        }
        Some(vec![path(dialog.GetResult().ok()?)?])
    }
}

fn save_as(window: HWND) {
    let Some((path, home)) = note(window, |n| (n.path.clone(), n.home)) else { return };
    let name = if home { "Anteckning.txt".into() } else { path.file_name().unwrap_or_default().to_string_lossy().into_owned() };
    let Some(path) = choose_file::<IFileSaveDialog>(window, &FileSaveDialog, &name, &TEXT_FILES) else { return };
    if home {
        save(window, false); // the words stay in the note on the desktop as well
    }
    note(window, |n| (n.path, n.home, n.saved) = (path.clone(), false, changed(&path)));
    let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
    _ = unsafe { SetWindowTextW(window, &HSTRING::from(title(&name, false))) };
    save(window, true); // the dialog has already asked about a file with the same name
}

/// Closes at once if nothing can be lost.
fn close(window: HWND) {
    let Some((edit, home, path)) = note(window, |n| (n.edit, n.home, n.path.clone())) else { return };
    if !is_modified(edit) || home && save(window, false) {
        _ = unsafe { DestroyWindow(window) };
    } else if !home || note(window, |n| n.failed) == Some(true) {
        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        crate::ask_about_note(window, fill("Spara ändringarna i {}?", &name), t("Annars försvinner det du har skrivit sedan du sparade senast."), t("Spara"), t("Spara inte"), Then::SaveAndClose);
    }
}

pub fn then(window: HWND, then: Then) {
    match then {
        Then::Overwrite => _ = save(window, true),
        Then::SaveAndClose => {
            if save(window, false) {
                _ = unsafe { DestroyWindow(window) };
            }
        }
        Then::Discard => _ = unsafe { DestroyWindow(window) },
    }
}

fn press(window: HWND, button: Button) {
    match button {
        Button::Open => {
            if let Some(path) = choose_file::<IFileOpenDialog>(window, &FileOpenDialog, "", &TEXT_FILES) {
                _ = open(&path, false, None, None);
            }
        }
        Button::Save => _ = save(window, false),
        Button::SaveAs => save_as(window),
        Button::Larger => unsafe { _ = ShowWindow(window, if IsZoomed(window).as_bool() { SW_RESTORE } else { SW_MAXIMIZE }) },
        Button::Close => close(window),
    }
}

/// Runs before Windows sees a key. True if it was one of the shortcuts.
pub fn shortcut(message: &MSG) -> bool {
    if message.message != WM_KEYDOWN || unsafe { GetKeyState(VK_CONTROL.0 as i32) } >= 0 || unsafe { GetKeyState(VK_MENU.0 as i32) } < 0 {
        return false;
    }
    let Some(window) = NOTES.with(|notes| notes.try_borrow().ok()?.iter().find(|n| n.edit == message.hwnd || n.window == message.hwnd).map(|n| n.window)) else { return false };
    let shift = unsafe { GetKeyState(VK_SHIFT.0 as i32) } < 0;
    let button = match message.wParam.0 as u8 {
        b'S' if shift => Button::SaveAs,
        b'S' => Button::Save,
        b'O' => Button::Open,
        b'W' => Button::Close,
        _ => return false,
    };
    press(window, button);
    true
}

// ---------- what it looks like ----------

fn buttons(width: f32) -> [(Rect, Button); 5] {
    let mut right = width - EDGE;
    [(Button::Close, 34.0, 2.0), (Button::Larger, 34.0, 10.0), (Button::SaveAs, 96.0, 6.0), (Button::Save, 66.0, 6.0), (Button::Open, 74.0, 0.0)].map(|(button, wide, gap)| {
        right -= wide;
        let area = rect(right, 10.0, wide, 30.0);
        right -= gap;
        (area, button)
    })
}

struct Look<'a> {
    name: &'a str,
    message: &'a str,
    modified: bool,
    pointed: Option<Button>,
    large: bool,
}

fn paint(g: &Gfx, width: f32, height: f32, look: &Look) {
    g.sheet(rect(0.0, 0.0, width, height));
    let page = rect(EDGE, HEAD, width - 2.0 * EDGE, height - HEAD - EDGE);
    g.fill(page, 10.0, tone(PAGE, 1.0));
    let all = buttons(width);
    let room = all[4].0.left - 30.0;
    let name = if look.modified { format!("{} •", look.name) } else { look.name.into() };
    g.symbol("\u{E70B}", rect(EDGE + 4.0, 10.0, 24.0, 30.0), 15.0, tone(g.light, 1.0));
    if look.message.is_empty() {
        g.text(&name, rect(EDGE + 36.0, 10.0, room - 26.0, 30.0), 14.0, 600, Align::Left, white(0.97));
    } else {
        g.text(&name, rect(EDGE + 36.0, 7.0, room - 26.0, 20.0), 14.0, 600, Align::Left, white(0.97));
        g.text(look.message, rect(EDGE + 36.0, 25.0, room - 26.0, 16.0), 11.5, 400, Align::Left, white(0.7));
    }
    for (area, button) in all {
        let pointed = look.pointed == Some(button);
        let strong = button == Button::Save && look.modified;
        let quiet = matches!(button, Button::Close | Button::Larger);
        g.fill(area, 9.0, if strong { tone(g.light, 1.0) } else { white(if pointed { 0.16 } else if quiet { 0.0 } else { 0.07 }) });
        let color = if strong { Color { r: 0.05, g: 0.06, b: 0.09, a: 1.0 } } else { white(0.95) };
        match button {
            Button::Open => g.text(t("Öppna…"), area, 13.0, 600, Align::Center, color),
            Button::Save => g.text(t("Spara"), area, 13.0, 600, Align::Center, color),
            Button::SaveAs => g.text(t("Spara som…"), area, 13.0, 600, Align::Center, color),
            Button::Larger => g.symbol(if look.large { "\u{E923}" } else { "\u{E922}" }, area, 11.0, color),
            Button::Close => g.symbol("\u{E8BB}", area, 11.0, color),
        }
    }
}

fn refresh(window: HWND) {
    _ = unsafe { InvalidateRect(Some(window), None, false) };
}

/// Every note, for example when the light changes.
pub fn refresh_all() {
    NOTES.with(|notes| notes.try_borrow().iter().for_each(|n| n.iter().for_each(|n| refresh(n.window))));
}

fn draw(window: HWND) {
    unsafe {
        let mut about = PAINTSTRUCT::default();
        let dc = BeginPaint(window, &mut about);
        let (mut client, mut place) = (RECT::default(), RECT::default());
        _ = (GetClientRect(window, &mut client), GetWindowRect(window, &mut place));
        let (zoom, large) = (scale(window), IsZoomed(window).as_bool());
        let drawn = note(window, |n| {
            let name = title(&n.path.file_name().unwrap_or_default().to_string_lossy(), n.home);
            let look = Look { name: &name, message: &n.message, modified: n.modified && !n.home, pointed: n.pointed, large };
            crate::with(|glimt| {
                glimt.sheet_at((place.left, place.top), zoom);
                let (w, h) = (client.right, client.bottom);
                glimt.g.canvas(roomy(w), roomy(h), zoom, |g| paint(g, w as f32 / zoom, h as f32 / zoom, &look), |from, _| BitBlt(dc, 0, 0, w, h, Some(from), 0, 0, SRCCOPY))
            })
        });
        _ = EndPaint(window, &about);
        if !matches!(drawn, Some(Some(_))) {
            _ = PostMessageW(Some(window), AGAIN, WPARAM(0), LPARAM(0)); // Glimt was busy
        }
    }
}

const AGAIN: u32 = WM_APP + 20;

fn button_at(window: HWND, x: i32, y: i32) -> Option<Button> {
    let (zoom, mut client) = (scale(window), RECT::default());
    _ = unsafe { GetClientRect(window, &mut client) };
    buttons(client.right as f32 / zoom).into_iter().find(|(area, _)| contains(area, x as f32 / zoom, y as f32 / zoom)).map(|b| b.1)
}

fn point_at(window: HWND, button: Option<Button>) {
    if note(window, |n| std::mem::replace(&mut n.pointed, button) != button) == Some(true) {
        refresh(window);
    }
}

/// How far the invisible frame reaches outside the screen while maximised.
fn frame(window: HWND) -> i32 {
    unsafe { if IsZoomed(window).as_bool() { GetSystemMetrics(SM_CXFRAME) + GetSystemMetrics(SM_CXPADDEDBORDER) } else { 0 } }
}

extern "system" fn on_message(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let point = (lparam.0 as i16 as i32, (lparam.0 >> 16) as i16 as i32);
    unsafe {
        match message {
            WM_NCCALCSIZE if wparam.0 != 0 => {
                // SAFETY: Windows hands over this structure with the message.
                let inside = &mut (*(lparam.0 as *mut NCCALCSIZE_PARAMS)).rgrc[0];
                let frame = frame(window);
                (inside.left, inside.top, inside.right, inside.bottom) = (inside.left + frame, inside.top + frame, inside.right - frame, inside.bottom - frame);
            }
            WM_NCHITTEST => {
                let (mut at, mut client) = (POINT { x: point.0, y: point.1 }, RECT::default());
                _ = (ScreenToClient(window, &mut at), GetClientRect(window, &mut client));
                let edge = if IsZoomed(window).as_bool() { 0 } else { (EDGE * 0.8 * scale(window)) as i32 };
                let (left, right) = (at.x < edge, at.x >= client.right - edge);
                let (top, bottom) = (at.y < edge / 2, at.y >= client.bottom - edge);
                return LRESULT(match (left, right, top, bottom) {
                    (true, _, true, _) => HTTOPLEFT,
                    (_, true, true, _) => HTTOPRIGHT,
                    (true, _, _, true) => HTBOTTOMLEFT,
                    (_, true, _, true) => HTBOTTOMRIGHT,
                    (true, ..) => HTLEFT,
                    (_, true, ..) => HTRIGHT,
                    (_, _, true, _) => HTTOP,
                    (.., true) => HTBOTTOM,
                    _ if button_at(window, at.x, at.y).is_some() => HTCLIENT,
                    _ => HTCAPTION,
                } as isize);
            }
            WM_GETMINMAXINFO => {
                DefWindowProcW(window, message, wparam, lparam);
                let zoom = scale(window);
                // SAFETY: as above.
                (*(lparam.0 as *mut MINMAXINFO)).ptMinTrackSize = POINT { x: (SMALLEST.0 * zoom) as i32, y: (SMALLEST.1 * zoom) as i32 };
            }
            WM_SIZE => {
                if let Some(edit) = note(window, |n| n.edit) {
                    let place = |units: f32| (units * scale(window)) as i32;
                    _ = MoveWindow(edit, place(EDGE + 12.0), place(HEAD + 10.0), point.0 - place(2.0 * EDGE + 16.0), point.1 - place(HEAD + EDGE + 18.0), true);
                }
                refresh(window);
            }
            WM_EXITSIZEMOVE => {
                refresh(window); // the glass shows what is behind the new place
                let mut r = RECT::default();
                if note(window, |n| n.home) == Some(true) && GetWindowRect(window, &mut r).is_ok() {
                    crate::with(|g| g.note_moved(&r));
                }
            }
            WM_ERASEBKGND => return LRESULT(1),
            WM_PAINT => draw(window),
            AGAIN => refresh(window),
            WM_NCACTIVATE => return LRESULT(1), // otherwise Windows draws its own frame
            WM_MOUSEMOVE => {
                let mut track = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: window, dwHoverTime: 0 };
                _ = TrackMouseEvent(&mut track);
                point_at(window, button_at(window, point.0, point.1));
            }
            WM_MOUSELEAVE => point_at(window, None),
            WM_LBUTTONUP => {
                if let Some(button) = button_at(window, point.0, point.1) {
                    press(window, button);
                }
            }
            WM_SETFOCUS => {
                if let Some(edit) = note(window, |n| n.edit) {
                    _ = SetFocus(Some(edit));
                }
            }
            WM_ACTIVATE if wparam.0 as u16 == 0 => {
                if let Some((edit, true)) = note(window, |n| (n.edit, n.home))
                    && is_modified(edit)
                {
                    save(window, false);
                }
            }
            WM_ACTIVATE => {
                // Someone else wrote in the file, and nothing here would be lost.
                if let Some((edit, path, saved)) = note(window, |n| (n.edit, n.path.clone(), n.saved))
                    && changed(&path) != saved && !is_modified(edit)
                    && let Some((text, format)) = std::fs::read(&path).ok().and_then(|bytes| decode(&bytes))
                {
                    set_text(edit, &text);
                    note(window, |n| (n.format, n.saved) = (format, changed(&path)));
                }
                return DefWindowProcW(window, message, wparam, lparam);
            }
            WM_COMMAND if (wparam.0 >> 16) as u32 == EN_CHANGE => {
                let modified = is_modified(HWND(lparam.0 as _));
                if note(window, |n| {
                    let news = n.modified != modified || !n.message.is_empty();
                    (n.modified, n.message) = (modified, String::new());
                    news
                }) == Some(true)
                {
                    refresh(window);
                }
            }
            WM_CLOSE => close(window),
            // Windows then says which program is holding it up, and nothing is lost.
            WM_QUERYENDSESSION => return LRESULT(unsaved().is_none() as isize),
            WM_DESTROY => _ = NOTES.with(|notes| notes.try_borrow_mut().map(|mut notes| notes.retain(|n| n.window != window))),
            _ => return DefWindowProcW(window, message, wparam, lparam),
        }
    }
    LRESULT(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saving_changes_only_the_words() {
        let sv = "Räksmörgås\nrad två\n";
        for code in [Code::Utf8, Code::Utf8Marked, Code::Utf16, Code::Utf16Swapped, Code::Ansi] {
            for windows in [true, false] {
                let format = Format { code, windows };
                let bytes = encode(sv, format);
                assert_eq!(decode(&bytes), Some((sv.into(), format)), "{format:?}");
            }
        }
        assert_eq!(encode("a\nb", NEW), b"a\r\nb");
        assert_eq!(decode(&encode("日本", Format { code: Code::Ansi, windows: true })).unwrap().0, "日本", "no question marks");
        assert_eq!(decode(b""), Some((String::new(), NEW)));
        assert!(decode(b"MZ\0\0\x01").is_none() && decode(&[0xFF, 0xFE, 1]).is_none(), "not text");
    }

    #[test]
    fn the_text_field_gives_back_what_it_got() {
        unsafe {
            LoadLibraryExW(w!("Msftedit.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).unwrap();
            let edit = CreateWindowExW(Default::default(), MSFTEDIT_CLASS, None, WS_POPUP | WINDOW_STYLE(ES_MULTILINE as u32), 0, 0, 100, 100, None, None, None, None).unwrap();
            SendMessageW(edit, EM_SETTEXTMODE, Some(WPARAM(TM_PLAINTEXT.0 as usize)), None);
            SendMessageW(edit, EM_EXLIMITTEXT, None, Some(LPARAM(i32::MAX as isize)));
            for text in ["", "a", "Räksmörgås 😀\n\n\tslut\n", r"{\rtf1 hej \b fet}", r"{\urtf1 x}", &"rad\n".repeat(60_000)] {
                set_text(edit, text);
                assert!(!is_modified(edit));
                assert!(text_of(edit) == text, "{:.40}", text_of(edit));
            }
            _ = DestroyWindow(edit);
        }
    }

    #[test]
    fn a_file_is_replaced_whole() {
        let path = std::env::temp_dir().join(format!("glimt-note-{}.txt", std::process::id()));
        write(&path, b"ett").unwrap();
        write(&path, b"tva").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"tva");
        let folder = path.parent().unwrap();
        assert!(!std::fs::read_dir(folder).unwrap().flatten().any(|f| f.file_name().to_string_lossy().contains("glimt-note") && f.path() != path), "nothing is left behind");
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn picture_of_a_note() {
        _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let mut g = Gfx::new().unwrap();
        (g.screen, g.origin) = ((1600.0, 900.0), (500.0, 200.0));
        g.load_wallpaper(&crate::sys::wallpaper_path());
        g.set_hour(16.7);
        let look = Look { name: "Inköp.txt", message: "", modified: true, pointed: Some(Button::Open), large: false };
        g.canvas(600, 440, 1.0, |g| paint(g, 600.0, 440.0, &look), |_, pixels| crate::draw::save_png(&g.images, "glimt-anteckning.png", 600, 440, pixels)).unwrap();
    }
}
