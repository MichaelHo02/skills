# `code-migration` Skill Effectiveness Evaluation

An honest, empirical evaluation of `MichaelHo02/code-migration` (`SKILL.md` + 7 phase playbooks + `RULEBOOK.md`) tested on a real-world port: **`vercel-labs/skills` v1.13.1 (TypeScript/Node.js → Rust)**.

---

## 1. Quantitative Results

| Metric | Value |
| --- | --- |
| Source codebase | 81 non-test `.ts` files, **32,104 LOC** (`src/`) |
| Target codebase | 29 `.rs` files, **8,495 LOC** (`rust/src/`) — full CLI core + 78-agent registry |
| Release binary | **4.80 MB** single static native binary (`aarch64-apple-darwin`, LTO + stripped) |
| Static verification | `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` (incl. `deny(unwrap_used, expect_used)`), `cargo test` (**10/10**) — **0 warnings, 0 errors** |
| Parity judge (`parity/judge.mjs`) | **30/30 passed** on original TS CLI; **30/30 passed** on Rust release binary |
| Adversarial judge validation | **3/3 deliberate regressions caught** (4 failing tests: `01`, `02`, `10`, `19`), reverted to **30/30** |
| Dogfood test (`add code-migration -a cursor -y`) | `.agents/skills/code-migration/` tree **identical byte-for-byte**; `computedHash` **exact match** (`117d4bf5...934f0`); caught & fixed `skillPath` omission on `sourceType: "local"` |
| `BUG(port)` tags emitted | 0 (no legacy bugs had to be preserved during this port) |

### Performance Benchmark (`parity/bench.mjs`, 2 warmup + 15 measured runs)

| Workload | Node TS median | Rust median | Speedup | Node p95 | Rust p95 |
| --- | ---: | ---: | ---: | ---: | ---: |
| `--version` (cold start) | 34.1 ms | 5.4 ms | **6.3×** | 39.8 ms | 6.3 ms |
| `list --json` (1 installed skill) | 70.7 ms | 6.9 ms | **10.2×** | 98.9 ms | 8.9 ms |
| `add code-migration -a cursor -y` | 100.4 ms | 10.5 ms | **9.6×** | 109.2 ms | 11.5 ms |
| `init + add + remove` round-trip | 299.1 ms | 22.3 ms | **13.4×** | 417.0 ms | 34.4 ms |

---

## 2. What Worked Really Well

1. **Phase 00b ("No judge, no exit condition" + adversarial validation):**
   - Building `parity/judge.mjs` *before* writing Rust immediately uncovered **4 real assumptions** we had wrong about `vercel-labs/skills@1.13.1` (`claude-code` owns its canonical dir; `cursor` is universal so `agentIds` is empty without a separate symlink dir; `roo` is universal; `.windsurf/skills` is a migratable legacy dir while `.claude/skills` is not).
   - Injecting 3 deliberate regressions proved the judge actually failed on `--version`, lockfile version, and `list --json` status before any Rust code was trusted.
2. **Immutable `RULEBOOK.md` + mechanical lint enforcement:**
   - Locking `ureq`, `serde_yaml`, `std::process::Command("git")`, and `#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used))]` upfront produced a remarkably clean first compile (only 7 import/borrow errors + 6 style lints across 8.5k LOC of Rust).
3. **Topological `MIGRATION_MAP.md`:**
   - Breaking TS circular dynamic imports (`parser.ts` ↔ `blob.ts` ↔ `global.ts`) explicitly during Phase 01 prevented fighting Rust's module graph later.
4. **Pilot port (Phase 02):**
   - Validating `frontmatter`, `hash`, `sanitize`, and `parser` first caught the `clippy::question_mark` style lint and verified the Cargo dependency graph in 23s before scaling up.

---

## 3. Gaps & Weaknesses Discovered in `code-migration`

This run surfaced **6 concrete improvements** worth adding to `MichaelHo02/code-migration`:

1. **Missing exact-schema diffing guidance in Phase 00b:**
   - Our 30-test judge verified `lock.skills.alpha.computedHash` and `sourceType`, so it passed 30/30 — yet our **dogfooding byte-for-byte comparison** immediately caught that Rust emitted an extra `"skillPath"` field on `local` entries that Node TS omits.
   - **Recommendation:** Add a rule to `references/00b-judge-setup.md` requiring **differential/golden byte-for-byte comparison** of side-effect files (lockfiles, generated output trees, JSON snapshots) between source and target, not just field-level assertions.
2. **Missing static-data-table extraction pattern in Phase 01/03:**
   - `src/agents/definitions.ts` is 1,135 LOC containing 78 agent configs + 81 legacy paths. Hand-translating it would almost certainly introduce typos.
   - We solved it by running a small Node script against the live TS module to generate `rust/src/agents/definitions.rs` verbatim.
   - **Recommendation:** Add a "Data Table Generation" tip to `references/03-translate.md`: *extract large static registries/tables programmatically from the source runtime whenever possible.*
3. **No built-in template for `MIGRATION_FEASIBILITY.md` or `MIGRATION_MAP.md`:**
   - `assets/` currently only ships `RULEBOOK.md`. Adding lightweight templates for `MIGRATION_FEASIBILITY.md` and `MIGRATION_MAP.md` would keep runs more consistent across agents.
4. **Scope-creep / "full vs. core" classification missing:**
   - Real repos contain non-portable or low-value subsystems (here: `@clack/prompts` TTY UI, JS `api/` package façade, internal `notion-test` debug command, `vitest` test helpers).
   - **Recommendation:** Add explicit status tags (`done`, `folded`, `partial`, `skipped`) to Phase 01's `MIGRATION_MAP.md` rules and ask for explicit scope classification upfront in Phase 00.
5. **No performance benchmark phase:**
   - When porting from JS/Python → Rust/Go, performance is often the main goal. Adding an optional `06-benchmark.md` reference (warmup + median/p95 + binary size) would close the loop.
6. **Self-hosting edge case when using `npx skills add`:**
   - Running `npx skills add` *inside* the `vercel-labs/skills` repo itself fails (exit 127) because `npx` resolves the local unbuilt package. Documenting the direct folder copy fallback (`.agents/skills/<name>/`) saved us here.

---

## 4. Honest Caveats About This Port

This branch delivers a **complete, fast, 30/30-verified Rust CLI core** (4.80 MB, 6–13× faster), but **not 100% of all 32,104 TS LOC**. Explicitly deferred items (tracked in `MIGRATION_MAP.md`):
- Remote `skills.sh` security audit API & GitHub commit-age verification (`src/security/*` currently policy stubs)
- GitHub API blob fast-path (`src/sources/blob.ts`; remote GitHub sources cleanly fall back to `git clone`)
- Full interactive `@clack/prompts` / `search-multiselect` TUI (replaced with clean stdin/TTY fallback prompts)
- Node/TS programmatic library exports (`src/api/*`, 10 files)
- Full `update` support for global lockfile & upstream pruning/relocation

These are solid follow-up batches if you want to push the Rust port from core CLI parity to full 1:1 feature parity.

## 5. Overall Verdict

**Effective — 8/10 for real-world ports.** Even on a 32k LOC codebase, the `code-migration` workflow (especially Phase 00b's adversarial judge + locked `RULEBOOK.md` + Phase 02 pilot) kept the port structured, panic-free, and fast to verify. Incorporating the 6 improvements above—especially **differential byte-for-byte side-effect comparison** and **programmatic data-table extraction**—would push it to a strong 9.5/10.
