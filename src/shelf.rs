//! Files that wait in the island: they are dropped there and dragged on from there.
//! Glimt only remembers where they are. It never copies, moves or deletes one itself.

use std::sync::atomic::{AtomicBool, Ordering};

use windows::Win32::Foundation::{HWND, POINT, POINTL};
use windows::Win32::System::Com::{DVASPECT_CONTENT, FORMATETC, IDataObject, TYMED_HGLOBAL};
use windows::Win32::System::Ole::*;
use windows::Win32::System::SystemServices::MODIFIERKEYS_FLAGS;
use windows::Win32::UI::Input::KeyboardAndMouse::DragDetect;
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::GetCursorPos;
use windows::core::{HSTRING, Ref, Result, implement};

/// More than this is a folder, not a shelf.
pub const MOST: usize = 40;

/// Glimt is dragging files out of its own shelf.
static OUT: AtomicBool = AtomicBool::new(false);

pub enum Event {
    /// Files have come over the island.
    Over,
    Left,
    Dropped(Vec<String>),
}

#[implement(IDropTarget)]
struct Target(fn(Event));

const FILES: FORMATETC = FORMATETC { cfFormat: CF_HDROP.0, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_HGLOBAL.0 as u32 };

/// Never a move, because then the sender would delete the files.
fn answer(offered: DROPEFFECT) -> DROPEFFECT {
    if offered.contains(DROPEFFECT_LINK) { DROPEFFECT_LINK } else { offered & DROPEFFECT_COPY }
}

impl IDropTarget_Impl for Target_Impl {
    fn DragEnter(&self, data: Ref<IDataObject>, _: MODIFIERKEYS_FLAGS, _: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        let files = !OUT.load(Ordering::Relaxed) && data.as_ref().is_some_and(|data| unsafe { data.QueryGetData(&FILES) }.is_ok());
        // SAFETY: Windows lends the effect for the length of this call.
        unsafe { *effect = if files { answer(*effect) } else { DROPEFFECT_NONE } };
        if files {
            (self.0)(Event::Over);
        }
        Ok(())
    }

    fn DragOver(&self, _: MODIFIERKEYS_FLAGS, _: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        unsafe { *effect = if OUT.load(Ordering::Relaxed) { DROPEFFECT_NONE } else { answer(*effect) } };
        Ok(())
    }

    fn DragLeave(&self) -> Result<()> {
        (self.0)(Event::Left);
        Ok(())
    }

    fn Drop(&self, data: Ref<IDataObject>, _: MODIFIERKEYS_FLAGS, _: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        let files = data.as_ref().filter(|_| !OUT.load(Ordering::Relaxed)).map(paths).unwrap_or_default();
        unsafe { *effect = if files.is_empty() { DROPEFFECT_NONE } else { answer(*effect) } };
        (self.0)(if files.is_empty() { Event::Left } else { Event::Dropped(files) });
        Ok(())
    }
}

/// The thread must have been started with `OleInitialize`.
pub fn listen(window: HWND, tell: fn(Event)) -> Result<()> {
    let target: IDropTarget = Target(tell).into();
    unsafe { RegisterDragDrop(window, &target) }
}

/// Addresses of the files in a drag. Things without one, such as a picture from a web page, are left out.
fn paths(data: &IDataObject) -> Vec<String> {
    unsafe {
        let Ok(mut parcel) = data.GetData(&FILES) else { return vec![] };
        let files = HDROP(parcel.u.hGlobal.0);
        let count = DragQueryFileW(files, u32::MAX, None);
        let found = (0..count.min(MOST as u32))
            .map(|i| {
                let mut path = vec![0u16; DragQueryFileW(files, i, None) as usize + 1];
                let length = DragQueryFileW(files, i, Some(&mut path)) as usize;
                String::from_utf16_lossy(&path[..length])
            })
            .collect();
        ReleaseStgMedium(&mut parcel);
        found
    }
}

