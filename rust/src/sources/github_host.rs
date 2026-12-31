// Source: src/sources/github-host.ts
use regex::Regex;
use std::sync::OnceLock;
use url::Url;

const DEFAULT_GITHUB_HOST: &str = "github.com";

fn valid_hostname_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r"(?i)^(?:[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?\.)*[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?$",
        )
        .unwrap_or_else(|_| unreachable!())
    })
}

pub fn get_github_host() -> String {
    let configured = match std::env::var("GH_HOST") {
        Ok(v) => v.trim().to_string(),
        Err(_) => return DEFAULT_GITHUB_HOST.to_string(),
    };
    if configured.is_empty() {
        return DEFAULT_GITHUB_HOST.to_string();
    }
    let Ok(parsed) = Url::parse(&format!("https://{configured}")) else {
        return DEFAULT_GITHUB_HOST.to_string();
    };
    if !parsed.username().is_empty()
        || parsed.password().is_some()
        || parsed.port().is_some()
        || parsed.path() != "/"
        || parsed.query().is_some()
        || parsed.fragment().is_some()
    {
        return DEFAULT_GITHUB_HOST.to_string();
    }
    let host = parsed.host_str().unwrap_or("").trim_end_matches('.');
    if host.len() <= 253 && valid_hostname_re().is_match(host) {
        host.to_string()
    } else {
        DEFAULT_GITHUB_HOST.to_string()
    }
}

pub fn is_github_host(host: &str) -> bool {
    let normalized = host.to_lowercase();
    let normalized = normalized.trim_end_matches('.');
    normalized == DEFAULT_GITHUB_HOST || normalized == get_github_host().to_lowercase()
}
