//! The "Media and files" tab of a channel or a private conversation (4.2, karar 0061
//! §D.3, docs/OZELLIKLER-4-2.md). A child module of `api`.
//!
//! Who may read the conversation's history may list it (the same rule as `msg.history`).
//! End-to-end encrypted messages are left out: their files are opaque to the server and
//! their text is not on it; the apps list those from what they decrypted themselves.

use super::*;
use rusqlite::params;

/// Messages per page.
const PAGE: usize = 30;

pub(super) fn list(app: &App, conn: &Conn, p: &Value) -> R {
    let me = conn.me()?.clone();
    let target = s(p, "target")?;
    let kind = os(p, "kind").unwrap_or("media");
    if !matches!(kind, "media" | "files" | "links") {
        return Err(bad(tx!("error.media_kind")));
    }
    let before = p.get("before").and_then(Value::as_i64).unwrap_or(i64::MAX);
    let limit = p.get("limit").and_then(Value::as_u64).map(|n| n.clamp(1, 100) as usize).unwrap_or(PAGE);
    let c = app.db.lock().unwrap();
    let Some(conv) = resolve(&c, &me, target, false)? else { return Ok(json!({"items": [], "more": false})) };
    let (col, id) = match conv {
        Conv::Channel(id) => ("channel_id", id),
        Conv::Dm(id) => ("dm_id", id),
    };
    let plain = "(m.extra IS NULL OR (json_extract(m.extra, '$.e2ee') IS NULL AND json_extract(m.extra, '$.e2ee_ch') IS NULL))";
    let mut items = Vec::new();
    let mut seen = 0usize;
    let mut last: Option<i64> = None;
    let mut more = false;
    if kind == "links" {
        let mut st = c.prepare_cached(&format!(
            "SELECT m.id, u.username, m.ts, m.text FROM messages m JOIN users u ON u.id = m.from_id
             WHERE m.{col} = ?1 AND m.deleted = 0 AND m.id < ?2 AND m.text LIKE '%http%' AND {plain}
             ORDER BY m.id DESC LIMIT ?3"
        ))?;
        // A message may hold no real link ("http" in a word): read a few more than asked.
        let rows: Vec<(i64, String, i64, String)> =
            st.query_map(params![id, before, (limit * 4) as i64], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?.collect::<rusqlite::Result<_>>()?;
        let scanned = rows.len();
        for (mid, from, ts, text) in rows {
            if seen == limit {
                more = true;
                break;
            }
            last = Some(mid);
            let urls = links(&text);
            if urls.is_empty() {
                continue;
            }
            seen += 1;
            for url in urls {
                items.push(json!({"message_id": mid, "from": from, "ts": ts, "url": url}));
            }
        }
        if !more && scanned == limit * 4 {
            more = true;
        }
    } else {
        let mime = if kind == "media" {
            "(a.mime LIKE 'image/%' OR a.mime LIKE 'video/%')"
        } else {
            // Voice messages are not files people look for here.
            "(a.mime NOT LIKE 'image/%' AND a.mime NOT LIKE 'video/%' AND (m.extra IS NULL OR json_extract(m.extra, '$.voice') IS NULL))"
        };
        let mut st = c.prepare_cached(&format!(
            "SELECT m.id, u.username, m.ts, a.id, a.name, a.size, a.mime, a.width, a.height
             FROM messages m JOIN users u ON u.id = m.from_id JOIN attachments a ON a.message_id = m.id
             WHERE m.{col} = ?1 AND m.deleted = 0 AND m.id < ?2 AND {mime} AND {plain}
             ORDER BY m.id DESC, a.created LIMIT ?3"
        ))?;
        let pu = app.public_url();
        let rows = st.query_map(params![id, before, (limit * 10 + 1) as i64], |r| {
            let aid: String = r.get(3)?;
            let name: String = r.get(4)?;
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, i64>(2)?,
                proto::Attachment {
                    url: db::media_url(&pu, &aid, &name),
                    id: aid,
                    name,
                    size: r.get::<_, i64>(5)? as u64,
                    mime: r.get(6)?,
                    width: r.get(7)?,
                    height: r.get(8)?,
                },
            ))
        })?;
        for row in rows {
            let (mid, from, ts, att) = row?;
            if last != Some(mid) {
                if seen == limit {
                    more = true;
                    break;
                }
                seen += 1;
                last = Some(mid);
            }
            items.push(json!({"message_id": mid, "from": from, "ts": ts, "attachment": att}));
        }
    }
    let mut out = json!({"items": items, "more": more});
    if more {
        out["before"] = json!(last);
    }
    Ok(out)
}

/// The web addresses in a message's text, in order, without repeats.
pub(crate) fn links(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut rest = text;
    while let Some(i) = rest.find("http") {
        let tail = &rest[i..];
        let scheme = if tail.starts_with("https://") {
            8
        } else if tail.starts_with("http://") {
            7
        } else {
            rest = &rest[i + 4..];
            continue;
        };
        let end = tail.find(|ch: char| ch.is_whitespace() || matches!(ch, '<' | '>' | '"' | '\u{2}' | '\u{3}' | '\u{f}' | '\u{11}' | '\u{1d}' | '\u{1e}' | '\u{1f}')).unwrap_or(tail.len());
        let mut url = &tail[..end];
        // Punctuation that ends a sentence is not part of the address; a closing bracket only
        // when the address has fewer opening ones.
        loop {
            let trimmed = url.trim_end_matches(['.', ',', ';', ':', '!', '?', '\'', '*', '_']);
            let unbalanced = |open: char, close: char| trimmed.ends_with(close) && trimmed.matches(close).count() > trimmed.matches(open).count();
            let trimmed = if unbalanced('(', ')') || unbalanced('[', ']') { &trimmed[..trimmed.len() - 1] } else { trimmed };
            if trimmed.len() == url.len() {
                break;
            }
            url = trimmed;
        }
        if url.len() > scheme && !out.iter().any(|u| u == url) {
            out.push(url.to_string());
        }
        rest = &tail[end.max(1)..];
    }
    out
}

#[cfg(test)]
mod tests {
    use super::links;

    #[test]
    fn finds_links() {
        assert_eq!(links("bak: https://magnup.com/blog, ve (http://a.b/c_(d)) bitti."), ["https://magnup.com/blog", "http://a.b/c_(d)"]);
        assert_eq!(links("httpd yok, https:// boş"), Vec::<String>::new());
        assert_eq!(links("https://x.y https://x.y"), ["https://x.y"]);
        assert_eq!(links("[link](https://x.y/z)"), ["https://x.y/z"]);
    }
}
