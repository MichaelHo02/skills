// Source: src/agents/detect.ts
pub fn detect_agent() -> Option<&'static str> {
    let cursor_strong = std::env::var("CURSOR_AGENT")
        .ok()
        .map(|v| !v.trim().is_empty())
        .unwrap_or(false)
        || std::env::var("CURSOR_EXTENSION_HOST_ROLE").ok().as_deref() == Some("agent-exec");
    if cursor_strong {
        return Some("cursor-cli");
    }
    if std::env::var("CLAUDECODE")
        .ok()
        .map(|v| !v.is_empty())
        .unwrap_or(false)
    {
        return Some("claude-code");
    }
    if std::env::var("CODEX_SANDBOX")
        .ok()
        .map(|v| !v.is_empty())
        .unwrap_or(false)
        || std::env::var("CODEX_CI")
            .ok()
            .map(|v| !v.is_empty())
            .unwrap_or(false)
    {
        return Some("codex");
    }
    if std::env::var("GEMINI_CLI")
        .ok()
        .map(|v| !v.is_empty())
        .unwrap_or(false)
    {
        return Some("gemini-cli");
    }
    if std::env::var("ANTIGRAVITY_AGENT")
        .ok()
        .map(|v| !v.is_empty())
        .unwrap_or(false)
    {
        return Some("antigravity");
    }
    if std::env::var("AUGMENT_AGENT")
        .ok()
        .map(|v| !v.is_empty())
        .unwrap_or(false)
    {
        return Some("augment");
    }
    if std::env::var("OPENCODE")
        .ok()
        .map(|v| !v.is_empty())
        .unwrap_or(false)
    {
        return Some("opencode");
    }
    None
}

pub fn is_running_in_agent() -> bool {
    detect_agent().is_some()
}
