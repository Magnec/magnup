//! The server's e-mails as letters (5.3, karar 0065): what each says, written once, and
//! drawn in the design chosen in the panel. Every mail carries the same words as plain text
//! too, for programs that show no HTML and for people who turned it off.
//!
//! What mail programs understand sets the style here: tables, inline styles, system fonts.
//! Pictures travel inside the mail (`cid:`), so nothing is fetched when it is opened: they
//! show where remote pictures are blocked, and nobody learns who read it when.

use crate::i18n::{t, Lang};
use serde_json::{json, Value};

/// The designs: id. The first is the one a server starts with.
pub const DESIGNS: [&str; 3] = ["peek", "night", "chat"];

pub fn design_or_default(d: &str) -> &'static str {
    DESIGNS.into_iter().find(|x| *x == d).unwrap_or(DESIGNS[0])
}

/// A picture sent along: its name in the HTML (`cid:NAME`), type and bytes.
#[derive(Clone)]
pub struct Picture {
    pub cid: &'static str,
    pub mime: &'static str,
    pub bytes: std::borrow::Cow<'static, [u8]>,
}

/// A finished mail.
#[derive(Clone)]
pub struct Mail {
    pub subject: String,
    pub text: String,
    pub html: String,
    pub pictures: Vec<Picture>,
}

/// Whose letters these are.
#[derive(Clone)]
pub struct Sender {
    pub design: &'static str,
    pub name: String,
    pub url: String,
    /// The server's own logo (panel → Brand), if it has one.
    pub icon: Option<(&'static str, Vec<u8>)>,
}

/// What a letter says. Plain texts throughout: [`Letter::draw`] escapes them.
#[derive(Default)]
pub struct Letter {
    pub subject: String,
    pub title: String,
    /// The first sentence, then the next.
    pub hello: String,
    pub intro: String,
    /// (what it is, the code)
    pub code: Option<(String, String)>,
    /// (label, address)
    pub button: Option<(String, String)>,
    /// What the button leads to: (name, a word about it).
    pub place: Option<(String, String)>,
    pub facts: Vec<(String, String)>,
    /// How long it is good for.
    pub term: String,
    pub notes: Vec<String>,
}

impl Letter {
    /// A verification or reset code.
    pub fn code(lang: Lang, reset: bool, server: &str, user: &str, code: &str) -> Letter {
        let a = json!({"server": server, "user": user, "code": code});
        let k = if reset { "reset" } else { "verify" };
        let w = |s: &str| t(lang, &format!("letter.{k}.{s}"), Some(&a));
        Letter {
            subject: t(lang, if reset { "mail.reset.subject" } else { "mail.verify.subject" }, Some(&a)),
            title: w("title"),
            hello: w("hello"),
            intro: w("intro"),
            code: Some((w("label"), code.into())),
            term: t(lang, "letter.code_term", None),
            notes: vec![w("ignore")],
            ..Letter::default()
        }
    }

    pub fn test(lang: Lang, server: &str) -> Letter {
        let a = json!({"server": server});
        Letter {
            subject: t(lang, "mail.test.subject", Some(&a)),
            title: t(lang, "letter.test.title", None),
            hello: t(lang, "letter.test.hello", Some(&a)),
            intro: t(lang, "letter.test.intro", None),
            ..Letter::default()
        }
    }

    /// A guest's invitation: to someone who may never have heard of this server.
    pub fn guest(lang: Lang, server: &str, by: &str, place: &str, table: bool, url: &str) -> Letter {
        let a = json!({"server": server, "by": by, "place": place, "kind": if table { "table" } else { "channel" }});
        let w = |s: &str| t(lang, &format!("letter.guest.{s}"), Some(&a));
        Letter {
            subject: t(lang, "mail.guest.subject", Some(&a)),
            title: w("title"),
            hello: w("hello"),
            intro: w("intro"),
            button: Some((w("button"), url.into())),
            place: Some((place.into(), w("place"))),
            notes: vec![w("ignore")],
            ..Letter::default()
        }
    }

