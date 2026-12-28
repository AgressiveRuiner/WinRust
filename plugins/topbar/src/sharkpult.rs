//! topbar: SharkPult, a program that looks after a Razer headset. While it runs, its panel opens in place of Windows'
//! volume mixer and it tells the headset's battery, which Windows does not know over the 2.4 GHz dongle.

use super::*;
use windows_sys::Win32::System::Threading::GetCurrentProcessId;
use windows_sys::Win32::UI::WindowsAndMessaging::AllowSetForegroundWindow;

const HEADSET: &str = "BlackShark V3 Pro";

fn window() -> Option<HWND> {
    let w = unsafe { FindWindowW(wide("SharkPultOsd").as_ptr(), null()) };
    (!w.is_null()).then_some(w)
}

/// Asks SharkPult for its panel at the pointer; false when it does not run.
pub(crate) unsafe fn panel() -> bool {
    let Some(w) = window() else { return false };
    let msg = RegisterWindowMessageW(wide("SharkPultPanel").as_ptr());
    let mut pt: POINT = zeroed();
    let mut pid = 0;
    GetWindowThreadProcessId(w, &mut pid);
    if msg == 0 || pid == 0 || pid == GetCurrentProcessId() || GetCursorPos(&mut pt) == 0 {
        return false;
    }
    AllowSetForegroundWindow(pid);
    PostMessageW(w, msg, pt.x as isize as usize, pt.y as isize) != 0
}

/// The property holds the level plus one; 0, or no property, is "not known".
fn level(prop: usize) -> Option<u8> {
    (1..=101).contains(&prop).then(|| (prop - 1) as u8)
}

/// Puts the headset's level from SharkPult among `devs`, in place of the one Bluetooth tells.
pub(crate) fn add_to(devs: &mut Vec<devbat::Dev>) {
    let prop = window().map_or(0, |w| unsafe { GetPropW(w, wide("SharkPultBattery").as_ptr()) } as usize);
    if let Some(pct) = level(prop) {
        merge(devs, pct);
    }
}

fn merge(devs: &mut Vec<devbat::Dev>, pct: u8) {
    devs.retain(|d| !d.name.contains("BlackShark"));
    devs.push(devbat::Dev { name: HEADSET.into(), pct, glyph: "\u{E7F6}" });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_level_is_one_less_than_the_property() {
        assert_eq!([0, 1, 24, 101, 102, usize::MAX].map(level), [None, Some(0), Some(23), Some(100), None, None]);
    }

    #[test]
    fn the_headset_is_listed_once() {
        let dev = |name: &str| devbat::Dev { name: name.into(), pct: 50, glyph: "" };
        let mut v = vec![dev("Razer BlackShark V3 Pro"), dev("DualSense")];
        merge(&mut v, 23);
        assert_eq!(v.iter().map(|d| (d.name.as_str(), d.pct)).collect::<Vec<_>>(), [("DualSense", 50), (HEADSET, 23)]);
    }
}
