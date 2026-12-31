// Source: src/sources/parser.ts
use crate::diagnostics::SkillsError;
use crate::sources::github_host::{get_github_host, is_github_host};
use crate::types::{ParsedSource, SourceType};
use percent_encoding::{percent_decode_str, utf8_percent_encode, NON_ALPHANUMERIC};
use regex::Regex;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use url::Url;

pub fn is_commit_sha(value: &str) -> bool {
    value.len() == 40 && value.bytes().all(|b| b.is_ascii_hexdigit())
}

fn decode_pct(value: &str) -> String {
    percent_decode_str(value)
        .decode_utf8()
        .map(|c| c.into_owned())
        .unwrap_or_else(|_| value.to_string())
}

fn encode_pct_component(value: &str) -> String {
    utf8_percent_encode(value, NON_ALPHANUMERIC).to_string()
}

pub fn sanitize_subpath(subpath: &str) -> Result<String, SkillsError> {
    if subpath.replace('\\', "/").split('/').any(|s| s == "..") {
        return Err(SkillsError::unsafe_subpath(subpath));
    }
    Ok(subpath.to_string())
}

pub fn get_owner_repo(parsed: &ParsedSource) -> Option<String> {
    if matches!(parsed.source_type, SourceType::Local | SourceType::Download) {
        return None;
    }
    static SSH_RE: OnceLock<Regex> = OnceLock::new();
    let ssh_re =
        SSH_RE.get_or_init(|| Regex::new(r"^git@[^:]+:(.+)$").unwrap_or_else(|_| unreachable!()));
    let path = if let Some(caps) = ssh_re.captures(&parsed.url) {
        caps.get(1)
            .map(|m| m.as_str().trim_end_matches(".git").to_string())
    } else if parsed.url.starts_with("ssh://")
        || parsed.url.starts_with("http://")
        || parsed.url.starts_with("https://")
    {
        Url::parse(&parsed.url).ok().map(|u| {
            u.path()
                .trim_start_matches('/')
                .trim_end_matches(".git")
                .to_string()
        })
    } else {
        None
    };
    path.filter(|p| p.contains('/'))
}

pub fn parse_owner_repo(owner_repo: &str) -> Option<(String, String)> {
    let mut parts = owner_repo.split('/');
    let owner = parts.next()?;
    let repo = parts.next()?;
    if parts.next().is_some() || owner.is_empty() || repo.is_empty() {
        return None;
    }
    Some((owner.to_string(), repo.to_string()))
}

pub fn is_valid_github_full_name(slug: &str) -> bool {
    let Some((owner, repo)) = parse_owner_repo(slug) else {
        return false;
    };
    if repo == "." || repo == ".." {
        return false;
    }
    owner
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        && repo
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'_' || b == b'-')
}

struct WebUrl {
    origin: String,
    host: String,
    hostname: String,
    segments: Vec<String>,
}

fn split_web_url(input: &str, require_scheme: bool) -> Option<WebUrl> {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| {
        Regex::new(r"(?i)^(?:(https?)://)?([^/?#]*)([^?#]*)").unwrap_or_else(|_| unreachable!())
    });
    let caps = re.captures(input)?;
    let scheme = caps.get(1).map(|m| m.as_str().to_lowercase());
    if require_scheme && scheme.is_none() {
        return None;
    }
    let authority = caps.get(2).map_or("", |m| m.as_str());
    if authority.is_empty() {
        return None;
    }
    let path = caps.get(3).map_or("", |m| m.as_str());
    let host_part = match authority.rfind('@') {
        Some(idx) => &authority[idx + 1..],
        None => authority,
    };
    let host = host_part.to_lowercase();
    let hostname = match host.rfind(':') {
        Some(idx) if host[idx + 1..].bytes().all(|b| b.is_ascii_digit()) => host[..idx].to_string(),
        _ => host.clone(),
    };
    let segments = path
        .split('/')
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect();
    Some(WebUrl {
        origin: format!("{}://{authority}", scheme.as_deref().unwrap_or("https")),
        host,
        hostname,
        segments,
    })
}