    /// An administrator changed someone's username or address. `email`: old and new, hidden
    /// in part — the old address may never have been theirs.
    pub fn changed(lang: Lang, server: &str, user: &str, name: Option<(&str, &str)>, email: Option<(&str, &str)>) -> Letter {
        let a = json!({"server": server, "user": user});
        let w = |s: &str| t(lang, &format!("letter.changed.{s}"), Some(&a));
        let mut facts = Vec::new();
        if let Some((old, new)) = name {
            facts.push((w("username"), format!("{old} → {new}")));
        }
        if let Some((old, new)) = email {
            facts.push((w("email"), format!("{} → {}", hide_email(old), hide_email(new))));
        }
        Letter { subject: w("subject"), title: w("title"), hello: w("hello"), intro: w("intro"), facts, notes: vec![w("ask")], ..Letter::default() }
    }

    pub fn plain(&self, lang: Lang, who: &Sender) -> String {
        let mut p: Vec<String> = vec![join(&self.hello, &self.intro)];
        if let Some((label, code)) = &self.code {
            p.push(format!("{label}:\n\n    {code}"));
        }
        if let Some((name, about)) = &self.place {
            p.push(format!("{name}\n{about}"));
        }
        if !self.facts.is_empty() {
            p.push(self.facts.iter().map(|(k, v)| format!("{k}: {v}")).collect::<Vec<_>>().join("\n"));
        }
        if let Some((label, url)) = &self.button {
            p.push(format!("{label}:\n\n    {url}"));
        }
        p.push(self.term.clone());
        p.extend(self.notes.iter().cloned());
        p.push(format!("— {}\n{}", who.name, t(lang, "letter.sent_by", Some(&json!({"server": who.name}))) + " · " + &host(&who.url)));
        p.retain(|x| !x.trim().is_empty());
        p.join("\n\n") + "\n"
    }

    pub fn draw(&self, lang: Lang, who: &Sender) -> Mail {
        let (html, pictures) = match who.design {
            "night" => night(self, lang, who),
            "chat" => chat(self, lang, who),
            _ => peek(self, lang, who),
        };
        Mail { subject: one_line(&self.subject), text: self.plain(lang, who), html, pictures }
    }
}

/// `a•••@example.com`
pub fn hide_email(e: &str) -> String {
    match e.split_once('@') {
        Some((n, d)) => format!("{}•••@{d}", n.chars().next().map(String::from).unwrap_or_default()),
        None => "•••".into(),
    }
}

fn one_line(s: &str) -> String {
    s.chars().map(|c| if c.is_control() { ' ' } else { c }).collect()
}

fn host(url: &str) -> String {
    url.split_once("://").map_or(url, |x| x.1).trim_end_matches('/').to_string()
}

fn join(a: &str, b: &str) -> String {
    [a.trim(), b.trim()].iter().filter(|x| !x.is_empty()).copied().collect::<Vec<_>>().join(" ")
}

/// Text for HTML, also inside attributes; line breaks stay.
fn e(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 16);
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            '\n' => out.push_str("<br>"),
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out
}

// ------------------------------------------------------------------ pictures

macro_rules! pic {
    ($name:literal, $file:literal, $mime:literal) => {
        Picture { cid: $name, mime: $mime, bytes: std::borrow::Cow::Borrowed(include_bytes!(concat!("../web/mail/", $file))) }
    };
}

/// Servers called Magnup carry the word mark; any other its own logo (or the mascot) and
/// its name.
fn is_magnup(who: &Sender) -> bool {
    who.name.trim().eq_ignore_ascii_case("magnup")
}

fn own_logo(who: &Sender) -> Picture {
    match &who.icon {
        Some((mime, bytes)) => Picture { cid: "logo", mime, bytes: std::borrow::Cow::Owned(bytes.clone()) },
        None => pic!("logo", "maskot.png", "image/png"),
    }
}

