//! What PS5Upload's engine answers, and what of it is worth a word (pure, tested).

use serde_json::Value;

/// A check of the console older than this says nothing about now: PS5Upload looks every few seconds.
const FRESH_MS: u64 = 120_000;
/// One lost answer is not a lost console: "disconnected" takes this many failed checks in a row.
const MISSES: u32 = 2;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Kind {
    Up,
    Down,
    Install,
    Other, // a conversion and the like
}

/// What PS5Upload is moving now, all its jobs together.
#[derive(Clone, PartialEq, Debug)]
pub(crate) struct Load {
    pub kind: Kind,
    pub label: String, // of the first job; empty when PS5Upload gave it no name
    pub more: usize,   // jobs beside it
    pub done: u64,
    pub total: u64, // 0: not known
    pub speed: u64, // bytes a second, 0: not known yet
    id: String,
}

impl Load {
    pub(crate) fn percent(&self) -> Option<i32> {
        (self.total > 0).then(|| (self.done.min(self.total) as u128 * 100 / self.total as u128) as i32)
    }

    /// Seconds left at the present speed.
    pub(crate) fn left(&self) -> Option<u64> {
        (self.speed > 0 && self.total > self.done).then(|| (self.total - self.done).div_ceil(self.speed))
    }
}

#[derive(Clone, PartialEq, Debug)]
pub(crate) enum News {
    Connected,
    Lost { resting: bool },
    Ended { kind: Kind, label: String, ok: bool },
}

/// The last check of a console: when, whether it answered, whether the console rests.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Check {
    at: u64,
    ok: bool,
    resting: bool,
}

pub(crate) struct Activity {
    seq: u64,
    load: Option<Load>,
    ended: Vec<(u64, News)>,
}

fn kind(v: &Value) -> Option<Kind> {
    Some(match v["kind"].as_str()? {
        "upload" | "share" => Kind::Up,
        "download" | "receive" => Kind::Down,
        "install" => Kind::Install,
        "play" => return None, // somebody plays from another device: nothing is moved
        _ => Kind::Other,
    })
}

/// A name for one line: no line breaks, not endless.
fn label(v: &Value) -> String {
    v["label"].as_str().unwrap_or("").trim().chars().map(|c| if c.is_control() { ' ' } else { c }).take(80).collect()
}

/// `GET /api/activity`: the running jobs, and those that ended lately with their numbers.
pub(crate) fn activity(v: &Value) -> Option<Activity> {
    let seq = v["seq"].as_u64()?;
    let mut load: Option<Load> = None;
    for j in v["active"].as_array()? {
        let Some(kind) = kind(j) else { continue };
        let (done, total) = (j["bytes_done"].as_u64().unwrap_or(0), j["bytes_total"].as_u64().unwrap_or(0));
        match &mut load {
            None => load = Some(Load { kind, label: label(j), more: 0, done, total, speed: 0, id: j["id"].as_str().unwrap_or("").into() }),
            Some(l) => {
                l.more += 1;
                l.done = l.done.saturating_add(done);
                l.total = if l.total == 0 || total == 0 { 0 } else { l.total.saturating_add(total) }; // no percent of an unknown whole
                l.id.push_str(j["id"].as_str().unwrap_or(""));
            }
        }
    }
    let ended = v["finished"].as_array()?.iter().filter_map(|f| {
        // stopped by the user: no news to them. Without a name: a small part of something larger
        let label = label(f);
        let told = f["cancelled"] != true && !label.is_empty();
        let kind = kind(f)?;
        told.then(|| Some((f["seq"].as_u64()?, News::Ended { kind, label, ok: f["ok"] == true })))?
    });
    Some(Activity { seq, load, ended: ended.collect() })
}

/// `GET /api/ps5/connect-timings`: the last check of each console. One that answered speaks for all of them.
pub(crate) fn check(v: &Value, now: u64) -> Option<Check> {
    let all = v["consoles"].as_array()?.iter().filter_map(|c| {
        let at = c["at_ms"].as_u64()?;
        Some(Check { at, ok: c["ok"].as_bool()?, resting: c["reason"] == "console_rest_mode" })
    });
    all.filter(|c| now.saturating_sub(c.at) < FRESH_MS).max_by_key(|c| (c.ok, c.at))
}

