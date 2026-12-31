//! topbar: a message of Claude, Telegram or Discord in the island (crate::chats): the sender's picture with the
//! program's sign on it, the name and the text, on a wash of the program's colour. A click opens the program.
use super::*;
use crate::{chats::{self, App, Msg}, hues};
use windows_sys::Win32::Graphics::GdiPlus::*;

mod face;
mod sign;

const WIDTH: f32 = 340.0;
const TALL: (f32, f32) = (64.0, 80.0); // with one line of text, with two
const TEXT_X: i32 = 68;
const FACE: i32 = 40; // the sender's circle
const SIGN: i32 = 18; // the program's, on its corner
const SHOW_MS: u64 = 6000;
const ARM_MS: u64 = 300; // a click sooner than this was meant for what is under the card
const INK: u32 = 0xFF19_1919; // on the light hues
const WRAP: u32 = DT_WORDBREAK | DT_NOPREFIX | DT_EDITCONTROL;
const TYPE: f32 = 1.18; // the island's fonts made this much larger: a message is read, not glanced at

pub(super) struct Chat {
    msg: Msg,
    since: u64,
    until: u64,
    paused: Option<u64>,
    lines: u8,
    over: bool, // it folds away; still drawn until it is small
}

pub(super) fn hue(a: App) -> u32 {
    match a {
        App::Claude => hues::CLAY,
        App::Telegram => hues::SKY,
        App::Discord => hues::PLUM,
    }
}

impl Chat {
    /// `over`: the pointer is on it; `away`: a fullscreen app came.
    pub(super) fn hold(&mut self, now: u64, over: bool, away: bool) {
        if over {
            self.paused.get_or_insert(now);
        } else if let Some(start) = self.paused.take() {
            self.until += now.saturating_sub(start);
        }
        self.over |= away || self.paused.is_none() && now >= self.until;
    }
    pub(super) fn up(&self) -> bool {
        !self.over
    }
    pub(super) fn close(&mut self) {
        self.over = true;
    }
}

impl State {
    /// A message is on the screen; an open island hides it.
    pub(super) fn message(&self) -> bool {
        self.shown && !(self.hover || self.pinned) && self.chat.as_ref().is_some_and(|c| c.up())
    }
}

/// Takes what came; from the bar's thread, at every look of the island. `away`: a fullscreen app has the screen, and
/// what is not shown then is not shown later either (Windows' own list has it).
pub(super) unsafe fn news(away: bool) {
    let Some(mut msg) = chats::take().pop().filter(|_| !away && (on() || hud_on()) && !crate::quiet::on()) else { return };
    let dc = GetDC(null_mut());
    let (text, lines) = fit(dc, island_fonts(alert_scale() * TYPE).small, &msg.text, px(WIDTH as i32 - TEXT_X - 16));
    msg.text = text;
    ReleaseDC(null_mut(), dc);
    face::load(&msg.image);
    let t = now();
    ST.with_borrow_mut(|s| {
        s.chat = Some(Chat { msg, since: t, until: t + SHOW_MS, paused: None, lines, over: false });
        s.dirty = true;
    });
}

/// The text as far as two lines of `w` hold it, and how many it takes.
unsafe fn fit(dc: HDC, font: HFONT, s: &str, w: i32) -> (String, u8) {
    let (one, line) = text_size(dc, font, s);
    if one <= w {
        return (s.to_string(), 1);
    }
    let holds = |s: &str| winrust_common::dwrite::measure_text(dc, s, w, WRAP).1 <= line * 5 / 2;
    let all: Vec<char> = s.chars().take(400).collect();
    let cut = |n: usize| if n == all.len() && n == s.chars().count() { s.to_string() } else { all[..n].iter().collect::<String>().trim_end().to_string() + "…" };
    if holds(&cut(all.len())) {
        return (cut(all.len()), 2);
    }
    let (mut lo, mut hi) = (0, all.len());
    while hi - lo > 1 {
        let n = (lo + hi) / 2;
        if holds(&cut(n)) { lo = n } else { hi = n }
    }
    (cut(lo), 2)
}

fn px(v: i32) -> i32 {
    (v as f32 * SCALE.get() * alert_scale()).round() as i32
}

pub(super) fn dims(c: &Chat) -> (f32, f32) {
    let h = if c.lines > 1 { TALL.1 } else { TALL.0 };
    (WIDTH * alert_scale(), (h + if notch() { NOTCH_EXTRA } else { 0.0 }) * alert_scale())
}

/// The left button on the card: opens the program. True when the card took the click.
pub(super) unsafe fn click() -> bool {
    let t = now();
    let msg = ST.with_borrow_mut(|s| {
        let c = if s.message() { s.chat.as_mut()? } else { return None };
        if t < c.since + ARM_MS {
            return Some(None);
        }
        c.close();
        Some(Some(c.msg.clone()))
    });
    if let Some(Some(m)) = &msg {
        chats::open(m);
    }
    msg.is_some()
}

/// The wash behind the card.
pub(super) fn tint() -> Option<u32> {
    ST.with_borrow(|s| s.chat.as_ref().map(|c| hue(c.msg.app)))
}