/// The server's mark on a light ground (`word`: the word mark on that ground's colour).
fn mark(who: &Sender, word: Picture, ink: &str, align: &str) -> (String, Picture) {
    if is_magnup(who) {
        return (format!(r#"<img src="cid:{}" width="152" height="36" alt="Magnup" style="display:block;border:0;width:152px;height:36px;color:{ink};font-size:20px;font-weight:700">"#, word.cid), word);
    }
    let logo = own_logo(who);
    let h = if who.icon.is_some() { 36 } else { 31 };
    let html = format!(
        r#"<table role="presentation" cellpadding="0" cellspacing="0" border="0" align="{align}"><tr><td valign="middle" style="padding-right:10px"><img src="cid:logo" width="36" height="{h}" alt="" style="display:block;border:0;border-radius:9px;width:36px;height:{h}px"></td><td valign="middle" style="font-size:20px;line-height:1.2;font-weight:700;color:{ink}">{}</td></tr></table>"#,
        e(who.name.trim())
    );
    (html, logo)
}

// ------------------------------------------------------------------ shared parts

const FONT: &str = "font-family:'Segoe UI',Roboto,Helvetica,Arial,sans-serif";
const ORANGE: &str = "#FF643D";
const NAVY: &str = "#111C33";

/// The page around a letter: `ground` behind it, 600 px at most, narrow padding on phones.
/// `dark`: the design is a dark one already, so programs leave its colours alone.
fn page(l: &Letter, lang: Lang, who: &Sender, (ground, link, small): (&str, &str, &str), dark: bool, inner: &str) -> String {
    let scheme = if dark { "dark" } else { "light" };
    let site = host(&who.url);
    format!(
        r#"<!doctype html>
<html lang="{lang}">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<meta name="color-scheme" content="{scheme}">
<meta name="supported-color-schemes" content="{scheme}">
<meta name="format-detection" content="telephone=no,date=no,address=no,email=no">
<title>{title}</title>
<style>
body{{margin:0;padding:0}}
a{{color:{link}}}
@media (max-width:520px){{
.out{{padding:14px 12px 28px !important}}
.in{{padding:26px 22px 30px !important}}
.h{{font-size:25px !important}}
.code{{font-size:38px !important;letter-spacing:6px !important}}
.half{{display:block !important;width:auto !important;text-align:left !important;border-radius:16px 16px 0 0 !important}}
.half2{{display:block !important;width:auto !important;padding:0 24px 24px !important;text-align:left !important;border-radius:0 0 16px 16px !important}}
.face{{width:52px !important}}
.face img{{width:42px !important;height:42px !important}}
}}
</style>
</head>
<body style="margin:0;padding:0;background:{ground};-webkit-text-size-adjust:100%">
<div style="display:none;max-height:0;overflow:hidden;opacity:0;font-size:1px;line-height:1px;color:{ground}">{pre}</div>
<table role="presentation" width="100%" cellpadding="0" cellspacing="0" border="0" bgcolor="{ground}" style="background:{ground};{FONT}">
<tr><td class="out" align="center" style="padding:40px 20px;{FONT}">
<!--[if mso]><table role="presentation" width="600" cellpadding="0" cellspacing="0" border="0"><tr><td><![endif]-->
<table role="presentation" width="100%" cellpadding="0" cellspacing="0" border="0" style="max-width:600px;text-align:left">
{inner}
<tr><td align="center" style="padding:22px 10px 0;{FONT};font-size:13px;line-height:1.6;color:{small}">{sent} · <a href="{url}" style="color:{link}">{site}</a></td></tr>
</table>
<!--[if mso]></td></tr></table><![endif]-->
</td></tr>
</table>
</body>
</html>
"#,
        lang = lang.code(),
        title = e(&one_line(&l.subject)),
        pre = e(&one_line(&join(&l.hello, &l.intro))),
        sent = e(&t(lang, "letter.sent_by", Some(&json!({"server": who.name})))),
        url = e(&who.url),
        site = e(&site),
    )
}

fn para(text: &str, size: u8, color: &str, top: u8) -> String {
    if text.trim().is_empty() {
        return String::new();
    }
    format!(r#"<p style="margin:{top}px 0 0;font-size:{size}px;line-height:1.6;color:{color}">{}</p>"#, e(text))
}

/// A button as a table cell: the whole of it can be tapped, Outlook included.
fn button(label: &str, url: &str) -> String {
    format!(
        r#"<table role="presentation" cellpadding="0" cellspacing="0" border="0"><tr><td bgcolor="{ORANGE}" style="background:{ORANGE};border-radius:12px"><a href="{}" style="display:inline-block;padding:16px 28px;font-size:17px;line-height:1.2;font-weight:700;color:{NAVY};text-decoration:none">{}</a></td></tr></table>"#,
        e(url),
        e(label)
    )
}

/// The address in full, for programs in which the button does nothing.
fn fallback(l: &Letter, lang: Lang, color: &str, link: &str, top: u8) -> String {
    let Some((_, url)) = &l.button else { return String::new() };
    format!(
        r#"<p style="margin:{top}px 0 0;font-size:14px;line-height:1.6;color:{color}">{}<br><a href="{u}" style="color:{link};word-break:break-all">{u}</a></p>"#,
        e(&t(lang, "letter.fallback", None)),
        u = e(url)
    )
}

fn facts(l: &Letter, key: &str, val: &str) -> String {
    l.facts
        .iter()
        .map(|(k, v)| format!(r#"<div style="font-size:13px;line-height:1.5;color:{key}">{}</div><div style="margin-bottom:10px;font-size:16px;line-height:1.5;font-weight:600;color:{val};word-break:break-word">{}</div>"#, e(k), e(v)))
        .collect()
}

fn code_digits(code: &str, size: u8, color: &str) -> String {
    format!(r#"<div class="code" style="font-size:{size}px;line-height:1.1;font-weight:700;letter-spacing:10px;color:{color}">{}</div>"#, e(code))
}

// ------------------------------------------------------------------ A: night

fn night(l: &Letter, lang: Lang, who: &Sender) -> (String, Vec<Picture>) {
    let (text, soft, faint, link) = ("#E8ECF6", "#C3CBDD", "#9AA6C0", "#FF8A6B");
    let magnup = is_magnup(who);
    let mut pictures = vec![if magnup { pic!("banner", "gece.jpg", "image/jpeg") } else { pic!("banner", "gece-bos.jpg", "image/jpeg") }];
    let mut b = String::new();
    if !magnup {
        let (html, logo) = mark(who, pic!("logo", "maskot.png", "image/png"), text, "left");
        b += &format!(r#"<div style="margin-bottom:22px;overflow:hidden">{html}</div>"#);
        pictures.push(logo);
    }
    b += &format!(r#"<h1 class="h" style="margin:0;font-size:28px;line-height:1.25;font-weight:700;color:{text}">{}</h1>"#, e(&l.title));
    b += &para(&join(&l.hello, &l.intro), 16, soft, 14);
    if let Some((_, code)) = &l.code {
        b += &format!(
            r##"<table role="presentation" width="100%" cellpadding="0" cellspacing="0" border="0" style="margin-top:24px"><tr><td align="center" bgcolor="#151D35" style="padding:26px 6px 26px 16px;background:#151D35;border:1px solid {ORANGE};border-radius:14px">{}</td></tr></table>"##,
            code_digits(code, 46, "#FFFFFF")
        );
    }
    if !l.facts.is_empty() {
        b += &format!(r##"<table role="presentation" width="100%" cellpadding="0" cellspacing="0" border="0" style="margin-top:24px"><tr><td bgcolor="#151D35" style="padding:20px 24px 10px;background:#151D35;border-radius:14px">{}</td></tr></table>"##, facts(l, faint, "#FFFFFF"));
    }
    if let Some((place, about)) = &l.place {
        b += &format!(
            r##"<table role="presentation" width="100%" cellpadding="0" cellspacing="0" border="0" style="margin-top:24px"><tr><td bgcolor="#151D35" style="padding:18px 24px;background:#151D35;border-radius:14px"><div style="font-size:20px;line-height:1.3;font-weight:700;color:#FFFFFF;word-break:break-word">{}</div><div style="margin-top:4px;font-size:14px;line-height:1.5;color:{faint}">{}</div></td></tr></table>"##,
            e(place),
            e(about)
        );
    }
    if let Some((label, url)) = &l.button {
        b += &format!(r#"<div style="margin-top:24px">{}</div>"#, button(label, url));
    }
    b += &para(&l.term, 15, soft, 22);
    b += &fallback(l, lang, faint, link, 22);
    for n in &l.notes {
        b += &para(n, 14, faint, 14);
    }
    let inner = format!(
        r##"<tr><td bgcolor="#070B18" style="background:#070B18;border-radius:20px 20px 0 0;font-size:0;line-height:0"><img src="cid:banner" width="600" alt="{}" style="display:block;border:0;width:100%;max-width:600px;height:auto;border-radius:20px 20px 0 0;color:{text};font-size:22px;line-height:2"></td></tr>
<tr><td class="in" bgcolor="#0C1224" style="padding:34px 40px 40px;background:#0C1224;border-radius:0 0 20px 20px;{FONT};color:{text}">{b}</td></tr>"##,
        e(who.name.trim())
    );
    (page(l, lang, who, ("#050812", link, "#8B97B2"), true, &inner), pictures)
}

// ------------------------------------------------------------------ B: the curious mascot

fn peek(l: &Letter, lang: Lang, who: &Sender) -> (String, Vec<Picture>) {
    let (soft, faint, link) = ("#3D4963", "#56617A", "#B8391A");
    let (html, logo) = mark(who, pic!("logo", "yazi-beyaz.png", "image/png"), NAVY, "left");
    let mut pictures = vec![logo];
    let mut b = format!(r#"<div style="margin-bottom:28px;overflow:hidden">{html}</div>"#);
    b += &format!(r#"<h1 class="h" style="margin:0;font-size:30px;line-height:1.25;font-weight:700;color:{NAVY}">{}</h1>"#, e(&l.title));
    b += &para(&join(&l.hello, &l.intro), 16, soft, 14);
    // The box it looks over: the code, where the button leads, or what changed.
    let cells = if let Some((_, code)) = &l.code {
        format!(r#"<td align="center" bgcolor="{NAVY}" style="padding:28px 6px 28px 16px;background:{NAVY};border-radius:16px">{}</td>"#, code_digits(code, 50, "#FFFFFF"))
    } else if !l.facts.is_empty() {
        format!(r#"<td bgcolor="{NAVY}" style="padding:22px 26px 12px;background:{NAVY};border-radius:16px">{}</td>"#, facts(l, "#B9C3D9", "#FFFFFF"))
    } else if let (Some((place, about)), Some((label, url))) = (&l.place, &l.button) {
        format!(
            r##"<td class="half" valign="middle" bgcolor="{NAVY}" style="padding:24px;background:{NAVY};border-radius:16px 0 0 16px"><div style="font-size:21px;line-height:1.3;font-weight:700;color:#FFFFFF;word-break:break-word">{}</div><div style="margin-top:4px;font-size:14px;line-height:1.5;color:#B9C3D9">{}</div></td><td class="half2" valign="middle" align="right" bgcolor="{NAVY}" style="padding:24px 24px 24px 0;background:{NAVY};border-radius:0 16px 16px 0">{}</td>"##,
            e(place),
            e(about),
            button(label, url)
        )
    } else {
        String::new()
    };
    if !cells.is_empty() {
        pictures.push(pic!("mascot", "bakan.png", "image/png"));
        b += &format!(
            r#"<table role="presentation" width="100%" cellpadding="0" cellspacing="0" border="0" style="margin-top:22px"><tr><td align="center" style="font-size:0;line-height:0"><img src="cid:mascot" width="150" height="71" alt="" style="display:block;border:0;width:150px;height:71px"></td></tr></table><table role="presentation" width="100%" cellpadding="0" cellspacing="0" border="0" bgcolor="{NAVY}" style="background:{NAVY};border-radius:16px"><tr>{cells}</tr></table>"#
        );
    }
    if let (Some((label, url)), true) = (&l.button, l.place.is_none()) {
        b += &format!(r#"<div style="margin-top:24px">{}</div>"#, button(label, url));
    }
    b += &para(&l.term, 15, soft, 22);
    b += &fallback(l, lang, faint, link, 22);
    for n in &l.notes {
        b += &para(n, 14, faint, 14);
    }
    let inner = format!(r##"<tr><td class="in" bgcolor="#FFFFFF" style="padding:36px 44px 42px;background:#FFFFFF;border-radius:20px;{FONT};color:{NAVY}">{b}</td></tr>"##);
    (page(l, lang, who, ("#E9EDF5", link, faint), false, &inner), pictures)
}

// ------------------------------------------------------------------ C: a chat

fn chat(l: &Letter, lang: Lang, who: &Sender) -> (String, Vec<Picture>) {
    let (soft, faint, link) = ("#3D4963", "#56617A", "#B8391A");
    let (html, logo) = mark(who, pic!("logo", "yazi-gri.png", "image/png"), NAVY, "center");
    let mut pictures = vec![logo];
    let face = match &who.icon {
        Some(_) if !is_magnup(who) => "logo",
        _ => {
            pictures.push(pic!("face", "yuz.png", "image/png"));
            "face"
        }
    };
    let bubble = |body: &str, bg: &str, first: bool, pad: &str| {
        let r = if first { "6px 20px 20px 20px" } else { "20px" };
        format!(r#"<table role="presentation" cellpadding="0" cellspacing="0" border="0" style="margin-top:10px"><tr><td bgcolor="{bg}" style="padding:{pad};background:{bg};border-radius:{r}">{body}</td></tr></table>"#)
    };
    let white = |body: &str, first: bool| bubble(body, "#FFFFFF", first, "15px 20px");
    let mut b = format!(r#"<div style="padding-left:4px;font-size:15px;line-height:1.4;font-weight:700;color:{NAVY}">{}</div>"#, e(who.name.trim()));
    let first = if l.hello.trim().is_empty() { &l.title } else { &l.hello };
    b += &white(&format!(r#"<h1 style="margin:0;font-size:21px;line-height:1.3;font-weight:700;color:{NAVY}">{}</h1>"#, e(first)), true);
    if !l.intro.trim().is_empty() {
        b += &white(&para(&l.intro, 16, soft, 0), false);
    }
    if let Some((label, code)) = &l.code {
        b += &bubble(&format!(r#"<div style="margin-bottom:8px;font-size:14px;line-height:1.4;font-weight:600;color:{NAVY}">{}</div>{}"#, e(label), code_digits(code, 50, NAVY)), ORANGE, false, "18px 16px 20px 26px");
    }
    if !l.facts.is_empty() {
        b += &white(&facts(l, faint, NAVY), false);
    }
    if let Some((label, url)) = &l.button {
        let to = l.place.as_ref().map(|p| format!(r#"<div style="font-size:14px;line-height:1.4;font-weight:600;color:{NAVY}">{}</div>"#, e(&p.0))).unwrap_or_default();
        b += &format!(
            r#"<table role="presentation" cellpadding="0" cellspacing="0" border="0" style="margin-top:10px"><tr><td bgcolor="{ORANGE}" style="background:{ORANGE};border-radius:20px"><a href="{}" style="display:inline-block;padding:17px 28px;font-size:19px;line-height:1.3;font-weight:700;color:{NAVY};text-decoration:none">{to}{}</a></td></tr></table>"#,
            e(url),
            e(label)
        );
        b += &white(&fallback(l, lang, faint, link, 0), false);
    }
    let last = join(&l.term, &l.notes.join(" "));
    if !last.is_empty() {
        b += &white(&para(&last, 15, soft, 0), false);
    }
    let inner = format!(
        r#"<tr><td align="center" style="padding:6px 0 34px;{FONT}">{html}</td></tr>
<tr><td><table role="presentation" width="100%" cellpadding="0" cellspacing="0" border="0"><tr><td class="face" width="72" valign="top" style="width:72px"><img src="cid:{face}" width="56" height="56" alt="" style="display:block;border:0;width:56px;height:56px;border-radius:50%"></td><td valign="top" style="{FONT};color:{NAVY}">{b}</td></tr></table></td></tr>"#
    );
    (page(l, lang, who, ("#E4E9F3", link, faint), false, &inner), pictures)
}

// ------------------------------------------------------------------ preview

/// The kinds the panel shows.
pub const SAMPLES: [&str; 4] = ["verify", "reset", "guest", "changed"];

/// An example letter for the panel, drawn as it would go out, with its pictures in place.
pub fn sample(kind: &str, lang: Lang, who: &Sender) -> Mail {
    let name = who.name.as_str();
    let l = match kind {
        "reset" => Letter::code(lang, true, name, "deniz", "730264"),
        "guest" => Letter::guest(lang, name, "Ayşe", if lang == crate::i18n::TR { "#toplantı" } else { "#meeting" }, false, &format!("{}/guest#Zk3vQ9sLx7Pq2WnB8tYcRd", who.url)),
        "changed" => Letter::changed(lang, name, "deniz", Some(("deniz34", "deniz")), Some(("deniz@example.com", "yilmaz@example.com"))),
        _ => Letter::code(lang, false, name, "deniz", "482917"),
    };
    l.draw(lang, who)
}

/// The HTML with `cid:` pictures written into it, for showing outside a mail program.
pub fn standalone(m: &Mail) -> String {
    use base64::Engine;
    let mut html = m.html.clone();
    for p in &m.pictures {
        let data = format!("data:{};base64,{}", p.mime, base64::engine::general_purpose::STANDARD.encode(&p.bytes));
        html = html.replace(&format!("cid:{}\"", p.cid), &format!("{data}\""));
    }
    html
}

/// What the panel's design picker needs to know.
pub fn choices(current: &str) -> Value {
    json!({"design": design_or_default(current), "designs": DESIGNS, "samples": SAMPLES})
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::{EN, TR};

    fn who(design: &'static str, name: &str) -> Sender {
        Sender { design, name: name.into(), url: "https://chat.example.com".into(), icon: None }
    }

    fn letters(lang: Lang) -> Vec<Letter> {
        vec![
            Letter::code(lang, false, "Magnup", "deniz", "482917"),
            Letter::code(lang, true, "Magnup", "deniz", "730264"),
            Letter::test(lang, "Magnup"),
            Letter::guest(lang, "Magnup", "Ayşe", "#toplantı", false, "https://chat.example.com/guest#anahtar"),
            Letter::changed(lang, "Magnup", "deniz", Some(("eski", "deniz")), Some(("a@b.co", "c@d.co"))),
        ]
    }

    #[test]
    fn every_design_says_everything_the_plain_text_says() {
        for lang in [TR, EN] {
            for design in DESIGNS {
                for name in ["Magnup", "Kahve Evi"] {
                    let w = who(design, name);
                    for l in letters(lang) {
                        let m = l.draw(lang, &w);
                        let hello = if l.hello.is_empty() { &l.title } else { &l.hello };
                        for part in [hello, &l.intro, &l.term].into_iter().chain(&l.notes).chain(l.facts.iter().map(|f| &f.1)).chain(l.code.iter().map(|c| &c.1)).chain(l.button.iter().map(|b| &b.1)).chain(l.place.iter().map(|p| &p.0)) {
                            assert!(m.text.contains(part.as_str()), "{design}: {part} not in the text");
                            assert!(m.html.contains(&e(part)), "{design}: {part} not in the HTML");
                        }
                        // Not a text that is missing from the catalogue, and nothing from outside.
                        assert!(!m.html.contains("letter.") && !m.text.contains("letter."), "{}", m.text);
                        assert!(!m.html.contains("src=\"http") && !m.html.contains("<script"));
                        for p in &m.pictures {
                            assert_eq!(m.html.matches(&format!("cid:{}\"", p.cid)).count().min(1), 1, "{design}: {} unused", p.cid);
                        }
                        assert_eq!(m.html.matches("cid:").count(), standalone(&m).matches("data:image").count());
                        assert!(m.html.len() < 60_000, "mail programs cut long mails");
                    }
                }
            }
        }
    }

    #[test]
    fn names_cannot_write_html_or_headers() {
        let bad = "<img src=x onerror=1>\"'&\r\nBcc: a@b.co";
        for design in DESIGNS {
            let mut w = who(design, bad);
            w.icon = Some(("image/png", vec![1, 2, 3]));
            let m = Letter::guest(TR, bad, bad, bad, false, "https://x/\"><b>").draw(TR, &w);
            assert!(!m.html.contains("<img src=x") && !m.html.contains("\"><b>"), "{design}");
            assert!(!m.subject.contains('\r') && !m.subject.contains('\n'));
        }
    }

    #[test]
    fn addresses_are_hidden_in_part() {
        assert_eq!(hide_email("deniz@example.com"), "d•••@example.com");
        let m = Letter::changed(TR, "Magnup", "deniz", None, Some(("eski@a.co", "yeni@b.co"))).draw(TR, &who("peek", "Magnup"));
        assert!(!m.html.contains("yeni@") && !m.text.contains("yeni@") && m.text.contains("y•••@b.co"));
    }
}
