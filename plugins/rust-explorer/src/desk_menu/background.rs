//! The menu on empty desktop: what Windows' own offers there, in its order.
use super::*;
use view::{DATE, ICONS_LARGE, ICONS_MEDIUM, ICONS_SMALL, NAME, SIZE, TYPE};
use windows::Win32::UI::Shell::{FWF_AUTOARRANGE, FWF_SNAPTOGRID};

const SIZES: usize = 100; // + the icon size
const ARRANGE: usize = 1;
const GRID: usize = 2;
const ICONS: usize = 3;
const SORT: usize = 20; // + the column
const REFRESH: usize = 4;
const PASTE: usize = 5;
const UNDO: usize = 6;
const DISPLAY: usize = 7;
const PERSONAL: usize = 8;
const AMD: usize = 9;
const TERMINAL: usize = 10;
const MORE: usize = 11;

/// AMD's program, which its own menu row opens.
fn amd() -> Option<PathBuf> {
    env::var_os("ProgramFiles").map(|p| PathBuf::from(p).join(r"AMD\CNext\CNext\RadeonSoftware.exe")).filter(|p| p.is_file())
}

/// Shows the menu and does what was picked; false: nothing was.
pub(super) unsafe fn open(h: HWND, view: &View, at: POINT) -> bool { unsafe {
    let Some(dir) = sh::desktop_dirs().into_iter().next() else { return false };
    let (m, look, sort, new) = (CreatePopupMenu(), CreatePopupMenu(), CreatePopupMenu(), CreatePopupMenu());
    let size = view.icon_size();
    for (px, glyph, label) in [(ICONS_LARGE, "\u{E80A}", viewmode::large_label()), (ICONS_MEDIUM, "\u{E8A9}", viewmode::medium_label()), (ICONS_SMALL, "\u{E8FD}", viewmode::small_label())] {
        menu::item(look, SIZES + px as usize, glyph, label, size == px);
    }
    menu::sep(look);
    menu::item(look, ARRANGE, "\u{E8CB}", t!("Упорядочить значки автоматически", "Auto arrange icons", ja: "アイコンの自動整列", pt: "Organizar ícones automaticamente", zh: "自动排列图标", es: "Organizar iconos automáticamente", de: "Symbole automatisch anordnen", fr: "Réorganiser automatiquement les icônes", tr: "Simgeleri otomatik düzenle", tw: "自動排列圖示", ko: "아이콘 자동 정렬", uk: "Автоматично впорядкувати значки"), view.flag(FWF_AUTOARRANGE));
    menu::item(look, GRID, "\u{E80A}", t!("Выровнять значки по сетке", "Align icons to grid", ja: "アイコンを等間隔に整列", pt: "Alinhar ícones à grade", zh: "将图标与网格对齐", es: "Alinear iconos a la cuadrícula", de: "Symbole am Raster ausrichten", fr: "Aligner les icônes sur la grille", tr: "Simgeleri kılavuza hizala", tw: "將圖示貼齊格線", ko: "아이콘을 그리드에 맞춤", uk: "Вирівняти значки за сіткою"), view.flag(FWF_SNAPTOGRID));
    menu::sep(look);
    menu::item(look, ICONS, "\u{E7B3}", t!("Отображать значки рабочего стола", "Show desktop icons", ja: "デスクトップ アイコンの表示", pt: "Mostrar ícones da área de trabalho", zh: "显示桌面图标", es: "Mostrar iconos del escritorio", de: "Desktopsymbole anzeigen", fr: "Afficher les icônes du Bureau", tr: "Masaüstü simgelerini göster", tw: "顯示桌面圖示", ko: "바탕 화면 아이콘 표시", uk: "Показувати значки робочого стола"), view.icons_shown());
    menu::submenu(m, "\u{E80A}", t!("Вид", "View", ja: "表示", pt: "Exibir", zh: "查看", es: "Ver", de: "Ansicht", fr: "Affichage", tr: "Görünüm", tw: "檢視", ko: "보기", uk: "Вигляд"), look);

    let sorted = view.sorted().map(|s| s.0);
    for (by, glyph, label) in [
        (NAME, "\u{E8D2}", t!("Имя", "Name", ja: "名前", pt: "Nome", zh: "名称", es: "Nombre", fr: "Nom", tr: "Ad", tw: "名稱", ko: "이름", uk: "Ім'я")),
        (SIZE, "\u{E9D9}", t!("Размер", "Size", ja: "サイズ", pt: "Tamanho", zh: "大小", es: "Tamaño", de: "Größe", fr: "Taille", tr: "Boyut", tw: "大小", ko: "크기", uk: "Розмір")),
        (TYPE, "\u{E7C3}", t!("Тип элемента", "Item type", ja: "項目の種類", pt: "Tipo de item", zh: "项目类型", es: "Tipo de elemento", de: "Elementtyp", fr: "Type d’élément", tr: "Öğe türü", tw: "項目類型", ko: "항목 유형", uk: "Тип елемента")),
        (DATE, "\u{E787}", t!("Дата изменения", "Date modified", ja: "更新日時", pt: "Data de modificação", zh: "修改日期", es: "Fecha de modificación", de: "Änderungsdatum", fr: "Date de modification", tr: "Değiştirme tarihi", tw: "修改日期", ko: "수정한 날짜", uk: "Дата змінення")),
    ] { menu::item(sort, SORT + by as usize, glyph, label, sorted == Some(by)); }
    menu::submenu(m, "\u{E8CB}", t!("Сортировка", "Sort by", ar: "فرز حسب", ja: "並べ替え", pt: "Classificar por", zh: "排序方式", es: "Ordenar por", de: "Sortieren nach", fr: "Trier par", tr: "Sırala", tw: "排序方式", uk: "Сортування"), sort);
    menu::item(m, REFRESH, "\u{E72C}", t!("Обновить", "Refresh", ar: "التحديث", ja: "最新の情報に更新", pt: "Atualizar", zh: "刷新", es: "Actualizar", de: "Aktualisieren", fr: "Actualiser", tr: "Yenile", tw: "重新整理", uk: "Оновити"), false);
    menu::sep(m);
    if sh::can_paste() { menu::item(m, PASTE, "\u{E77F}", &format!("{}\tCtrl+V", t!("Вставить", "Paste", ar: "لصق", ja: "貼り付け", pt: "Colar", zh: "粘贴", es: "Pegar", de: "Einfügen", fr: "Coller", tr: "Yapıştır", tw: "貼上", uk: "Вставити")), false); }
    // Explorer keeps to itself what it would undo, and whether there is anything
    menu::item(m, UNDO, "\u{E7A7}", &format!("{}\tCtrl+Z", t!("Отменить", "Undo", ja: "元に戻す", pt: "Desfazer", zh: "撤消", es: "Deshacer", de: "Rückgängig", fr: "Annuler", tr: "Geri al", tw: "復原", ko: "실행 취소", uk: "Скасувати")), false);
    let choices = newfile::populate(new);
    menu::submenu(m, "\u{E710}", new_label(), new);
    menu::sep(m);
    menu::item(m, DISPLAY, "\u{E7F4}", t!("Параметры экрана", "Display settings", ar: "إعدادات العرض", ja: "ディスプレイ設定", pt: "Configurações de exibição", zh: "显示设置", es: "Configuración de pantalla", de: "Anzeigeeinstellungen", fr: "Paramètres d’affichage", tr: "Ekran ayarları", tw: "顯示設定", uk: "Параметри екрана"), false);
    menu::item(m, PERSONAL, "\u{E771}", t!("Персонализация", "Personalize", ar: "إضفاء طابع شخصي", ja: "個人用設定", pt: "Personalizar", zh: "个性化", es: "Personalizar", de: "Anpassen", fr: "Personnaliser", tr: "Kişiselleştir", tw: "個人化", uk: "Персоналізація"), false);
    menu::sep(m);
    let amd = amd();
    if amd.is_some() { menu::item(m, AMD, "\u{E950}", "AMD Software: Adrenalin Edition", false); }
    menu::item(m, TERMINAL, "\u{E756}", if wt().is_some() { term_label() } else { cmd_label() }, false);
    menu::sep(m);
    menu::item(m, MORE, "\u{E712}", more_label(), false);

    let id = menu::track_at(h, m, Some(at));
    if id == 0 { return false; }
    if let Some(made) = choices.make(h, id, &dir) {
        if let Some(file) = made { view.name_new(&file, at); }
        return true;
    }
    let done = match id as usize {
        REFRESH => view.refresh(),
        ARRANGE => view.flip(FWF_AUTOARRANGE),
        GRID => view.flip(FWF_SNAPTOGRID),
        ICONS => { view.flip_icons(); Ok(()) }
        PASTE => { view.ctrl(b'V'); return true; }
        UNDO => { view.ctrl(b'Z'); return true; }
        DISPLAY => { winrust_common::settings::open("ms-settings:display"); return true; }
        PERSONAL => { winrust_common::settings::open("ms-settings:personalization"); return true; }
        AMD => { if let Some(p) = amd { shell_execute_path(h, &p, None, false); } return true; }
        TERMINAL => { if wt().is_some() { open_term(h, &dir) } else { open_cmd(&dir) } return true; }
        MORE => return !matches!(sh::show(h, &[], &[], Some(at), false), Ok(sh::MenuChoice::Dismissed) | Err(_)),
        id if id > SIZES => view.set_icon_size((id - SIZES) as i32),
        id => view.sort((id - SORT) as u32),
    };
    if let Err(e) = done { warn(h, &e.message()); }
    false // the desktop itself changed: it gets the keyboard back
} }
