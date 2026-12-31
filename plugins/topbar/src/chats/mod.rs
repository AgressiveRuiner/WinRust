//! Messages of Claude, Telegram and Discord for the island (island/chat.rs draws them): their toasts, as Windows keeps
//! them. Telegram makes toasts only with its own setting "Use Windows notifications" on.
mod db;
mod toast;

pub(crate) use toast::{App, Msg, initials};

use std::{collections::HashSet, sync::{Mutex, Once}, time::Duration};

const LOOK: Duration = Duration::from_millis(700); // two file dates; the database is opened only when they moved
const REST: Duration = Duration::from_secs(5); // switched off
const KEEP: usize = 8;

static NEW: Mutex<Vec<Msg>> = Mutex::new(Vec::new());

fn wanted() -> bool {
    crate::opt(crate::Opt::IslandNoChats) == 0 && (crate::opt(crate::Opt::Island) != 0 || crate::island::hud_on())
}

/// The messages since the last call, oldest first.
pub(crate) fn take() -> Vec<Msg> {
    std::mem::take(&mut *NEW.lock().unwrap_or_else(|e| e.into_inner()))
}

pub(crate) fn put(m: Msg) {
    let mut v = NEW.lock().unwrap_or_else(|e| e.into_inner());
    v.push(m);
    if v.len() > KEEP {
        v.remove(0);
    }
}

/// Which rows are news: everything from the newest arrival on is asked for again, what was seen at that moment is not told twice.
#[derive(Default)]
struct Seen {
    at: i64,
    orders: HashSet<i64>,
}

impl Seen {
    fn fresh(&mut self, rows: Vec<db::Row>) -> Vec<db::Row> {
        let mut new: Vec<_> = rows.into_iter().filter(|r| r.at > self.at || r.at == self.at && !self.orders.contains(&r.order)).collect();
        new.sort_by_key(|r| (r.at, r.order));
        for r in &new {
            if r.at > self.at {
                (self.at, self.orders) = (r.at, HashSet::new());
            }
            self.orders.insert(r.order);
        }
        new
    }

    /// Nothing up to now is news.
    fn begin(file: &std::path::Path) -> Option<Self> {
        let mut s = Self { at: db::last(file)?, orders: HashSet::new() };
        s.fresh(db::since(file, s.at)?);
        Some(s)
    }
}

/// Starts looking (once); the thread rests while the island or its switch is off.
pub(crate) fn start() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        crate::shared::spawn(|| {
            let Some(file) = db::file() else { return };
            let (mut seen, mut stamp) = (None::<Seen>, [None; 2]);
            loop {
                if !wanted() {
                    seen = None; // what comes meanwhile is no news later
                    std::thread::sleep(REST);
                    continue;
                }
                let now = db::stamp(&file);
                if seen.is_none() {
                    seen = Seen::begin(&file);
                    stamp = now;
                } else if now != stamp && let Some(s) = &mut seen && let Some(rows) = db::since(&file, s.at) {
                    stamp = now; // taken before the look: a write during it is looked at again
                    for m in s.fresh(rows).iter().filter_map(|r| toast::parse(&r.aumid, &r.xml)) {
                        put(m);
                    }
                }
                std::thread::sleep(LOOK);
            }
        });
    });
}

/// Brings the program's window to the front, or starts it: Windows gives a toast's own click only to its program.
pub(crate) unsafe fn open(m: &Msg) {
    if m.aumid.is_empty() || crate::notif::activate_app(&m.aumid) {
        return;
    }
    let explorer = std::path::PathBuf::from(winrust_common::launch::windows_dir()).join("explorer.exe");
    winrust_common::launch::executable_args(&explorer, &[&format!(r"shell:AppsFolder\{}", m.aumid)]);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(order: i64, at: i64) -> db::Row {
        db::Row { order, at, aumid: String::new(), xml: String::new() }
    }

    #[test]
    fn each_toast_is_told_once_and_in_order() {
        let ids = |v: Vec<db::Row>| v.iter().map(|r| r.order).collect::<Vec<_>>();
        let mut s = Seen { at: 10, orders: [1].into() };
        assert_eq!(ids(s.fresh(vec![row(1, 10)])), [0i64; 0]);
        assert_eq!(ids(s.fresh(vec![row(4, 12), row(3, 11), row(2, 10), row(1, 10)])), [2, 3, 4]);
        assert_eq!(ids(s.fresh(vec![row(5, 12), row(4, 12)])), [5]); // two in one moment
        assert_eq!(ids(s.fresh(vec![row(5, 12), row(4, 12)])), [0i64; 0]);
        assert_eq!(ids(s.fresh(vec![row(1, 13)])), [1]); // the numbers may start again
    }

    /// `TOAST_DB`: a file like Windows' own (scripts are not part of the repository: made with any SQLite).
    #[test]
    #[ignore]
    fn reads_a_real_database() {
        let file = std::env::var_os("TOAST_DB").map(std::path::PathBuf::from).or_else(db::file).unwrap();
        let last = db::last(&file).expect("opens");
        let rows = db::since(&file, 0).expect("reads");
        println!("last {last}, {} toasts, {} of ours", rows.len(), rows.iter().filter(|r| toast::parse(&r.aumid, &r.xml).is_some()).count());
        assert_eq!(rows.iter().map(|r| r.at).max().unwrap_or(0), last);
        assert!(Seen::begin(&file).unwrap().fresh(db::since(&file, last).unwrap()).is_empty());
    }
}