/// What the bar knows of PS5Upload from one look to the next.
#[derive(Default)]
pub(crate) struct Watch {
    pub load: Option<Load>,
    said: Option<bool>, // connected or not, as last told
    misses: u32,
    checked: u64,
    seq: Option<u64>,
    sample: (u64, u64), // when and how many bytes, for the speed
}

impl Watch {
    pub(crate) fn connected(&self) -> bool {
        self.said == Some(true)
    }

    /// Takes in one look at `now` (ms) and returns the news in it.
    pub(crate) fn look(&mut self, a: Activity, c: Option<Check>, now: u64) -> Vec<News> {
        let mut news = Vec::new();
        if let Some(c) = c.filter(|c| c.at != self.checked) {
            self.checked = c.at;
            self.misses = if c.ok { 0 } else { self.misses + 1 };
            if c.ok {
                if self.said != Some(true) {
                    news.push(News::Connected);
                }
                self.said = Some(true);
            } else if self.said != Some(true) {
                self.said = Some(false); // it was not there before: no news
            } else if self.misses >= MISSES {
                self.said = Some(false);
                news.push(News::Lost { resting: c.resting });
            }
        }
        // what ended before the first look is old; an engine that started over counts from 0 again
        let since = self.seq.map_or(a.seq, |s| if a.seq < s { 0 } else { s });
        news.extend(a.ended.into_iter().filter(|e| e.0 > since).map(|e| e.1));
        self.seq = Some(a.seq);
        self.load = a.load.map(|l| self.with_speed(l, now));
        news
    }

