//! rust-explorer --desk-menu: WinRust's menu on the desktop that Explorer keeps (NativeDesktop, docs/native-desktop.md).
//! The right click is caught by `hook.rs`, the icons are asked for and told what to do through Explorer's own interfaces
//! (`view.rs`), and the menus are `menu/`'s: `background.rs` on empty space, `items.rs` on icons. Nothing runs inside Explorer.
//! A process of its own, kept alive by `--folders`: when it ends, for whatever reason, Windows' menu is simply back.
//! `%APPDATA%\WinRust\desktop-menu-windows.txt` switches it off; Shift + right click is Windows' menu at any time.
use super::*;

mod background;
mod hook;
mod items;
mod view;
use view::View;

const CLASS: &str = "RxDeskMenu";
/// hook.rs: a right click at (wp, lp).
const WM_OPEN: u32 = WM_APP + 60;
/// The hot keys while the desktop is in front: the menu key and Shift+F10.
const KEYS: [(i32, u32, u32); 2] = [(1, 0, 0x5D), (2, 4, 0x79)];

static ACTIVE: AtomicBool = AtomicBool::new(false);
thread_local! {
    static OPEN: std::cell::Cell<bool> = const { std::cell::Cell::new(false) }; // a menu of ours is up
    static NEXT: std::cell::Cell<Option<Spot>> = const { std::cell::Cell::new(None) }; // the click that closed it
}

#[derive(Clone, Copy)]
enum Spot { Mouse(POINT), Keyboard }

/// This is the desktop menu's process.
pub(crate) fn active() -> bool { ACTIVE.load(Relaxed) }

fn off_marker() -> PathBuf { desktop::icons_marker().with_file_name("desktop-menu-windows.txt") }

fn class_of(h: HWND) -> String {
    let mut c = [0u16; 32];
    let n = unsafe { GetClassNameW(h, c.as_mut_ptr(), c.len() as i32) }.max(0) as usize;
    String::from_utf16_lossy(&c[..n])
}

/// Explorer's desktop window (our own desktop has the class Progman too, but then this process does not run).
fn is_desktop(root: HWND) -> bool { !root.is_null() && matches!(class_of(root).as_str(), "Progman" | "WorkerW") }

fn find() -> HWND { unsafe { FindWindowW(w(CLASS).as_ptr(), ptr::null()) } }

/// Ends the running one in order (`--folders` ends, or `--desk-menu stop`).
pub(crate) fn stop() {
    let h = find();
    if !h.is_null() { unsafe { close_menus(h); PostMessageW(h, WM_CLOSE, 0, 0); } }
}

/// Closes whatever menu `h`'s process has up. The shell's own menu ("Show more options", the Recycle Bin) belongs to a window
/// of another thread, and `h`'s thread waits for that one and reads nothing meanwhile: it has to be told by itself.
unsafe fn close_menus(h: HWND) { unsafe {
    let (mut pid, mut shell) = (0, ptr::null_mut());
    GetWindowThreadProcessId(h, &mut pid);
    let class = w("RxShellMenuHost");
    loop {
        shell = FindWindowExW(ptr::null_mut(), shell, class.as_ptr(), ptr::null());
        if shell.is_null() { break; }
        let mut of = 0;
        GetWindowThreadProcessId(shell, &mut of);
        if of == pid { PostMessageW(shell, WM_CANCELMODE, 0, 0); }
    }
    PostMessageW(h, WM_CANCELMODE, 0, 0);
} }

pub(crate) fn run() {
    if winrust_common::launch::args().nth(2).as_deref() == Some("stop") { return stop(); }
    if off_marker().exists() || !find().is_null() { return; }
    ACTIVE.store(true, Relaxed);
    DESKTOP.store(true, Relaxed); // selections may span the user's and the public desktop, dialogs have no owner
    sh::init();
    unsafe {
        ui::init_scale();
        ui::gdiplus_start();
        ui::dark_mode();
        let (cls, inst) = (w(CLASS), GetModuleHandleW(ptr::null()));
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: inst, lpszClassName: cls.as_ptr(), ..std::mem::zeroed() });
        let h = CreateWindowExW(WS_EX_TOOLWINDOW, cls.as_ptr(), ptr::null(), WS_POPUP, 0, 0, 0, 0, 0 as _, 0 as _, inst, ptr::null());
        if h.is_null() { return; }
        SetWinEventHook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, ptr::null_mut(), Some(front_changed), 0, 0, WINEVENT_OUTOFCONTEXT);
        watch_keys(h, GetForegroundWindow());
        hook::start(h);
        let mut msg: MSG = std::mem::zeroed();
        while winrust_common::msg::next(&mut msg) {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        hook::stop();
    }
}

use windows_sys::Win32::UI::{Accessibility::{HWINEVENTHOOK, SetWinEventHook}, Input::KeyboardAndMouse::{RegisterHotKey, UnregisterHotKey}};

unsafe extern "system" fn front_changed(_: HWINEVENTHOOK, _: u32, front: HWND, _: i32, _: i32, _: u32, _: u32) { unsafe { watch_keys(find(), front) } }

/// The menu keys are ours only while the desktop is in front.
unsafe fn watch_keys(h: HWND, front: HWND) {
    let on = is_desktop(front);
    for (id, mods, vk) in KEYS { unsafe { if on { RegisterHotKey(h, id, mods, vk); } else { UnregisterHotKey(h, id); } } }
}

unsafe extern "system" fn proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT { unsafe {
    if m == winrust_common::style::msg() { winrust_common::style::reload(); ui::dark_mode(); return 0; }
    match m {
        WM_OPEN => { hook::taken(); ask(h, Spot::Mouse(POINT { x: wp as i32, y: lp as i32 })); 0 }
        WM_HOTKEY => { ask(h, Spot::Keyboard); 0 }
        WM_DRAWITEM | WM_MEASUREITEM if menu::message(h, m, lp) => 1,
        WM_JOB => {
            if let Some(e) = wm::JOB.take(wp).err { warn(h, &e); }
            0
        }
        WM_DESTROY => { PostQuitMessage(0); 0 }
        _ => DefWindowProcW(h, m, wp, lp),
    }
} }

/// A click while a menu is up closes that one first; the new one follows from the loop below.
unsafe fn ask(h: HWND, spot: Spot) { unsafe {
    NEXT.set(Some(spot));
    if OPEN.get() { return close_menus(h); }
    OPEN.set(true);
    hook::menu_up(true);
    while let Some(spot) = NEXT.take() { show(h, spot); }
    hook::menu_up(false);
    OPEN.set(false);
} }

unsafe fn show(h: HWND, spot: Spot) { unsafe {
    let view = match View::open() {
        Ok(v) => v,
        Err(_) => { if matches!(spot, Spot::Mouse(_)) { hook::give_back(); } return; }
    };
    let (at, on_item) = match spot {
        Spot::Keyboard => view.keyboard_spot(),
        Spot::Mouse(p) => {
            let item = if view.icons_shown() { view.item_at(p) } else { None };
            match item {
                Some(i) => if view.pick(i).is_err() { return hook::give_back(); },
                None => view.pick_none(),
            }
            (p, item.is_some())
        }
    };
    winrust_common::fg::force(h); // a menu closes by a click elsewhere only when its owner is in front
    let done = if on_item { items::open(h, &view, at) } else { background::open(h, &view, at) };
    if !done && NEXT.get().is_none() { view.focus(); } // nothing chosen: the keyboard goes back to the desktop
} }
