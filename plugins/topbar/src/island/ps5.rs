//! topbar: PS5Upload in the island (crate::ps5): a word when the console comes or goes and when a transfer ends, the
//! progress in the pill while one runs, and a row under the open island.
use super::*;
use crate::ps5::{Now, read::{Kind, Load, News}};

const G_PAD: &str = "\u{E7FC}";
const G_UP: &str = "\u{E898}";
const G_DOWN: &str = "\u{E896}";
const G_DONE: &str = "\u{E73E}";
const G_FAIL: &str = "\u{E783}";
const ROW: i32 = 34; // the open island's row, logical px
const ROW_LOAD: i32 = 54; // with a transfer: its name, its progress, its speed

fn glyph(k: Kind) -> &'static str {
    match k {
        Kind::Up => G_UP,
        Kind::Down => G_DOWN,
        Kind::Install | Kind::Other => G_PAD,
    }
}

fn line(n: &News) -> (&'static str, String) {
    match n {
        News::Connected => (G_PAD, t!("PS5 подключена", "PS5 connected", ar: "تم توصيل PS5", ja: "PS5 に接続しました", pt: "PS5 conectado", zh: "PS5 已连接", cs: "PS5 připojeno", es: "PS5 conectada", de: "PS5 verbunden", fr: "PS5 connectée", tr: "PS5 bağlandı", tw: "PS5 已連線", ko: "PS5 연결됨", uk: "PS5 підключено").into()),
        News::Lost { resting: true } => (G_PAD, t!("PS5 в режиме покоя", "PS5 in rest mode", ar: "PS5 في وضع الراحة", ja: "PS5 はレストモードです", pt: "PS5 em modo de repouso", zh: "PS5 处于休息模式", cs: "PS5 v klidovém režimu", es: "PS5 en modo de reposo", de: "PS5 im Ruhemodus", fr: "PS5 en mode repos", tr: "PS5 dinlenme modunda", tw: "PS5 處於休息模式", ko: "PS5 휴식 모드", uk: "PS5 у режимі спокою").into()),
        News::Lost { .. } => (G_PAD, t!("PS5 отключена", "PS5 disconnected", ar: "انقطع اتصال PS5", ja: "PS5 が切断されました", pt: "PS5 desconectado", zh: "PS5 已断开", cs: "PS5 odpojeno", es: "PS5 desconectada", de: "PS5 getrennt", fr: "PS5 déconnectée", tr: "PS5 bağlantısı kesildi", tw: "PS5 已中斷連線", ko: "PS5 연결 끊김", uk: "PS5 відключено").into()),
        News::Ended { label, ok: true, .. } => (G_DONE, tf!("Готово: {}", "Done: {}", ar: "تم: {}", ja: "完了: {}", pt: "Concluído: {}", zh: "完成：{}", cs: "Hotovo: {}", es: "Listo: {}", de: "Fertig: {}", fr: "Terminé : {}", tr: "Bitti: {}", tw: "完成：{}", ko: "완료: {}", uk: "Готово: {}", label)),
        News::Ended { label, .. } => (G_FAIL, tf!("Ошибка: {}", "Failed: {}", ar: "فشل: {}", ja: "失敗: {}", pt: "Falhou: {}", zh: "失败：{}", cs: "Chyba: {}", es: "Error: {}", de: "Fehler: {}", fr: "Échec : {}", tr: "Hata: {}", tw: "失敗：{}", ko: "실패: {}", uk: "Помилка: {}", label)),
    }
}

/// Says what is new; from the bar's thread, at every look of the island.
/// It has a switch of its own, so an island whose other short notices are off says it as well (like `copied`).
pub(super) fn news() {
    let (news, changed) = crate::ps5::take();
    if changed {
        ST.with_borrow_mut(|s| s.dirty = true);
    }
    if let Some(n) = news.last().filter(|_| (on() || hud_on()) && !crate::quiet::on()) {
        let (glyph, text) = line(n);
        ST.with_borrow_mut(|s| {
            if !(s.hover || s.pinned) {
                s.flash(glyph, text, -1, if matches!(n, News::Ended { .. }) { 5000 } else { 3000 }); // an open island has its row
            }
        });
    }
}

/// The pill while something is moved; over a maximized window it is as narrow as the clock pill with music.
pub(super) fn dims(covered: bool) -> (f32, f32) {
    let (w, h) = if covered { COMPACT_WIDE } else { COMPACT_STATS };
    (w, h + if notch() { NOTCH_EXTRA } else { 0.0 })
}

fn row_px(n: &Now) -> i32 {
    if n.load.is_some() { ROW_LOAD } else if n.connected { ROW } else { 0 }
}

/// The height of its row in the open island, window px (0: nothing to tell).
pub(super) fn row_h(n: &Now) -> i32 {
    sc(row_px(n))
}

pub(super) fn open_dims((w, h): (f32, f32), n: &Now) -> (f32, f32) {
    (w, h + row_px(n) as f32)
}

