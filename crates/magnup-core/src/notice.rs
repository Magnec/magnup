//! Feedback the core gives without the network (a bad command, a connect error, the ignore
//! list). Each has a stable `key` and `args` so the app words it in its own language
//! (docs/COK-DIL.md §9); `text` is an English fallback for other front ends (the CLI).

use serde_json::{json, Value};

/// Keys whose notice is an error (shown in red by the app).
const ERRORS: &[&str] = &["usage", "unknown_command", "no_window", "need_channel", "not_connected", "save_failed", "bad_line", "connect_failed"];

pub fn is_error(key: &str) -> bool {
    ERRORS.contains(&key)
}

fn arg<'a>(args: &'a Value, k: &str) -> &'a str {
    args.get(k).and_then(Value::as_str).unwrap_or("")
}

/// The English text of a notice.
pub fn text(key: &str, args: &Value) -> String {
    match key {
        "usage" => format!("Usage: {}", arg(args, "usage")),
        "unknown_command" => format!("Unknown command: /{}. Use /raw for a raw IRC command.", arg(args, "command")),
        "no_window" => "You cannot write in the server window. Join a channel: /join #channel".into(),
        "need_channel" => "This command is used in a channel window.".into(),
        "not_connected" => "Not connected. Connect to the server first.".into(),
        "ignore_empty" => "The ignore list is empty.".into(),
        "ignore_list" => format!("Ignored: {}", arg(args, "list")),
        "ignored" => format!("Ignoring {}.", arg(args, "mask")),
        "already_ignored" => format!("{} is already ignored.", arg(args, "mask")),
        "unignored" => format!("{} is no longer ignored.", arg(args, "mask")),
        "not_ignored" => format!("{} is not on the ignore list.", arg(args, "mask")),
        "save_failed" => format!("Could not save: {}", arg(args, "error")),
        "bad_line" => format!("Invalid IRC line: {}", arg(args, "error")),
        "connect_failed" => format!("Could not connect: {}", arg(args, "error")),
        other => other.to_string(),
    }
}

/// `{name: value}` arguments.
pub fn args(pairs: &[(&str, &str)]) -> Value {
    let mut m = serde_json::Map::new();
    for (k, v) in pairs {
        m.insert((*k).to_string(), json!(v));
    }
    Value::Object(m)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texts() {
        assert_eq!(text("usage", &args(&[("usage", "/whois nick")])), "Usage: /whois nick");
        assert!(is_error("connect_failed") && !is_error("ignored"));
    }
}
