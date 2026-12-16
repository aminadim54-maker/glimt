//! Finds and removes preinstalled apps, for the current user only. What may be removed is decided by the list in `logic`.

use std::sync::{Arc, Mutex};
use windows::ApplicationModel::PackageSignatureKind;
use windows::Management::Deployment::PackageManager;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;
use windows::core::{HSTRING, Result};

use crate::lang::{fill, t};
use crate::logic::{UNWANTED, unwanted};

#[derive(Clone, PartialEq, Debug)]
pub struct Package {
    /// Place in the list, the most unnecessary first.
    pub order: usize,
    pub name: &'static str,
    pub loss: &'static str,
    /// Identifies exactly one version of one app.
    pub full_name: String,
}

#[derive(Default)]
pub struct Report {
    pub found: Vec<Package>,
    /// What happened, for the user. Empty after a plain look.
    pub message: String,
}

pub type Shared = Arc<Mutex<Report>>;

/// Removes the given apps, looks at what is left and then posts `message` to `window`.
pub fn start(window: HWND, message: u32, shared: Shared, remove: Vec<Package>) {
    let window = window.0 as isize;
    std::thread::spawn(move || {
        _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let results: Vec<_> = remove.into_iter().map(|app| (self::remove(&app.full_name), app)).collect();
        *shared.lock().unwrap() = match find() {
            Ok(found) => Report { message: summary(&results, &found), found },
            Err(error) => Report { found: vec![], message: fill("Kunde inte läsa listan över appar: {}", error.message()) },
        };
        _ = unsafe { PostMessageW(Some(HWND(window as _)), message, WPARAM(0), LPARAM(0)) };
    });
}

fn find() -> Result<Vec<Package>> {
    let mut found = vec![];
    for package in PackageManager::new()?.FindPackagesByUserSecurityId(&HSTRING::new())? {
        let id = package.Id()?;
        if package.IsFramework()? || package.SignatureKind()? == PackageSignatureKind::System {
            continue;
        }
        if let Some(order) = unwanted(&id.Name()?.to_string_lossy()) {
            let (_, name, loss) = UNWANTED[order];
            found.push(Package { order, name, loss, full_name: id.FullName()?.to_string_lossy() });
        }
    }
    found.sort_by_key(|p| p.order);
    Ok(found)
}

fn remove(full_name: &str) -> Result<()> {
    PackageManager::new()?.RemovePackageAsync(&HSTRING::from(full_name))?.join()?.ExtendedErrorCode()?.ok()
}

/// Only what is really gone counts as removed, whatever Windows answered.
fn summary(results: &[(Result<()>, Package)], left: &[Package]) -> String {
    let (failed, removed): (Vec<_>, Vec<_>) = results.iter().partition(|(result, app)| result.is_err() || left.iter().any(|l| l.full_name == app.full_name));
    let mut parts = vec![];
    if !removed.is_empty() {
        parts.push(fill("{} borttagna.", removed.len()));
    }
    if let Some((result, app)) = failed.first() {
        let reason = result.as_ref().err().map(|e| e.message()).unwrap_or_default();
        let reason = reason.lines().next().unwrap_or_default();
        let others = if failed.len() > 1 { fill(" och {} till", failed.len() - 1) } else { String::new() };
        parts.push(format!("{}{others}. {reason}", fill("Kunde inte ta bort {}", t(app.name))));
    }
    parts.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::Foundation::E_FAIL;

    #[test]
    fn finding_works_and_a_failed_removal_is_reported() {
        _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        find().unwrap();
        assert!(remove("Glimt.FinnsInte_1.0.0.0_x64__8wekyb3d8bbwe").is_err());
    }

    #[test]
    fn only_what_is_gone_counts_as_removed() {
        let app = |name: &'static str| Package { order: 0, name, loss: "", full_name: name.into() };
        assert_eq!(summary(&[], &[app("A")]), "");
        assert_eq!(summary(&[(Ok(()), app("A")), (Ok(()), app("B"))], &[app("C")]), "2 removed.");
        assert!(summary(&[(Ok(()), app("A"))], &[app("A")]).starts_with("Could not remove A."), "Windows said yes but it is still there");
        assert!(summary(&[(Ok(()), app("A")), (Err(E_FAIL.into()), app("B")), (Err(E_FAIL.into()), app("C"))], &[]).starts_with("1 removed. Could not remove B and 1 more."));
    }
}
