# Migration Rulebook

> Locked before bulk translation. Every translation session treats this file as read-only truth.
> Zero `TBD` entries remain.

## 1. Migration Scope

- **Source:** TypeScript (Node.js ESM, `v22.17.0`, `vercel-labs/skills@1.13.1`)
- **Target:** Rust (edition 2021, `rustc 1.101.0`, single native binary `skills`)
- **Source Root:** `/Users/michaelho/Projects/skills/src`
- **Target Root:** `/Users/michaelho/Projects/skills/rust/src`
- **Parity Judge Command:** `TARGET_BIN=/Users/michaelho/Projects/skills/rust/target/release/skills node /Users/michaelho/Projects/skills/parity/judge.mjs`
- **Version:** `1.13.1` (read from `env!("CARGO_PKG_VERSION")` matching `package.json`)

### Scope Note on Interactive TTY Prompts
All non-interactive, `-y`, `--json`, pipe, CI, filesystem, git, config, migrate, sync, find, update, and use flows must achieve 100% behavioral parity. Interactive `@clack/prompts` flows (`src/ui/prompts.ts`, `src/ui/search-multiselect.ts`) are translated to clean stdin/TTY fallback prompts in `rust/src/ui/prompts.rs`.

## 2. Core Translation Policy

- **Translate, don't improve.** Preserve module layout, public behavior, CLI flags, exit codes, JSON schemas, and lockfile formats (`skills-lock.json` v2, `.skill-lock.json` v3).
- **No opportunistic refactors.** Defer cleanups, renames, and architectural redesigns until after parity is green.
- **Legacy bugs:** Preserve observable behavior and mark with `BUG(port): <brief note + source file:line>`.
- **Source traceability:** Note originating `src/...` path at the top of each Rust module and line refs for tricky invariants.
- **No partial stubs:** Never leave `todo!()` or `unimplemented!()`.

## 3. Type & Data Model Mappings

| Source Construct (TypeScript) | Target Equivalent (Rust) | Notes |
| --- | --- | --- |
| `T \| undefined` / `T \| null` | `Option<T>` | Optional struct fields serialize with `#[serde(skip_serializing_if = "Option::is_none")]` |
| `Record<string, V>` | `BTreeMap<String, V>` or `serde_json::Map<String, Value>` | Use `BTreeMap` or `IndexMap` when deterministic JSON key ordering matters |
| `Record<string, unknown>` | `serde_json::Map<String, serde_json::Value>` | |
| `AgentType` union (70+ ids) | `&'static str` validated against `AGENT_SPECS` (or `AgentId`) | Exact string IDs from `src/agents/definitions.ts` |
| `throw diagnostics.X(...)` | `Err(SkillsError::Diagnostic { code, message })` / `anyhow::Result<T>` | Preserves `[SKILLS_*]` code prefix and exit code 1 |
| `Buffer` / binary content | `Vec<u8>` | Preserve CRLF->LF normalization for non-NUL text in `skills/hash.rs` |
| `new Date().toISOString()` | `chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true)` | Matches JS ISO-8601 UTC format |
| `async` / `Promise<T>` | Synchronous `Result<T, E>` | CLI is local/git/HTTP-bound; sync `ureq` + `std::thread::scope` gives faster cold-start & simpler code |
| `process.env.X` | `std::env::var("X").ok()` | Always check exact env vars (`SKILLS_API_URL`, `XDG_CONFIG_HOME`, `XDG_STATE_HOME`, `HOME`, `NO_COLOR`, `CI`, etc.) |
| `process.exitCode = 1` | Return `ExitCode::from(1)` / `Err(...)` from `main` | Never call `std::process::exit` inside library helpers |

## 4. Target Ecosystem Choices

- **Error handling:** `thiserror` (`SkillsError` with diagnostic code + message) + `anyhow` at CLI boundary
- **Async / Concurrency:** Synchronous execution (`std::thread::scope` for bounded parallel fetches/copies) — no Tokio runtime overhead
- **Serialization:** `serde`, `serde_json`, `serde_yaml` (YAML 1.1 quirks guarded explicitly in `frontmatter.rs` and `config/loader.rs`)
- **HTTP Client:** `ureq` (`2.x` with `json` feature and native rustls TLS) — fast compile, zero async bloat
- **Hashing:** `sha2` + `hex`
- **Archives:** `tar` + `flate2` (`.tar.gz`/`.tgz`), `zip` (`.zip`)
- **Filesystem / Paths / Glob / Regex:** `walkdir`, `regex`, `globset`, `dirs`, `unicode-normalization` (NFC for `sanitize_name`), `unicode-segmentation` (grapheme truncation for non-ASCII names)
- **Git Integration:** `std::process::Command::new("git")` with sanitized caller env mirroring `src/sources/git-env.ts`
- **Logging / Telemetry:** Stderr warnings/errors matching TS CLI; telemetry is a no-op stub respecting `DISABLE_TELEMETRY` / `DO_NOT_TRACK` (never sends outbound telemetry from benchmark/port runs)
- **CLI Parsing:** Hand-ported `commands/args.rs` matching `src/commands/args.ts` exactly (no `clap` divergence on flag syntax, `--`, repeated `-a`/`-s`, aliases, unknown flags)
- **Terminal Colors:** `rust/src/ui/color.rs` honoring `NO_COLOR` and `is-terminal`
- **Testing:** Built-in `cargo test` unit/integration tests + black-box `parity/judge.mjs`

## 5. Banned Patterns

Enforced by `#![deny(clippy::unwrap_used, clippy::expect_used)]` (outside `#[cfg(test)]`) and `cargo clippy --all-targets -- -D warnings`:
- `.unwrap()` or `.expect()` in non-test code
- `panic!()`, `todo!()`, `unimplemented!()` in non-test code
- Mixing HTTP clients (only `ureq`) or introducing an async runtime (`tokio`/`async-std`)
- Swallowing filesystem/lockfile errors silently where TS throws a diagnostic
- Weakening `parity/judge.mjs` to make failing Rust code pass

## 6. Determinism & Verification Gates

Every phase and final PR must pass:
1. Formatter: `cargo fmt --check`
2. Linter / static analysis: `cargo clippy --all-targets -- -D warnings`
3. Compile & unit tests: `cargo test && cargo build --release`
4. Parity judge (full): `TARGET_BIN=/Users/michaelho/Projects/skills/rust/target/release/skills node /Users/michaelho/Projects/skills/parity/judge.mjs`
