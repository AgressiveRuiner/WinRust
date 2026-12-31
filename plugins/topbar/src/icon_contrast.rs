use super::*;

// Keep original handles owned by the app and tray caches. Only the temporary variants are ours.
struct Variant(HICON);
impl Drop for Variant {
    fn drop(&mut self) {
        if !self.0.is_null() { unsafe { DestroyIcon(self.0); } }
    }
}

thread_local! {
    static ICONS: RefCell<HashMap<(usize, i32, u32, u32, bool), Variant>> = RefCell::new(HashMap::new());
}

fn is_colored(p: u32) -> bool {
    let a = p >> 24;
    if a < 32 { return false; }
    let (r, g, b) = ((p >> 16) & 255, (p >> 8) & 255, p & 255);
    (r.max(g).max(b) - r.min(g).min(b)) * 255 > a * 24
}

// The DIB contains premultiplied BGRA. Ignore faint edges when deciding whether a glyph
// disappears into its background. Never flatten a colourful logo or an opaque tile.
// When `allow_badge` is true (system tray icons), a small coloured notification dot (<= 30%
// of opaque pixels) does not prevent recolouring the dominant faint monochrome glyph, and
// the coloured badge pixels themselves are kept untouched.
fn adapt(pixels: &mut [u32], bg: u32, text: u32, allow_badge: bool) -> bool {
    let light = crate::system_theme::is_light_bg(bg);
    let faint = |p: u32| {
        let a = p >> 24;
        let (r, g, b) = ((p >> 16) & 255, (p >> 8) & 255, p & 255);
        if light { r.min(g).min(b) * 100 >= a * 81 } else { r.max(g).max(b) * 100 <= a * 24 }
    };
    let mut ink = 0;
    let mut mono = 0;
    let mut lost = 0;
    let mut colored = 0;
    for &p in pixels.iter() {
        let a = p >> 24;
        let col = is_colored(p);
        if col && !allow_badge {
            return false; // a coloured logo: leave the whole icon as it is
        }
        if a >= 96 {
            ink += 1;
            if col {
                colored += 1;
            } else {
                mono += 1;
                if faint(p) { lost += 1; }
            }
        }
    }
    if ink == 0 || mono == 0 || ink * 100 > pixels.len() * 85 || colored * 100 > ink * 30 || lost * 100 < mono * 78 {
        return false;
    }
    for p in pixels {
        let a = *p >> 24;
        if a != 0 && !is_colored(*p) && faint(*p) {
            let channel = |shift: u32| (((text >> shift) & 255) * a + 127) / 255;
            *p = (a << 24) | (channel(0) << 16) | (channel(8) << 8) | channel(16);
        }
    }
    true
}

/// An icon of the 32-bit bitmap `bmp`, which stays the caller's.
unsafe fn icon_from(bmp: HBITMAP, size: i32) -> HICON {
    let zeros = vec![0u16; ((size + 15) / 16 * size) as usize];
    let mask = CreateBitmap(size, size, 1, 1, zeros.as_ptr().cast());
    if mask.is_null() { return null_mut(); }
    let info = ICONINFO { fIcon: 1, hbmColor: bmp, hbmMask: mask, ..zeroed() };
    let icon = CreateIconIndirect(&info);
    DeleteObject(mask);
    icon
}

const TILE_SOURCE: i32 = 96; // the icon is read this big, then the glyph is fitted to the tile

/// The icon read `TILE_SOURCE` px big and drawn anew by `draw`.
unsafe fn remake(icon: HICON, size: i32, draw: impl FnOnce(&[u32], usize, usize) -> Option<Vec<u32>>) -> Variant {
    let dc = CreateCompatibleDC(null_mut());
    if dc.is_null() { return Variant(null_mut()); }
    let n = TILE_SOURCE;
    let (src, src_bits) = back_buffer(dc, n, n, true);
    let mut out = None;
    if !src_bits.is_null() {
        src_bits.write_bytes(0, (n * n) as usize);
        let old = SelectObject(dc, src);
        let ok = crate::mac::draw_icon_temp(dc, icon, 0.0, 0.0, n as f32);
        GdiFlush();
        SelectObject(dc, old);
        if ok { out = draw(std::slice::from_raw_parts(src_bits, (n * n) as usize), n as usize, size as usize); }
    }
    if !src.is_null() { DeleteObject(src); }
    let mut result = null_mut();
    if let Some(px) = out {
        let (bmp, bits) = back_buffer(dc, size, size, true);
        if !bits.is_null() {
            std::ptr::copy_nonoverlapping(px.as_ptr(), bits, px.len());
            GdiFlush();
            result = icon_from(bmp, size);
        }
        if !bmp.is_null() { DeleteObject(bmp); }
    }
    DeleteDC(dc);
    Variant(result)
}

struct Tile { icon: Variant, hash: u64, seen: u64 }

thread_local! {
    static TILES: RefCell<HashMap<(usize, i32, [u32; 3], bool, bool), Tile>> = RefCell::new(HashMap::new());
}

