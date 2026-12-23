//! mIRC formatting codes.
//!
//! Turns a line such as `"\x02kalın\x02 \x0304,01kırmızı"` into styled spans the UI can
//! render, and can strip all codes for plain text (notifications, search).

use serde::Serialize;

const BOLD: char = '\x02';
const COLOR: char = '\x03';
const HEX_COLOR: char = '\x04';
const RESET: char = '\x0F';
const MONOSPACE: char = '\x11';
const REVERSE: char = '\x16';
const ITALIC: char = '\x1D';
const STRIKE: char = '\x1E';
const UNDERLINE: char = '\x1F';

/// A color: one of the 99 mIRC palette indices, or a hex RGB value from `\x04`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Color {
    Palette(u8),
    Rgb(u8, u8, u8),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
pub struct Style {
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strikethrough: bool,
    pub monospace: bool,
    pub fg: Option<Color>,
    pub bg: Option<Color>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Span {
    pub text: String,
    pub style: Style,
}

/// Parses formatting codes into spans. Adjacent text with the same style is merged.
pub fn parse(input: &str) -> Vec<Span> {
    let mut spans: Vec<Span> = Vec::new();
    let mut style = Style::default();
    let mut text = String::new();
    let chars: Vec<char> = input.chars().collect();
    let mut i = 0;

    let flush = |spans: &mut Vec<Span>, text: &mut String, style: Style| {
        if text.is_empty() {
            return;
        }
        if let Some(last) = spans.last_mut() {
            if last.style == style {
                last.text.push_str(text);
                text.clear();
                return;
            }
        }
        spans.push(Span {
            text: std::mem::take(text),
            style,
        });
    };

    while i < chars.len() {
        let c = chars[i];
        match c {
            BOLD | ITALIC | UNDERLINE | STRIKE | MONOSPACE | RESET | REVERSE | COLOR | HEX_COLOR => {
                flush(&mut spans, &mut text, style);
                i += 1;
                match c {
                    BOLD => style.bold = !style.bold,
                    ITALIC => style.italic = !style.italic,
                    UNDERLINE => style.underline = !style.underline,
                    STRIKE => style.strikethrough = !style.strikethrough,
                    MONOSPACE => style.monospace = !style.monospace,
                    RESET => style = Style::default(),
                    REVERSE => std::mem::swap(&mut style.fg, &mut style.bg),
                    COLOR => {
                        let (fg, used) = read_digits(&chars, i);
                        i += used;
                        match fg {
                            None => {
                                style.fg = None;
                                style.bg = None;
                            }
                            Some(fg) => {
                                style.fg = palette(fg);
                                if chars.get(i) == Some(&',') {
                                    let (bg, used) = read_digits(&chars, i + 1);
                                    if let Some(bg) = bg {
                                        style.bg = palette(bg);
                                        i += 1 + used;
                                    }
                                }
                            }
                        }
                    }
                    HEX_COLOR => {
                        let (fg, used) = read_hex(&chars, i);
                        i += used;
                        match fg {
                            None => {
                                style.fg = None;
                                style.bg = None;
                            }
                            Some(fg) => {
                                style.fg = Some(fg);
                                if chars.get(i) == Some(&',') {
                                    let (bg, used) = read_hex(&chars, i + 1);
                                    if let Some(bg) = bg {
                                        style.bg = Some(bg);
                                        i += 1 + used;
                                    }
                                }
                            }
                        }
                    }
                    _ => unreachable!(),
                }
            }
            _ => {
                text.push(c);
                i += 1;
            }
        }
    }
    flush(&mut spans, &mut text, style);
    spans
}

/// Removes all formatting codes.
pub fn strip(input: &str) -> String {
    parse(input).into_iter().map(|s| s.text).collect()
}

fn palette(n: u8) -> Option<Color> {
    // 99 means "default color" in the extended mIRC palette.
    if n == 99 {
        None
    } else {
        Some(Color::Palette(n))
    }
}

/// Reads up to two decimal digits starting at `i`.
fn read_digits(chars: &[char], i: usize) -> (Option<u8>, usize) {
    let mut n: u32 = 0;
    let mut used = 0;
    while used < 2 {
        match chars.get(i + used).and_then(|c| c.to_digit(10)) {
            Some(d) => {
                n = n * 10 + d;
                used += 1;
            }
            None => break,
        }
    }
    if used == 0 {
        (None, 0)
    } else {
        (Some(n as u8), used)
    }
}

/// Reads exactly six hex digits starting at `i`.
fn read_hex(chars: &[char], i: usize) -> (Option<Color>, usize) {
    if i + 6 > chars.len() || !chars[i..i + 6].iter().all(|c| c.is_ascii_hexdigit()) {
        return (None, 0);
    }
    let s: String = chars[i..i + 6].iter().collect();
    let v = u32::from_str_radix(&s, 16).unwrap_or(0);
    (Some(Color::Rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)), 6)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_text_is_one_span() {
        let s = parse("merhaba dünya");
        assert_eq!(s.len(), 1);
        assert_eq!(s[0].text, "merhaba dünya");
        assert_eq!(s[0].style, Style::default());
    }

    #[test]
    fn bold_toggles() {
        let s = parse("a\x02b\x02c");
        assert_eq!(s.len(), 3);
        assert!(s[1].style.bold);
        assert!(!s[2].style.bold);
    }

    #[test]
    fn colors_with_background() {
        let s = parse("\x0304,01kırmızı\x03 normal");
        assert_eq!(s[0].text, "kırmızı");
        assert_eq!(s[0].style.fg, Some(Color::Palette(4)));
        assert_eq!(s[0].style.bg, Some(Color::Palette(1)));
        assert_eq!(s[1].style.fg, None);
    }

    #[test]
    fn color_followed_by_digit_text() {
        // "\x034" then text "5 elma": only up to two digits are consumed.
        let s = parse("\x03045 elma");
        assert_eq!(s[0].style.fg, Some(Color::Palette(4)));
        assert_eq!(s[0].text, "5 elma");
    }

    #[test]
    fn comma_without_bg_stays_text() {
        let s = parse("\x034,yazı");
        assert_eq!(s[0].text, ",yazı");
    }

    #[test]
    fn hex_color() {
        let s = parse("\x04FF8800turuncu");
        assert_eq!(s[0].style.fg, Some(Color::Rgb(0xFF, 0x88, 0x00)));
    }

    #[test]
    fn reset_clears_everything() {
        let s = parse("\x02\x1Dab\x0Fc");
        assert!(s[0].style.bold && s[0].style.italic);
        assert_eq!(s[1].style, Style::default());
    }

    #[test]
    fn strip_removes_codes() {
        assert_eq!(strip("\x02Selam\x02 \x0312herkese\x03!"), "Selam herkese!");
    }
}

#[cfg(test)]
mod mono_tests {
    use super::*;

    #[test]
    fn monospace_and_spoiler() {
        let s = parse("Komut: \x11/join #magnup\x11 ve \x0301,01gizli\x03 son");
        let mono: Vec<_> = s.iter().filter(|x| x.style.monospace).map(|x| x.text.as_str()).collect();
        assert_eq!(mono, vec!["/join #magnup"]);
        let hidden: Vec<_> = s.iter().filter(|x| x.style.fg.is_some() && x.style.fg == x.style.bg).collect();
        assert_eq!(hidden.len(), 1);
    }
}