fn web_url_on_host(input: &str, host: &str) -> Option<WebUrl> {
    let url = split_web_url(input, false)?;
    if url.hostname == host || url.hostname == format!("www.{host}") {
        Some(url)
    } else {
        None
    }
}

fn tree_ref_and_subpath(segments: &[String]) -> Result<(String, Option<String>), SkillsError> {
    let decoded: Vec<String> = segments.iter().map(|s| decode_pct(s)).collect();
    let git_ref = decoded.first().cloned().unwrap_or_default();
    let subpath = if decoded.len() > 1 {
        Some(sanitize_subpath(&decoded[1..].join("/"))?)
    } else {
        None
    };
    Ok((git_ref, subpath))
}

fn parse_github_web_url(
    url: &WebUrl,
    source_type: SourceType,
    fragment_ref: Option<&str>,
    fragment_skill_filter: Option<&str>,
) -> Result<Option<ParsedSource>, SkillsError> {
    if url.segments.len() < 2 {
        return Ok(None);
    }
    let owner = &url.segments[0];
    let repo = url.segments[1].trim_end_matches(".git");
    if owner.is_empty() || repo.is_empty() {
        return Ok(None);
    }
    let (git_ref, subpath) = if url.segments.len() > 3 && url.segments[2] == "tree" {
        let (r, s) = tree_ref_and_subpath(&url.segments[3..])?;
        (Some(r), s)
    } else {
        (fragment_ref.map(str::to_string), None)
    };
    let origin = if source_type == SourceType::Github {
        "https://github.com"
    } else {
        &url.origin
    };
    Ok(Some(ParsedSource {
        source_type,
        url: format!("{origin}/{owner}/{repo}.git"),
        git_ref,
        subpath,
        local_path: None,
        skill_filter: fragment_skill_filter.map(str::to_string),
    }))
}

fn parse_gitlab_web_url(
    url: &WebUrl,
    any_page: bool,
    fragment_ref: Option<&str>,
    fragment_skill_filter: Option<&str>,
) -> Result<Option<ParsedSource>, SkillsError> {
    let dash_idx = url.segments.iter().position(|s| s == "-");
    let repo_segments = match dash_idx {
        Some(idx) => &url.segments[..idx],
        None => &url.segments[..],
    };
    let is_tree = matches!(dash_idx, Some(idx) if idx > 0 && url.segments.get(idx + 1).map(String::as_str) == Some("tree") && url.segments.len() > idx + 2);
    if !is_tree && !(any_page && repo_segments.len() >= 2) {
        return Ok(None);
    }
    let (git_ref, subpath) = if let (true, Some(idx)) = (is_tree, dash_idx) {
        let (r, s) = tree_ref_and_subpath(&url.segments[idx + 2..])?;
        (Some(r), s)
    } else {
        (fragment_ref.map(str::to_string), None)
    };
    let repo_path = repo_segments.join("/");
    let repo_path = repo_path.trim_end_matches(".git");
    Ok(Some(ParsedSource {
        source_type: SourceType::Gitlab,
        url: format!("{}/{repo_path}.git", url.origin),
        git_ref,
        subpath,
        local_path: None,
        skill_filter: fragment_skill_filter.map(str::to_string),
    }))
}

fn is_local_path(input: &str) -> bool {
    if Path::new(input).is_absolute() {
        return true;
    }
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| {
        Regex::new(r"^(?:\.\.?$|\.\.?/|[a-zA-Z]:[/\\])").unwrap_or_else(|_| unreachable!())
    });
    re.is_match(input)
}

fn resolve_source_alias(input: &str) -> &str {
    match input {
        "coinbase/agentWallet" => "coinbase/agentic-wallet-skills",
        "vercel-labs/vercel-skills" => "vercel-labs/agent-skills",
        other => other,
    }
}