    fn with_speed(&mut self, mut l: Load, now: u64) -> Load {
        let (at, done) = self.sample;
        self.sample = (now, l.done);
        if let Some(old) = self.load.as_ref().filter(|o| o.id == l.id && l.done >= done && now > at) {
            let fresh = ((l.done - done) as u128 * 1000 / (now - at) as u128) as u64;
            l.speed = if old.speed == 0 { fresh } else { ((old.speed as u128 * 7 + fresh as u128 * 3) / 10) as u64 };
        }
        l
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn act(v: Value) -> Activity {
        activity(&v).unwrap()
    }
    fn idle() -> Activity {
        act(json!({"active": [], "finished": [], "seq": 0}))
    }
    fn up(id: &str, done: u64, total: u64) -> Value {
        json!({"id": id, "kind": "upload", "label": "Astro Bot", "bytes_done": done, "bytes_total": total, "started_at_ms": 1})
    }
    fn at(at: u64, ok: bool) -> Option<Check> {
        Some(Check { at, ok, resting: !ok })
    }

    #[test]
    fn an_upload_has_a_percent_a_speed_and_an_end() {
        let mut w = Watch::default();
        assert!(w.look(act(json!({"active": [up("a", 0, 1000)], "finished": [], "seq": 4})), None, 1000).is_empty());
        assert_eq!(w.load.as_ref().map(|l| (l.percent(), l.speed, l.left())), Some((Some(0), 0, None)));
        w.look(act(json!({"active": [up("a", 200, 1000)], "finished": [], "seq": 4})), None, 2000);
        assert_eq!(w.load.as_ref().map(|l| (l.percent(), l.speed, l.left())), Some((Some(20), 200, Some(4))));
        let end = json!({"seq": 5, "id": "a", "kind": "upload", "label": "Astro Bot", "ok": true, "cancelled": false, "error": null, "bytes": 1000, "elapsed_ms": 5});
        let news = w.look(act(json!({"active": [], "finished": [end], "seq": 5})), None, 3000);
        assert_eq!(news, [News::Ended { kind: Kind::Up, label: "Astro Bot".into(), ok: true }]);
        assert!(w.load.is_none());
        let end = json!({"seq": 5, "id": "a", "kind": "upload", "label": "Astro Bot", "ok": true, "cancelled": false});
        assert!(w.look(act(json!({"active": [], "finished": [end], "seq": 5})), None, 4000).is_empty());
    }

    #[test]
    fn another_job_starts_its_speed_anew() {
        let mut w = Watch::default();
        w.look(act(json!({"active": [up("a", 100, 1000)], "finished": [], "seq": 0})), None, 1000);
        w.look(act(json!({"active": [up("b", 900, 1000)], "finished": [], "seq": 0})), None, 2000);
        assert_eq!(w.load.as_ref().unwrap().speed, 0);
    }

    #[test]
    fn several_jobs_are_one_bar() {
        let l = act(json!({"active": [up("a", 100, 1000), up("b", 300, 1000)], "finished": [], "seq": 0})).load.unwrap();
        assert_eq!((l.more, l.percent()), (1, Some(20)));
        let l = act(json!({"active": [up("a", 100, 1000), up("b", 300, 0)], "finished": [], "seq": 0})).load.unwrap();
        assert_eq!(l.percent(), None);
    }

    #[test]
    fn a_stopped_or_nameless_job_and_a_game_are_no_news() {
        let v = json!({"active": [{"id": "self-play", "kind": "play", "label": "Phone", "bytes_done": 0, "bytes_total": 0}], "seq": 3, "finished": [
            {"seq": 1, "kind": "upload", "label": "x", "ok": false, "cancelled": true},
            {"seq": 2, "kind": "upload", "label": "", "ok": true, "cancelled": false},
            {"seq": 3, "kind": "install", "label": "y\nz", "ok": false, "cancelled": false}]});
        let a = act(v);
        assert!(a.load.is_none());
        assert_eq!(a.ended, [(3, News::Ended { kind: Kind::Install, label: "y z".into(), ok: false })]);
    }

    #[test]
    fn what_ended_before_the_first_look_is_old_and_a_new_engine_counts_from_zero() {
        let end = |seq: u64| json!({"active": [], "seq": seq, "finished": [{"seq": seq, "kind": "upload", "label": "x", "ok": true, "cancelled": false}]});
        let mut w = Watch::default();
        assert!(w.look(act(end(9)), None, 1).is_empty());
        assert_eq!(w.look(act(end(1)), None, 2).len(), 1);
    }

    #[test]
    fn the_console_comes_and_goes() {
        let mut w = Watch::default();
        assert!(w.look(idle(), None, 1).is_empty() && !w.connected()); // no check yet
        assert!(w.look(idle(), at(10, false), 11).is_empty()); // it was off when the bar first looked
        assert!(w.look(idle(), at(20, false), 21).is_empty());
        assert_eq!(w.look(idle(), at(30, true), 31), [News::Connected]);
        assert!(w.look(idle(), at(30, true), 32).is_empty());
        assert!(w.look(idle(), at(40, false), 41).is_empty() && w.connected()); // one lost answer
        assert!(w.look(idle(), at(40, false), 42).is_empty() && w.connected()); // the same one, seen again
        assert_eq!(w.look(idle(), at(50, false), 51), [News::Lost { resting: true }]);
        assert!(!w.connected());
        assert!(w.look(idle(), at(60, false), 61).is_empty());
    }

    #[test]
    fn the_console_that_answers_speaks_for_all_and_an_old_check_for_none() {
        let v = json!({"consoles": [
            {"console": "b", "at_ms": 1000, "total_ms": 5, "ok": false, "reason": "ava1_unreachable", "cached_verdict": false},
            {"console": "a", "at_ms": 900, "total_ms": 5, "ok": true, "cached_verdict": false}]});
        assert_eq!(check(&v, 2000), Some(Check { at: 900, ok: true, resting: false }));
        assert_eq!(check(&v, 1000 + FRESH_MS), None);
        assert_eq!(check(&json!({"consoles": []}), 0), None);
    }

    #[test]
    fn an_answer_of_another_shape_is_none() {
        assert!(activity(&json!({"error": "no such route", "code": "not_found"})).is_none());
        assert!(activity(&json!({"active": {}, "finished": [], "seq": 1})).is_none());
    }
}
