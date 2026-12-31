//! The toasts Windows keeps (wpndatabase.db), read with Windows' own SQLite (winsqlite3.dll). Only read, and only when
//! the file changed: UserNotificationListener knows no pictures, and asking it makes WpnUserService write a lot (notif.rs).
use std::{ffi::{CStr, c_char, c_int, c_void}, path::{Path, PathBuf}, ptr::{null, null_mut}, sync::OnceLock, time::SystemTime};
use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW};

const READ_ONLY: c_int = 1;
const ROW: c_int = 100;

/// Everything that arrived at `?1` or later; the newest rows win when there are very many.
const SQL: &CStr = c"SELECT n.\"Order\", n.ArrivalTime, h.PrimaryId, n.Payload FROM Notification n JOIN NotificationHandler h ON h.RecordId = n.HandlerId WHERE n.Type = 'toast' AND n.ArrivalTime >= ?1 ORDER BY n.ArrivalTime DESC LIMIT 64";
const LAST: &CStr = c"SELECT 0, max(ArrivalTime), '', '' FROM Notification WHERE 0 = ?1";

struct Api {
    open: unsafe extern "system" fn(*const c_char, *mut *mut c_void, c_int, *const c_char) -> c_int,
    close: unsafe extern "system" fn(*mut c_void) -> c_int,
    prepare: unsafe extern "system" fn(*mut c_void, *const c_char, c_int, *mut *mut c_void, *mut *const c_char) -> c_int,
    bind: unsafe extern "system" fn(*mut c_void, c_int, i64) -> c_int,
    step: unsafe extern "system" fn(*mut c_void) -> c_int,
    int: unsafe extern "system" fn(*mut c_void, c_int) -> i64,
    blob: unsafe extern "system" fn(*mut c_void, c_int) -> *const u8,
    bytes: unsafe extern "system" fn(*mut c_void, c_int) -> c_int,
    finalize: unsafe extern "system" fn(*mut c_void) -> c_int,
}

fn api() -> Option<&'static Api> {
    static API: OnceLock<Option<Api>> = OnceLock::new();
    API.get_or_init(|| unsafe {
        let dll = LoadLibraryExW(crate::wide("winsqlite3.dll").as_ptr(), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
        if dll.is_null() {
            return None;
        }
        // each name with the signature its field above gives it
        macro_rules! get { ($name:literal) => { std::mem::transmute(GetProcAddress(dll, $name.as_ptr().cast())?) } }
        Some(Api {
            open: get!(c"sqlite3_open_v2"), close: get!(c"sqlite3_close"), prepare: get!(c"sqlite3_prepare_v2"), bind: get!(c"sqlite3_bind_int64"),
            step: get!(c"sqlite3_step"), int: get!(c"sqlite3_column_int64"), blob: get!(c"sqlite3_column_blob"), bytes: get!(c"sqlite3_column_bytes"),
            finalize: get!(c"sqlite3_finalize"),
        })
    }).as_ref()
}

pub(super) struct Row {
    pub order: i64,
    pub at: i64,
    pub aumid: String,
    pub xml: String,
}

/// None: no such file, no SQLite, or the service is busy with it (asked again at the next look).
fn query(file: &Path, sql: &CStr, arg: i64) -> Option<Vec<Row>> {
    let api = api()?;
    let name = std::ffi::CString::new(file.to_str()?).ok()?;
    unsafe {
        let (mut db, mut st) = (null_mut(), null_mut());
        let mut rows = None;
        if (api.open)(name.as_ptr(), &mut db, READ_ONLY, null()) == 0 && (api.prepare)(db, sql.as_ptr(), -1, &mut st, null_mut()) == 0 {
            (api.bind)(st, 1, arg);
            let text = |i: c_int| {
                let (p, n) = ((api.blob)(st, i), (api.bytes)(st, i));
                if p.is_null() || n <= 0 { String::new() } else { String::from_utf8_lossy(std::slice::from_raw_parts(p, n as usize)).into_owned() }
            };
            let mut v = Vec::new();
            let end = loop {
                match (api.step)(st) {
                    ROW => v.push(Row { order: (api.int)(st, 0), at: (api.int)(st, 1), aumid: text(2), xml: text(3) }),
                    end => break end,
                }
            };
            rows = (end == 101).then_some(v); // SQLITE_DONE
        }
        (api.finalize)(st); // both take a null
        (api.close)(db);
        rows
    }
}

pub(super) fn since(file: &Path, at: i64) -> Option<Vec<Row>> {
    query(file, SQL, at)
}

/// When the newest one arrived.
pub(super) fn last(file: &Path) -> Option<i64> {
    query(file, LAST, 0)?.first().map(|r| r.at)
}

pub(super) fn file() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join(r"Microsoft\Windows\Notifications\wpndatabase.db"))
}

/// Tells that something was written; the rows themselves may be other programs'.
pub(super) type Stamp = [Option<(SystemTime, u64)>; 2];

pub(super) fn stamp(file: &Path) -> Stamp {
    let look = |p: &Path| p.metadata().ok().and_then(|m| Some((m.modified().ok()?, m.len())));
    [look(file), look(&file.with_extension("db-wal"))]
}
