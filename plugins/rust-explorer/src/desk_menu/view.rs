//! Explorer's desktop view, asked and told through its own interfaces (`IShellWindows` > `IFolderView2`): what lies under a
//! point, what is selected, how it is sorted and how big the icons are.
use super::{HWND, PathBuf, Path, POINT, ptr, sh, ui, w};
use windows::{core::{Interface, PCSTR, PCWSTR, PWSTR, Result}, Win32::{
    Foundation::{HWND as Hwnd, POINT as Point, PROPERTYKEY},
    System::{Com::{CLSCTX_ALL, CoCreateInstance, CoTaskMemFree, IServiceProvider}, Variant::VARIANT},
    UI::{Accessibility::AccessibleObjectFromPoint, Shell::{*, Common::ITEMIDLIST}},
}};
use windows_sys::Win32::{Graphics::Gdi::{ClientToScreen, ScreenToClient}, UI::{
    Input::KeyboardAndMouse::{INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, SendInput},
    WindowsAndMessaging::{AllowSetForegroundWindow, FindWindowExW, GA_ROOT, GetAncestor, GetForegroundWindow, GetWindowThreadProcessId, IsWindowVisible, PostMessageW, SW_SHOWNORMAL, SetForegroundWindow, WM_COMMAND},
}};

const LIST_ITEM: i32 = 0x22; // ROLE_SYSTEM_LISTITEM
/// The property set of names, sizes, types and dates; the numbers are its property ids.
const STORAGE: windows_core::GUID = windows_core::GUID::from_u128(0xb725f130_47ef_101a_a5f1_02608c9eebac);
pub(super) const NAME: u32 = 10;
pub(super) const SIZE: u32 = 12;
pub(super) const TYPE: u32 = 4;
pub(super) const DATE: u32 = 14;

pub(super) const ICONS_LARGE: i32 = 96;
pub(super) const ICONS_MEDIUM: i32 = 48;
pub(super) const ICONS_SMALL: i32 = 32;

/// "Show desktop icons" of Explorer's view.
const TOGGLE_ICONS: usize = 0x7402;

pub(super) struct View { view: IShellView, folder: IFolderView2, def: HWND }

struct Pidl(*mut ITEMIDLIST);
impl Drop for Pidl { fn drop(&mut self) { unsafe { CoTaskMemFree(Some(self.0 as _)) } } }