fn parcel(files: &[String]) -> Result<IDataObject> {
    struct Place(*mut ITEMIDLIST);
    impl Drop for Place {
        fn drop(&mut self) {
            unsafe { ILFree(Some(self.0)) }
        }
    }
    let mut places = vec![];
    for file in files {
        let mut place = std::ptr::null_mut();
        // One that has gone away does not stop the others.
        if unsafe { SHParseDisplayName(&HSTRING::from(file), None, &mut place, 0, None) }.is_ok() {
            places.push(Place(place));
        }
    }
    let list: Vec<*const ITEMIDLIST> = places.iter().map(|p| p.0 as *const _).collect();
    unsafe { SHCreateShellItemArrayFromIDLists(&list)?.BindToHandler(None, &BHID_DataObject) }
}

/// What became of the files under the pointer.
pub enum Carried {
    /// The button was let go at once.
    Clicked,
    /// They have arrived somewhere.
    Away,
    Back,
}

/// Follows the pointer with the files until the user lets go. Windows runs its own message loop meanwhile.
pub fn carry(window: HWND, files: &[String]) -> Carried {
    let mut at = POINT::default();
    unsafe {
        _ = GetCursorPos(&mut at);
        if !DragDetect(window, at).as_bool() {
            return Carried::Clicked;
        }
        OUT.store(true, Ordering::Relaxed);
        let done = parcel(files).and_then(|data| SHDoDragDrop(Some(window), &data, None, DROPEFFECT_COPY | DROPEFFECT_MOVE | DROPEFFECT_LINK));
        OUT.store(false, Ordering::Relaxed);
        if done.is_ok_and(|effect| effect != DROPEFFECT_NONE) { Carried::Away } else { Carried::Back }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    thread_local! {
        static HEARD: RefCell<Vec<String>> = const { RefCell::new(vec![]) };
    }

    /// The same calls that Windows makes when files from File Explorer are dropped on the island.
    #[test]
    fn dropped_files_arrive_and_stay_where_they_are() {
        unsafe { OleInitialize(None) }.unwrap();
        let folder = std::env::temp_dir().join("glimt-hylla-test");
        std::fs::create_dir_all(&folder).unwrap();
        let files: Vec<String> = ["en å.txt", "två.txt"].iter().map(|name| folder.join(name).to_string_lossy().into_owned()).collect();
        files.iter().for_each(|file| std::fs::write(file, "x").unwrap());
        let data = parcel(&files).unwrap();
        assert_eq!(paths(&data), files);

        let target: IDropTarget = Target(|event| {
            HEARD.with_borrow_mut(|heard| match event {
                Event::Over => heard.push("over".into()),
                Event::Left => heard.push("left".into()),
                Event::Dropped(files) => heard.extend(files),
            })
        })
        .into();
        let mut effect = DROPEFFECT_COPY | DROPEFFECT_MOVE;
        unsafe {
            target.DragEnter(&data, Default::default(), POINTL::default(), &mut effect).unwrap();
            assert!(effect == DROPEFFECT_COPY, "never a move");
            target.Drop(&data, Default::default(), POINTL::default(), &mut effect).unwrap();
            OUT.store(true, Ordering::Relaxed);
            target.DragEnter(&data, Default::default(), POINTL::default(), &mut effect).unwrap();
            OUT.store(false, Ordering::Relaxed);
        }
        assert!(effect == DROPEFFECT_NONE, "not from the shelf to the shelf");
        assert_eq!(HEARD.take(), ["over".to_string(), files[0].clone(), files[1].clone()]);
        assert!(files.iter().all(|file| std::path::Path::new(file).exists()));
        assert!(parcel(&[folder.join("borta").to_string_lossy().into_owned()]).is_err());
        files.iter().for_each(|file| std::fs::remove_file(file).unwrap());
        std::fs::remove_dir(folder).unwrap();
    }
}
