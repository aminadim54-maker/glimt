//! The brightness of the screen that the dock is on.
//! Screens of their own listen over the cable of the picture, and the built-in one of a laptop through its driver.
//! Either may take a tenth of a second to answer, so never ask from the thread that draws.

use windows::Win32::{
    Devices::Display::*,
    Foundation::{CloseHandle, HANDLE, POINT},
    Graphics::Gdi::{MONITOR_DEFAULTTOPRIMARY, MonitorFromPoint},
    Storage::FileSystem::{CreateFileW, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING},
    System::IO::DeviceIoControl,
};
use windows::core::w;

/// From 0 to 1, or None for a screen that does not let the computer decide.
pub fn read() -> Option<f32> {
    cable(None).or_else(|| built_in(None))
}

pub fn write(level: f32) {
    if cable(Some(level)).is_none() {
        built_in(Some(level));
    }
}

/// The brightness over the cable, after it has been set to `level`.
fn cable(level: Option<f32>) -> Option<f32> {
    unsafe {
        let monitor = MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY);
        let mut count = 0;
        GetNumberOfPhysicalMonitorsFromHMONITOR(monitor, &mut count).ok()?;
        let mut screens = vec![PHYSICAL_MONITOR::default(); count as usize];
        GetPhysicalMonitorsFromHMONITOR(monitor, &mut screens).ok()?;
        let found = screens.iter().find_map(|screen| {
            let (handle, mut low, mut now, mut high) = (screen.hPhysicalMonitor, 0, 0, 0);
            if GetMonitorBrightness(handle, &mut low, &mut now, &mut high) == 0 || high <= low {
                return None;
            }
            let range = (high - low) as f32;
            let Some(level) = level else { return Some((now.saturating_sub(low) as f32 / range).min(1.0)) };
            (SetMonitorBrightness(handle, low + (level.clamp(0.0, 1.0) * range).round() as u32) != 0).then_some(level)
        });
        _ = DestroyPhysicalMonitors(&screens);
        found
    }
}

/// The same for the screen of a laptop, which only knows some steps.
fn built_in(level: Option<f32>) -> Option<f32> {
    unsafe {
        let screen = CreateFileW(w!(r"\\.\LCD"), 0x8000_0000 | 0x4000_0000, FILE_SHARE_READ | FILE_SHARE_WRITE, None, OPEN_EXISTING, FILE_FLAGS_AND_ATTRIBUTES(0), None).ok()?;
        let answer = steps(screen).and_then(|steps| {
            let (low, high) = (*steps.iter().min()? as f32, *steps.iter().max()? as f32);
            let mut now = DISPLAY_BRIGHTNESS::default();
            let size = size_of::<DISPLAY_BRIGHTNESS>() as u32;
            let Some(level) = level else {
                DeviceIoControl(screen, IOCTL_VIDEO_QUERY_DISPLAY_BRIGHTNESS, None, 0, Some(&mut now as *mut _ as _), size, Some(&mut 0), None).ok()?;
                let value = if now.ucDisplayPolicy == 2 { now.ucDCBrightness } else { now.ucACBrightness }; // 2 is on battery
                return (high > low).then(|| ((value as f32 - low) / (high - low)).clamp(0.0, 1.0));
            };
            let step = nearest(&steps, low + level.clamp(0.0, 1.0) * (high - low))?;
            now = DISPLAY_BRIGHTNESS { ucDisplayPolicy: 3, ucACBrightness: step, ucDCBrightness: step }; // both on battery and not
            DeviceIoControl(screen, IOCTL_VIDEO_SET_DISPLAY_BRIGHTNESS, Some(&now as *const _ as _), size, None, 0, Some(&mut 0), None).ok()?;
            Some(level)
        });
        _ = CloseHandle(screen);
        answer
    }
}

unsafe fn steps(screen: HANDLE) -> Option<Vec<u8>> {
    let (mut steps, mut count) = (vec![0u8; 256], 0);
    unsafe { DeviceIoControl(screen, IOCTL_VIDEO_QUERY_SUPPORTED_BRIGHTNESS, None, 0, Some(steps.as_mut_ptr() as _), 256, Some(&mut count), None) }.ok()?;
    steps.truncate(count as usize);
    (steps.len() > 1).then_some(steps)
}

fn nearest(steps: &[u8], wanted: f32) -> Option<u8> {
    steps.iter().copied().min_by(|a, b| (*a as f32 - wanted).abs().total_cmp(&(*b as f32 - wanted).abs()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_laptop_gets_the_nearest_step() {
        assert_eq!((nearest(&[0, 25, 50, 100], 30.0), nearest(&[10, 20], 99.0), nearest(&[], 5.0)), (Some(25), Some(20), None));
    }

    /// Asks the real screen, and gives it back what it said.
    #[test]
    #[ignore]
    fn what_the_screen_says() {
        for (name, ask) in [("cable", cable as fn(Option<f32>) -> Option<f32>), ("built in", built_in)] {
            let began = std::time::Instant::now();
            let level = ask(None);
            println!("{name}: {level:?} after {:?}", began.elapsed());
            // The same again, so nothing is seen.
            if let Some(level) = level {
                assert_eq!((ask(Some(level)), ask(None)), (Some(level), Some(level)));
            }
        }
    }
}
