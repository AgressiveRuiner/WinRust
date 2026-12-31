//! rust-explorer --folders: folders come here also when Explorer keeps the desktop (NativeDesktop, docs/native-desktop.md).
//! The desktop process normally takes over Explorer's folder windows (`classic.rs`) and answers "Show in folder"
//! (`shellwin.rs`); without a desktop of ours nobody did, and those windows stayed Explorer's. This is only that part: a hidden
//! window and its message loop. rs-shell starts it and keeps it alive.
//! The list of shell windows is Explorer's: it is empty after Explorer restarts, so the folders are registered anew then.
//! Next to it runs `winrust-picker.exe`, if it is installed beside us: Windows' standard Open dialog, which programs call without
//! any folder window, is then answered by WinRust's own.
//! So does `--desk-menu` (desk_menu/), our menu on Explorer's desktop.
//! WM_CLOSE to the window ends the process in order: one that is killed leaves dead entries in that list.
use super::*;
use std::sync::OnceLock;

/// Found by rs-shell (`FindWindowW`) to know that it runs.
const CLASS: &str = "RxFolderWatch";
/// Looks every `AGAIN_MS` whether the new Explorer is up, then registers the folders with it.
const AGAIN: usize = 15;
const AGAIN_MS: u32 = 3000;

/// The companions are looked after this often.
const COMPANIONS: usize = 16;
const COMPANIONS_MS: u32 = 30_000;

/// A program beside us that is started again when it ends, a few times at most: a copy that is already running makes ours end at once.
struct Companion { exe: &'static str, args: &'static [&'static str], child: Option<std::process::Child>, tries: u32 }

impl Companion {
    const TRIES: u32 = 3;

    fn new(exe: &'static str, args: &'static [&'static str]) -> Self { Self { exe, args, child: None, tries: 0 } }

    /// Starts it when it does not run; false = nothing more to look after.
    fn keep(&mut self) -> bool {
        if self.child.as_mut().is_some_and(|c| matches!(c.try_wait(), Ok(None))) { return true; }
        let exe = env::current_exe().ok().map(|e| e.with_file_name(self.exe)).filter(|e| e.is_file());
        let Some(exe) = exe.filter(|_| self.tries < Self::TRIES) else { return false };
        self.tries += 1;
        self.child = std::process::Command::new(exe).args(self.args).spawn().ok();
        true
    }
}

/// Every companion gets its turn, also behind one that is given up.
fn keep_all(all: &mut [Companion]) -> bool { all.iter_mut().fold(false, |any, c| c.keep() | any) }

/// What Explorer tells every window once its taskbar is up.
fn taskbar_created() -> u32 {
    static MSG_ID: OnceLock<u32> = OnceLock::new();
    *MSG_ID.get_or_init(|| unsafe { RegisterWindowMessageW(w("TaskbarCreated").as_ptr()) })
}

unsafe extern "system" fn watch_proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT { unsafe {
    if m == WM_DESTROY {
        PostQuitMessage(0);
        return 0;
    }
    // only a timer here: the message is sent to us, and COM calls to Explorer are refused inside a sent message
    if m != 0 && m == taskbar_created() { SetTimer(h, AGAIN, AGAIN_MS, None); }
    DefWindowProcW(h, m, wp, lp)
}}

pub(crate) fn run() {
    let (watch, progman, desktop) = (w(CLASS), w("Progman"), w("rs-desktop"));
    let running = unsafe {
        !FindWindowW(watch.as_ptr(), ptr::null()).is_null() || !FindWindowW(progman.as_ptr(), desktop.as_ptr()).is_null()
    };
    if running { return; }
    sh::init();
    unsafe {
        let (cls, inst) = (w(CLASS), GetModuleHandleW(ptr::null()));
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(watch_proc), hInstance: inst, lpszClassName: cls.as_ptr(), ..std::mem::zeroed() });
        let h = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, cls.as_ptr(), ptr::null(), WS_POPUP, 0, 0, 0, 0, 0 as _, 0 as _, inst, ptr::null());
        if h.is_null() { return; }
        shellwin::register_dirs(h as isize, &handlers::common_dirs());
        classic::start(h);
        let mut companions = [Companion::new("winrust-picker.exe", &[]), Companion::new("rust-explorer.exe", &["--desk-menu"])];
        if keep_all(&mut companions) { SetTimer(h, COMPANIONS, COMPANIONS_MS, None); }
        let mut msg: MSG = std::mem::zeroed();
        while winrust_common::msg::next(&mut msg) {
            if msg.message == WM_TIMER && msg.hwnd == h {
                match msg.wParam {
                    classic::TIMER => if !classic::tick() { KillTimer(h, classic::TIMER); },
                    COMPANIONS => if !keep_all(&mut companions) { KillTimer(h, COMPANIONS); },
                    AGAIN => if winrust_common::settings::explorer_shell() {
                        KillTimer(h, AGAIN);
                        shellwin::revoke();
                        shellwin::register_dirs(h as isize, &handlers::common_dirs());
                    },
                    _ => {}
                }
                continue;
            }
            DispatchMessageW(&msg);
        }
        shellwin::revoke();
        desk_menu::stop();
    }
}
