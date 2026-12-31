//! The right click on Explorer's desktop, taken before Explorer sees it. Nothing is put into Explorer: a low-level mouse hook
//! on a thread of its own swallows the click and tells the menu's window where it was. Moves pass at once.
//! A right drag stays Explorer's: once the pointer leaves the spot with the button down, the press is handed on to it.
//! Shift + right click is Windows' own menu, and so is every click the menu's window does not get to.
use super::*;
use std::{cell::Cell, sync::atomic::{AtomicBool, AtomicIsize, AtomicU32}};
use windows_sys::Win32::{System::Threading::{GetCurrentThread, GetCurrentThreadId, SetThreadPriority}, UI::Input::KeyboardAndMouse::*};

/// Marks the input we send ourselves, so that the hook lets it through.
const OURS: usize = 0x5258_444D;

static OWNER: AtomicIsize = AtomicIsize::new(0);
static THREAD: AtomicU32 = AtomicU32::new(0);
/// A click was sent to the window and not taken up yet: it is busy or hangs, so the next one is Explorer's.
static WAITING: AtomicBool = AtomicBool::new(false);
/// A menu of ours is up. Windows closes it by a click elsewhere only when its owner got to the front, which can fail.
static MENU: AtomicBool = AtomicBool::new(false);

thread_local! { static DOWN: Cell<Option<(i32, i32)>> = const { Cell::new(None) }; }

#[derive(Debug, PartialEq, Eq)]
enum Act { Pass, Swallow, Open(i32, i32), HandOn }

/// What to do with one mouse message. `down`: where a swallowed press was; `take`: whether a press here is ours. Pure.
fn decide(msg: u32, at: (i32, i32), slack: (i32, i32), down: &mut Option<(i32, i32)>, take: impl FnOnce() -> bool) -> Act {
    match (msg, *down) {
        (WM_RBUTTONDOWN, _) => {
            *down = take().then_some(at);
            if down.is_some() { Act::Swallow } else { Act::Pass }
        }
        (WM_MOUSEMOVE, Some(p)) if (at.0 - p.0).abs() > slack.0 || (at.1 - p.1).abs() > slack.1 => { *down = None; Act::HandOn }
        (WM_RBUTTONUP, Some(p)) => { *down = None; Act::Open(p.0, p.1) }
        _ => Act::Pass,
    }
}

/// Whether the desktop itself lies under the point: the icon list, or the view behind hidden icons.
unsafe fn on_desktop(p: POINT) -> bool { unsafe {
    let h = WindowFromPoint(p);
    matches!(class_of(h).as_str(), "SysListView32" | "SHELLDLL_DefView") && is_desktop(GetAncestor(h, GA_ROOT))
} }

unsafe extern "system" fn hook(n: i32, wp: WPARAM, lp: LPARAM) -> LRESULT { unsafe {
    let msg = wp as u32;
    if n >= 0 && MENU.load(Relaxed) && matches!(msg, WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN) {
        let e = &*(lp as *const MSLLHOOKSTRUCT);
        if class_of(WindowFromPoint(e.pt)) != "#32768" { close_menus(OWNER.load(Relaxed) as HWND); }
    }
    if n >= 0 && (msg == WM_RBUTTONDOWN || DOWN.get().is_some()) {
        let e = &*(lp as *const MSLLHOOKSTRUCT);
        if e.dwExtraInfo != OURS {
            let slack = (GetSystemMetrics(SM_CXDRAG), GetSystemMetrics(SM_CYDRAG));
            let mut down = DOWN.get();
            let act = decide(msg, (e.pt.x, e.pt.y), slack, &mut down, || !WAITING.load(Relaxed) && GetAsyncKeyState(VK_SHIFT as i32) >= 0 && on_desktop(e.pt));
            DOWN.set(down);
            match act {
                Act::Pass => {}
                Act::Swallow => return 1,
                Act::HandOn => send(&[MOUSEEVENTF_RIGHTDOWN]),
                Act::Open(x, y) => {
                    WAITING.store(true, Relaxed);
                    if PostMessageW(OWNER.load(Relaxed) as HWND, WM_OPEN, x as isize as usize, y as isize) == 0 { WAITING.store(false, Relaxed); }
                    return 1;
                }
            }
        }
    }
    CallNextHookEx(ptr::null_mut(), n, wp, lp)
} }

unsafe fn send(buttons: &[u32]) {
    let input: Vec<INPUT> = buttons.iter().map(|&b| INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi: MOUSEINPUT { dx: 0, dy: 0, mouseData: 0, dwFlags: b, time: 0, dwExtraInfo: OURS } } }).collect();
    unsafe { SendInput(input.len() as u32, input.as_ptr(), size_of::<INPUT>() as i32) };
}

pub(super) fn menu_up(on: bool) { MENU.store(on, Relaxed); }

/// The window took the click up.
pub(super) fn taken() { WAITING.store(false, Relaxed); }

/// Windows' own menu after all: the click is made again at the pointer.
pub(super) fn give_back() { unsafe { send(&[MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP]) } }

pub(super) fn start(owner: HWND) {
    OWNER.store(owner as isize, Relaxed);
    std::thread::spawn(|| unsafe {
        SetThreadPriority(GetCurrentThread(), 15); // THREAD_PRIORITY_TIME_CRITICAL: the pointer never waits for the menu
        THREAD.store(GetCurrentThreadId(), Relaxed);
        let hk = SetWindowsHookExW(WH_MOUSE_LL, Some(hook), GetModuleHandleW(ptr::null()), 0);
        let mut msg: MSG = std::mem::zeroed();
        while winrust_common::msg::next(&mut msg) {}
        if !hk.is_null() { UnhookWindowsHookEx(hk); }
    });
}

pub(super) fn stop() { unsafe { PostThreadMessageW(THREAD.load(Relaxed), WM_QUIT, 0, 0); } }

#[cfg(test)]
mod tests {
    use super::*;
    const SLACK: (i32, i32) = (4, 4);

    #[test]
    fn a_click_on_the_desktop_opens_where_it_was_pressed() {
        let mut down = None;
        assert_eq!(decide(WM_RBUTTONDOWN, (10, 20), SLACK, &mut down, || true), Act::Swallow);
        assert_eq!(decide(WM_MOUSEMOVE, (12, 21), SLACK, &mut down, || true), Act::Pass);
        assert_eq!(decide(WM_RBUTTONUP, (12, 21), SLACK, &mut down, || true), Act::Open(10, 20));
        assert_eq!(down, None);
        assert_eq!(decide(WM_RBUTTONUP, (12, 21), SLACK, &mut down, || true), Act::Pass);
    }

    #[test]
    fn a_drag_and_other_windows_stay_as_they_are() {
        let mut down = None;
        assert_eq!(decide(WM_RBUTTONDOWN, (10, 20), SLACK, &mut down, || false), Act::Pass);
        assert_eq!(decide(WM_RBUTTONUP, (10, 20), SLACK, &mut down, || true), Act::Pass);
        decide(WM_RBUTTONDOWN, (10, 20), SLACK, &mut down, || true);
        assert_eq!(decide(WM_MOUSEMOVE, (15, 20), SLACK, &mut down, || true), Act::HandOn);
        assert_eq!(decide(WM_RBUTTONUP, (40, 20), SLACK, &mut down, || true), Act::Pass); // Explorer has the press by now
    }
}
