//! Tray icons in one look (Opt::IconTiles): the program's sign without its plate, all of one size, in one calm colour.
//! An unread dot stays: it is found, cut out of the picture and drawn again, the same for every program. Pure pixel work.

use crate::{hues, icon_tile};

/// How much of the slot the sign takes.
const FILL: f32 = 0.96;
/// The dot's radius and the gap around it, as parts of the icon's side.
const DOT: f32 = 0.19;
const RING: f32 = 0.26;

fn plain(p: u32) -> u32 {
    let a = p >> 24;
    if a == 0 { return 0; }
    [16, 8, 0].iter().fold(0, |v, s| v | (((p >> s) & 255) * 255 / a).min(255) << s)
}

/// Red, or an orange close to it, as unread marks are.
fn reddish(p: u32) -> bool {
    if p >> 24 < 128 { return false; }
    let c = plain(p);
    let (h, s) = hues::hue(c);
    s > 0.5 && hues::apart(h, 5.0) < 20.0 && c >> 16 > 110
}

/// The unread dots of an icon: the corner (0/1 across, 0/1 down), the middle and the radius of each. A red program icon
/// has none: a dot is small, round and off the middle.
fn dots(src: &[u32], n: usize) -> Vec<((usize, usize), (f32, f32, f32))> {
    let ink = src.iter().filter(|&&p| p >> 24 >= 128).count();
    let red: Vec<usize> = (0..n * n).filter(|&i| reddish(src[i])).collect();
    if red.len() * 100 > ink * 40 { return Vec::new(); }
    let mut out = Vec::new();
    for corner in [(0, 0), (1, 0), (0, 1), (1, 1)] {
        let part: Vec<(usize, usize)> = red.iter().map(|i| (i % n, i / n)).filter(|&(x, y)| (x * 2 / n, y * 2 / n) == corner).collect();
        if part.len() * 1000 < n * n * 12 { continue; }
        let (x0, x1) = (part.iter().map(|p| p.0).min().unwrap(), part.iter().map(|p| p.0).max().unwrap() + 1);
        let (y0, y1) = (part.iter().map(|p| p.1).min().unwrap(), part.iter().map(|p| p.1).max().unwrap() + 1);
        let (w, h) = ((x1 - x0) as f32, (y1 - y0) as f32);
        let (cx, cy) = (x0 as f32 + w / 2.0, y0 as f32 + h / 2.0);
        let half = n as f32 / 2.0;
        // a count written on the dot leaves holes in it
        let round = part.len() as f32 > w * h * 0.4 && w.min(h) > w.max(h) * 0.6;
        if round && (cx - half).abs() > half * 0.2 && (cy - half).abs() > half * 0.2 {
            out.push((corner, (cx, cy, w.max(h) / 2.0)));
        }
    }
    out
}

/// The colour a sign gets: the one the program is known by, else the nearest to its picture's; None: it is black and white.
fn own_hue(exe: &str, src: &[u32]) -> Option<u32> {
    if let Some(c) = hues::known(exe) { return Some(c); }
    let (mut sum, mut all) = ([0f32; 3], 0usize);
    let mut coloured = 0usize;
    for &p in src.iter().filter(|&&p| p >> 24 >= 128) {
        all += 1;
        let c = plain(p);
        let (_, s) = hues::hue(c);
        if s < 0.25 { continue; }
        coloured += 1;
        (0..3).for_each(|i| sum[i] += ((c >> (16 - 8 * i)) & 255) as f32);
    }
    if coloured * 100 < all * 12 || coloured == 0 { return None; }
    let m = sum.map(|v| (v / coloured as f32) as u32);
    hues::nearest(m[0] << 16 | m[1] << 8 | m[2])
}

