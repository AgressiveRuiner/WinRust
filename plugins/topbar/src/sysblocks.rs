//! topbar: the language, network, sound, battery and devices at the clock: their order (the user drags them), their
//! places and their colours. A side bar and the Mac dock keep the built-in order.

use super::*;

const ORDER: [(i32, &str); 5] = [(LANG, "language"), (WIFI_I, "network"), (VOL_I, "sound"), (BAT_I, "battery"), (DEV_I, "devices")];
const FILE: &str = "topbar-sys-order.txt";

/// One block: its key, where it starts in the group and its length, unscaled.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Block { pub(crate) key: i32, pub(crate) x: i32, pub(crate) w: i32 }

/// Network, sound and battery share one panel, and one halo where they stand side by side.
pub(crate) fn in_pill(key: i32) -> bool {
    matches!(key, WIFI_I | VOL_I | BAT_I)
}

/// The blocks that `width` gives a length to, in `order`, and the length of the whole group.
pub(crate) fn place(order: &[i32], width: impl Fn(i32) -> i32) -> (Vec<Block>, i32) {
    let shown: Vec<(i32, i32)> = order.iter().map(|&k| (k, width(k))).filter(|b| b.1 > 0).collect();
    let (mut x, mut out) = (0, Vec::with_capacity(shown.len()));
    for (i, &(key, w)) in shown.iter().enumerate() {
        let after_dev = i > 0 && shown[i - 1].0 == DEV_I;
        // the battery is drawn at the very start of its block, the others in the middle of theirs
        let bare_battery = key == BAT_I && !(i > 0 && in_pill(shown[i - 1].0));
        if key == DEV_I || after_dev || bare_battery { x += SYS_DEV_GAP; }
        out.push(Block { key, x, w });
        x += w;
        if in_pill(key) && !shown.get(i + 1).is_some_and(|b| in_pill(b.0)) { x += SYS_END; }
    }
    (out, x)
}

/// The block at `d`: the space between two belongs to the nearer one.
pub(crate) fn at(blocks: &[Block], d: i32) -> Option<i32> {
    let i = blocks.windows(2).position(|p| d < (p[0].x + p[0].w + p[1].x) / 2).unwrap_or(blocks.len().checked_sub(1)?);
    Some(blocks[i].key)
}

/// `order` with `key` in the place where it starts nearest to `left`. Only the pointer decides, not where the block
/// stands now, so blocks of different lengths do not jump back and forth under it.
pub(crate) fn moved(order: &[i32], key: i32, left: i32, width: impl Fn(i32) -> i32) -> Vec<i32> {
    let rest: Vec<i32> = order.iter().copied().filter(|&k| k != key).collect();
    (0..=rest.len()).map(|i| { let mut v = rest.clone(); v.insert(i, key); v })
        .min_by_key(|v| place(v, &width).0.iter().find(|b| b.key == key).map_or(0, |b| (b.x - left).abs()))
        .unwrap_or_default()
}

/// The saved order; a name it lacks (a newer version's) keeps its built-in place at the end.
fn parse(s: &str) -> Vec<i32> {
    let mut v: Vec<i32> = Vec::new();
    for k in s.lines().filter_map(|l| ORDER.iter().find(|o| o.1 == l.trim()).map(|o| o.0)).chain(ORDER.map(|o| o.0)) {
        if !v.contains(&k) { v.push(k); }
    }
    v
}

thread_local! { static NOW: RefCell<Option<Vec<i32>>> = const { RefCell::new(None) }; }

fn order() -> Vec<i32> {
    if vert() || mac_dock() { return parse(""); }
    NOW.with_borrow_mut(|o| o.get_or_insert_with(|| parse(&if cfg!(test) { String::new() } else { std::fs::read_to_string(appdata_file(FILE)).unwrap_or_default() })).clone())
}

fn width(key: i32) -> i32 {
    match key {
        LANG => lang_slot(),
        WIFI_I => net_slot(),
        VOL_I => vol_slot(),
        BAT_I => if BAT.get().0 >= 0 { SYS_BAT } else { 0 },
        _ => if vert() { 0 } else { dev_pill(&devbat::list()) }, // the side bar is too narrow for them
    }
}

/// The blocks as they stand now and the group's length, unscaled.
pub(crate) fn now() -> (Vec<Block>, i32) {
    place(&order(), width)
}

