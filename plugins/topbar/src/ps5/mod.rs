//! PS5Upload (github.com/phantomptr/ps5upload), a program that sends games and files to a PS5: the island tells when the
//! console comes and goes and shows how far an upload is. PS5Upload's engine answers on this computer only while the
//! program runs. The bar only reads what the engine knows already: nothing here is sent to the console.
mod http;
pub(crate) mod read;

use read::{Load, News, Watch};
use std::{
    sync::{Mutex, Once},
    time::Duration,
};

const BUSY: Duration = Duration::from_secs(1); // while something is moved
const IDLE: Duration = Duration::from_secs(3);
const ABSENT: Duration = Duration::from_secs(10); // PS5Upload does not run
const CHECK_MS: u64 = 5000; // the console's state is asked for this often
const MISSED: u32 = 3; // looks without an answer before what was known is dropped

/// What the island shows of it.
#[derive(Clone, PartialEq, Default)]
pub(crate) struct Now {
    pub connected: bool,
    pub load: Option<Load>,
}

struct Shared {
    now: Now,
    news: Vec<News>,
    changed: bool,
}

static SHARED: Mutex<Shared> = Mutex::new(Shared { now: Now { connected: false, load: None }, news: Vec::new(), changed: false });

fn lock() -> std::sync::MutexGuard<'static, Shared> {
    SHARED.lock().unwrap_or_else(|e| e.into_inner())
}

fn wanted() -> bool {
    crate::opt(crate::Opt::IslandNoPs5) == 0 && (crate::opt(crate::Opt::Island) != 0 || crate::island::hud_on())
}

pub(crate) fn now() -> Now {
    lock().now.clone()
}

/// The news since the last call, and whether anything shown has changed.
pub(crate) fn take() -> (Vec<News>, bool) {
    let mut s = lock();
    (std::mem::take(&mut s.news), std::mem::take(&mut s.changed))
}

fn put(now: Now, news: Vec<News>) {
    let mut s = lock();
    s.changed |= s.now != now;
    s.now = now;
    s.news.extend(news);
}

/// Starts looking after PS5Upload (once); the thread rests while the island or its switch is off.
pub(crate) fn start() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        crate::shared::spawn(|| {
            let (mut watch, mut missed, mut checked) = (Watch::default(), 0, 0);
            loop {
                let answer = if wanted() { http::get("/api/activity").as_ref().and_then(read::activity) } else { None };
                let wait = if let Some(a) = answer {
                    missed = 0;
                    let wall = crate::quick::wall_ms();
                    // its log has a line for each of these, so not every second
                    let due = wall.saturating_sub(checked) >= CHECK_MS;
                    let check = due.then(|| http::get("/api/ps5/connect-timings")).flatten().and_then(|v| read::check(&v, wall));
                    if due {
                        checked = wall;
                    }
                    let news = watch.look(a, check, wall);
                    put(Now { connected: watch.connected(), load: watch.load.clone() }, news);
                    if watch.load.is_some() { BUSY } else { IDLE }
                } else {
                    missed += 1;
                    if missed >= MISSED || !wanted() {
                        watch = Watch::default();
                        put(Now::default(), Vec::new());
                        ABSENT
                    } else {
                        BUSY
                    }
                };
                std::thread::sleep(wait);
            }
        });
    });
}
