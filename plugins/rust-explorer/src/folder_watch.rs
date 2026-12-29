//! rust-explorer --folders: folders come here also when Explorer keeps the desktop (NativeDesktop, docs/native-desktop.md).
//! The desktop process normally takes over Explorer's folder windows (`classic.rs`) and answers "Show in folder"
//! (`shellwin.rs`); without a desktop of ours nobody did, and those windows stayed Explorer's. This is only that part: a hidden
//! window and its message loop. rs-shell starts it and keeps it alive.
use super::*;

/// Found by rs-shell (`FindWindowW`) to know that it runs.
const CLASS: &str = "RxFolderWatch";

pub(crate) fn run() {
    let (watch, progman, desktop) = (w(CLASS), w("Progman"), w("rs-desktop"));
    let running = unsafe {
        !FindWindowW(watch.as_ptr(), ptr::null()).is_null() || !FindWindowW(progman.as_ptr(), desktop.as_ptr()).is_null()
    };
    if running { return; }
    sh::init();
    unsafe {
        let (cls, inst) = (w(CLASS), GetModuleHandleW(ptr::null()));
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(DefWindowProcW), hInstance: inst, lpszClassName: cls.as_ptr(), ..std::mem::zeroed() });
        let h = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, cls.as_ptr(), ptr::null(), WS_POPUP, 0, 0, 0, 0, 0 as _, 0 as _, inst, ptr::null());
        if h.is_null() { return; }
        shellwin::register_resident(&handlers::common_dirs());
        classic::start(h);
        let mut msg: MSG = std::mem::zeroed();
        while winrust_common::msg::next(&mut msg) {
            if msg.message == WM_TIMER && msg.hwnd == h && msg.wParam == classic::TIMER {
                if !classic::tick() { KillTimer(h, classic::TIMER); }
                continue;
            }
            DispatchMessageW(&msg);
        }
        shellwin::revoke();
    }
}
