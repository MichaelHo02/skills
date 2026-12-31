// Source: src/skills/sanitize.ts
use unicode_normalization::UnicodeNormalization;
use unicode_segmentation::UnicodeSegmentation;

/// Strip terminal escapes/control chars in one O(n) pass (CWE-150).
pub fn strip_terminal_escapes(s: &str) -> String {
    let bytes = s.as_bytes();
    let len = bytes.len();
    let mut out = String::new();
    let mut chunk_start = 0usize;
    let mut i = 0usize;
    let mut next_bel: Option<Option<usize>> = None;
    let mut next_st: Option<Option<usize>> = None;

    let find_from = |haystack: &[u8], needle: &[u8], start: usize| -> Option<usize> {
        if needle.len() == 1 {
            haystack[start..]
                .iter()
                .position(|&b| b == needle[0])
                .map(|p| p + start)
        } else {
            haystack[start..]
                .windows(needle.len())
                .position(|w| w == needle)
                .map(|p| p + start)
        }
    };

    while i < len {
        let code = bytes[i];
        if code == 0x1b {
            if i > chunk_start {
                out.push_str(&s[chunk_start..i]);
            }
            if i + 1 >= len {
                i += 1;
                chunk_start = i;
                continue;
            }
            let next = bytes[i + 1];
            if next == b']' {
                let start = i + 2;
                let bel = match next_bel {
                    Some(Some(idx)) if idx >= start => Some(idx),
                    Some(None) => None,
                    _ => {
                        let f = find_from(bytes, b"\x07", start);
                        next_bel = Some(f);
                        f
                    }
                };
                let st = match next_st {
                    Some(Some(idx)) if idx >= start => Some(idx),
                    Some(None) => None,
                    _ => {
                        let f = find_from(bytes, b"\x1b\\", start);
                        next_st = Some(f);
                        f
                    }
                };
                i = match (bel, st) {
                    (Some(b), Some(st_i)) if b < st_i => b + 1,
                    (Some(b), None) => b + 1,
                    (_, Some(st_i)) => st_i + 2,
                    (None, None) => start,
                };
                chunk_start = i;
                continue;
            }
            if next == b'P' || next == b'^' || next == b'_' {
                let start = i + 2;
                let st = match next_st {
                    Some(Some(idx)) if idx >= start => Some(idx),
                    Some(None) => None,
                    _ => {
                        let f = find_from(bytes, b"\x1b\\", start);
                        next_st = Some(f);
                        f
                    }
                };
                i = st.map_or(start, |idx| idx + 2);
                chunk_start = i;
                continue;
            }
            if next == b'[' {
                let mut j = i + 2;
                while j < len && (0x30..=0x3f).contains(&bytes[j]) {
                    j += 1;
                }
                while j < len && (0x20..=0x2f).contains(&bytes[j]) {
                    j += 1;
                }
                if j < len && (0x40..=0x7e).contains(&bytes[j]) {
                    i = j + 1;
                } else {
                    i += 2;
                }
                chunk_start = i;
                continue;
            }
            if (0x20..=0x7e).contains(&next) {
                i += 2;
                chunk_start = i;
                continue;
            }
            i += 1;
            chunk_start = i;
            continue;
        }

        // C0 controls (except tab 0x09, LF 0x0a) and DEL (0x7f)
        if (code <= 0x1f && code != 0x09 && code != 0x0a) || code == 0x7f {
            if i > chunk_start {
                out.push_str(&s[chunk_start..i]);
            }
            i += 1;
            chunk_start = i;
            continue;
        }

        // C1 controls U+0080..=U+009F (encoded in UTF-8 as 0xC2 0x80..=0x9F)
        if code == 0xc2 && i + 1 < len && (0x80..=0x9f).contains(&bytes[i + 1]) {
            if i > chunk_start {
                out.push_str(&s[chunk_start..i]);
            }
            i += 2;
            chunk_start = i;
            continue;
        }

        // Advance safely across UTF-8 codepoint boundary
        let step = if code < 0x80 {
            1
        } else if code < 0xe0 {
            2
        } else if code < 0xf0 {
            3
        } else {
            4
        };
        i = (i + step).min(len);
    }

    if chunk_start == 0 {
        s.to_string()
    } else {
        if chunk_start < len {
            out.push_str(&s[chunk_start..]);
        }
        out
    }
}

