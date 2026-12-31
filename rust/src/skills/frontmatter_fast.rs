// Source: src/skills/frontmatter-fast.ts
use regex::Regex;
use serde_json::{Map, Value};
use std::sync::OnceLock;

const MAX_FAST_LINE_LENGTH: usize = 8192;

fn simple_key_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^[A-Za-z_][A-Za-z0-9_.-]*$").unwrap_or_else(|_| unreachable!()))
}

fn yaml_keyword_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?i)^(?:true|false|null|~|yes|no|on|off)$").unwrap_or_else(|_| unreachable!())
    })
}

fn yaml_number_like_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?i)^[+-]?(?:\d|\.\d|0x|0o|\.inf|\.nan)").unwrap_or_else(|_| unreachable!())
    })
}

fn is_unsafe_key(key: &str) -> bool {
    matches!(key, "__proto__" | "constructor" | "prototype")
}

fn is_ascii_spaces_only(value: &str) -> bool {
    value.bytes().all(|b| b == b' ')
}

fn has_unsupported_line_terminator(line: &str) -> bool {
    line.chars()
        .any(|c| matches!(c, '\r' | '\u{0085}' | '\u{2028}' | '\u{2029}'))
}

fn starts_with_yaml_indicator(val: &str) -> bool {
    matches!(
        val.as_bytes().first(),
        Some(
            b'-' | b'?'
                | b':'
                | b','
                | b'['
                | b']'
                | b'{'
                | b'}'
                | b'#'
                | b'&'
                | b'*'
                | b'!'
                | b'|'
                | b'>'
                | b'\''
                | b'"'
                | b'%'
                | b'@'
                | b'`'
        )
    )
}

/// Offset of opening `---` after optional BOM, blank lines, and HTML comments (linear scan).
pub fn frontmatter_offset(raw: &str) -> usize {
    let bytes = raw.as_bytes();
    let mut i = if raw.starts_with('\u{FEFF}') { 3 } else { 0 };
    while i < bytes.len() {
        let b = bytes[i];
        if b == b' ' || b == b'\t' || b == b'\r' || b == b'\n' {
            i += 1;
            continue;
        }
        if raw[i..].starts_with("<!--") {
            match raw[i + 4..].find("-->") {
                Some(rel) => {
                    i += 4 + rel + 3;
                    continue;
                }
                None => return 0,
            }
        }
        break;
    }
    if i == 0 || bytes[i - 1] == b'\n' || raw[..i] == *"\u{FEFF}" {
        i
    } else {
        0
    }
}

pub struct MatchedFrontmatter<'a> {
    pub yaml_body: &'a str,
    pub content: &'a str,
}

/// Matches leading `---[ \t]*\r?\n<body>\r?\n---[ \t]*(?:\r?\n|$)<content>` in linear time.
pub fn match_frontmatter(raw: &str) -> Option<MatchedFrontmatter<'_>> {
    let offset = frontmatter_offset(raw);
    let tail = &raw[offset..];
    if !tail.starts_with("---") {
        return None;
    }
    let mut pos = 3;
    while pos < tail.len() && matches!(tail.as_bytes()[pos], b' ' | b'\t') {
        pos += 1;
    }
    let body_start = if tail[pos..].starts_with("\r\n") {
        pos + 2
    } else if tail[pos..].starts_with('\n') {
        pos + 1
    } else {
        return None;
    };

    let after_open = &tail[body_start..];
    let mut search = 0usize;
    while let Some(nl_rel) = after_open[search..].find('\n') {
        let nl_idx = search + nl_rel;
        let line_end = if nl_idx > 0 && after_open.as_bytes()[nl_idx - 1] == b'\r' {
            nl_idx - 1
        } else {
            nl_idx
        };
        let rest = &after_open[nl_idx + 1..];
        if rest.starts_with("---") {
            let mut close_pos = 3;
            while close_pos < rest.len() && matches!(rest.as_bytes()[close_pos], b' ' | b'\t') {
                close_pos += 1;
            }
            let content_start = if close_pos == rest.len() {
                Some(close_pos)
            } else if rest[close_pos..].starts_with("\r\n") {
                Some(close_pos + 2)
            } else if rest[close_pos..].starts_with('\n') {
                Some(close_pos + 1)
            } else {
                None
            };
            if let Some(cs) = content_start {
                return Some(MatchedFrontmatter {
                    yaml_body: &after_open[..line_end],
                    content: &rest[cs..],
                });
            }
        }
        search = nl_idx + 1;
    }
    None
}

