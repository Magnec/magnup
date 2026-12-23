//! Ignore list matching: nick patterns with `*` and `?`, case-insensitive.

/// True if `nick` matches any pattern. A pattern like `nick!*@*` matches on its nick part.
pub fn is_ignored(patterns: &[String], nick: &str) -> bool {
    let nick = nick.to_lowercase();
    patterns.iter().any(|p| {
        let p = p.split('!').next().unwrap_or(p).to_lowercase();
        glob(&p, &nick)
    })
}

fn glob(pattern: &str, text: &str) -> bool {
    let p: Vec<char> = pattern.chars().collect();
    let t: Vec<char> = text.chars().collect();
    let (mut pi, mut ti) = (0, 0);
    let (mut star, mut mark) = (None::<usize>, 0);
    while ti < t.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == t[ti]) {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star = Some(pi);
            mark = ti;
            pi += 1;
        } else if let Some(s) = star {
            pi = s + 1;
            mark += 1;
            ti = mark;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pats(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn exact_and_case_insensitive() {
        assert!(is_ignored(&pats(&["Spammer"]), "spammer"));
        assert!(!is_ignored(&pats(&["Spammer"]), "spammer2"));
    }

    #[test]
    fn wildcards() {
        assert!(is_ignored(&pats(&["spam*"]), "SpamBot42"));
        assert!(is_ignored(&pats(&["*bot"]), "trivia_bot"));
        assert!(is_ignored(&pats(&["b?t"]), "bot"));
        assert!(!is_ignored(&pats(&["b?t"]), "boot"));
        assert!(is_ignored(&pats(&["*"]), "herkes"));
    }

    #[test]
    fn hostmask_pattern_uses_nick_part() {
        assert!(is_ignored(&pats(&["troll!*@*"]), "Troll"));
    }

    #[test]
    fn turkish_letters() {
        assert!(is_ignored(&pats(&["çağrı*"]), "Çağrı_"));
    }
}