fn looks_like_git_source(input: &str) -> bool {
    static PREFIX_RE: OnceLock<Regex> = OnceLock::new();
    let prefix_re = PREFIX_RE.get_or_init(|| {
        Regex::new(r"(?i)^(?:github:|gitlab:|git@|ssh://|https?://.+\.git(?:$|[/?]))")
            .unwrap_or_else(|_| unreachable!())
    });
    if prefix_re.is_match(input) {
        return true;
    }
    static SCP_RE: OnceLock<Regex> = OnceLock::new();
    let scp_re =
        SCP_RE.get_or_init(|| Regex::new(r"^[^@/:]+@[^/:]+:").unwrap_or_else(|_| unreachable!()));
    if scp_re.is_match(input) {
        return true;
    }
    if input.starts_with("http://") || input.starts_with("https://") {
        if let Ok(parsed) = Url::parse(input) {
            let host = parsed.host_str().unwrap_or("").to_lowercase();
            let path = parsed.path();
            if is_github_host(&host) || host == "www.github.com" {
                static GH_RE: OnceLock<Regex> = OnceLock::new();
                let gh = GH_RE.get_or_init(|| {
                    Regex::new(r"^/[^/]+/[^/]+(?:\.git)?(?:/tree/[^/]+(?:/.*)?)?/?$")
                        .unwrap_or_else(|_| unreachable!())
                });
                return gh.is_match(path);
            }
            if host == "gitlab.com" || host == "www.gitlab.com" {
                static GL_RE: OnceLock<Regex> = OnceLock::new();
                let gl = GL_RE.get_or_init(|| {
                    Regex::new(r"^/.+?/[^/]+(?:\.git)?(?:/-/tree/[^/]+(?:/.*)?)?/?$")
                        .unwrap_or_else(|_| unreachable!())
                });
                return gl.is_match(path);
            }
            if path.contains("/-/tree/") || path.contains("/_git/") {
                return true;
            }
        }
    }
    if !input.contains(':') && !input.starts_with('.') && !input.starts_with('/') {
        static SH_RE: OnceLock<Regex> = OnceLock::new();
        let sh = SH_RE.get_or_init(|| {
            Regex::new(r"^([^/]+)/([^/]+)(?:/(.*)|@(.+))?$").unwrap_or_else(|_| unreachable!())
        });
        return sh.is_match(input);
    }
    false
}

fn parse_fragment_ref(input: &str) -> (String, Option<String>, Option<String>) {
    let Some(hash_idx) = input.find('#') else {
        return (input.to_string(), None, None);
    };
    let without = &input[..hash_idx];
    let fragment = &input[hash_idx + 1..];
    if fragment.is_empty() || !looks_like_git_source(without) {
        return (input.to_string(), None, None);
    }
    match fragment.find('@') {
        None => (without.to_string(), Some(decode_pct(fragment)), None),
        Some(at_idx) => {
            let r = &fragment[..at_idx];
            let s = &fragment[at_idx + 1..];
            (
                without.to_string(),
                if r.is_empty() {
                    None
                } else {
                    Some(decode_pct(r))
                },
                if s.is_empty() {
                    None
                } else {
                    Some(decode_pct(s))
                },
            )
        }
    }
}

fn is_version_pin(value: &str) -> bool {
    static VER_RE: OnceLock<Regex> = OnceLock::new();
    let re = VER_RE.get_or_init(|| {
        Regex::new(r"^v?\d+(?:\.\d+)+(?:-[0-9A-Za-z.-]+)?(?:\+[0-9A-Za-z.-]+)?$")
            .unwrap_or_else(|_| unreachable!())
    });
    re.is_match(value) || is_commit_sha(value)
}

fn is_hosted_artifact_url(input: &str) -> bool {
    let Ok(parsed) = Url::parse(input) else {
        return false;
    };
    let host = parsed.host_str().unwrap_or("").to_lowercase();
    if matches!(
        host.as_str(),
        "raw.githubusercontent.com" | "codeload.github.com" | "objects.githubusercontent.com"
    ) {
        return true;
    }
    if host == "github.com" || host == "www.github.com" {
        static GH_ART: OnceLock<Regex> = OnceLock::new();
        let re = GH_ART.get_or_init(|| {
            Regex::new(r"^/[^/]+/[^/]+/(?:archive/|raw/|releases/(?:download/|latest/download/))")
                .unwrap_or_else(|_| unreachable!())
        });
        return re.is_match(parsed.path());
    }
    if host == "gitlab.com" || host == "www.gitlab.com" {
        return parsed.path().contains("/-/archive/") || parsed.path().contains("/-/raw/");
    }
    false
}

