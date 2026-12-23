//! Translations of the texts the server produces (docs/COK-DIL.md).
//!
//! * The catalogues are `locales/<lang>.json`: one flat object of `key → ICU message`,
//!   built into the binary. English is the source language, Turkish the first complete
//!   translation; a missing key falls back to English, then Turkish, then the key itself.
//! * Messages use a subset of ICU MessageFormat: `{name}`, `{n, number}`,
//!   `{n, plural, =0{…} one{…} few{…} many{…} other{…}}` (with `#` for the number),
//!   `{x, select, a{…} other{…}}` and ICU apostrophe quoting (`'{'`, `''`). Plural categories
//!   follow CLDR for the languages the project plans (tr, az, en, de, ru, uk, ar, fa).
//! * Code that builds a text for a person usually does not know who will read it (a channel
//!   event goes to people with different languages). It writes a *deferred* text instead:
//!   [`mark`] (or the [`tx!`](crate::tx) macro) encodes a key and its arguments between
//!   Unicode non-characters, and whatever finally sends the text renders it in the reader's
//!   language: [`render_text`] for a plain string, [`render_frame`] for a serialised JSON
//!   frame (the hub does this once per language, not once per connection).

use serde_json::{Map, Value};
use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::OnceLock;

/// Starts a deferred text.
pub const OPEN: char = '\u{FDD0}';
/// Separates the key from its JSON arguments.
pub const SEP: char = '\u{FDD1}';
/// Ends a deferred text.
pub const CLOSE: char = '\u{FDD2}';

/// The catalogues built in, English first (it is the first fallback).
const CATALOGUES: &[(&str, &str)] = &[("en", include_str!("../locales/en.json")), ("tr", include_str!("../locales/tr.json"))];

/// The server's default language: texts stored in the database (system lines' `text`) and
/// connections that do not say which language they want.
pub const DEFAULT: Lang = Lang(1);
pub const EN: Lang = Lang(0);
pub const TR: Lang = Lang(1);

/// A language the server has a catalogue for (an index into [`CATALOGUES`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub struct Lang(pub u8);

/// How many languages have a catalogue.
pub const COUNT: usize = CATALOGUES.len();

impl Lang {
    /// The catalogue for a BCP 47 tag: exact, then the primary language (`pt-BR` → `pt`),
    /// otherwise English.
    pub fn from_tag(tag: &str) -> Lang {
        Self::find(tag).unwrap_or(EN)
    }

    /// Like [`Lang::from_tag`] but `None` when no catalogue matches.
    pub fn find(tag: &str) -> Option<Lang> {
        let t = tag.trim().replace('_', "-").to_ascii_lowercase();
        if t.is_empty() {
            return None;
        }
        let primary = t.split('-').next().unwrap_or("");
        CATALOGUES.iter().position(|(c, _)| *c == t).or_else(|| CATALOGUES.iter().position(|(c, _)| *c == primary)).map(|i| Lang(i as u8))
    }

    pub fn code(self) -> &'static str {
        CATALOGUES[self.0 as usize].0
    }

    pub fn all() -> impl Iterator<Item = Lang> {
        (0..COUNT as u8).map(Lang)
    }
}

/// A valid BCP 47-looking tag (`tr`, `en-GB`, `az-Latn`), lower-cased language part; at
/// most 35 characters. The server stores any such tag (a later version may have its
/// catalogue) and renders with the closest catalogue it has.
pub fn normalize_tag(tag: &str) -> Option<String> {
    let t = tag.trim().replace('_', "-");
    if t.is_empty() || t.len() > 35 {
        return None;
    }
    let mut parts = t.split('-');
    let lang = parts.next()?;
    if !(2..=3).contains(&lang.len()) || !lang.chars().all(|c| c.is_ascii_alphabetic()) {
        return None;
    }
    let mut out = lang.to_ascii_lowercase();
    for p in parts {
        if p.is_empty() || p.len() > 8 || !p.chars().all(|c| c.is_ascii_alphanumeric()) {
            return None;
        }
        out.push('-');
        out.push_str(p);
    }
    Some(out)
}

// ------------------------------------------------------------------ messages

#[derive(Debug, Clone, PartialEq)]
enum Node {
    Text(String),
    Arg(String),
    /// `{n, number}`: digits grouped the language's way.
    Number(String),
    /// `#` inside a plural branch.
    Hash,
    Plural { arg: String, offset: i64, branches: Vec<(String, Vec<Node>)> },
    Select { arg: String, branches: Vec<(String, Vec<Node>)> },
}

struct Catalogue {
    code: &'static str,
    msgs: HashMap<String, Vec<Node>>,
}

fn catalogues() -> &'static [Catalogue] {
    static C: OnceLock<Vec<Catalogue>> = OnceLock::new();
    C.get_or_init(|| {
        CATALOGUES
            .iter()
            .map(|(code, src)| {
                let raw: Map<String, Value> = serde_json::from_str(src).unwrap_or_else(|e| panic!("locales/{code}.json: {e}"));
                let mut msgs = HashMap::with_capacity(raw.len());
                for (k, v) in raw {
                    let Some(s) = v.as_str() else { continue };
                    match parse(s) {
                        Ok(n) => {
                            msgs.insert(k, n);
                        }
                        Err(e) => panic!("locales/{code}.json `{k}`: {e}"),
                    }
                }
                Catalogue { code, msgs }
            })
            .collect()
    })
}