impl View {
    pub(super) fn open() -> Result<Self> { unsafe {
        let windows: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_ALL)?;
        let (desktop, mut hwnd) = (VARIANT::from(0i32), 0i32); // CSIDL_DESKTOP
        let found = windows.FindWindowSW(&desktop, &VARIANT::default(), SWC_DESKTOP, &mut hwnd, SWFO_NEEDDISPATCH)?;
        let browser: IShellBrowser = found.cast::<IServiceProvider>()?.QueryService(&SID_STopLevelBrowser)?;
        let view = browser.QueryActiveShellView()?;
        Ok(Self { folder: view.cast()?, def: view.GetWindow()?.0, view })
    } }

    fn root(&self) -> HWND { unsafe { GetAncestor(self.def, GA_ROOT) } }
    fn list(&self) -> HWND { unsafe { FindWindowExW(self.def, ptr::null_mut(), w("SysListView32").as_ptr(), ptr::null()) } }

    /// The number of the icon under the point.
    pub(super) fn item_at(&self, p: POINT) -> Option<i32> { unsafe {
        let (mut acc, mut child) = (None, VARIANT::default());
        AccessibleObjectFromPoint(Point { x: p.x, y: p.y }, &mut acc, &mut child).ok()?;
        let id = i32::try_from(&child).ok().filter(|&id| id > 0)?;
        let role = acc?.get_accRole(&child).ok()?;
        (i32::try_from(&role).ok()? == LIST_ITEM).then_some(id - 1)
    } }

    /// Selects the icon alone, unless it already belongs to the selection.
    pub(super) fn pick(&self, i: i32) -> Result<()> { unsafe {
        let id = Pidl(self.folder.Item(i)?);
        if self.folder.GetSelectionState(id.0)? & SVSI_SELECT.0 as u32 != 0 { return Ok(()); }
        self.folder.SelectItem(i, (SVSI_SELECT.0 | SVSI_DESELECTOTHERS.0 | SVSI_FOCUSED.0) as u32)
    } }

    pub(super) fn pick_none(&self) { unsafe { let _ = self.view.SelectItem(ptr::null(), SVSI_DESELECTOTHERS.0 as u32); } }

    /// Parsing names of what is selected: paths, or `::{...}` for This PC and its like.
    pub(super) fn selected(&self) -> Vec<PathBuf> { unsafe {
        let Ok(all) = self.folder.GetSelection(false) else { return vec![] };
        (0..all.GetCount().unwrap_or(0)).filter_map(|i| name_of(&all.GetItemAt(i).ok()?)).collect()
    } }

    /// Where the menu opens for the keyboard: at the focused selected icon, else at the desktop's corner.
    pub(super) fn keyboard_spot(&self) -> (POINT, bool) { unsafe {
        let mut p = POINT { x: 0, y: 0 };
        let picked = self.folder.GetSelectedItem(-1).ok().filter(|&i| i >= 0);
        if let Some(at) = picked.and_then(|i| { let id = Pidl(self.folder.Item(i).ok()?); self.folder.GetItemPosition(id.0).ok() }) {
            p = POINT { x: at.x + ui::sc(32), y: at.y + ui::sc(32) };
        }
        ClientToScreen(self.list(), &mut p);
        (p, picked.is_some())
    } }

    pub(super) fn icon_size(&self) -> i32 { unsafe {
        let (mut mode, mut size) = (FOLDERVIEWMODE::default(), 0);
        if self.folder.GetViewModeAndIconSize(&mut mode, &mut size).is_ok() { size } else { 0 }
    } }
    pub(super) fn set_icon_size(&self, size: i32) -> Result<()> { unsafe { self.folder.SetViewModeAndIconSize(FVM_ICON, size) } }

    pub(super) fn flag(&self, f: FOLDERFLAGS) -> bool { unsafe { self.folder.GetCurrentFolderFlags().is_ok_and(|v| v & f.0 as u32 != 0) } }
    pub(super) fn flip(&self, f: FOLDERFLAGS) -> Result<()> { unsafe {
        self.folder.SetCurrentFolderFlags(f.0 as u32, if self.flag(f) { 0 } else { f.0 as u32 })
    } }

    pub(super) fn icons_shown(&self) -> bool { unsafe { IsWindowVisible(self.list()) != 0 } }
    pub(super) fn flip_icons(&self) { unsafe { PostMessageW(self.def, WM_COMMAND, TOGGLE_ICONS, 0); } }

    /// The column the icons are in order of, and whether it ascends.
    pub(super) fn sorted(&self) -> Option<(u32, bool)> { unsafe {
        if self.folder.GetSortColumnCount().ok()? < 1 { return None; }
        let mut c = [SORTCOLUMN::default()];
        self.folder.GetSortColumns(&mut c).ok()?;
        (c[0].propkey.fmtid == STORAGE).then_some((c[0].propkey.pid, c[0].direction == SORT_ASCENDING))
    } }
    pub(super) fn sort(&self, by: u32) -> Result<()> {
        let up = next_order(self.sorted(), by);
        let c = SORTCOLUMN { propkey: PROPERTYKEY { fmtid: STORAGE, pid: by }, direction: if up { SORT_ASCENDING } else { SORT_DESCENDING } };
        unsafe { self.folder.SetSortColumns(&[c]) }
    }

    pub(super) fn refresh(&self) -> Result<()> { unsafe { self.view.Refresh() } }

    /// A command on the selection, done by Explorer, so that its Ctrl+Z knows of it. None: what a double click does.
    pub(super) fn verb(&self, verb: Option<&std::ffi::CStr>) -> Result<()> { unsafe {
        self.allow_front();
        self.folder.InvokeVerbOnSelection(verb.map_or(PCSTR::null(), |v| PCSTR(v.as_ptr() as _)))
    } }

    pub(super) fn rename(&self) -> Result<()> { self.focus(); unsafe { self.folder.DoRename() } }

    /// What Explorer opens for us may come to the front.
    fn allow_front(&self) { unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(self.def, &mut pid);
        AllowSetForegroundWindow(pid);
    } }

    /// Brings the desktop in front of nothing but itself: the keyboard goes to it. False: Windows did not let us.
    pub(super) fn focus(&self) -> bool {
        let root = self.root();
        for _ in 0..15 {
            unsafe {
                if GetForegroundWindow() == root { return true; }
                SetForegroundWindow(root);
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        false
    }

    /// Ctrl + `key` for the desktop, where Explorer has no other way in: undo and the clipboard.
    pub(super) fn ctrl(&self, key: u8) {
        if !self.focus() { return; }
        let of = |vk: u16, up: bool| INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: vk, wScan: 0, dwFlags: if up { KEYEVENTF_KEYUP } else { 0 }, time: 0, dwExtraInfo: 0 } } };
        let keys = [of(0x11, false), of(key as u16, false), of(key as u16, true), of(0x11, true)];
        unsafe { SendInput(4, keys.as_ptr(), size_of::<INPUT>() as i32) };
    }

    /// Waits until Explorer shows the new file, puts it to the point and opens its name box.
    pub(super) fn name_new(&self, file: &Path, at: POINT) { unsafe {
        self.focus();
        for _ in 0..30 {
            std::thread::sleep(std::time::Duration::from_millis(100));
            let count = self.folder.ItemCount(SVGIO_ALLVIEW).unwrap_or(0);
            let Some(i) = (0..count).rev().find(|&i| self.folder.GetItem::<IShellItem>(i).ok().and_then(|it| name_of(&it)).is_some_and(|p| p == file)) else { continue };
            if !self.flag(FWF_AUTOARRANGE) && let Ok(id) = self.folder.Item(i).map(Pidl) {
                let mut p = at;
                ScreenToClient(self.list(), &mut p);
                let _ = self.folder.SelectAndPositionItems(1, &(id.0 as *const ITEMIDLIST), Some(&Point { x: p.x, y: p.y }), SVSI_POSITIONITEM.0 as u32);
            }
            let _ = self.folder.SelectItem(i, (SVSI_EDIT.0 | SVSI_DESELECTOTHERS.0 | SVSI_ENSUREVISIBLE.0 | SVSI_FOCUSED.0) as u32);
            return;
        }
    } }
}

