//! What a message is made of: whose program it came from and the texts and picture of its toast. Pure.

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum App {
    Claude,
    Telegram,
    Discord,
}

#[derive(Clone, PartialEq, Debug)]
pub(crate) struct Msg {
    pub app: App,
    pub aumid: String, // opens the program on a click; "" when there is nothing to open
    pub who: String,
    pub text: String,
    pub image: String, // the sender's picture, a file on this computer; "" without one
}

/// The program behind an AppUserModelID: the installer's, the Store's and a renamed build's all carry the name.
pub(crate) fn app_of(aumid: &str) -> Option<App> {
    let id = aumid.to_lowercase();
    [("telegram", App::Telegram), ("discord", App::Discord), ("claude", App::Claude)].into_iter().find(|(name, _)| id.contains(name)).map(|(_, app)| app)
}

/// "&amp;" and its kin, and the numbered ones; what is not one stays as it is.
fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let c = rest.find(';').and_then(|end| {
            let c = match &rest[1..end] {
                "amp" => '&',
                "lt" => '<',
                "gt" => '>',
                "quot" => '"',
                "apos" => '\'',
                n => {
                    let n = n.strip_prefix('#')?;
                    char::from_u32(match n.strip_prefix(['x', 'X']) {
                        Some(hex) => u32::from_str_radix(hex, 16).ok()?,
                        None => n.parse().ok()?,
                    })?
                }
            };
            Some((c, end + 1))
        });
        let (c, len) = c.unwrap_or(('&', 1));
        out.push(c);
        rest = &rest[len..];
    }
    out + rest
}

/// The value of ` name="…"` in a tag's inside.
fn attr(tag: &str, name: &str) -> Option<String> {
    let mut rest = tag;
    loop {
        let at = rest.find(name)?;
        let (before, after) = (&rest[..at], &rest[at + name.len()..]);
        let value = after.trim_start().strip_prefix('=').map(str::trim_start);
        if let Some(v) = value.filter(|_| before.ends_with(char::is_whitespace)) {
            let q = v.chars().next().filter(|c| matches!(c, '"' | '\''))?;
            return v[1..].split_once(q).map(|(v, _)| unescape(v));
        }
        rest = after;
    }
}

/// A picture on this computer's own drive: never a web address, and never another computer's share.
fn local_file(src: &str) -> Option<String> {
    let p = src.strip_prefix("file:///").map(percent).unwrap_or_else(|| src.to_string()).replace('/', "\\");
    let b = p.as_bytes();
    (b.len() > 3 && b[0].is_ascii_alphabetic() && &b[1..3] == b":\\").then_some(p)
}

