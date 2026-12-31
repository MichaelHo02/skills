// Source: src/ui/format.ts
use crate::skills::sanitize::sanitize_metadata;
use std::path::{Path, MAIN_SEPARATOR};

pub fn home_dir() -> std::path::PathBuf {
    std::env::var("HOME")
        .ok()
        .filter(|s| !s.is_empty())
        .or_else(|| std::env::var("USERPROFILE").ok().filter(|s| !s.is_empty()))
        .map(std::path::PathBuf::from)
        .or_else(dirs::home_dir)
        .unwrap_or_else(|| std::path::PathBuf::from("."))
}

pub fn shorten_path(full_path: &Path, cwd: &Path) -> String {
    let full = full_path.to_string_lossy();
    let home = home_dir().to_string_lossy().into_owned();
    let sep = MAIN_SEPARATOR;
    if full == home || full.starts_with(&format!("{home}{sep}")) {
        return format!("~{}", &full[home.len()..]);
    }
    let cwd_s = cwd.to_string_lossy();
    if full == cwd_s || full.starts_with(&format!("{cwd_s}{sep}")) {
        return format!(".{}", &full[cwd_s.len()..]);
    }
    full.into_owned()
}

pub fn format_display_path(full_path: &Path, cwd: &Path) -> String {
    let shortened = shorten_path(full_path, cwd);
    let prefix = format!(".{MAIN_SEPARATOR}");
    shortened
        .strip_prefix(&prefix)
        .unwrap_or(&shortened)
        .to_string()
}

pub fn format_list(items: &[String], max_show: usize) -> String {
    if items.len() <= max_show {
        items.join(", ")
    } else {
        format!(
            "{} +{} more",
            items[..max_show].join(", "),
            items.len() - max_show
        )
    }
}

pub fn pluralize(count: usize, singular: &str) -> String {
    if count == 1 {
        format!("{count} {singular}")
    } else {
        format!("{count} {singular}s")
    }
}

pub fn kebab_to_title(name: &str) -> String {
    sanitize_metadata(name)
        .split('-')
        .map(|word| {
            let mut chars = word.chars();
            match chars.next() {
                Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}