/// Whether a key exists in any catalogue.
pub fn has(key: &str) -> bool {
    catalogues().iter().any(|c| c.msgs.contains_key(key))
}

/// Parses an ICU message (the subset described in the module docs).
fn parse(s: &str) -> Result<Vec<Node>, String> {
    let chars: Vec<char> = s.chars().collect();
    let mut pos = 0;
    let nodes = parse_nodes(&chars, &mut pos, false)?;
    if pos < chars.len() {
        return Err(format!("unexpected `}}` at {pos}"));
    }
    Ok(nodes)
}

fn parse_nodes(c: &[char], pos: &mut usize, in_plural: bool) -> Result<Vec<Node>, String> {
    let mut out = Vec::new();
    let mut text = String::new();
    while *pos < c.len() {
        let ch = c[*pos];
        match ch {
            '\'' => {
                // ICU: '' is one apostrophe; '{…' quotes until the next lone apostrophe;
                // any other apostrophe is literal.
                let next = c.get(*pos + 1).copied();
                if next == Some('\'') {
                    text.push('\'');
                    *pos += 2;
                } else if matches!(next, Some('{') | Some('}')) || (in_plural && next == Some('#')) {
                    *pos += 1;
                    while *pos < c.len() {
                        if c[*pos] == '\'' {
                            if c.get(*pos + 1) == Some(&'\'') {
                                text.push('\'');
                                *pos += 2;
                                continue;
                            }
                            *pos += 1;
                            break;
                        }
                        text.push(c[*pos]);
                        *pos += 1;
                    }
                } else {
                    text.push('\'');
                    *pos += 1;
                }
            }
            '{' => {
                if !text.is_empty() {
                    out.push(Node::Text(std::mem::take(&mut text)));
                }
                *pos += 1;
                out.push(parse_arg(c, pos)?);
            }
            '}' => break,
            '#' if in_plural => {
                if !text.is_empty() {
                    out.push(Node::Text(std::mem::take(&mut text)));
                }
                out.push(Node::Hash);
                *pos += 1;
            }
            _ => {
                text.push(ch);
                *pos += 1;
            }
        }
    }
    if !text.is_empty() {
        out.push(Node::Text(text));
    }
    Ok(out)
}

fn skip_ws(c: &[char], pos: &mut usize) {
    while *pos < c.len() && c[*pos].is_whitespace() {
        *pos += 1;
    }
}

fn word(c: &[char], pos: &mut usize) -> String {
    skip_ws(c, pos);
    let mut w = String::new();
    while *pos < c.len() && !c[*pos].is_whitespace() && !matches!(c[*pos], ',' | '{' | '}') {
        w.push(c[*pos]);
        *pos += 1;
    }
    skip_ws(c, pos);
    w
}

/// After `{`: an argument up to its closing `}`.
fn parse_arg(c: &[char], pos: &mut usize) -> Result<Node, String> {
    let name = word(c, pos);
    if name.is_empty() || !name.chars().all(|x| x.is_alphanumeric() || x == '_') {
        return Err(format!("bad argument name `{name}`"));
    }
    match c.get(*pos) {
        Some('}') => {
            *pos += 1;
            Ok(Node::Arg(name))
        }
        Some(',') => {
            *pos += 1;
            let kind = word(c, pos);
            match kind.as_str() {
                "number" => {
                    if c.get(*pos) == Some(&',') {
                        // A style (`integer`): ignored.
                        *pos += 1;
                        word(c, pos);
                    }
                    if c.get(*pos) != Some(&'}') {
                        return Err(format!("`{name}`: missing `}}`"));
                    }
                    *pos += 1;
                    Ok(Node::Number(name))
                }
                "plural" | "select" => {
                    if c.get(*pos) != Some(&',') {
                        return Err(format!("`{name}`: missing `,` after {kind}"));
                    }
                    *pos += 1;
                    let plural = kind == "plural";
                    let mut offset = 0;
                    let mut branches = Vec::new();
                    loop {
                        let sel = word(c, pos);
                        if sel.is_empty() {
                            break;
                        }
                        if let Some(o) = sel.strip_prefix("offset:") {
                            offset = o.parse().map_err(|_| format!("`{name}`: bad offset"))?;
                            continue;
                        }
                        if c.get(*pos) != Some(&'{') {
                            return Err(format!("`{name}`: `{sel}` needs a {{…}} branch"));
                        }
                        *pos += 1;
                        let body = parse_nodes(c, pos, plural)?;
                        if c.get(*pos) != Some(&'}') {
                            return Err(format!("`{name}`: branch `{sel}` is not closed"));
                        }
                        *pos += 1;
                        if plural && !(sel.starts_with('=') || matches!(sel.as_str(), "zero" | "one" | "two" | "few" | "many" | "other")) {
                            return Err(format!("`{name}`: unknown plural category `{sel}`"));
                        }
                        branches.push((sel, body));
                    }
                    if !branches.iter().any(|(s, _)| s == "other") {
                        return Err(format!("`{name}`: an `other` branch is required"));
                    }
                    if c.get(*pos) != Some(&'}') {
                        return Err(format!("`{name}`: missing `}}`"));
                    }
                    *pos += 1;
                    Ok(if plural { Node::Plural { arg: name, offset, branches } } else { Node::Select { arg: name, branches } })
                }
                _ => Err(format!("`{name}`: unknown argument type `{kind}`")),
            }
        }
        _ => Err(format!("`{name}`: missing `}}`")),
    }
}