/// "Astro Bot", or "Astro Bot +2"; what is done when the job has no name.
fn name(l: &Load) -> String {
    let name = if !l.label.is_empty() {
        l.label.as_str()
    } else {
        match l.kind {
            Kind::Up => t!("Загрузка на PS5", "Uploading to PS5", ar: "جارٍ الرفع إلى PS5", ja: "PS5 へアップロード中", pt: "Enviando para o PS5", zh: "正在上传到 PS5", cs: "Nahrávání do PS5", es: "Subiendo a la PS5", de: "Upload zur PS5", fr: "Envoi vers la PS5", tr: "PS5'e yükleniyor", tw: "正在上傳到 PS5", ko: "PS5로 업로드 중", uk: "Завантаження на PS5"),
            Kind::Down => t!("Скачивание с PS5", "Downloading from PS5", ar: "جارٍ التنزيل من PS5", ja: "PS5 からダウンロード中", pt: "Baixando do PS5", zh: "正在从 PS5 下载", cs: "Stahování z PS5", es: "Descargando de la PS5", de: "Download von der PS5", fr: "Téléchargement depuis la PS5", tr: "PS5'ten indiriliyor", tw: "正在從 PS5 下載", ko: "PS5에서 다운로드 중", uk: "Завантаження з PS5"),
            Kind::Install => t!("Установка на PS5", "Installing on PS5", ar: "جارٍ التثبيت على PS5", ja: "PS5 にインストール中", pt: "Instalando no PS5", zh: "正在安装到 PS5", cs: "Instalace na PS5", es: "Instalando en la PS5", de: "Installation auf der PS5", fr: "Installation sur la PS5", tr: "PS5'e kuruluyor", tw: "正在安裝到 PS5", ko: "PS5에 설치 중", uk: "Встановлення на PS5"),
            Kind::Other => "PS5 Upload",
        }
    };
    if l.more > 0 { format!("{name} +{}", l.more) } else { name.to_string() }
}

/// The percent, or how much is done when the whole is not known.
fn amount(l: &Load) -> String {
    l.percent().map_or_else(|| winrust_common::mft::human(l.done), |p| format!("{p}%"))
}

/// "38.2 MB/s · 12:40", what is known of it.
fn pace(l: &Load) -> String {
    let speed = (l.speed > 0).then(|| format!("{}/s", winrust_common::mft::human(l.speed)));
    let left = l.left().map(|s| if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { mmss(s as i64 * 1000) });
    [speed, left].into_iter().flatten().collect::<Vec<_>>().join(" · ")
}

unsafe fn bar(dc: HDC, x0: i32, x1: i32, mid: i32, l: &Load, c: &card::Colors) {
    let th = sc(4).max(2);
    let r = RECT { left: x0, top: mid - th / 2, right: x1, bottom: mid - th / 2 + th };
    round_fill(dc, r, mix(c.bg, c.white, 0.2), th as f32);
    if let Some(p) = l.percent().filter(|p| *p > 0) {
        round_fill(dc, RECT { right: (x0 + (x1 - x0) * p / 100).max(x0 + th), ..r }, c.accent, th as f32);
    }
}

/// The pill: what is moved, its progress and the percent; when it is narrow, without the name.
pub(super) unsafe fn pill(dc: HDC, w: i32, h: i32, top: i32, l: &Load, fonts: &Fonts, c: card::Colors) {
    SelectObject(dc, fonts.glyph);
    text(dc, glyph(l.kind), RECT { left: sc(9), top, right: sc(29), bottom: h }, c.accent, DT_CENTER);
    let wide = w > sc((COMPACT_WIDE.0 + COMPACT_STATS.0) as i32 / 2);
    let (x0, x1) = (if wide { w / 2 + sc(4) } else { sc(36) }, w - sc(if l.percent().is_some() { 46 } else { 70 }));
    SelectObject(dc, fonts.small);
    if wide {
        text(dc, &name(l), RECT { left: sc(35), top, right: x0 - sc(8), bottom: h }, c.white, DT_LEFT);
    }
    bar(dc, x0, x1, top + (h - top) / 2, l, &c);
    text(dc, &amount(l), RECT { left: x1 + sc(4), top, right: w - sc(12), bottom: h }, c.dim, DT_RIGHT);
}

/// The row under the open island, from `top`: the console, or the transfer with its speed and time left.
pub(super) unsafe fn row(dc: HDC, w: i32, top: i32, n: &Now, fonts: &Fonts, c: card::Colors) {
    if row_px(n) == 0 || top < sc(60) {
        return; // it appears once the island has grown
    }
    let g = RECT { left: sc(12), top, right: sc(34), bottom: top + sc(20) };
    let line_at = |y: i32| RECT { left: sc(40), top: top + sc(y), right: w - sc(16), bottom: top + sc(y + 20) };
    SelectObject(dc, fonts.glyph);
    text(dc, n.load.as_ref().map_or(G_PAD, |l| glyph(l.kind)), g, c.accent, DT_CENTER);
    SelectObject(dc, fonts.small);
    let Some(l) = &n.load else {
        text(dc, &line(&News::Connected).1, line_at(0), c.dim, DT_LEFT);
        return;
    };
    let first = line_at(0);
    let amount = amount(l);
    let x = first.right - text_size(dc, fonts.small, &amount).0 - sc(2);
    text(dc, &amount, RECT { left: x, ..first }, c.dim, DT_RIGHT);
    text(dc, &name(l), RECT { right: x - sc(8), ..first }, c.white, DT_LEFT);
    bar(dc, first.left, first.right, top + sc(23), l, &c);
    text(dc, &pace(l), line_at(26), c.dim, DT_LEFT);
}
