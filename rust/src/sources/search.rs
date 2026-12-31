// Source: src/sources/search.ts
use crate::diagnostics::SkillsError;
use crate::skills::sanitize::sanitize_metadata;
use serde::{Deserialize, Serialize};
use std::time::Duration;
use url::form_urlencoded;

const DEFAULT_SEARCH_API_BASE: &str = "https://skills.sh";
const SEARCH_TIMEOUT_SECS: u64 = 10;

pub fn get_search_api_base() -> String {
    let raw = sanitize_metadata(&std::env::var("SKILLS_API_URL").unwrap_or_default());
    let trimmed = raw.trim_end_matches('/');
    if trimmed.is_empty() {
        DEFAULT_SEARCH_API_BASE.to_string()
    } else {
        trimmed.to_string()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchSkill {
    pub name: String,
    pub slug: String,
    pub source: String,
    pub installs: u64,
}

#[derive(Debug, Deserialize)]
struct SearchApiResponse {
    skills: Vec<SearchApiRow>,
}

#[derive(Debug, Deserialize)]
struct SearchApiRow {
    id: String,
    name: String,
    installs: u64,
    source: Option<String>,
}

pub fn normalize_search_owner(value: &str) -> Option<String> {
    let owner = value.trim().to_ascii_lowercase();
    if owner.is_empty() || owner.len() > 39 {
        return None;
    }
    let bytes = owner.as_bytes();
    if !bytes[0].is_ascii_alphanumeric() {
        return None;
    }
    if bytes
        .iter()
        .all(|b| b.is_ascii_alphanumeric() || *b == b'-')
    {
        Some(owner)
    } else {
        None
    }
}

pub fn fetch_search_matches(
    query: &str,
    owner: Option<&str>,
) -> Result<Vec<SearchSkill>, SkillsError> {
    let mut ser = form_urlencoded::Serializer::new(String::new());
    ser.append_pair("q", query);
    if let Some(o) = owner {
        ser.append_pair("owner", o);
    }
    let url = format!("{}/api/search?{}", get_search_api_base(), ser.finish());
    let resp = ureq::get(&url)
        .timeout(Duration::from_secs(SEARCH_TIMEOUT_SECS))
        .call()
        .map_err(|e| SkillsError::search_failed(&e.to_string()))?;
    let parsed: SearchApiResponse = resp
        .into_json()
        .map_err(|e| SkillsError::search_failed(&format!("Invalid search response: {e}")))?;
    Ok(parsed
        .skills
        .into_iter()
        .map(|s| {
            let slug = sanitize_metadata(&s.id);
            let source = s
                .source
                .map(|src| sanitize_metadata(&src))
                .filter(|src| !src.is_empty())
                .unwrap_or_else(|| {
                    let parts: Vec<&str> = slug.split('/').collect();
                    if parts.len() > 1 {
                        parts[..parts.len() - 1].join("/")
                    } else {
                        String::new()
                    }
                });
            SearchSkill {
                name: sanitize_metadata(&s.name),
                slug,
                source,
                installs: s.installs,
            }
        })
        .collect())
}