/// The icon `src` (`n` x `n`, premultiplied ARGB) of the program `exe` as a sign `size` px wide, premultiplied ARGB.
/// `text` is the bar's own ink, for a program without a colour. None: nothing to show.
pub(crate) fn sign(src: &[u32], n: usize, size: usize, exe: &str, text: u32, light: bool) -> Option<Vec<u32>> {
    let dots = dots(src, n);
    let mut art = src.to_vec();
    for &(_, (cx, cy, r)) in &dots {
        let r = r * 1.12 + 1.0;
        for (i, p) in art.iter_mut().enumerate() {
            let (dx, dy) = ((i % n) as f32 + 0.5 - cx, (i / n) as f32 + 0.5 - cy);
            if dx * dx + dy * dy <= r * r { *p = 0; }
        }
    }
    let ink = own_hue(exe, &art).map_or(text, |c| hues::on_bar(c, light));
    // the darker parts of a picture that is drawn whole (Steam's disc) stay well behind the sign on them
    let dim = |c: u32| [16, 8, 0].iter().fold(0, |v, s| v | ((((c >> s) & 255) * 3 + if light { 255 } else { 25 } * 7) / 10) << s);
    let look = icon_tile::Look { tile: 0, edge: 0, light: ink, accent: dim(ink), square: false };
    let g = icon_tile::glyph(&art, n, look)?;
    let b = icon_tile::bounds(n, |i| g[i].1 > 0.25)?;
    let (w, h) = ((b[2] - b[0]) as f32, (b[3] - b[1]) as f32);
    let s = size as f32;
    let k = w.max(h) / (s * FILL); // source pixels per pixel of the sign
    let (cx, cy) = (b[0] as f32 + w / 2.0, b[1] as f32 + h / 2.0);
    let steps = (k.ceil() as usize).clamp(4, 8);
    let alert = hues::on_bar(hues::ALERT, light);
    let alert = [16, 8, 0].map(|v| ((alert >> v) & 255) as f32);
    let at_corner = |c: usize| if c == 0 { s * DOT } else { s - s * DOT };
    let mut out = Vec::with_capacity(size * size);
    for i in 0..size * size {
        let (mut sum, mut cover) = ([0f32; 3], 0f32);
        for j in 0..steps * steps {
            let at = |v: usize, c: usize| v as f32 + (c as f32 + 0.5) / steps as f32;
            let (x, y) = (at(i % size, j % steps), at(i / size, j / steps));
            let near = dots.iter().map(|&((h, v), _)| ((x - at_corner(h)).powi(2) + (y - at_corner(v)).powi(2)).sqrt()).fold(f32::MAX, f32::min);
            let (c, a) = if near <= s * DOT {
                (alert, 1.0)
            } else if near <= s * RING {
                continue;
            } else {
                let (sx, sy) = ((x - s / 2.0) * k + cx, (y - s / 2.0) * k + cy);
                if sx < 0.0 || sy < 0.0 || sx as usize >= n || sy as usize >= n { continue; }
                g[sy as usize * n + sx as usize]
            };
            (0..3).for_each(|i| sum[i] += c[i] * a);
            cover += a;
        }
        let all = (steps * steps) as f32;
        let ch = |i: usize| (sum[i] / all).round() as u32;
        out.push(((cover * 255.0 / all).round() as u32) << 24 | ch(0) << 16 | ch(1) << 8 | ch(2));
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const N: usize = 48;
    const TEXT: u32 = 0xEFEFEF;

    fn icon(f: impl Fn(i32, i32) -> u32) -> Vec<u32> {
        (0..N * N).map(|i| f((i % N) as i32 - 24, (i / N) as i32 - 24)).collect()
    }

    fn at(t: &[u32], x: usize, y: usize) -> u32 {
        t[y * 32 + x]
    }

    #[test]
    fn a_plate_goes_and_its_colour_moves_to_the_sign() {
        let src = icon(|x, y| if x.abs() < 9 && y.abs() < 9 { 0xFFFF_FFFF } else if x * x + y * y < 23 * 23 { 0xFF2A_ABEE } else { 0 });
        let t = sign(&src, N, 32, "a.exe", TEXT, false).unwrap();
        assert_eq!(at(&t, 16, 16), 0xFF00_0000 | hues::SKY);
        assert_eq!(at(&t, 3, 16), 0xFF00_0000 | hues::SKY, "the sign fills the slot");
    }

    #[test]
    fn a_white_icon_keeps_the_bars_ink_unless_the_program_is_known() {
        let src = icon(|x, y| if x.abs() < 14 && y.abs() < 14 { 0xFFFF_FFFF } else { 0 });
        assert_eq!(at(&sign(&src, N, 32, "a.exe", TEXT, false).unwrap(), 16, 16), 0xFFEF_EFEF);
        assert_eq!(at(&sign(&src, N, 32, "telegram.exe", TEXT, false).unwrap(), 16, 16), 0xFF00_0000 | hues::SKY);
    }

    #[test]
    fn an_unread_dot_stays_in_its_corner() {
        let src = |dot: bool| icon(|x, y| if dot && (x - 15).pow(2) + (y + 15).pow(2) < 64 { 0xFFFF_3B30 } else if x.abs() < 18 && y.abs() < 18 { 0xFFFF_FFFF } else { 0 });
        let t = sign(&src(true), N, 32, "discord.exe", TEXT, false).unwrap();
        assert_eq!(at(&t, 26, 5), 0xFF00_0000 | hues::ALERT);
        assert_eq!(at(&t, 8, 24), 0xFF00_0000 | hues::PLUM);
        let t = sign(&src(false), N, 32, "discord.exe", TEXT, false).unwrap();
        assert!(t.iter().all(|&p| p >> 24 == 0 || p & 0xFF_FFFF != hues::ALERT));
    }

    #[test]
    fn a_red_program_has_no_dot() {
        let src = icon(|x, y| if x * x + y * y < 20 * 20 { 0xFFE0_2020 } else { 0 });
        assert!(dots(&src, N).is_empty());
        assert_eq!(at(&sign(&src, N, 32, "a.exe", TEXT, false).unwrap(), 16, 16), 0xFF00_0000 | hues::CLAY);
    }

    #[test]
    fn an_empty_icon_gives_nothing() {
        assert!(sign(&[0; N * N], N, 32, "a.exe", TEXT, false).is_none()); // Telegram blinks with one
    }
}
