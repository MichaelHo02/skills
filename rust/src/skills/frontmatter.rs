// Source: src/skills/frontmatter.ts
use crate::skills::frontmatter_fast::{
    frontmatter_offset, match_frontmatter, try_fast_parse_simple_yaml,
};
use serde_json::{Map, Value};

#[derive(Debug, Clone)]
pub struct ParsedFrontmatter {
    pub data: Map<String, Value>,
    pub content: String,
}

fn yaml_to_json(val: serde_yaml::Value) -> Value {
    match val {
        serde_yaml::Value::Null => Value::Null,
        serde_yaml::Value::Bool(b) => Value::Bool(b),
        serde_yaml::Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                Value::Number(i.into())
            } else if let Some(u) = n.as_u64() {
                Value::Number(u.into())
            } else if let Some(f) = n.as_f64() {
                serde_json::Number::from_f64(f).map_or(Value::Null, Value::Number)
            } else {
                Value::Null
            }
        }
        serde_yaml::Value::String(s) => Value::String(s),
        serde_yaml::Value::Sequence(seq) => {
            Value::Array(seq.into_iter().map(yaml_to_json).collect())
        }
        serde_yaml::Value::Mapping(map) => {
            let mut out = Map::new();
            for (k, v) in map {
                let key = match k {
                    serde_yaml::Value::String(s) => s,
                    serde_yaml::Value::Null => "null".to_string(),
                    serde_yaml::Value::Bool(b) => b.to_string(),
                    serde_yaml::Value::Number(n) => n.to_string(),
                    other => serde_yaml::to_string(&other)
                        .unwrap_or_default()
                        .trim()
                        .to_string(),
                };
                out.insert(key, yaml_to_json(v));
            }
            Value::Object(out)
        }
        serde_yaml::Value::Tagged(tagged) => yaml_to_json(tagged.value),
    }
}

/// YAML-only (`---`) frontmatter parser; rejects `---js`/`---javascript`.
pub fn parse_frontmatter(raw: &str) -> ParsedFrontmatter {
    let Some(matched) = match_frontmatter(raw) else {
        return ParsedFrontmatter {
            data: Map::new(),
            content: raw.to_string(),
        };
    };
    if let Some(fast) = try_fast_parse_simple_yaml(matched.yaml_body) {
        return ParsedFrontmatter {
            data: fast,
            content: matched.content.to_string(),
        };
    }
    let data = match serde_yaml::from_str::<serde_yaml::Value>(matched.yaml_body) {
        Ok(val) => match yaml_to_json(val) {
            Value::Object(map) => map,
            _ => Map::new(),
        },
        Err(_) => Map::new(),
    };
    ParsedFrontmatter {
        data,
        content: matched.content.to_string(),
    }
}

pub fn format_yaml_scalar(value: &str) -> String {
    let raw = serde_yaml::to_string(value).unwrap_or_else(|_| format!("{value:?}"));
    raw.trim_end().to_string()
}

pub fn set_frontmatter_name(raw: &str, name: &str) -> String {
    let offset = frontmatter_offset(raw);
    let tail = &raw[offset..];
    let Some(matched) = match_frontmatter(tail) else {
        return raw.to_string();
    };
    let yaml_body = matched.yaml_body;
    let body_rel_start = (yaml_body.as_ptr() as usize) - (tail.as_ptr() as usize);
    let open_delim = &tail[..body_rel_start];
    let eol = if open_delim.ends_with("\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    let content_rel_start = (matched.content.as_ptr() as usize) - (tail.as_ptr() as usize);
    let close_delim = &tail[body_rel_start + yaml_body.len()..content_rel_start];
    let value = format_yaml_scalar(name);

    let mut replaced = false;
    let mut lines: Vec<String> = Vec::new();
    let raw_lines: Vec<&str> = yaml_body.split('\n').collect();
    let mut i = 0;
    while i < raw_lines.len() {
        let line_full = raw_lines[i];
        let (line, cr) = match line_full.strip_suffix('\r') {
            Some(s) => (s, "\r"),
            None => (line_full, ""),
        };
        if !replaced && line.starts_with("name:") {
            let after_colon = &line["name:".len()..];
            // Check for inline comment on empty name value
            if let Some(comment_pos) = after_colon.find(" #") {
                if after_colon[..comment_pos].trim().is_empty() {
                    lines.push(format!("name: {value}{}{cr}", &after_colon[comment_pos..]));
                    replaced = true;
                    i += 1;
                    continue;
                }
            }
            lines.push(format!("name: {value}{cr}"));
            replaced = true;
            // Skip folded/literal block continuation lines
            let trimmed = after_colon.trim();
            if trimmed.starts_with('|') || trimmed.starts_with('>') {
                i += 1;
                while i < raw_lines.len() {
                    let next = raw_lines[i].strip_suffix('\r').unwrap_or(raw_lines[i]);
                    if next.is_empty() || next.starts_with(' ') || next.starts_with('\t') {
                        i += 1;
                    } else {
                        break;
                    }
                }
                continue;
            }
        } else {
            lines.push(line_full.to_string());
        }
        i += 1;
    }

    let updated = if replaced {
        lines.join("\n")
    } else {
        format!("name: {value}{eol}{yaml_body}")
    };

    format!(
        "{}{}{}{}{}",
        &raw[..offset],
        open_delim,
        updated,
        close_delim,
        matched.content
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_fast_and_crlf_frontmatter() {
        let raw = "---  \r\nname: crlf-skill\r\ndescription: CRLF test\r\n---   \r\n\r\n# Body\r\n";
        let parsed = parse_frontmatter(raw);
        assert_eq!(
            parsed.data.get("name").and_then(Value::as_str),
            Some("crlf-skill")
        );
        assert_eq!(
            parsed.data.get("description").and_then(Value::as_str),
            Some("CRLF test")
        );
        assert_eq!(parsed.content, "\r\n# Body\r\n");
    }

    #[test]
    fn falls_back_to_yaml_for_folded_scalar() {
        let raw = "---\nname: folded\ndescription: >\n  Line one\n  line two\n---\nBody";
        let parsed = parse_frontmatter(raw);
        assert_eq!(
            parsed.data.get("name").and_then(Value::as_str),
            Some("folded")
        );
        assert!(parsed
            .data
            .get("description")
            .and_then(Value::as_str)
            .unwrap_or("")
            .contains("Line one"));
    }

    #[test]
    fn sets_frontmatter_name_and_adds_when_missing() {
        let raw = "---\ndescription: hi\n---\nBody\n";
        let updated = set_frontmatter_name(raw, "new-name");
        assert!(updated.contains("name: new-name\n"));
        assert!(updated.contains("description: hi"));

        let existing = "---\nname: old\ndescription: hi\n---\nBody\n";
        let renamed = set_frontmatter_name(existing, "renamed");
        assert!(renamed.contains("name: renamed\n"));
        assert!(!renamed.contains("name: old"));
    }
}
