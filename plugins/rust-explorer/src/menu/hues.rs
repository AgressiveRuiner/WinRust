//! The calm colours of the glyphs in our menus: one hue per kind of command, the same lightness for all. They come with
//! the taskbar's "App icons in one look" (`topbar-icon-tiles.txt` = 1), as the signs at the clock do; without it, or on a
//! light menu, the glyphs keep the style's grey. The table is pure.
use std::path::PathBuf;

const CLAY: u32 = 0xE08668;
const SAGE: u32 = 0x9CC48A;
const SKY: u32 = 0x8AB4D8;
const SAND: u32 = 0xE0B36A;
const PLUM: u32 = 0xC3A0DC;
const TEAL: u32 = 0x74C2B4;
const ROSE: u32 = 0xE39AAE;
const LIME: u32 = 0xC5C478;

/// 0xRRGGBB of a glyph; None: it stays grey.
fn hue(glyph: &str) -> Option<u32> {
    Some(match glyph.chars().next()? {
        // how things look and are ordered, information
        '\u{E890}' | '\u{E80A}' | '\u{E8A9}' | '\u{E8CB}' | '\u{E7F4}' | '\u{E8C8}' | '\u{E943}' | '\u{E946}' | '\u{E7B3}' => SKY,
        '\u{E72C}' | '\u{E896}' | '\u{E74A}' | '\u{E74B}' => SAGE, // again, take out, order
        '\u{E8E5}' | '\u{E8A7}' | '\u{E838}' | '\u{E8B7}' | '\u{E8F4}' | '\u{E7A7}' | '\u{E7A6}' | '\u{E70F}' | '\u{E7AC}' | '\u{E787}' => SAND, // open, folders, undo, edit
        '\u{E710}' | '\u{E77F}' | '\u{E7EF}' | '\u{E74D}' => CLAY, // new, paste, administrator, delete
        '\u{E771}' | '\u{E790}' | '\u{E8AC}' | '\u{E8D2}' | '\u{E718}' => PLUM, // personalize, names, pin
        '\u{E756}' | '\u{E71B}' | '\u{E72D}' => TEAL, // terminal, links, share
        '\u{E950}' | '\u{E8C6}' => ROSE, // hardware, cut
        '\u{E928}' | '\u{E9D9}' | '\u{E7C3}' => LIME, // numbers, types
        _ => return None,
    })
}

fn dark(bg: u32) -> bool { ((bg & 255) * 299 + (bg >> 8 & 255) * 587 + (bg >> 16 & 255) * 114) / 1000 < 110 }

/// The COLORREF for `glyph` on a menu of colour `bg` (a COLORREF too).
pub(super) fn ink(glyph: &str, bg: u32) -> Option<u32> {
    let c = hue(glyph).filter(|_| dark(bg) && super::one_look())?;
    Some((c & 255) << 16 | c & 0xFF00 | c >> 16)
}

/// The colours of a menu. In the one look a dark menu is a card: a shade above the windows and the wallpaper it lies on, with
/// an edge, and its captions are light enough to read. Otherwise they are the style's own.
#[derive(Clone, Copy)]
pub(super) struct Face { pub bg: u32, pub hover: u32, pub line: u32, pub edge: u32, pub text: u32, pub dim: u32 }

pub(super) fn face() -> Face {
    let p = crate::ui::pal();
    let up = |k: f32| winrust_common::style::mix(p.bg, p.text, k);
    if super::one_look() && dark(p.bg) {
        Face { bg: up(0.085), hover: up(0.165), line: up(0.18), edge: up(0.24), text: p.text, dim: up(0.8) }
    } else {
        Face { bg: p.bg, hover: p.hover, line: p.line, edge: up(0.16), text: p.text, dim: p.dim }
    }
}

/// The taskbar's switch, read once per menu.
pub(super) fn switched_on() -> bool {
    let file = PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join("topbar-icon-tiles.txt");
    std::fs::read_to_string(file).is_ok_and(|s| s.trim() == "1")
}

#[cfg(test)]
#[test]
fn colours_only_what_is_known_on_a_dark_menu() {
    assert_eq!(hue("\u{E72C}"), Some(SAGE));
    assert_eq!((hue(""), hue("\u{E712}")), (None, None));
    assert!(dark(0x161616) && !dark(0xF0F5F7));
}
