//! The programs' tray icons and the system group of the horizontal bar, each where a drag has put it.

use super::*;
use super::icons::battery_level;
use crate::tray::drag::{self, Held};

/// The sign under the pointer lies over the others, on a card of its own.
unsafe fn lift(dc: HDC, r: RECT) {
    winrust_common::dwrite::flush_text_frame();
    fill(dc, r, tray::hover::color(), sc(8));
}

pub(super) unsafe fn paint_tray(dc: HDC, l: &Layout, cr: RECT, hot: i32, has_chevron: bool) {
    drag::frame();
    let inset = bar_btn_inset();
    let bar = bar_idx();
    let held = drag::lifted();
    let slot = |k: usize| l.apps.0 + tray::tray_slot(k, has_chevron) as i32 * sc(24);
    let ends = (slot(0), slot(bar.len().saturating_sub(1)));
    TAPPS.with_borrow(|t| {
        // icons of one program move together: with several, none of them leaves its slot
        let up = |ix: usize| matches!(&held, Some(Held::Tray(k)) if *k == t[ix].key);
        let single = |ix: usize| bar.iter().filter(|&&i| t[i].key == t[ix].key).count() == 1;
        for lifted in [false, true] {
            for (k, &ix) in bar.iter().enumerate().filter(|&(_, &ix)| up(ix) == lifted) {
                let (key, ti) = (TAPP + k as i32 + 1, &t[ix]);
                let x = if single(ix) { drag::place(&Held::Tray(ti.key.clone()), slot(k), ends) } else { slot(k) };
                let cell = RECT { left: x, top: inset, right: x + sc(24), bottom: cr.bottom - inset };
                if lifted { lift(dc, cell); } else { glow(dc, key, hot == key, cell, pal().bg, pal().hover, sc(8)); }
                if ti.icon.is_null() { continue; }
                let r = tray::main_icon_bounds(cr, x);
                let size = r.right - r.left;
                icon_contrast::draw_tray(dc, r.left, r.top, ti, size);
                tray_attention(dc, ix, r.left, r.top, size);
            }
        }
    });
}

/// Language, network, sound, battery and the connected devices. Network, sound and battery open one panel, so those that
/// stand side by side have one halo, seen only under the pointer or while the panel is open.
pub(super) unsafe fn paint_sys(dc: HDC, l: &Layout, (top, bot): (i32, i32), hot: i32, fonts: [HFONT; 3]) {
    let (blocks, _) = sysblocks::now();
    let held = match drag::lifted() { Some(Held::Sys(k)) => Some(k), _ => None };
    let halo = |t: f32, p: f32| mix(mix(pal().bg, pal().hover, t), pal().accent, 0.5 * p);
    let open = matches!(fly::open_kind(), Some(fly::Kind::Quick | fly::Kind::Volume | fly::Kind::Wifi));
    let tg = hv(SYS_GRP, held.is_none() && (sysblocks::in_pill(hot) || open));
    let pg = press_t(WIFI_I).max(press_t(VOL_I)).max(press_t(BAT_I));
    let pill = halo(tg, pg);
    if held.is_none() && (tg > 0.01 || pg > 0.0) {
        for run in blocks.chunk_by(|a, b| sysblocks::in_pill(a.key) && sysblocks::in_pill(b.key)).filter(|r| sysblocks::in_pill(r[0].key)) {
            let (first, last) = (run[0], run[run.len() - 1]);
            fill(dc, RECT { left: l.sys.0 + sc(first.x + 2), top, right: l.sys.0 + sc(last.x + last.w + SYS_END), bottom: bot }, pill, sc(8));
        }
    }
    for lifted in [false, true] {
        for b in blocks.iter().filter(|b| (held == Some(b.key)) == lifted) {
            let w = sc(b.w);
            let x = drag::place(&Held::Sys(b.key), l.sys.0 + sc(b.x), (l.sys.0, l.sys.1 - w));
            let r = RECT { left: x, top, right: x + w, bottom: bot };
            let mut under = if sysblocks::in_pill(b.key) && held.is_none() { pill } else { pal().bg };
            if lifted {
                lift(dc, r);
                under = tray::hover::color();
            } else if b.key == LANG {
                glow(dc, LANG, hot == LANG, r, pal().bg, pal().hover, sc(8));
            } else if b.key == DEV_I {
                let (t, p) = (hv(DEV_I, hot == DEV_I || fly::is_open(fly::Kind::Bt)), press_t(DEV_I));
                if t > 0.01 || p > 0.0 { fill(dc, r, halo(t, p), sc(8)); }
            }
            paint_block(dc, b.key, r, under, fonts);
        }
    }
}