/// The argument names a message uses (for the checker and tests).
pub fn arg_names(msg: &str) -> Result<Vec<String>, String> {
    fn walk(nodes: &[Node], out: &mut Vec<String>) {
        for n in nodes {
            match n {
                Node::Arg(a) | Node::Number(a) => out.push(a.clone()),
                Node::Plural { arg, branches, .. } | Node::Select { arg, branches } => {
                    out.push(arg.clone());
                    for (_, b) in branches {
                        walk(b, out);
                    }
                }
                _ => {}
            }
        }
    }
    let mut out = Vec::new();
    walk(&parse(msg)?, &mut out);
    out.sort();
    out.dedup();
    Ok(out)
}

// ------------------------------------------------------------------ plural rules

/// CLDR cardinal plural category of `n` in language `code`. Only the integer and
/// "has a fraction" distinction matters for the texts the server writes.
pub fn plural_category(code: &str, n: f64) -> &'static str {
    let int = n.fract() == 0.0;
    let i = n.abs().trunc() as u64;
    let lang = code.split('-').next().unwrap_or(code);
    match lang {
        // en, de: one = i is 1 and no visible fraction.
        "en" | "de" | "nl" | "sv" | "it" => {
            if int && i == 1 {
                "one"
            } else {
                "other"
            }
        }
        // tr, az: one = n is 1.
        "tr" | "az" => {
            if n == 1.0 {
                "one"
            } else {
                "other"
            }
        }
        // fa: one = i is 0 or n is 1.
        "fa" => {
            if i == 0 || n == 1.0 {
                "one"
            } else {
                "other"
            }
        }
        // ru, uk: integers only; fractions are "other".
        "ru" | "uk" => {
            if !int {
                return "other";
            }
            let (m10, m100) = (i % 10, i % 100);
            if m10 == 1 && m100 != 11 {
                "one"
            } else if (2..=4).contains(&m10) && !(12..=14).contains(&m100) {
                "few"
            } else {
                "many"
            }
        }
        "ar" => {
            if !int {
                return "other";
            }
            let m100 = i % 100;
            match i {
                0 => "zero",
                1 => "one",
                2 => "two",
                _ if (3..=10).contains(&m100) => "few",
                _ if (11..=99).contains(&m100) => "many",
                _ => "other",
            }
        }
        _ => {
            if int && i == 1 {
                "one"
            } else {
                "other"
            }
        }
    }
}

// ------------------------------------------------------------------ rendering

fn arg_text(v: Option<&Value>, lang: Lang, depth: u8) -> String {
    match v {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(s)) => render_text_depth(s, lang, depth + 1).into_owned(),
        Some(Value::Number(n)) => n.to_string(),
        Some(Value::Bool(b)) => b.to_string(),
        Some(v) => v.to_string(),
    }
}

fn format_nodes(nodes: &[Node], code: &str, args: Option<&Map<String, Value>>, lang: Lang, hash: Option<f64>, depth: u8, out: &mut String) {
    for n in nodes {
        match n {
            Node::Text(t) => out.push_str(t),
            Node::Hash => {
                if let Some(h) = hash {
                    out.push_str(&grouped(code, h));
                }
            }
            Node::Arg(a) => out.push_str(&arg_text(args.and_then(|m| m.get(a)), lang, depth)),
            Node::Number(a) => match args.and_then(|m| m.get(a)).and_then(Value::as_f64) {
                Some(x) => out.push_str(&grouped(code, x)),
                None => out.push_str(&arg_text(args.and_then(|m| m.get(a)), lang, depth)),
            },
            Node::Plural { arg, offset, branches } => {
                let v = args.and_then(|m| m.get(arg));
                let x = v.and_then(Value::as_f64).or_else(|| v.and_then(Value::as_str).and_then(|s| s.parse().ok())).unwrap_or(0.0);
                let exact = format!("={}", num_text(x));
                let cat = plural_category(code, x - *offset as f64);
                let body = branches
                    .iter()
                    .find(|(s, _)| *s == exact)
                    .or_else(|| branches.iter().find(|(s, _)| s == cat))
                    .or_else(|| branches.iter().find(|(s, _)| s == "other"))
                    .map(|(_, b)| b);
                if let Some(b) = body {
                    format_nodes(b, code, args, lang, Some(x - *offset as f64), depth, out);
                }
            }
            Node::Select { arg, branches } => {
                let v = arg_text(args.and_then(|m| m.get(arg)), lang, depth);
                let body = branches.iter().find(|(s, _)| *s == v).or_else(|| branches.iter().find(|(s, _)| s == "other")).map(|(_, b)| b);
                if let Some(b) = body {
                    format_nodes(b, code, args, lang, hash, depth, out);
                }
            }
        }
    }
}