pub(super) unsafe fn draw(dc: HDC, w: i32, h: i32, top: i32, bg: u32, white: u32) {
    let Some((m, lines)) = ST.with_borrow(|s| s.chat.as_ref().map(|c| (c.msg.clone(), c.lines))) else { return };
    let fonts = island_fonts(alert_scale() * TYPE);
    let c = hue(m.app);
    let mid = top + (h - top) / 2;
    let (d, x) = (px(FACE), px(14));
    let y = mid - d / 2;
    let own = crate::hues::of(&m.who);
    let letters = chats::initials(&m.who);
    let Some(g) = Canvas::new(dc) else { return };
    let claude = m.app == App::Claude;
    if face::draw(&g, x, y, d) {
        g.ring(x, y, d, px(2).max(1), c);
    } else {
        let sign = claude || letters.is_empty();
        g.disc(x, y, d, 0xFF00_0000 | if sign { c } else { own });
        if sign {
            sign::draw(&g, m.app, x, y, d, INK);
        }
    }
    let sd = px(SIGN);
    let (sx, sy, rim) = (x + d - sd + px(4), y + d - sd + px(3), px(2).max(1));
    if !claude {
        g.disc(sx - rim, sy - rim, sd + 2 * rim, 0xFF00_0000 | swap(bg));
        g.disc(sx, sy, sd, 0xFF00_0000 | c);
        sign::draw(&g, m.app, sx, sy, sd, INK);
    }
    drop(g);
    if !claude && !letters.is_empty() && !face::there() {
        SelectObject(dc, fonts.semi);
        text(dc, &letters, RECT { left: x, top: y, right: x + d - px(5), bottom: y + d - px(3) }, swap(INK & 0xFF_FFFF), DT_CENTER);
    }
    let (name_h, line_h) = (px(20), px(17));
    let block = name_h + line_h * lines as i32;
    let r = RECT { left: px(TEXT_X), top: mid - block / 2, right: w - px(16), bottom: mid - block / 2 + name_h };
    SelectObject(dc, fonts.title);
    text(dc, &m.who, r, white, DT_LEFT);
    SelectObject(dc, fonts.small);
    let r = RECT { top: r.bottom, bottom: r.bottom + line_h * lines as i32, ..r };
    let ink = mix(white, bg, 0.12);
    if lines > 1 {
        winrust_common::dwrite::draw_text(dc, &m.text, r, ink, WRAP);
    } else {
        text(dc, &m.text, r, ink, DT_LEFT);
    }
}

/// COLORREF <-> 0xRRGGBB.
pub(super) fn swap(c: u32) -> u32 {
    (c & 255) << 16 | (c & 0xFF00) | (c >> 16 & 255)
}

/// GDI+ on the frame, with smooth edges.
pub(super) struct Canvas(*mut GpGraphics);

impl Canvas {
    unsafe fn new(dc: HDC) -> Option<Self> {
        let mut g = null_mut();
        if GdipCreateFromHDC(dc, &mut g) != 0 || g.is_null() {
            return None;
        }
        GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
        GdipSetPixelOffsetMode(g, PixelOffsetModeHalf);
        Some(Self(g))
    }
    unsafe fn disc(&self, x: i32, y: i32, d: i32, argb: u32) {
        let mut b = null_mut();
        GdipCreateSolidFill(argb, &mut b);
        GdipFillEllipse(self.0, b as *mut GpBrush, x as f32, y as f32, d as f32, d as f32);
        GdipDeleteBrush(b as *mut GpBrush);
    }
    unsafe fn ring(&self, x: i32, y: i32, d: i32, t: i32, rgb: u32) {
        let mut p = null_mut();
        GdipCreatePen1(0xFF00_0000 | rgb, t as f32, UnitPixel, &mut p);
        let i = t as f32 / 2.0;
        GdipDrawEllipse(self.0, p, x as f32 + i, y as f32 + i, d as f32 - 2.0 * i, d as f32 - 2.0 * i);
        GdipDeletePen(p);
    }
}

impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe { GdipDeleteGraphics(self.0) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chat() -> Chat {
        let msg = Msg { app: App::Discord, aumid: String::new(), who: "leo".into(), text: String::new(), image: String::new() };
        Chat { msg, since: 0, until: 100, paused: None, lines: 1, over: false }
    }

    #[test]
    fn a_pointer_on_the_card_keeps_it() {
        let mut c = chat();
        for (now, over) in [(90, true), (500, true), (500, false), (509, false)] {
            c.hold(now, over, false);
            assert!(c.up());
        }
        c.hold(510, false, false);
        assert!(!c.up());
        let mut c = chat();
        c.hold(1, true, true); // a fullscreen app
        assert!(!c.up());
    }

    #[test]
    fn each_program_has_a_colour_of_its_own() {
        let all = [App::Claude, App::Telegram, App::Discord].map(hue);
        assert!(all[0] != all[1] && all[1] != all[2] && all[0] != all[2]);
        assert_eq!(swap(swap(0x123456)), 0x123456);
    }
}
