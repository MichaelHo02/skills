// Source: src/ui/prompts.ts + src/ui/search-multiselect.ts
// Note: Non-interactive / `-y` / `--json` / CI flows never block on stdin.
// Interactive TTY prompts use a simple stdin/stdout fallback (documented in RULEBOOK.md).
use is_terminal::IsTerminal;
use std::io::{self, BufRead, Write};

pub fn is_interactive_tty() -> bool {
    io::stdin().is_terminal() && io::stdout().is_terminal()
}

pub fn confirm(prompt: &str, default_yes: bool) -> bool {
    if !is_interactive_tty() {
        return default_yes;
    }
    let suffix = if default_yes { "[Y/n]" } else { "[y/N]" };
    let _ = write!(io::stdout(), "{prompt} {suffix} ");
    let _ = io::stdout().flush();
    let mut line = String::new();
    if io::stdin().lock().read_line(&mut line).is_err() {
        return default_yes;
    }
    let trimmed = line.trim().to_ascii_lowercase();
    if trimmed.is_empty() {
        return default_yes;
    }
    matches!(trimmed.as_str(), "y" | "yes")
}
