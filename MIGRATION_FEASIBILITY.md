# Migration Feasibility Report: `vercel-labs/skills` (TypeScript → Rust)

- **Repository:** `MichaelHo02/skills` (fork of `vercel-labs/skills` v1.13.1)
- **Branch:** `feat/rust-port`
- **Source:** TypeScript (Node.js ESM, `src/`, `bin/cli.mjs`) — 81 non-test `.ts` files, **32,104 LOC**
- **Target:** Rust (edition 2021, `rust/` Cargo crate, single native binary `skills`)
- **Skill Used:** `.agents/skills/code-migration/SKILL.md` (installed locally for Antigravity)
- **Date:** 2026-12-31

---

## 1. Source Codebase Inventory

| Area | Non-test Files | Responsibility |
| --- | ---: | --- |
| `src/agents/` | 3 | Registry of 70+ coding agents (`definitions.ts`, 1,135 LOC), host agent detection (`detect.ts`), canonical copy/symlink installer (`installer.ts`, 1,193 LOC) |
| `src/api/` | 10 | Programmatic library API (`agents`, `config`, `install`, `list`, `load-config`, `remove`, `resolve`, `search`, `types`, `version`) |
| `src/commands/` | 25 | CLI subcommands: `add` (+ `pipeline`, `targets`, `output`, `strict-install`, `well-known`), `update`/`check` (+ `notice`, `plugin-groups`, `prune`, `relocation`, `source`), `remove`, `list`, `find`, `init`, `install`, `migrate`, `sync`, `use`, `config`, `notion-test`, `args` |
| `src/config/` | 6 | YAML config discovery, schema validation, loader, editor, CLI overrides |
| `src/lock/` | 3 | Atomic lockfile I/O (`file.ts`), project lockfile v2 (`local.ts`), global lockfile v3 (`global.ts`) |
| `src/security/` | 3 | Security audit client & policy (`audit.ts`, `audit-policy.ts`), commit-age policy (`commit-policy.ts`) |
| `src/skills/` | 8 | Skill discovery, YAML frontmatter (fast-path + full YAML), portable SHA-256 hashing, plugin manifests, name/terminal sanitization, `package.json` `skills` field, list state |
| `src/sources/` | 11 | Source parser, sanitized git env, git clone/fetch, GitHub host/blob/tree API, archive extraction (tar/zip), download, clone marker, well-known discovery, search, skills.sh helpers |
| `src/ui/` | 4 | ANSI colors, path/list formatting, interactive prompts (`@clack/prompts`), search multiselect |
| `src/utils/` | 6 | CI detection, bounded concurrency, constants, `.gitignore` handling, telemetry, test helpers |
| Root (`src/`) | 3 | `cli.ts` (entrypoint, 536 LOC), `diagnostics.ts` (769 LOC), `types.ts` (153 LOC), `index.ts` |

*(Note: `src/` actually totals 81 non-test `.ts` files / 32,104 LOC; 30 co-located `*.test.ts` files and 57 `tests/*.test.ts` files exist.)*

### Entry Points
- CLI binary: `bin/cli.mjs` → `dist/cli.mjs` (compiled from `src/cli.ts`)
- Programmatic API: `dist/index.mjs` (compiled from `src/index.ts`)

---

## 2. External Dependency Audit

### Runtime Dependencies
| npm Package | Purpose | Rust Equivalent | Risk |
| --- | --- | --- | --- |
| `yaml` | Full YAML 1.2 parsing (frontmatter fallback & `skills.config.yaml`) | `serde_yaml` (note: YAML 1.1 quirks documented in `RULEBOOK.md`) | Low–Med |
| `tar` | Tar/gzip archive extraction | `tar` + `flate2` | Low |
| `nostics` | Structured error diagnostics & ANSI formatting | `thiserror` + `rust/src/diagnostics.rs` | Low |
| `simple-git` (bundled via obuild) | Git clone/fetch/log/rev-parse | `std::process::Command::new("git")` with sanitized env | Low |
| `@clack/prompts` (bundled) | Interactive TTY prompts | `rust/src/ui/prompts.rs` (non-interactive + stdin/TTY fallback) | Low (scope note below) |
| `picocolors` (bundled) | Terminal ANSI color codes | `rust/src/ui/color.rs` (`NO_COLOR` / TTY aware) | Low |
| `xdg-basedir` (bundled) | XDG config/state paths | `dirs` + explicit `XDG_CONFIG_HOME` / `XDG_STATE_HOME` env checks | Low |
| `@vercel/detect-agent` (bundled) | Detect host AI agent from env | `rust/src/agents/detect.rs` env-var checks | Low |
| Node built-in `crypto` | SHA-256 hashing | `sha2` + `hex` | Low |
| Node built-in `fetch` | HTTPS calls (`skills.sh`, GitHub API, well-known, audits) | `ureq` (sync HTTP/HTTPS with `json` + TLS) | Low |
| Node built-in `fs` / `path` / `os` | Filesystem, symlinks, paths | `std::fs`, `std::path`, `walkdir`, `dirs` | Low |
| ZIP extraction (built-in/custom) | Extracting `.zip` skill archives | `zip` crate | Low |