/// "%20" of a file address.
fn percent(s: &str) -> String {
    let (b, mut out, mut i) = (s.as_bytes(), Vec::new(), 0);
    while i < b.len() {
        let hex = (b[i] == b'%').then(|| s.get(i + 1..i + 3)).flatten().and_then(|h| u8::from_str_radix(h, 16).ok());
        out.push(hex.unwrap_or(b[i]));
        i += if hex.is_some() { 3 } else { 1 };
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn one_line(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The message in a toast's XML. A group's toast has three lines (the group, who wrote, the text): the middle one goes
/// in front of the text.
pub(crate) fn parse(aumid: &str, xml: &str) -> Option<Msg> {
    let app = app_of(aumid)?;
    let (mut lines, mut image, mut rest) = (Vec::new(), String::new(), xml);
    while let Some(at) = rest.find('<') {
        rest = &rest[at + 1..];
        let end = rest.find('>')?;
        let tag = &rest[..end];
        rest = &rest[end + 1..];
        match tag.split(|c: char| c.is_whitespace() || c == '/').next() {
            Some("text") if !tag.ends_with('/') => {
                let (inside, after) = rest.split_once("</text>")?;
                rest = after;
                let line = one_line(&unescape(inside.trim().strip_prefix("<![CDATA[").and_then(|s| s.strip_suffix("]]>")).unwrap_or(inside)));
                if !line.is_empty() && attr(tag, "placement").as_deref() != Some("attribution") {
                    lines.push(line);
                }
            }
            Some("image") if attr(tag, "placement").is_some_and(|p| p.eq_ignore_ascii_case("appLogoOverride")) => {
                image = attr(tag, "src").and_then(|s| local_file(&s)).unwrap_or_default();
            }
            _ => {}
        }
    }
    let mut lines = lines.into_iter();
    let (who, first) = (lines.next()?, lines.next().unwrap_or_default());
    let more = lines.collect::<Vec<_>>().join(" ");
    let text = if more.is_empty() { first } else { format!("{first}: {more}") };
    Some(Msg { app, aumid: aumid.to_string(), who, text, image })
}

/// The letters in the circle of a sender without a picture: "Анна Ким" is "АК", "#general" is "G".
pub(crate) fn initials(who: &str) -> String {
    who.split_whitespace().filter_map(|w| w.chars().find(|c| c.is_alphanumeric())).take(2).flat_map(char::to_uppercase).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_three_programs_are_known_by_their_ids() {
        assert_eq!(app_of("Telegram.TelegramDesktop"), Some(App::Telegram));
        assert_eq!(app_of("TelegramMessengerLLP.TelegramDesktop_t4vj0pshhgkwm!Telegram.TelegramDesktop.Store"), Some(App::Telegram));
        assert_eq!(app_of("com.squirrel.Discord.Discord"), Some(App::Discord));
        assert_eq!(app_of("Claude_pzs8sxrjxfjjc!Claude"), Some(App::Claude));
        assert_eq!(app_of("Microsoft.WindowsStore_8wekyb3d8bbwe!App"), None);
    }

    #[test]
    fn a_discord_toast() {
        let x = r#"<toast launch="a>b"><visual><binding template="ToastGeneric"><image placement="appLogoOverride" hint-crop="circle" src="C:\Users\A\AppData\Local\Temp\a b.png"/><text>leo (#general)</text><text>ok &lt;i&gt; need this &amp; that &#x1F600;</text></binding></visual></toast>"#;
        let m = parse("com.squirrel.Discord.Discord", &x.replace("a>b", "a&gt;b")).unwrap();
        assert_eq!((m.who.as_str(), m.text.as_str(), m.image.as_str()), ("leo (#general)", "ok <i> need this & that 😀", r"C:\Users\A\AppData\Local\Temp\a b.png"));
    }

    #[test]
    fn a_telegram_group_names_who_wrote() {
        let x = r#"<toast><visual><binding template="ToastGeneric"><image placement="appLogoOverride" hint-crop="circle" src="file:///C:/T%20D/1.png"/><text hint-maxLines="1">Семья</text><text>Анна</text><text>Ужин
 в семь</text></binding></visual></toast>"#;
        let m = parse("Telegram.TelegramDesktop", x).unwrap();
        assert_eq!((m.who.as_str(), m.text.as_str(), m.image.as_str()), ("Семья", "Анна: Ужин в семь", r"C:\T D\1.png"));
        let x = r#"<toast><visual><binding><image placement="appLogoOverride" src=""/><text>Анна</text><text/><text>Привет</text></binding></visual></toast>"#;
        let m = parse("Telegram.TelegramDesktop", x).unwrap();
        assert_eq!((m.who.as_str(), m.text.as_str(), m.image.as_str()), ("Анна", "Привет", ""));
    }

    #[test]
    fn nothing_is_made_of_a_strange_toast() {
        for x in ["", "<toast/>", "<text>", "<text>a", "<", "<text></text>"] {
            assert_eq!(parse("Claude", x), None, "{x}");
        }
        assert_eq!(parse("Mail", "<text>a</text>"), None);
        assert_eq!(unescape("a & b &nope; &#xD800; &"), "a & b &nope; &#xD800; &");
    }

    #[test]
    fn pictures_come_only_from_this_computer() {
        for src in ["https://x.y/a.png", r"\\server\a.png", "file://server/a.png", "ms-appdata:///local/a.png", "a.png", ""] {
            assert_eq!(local_file(src), None, "{src}");
        }
    }

    #[test]
    fn a_circle_has_at_most_two_letters() {
        assert_eq!(initials("анна ким младшая"), "АК");
        assert_eq!(initials("#general"), "G");
        assert_eq!(initials("🙂"), "");
    }
}