/// The app icon `icon` as a tile in the style's colours (Opt::IconTiles), null when the option is off or the icon
/// cannot be read. Ours: do not destroy it. Apps replace their icons and a handle comes back with another picture, so
/// what it shows is compared again every two seconds.
pub(crate) unsafe fn tile_of(icon: HICON, size: i32) -> HICON {
    made_of(icon, size, None)
}

/// `tile_of`, or for the tray icon of the program `tray` its sign alone (tray_sign).
unsafe fn made_of(icon: HICON, size: i32, tray: Option<&str>) -> HICON {
    if icon.is_null() || size <= 0 || opt(Opt::IconTiles) == 0 { return null_mut(); }
    let p = pal();
    let key = (icon as usize, size, [p.bg, p.text, p.accent], style().square(), tray.is_some());
    let now = now_ms();
    if let Some(t) = TILES.with_borrow(|m| m.get(&key).filter(|t| now.saturating_sub(t.seen) < 2000).map(|t| t.icon.0)) {
        return t;
    }
    let Some(hash) = crate::mac::icon_hash(icon) else { return null_mut() };
    TILES.with_borrow_mut(|m| {
        if m.len() >= 512 && !m.contains_key(&key) { m.clear(); }
        if let Some(t) = m.get_mut(&key).filter(|t| t.hash == hash) {
            t.seen = now;
            return t.icon.0;
        }
        let rgb = |c: u32| (c & 255) << 16 | (c & 0xFF00) | (c >> 16) & 255; // COLORREF to 0xRRGGBB
        let look = icon_tile::Look { tile: rgb(mix(p.bg, p.text, 0.10)), edge: rgb(mix(p.bg, p.text, 0.22)), light: rgb(p.text), accent: rgb(p.accent), square: key.3 };
        let light = crate::system_theme::is_light_bg(p.bg);
        let made = remake(icon, size, |src, n, size| match tray {
            Some(exe) => tray_sign::sign(src, n, size, exe, rgb(p.text), light),
            None => icon_tile::tile(src, n, size, look),
        });
        let shown = made.0;
        m.insert(key, Tile { icon: made, hash, seen: now });
        shown
    })
}

/// Draws an app icon, as a tile when the option is on.
pub(crate) unsafe fn draw_plain(dc: HDC, x: i32, y: i32, icon: HICON, size: i32) {
    let t = tile_of(icon, size);
    DrawIconEx(dc, x, y, if t.is_null() { icon } else { t }, size, size, 0, null_mut(), DI_NORMAL);
}

unsafe fn variant(icon: HICON, size: i32, bg: u32, text: u32, allow_badge: bool) -> Variant {
    let dc = CreateCompatibleDC(null_mut());
    if dc.is_null() { return Variant(null_mut()); }
    let (bmp, bits) = back_buffer(dc, size, size, true);
    let mut result = null_mut();
    if !bits.is_null() {
        let n = (size * size) as usize;
        bits.write_bytes(0, n);
        let old = SelectObject(dc, bmp);
        // smooth GDI+ scaling: DrawIconEx resamples with GDI's nearest-ish filter and blurs an icon at any size but its own
        let ok = crate::mac::draw_icon_temp(dc, icon, 0.0, 0.0, size as f32);
        GdiFlush();
        SelectObject(dc, old);
        if ok && adapt(std::slice::from_raw_parts_mut(bits, n), bg, text, allow_badge) {
            result = icon_from(bmp, size);
        }
    }
    if !bmp.is_null() { DeleteObject(bmp); }
    DeleteDC(dc);
    Variant(result)
}

/// Drops every cached contrast variant: tray icons are replaced and their handles reused, so an old bitmap keyed by a
/// stale handle would otherwise be drawn for a new icon.
pub(super) fn clear_cache() {
    ICONS.with_borrow_mut(|c| c.clear());
    TILES.with_borrow_mut(|c| c.clear());
    unsafe { crate::mac::forget_tray_icons() };
}

unsafe fn draw_impl(dc: HDC, x: i32, y: i32, icon: HICON, size: i32, allow_badge: bool) {
    if icon.is_null() || size <= 0 { return; }
    let tile = if allow_badge { null_mut() } else { tile_of(icon, size) }; // tray icons are signs of their own
    if !tile.is_null() {
        DrawIconEx(dc, x, y, tile, size, size, 0, null_mut(), DI_NORMAL);
        return;
    }
    if opt(Opt::NoIconContrast) != 0 {
        if !crate::mac::draw_icon_temp(dc, icon, x as f32, y as f32, size as f32) {
            DrawIconEx(dc, x, y, icon, size, size, 0, null_mut(), DI_NORMAL);
        }
        return;
    }
    let p = pal();
    let alt = ICONS.with_borrow_mut(|cache| {
        let key = (icon as usize, size, p.bg, p.text, allow_badge);
        if cache.len() >= 512 && !cache.contains_key(&key) { cache.clear(); }
        cache.entry(key).or_insert_with(|| variant(icon, size, p.bg, p.text, allow_badge)).0
    });
    DrawIconEx(dc, x, y, if alt.is_null() { icon } else { alt }, size, size, 0, null_mut(), DI_NORMAL);
}