/// Where the middle of `key` is from the group's start, in px.
pub(crate) fn middle(key: i32) -> i32 {
    now().0.iter().find(|b| b.key == key).map_or(0, |b| sc(b.x) + sc(b.w) / 2)
}

/// `key`, held by the pointer, starts at `left` px from the group's start.
pub(crate) fn drag(key: i32, left: i32) {
    let left = (left as f32 / display_scale().max(0.1)).round() as i32;
    let v = moved(&order(), key, left, width);
    NOW.set(Some(v));
}

pub(crate) fn save() {
    let names: Vec<&str> = order().iter().filter_map(|k| ORDER.iter().find(|o| o.0 == *k).map(|o| o.1)).collect();
    let _ = std::fs::write(appdata_file(FILE), names.join("\n"));
}

pub(crate) fn reset() {
    let _ = std::fs::remove_file(appdata_file(FILE));
    NOW.set(None);
}

/// A colour of `hues` as the bar's painters take it.
pub(crate) fn hue(c: u32) -> u32 {
    let c = hues::on_bar(c, system_theme::is_light_bg(pal().bg));
    (c & 255) << 16 | (c & 0xFF00) | (c >> 16) & 255
}

/// The colour of a block's sign: the bar's ink, or a calm hue of its own with "App icons in one look" on.
pub(crate) fn ink(key: i32) -> u32 {
    if opt(Opt::IconTiles) == 0 { return pal().text; }
    match key {
        WIFI_I => hue(hues::SKY),
        VOL_I => hue(hues::CLAY),
        BAT_I => hue(hues::SAGE),
        DEV_I => hue(hues::PLUM),
        _ => pal().text,
    }
}

/// Unread, muted, nearly empty.
pub(crate) fn alert() -> u32 {
    if opt(Opt::IconTiles) == 0 { BAD } else { hue(hues::ALERT) }
}

/// The PC's battery: `battery_color`'s states, in the calm hues when they are on.
pub(crate) fn battery_ink(pct: i32, ac: bool) -> u32 {
    let c = battery_color(pct, ac, SAVER.load(Relaxed), ink(BAT_I));
    match c {
        _ if opt(Opt::IconTiles) == 0 => c,
        GOOD => ink(BAT_I),
        WARN => hue(hues::SAND),
        BAD => alert(),
        _ => c,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const W: fn(i32) -> i32 = |k| match k { LANG => 42, WIFI_I => 32, VOL_I => 22, BAT_I => 70, _ => 30 };

    fn keys(b: &[Block]) -> Vec<i32> { b.iter().map(|b| b.key).collect() }

    #[test]
    fn the_built_in_order_stands_where_it_always_did() {
        let (b, len) = place(&parse(""), W);
        assert_eq!(b.iter().map(|b| b.x).collect::<Vec<_>>(), [0, 42, 74, 96, 96 + 70 + SYS_END + SYS_DEV_GAP]);
        assert_eq!(len, 42 + sys_pills(124, 30));
        assert_eq!(place(&parse(""), |k| if k == DEV_I { 30 } else { 0 }).1, sys_pills(0, 30));
    }

    #[test]
    fn a_saved_order_is_read_whole_whatever_it_lacks() {
        assert_eq!(parse("battery\nnonsense\nlanguage\nbattery"), [BAT_I, LANG, WIFI_I, VOL_I, DEV_I]);
    }

    #[test]
    fn a_dragged_block_lands_under_the_pointer_and_stays() {
        let start = parse("");
        assert_eq!(moved(&start, BAT_I, 0, W)[0], BAT_I);
        assert_eq!(moved(&start, LANG, 900, W).last(), Some(&LANG));
        for left in -20..260 {
            for key in start.clone() {
                let v = moved(&start, key, left, W);
                assert_eq!(moved(&v, key, left, W), v, "no jumping back at {left}");
                assert_eq!(v.len(), 5);
            }
        }
    }

    #[test]
    fn every_block_is_hit_where_it_is_drawn() {
        for order in [parse(""), vec![DEV_I, BAT_I, LANG, VOL_I, WIFI_I]] {
            let (b, _) = place(&order, W);
            assert_eq!(keys(&b), order);
            for b1 in &b { assert!((b1.x..b1.x + b1.w).all(|d| at(&b, d) == Some(b1.key))); }
        }
        assert_eq!(at(&[], 5), None);
    }
}