/// One block at `r`; `under` is the colour it stands on.
unsafe fn paint_block(dc: HDC, key: i32, r: RECT, under: u32, [f_txt, f_glyph, f_bold]: [HFONT; 3]) {
    let (x, mid, ink) = (r.left, (r.top + r.bottom) / 2, sysblocks::ink(key));
    let cell = |x: i32, w: i32| RECT { left: x, right: x + w, ..r };
    match key {
        LANG => {
            SelectObject(dc, f_bold);
            paint_language(dc, r, ink);
        }
        WIFI_I => net_icon_in(dc, x + sc(SYS_WIFI) / 2, mid, icon_sc(17), f_glyph, ink),
        VOL_I => {
            let (vol, muted) = VOL.get();
            let ink = if muted { sysblocks::alert() } else { ink };
            SelectObject(dc, f_glyph);
            if !crate::status::themes::speaker(dc, x + sc(SYS_VOL) / 2, mid, icon_sc(19).min(sc(SYS_VOL)), if opt(Opt::IconTiles) != 0 { ink } else { pal().text }) {
                let vg = if muted || vol == 0 { "\u{E74F}" } else if vol < 34 { "\u{E993}" } else if vol < 67 { "\u{E994}" } else { "\u{E995}" };
                text(dc, vg, r, ink, DT_CENTER);
            }
        }
        BAT_I => {
            let (pct, ac) = BAT.get();
            let col = sysblocks::battery_ink(pct, ac);
            let (bw, bh) = (icon_sc(SYS_BAT_W), icon_sc(11));
            let by = mid - bh / 2;
            if !crate::status::themes::battery(dc, x + (bw + sc(3)) / 2, mid, bw + sc(1), col) {
                fill(dc, RECT { left: x, top: by, right: x + bw, bottom: by + bh }, col, sc(4)); // outline
                fill(dc, RECT { left: x + sc(1), top: by + sc(1), right: x + bw - sc(1), bottom: by + bh - sc(1) }, under, sc(3));
                battery_level(dc, RECT { left: x, top: by, right: x + bw, bottom: by + bh }, pct, ac, col);
                fill(dc, RECT { left: x + bw + sc(1), top: by + sc(3), right: x + bw + sc(3), bottom: by + bh - sc(3) }, col, sc(1)); // terminal nub
            }
            SelectObject(dc, f_txt);
            text(dc, &format!("{pct}%"), cell(x + bw + sc(8), sc(SYS_BAT_PCT)), pal().text, DT_LEFT);
        }
        _ => {
            // the connected devices' batteries (mouse, headset, controller)
            let mut xd = x + sc(SYS_DEV_PAD);
            for d in crate::devbat::list() {
                SelectObject(dc, f_glyph);
                text(dc, d.glyph, cell(xd, sc(22)), ink, DT_CENTER);
                SelectObject(dc, f_txt);
                text(dc, &d.level(), cell(xd + sc(24), sc(SYS_DEV - 24)), if d.pct <= 15 { sysblocks::alert() } else { pal().text }, DT_LEFT);
                xd += sc(d.slot());
            }
        }
    }
}
