//! topbar: Windows' own volume and brightness flyout stays away while the island answers those keys, or both would show.
//! Explorer keeps one small untitled window for it and shows it again at every change. Given an empty region it draws
//! nothing and takes no clicks, and Explorer never resets the region. Undocumented: if an update of Windows changes the
//! window, `is_osd` no longer knows it and the flyout is back.

use super::*;

const CLASS: &str = "XamlExplorerHostIslandWindow";
const EMPTY: i32 = 1; // NULLREGION

fn wanted() -> bool {
    island::hud_on() && opt(Opt::WindowsOsd) == 0
}

/// Whether a window of that class at `w` (left, top, right, bottom) on the monitor `m` is the flyout: a small pill in the
/// middle above the bottom edge. Alt+Tab, Task View and the snap layouts are windows of the same class.
fn is_osd(w: [i32; 4], m: [i32; 4], scale: f32) -> bool {
    let (width, height) = ((w[2] - w[0]) as f32 / scale, (w[3] - w[1]) as f32 / scale);
    let off_centre = ((w[0] + w[2]) - (m[0] + m[2])).abs() as f32 / 2.0 / scale;
    (80.0..=420.0).contains(&width) && (24.0..=130.0).contains(&height) && off_centre <= 24.0
        && w[1] >= m[1] + (m[3] - m[1]) * 2 / 3 && w[3] <= m[3]
}

unsafe fn check(w: HWND) {
    let mut r: RECT = zeroed();
    let mut mi: MONITORINFO = zeroed();
    mi.cbSize = size_of::<MONITORINFO>() as u32;
    if GetWindowRect(w, &mut r) == 0 || GetMonitorInfoW(MonitorFromWindow(w, MONITOR_DEFAULTTONEAREST), &mut mi) == 0 {
        return;
    }
    let m = mi.rcMonitor;
    let scale = windows_sys::Win32::UI::HiDpi::GetDpiForWindow(w).max(96) as f32 / 96.0;
    let osd = GetWindowTextLengthW(w) == 0 && is_osd([r.left, r.top, r.right, r.bottom], [m.left, m.top, m.right, m.bottom], scale);
    let mut b: RECT = zeroed();
    let emptied = GetWindowRgnBox(w, &mut b) == EMPTY;
    if osd && wanted() {
        if !emptied {
            let none = CreateRectRgn(0, 0, 0, 0);
            if SetWindowRgn(w, none, 1) == 0 {
                DeleteObject(none);
            }
        }
    } else if emptied && (IsWindowVisible(w) != 0 || !wanted()) {
        // ours from before: switched off, or Explorer uses the window for something else now (hidden, its place tells nothing)
        SetWindowRgn(w, null_mut(), 1);
    }
}

/// From `win_event`: a window was shown.
pub(crate) unsafe fn shown(w: HWND) {
    let mut class = [0u16; 40];
    let n = GetClassNameW(w, class.as_mut_ptr(), 40).max(0) as usize;
    if String::from_utf16_lossy(&class[..n]) == CLASS {
        check(w);
    }
}

unsafe fn each(f: unsafe fn(HWND)) {
    let class = wide(CLASS);
    let mut w = null_mut();
    for _ in 0..64 {
        w = FindWindowExW(null_mut(), w, class.as_ptr(), null());
        if w.is_null() {
            break;
        }
        f(w);
    }
}

/// Looks at the windows there are: at the start, after a setting changed, and when the island answers a key.
pub(crate) unsafe fn sync() {
    each(check);
}

/// The bar ends: Windows' flyout is back.
pub(crate) unsafe fn give_back() {
    each(|w| {
        let mut b: RECT = zeroed();
        if GetWindowRgnBox(w, &mut b) == EMPTY {
            SetWindowRgn(w, null_mut(), 1);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_pill_above_the_bottom_edge_is_the_flyout() {
        let screen = [0, 0, 1920, 1200];
        assert!(is_osd([840, 1064, 1080, 1123], screen, 1.25)); // as seen on a 1920x1200 screen at 125 %
        assert!(!is_osd([0, 0, 1920, 1200], screen, 1.25)); // Alt+Tab, Task View
        assert!(!is_osd([760, 0, 1160, 110], screen, 1.25)); // the snap bar at the top edge
        assert!(!is_osd([1500, 1000, 1800, 1100], screen, 1.25)); // the snap layouts by a maximize button
        assert!(!is_osd([840, 700, 1080, 1000], screen, 1.25)); // too high for a pill
        assert!(is_osd([-1080, 1064, -840, 1123], [-1920, 0, 0, 1200], 1.25)); // a monitor to the left
    }
}