pub fn sanitize_metadata(s: &str) -> String {
    let stripped = strip_terminal_escapes(s);
    let mut out = String::with_capacity(stripped.len());
    let mut in_break = false;
    for ch in stripped.chars() {
        if ch == '\r' || ch == '\n' {
            if !in_break {
                out.push(' ');
                in_break = true;
            }
        } else {
            in_break = false;
            out.push(ch);
        }
    }
    out.trim().to_string()
}

fn trim_dots_and_hyphens(value: &str) -> &str {
    let bytes = value.as_bytes();
    let mut start = 0;
    let mut end = bytes.len();
    while start < end && (bytes[start] == b'.' || bytes[start] == b'-') {
        start += 1;
    }
    while end > start && (bytes[end - 1] == b'.' || bytes[end - 1] == b'-') {
        end -= 1;
    }
    &value[start..end]
}

fn sanitize_non_ascii_name(normalized: &str) -> String {
    let mut cleaned = String::with_capacity(normalized.len());
    let mut prev_sep = false;
    for ch in normalized.chars() {
        let keep = ch.is_alphanumeric() || is_combining_mark(ch);
        if keep {
            cleaned.push(ch);
            prev_sep = false;
        } else if !prev_sep {
            cleaned.push('-');
            prev_sep = true;
        }
    }
    // Drop leading hyphens and orphan combining marks after start or '-'
    let mut filtered = String::with_capacity(cleaned.len());
    let mut at_boundary = true;
    for ch in cleaned.chars() {
        if at_boundary && (ch == '-' || is_combining_mark(ch)) {
            continue;
        }
        at_boundary = ch == '-';
        filtered.push(ch);
    }

    let mut result = String::new();
    let mut byte_len = 0usize;
    for grapheme in filtered.graphemes(true) {
        byte_len += grapheme.len();
        if byte_len > 255 {
            break;
        }
        result.push_str(grapheme);
    }
    result.trim_end_matches('-').to_string()
}

fn is_combining_mark(ch: char) -> bool {
    let cp = ch as u32;
    (0x0300..=0x036F).contains(&cp)
        || (0x1AB0..=0x1AFF).contains(&cp)
        || (0x1DC0..=0x1DFF).contains(&cp)
        || (0x20D0..=0x20FF).contains(&cp)
        || (0xFE20..=0xFE2F).contains(&cp)
}

/// Sanitize a skill name into a traversal-safe kebab-case folder name.
pub fn sanitize_name(name: &str) -> String {
    let normalized: String = name.to_lowercase().nfc().collect();
    let mut replaced = String::with_capacity(normalized.len());
    let mut prev_dash = false;
    for ch in normalized.chars() {
        if ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '.' || ch == '_' {
            replaced.push(ch);
            prev_dash = false;
        } else if !prev_dash {
            replaced.push('-');
            prev_dash = true;
        }
    }
    let sanitized = trim_dots_and_hyphens(&replaced);

    if sanitized
        .chars()
        .any(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
    {
        return truncate_chars(sanitized, 255).to_string();
    }
    let non_ascii = sanitize_non_ascii_name(&normalized);
    if !non_ascii.is_empty() {
        return non_ascii;
    }
    let fallback = truncate_chars(sanitized, 255);
    if !fallback.is_empty() {
        fallback.to_string()
    } else {
        "unnamed-skill".to_string()
    }
}

fn truncate_chars(s: &str, max_chars: usize) -> &str {
    match s.char_indices().nth(max_chars) {
        Some((idx, _)) => &s[..idx],
        None => s,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_name_basic_and_traversal() {
        assert_eq!(sanitize_name("My Skill!"), "my-skill");
        assert_eq!(sanitize_name("../escape"), "escape");
        assert_eq!(sanitize_name("..."), "unnamed-skill");
        assert_eq!(sanitize_name("foo_bar.baz"), "foo_bar.baz");
        assert_eq!(sanitize_name("代码审查"), "代码审查");
    }

    #[test]
    fn strips_ansi_and_control_chars() {
        assert_eq!(strip_terminal_escapes("\x1b[31mred\x1b[0m"), "red");
        assert_eq!(strip_terminal_escapes("a\x1b]0;title\x07b"), "ab");
        assert_eq!(
            sanitize_metadata("hello\r\n\tworld\x1b[1m!"),
            "hello \tworld!"
        );
    }
}