fn is_well_known_url(input: &str) -> bool {
    if (!input.starts_with("http://") && !input.starts_with("https://")) || input.ends_with(".git")
    {
        return false;
    }
    let Ok(parsed) = Url::parse(input) else {
        return false;
    };
    let host = parsed.host_str().unwrap_or("").to_lowercase();
    !matches!(
        host.as_str(),
        "github.com" | "gitlab.com" | "raw.githubusercontent.com"
    )
}

fn is_bare_domain(input: &str) -> bool {
    if input.to_ascii_lowercase().ends_with(".git") {
        return false;
    }
    static DOMAIN_RE: OnceLock<Regex> = OnceLock::new();
    let re = DOMAIN_RE.get_or_init(|| {
        Regex::new(
            r"(?i)^[a-z0-9](?:[a-z0-9-]*[a-z0-9])?(?:\.[a-z0-9](?:[a-z0-9-]*[a-z0-9])?)*\.(?:[a-z]{2,}|xn--[a-z0-9-]{2,})(?::\d+)?$",
        )
        .unwrap_or_else(|_| unreachable!())
    });
    re.is_match(input) && is_well_known_url(&format!("https://{input}"))
}

fn has_existing_local_target(input: &str, cwd: &Path) -> bool {
    fs::symlink_metadata(cwd.join(input)).is_ok()
        || fs::symlink_metadata(cwd.join(format!("{input}.git"))).is_ok()
}

pub fn parse_source(input: &str) -> Result<ParsedSource, SkillsError> {
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    parse_source_with_options(input, None, &cwd)
}