/// A number with thousands grouped the way `code` writes them (1.240 in Turkish and
/// German, 1,240 in English, 1 240 in Russian and Ukrainian).
pub fn grouped(code: &str, x: f64) -> String {
    let raw = num_text(x);
    if x.fract() != 0.0 || x.abs() < 1000.0 {
        return raw;
    }
    let sep = match code.split('-').next().unwrap_or(code) {
        "tr" | "az" | "de" | "nl" | "it" => ".",
        "ru" | "uk" | "fr" => "\u{a0}",
        _ => ",",
    };
    let (sign, digits) = raw.strip_prefix('-').map_or(("", raw.as_str()), |d| ("-", d));
    let mut out = String::from(sign);
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push_str(sep);
        }
        out.push(ch);
    }
    out
}

fn num_text(x: f64) -> String {
    if x.fract() == 0.0 && x.abs() < 1e15 {
        format!("{}", x as i64)
    } else {
        format!("{x}")
    }
}

/// The text for `key` in `lang`: `lang` → English → Turkish → the key itself.
pub fn t(lang: Lang, key: &str, args: Option<&Value>) -> String {
    t_depth(lang, key, args, 0)
}

fn t_depth(lang: Lang, key: &str, args: Option<&Value>, depth: u8) -> String {
    let cats = catalogues();
    let order = [lang.0 as usize, EN.0 as usize, TR.0 as usize];
    for idx in order {
        if let Some(nodes) = cats.get(idx).and_then(|c| c.msgs.get(key)) {
            let mut out = String::new();
            format_nodes(nodes, cats[idx].code, args.and_then(Value::as_object), Lang(idx as u8), None, depth, &mut out);
            return out;
        }
    }
    key.to_string()
}

/// A deferred text: rendered in each reader's language when it is sent (see the module docs).
pub fn mark(key: &str, args: Option<Value>) -> String {
    let mut s = String::with_capacity(key.len() + 8);
    s.push(OPEN);
    s.push_str(key);
    if let Some(a) = args.filter(|a| a.as_object().is_some_and(|o| !o.is_empty())) {
        s.push(SEP);
        s.push_str(&a.to_string());
    }
    s.push(CLOSE);
    s
}

/// `tx!("key")`, `tx!("key", name = value, n = 3)`: a deferred text ([`mark`]).
#[macro_export]
macro_rules! tx {
    ($key:expr) => {
        $crate::i18n::mark($key, None)
    };
    ($key:expr, $($name:ident = $val:expr),+ $(,)?) => {
        $crate::i18n::mark($key, Some(::serde_json::json!({ $(stringify!($name): $val),+ })))
    };
}

/// Whether `s` holds a deferred text.
pub fn is_marked(s: &str) -> bool {
    s.contains(OPEN)
}

/// When `s` is exactly one deferred text: its key and arguments.
pub fn decode(s: &str) -> Option<(String, Option<Value>)> {
    let inner = s.strip_prefix(OPEN)?.strip_suffix(CLOSE)?;
    // Exactly one: the outer marker must not close early.
    let mut depth = 0i32;
    for ch in inner.chars() {
        match ch {
            OPEN => depth += 1,
            CLOSE => {
                depth -= 1;
                if depth < 0 {
                    return None;
                }
            }
            _ => {}
        }
    }
    Some(split(inner))
}

fn split(inner: &str) -> (String, Option<Value>) {
    match inner.split_once(SEP) {
        Some((k, a)) => (k.to_string(), serde_json::from_str(a).ok()),
        None => (inner.to_string(), None),
    }
}

/// Finds the end (byte index of the matching [`CLOSE`]) of a marker whose content starts at `from`.
fn matching_close(s: &str, from: usize) -> Option<usize> {
    let mut depth = 0i32;
    for (i, ch) in s[from..].char_indices() {
        match ch {
            OPEN => depth += 1,
            CLOSE => {
                if depth == 0 {
                    return Some(from + i);
                }
                depth -= 1;
            }
            _ => {}
        }
    }
    None
}

/// Renders every deferred text in a plain string. A marker that never closes (a text cut in
/// the middle, a stray character) is dropped; the text around it is kept.
pub fn render_text(s: &str, lang: Lang) -> Cow<'_, str> {
    render_text_depth(s, lang, 0)
}

fn render_text_depth(s: &str, lang: Lang, depth: u8) -> Cow<'_, str> {
    if !s.contains(OPEN) && !s.contains(CLOSE) && !s.contains(SEP) {
        return Cow::Borrowed(s);
    }
    if depth > 8 {
        return Cow::Owned(strip(s));
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find(OPEN) {
        out.push_str(&rest[..i]);
        let start = i + OPEN.len_utf8();
        match matching_close(rest, start) {
            Some(end) => {
                let (key, args) = split(&rest[start..end]);
                out.push_str(&t_depth(lang, &key, args.as_ref(), depth));
                rest = &rest[end + CLOSE.len_utf8()..];
            }
            None => {
                rest = &rest[start..];
            }
        }
    }
    out.push_str(rest);
    Cow::Owned(strip(&out))
}