fn name_of(item: &IShellItem) -> Option<PathBuf> { unsafe {
    let s: PWSTR = item.GetDisplayName(SIGDN_DESKTOPABSOLUTEPARSING).ok()?;
    let name = s.to_string().ok();
    CoTaskMemFree(Some(s.0 as _));
    name.map(PathBuf::from)
} }

/// A second pick of the same column turns the order round; names and types start at A, sizes and dates at the biggest and newest.
fn next_order(now: Option<(u32, bool)>, by: u32) -> bool {
    match now { Some((c, up)) if c == by => !up, _ => matches!(by, NAME | TYPE) }
}

/// Runs a shell verb on `paths` from here (a paste into the selected folder).
pub(super) fn verb_on(h: HWND, paths: &[PathBuf], verb: &str) {
    let Ok(data) = sh::data_object_for(h, paths) else { return };
    let v = w(verb);
    unsafe {
        let Ok(items) = SHCreateShellItemArrayFromDataObject::<_, IShellItemArray>(&data) else { return };
        let Ok(menu) = items.BindToHandler::<_, IContextMenu>(None, &BHID_SFUIObject) else { return };
        let info = CMINVOKECOMMANDINFOEX { cbSize: size_of::<CMINVOKECOMMANDINFOEX>() as u32, fMask: 0x4000, hwnd: Hwnd(h), lpVerbW: PCWSTR(v.as_ptr()), lpVerb: windows::core::s!("paste"), nShow: SW_SHOWNORMAL, ..Default::default() };
        let _ = menu.InvokeCommand(&info as *const _ as *const _);
    }
}

#[cfg(test)]
#[test]
fn a_second_pick_turns_the_order_round() {
    assert!(next_order(None, NAME) && !next_order(None, DATE));
    assert!(!next_order(Some((NAME, true)), NAME));
    assert!(next_order(Some((SIZE, false)), SIZE));
    assert!(next_order(Some((SIZE, false)), TYPE));
}
