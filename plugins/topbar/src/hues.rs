//! The calm colours of the signs at the clock (Opt::IconTiles): one hue per sign, the same lightness for all, so the
//! row reads as one set. Pure.

/// 0xRRGGBB, for a dark bar.
pub(crate) const CLAY: u32 = 0xE08668;
pub(crate) const SAGE: u32 = 0x9CC48A;
pub(crate) const SKY: u32 = 0x8AB4D8;
pub(crate) const SAND: u32 = 0xE0B36A;
pub(crate) const PLUM: u32 = 0xC3A0DC;
pub(crate) const TEAL: u32 = 0x74C2B4;
pub(crate) const ROSE: u32 = 0xE39AAE;
/// Something wants attention: unread, muted, nearly empty.
pub(crate) const ALERT: u32 = 0xF0645A;

const ALL: [u32; 7] = [CLAY, SAGE, SKY, SAND, PLUM, TEAL, ROSE];

/// Hue in degrees and saturation 0..1 of 0xRRGGBB.
pub(crate) fn hue(c: u32) -> (f32, f32) {
    let [r, g, b] = [16, 8, 0].map(|s| ((c >> s) & 255) as f32);
    let (hi, lo) = (r.max(g).max(b), r.min(g).min(b));
    let d = hi - lo;
    if d <= 0.0 { return (0.0, 0.0); }
    let h = if hi == r { (g - b) / d } else if hi == g { 2.0 + (b - r) / d } else { 4.0 + (r - g) / d };
    ((h * 60.0).rem_euclid(360.0), d / hi)
}

pub(crate) fn apart(a: f32, b: f32) -> f32 {
    let d = (a - b).abs() % 360.0;
    d.min(360.0 - d)
}

/// The colour of the set nearest to `c`; None for a grey one.
pub(crate) fn nearest(c: u32) -> Option<u32> {
    let (h, s) = hue(c);
    if s < 0.15 { return None; }
    ALL.into_iter().min_by(|&a, &b| apart(hue(a).0, h).total_cmp(&apart(hue(b).0, h)))
}

/// A colour of the set for a name: always the same one.
pub(crate) fn of(name: &str) -> u32 {
    ALL[name.bytes().fold(7u32, |h, b| h.wrapping_mul(31).wrapping_add(b as u32)) as usize % ALL.len()]
}

/// Programs whose tray icon is often white or drawn in several colours: the colour people know them by.
pub(crate) fn known(exe: &str) -> Option<u32> {
    Some(match exe {
        "telegram.exe" | "ayugram.exe" => SKY,
        "discord.exe" | "discordptb.exe" | "discordcanary.exe" => PLUM,
        "steam.exe" | "steamwebhelper.exe" => TEAL,
        _ => return None,
    })
}

/// The same hue for a bar of this kind: a light one needs a darker ink.
pub(crate) fn on_bar(c: u32, light: bool) -> u32 {
    if !light { return c; }
    [16, 8, 0].iter().fold(0, |v, s| v | ((((c >> s) & 255) * 11 / 20) << s))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_colour_goes_to_its_own_kin() {
        assert_eq!(nearest(0x2AABEE), Some(SKY));
        assert_eq!(nearest(0x4CAF50), Some(SAGE));
        assert_eq!(nearest(0xFF3B30), Some(CLAY));
        assert_eq!(nearest(0x808080), None);
        for c in ALL { assert_eq!(nearest(c), Some(c)); }
    }

    #[test]
    fn a_light_bar_gets_a_darker_ink() {
        assert_eq!(on_bar(SKY, false), SKY);
        let (l, d) = (on_bar(SKY, true), SKY);
        assert!([16, 8, 0].iter().all(|s| (l >> s) & 255 < (d >> s) & 255));
    }
}