fn strip(s: &str) -> String {
    s.chars().filter(|c| !matches!(*c, OPEN | SEP | CLOSE)).collect()
}

/// Removes marker characters from text that came from outside (a person cannot write a
/// deferred text that the server would render).
pub fn sanitize(s: &str) -> Cow<'_, str> {
    if s.contains([OPEN, SEP, CLOSE]) {
        Cow::Owned(strip(s))
    } else {
        Cow::Borrowed(s)
    }
}

/// Whether raw JSON text might decode to a string with marker characters (raw, or written
/// as `\uFDD0`-style escapes).
pub fn may_hold_marker(json: &str) -> bool {
    json.contains([OPEN, SEP, CLOSE]) || json.contains("\\ufdd") || json.contains("\\uFDD") || json.contains("\\uFdd") || json.contains("\\ufDD")
}

/// Removes marker characters from every string in a value (keys too).
pub fn sanitize_value(v: &mut Value) {
    match v {
        Value::String(s) => {
            if let Cow::Owned(clean) = sanitize(s) {
                *s = clean;
            }
        }
        Value::Array(a) => a.iter_mut().for_each(sanitize_value),
        Value::Object(o) => {
            let dirty: Vec<String> = o.keys().filter(|k| sanitize(k).len() != k.len()).cloned().collect();
            for k in dirty {
                if let Some(x) = o.remove(&k) {
                    o.insert(sanitize(&k).into_owned(), x);
                }
            }
            o.values_mut().for_each(sanitize_value);
        }
        _ => {}
    }
}

/// Renders the deferred texts inside a serialised JSON frame. Inside a frame a marker's
/// content is JSON-escaped (it sits in a JSON string): it is unescaped, rendered and
/// escaped again. Whatever does not form a marker inside one JSON string (a stray marker
/// character from outside text, a marker that never closes) only loses its marker
/// characters: the frame stays valid JSON and nothing else is cut.
pub fn render_frame(frame: &str, lang: Lang) -> Cow<'_, str> {
    if !frame.contains(OPEN) {
        return Cow::Borrowed(frame);
    }
    let mut out = String::with_capacity(frame.len());
    let mut rest = frame;
    while let Some(i) = rest.find(OPEN) {
        push_stripped(&mut out, &rest[..i]);
        let start = i + OPEN.len_utf8();
        let rendered = matching_close(rest, start).and_then(|end| {
            let escaped = &rest[i..end + CLOSE.len_utf8()];
            // Not valid inside one JSON string (a stray opening character in one string and
            // a closing one in another): not a marker.
            let raw = serde_json::from_str::<String>(&format!("\"{escaped}\"")).ok()?;
            let text = render_text(&raw, lang);
            let json = serde_json::to_string(text.as_ref()).ok()?;
            Some((json, end))
        });
        match rendered {
            Some((json, end)) => {
                out.push_str(&json[1..json.len() - 1]);
                rest = &rest[end + CLOSE.len_utf8()..];
            }
            // A stray opening character: dropped, the scan goes on after it.
            None => rest = &rest[start..],
        }
    }
    push_stripped(&mut out, rest);
    Cow::Owned(out)
}

fn push_stripped(out: &mut String, s: &str) {
    if s.contains([OPEN, SEP, CLOSE]) {
        out.extend(s.chars().filter(|c| !matches!(*c, OPEN | SEP | CLOSE)));
    } else {
        out.push_str(s);
    }
}

/// A frame ready for every language: built once, rendered at most once per language
/// (lazily, the first time a connection with that language needs it).
pub struct Frames {
    base: axum::extract::ws::Utf8Bytes,
    marked: bool,
    per_lang: [OnceLock<axum::extract::ws::Utf8Bytes>; COUNT],
}

impl Frames {
    pub fn new(frame: &str) -> Frames {
        Frames { base: frame.into(), marked: frame.contains(OPEN), per_lang: std::array::from_fn(|_| OnceLock::new()) }
    }

    pub fn get(&self, lang: Lang) -> &axum::extract::ws::Utf8Bytes {
        if !self.marked {
            return &self.base;
        }
        self.per_lang[lang.0 as usize % COUNT].get_or_init(|| render_frame(self.base.as_str(), lang).as_ref().into())
    }
}

/// The text a reader sees for a stored message: system lines and other server-written
/// messages keep `{key, args}` in `extra.i18n`; their `text` column holds the Turkish
/// rendering (search, export, old data).
pub fn message_text(extra: Option<&Value>) -> Option<String> {
    // An end-to-end encrypted channel's message (4.2): apps before 4.2 do not know
    // `extra.e2ee_ch` and show this text instead; 4.2 apps decrypt and ignore it.
    if extra?.get("e2ee_ch").is_some() {
        return Some(crate::api::e2ee_ch::old_app_text());
    }
    let i = extra?.get("i18n")?;
    if let Some(t) = i.get("text").and_then(Value::as_str) {
        return Some(t.to_string());
    }
    let key = i.get("key")?.as_str()?;
    Some(mark(key, i.get("args").cloned()))
}