pub fn parse_source_with_options(
    input: &str,
    github_host_override: Option<&str>,
    cwd: &Path,
) -> Result<ParsedSource, SkillsError> {
    if is_local_path(input) {
        let local_path = resolve_abs(cwd, input);
        let s = local_path.to_string_lossy().into_owned();
        return Ok(ParsedSource {
            source_type: SourceType::Local,
            url: s.clone(),
            local_path: Some(s),
            subpath: None,
            git_ref: None,
            skill_filter: None,
        });
    }

    let (without_frag, frag_ref, frag_skill) = parse_fragment_ref(input);
    let input = resolve_source_alias(&without_frag);

    if let Some(rest) = input
        .strip_prefix("github:")
        .or_else(|| input.strip_prefix("gitlab:"))
    {
        let is_gitlab = input.starts_with("gitlab:");
        let expanded = if is_gitlab {
            format!("https://gitlab.com/{rest}")
        } else {
            rest.to_string()
        };
        let frag = if frag_ref.is_none() && frag_skill.is_none() {
            String::new()
        } else {
            let r = frag_ref
                .as_deref()
                .map(encode_pct_component)
                .unwrap_or_default();
            let s = frag_skill
                .as_deref()
                .map(|v| format!("@{}", encode_pct_component(v)))
                .unwrap_or_default();
            format!("#{r}{s}")
        };
        return parse_source_with_options(&format!("{expanded}{frag}"), github_host_override, cwd);
    }

    if is_hosted_artifact_url(input) {
        return Ok(ParsedSource {
            source_type: SourceType::Download,
            url: input.to_string(),
            subpath: None,
            local_path: None,
            git_ref: None,
            skill_filter: None,
        });
    }

    if let Some(enterprise_url) = split_web_url(input, true) {
        if enterprise_url.host != "github.com" && is_github_host(&enterprise_url.host) {
            if let Some(p) = parse_github_web_url(
                &enterprise_url,
                SourceType::Git,
                frag_ref.as_deref(),
                frag_skill.as_deref(),
            )? {
                return Ok(p);
            }
        }
    }

    static SSH_TREE_RE: OnceLock<Regex> = OnceLock::new();
    let ssh_tree_re = SSH_TREE_RE.get_or_init(|| {
        Regex::new(r"^git@([^:]+):([^/]+)/([^/]+?)(?:\.git)?/tree/([^/].*)$")
            .unwrap_or_else(|_| unreachable!())
    });
    if let Some(caps) = ssh_tree_re.captures(input) {
        let host = caps.get(1).map_or("", |m| m.as_str());
        if is_github_host(host) {
            let owner = caps.get(2).map_or("", |m| m.as_str());
            let repo = caps.get(3).map_or("", |m| m.as_str());
            let tree_path = caps.get(4).map_or("", |m| m.as_str());
            let segs: Vec<String> = tree_path
                .split('/')
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .collect();
            let (r, subpath) = tree_ref_and_subpath(&segs)?;
            return Ok(ParsedSource {
                source_type: SourceType::Git,
                url: format!("git@{host}:{owner}/{repo}.git"),
                git_ref: Some(r),
                subpath,
                local_path: None,
                skill_filter: frag_skill,
            });
        }
    }

    if let Some(gh_url) = web_url_on_host(input, "github.com") {
        if let Some(p) = parse_github_web_url(
            &gh_url,
            SourceType::Github,
            frag_ref.as_deref(),
            frag_skill.as_deref(),
        )? {
            return Ok(p);
        }
    }

    if let Some(gl_com) = web_url_on_host(input, "gitlab.com") {
        let normalized = WebUrl {
            origin: "https://gitlab.com".to_string(),
            ..gl_com
        };
        if let Some(p) = parse_gitlab_web_url(
            &normalized,
            true,
            frag_ref.as_deref(),
            frag_skill.as_deref(),
        )? {
            return Ok(p);
        }
    } else if let Some(gl_url) = split_web_url(input, true) {
        if let Some(p) =
            parse_gitlab_web_url(&gl_url, false, frag_ref.as_deref(), frag_skill.as_deref())?
        {
            return Ok(p);
        }
    }

    let github_host = github_host_override
        .map(str::to_string)
        .unwrap_or_else(get_github_host);
    let shorthand_type = if github_host == "github.com" {
        SourceType::Github
    } else {
        SourceType::Git
    };

    if !input.contains(':') && !input.starts_with('.') && !input.starts_with('/') {
        static AT_RE: OnceLock<Regex> = OnceLock::new();
        let at_re = AT_RE.get_or_init(|| {
            Regex::new(r"^([^/]+)/([^/@]+?)(?:\.git)?@(.+)$").unwrap_or_else(|_| unreachable!())
        });
        if let Some(caps) = at_re.captures(input) {
            let owner = caps.get(1).map_or("", |m| m.as_str());
            let repo = caps.get(2).map_or("", |m| m.as_str());
            let skill_or_pin = caps.get(3).map_or("", |m| m.as_str());
            let url = format!("https://{github_host}/{owner}/{repo}.git");
            if frag_ref.is_none() && frag_skill.is_none() && is_version_pin(skill_or_pin) {
                return Ok(ParsedSource {
                    source_type: shorthand_type,
                    url,
                    git_ref: Some(skill_or_pin.to_string()),
                    subpath: None,
                    local_path: None,
                    skill_filter: None,
                });
            }
            return Ok(ParsedSource {
                source_type: shorthand_type,
                url,
                git_ref: frag_ref,
                subpath: None,
                local_path: None,
                skill_filter: frag_skill.or_else(|| Some(skill_or_pin.to_string())),
            });
        }

        static SH_RE: OnceLock<Regex> = OnceLock::new();
        let sh_re = SH_RE.get_or_init(|| {
            Regex::new(r"^([^/]+)/([^/]+?)(?:\.git)?(?:/(.+?))?/?$")
                .unwrap_or_else(|_| unreachable!())
        });
        if let Some(caps) = sh_re.captures(input) {
            let owner = caps.get(1).map_or("", |m| m.as_str());
            let repo = caps.get(2).map_or("", |m| m.as_str());
            let subpath = caps
                .get(3)
                .map(|m| sanitize_subpath(m.as_str()))
                .transpose()?;
            return Ok(ParsedSource {
                source_type: shorthand_type,
                url: format!("https://{github_host}/{owner}/{repo}.git"),
                git_ref: frag_ref,
                subpath,
                local_path: None,
                skill_filter: frag_skill,
            });
        }
    }

    if is_well_known_url(input) {
        return Ok(ParsedSource {
            source_type: SourceType::WellKnown,
            url: input.to_string(),
            subpath: None,
            local_path: None,
            git_ref: None,
            skill_filter: None,
        });
    }

    if is_bare_domain(input) && !has_existing_local_target(input, cwd) {
        return Ok(ParsedSource {
            source_type: SourceType::WellKnown,
            url: format!("https://{input}"),
            subpath: None,
            local_path: None,
            git_ref: None,
            skill_filter: None,
        });
    }

    Ok(ParsedSource {
        source_type: SourceType::Git,
        url: input.to_string(),
        git_ref: frag_ref,
        subpath: None,
        local_path: None,
        skill_filter: frag_skill,
    })
}

