//! The menu on icons: the file manager's short one. What Explorer can do itself (open, cut, copy, delete, rename) it does,
//! so its own Ctrl+Z takes it back.
use super::*;

fn is_file(p: &Path) -> bool { p.is_absolute() && !p.to_string_lossy().starts_with("::") }

/// Shows the menu and does what was picked; false: nothing was.
pub(super) unsafe fn open(h: HWND, view: &View, at: POINT) -> bool {
    let paths = view.selected();
    let Some(dir) = sh::desktop_dirs().into_iter().next().filter(|_| !paths.is_empty()) else { return false };
    // This PC, the Recycle Bin and their like have only the shell's menu
    if !paths.iter().all(|p| is_file(p)) { return shell(h, view, &paths, at); }

    let one = if let [p] = &paths[..] { Some(p.as_path()) } else { None };
    let here = one.filter(|p| p.is_dir()).unwrap_or(&dir);
    let shortcut = can_make_shortcuts(&paths, &dir);
    let mut extra = vec![(MENU_RENAME, rename_label()), if wt().is_some() { (MENU_TERM, term_label()) } else { (MENU_CMD, cmd_label()) }];
    if !jobs::busy() {
        extra.push((MENU_ZIP, t!("Сжать в ZIP", "Compress to ZIP", ar: "ضغط إلى ZIP", ja: "ZIP に圧縮", pt: "Compactar em ZIP", zh: "压缩为 ZIP", es: "Comprimir en ZIP", de: "In ZIP-Datei komprimieren", fr: "Compresser en ZIP", tr: "ZIP olarak sıkıştır", tw: "壓縮為 ZIP", uk: "Стиснути в ZIP")));
        if paths.iter().all(|p| p.is_file() && jobs::is_archive(p)) {
            extra.push((MENU_EXTRACT, t!("Извлечь сюда", "Extract here", ar: "استخراج هنا", ja: "ここに展開", pt: "Extrair aqui", zh: "解压到此处", es: "Extraer aquí", de: "Hier entpacken", fr: "Extraire ici", tr: "Buraya çıkar", tw: "解壓縮至此處", uk: "Розпакувати сюди")));
        }
    }
    if code().is_some() && (one.is_some() || paths.iter().all(|p| p.is_file())) { extra.push((MENU_CODE, code_label())); }
    if one.is_some_and(is_wallpaper_image) {
        extra.push((MENU_WALLPAPER, t!("Сделать фоновым изображением рабочего стола", "Set as desktop background", ja: "デスクトップの背景に設定", pt: "Definir como plano de fundo da área de trabalho", zh: "设置为桌面背景", es: "Establecer como fondo de escritorio", de: "Als Desktophintergrund festlegen", fr: "Choisir comme arrière-plan du Bureau", tr: "Masaüstü arka planı olarak ayarla", tw: "設定為桌面背景", uk: "Зробити фоновим зображенням робочого стола", ar: "تعيين كخلفية لسطح المكتب")));
    }
    if one.is_some_and(|p| p.is_file()) { extra.push((MENU_CHECKSUM, checksum::label())); }

    let (id, shares) = quick_menu(h, &paths, &extra, shortcut, Some(at));
    let told = |r: windows::core::Result<()>| if let Err(e) = r { warn(h, &e.message()) };
    match id {
        0 => return false,
        id if share::is_share_id(id) => _ = share::execute(h, id, &shares, &paths),
        MENU_OPEN => told(view.verb(None)),
        MENU_CUT => view.ctrl(b'X'), // the verbs "cut" and "copy" leave the clipboard empty from another process
        MENU_COPY => view.ctrl(b'C'),
        MENU_DELETE => { view.focus(); told(view.verb(Some(c"delete"))); }
        MENU_RENAME => told(view.rename()),
        MENU_MORE => return shell(h, view, &paths, at),
        MENU_OPEN_WITH => openwith::open_with(h, &paths[0]),
        MENU_RUNAS => run_verb(h, &paths[0], "runas"),
        MENU_EDIT => run_verb(h, &paths[0], "edit"),
        MENU_PS_RUN => run_verb(h, &paths[0], "Windows.PowerShell.Run"),
        MENU_COPY_PATH => told(sh::clip_text(h, &path_text(&paths))),
        MENU_LOCATION => if let Some(t) = link_target(&paths[0]) { show_in_folder(&t) },
        MENU_CHECKSUM => checksum::start(paths[0].clone()),
        MENU_SHORTCUT | MENU_SHORTCUT_DESKTOP => _ = make_shortcuts(h, &paths, &dir),
        MENU_PROPERTIES => properties_many(h, &paths),
        MENU_WALLPAPER => set_wallpaper(h, &paths[0]),
        MENU_CMD => open_cmd(here),
        MENU_TERM => open_term(h, here),
        MENU_CODE => open_code(h, &paths),
        MENU_ZIP => {
            let base = one.and_then(|p| if p.is_dir() { p.file_name() } else { p.file_stem() }).or(dir.file_name()).unwrap_or_default().to_string_lossy().into_owned();
            jobs::zip(h as isize, paths.clone(), jobs::free_name(&dir, &format!("{base}.zip"), false));
        }
        MENU_EXTRACT => _ = jobs::extract(h as isize, paths.iter().map(|p| (p.clone(), dir.clone())).collect()),
        _ => return false,
    }
    true
}

/// "Show more options": the shell's own menu in our colours.
fn shell(h: HWND, view: &View, paths: &[PathBuf], at: POINT) -> bool {
    match sh::show(h, paths, &[], Some(at), true) {
        Ok(sh::MenuChoice::Dismissed) => return false,
        Ok(sh::MenuChoice::Delete) => { view.focus(); let _ = view.verb(Some(c"delete")); }
        Ok(sh::MenuChoice::Rename) => { let _ = view.rename(); }
        Ok(sh::MenuChoice::Paste) => view::verb_on(h, paths, "paste"),
        Ok(sh::MenuChoice::Custom(MENU_PROPERTIES)) => properties_many(h, paths),
        Ok(_) => {}
        Err(e) => warn(h, &e.message()),
    }
    true
}

#[cfg(test)]
#[test]
fn shell_places_are_not_files() {
    assert!(is_file(Path::new(r"C:\Users\me\Desktop\a.txt")));
    assert!(!is_file(Path::new("::{645FF040-5081-101B-9F08-00AA002F954E}")));
}