/// `extra.i18n` for a text with deferred parts: `{key, args}` when it is exactly one
/// deferred text, otherwise `{text}` (the marked text itself).
pub fn extra_of(text: &str) -> Value {
    match decode(text) {
        Some((key, args)) => {
            let mut v = serde_json::json!({ "key": key });
            if let Some(a) = args {
                v["args"] = a;
            }
            v
        }
        None => serde_json::json!({ "text": text }),
    }
}

// ------------------------------------------------------------------ HTTP

/// The language an HTTP request asks for: `X-Magnup-Locale` (the panel sends its choice),
/// else the `magnup_lang` cookie, else the first `Accept-Language` tag we have a catalogue for, else the default.
pub fn lang_of_headers(h: &axum::http::HeaderMap) -> Lang {
    if let Some(l) = h.get("x-magnup-locale").and_then(|v| v.to_str().ok()).and_then(Lang::find) {
        return l;
    }
    // The panel's language menu sets this cookie.
    let cookie = h.get(axum::http::header::COOKIE).and_then(|v| v.to_str().ok()).unwrap_or("");
    if let Some(l) = cookie.split(';').filter_map(|p| p.trim().strip_prefix("magnup_lang=")).find_map(Lang::find) {
        return l;
    }
    if let Some(al) = h.get(axum::http::header::ACCEPT_LANGUAGE).and_then(|v| v.to_str().ok()) {
        for part in al.split(',') {
            if let Some(l) = Lang::find(part.split(';').next().unwrap_or("")) {
                return l;
            }
        }
    }
    DEFAULT
}

/// Is a request body of this Content-Type read as text by the handlers? JSON as the JSON
/// extractor understands it (any letter case, `+json` types too) and plain text.
fn textual_type(t: &str) -> bool {
    let essence = t.split(';').next().unwrap_or("").trim().to_ascii_lowercase();
    essence == "application/json" || essence == "text/plain" || (essence.starts_with("application/") && essence.ends_with("+json"))
}