fn parse_simple_key_value(content: &str) -> Option<(&str, Option<&str>)> {
    let colon_idx = content.find(':')?;
    if colon_idx == 0 {
        return None;
    }
    let key = &content[..colon_idx];
    if !simple_key_re().is_match(key) || yaml_keyword_re().is_match(key) {
        return None;
    }
    let after_colon = colon_idx + 1;
    if after_colon == content.len() {
        return Some((key, None));
    }
    if content.as_bytes()[after_colon] != b' ' {
        return None;
    }
    let mut val_start = after_colon + 1;
    while val_start < content.len() && content.as_bytes()[val_start] == b' ' {
        val_start += 1;
    }
    Some((key, Some(&content[val_start..])))
}

fn parse_simple_scalar(raw: &str) -> Option<Value> {
    let val = raw.trim_end_matches(' ');
    if val.is_empty() {
        return None;
    }
    if let Some(inner) = val.strip_prefix('"') {
        let inner = inner.strip_suffix('"')?;
        if inner.contains('"') || inner.contains('\\') {
            return None;
        }
        return Some(Value::String(inner.to_string()));
    }
    if let Some(inner) = val.strip_prefix('\'') {
        let inner = inner.strip_suffix('\'')?;
        if inner.contains('\'') {
            return None;
        }
        return Some(Value::String(inner.to_string()));
    }
    if starts_with_yaml_indicator(val)
        || val.contains(": ")
        || val.contains(" #")
        || val.ends_with(':')
        || val == "---"
        || val == "..."
    {
        return None;
    }
    if val == "true" {
        return Some(Value::Bool(true));
    }
    if val == "false" {
        return Some(Value::Bool(false));
    }
    if yaml_keyword_re().is_match(val) || yaml_number_like_re().is_match(val) {
        return None;
    }
    Some(Value::String(val.to_string()))
}

/// Fast path for flat/1-level scalar YAML; returns `None` to fall back to `serde_yaml`.
pub fn try_fast_parse_simple_yaml(body: &str) -> Option<Map<String, Value>> {
    if body.contains('\t') {
        return None;
    }
    let mut result = Map::new();
    let mut current_map_key: Option<String> = None;
    let mut current_map = Map::new();
    let mut current_map_indent: Option<usize> = None;

    for raw_line in body.split('\n') {
        let line = raw_line.strip_suffix('\r').unwrap_or(raw_line);
        if line.len() > MAX_FAST_LINE_LENGTH || has_unsupported_line_terminator(line) {
            return None;
        }
        if is_ascii_spaces_only(line) {
            continue;
        }
        let indent = line.bytes().take_while(|&b| b == b' ').count();
        let content = &line[indent..];
        if content.starts_with('#') {
            return None;
        }

        if indent == 0 {
            if let Some(prev_key) = current_map_key.take() {
                if current_map.is_empty() {
                    return None;
                }
                result.insert(prev_key, Value::Object(std::mem::take(&mut current_map)));
            }
            current_map_indent = None;

            let (key, raw_val) = parse_simple_key_value(content)?;
            if is_unsafe_key(key) || result.contains_key(key) {
                return None;
            }
            match raw_val {
                None => {
                    current_map_key = Some(key.to_string());
                }
                Some(rv) if is_ascii_spaces_only(rv) => {
                    current_map_key = Some(key.to_string());
                }
                Some(rv) => {
                    let parsed = parse_simple_scalar(rv)?;
                    result.insert(key.to_string(), parsed);
                }
            }
        } else {
            current_map_key.as_ref()?;
            match current_map_indent {
                None => current_map_indent = Some(indent),
                Some(expected) if expected != indent => return None,
                Some(_) => {}
            }
            let (key, raw_val) = parse_simple_key_value(content)?;
            let rv = raw_val?;
            if is_unsafe_key(key) || current_map.contains_key(key) {
                return None;
            }
            let parsed = parse_simple_scalar(rv)?;
            current_map.insert(key.to_string(), parsed);
        }
    }

    if let Some(prev_key) = current_map_key {
        if current_map.is_empty() {
            return None;
        }
        result.insert(prev_key, Value::Object(current_map));
    }

    Some(result)
}