pub(super) unsafe fn draw(dc: HDC, x: i32, y: i32, icon: HICON, size: i32) {
    draw_impl(dc, x, y, icon, size, false);
}

pub(super) unsafe fn draw_tray(dc: HDC, x: i32, y: i32, app: &TIcon, size: i32) {
    let sign = made_of(app.icon, size, Some(&app.key));
    if sign.is_null() { draw_impl(dc, x, y, app.icon, size, true); } else { DrawIconEx(dc, x, y, sign, size, size, 0, null_mut(), DI_NORMAL); }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn glyphs_follow_contrast_and_keep_alpha() {
        let mut white = [0xffffffff, 0x80808080, 0, 0];
        assert!(adapt(&mut white, 0xffffff, 0x302010, false));
        assert_eq!(white, [0xff102030, 0x80081018, 0, 0]);
        assert!(!adapt(&mut white, 0xffffff, 0x302010, false));
        let mut dark = [0xff000000, 0x80000000, 0, 0];
        assert!(adapt(&mut dark, 0x161616, 0xffffff, false));
        assert_eq!(dark[0], 0xffffffff);
    }
    #[test]
    fn logos_and_tiles_are_preserved() {
        for mut logo in [[0xff0088ff, 0xffffffff, 0, 0], [0xffffffff; 4], [0; 4]] {
            let before = logo;
            assert!(!adapt(&mut logo, 0xffffff, 0, false));
            assert_eq!(before, logo);
        }
    }
    #[test]
    fn a_coloured_mark_keeps_the_whole_icon() {
        // mostly dark glyph with a red mark: app icons with coloured accents stay untouched
        let mut dark = [0xff000000, 0xff000000, 0xff000000, 0xff000000, 0xffff0000, 0, 0, 0];
        let before = dark;
        assert!(!adapt(&mut dark, 0x161616, 0xffffff, false));
        assert_eq!(before, dark);
        // white glyph with a red accent on a light background
        let mut light = [0xffffffff, 0xffffffff, 0xffffffff, 0xffffffff, 0xffff0000, 0, 0, 0];
        let before = light;
        assert!(!adapt(&mut light, 0xffffff, 0x000000, false));
        assert_eq!(before, light);
    }
    #[test]
    fn tray_monochrome_glyph_with_small_badge_is_adapted_preserving_badge() {
        // dark monochrome tray glyph + small red unread dot on a dark bar (20% coloured)
        let mut dark = [0xff000000, 0xff000000, 0xff000000, 0xff000000, 0xffff0000, 0, 0, 0];
        assert!(adapt(&mut dark, 0x161616, 0xffffff, true));
        assert_eq!(dark, [0xffffffff, 0xffffffff, 0xffffffff, 0xffffffff, 0xffff0000, 0, 0, 0]);
        // white monochrome tray glyph + small blue dot on a light bar
        let mut light = [0xffffffff, 0xffffffff, 0xffffffff, 0xffffffff, 0xff0088ff, 0, 0, 0];
        assert!(adapt(&mut light, 0xffffff, 0x000000, true));
        assert_eq!(light, [0xff000000, 0xff000000, 0xff000000, 0xff000000, 0xff0088ff, 0, 0, 0]);
        // dark tray glyph + coloured badge containing a white unread digit: glyph flips, badge & digit stay
        let mut with_digit = [
            0xff000000, 0xff000000, 0xff000000, 0xff000000, 0xff000000,
            0xff000000, 0xff000000, 0xff0088ff, 0xff0088ff, 0xffffffff,
            0, 0, 0, 0, 0, 0,
        ];
        assert!(adapt(&mut with_digit, 0x161616, 0xffffff, true));
        assert_eq!(with_digit[0], 0xffffffff);
        assert_eq!(with_digit[7], 0xff0088ff);
        assert_eq!(with_digit[9], 0xffffffff);
    }
    #[test]
    fn tray_mostly_colored_logo_and_dark_saturated_badge_are_preserved() {
        // 50% coloured logo stays untouched even for tray icons
        let mut logo = [0xff000000, 0xff000000, 0xff0088ff, 0xff0088ff, 0, 0, 0, 0];
        let before = logo;
        assert!(!adapt(&mut logo, 0x161616, 0xffffff, true));
        assert_eq!(before, logo);
        // dark saturated badge pixel (r=48, g=0, b=0) is coloured and must not be recoloured to white
        let mut dark_badge = [0xff000000, 0xff000000, 0xff000000, 0xff000000, 0xff300000, 0, 0, 0];
        assert!(adapt(&mut dark_badge, 0x161616, 0xffffff, true));
        assert_eq!(dark_badge[4], 0xff300000);
    }
}
