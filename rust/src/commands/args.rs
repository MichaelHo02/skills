// Source: src/commands/args.ts
use crate::diagnostics::SkillsError;
use std::collections::HashMap;

#[derive(Debug, Clone, Copy)]
pub enum OptKind {
    Boolean,
    String { value: &'static str, single: bool },
    List { value: &'static str },
}

#[derive(Debug, Clone, Copy)]
pub struct OptionSpec {
    pub name: &'static str,
    pub short: Option<char>,
    pub kind: OptKind,
}

#[derive(Debug, Default)]
pub struct ParsedCliArgs {
    pub bools: HashMap<String, bool>,
    pub strings: HashMap<String, Vec<String>>,
    pub positionals: Vec<String>,
    pub unknown: Vec<String>,
    pub errors: Vec<SkillsError>,
}

impl ParsedCliArgs {
    pub fn get_bool(&self, name: &str) -> bool {
        self.bools.get(name).copied().unwrap_or(false)
    }

    pub fn get_string(&self, name: &str) -> Option<&str> {
        self.strings
            .get(name)
            .and_then(|v| v.last())
            .map(String::as_str)
    }

    pub fn get_list(&self, name: &str) -> Option<&[String]> {
        self.strings.get(name).map(Vec::as_slice)
    }
}

fn find_long<'a>(specs: &'a [OptionSpec], name: &str) -> Option<&'a OptionSpec> {
    specs.iter().find(|s| s.name == name)
}

fn find_short(specs: &[OptionSpec], ch: char) -> Option<&OptionSpec> {
    specs.iter().find(|s| s.short == Some(ch))
}

fn is_global_bool(name: &str) -> bool {
    matches!(name, "color" | "no-color")
}

pub fn parse_cli_args(args: &[String], specs: &[OptionSpec], allow_unknown: bool) -> ParsedCliArgs {
    let mut out = ParsedCliArgs::default();
    let mut i = 0usize;
    let mut after_terminator = false;

    while i < args.len() {
        let arg = &args[i];
        if after_terminator {
            if !arg.is_empty() {
                out.positionals.push(arg.clone());
            }
            i += 1;
            continue;
        }
        if arg == "--" {
            after_terminator = true;
            i += 1;
            continue;
        }

        if let Some(rest) = arg.strip_prefix("--") {
            let (name, inline_val) = match rest.split_once('=') {
                Some((n, v)) => (n, Some(v)),
                None => (rest, None),
            };
            if is_global_bool(name) {
                if inline_val.is_some() {
                    out.errors.push(SkillsError::invalid_option_value(
                        arg,
                        "no value (boolean flag)",
                    ));
                } else {
                    out.bools.insert(name.to_string(), true);
                }
                i += 1;
                continue;
            }
            let Some(spec) = find_long(specs, name) else {
                out.unknown.push(format!("--{name}"));
                if !allow_unknown {
                    out.errors
                        .push(SkillsError::unknown_option(&format!("--{name}")));
                }
                i += 1;
                continue;
            };
            consume_option(
                &mut out,
                args,
                &mut i,
                spec,
                &format!("--{name}"),
                inline_val,
            );
            continue;
        }

        if arg.len() >= 2 && arg.starts_with('-') && arg != "-" {
            let rest = &arg[1..];
            let mut chars = rest.chars();
            let Some(ch) = chars.next() else {
                i += 1;
                continue;
            };
            let remainder: &str = chars.as_str();
            let inline_val = if remainder.is_empty() {
                None
            } else if let Some(stripped) = remainder.strip_prefix('=') {
                Some(stripped)
            } else {
                // Could be bundled short booleans like `-gy` or inline string value
                if find_short(specs, ch).is_some_and(|s| matches!(s.kind, OptKind::Boolean)) {
                    // Handle bundled booleans
                    let mut all_bool = true;
                    for bch in rest.chars() {
                        if let Some(bs) = find_short(specs, bch) {
                            if matches!(bs.kind, OptKind::Boolean) {
                                out.bools.insert(bs.name.to_string(), true);
                            } else {
                                all_bool = false;
                                break;
                            }
                        } else {
                            out.unknown.push(format!("-{bch}"));
                            if !allow_unknown {
                                out.errors
                                    .push(SkillsError::unknown_option(&format!("-{bch}")));
                            }
                        }
                    }
                    if all_bool {
                        i += 1;
                        continue;
                    }
                }
                Some(remainder)
            };
            let Some(spec) = find_short(specs, ch) else {
                out.unknown.push(format!("-{ch}"));
                if !allow_unknown {
                    out.errors
                        .push(SkillsError::unknown_option(&format!("-{ch}")));
                }
                i += 1;
                continue;
            };
            consume_option(&mut out, args, &mut i, spec, &format!("-{ch}"), inline_val);
            continue;
        }

        if !arg.is_empty() {
            out.positionals.push(arg.clone());
        }
        i += 1;
    }

    out
}

fn consume_option(
    out: &mut ParsedCliArgs,
    args: &[String],
    i: &mut usize,
    spec: &OptionSpec,
    raw_name: &str,
    inline_val: Option<&str>,
) {
    match spec.kind {
        OptKind::Boolean => {
            if inline_val.is_some() {
                out.errors.push(SkillsError::invalid_option_value(
                    raw_name,
                    "no value (boolean flag)",
                ));
            } else {
                out.bools.insert(spec.name.to_string(), true);
            }
            *i += 1;
        }
        OptKind::String { value, single } => {
            let val = match inline_val {
                Some(v) => v.to_string(),
                None => match args.get(*i + 1) {
                    Some(next) if !next.is_empty() && !next.starts_with('-') => {
                        *i += 1;
                        next.clone()
                    }
                    _ => {
                        out.errors
                            .push(SkillsError::missing_option_value(raw_name, value));
                        *i += 1;
                        return;
                    }
                },
            };
            if val.is_empty() {
                out.errors
                    .push(SkillsError::missing_option_value(raw_name, value));
                *i += 1;
                return;
            }
            let entry = out.strings.entry(spec.name.to_string()).or_default();
            if single && !entry.is_empty() {
                out.errors.push(SkillsError::invalid_option_value(
                    &format!("--{}", spec.name),
                    "specified only once",
                ));
            } else {
                entry.push(val);
            }
            *i += 1;
        }
        OptKind::List { value } => {
            let has_inline = inline_val.is_some();
            let first = match inline_val {
                Some(v) => v.to_string(),
                None => match args.get(*i + 1) {
                    Some(next) if !next.is_empty() && !next.starts_with('-') => {
                        *i += 1;
                        next.clone()
                    }
                    _ => {
                        out.errors
                            .push(SkillsError::missing_option_value(raw_name, value));
                        *i += 1;
                        return;
                    }
                },
            };
            if first.is_empty() {
                out.errors
                    .push(SkillsError::missing_option_value(raw_name, value));
                *i += 1;
                return;
            }
            let entry = out.strings.entry(spec.name.to_string()).or_default();
            entry.push(first);
            *i += 1;
            if !has_inline {
                while let Some(next) = args.get(*i) {
                    if next.starts_with('-') || next.is_empty() {
                        break;
                    }
                    entry.push(next.clone());
                    *i += 1;
                }
            }
        }
    }
}

pub fn verify_cli_args(
    args: &[String],
    specs: &[OptionSpec],
) -> Result<ParsedCliArgs, SkillsError> {
    let parsed = parse_cli_args(args, specs, false);
    if let Some(err) = parsed.errors.first() {
        return Err(err.clone());
    }
    Ok(parsed)
}
