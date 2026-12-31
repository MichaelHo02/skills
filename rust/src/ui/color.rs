// Source: src/ui/color.ts
use is_terminal::IsTerminal;
use std::sync::OnceLock;

static COLOR_ENABLED: OnceLock<bool> = OnceLock::new();

pub fn color_enabled() -> bool {
    *COLOR_ENABLED.get_or_init(|| {
        let no_color = std::env::var("NO_COLOR")
            .map(|v| !v.is_empty())
            .unwrap_or(false)
            || std::env::args().any(|a| a == "--no-color");
        if no_color {
            return false;
        }
        let force_color = std::env::var("FORCE_COLOR")
            .map(|v| !v.is_empty())
            .unwrap_or(false)
            || std::env::args().any(|a| a == "--color");
        if force_color {
            return true;
        }
        let ci = std::env::var("CI").map(|v| !v.is_empty()).unwrap_or(false);
        if ci {
            return true;
        }
        let term = std::env::var("TERM").unwrap_or_default();
        std::io::stdout().is_terminal() && term != "dumb"
    })
}

fn sgr(code: &str) -> String {
    if color_enabled() {
        format!("\x1b[{code}m")
    } else {
        String::new()
    }
}

pub fn reset() -> String {
    sgr("0")
}
pub fn bold() -> String {
    sgr("1")
}
pub fn dim() -> String {
    sgr("38;5;102")
}
pub fn text() -> String {
    sgr("38;5;145")
}
pub fn cyan() -> String {
    sgr("36")
}
pub fn yellow() -> String {
    sgr("33")
}
pub fn green() -> String {
    sgr("32")
}
pub fn red() -> String {
    sgr("31")
}

pub fn grays() -> [String; 6] {
    [
        sgr("38;5;250"),
        sgr("38;5;248"),
        sgr("38;5;245"),
        sgr("38;5;243"),
        sgr("38;5;240"),
        sgr("38;5;238"),
    ]
}
