//! Dragging the signs at the clock: the held one follows the pointer, the others make room at once and glide there.

use super::*;

/// What can be held: a program's tray icon or a block of the system group.
#[derive(Clone, PartialEq, Debug)]
pub(crate) enum Held { Tray(String), Sys(i32) }

pub(crate) struct Drag { held: Held, start: (i32, i32), grab: i32, cur: i32, moved: bool } // grab: where on the sign it was taken

thread_local! {
    static DRAG: RefCell<Option<Drag>> = const { RefCell::new(None) };
    static AT: RefCell<Vec<(Held, f32)>> = const { RefCell::new(Vec::new()) }; // where each was drawn last, only while something moves
    static STEP: Cell<(u64, f32)> = const { Cell::new((0, 0.0)) }; // the last frame, the part of the way this one goes
}

fn along(x: i32, y: i32) -> i32 { if vert() { y } else { x } }

/// The first px of the slot a hit `h` is in.
unsafe fn slot_start(l: &Layout, held: &Held, h: i32) -> i32 {
    match held {
        Held::Tray(_) => l.apps.0 + (h - TAPP - i32::from(!chevron_shown())).max(0) * sc(24),
        Held::Sys(k) => l.sys.0 + sysblocks::now().0.iter().find(|b| b.key == *k).map_or(0, |b| sc(b.x)),
    }
}

/// The button goes down on `h`: true when that is something to drag, its click then waits for the release.
pub(crate) unsafe fn hold(hwnd: HWND, h: i32, x: i32, y: i32) -> bool {
    let held = match tray_key(h) {
        Some(key) => Held::Tray(key),
        None if matches!(h, LANG | WIFI_I | VOL_I | BAT_I | DEV_I) && !vert() && !mac_dock() => Held::Sys(h),
        None => return false,
    };
    let grab = along(x, y) - slot_start(&bar_layout(hwnd), &held, h);
    DRAG.set(Some(Drag { held, start: (x, y), grab, cur: along(x, y), moved: false }));
    true
}

/// Which of `n` slots, `cell` px each, a sign starting at `left` px belongs to.
fn slot_at(left: i32, cell: i32, n: usize) -> usize {
    ((left + cell / 2).div_euclid(cell.max(1)).max(0) as usize).min(n.saturating_sub(1))
}

/// The pointer moved: true while a sign is being dragged.
pub(crate) unsafe fn track(hwnd: HWND, x: i32, y: i32) -> bool {
    let Some((held, left)) = DRAG.with_borrow_mut(|d| {
        let d = d.as_mut()?;
        d.cur = along(x, y);
        if !d.moved && ((x - d.start.0).abs() >= sc(5) || (y - d.start.1).abs() >= sc(5)) {
            d.moved = true;
        }
        d.moved.then(|| (d.held.clone(), d.cur - d.grab))
    }) else { return false };
    let l = bar_layout(hwnd);
    match held {
        Held::Sys(k) => sysblocks::drag(k, left - l.sys.0),
        Held::Tray(key) => {
            let icons = bar_idx();
            let slot = slot_at(left - l.apps.0 - sc(24) * tray_slot(0, chevron_shown()) as i32, sc(24), icons.len());
            let target = icons.get(slot).and_then(|&i| TAPPS.with_borrow(|t| t.get(i).map(|t| t.key.clone())));
            if let Some(t) = target.filter(|t| *t != key) { drag_shown(&key, &t); }
        }
    }
    true
}

/// The button went up, or the bar lost the pointer. What was held, and whether it was dragged: the new
/// order is then saved.
pub(crate) fn release() -> Option<(Held, bool)> {
    let d = DRAG.take()?;
    if d.moved {
        match d.held {
            Held::Tray(_) => save_shown(),
            Held::Sys(_) => sysblocks::save(),
        }
    }
    Some((d.held, d.moved))
}

/// The button is down on a sign, dragged or not yet.
pub(crate) fn holding() -> bool {
    DRAG.with_borrow(|d| d.is_some())
}

/// The sign that follows the pointer now.
pub(crate) fn lifted() -> Option<Held> {
    DRAG.with_borrow(|d| d.as_ref().filter(|d| d.moved).map(|d| d.held.clone()))
}

/// Once per painted frame, before `place`.
pub(crate) unsafe fn frame() {
    let now = now_ms();
    let ms = now.saturating_sub(STEP.get().0);
    STEP.set((now, if winrust_common::motion::enabled() { glide_part(ms) } else { 1.0 }));
}

/// Where to draw `held`, whose slot starts at `target`: under the pointer (kept in `lo..=hi`) while it is dragged, else a
/// step nearer to its slot. Nothing glides unless something was dragged: a bar that changes its length does not wobble.
pub(crate) fn place(held: &Held, target: i32, (lo, hi): (i32, i32)) -> i32 {
    let left = DRAG.with_borrow(|d| d.as_ref().filter(|d| d.moved && d.held == *held).map(|d| (d.cur - d.grab).clamp(lo, hi.max(lo))));
    AT.with_borrow_mut(|v| {
        if left.is_none() && v.is_empty() && lifted().is_none() { return target; }
        let i = v.iter().position(|e| e.0 == *held).unwrap_or_else(|| { v.push((held.clone(), target as f32)); v.len() - 1 });
        let at = &mut v[i].1;
        if let Some(x) = left {
            *at = x as f32;
            return x;
        }
        let d = target as f32 - *at;
        *at = if d.abs() < 1.0 { target as f32 } else { *at + d * STEP.get().1 };
        if *at != target as f32 { BUSY.set(true); }
        at.round() as i32
    })
}

/// After the signs are painted: forgets their places once all have arrived.
pub(crate) fn settle() {
    if !BUSY.get() && lifted().is_none() { AT.with_borrow_mut(|v| v.clear()); }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sign_takes_the_slot_it_covers_most() {
        assert_eq!([-90, 0, 11, 12, 35, 36, 500].map(|x| slot_at(x, 24, 3)), [0, 0, 0, 1, 1, 2, 2]);
        assert_eq!(slot_at(50, 24, 0), 0);
    }

    #[test]
    fn nothing_glides_until_something_was_dragged() {
        let k = Held::Sys(LANG);
        assert_eq!(place(&k, 40, (0, 100)), 40);
        assert_eq!(place(&k, 90, (0, 100)), 90);
        DRAG.set(Some(Drag { held: k.clone(), start: (0, 0), grab: 5, cur: 300, moved: true }));
        assert_eq!(place(&k, 40, (0, 100)), 100, "it does not leave the group");
        DRAG.take();
        STEP.set((0, 0.5));
        assert_eq!(place(&k, 40, (0, 100)), 70, "dropped, it glides from there");
        AT.take();
    }
}