/// Renders deferred texts in JSON answers of the HTTP API (admin panel, setup, store…),
/// and removes marker characters from JSON and plain-text request bodies (other servers'
/// listings, bot catalogue entries, the panel's forms), as the WebSocket API does: nobody
/// sends a deferred text for the server to render.
pub async fn http_layer(req: axum::extract::Request, next: axum::middleware::Next) -> axum::response::Response {
    use axum::response::IntoResponse;
    let api = req.uri().path().starts_with("/api/");
    let lang = lang_of_headers(req.headers());
    let textual = req
        .headers()
        .get(axum::http::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(textual_type);
    // Files people upload are kept byte for byte (a .json or .txt attachment).
    let file = matches!(req.uri().path(), "/api/upload" | "/api/avatar") || req.uri().path().starts_with("/api/irc-avatar");
    let req = if api && textual && !file && req.method() != axum::http::Method::GET {
        let (parts, body) = req.into_parts();
        let Ok(bytes) = axum::body::to_bytes(body, 32 * 1024 * 1024).await else {
            return axum::http::StatusCode::PAYLOAD_TOO_LARGE.into_response();
        };
        let bytes = match std::str::from_utf8(&bytes) {
            Ok(t) if may_hold_marker(t) => match serde_json::from_str::<Value>(t) {
                Ok(mut v) => {
                    sanitize_value(&mut v);
                    axum::body::Bytes::from(v.to_string())
                }
                Err(_) => axum::body::Bytes::from(strip(t)),
            },
            _ => bytes,
        };
        let mut parts = parts;
        parts.headers.remove(axum::http::header::CONTENT_LENGTH);
        axum::extract::Request::from_parts(parts, axum::body::Body::from(bytes))
    } else {
        req
    };
    let resp = next.run(req).await;
    let json = resp.headers().get(axum::http::header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).is_some_and(|t| t.starts_with("application/json"));
    if !api || !json {
        return resp;
    }
    let (mut parts, body) = resp.into_parts();
    let Ok(bytes) = axum::body::to_bytes(body, 32 * 1024 * 1024).await else {
        return axum::http::StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    match std::str::from_utf8(&bytes) {
        Ok(text) if text.contains(OPEN) => {
            let out = render_frame(text, lang).into_owned();
            parts.headers.remove(axum::http::header::CONTENT_LENGTH);
            axum::response::Response::from_parts(parts, axum::body::Body::from(out))
        }
        _ => axum::response::Response::from_parts(parts, axum::body::Body::from(bytes)),
    }
}

/// For tests: a deferred text rendered in Turkish (the language tests were written in).
#[cfg(test)]
pub trait PipeTr {
    fn pipe_tr(&self) -> String;
}

#[cfg(test)]
impl<T: AsRef<str>> PipeTr for T {
    fn pipe_tr(&self) -> String {
        render_text(self.as_ref(), TR).into_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn fmt(msg: &str, code: &str, args: Value) -> String {
        let nodes = parse(msg).unwrap();
        let mut out = String::new();
        format_nodes(&nodes, code, args.as_object(), EN, None, 0, &mut out);
        out
    }

    #[test]
    fn plural_rules() {
        let cats = |code: &str| [0.0, 1.0, 2.0, 3.0, 5.0, 11.0, 21.0, 22.0, 25.0, 101.0, 111.0, 1.5].map(|n| plural_category(code, n));
        assert_eq!(cats("en"), ["other", "one", "other", "other", "other", "other", "other", "other", "other", "other", "other", "other"]);
        assert_eq!(cats("tr"), ["other", "one", "other", "other", "other", "other", "other", "other", "other", "other", "other", "other"]);
        assert_eq!(cats("ru"), ["many", "one", "few", "few", "many", "many", "one", "few", "many", "one", "many", "other"]);
        assert_eq!(cats("uk"), cats("ru"));
        assert_eq!(cats("ar"), ["zero", "one", "two", "few", "few", "many", "many", "many", "many", "other", "many", "other"]);
        assert_eq!(plural_category("fa", 0.0), "one");
        assert_eq!(plural_category("de", 1.0), "one");
        assert_eq!(plural_category("az", 2.0), "other");
    }

    #[test]
    fn plural_messages() {
        let m = "{n, plural, =0{no messages} one{# message} other{# messages}}";
        assert_eq!(fmt(m, "en", json!({"n": 0})), "no messages");
        assert_eq!(fmt(m, "en", json!({"n": 1})), "1 message");
        assert_eq!(fmt(m, "en", json!({"n": 7})), "7 messages");
        let tr = "{n, plural, one{# mesaj} other{# mesaj}}";
        assert_eq!(fmt(tr, "tr", json!({"n": 3})), "3 mesaj");
        let ru = "{n, plural, one{# сообщение} few{# сообщения} many{# сообщений} other{# сообщения}}";
        assert_eq!(fmt(ru, "ru", json!({"n": 1})), "1 сообщение");
        assert_eq!(fmt(ru, "ru", json!({"n": 3})), "3 сообщения");
        assert_eq!(fmt(ru, "ru", json!({"n": 11})), "11 сообщений");
        assert_eq!(fmt(ru, "ru", json!({"n": 21})), "21 сообщение");
        let ar = "{n, plural, zero{لا رسائل} one{رسالة} two{رسالتان} few{# رسائل} many{# رسالة} other{# رسالة}}";
        assert_eq!(fmt(ar, "ar", json!({"n": 0})), "لا رسائل");
        assert_eq!(fmt(ar, "ar", json!({"n": 2})), "رسالتان");
        assert_eq!(fmt(ar, "ar", json!({"n": 4})), "4 رسائل");
        assert_eq!(fmt(ar, "ar", json!({"n": 15})), "15 رسالة");
    }

    #[test]
    fn syntax() {
        assert_eq!(fmt("#{ch}'de {who}", "tr", json!({"ch": "genel", "who": "Ece"})), "#genel'de Ece");
        assert_eq!(fmt("It''s '{literal}' {x}", "en", json!({"x": 1})), "It's {literal} 1");
        assert_eq!(fmt("{g, select, chess{Chess} other{{g}}}", "en", json!({"g": "chess"})), "Chess");
        assert_eq!(fmt("{g, select, chess{Chess} other{{g}}}", "en", json!({"g": "go"})), "go");
        assert_eq!(fmt("{n, number} left", "en", json!({"n": 3})), "3 left");
        assert_eq!(fmt("{n, number}", "tr", json!({"n": 1240})), "1.240");
        assert_eq!(fmt("{n, number}", "tr", json!({"n": 1_000_000})), "1.000.000");
        assert_eq!(fmt("{n, plural, other{# items}}", "en", json!({"n": 12345})), "12,345 items");
        assert_eq!(fmt("{n}", "tr", json!({"n": 2026})), "2026", "a plain argument is not grouped");
        assert!(parse("{n, plural, one{x}}").is_err(), "other is required");
        assert!(parse("{n").is_err());
        assert!(parse("a } b").is_err());
        assert_eq!(arg_names("{a} {n, plural, one{# {b}} other{{c}}}").unwrap(), ["a", "b", "c", "n"]);
    }

    #[test]
    fn tags() {
        assert_eq!(Lang::from_tag("tr"), TR);
        assert_eq!(Lang::from_tag("en-GB"), EN);
        assert_eq!(Lang::from_tag("TR_tr"), TR);
        assert_eq!(Lang::from_tag("de"), EN, "no German catalogue yet: English");
        assert_eq!(Lang::find("de"), None);
        assert_eq!(normalize_tag("en_GB").as_deref(), Some("en-GB"));
        assert_eq!(normalize_tag("Az-Latn").as_deref(), Some("az-Latn"));
        assert_eq!(normalize_tag("x"), None);
        assert_eq!(normalize_tag("de-<b>"), None);
    }

    #[test]
    fn fallback_chain() {
        // A key both catalogues have.
        assert_ne!(t(EN, "error.slow_down", None), t(TR, "error.slow_down", None));
        // Unknown key: the key itself.
        assert_eq!(t(TR, "no.such.key", None), "no.such.key");
    }

    #[test]
    fn deferred_texts() {
        let m = mark("error.slow_down", None);
        assert!(is_marked(&m));
        assert_eq!(render_text(&m, EN), t(EN, "error.slow_down", None));
        assert_eq!(render_text(&format!("a {m} b"), TR), format!("a {} b", t(TR, "error.slow_down", None)));
        assert_eq!(decode(&m).unwrap().0, "error.slow_down");
        assert!(decode(&format!("{m}{m}")).is_none(), "two texts are not one");
        // Nested: an argument that is itself a deferred text.
        let inner = mark("error.slow_down", None);
        let outer = crate::tx!("test.wrap", x = inner);
        assert_eq!(render_text(&outer, EN), "test.wrap", "unknown key renders as the key");
        // Inside a JSON frame.
        let frame = json!({"ev": "x", "d": {"text": crate::tx!("error.slow_down"), "n": "plain \"q\""}}).to_string();
        let en = render_frame(&frame, EN);
        let v: Value = serde_json::from_str(&en).unwrap();
        assert_eq!(v["d"]["text"], t(EN, "error.slow_down", None));
        assert_eq!(v["d"]["n"], "plain \"q\"");
        // A cut marker disappears instead of showing garbage.
        let cut: String = m.chars().take(4).collect();
        assert!(!render_text(&cut, EN).contains(OPEN));
        assert_eq!(sanitize("a\u{FDD0}b"), "ab");
    }

    /// Text from outside with stray marker characters (a feed title, a radio song, a
    /// listing) never breaks a frame: before 4.0's review a lone U+FDD0 cut the rest of the
    /// frame away, so the JSON was invalid for everyone who received it.
    #[test]
    fn stray_markers_keep_frames_valid() {
        let m = crate::tx!("error.slow_down");
        let cases = [
            json!({"a": "x\u{FDD0}y", "b": 1, "c": "after"}),
            json!({"a": "x\u{FDD0}y", "b": m, "c": "after"}),
            json!({"a": "x\u{FDD0}y", "b": "z\u{FDD2}w", "c": "after"}),
            json!({"a": m, "b": "p\u{FDD0}q\"r\\", "c": ["after", "\u{FDD1}"]}),
        ];
        for v in cases {
            let frame = v.to_string();
            for l in Lang::all() {
                let out = render_frame(&frame, l);
                let back: Value = serde_json::from_str(&out).unwrap_or_else(|e| panic!("{out}: {e}"));
                assert!(!out.contains(OPEN) && !out.contains(CLOSE), "{out}");
                assert_eq!(back["c"].as_str().or(back["c"][0].as_str()), Some("after"));
            }
        }
        // The real deferred texts around stray characters are still rendered.
        for v in [json!({"a": "x\u{FDD0}y", "b": m}), json!({"a": "x\u{FDD0}", "b": m, "c": "\u{FDD2}"})] {
            let frame = v.to_string();
            let out = render_frame(&frame, EN);
            let back: Value = serde_json::from_str(&out).unwrap();
            assert_eq!(back["b"], t(EN, "error.slow_down", None), "{out}");
        }
        let back: Value = serde_json::from_str(&render_frame(&json!({"a": "x\u{FDD0}y", "b": m}).to_string(), EN)).unwrap();
        assert_eq!(back["a"], "xy");
        // In a plain string the text after a stray character stays.
        assert_eq!(render_text("feed \u{FDD0}title", EN), "feed title");
    }

    /// Bodies are cleaned for every Content-Type the JSON extractor accepts.
    #[test]
    fn textual_types() {
        for t in ["application/json", "Application/JSON", "application/json; charset=utf-8", "application/merge-patch+json", "text/plain;charset=UTF-8"] {
            assert!(textual_type(t), "{t}");
        }
        for t in ["image/png", "application/octet-stream", "text/html"] {
            assert!(!textual_type(t), "{t}");
        }
    }

    /// `tools/i18n-check.py` (missing/extra/unused keys, placeholders, ICU syntax) passes.
    /// Skipped where there is no python3.
    #[test]
    fn checker_passes() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let out = match std::process::Command::new("python3").arg(root.join("tools/i18n-check.py")).output() {
            Ok(o) => o,
            Err(_) => {
                eprintln!("python3 not found: tools/i18n-check.py skipped");
                return;
            }
        };
        assert!(out.status.success(), "tools/i18n-check.py failed:\n{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    }

    /// Every message renders in both languages without leftover braces or markers.
    #[test]
    fn every_message_renders() {
        for c in catalogues() {
            for k in c.msgs.keys() {
                for l in Lang::all() {
                    let s = t(l, k, Some(&json!({"n": 2, "count": 2})));
                    assert!(!s.contains(OPEN) && !s.contains(CLOSE), "{} {k}", c.code);
                }
            }
        }
    }

    #[test]
    fn catalogues_parse() {
        assert!(catalogues().len() == COUNT);
        for c in catalogues() {
            assert!(!c.msgs.is_empty(), "{}", c.code);
        }
    }
}