**No hard ecosystem blockers.** Every runtime capability has a mature, fast-compiling Rust crate.

---

## 3. Existing Test Suite Audit

- **Portable black-box tests:** `src/cli.test.ts`, `tests/*.test.ts` (many spawn `bin/cli.mjs` or test filesystem/lockfile behavior directly).
- **Language-coupled unit tests:** 30 `src/**/*.test.ts` files importing TS internals (`frontmatter.test.ts`, `parser.test.ts`, `definitions.test.ts`, `audit.test.ts`, etc.).
- **Baseline health:**
  - `node --experimental-strip-types scripts/generate-licenses.ts && ./node_modules/.bin/obuild` succeeded in 3.85s (`dist/cli.mjs`, `node bin/cli.mjs --version` → `1.13.1`).
  - Note: Local Node is `v22.17.0` while `package.json` specifies `>=22.20.0`, so `node scripts/generate-licenses.ts` required `--experimental-strip-types`.
  - Sample baseline vitest suite (`frontmatter.test.ts`, `parser.test.ts`, `cli.test.ts`): **51/51 passed (2.33s)**.

---

## 4. Scope & Risk Areas

### In Scope
- Full structure-preserving Rust binary (`skills`) in `rust/` covering all CLI commands (`--version`, `--help`, banner, `add`/`a`, `use`, `remove`/`rm`/`r`, `list`/`ls`, `find`/`search`/`f`/`s`, `check`, `update`/`upgrade`, `migrate`, `install`/`i`, `init`, `sync`, `config`, `experimental_install`, `experimental_sync`).
- Full agent registry (`src/agents/definitions.ts` — verified programmatically against TS definitions to avoid manual transcription drift).
- Full local lockfile v2 (`skills-lock.json`) and global lockfile v3 (`.skill-lock.json`) format and portable SHA-256 hash parity.
- Configurable env overrides used by the parity harness: `SKILLS_API_URL`, `SKILLS_DOWNLOAD_URL`, `XDG_CONFIG_HOME`, `XDG_STATE_HOME`, `HOME`, `NO_COLOR`, `CI`, `GITHUB_TOKEN`, `GH_TOKEN`, `INSTALL_INTERNAL_SKILLS`, `DISABLE_TELEMETRY`, `DO_NOT_TRACK`.

### Known Risks & Mitigations
1. **Large codebase size (32k LOC, 81 files):** Mitigated by topological batching via `MIGRATION_MAP.md` and strict `RULEBOOK.md` conformance.
2. **Large static agent table (`src/agents/definitions.ts`, 1,135 LOC):** High risk of subtle path/flag drift if hand-translated. Mitigated by generating/cross-checking the agent table directly against `src/agents/definitions.ts` and verifying via `list --json` and `add -a <agent>`.
3. **Interactive TTY prompts (`@clack/prompts`, `search-multiselect.ts`):** Not testable in headless black-box CLI mode and low value to clone pixel-for-pixel. Mitigated with clean stdin/TTY fallback prompts in `rust/src/ui/prompts.rs` while keeping 100% parity for all non-interactive (`-y`, `--json`, pipe/CI) flows.
4. **YAML 1.2 vs 1.1 (`yaml` vs `serde_yaml`):** Minor edge cases around unquoted `yes`/`no`/`on`/`off` or Unicode whitespace. Handled explicitly in `frontmatter.rs` and `config/loader.rs` and tested with unit tests.
5. **macOS Apple Silicon native binary + Linux compatibility:** Uses pure Rust crates + system `git`, so `cargo build --release` works natively on `aarch64-apple-darwin` and cleanly cross-compiles for Linux.

---

## 5. Parity Judge Strategy (Phase 00b)

- Build a zero-dependency Node harness at `parity/judge.mjs` accepting `TARGET_BIN` env var.
- Run **25+ deterministic black-box scenarios** in isolated temp workspaces (`HOME`, `XDG_CONFIG_HOME`, `XDG_STATE_HOME`, `cwd`, local bare `file://` git repos, local `http` mock server via `SKILLS_API_URL`).
- Adversarially validate the judge against the original TS CLI (`node bin/cli.mjs`) — 100% pass, then verify it catches 3 deliberate regressions, then revert cleanly.