pub fn parse_add_source(input: &str) -> Result<ParsedSource, SkillsError> {
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    if let Some(idx) = input.find("#@") {
        let base = &input[..idx];
        let raw_skill = &input[idx + 2..];
        let is_http = input.starts_with("http://") || input.starts_with("https://");
        if is_http || (is_bare_domain(base) && !has_existing_local_target(input, &cwd)) {
            let source = parse_source_with_options(base, None, &cwd)?;
            if source.source_type == SourceType::WellKnown {
                let skill_filter = decode_pct(raw_skill);
                if skill_filter.trim().is_empty()
                    || skill_filter
                        .chars()
                        .any(|c| c.is_control() || c == '\u{2028}' || c == '\u{2029}')
                {
                    return Err(SkillsError::invalid_option_value(
                        "#@skill",
                        "a nonempty skill selector without control characters or line breaks",
                    ));
                }
                return Ok(ParsedSource {
                    skill_filter: Some(skill_filter),
                    ..source
                });
            }
        }
    }
    parse_source_with_options(input, None, &cwd)
}

pub fn resolve_abs(cwd: &Path, input: &str) -> PathBuf {
    let joined = if Path::new(input).is_absolute() {
        PathBuf::from(input)
    } else {
        cwd.join(input)
    };
    normalize_lexical(&joined)
}

pub fn normalize_lexical(path: &Path) -> PathBuf {
    use std::path::Component;
    let mut out = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::CurDir => {}
            Component::ParentDir => {
                if !out.pop() {
                    out.push(comp.as_os_str());
                }
            }
            other => out.push(other.as_os_str()),
        }
    }
    if out.as_os_str().is_empty() {
        PathBuf::from(".")
    } else {
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_github_shorthand_and_filters() {
        let p =
            parse_source_with_options("vercel-labs/agent-skills@commit", None, Path::new("/tmp"))
                .unwrap();
        assert_eq!(p.source_type, SourceType::Github);
        assert_eq!(p.url, "https://github.com/vercel-labs/agent-skills.git");
        assert_eq!(p.skill_filter.as_deref(), Some("commit"));

        let pinned =
            parse_source_with_options("acme/repo@v1.2.3", None, Path::new("/tmp")).unwrap();
        assert_eq!(pinned.git_ref.as_deref(), Some("v1.2.3"));
        assert_eq!(pinned.skill_filter, None);
    }

    #[test]
    fn rejects_traversal_subpath() {
        assert!(sanitize_subpath("a/../b").is_err());
        assert_eq!(
            sanitize_subpath("skills/my-skill").unwrap(),
            "skills/my-skill"
        );
    }

    #[test]
    fn routes_bare_domains_to_well_known() {
        let p = parse_source_with_options("skills.example.com", None, Path::new("/nonexistent"))
            .unwrap();
        assert_eq!(p.source_type, SourceType::WellKnown);
        assert_eq!(p.url, "https://skills.example.com");

        let g = parse_source_with_options("github.com", None, Path::new("/nonexistent")).unwrap();
        assert_eq!(g.source_type, SourceType::Git);
    }
}
