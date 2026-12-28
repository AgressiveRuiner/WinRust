//! topbar: the floating dock stretches into a full-width bar while a window fills the work area above it, so no strip
//! of wallpaper is left around the dock (Opt::DockFill, for "Windows stop above the floating dock").
//!
//! Only the bar's own width and gap change: the work area stays as it is, so the windows are not resized a second time.

use super::*;

pub(crate) const FILL_TIMER: usize = 62;
const FILL_MS: f32 = 340.0; // out to the screen's edges
const REST_MS: f32 = 260.0; // back into a dock

#[derive(Clone, Copy, Debug, PartialEq)]
struct Run {
    t0: u64,
    from: f32,
    to: f32,
}

impl Run {
    /// Quick at the start and soft at the end, also when it turns back half way: a shorter way takes less time.
    fn at(self, now: u64) -> f32 {
        let way = self.to - self.from;
        let ms = way.abs().sqrt() * if way > 0.0 { FILL_MS } else { REST_MS };
        let t = now.saturating_sub(self.t0) as f32 / ms.max(1.0);
        if t >= 1.0 {
            return self.to;
        }
        self.from + way * (1.0 - (1.0 - t).powi(3))
    }
}

thread_local! {
    static FILL: Cell<f32> = const { Cell::new(0.0) }; // 0 = a floating dock, 1 = a full-width bar
    static RUN: Cell<Option<Run>> = const { Cell::new(None) };
}

/// The option is on and has something to fill: a dock that keeps its own strip of the screen.
pub(crate) fn enabled() -> bool {
    dock() && !mac_dock() && !i18n::style::autohide() && opt(Opt::DockSpace) != 0 && opt(Opt::DockFill) != 0
}

/// How far the dock is stretched now.
pub(crate) fn amount() -> f32 {
    FILL.get()
}

/// The dock has reached the screen's edges: its corners are square there, and round all the way to it.
pub(crate) fn full() -> bool {
    FILL.get() >= 1.0
}

/// The dock is stretched, or on its way.
pub(crate) fn stretched() -> bool {
    FILL.get() > 0.0
}

/// A length on its way from the dock's to the full bar's.
pub(crate) fn between(rest: i32, full: i32, t: f32) -> i32 {
    rest + ((full - rest) as f32 * t).round() as i32
}

/// A window that leaves only the bar's strip free under it: maximized, or snapped to the bottom of the work area.
/// `frame` is what is seen of it, without the invisible resize border.
fn fills(zoomed: bool, frame: [i32; 4], work: [i32; 4]) -> bool {
    zoomed || (frame[3] - work[3]).abs() <= 2
}

unsafe fn window_fills(w: HWND, work: [i32; 4]) -> bool {
    let mut r: RECT = zeroed();
    if DwmGetWindowAttribute(w, 9, &mut r as *mut RECT as _, size_of::<RECT>() as u32) != 0 { // DWMWA_EXTENDED_FRAME_BOUNDS
        GetWindowRect(w, &mut r);
    }
    fills(IsZoomed(w) != 0, [r.left, r.top, r.right, r.bottom], work)
}

/// Looks at the windows on the bar's monitor and starts the dock on its way when that changes what it should be.
pub(crate) unsafe fn update(hwnd: HWND) {
    let on = enabled() && {
        let (l, t, r, b) = placement::BAR_WORK.get();
        let mon = crate::barmon::hmon();
        fullscreen::windows_in_front().any(|w| MonitorFromWindow(w, MONITOR_DEFAULTTONEAREST) == mon && window_fills(w, [l, t, r, b]))
    };
    let to = if on { 1.0 } else { 0.0 };
    if RUN.get().map_or(FILL.get(), |r| r.to) == to {
        return;
    }
    RUN.set(Some(Run { t0: now_ms(), from: FILL.get(), to }));
    step(hwnd);
}

/// One frame of the stretch.
pub(crate) unsafe fn step(hwnd: HWND) {
    KillTimer(hwnd, FILL_TIMER);
    let Some(run) = RUN.get() else { return };
    let p = if winrust_common::motion::enabled() && IsWindowVisible(hwnd) != 0 { run.at(now_ms()) } else { run.to };
    let was = bar_x_w();
    FILL.set(p);
    if p == run.to {
        RUN.set(None);
    }
    let (x, w) = bar_x_w();
    // the buttons glide to their slots inside the bar: its left edge has moved, they stay where they are on the screen
    SLIDE.with_borrow_mut(|s| s.iter_mut().for_each(|e| e.1 += (was.0 - x) as f32));
    placement::corners(hwnd, w);
    SetWindowPos(hwnd, null_mut(), x, bar_y(), w, bar_h(), SWP_NOACTIVATE | SWP_NOZORDER | SWP_NOCOPYBITS);
    RedrawWindow(hwnd, null(), null_mut(), RDW_INVALIDATE | RDW_UPDATENOW);
    if p != run.to {
        winrust_common::frames::next(hwnd, FILL_TIMER);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WORK: [i32; 4] = [0, 0, 1920, 1140];

    #[test]
    fn maximized_and_snapped_windows_fill_the_screen_and_others_do_not() {
        assert!(fills(true, [-8, -8, 1928, 1148], WORK));
        assert!(fills(false, [0, 0, 960, 1140], WORK)); // the left half
        assert!(fills(false, [960, 570, 1920, 1140], WORK)); // the bottom right quarter
        assert!(!fills(false, [0, 0, 960, 570], WORK)); // the top left one
        assert!(!fills(false, [200, 100, 1200, 900], WORK));
        assert!(!fills(false, [0, 0, 1920, 1200], WORK)); // full screen has its own rule
    }

    #[test]
    fn the_stretch_turns_back_from_where_it_is() {
        let run = Run { t0: 1000, from: 0.0, to: 1.0 };
        assert_eq!(run.at(1000), 0.0);
        assert!(run.at(1170) > 0.8, "most of the way in the first half of the time");
        assert_eq!(run.at(1340), 1.0);
        let back = Run { t0: 2000, from: 0.5, to: 0.0 };
        assert_eq!(back.at(2000), 0.5);
        assert!((0.0..0.25).contains(&back.at(2092)));
        assert_eq!(back.at(2190), 0.0);
    }

    #[test]
    fn a_length_ends_exactly_at_both_ends() {
        assert_eq!((between(1152, 1920, 0.0), between(1152, 1920, 1.0), between(10, 0, 1.0)), (1152, 1920, 0));
    }
}
