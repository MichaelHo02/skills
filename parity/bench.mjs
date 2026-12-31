#!/usr/bin/env node
/**
 * Performance benchmark comparing original Node/TypeScript `skills` CLI vs Rust release binary.
 * Runs warmup iterations followed by measured runs using performance.now().
 */

import { spawnSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, rmSync, statSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { performance } from 'node:perf_hooks';

const NODE_CLI = ['node', '/Users/michaelho/Projects/skills/bin/cli.mjs'];
const RUST_BIN = ['/Users/michaelho/Projects/skills/rust/target/release/skills'];
const CODE_MIGRATION_REPO = '/Users/michaelho/Projects/code-migration';

const WARMUP = 2;
const ITERATIONS = 15;

function makeEnv(root) {
  const home = join(root, 'home');
  const xc = join(root, 'xc');
  const xs = join(root, 'xs');
  mkdirSync(home, { recursive: true });
  mkdirSync(xc, { recursive: true });
  mkdirSync(xs, { recursive: true });
  return {
    PATH: process.env.PATH || '/usr/bin:/bin:/usr/local/bin:/opt/homebrew/bin',
    HOME: home,
    USERPROFILE: home,
    XDG_CONFIG_HOME: xc,
    XDG_STATE_HOME: xs,
    NO_COLOR: '1',
    DISABLE_TELEMETRY: '1',
    DO_NOT_TRACK: '1',
    TERM: 'dumb',
  };
}

function run(spec, args, cwd, env) {
  const res = spawnSync(spec[0], [...spec.slice(1), ...args], {
    cwd,
    env,
    encoding: 'utf8',
    stdio: ['pipe', 'pipe', 'pipe'],
    input: '',
  });
  if (res.status !== 0) {
    throw new Error(`${spec.join(' ')} ${args.join(' ')} failed (${res.status}): ${res.stderr}`);
  }
}

function stats(samples) {
  const sorted = [...samples].sort((a, b) => a - b);
  const sum = sorted.reduce((a, b) => a + b, 0);
  const mean = sum / sorted.length;
  const median = sorted[Math.floor(sorted.length / 2)];
  const p95 = sorted[Math.min(sorted.length - 1, Math.floor(sorted.length * 0.95))];
  const min = sorted[0];
  return { min, median, mean, p95 };
}

function bench(name, setupFn, runFn) {
  for (let i = 0; i < WARMUP; i++) {
    const ctx = setupFn();
    try { runFn(ctx); } finally { ctx.cleanup(); }
  }
  const times = [];
  for (let i = 0; i < ITERATIONS; i++) {
    const ctx = setupFn();
    try {
      const t0 = performance.now();
      runFn(ctx);
      times.push(performance.now() - t0);
    } finally {
      ctx.cleanup();
    }
  }
  return { name, ...stats(times) };
}

function tempCtx() {
  const dir = mkdtempSync(join(tmpdir(), 'skills-bench-'));
  const ws = join(dir, 'ws');
  mkdirSync(ws, { recursive: true });
  const env = makeEnv(dir);
  return { dir, ws, env, cleanup: () => rmSync(dir, { recursive: true, force: true }) };
}

function preinstalledCtx(spec) {
  const ctx = tempCtx();
  run(spec, ['add', CODE_MIGRATION_REPO, '-a', 'cursor', '-y'], ctx.ws, ctx.env);
  return ctx;
}

const fmt = (n) => `${n.toFixed(1)} ms`;

const workloads = [
  {
    name: '--version (cold start)',
    node: () => bench('version-node', tempCtx, (c) => run(NODE_CLI, ['--version'], c.ws, c.env)),
    rust: () => bench('version-rust', tempCtx, (c) => run(RUST_BIN, ['--version'], c.ws, c.env)),
  },
  {
    name: 'list --json (1 installed skill)',
    node: () => bench('list-node', () => preinstalledCtx(NODE_CLI), (c) => run(NODE_CLI, ['list', '--json'], c.ws, c.env)),
    rust: () => bench('list-rust', () => preinstalledCtx(RUST_BIN), (c) => run(RUST_BIN, ['list', '--json'], c.ws, c.env)),
  },
  {
    name: 'add code-migration -a cursor -y',
    node: () => bench('add-node', tempCtx, (c) => run(NODE_CLI, ['add', CODE_MIGRATION_REPO, '-a', 'cursor', '-y'], c.ws, c.env)),
    rust: () => bench('add-rust', tempCtx, (c) => run(RUST_BIN, ['add', CODE_MIGRATION_REPO, '-a', 'cursor', '-y'], c.ws, c.env)),
  },
  {
    name: 'init + remove round-trip',
    node: () =>
      bench('init-rm-node', tempCtx, (c) => {
        run(NODE_CLI, ['init', 'bench-skill'], c.ws, c.env);
        run(NODE_CLI, ['add', join(c.ws, 'bench-skill'), '-a', 'cursor', '-y'], c.ws, c.env);
        run(NODE_CLI, ['rm', 'bench-skill', '-y'], c.ws, c.env);
      }),
    rust: () =>
      bench('init-rm-rust', tempCtx, (c) => {
        run(RUST_BIN, ['init', 'bench-skill'], c.ws, c.env);
        run(RUST_BIN, ['add', join(c.ws, 'bench-skill'), '-a', 'cursor', '-y'], c.ws, c.env);
        run(RUST_BIN, ['rm', 'bench-skill', '-y'], c.ws, c.env);
      }),
  },
];

const binaryBytes = statSync(RUST_BIN[0]).size;
console.log(`Rust release binary size: ${(binaryBytes / (1024 * 1024)).toFixed(2)} MB (${binaryBytes} bytes)`);
console.log(`Warmup: ${WARMUP}, Measured iterations: ${ITERATIONS}\n`);
console.log('| Workload | Node TS median | Rust median | Speedup | Node p95 | Rust p95 |');
console.log('| --- | ---: | ---: | ---: | ---: | ---: |');

for (const w of workloads) {
  const n = w.node();
  const r = w.rust();
  const speedup = (n.median / r.median).toFixed(1);
  console.log(
    `| ${w.name} | ${fmt(n.median)} | ${fmt(r.median)} | **${speedup}×** | ${fmt(n.p95)} | ${fmt(r.p95)} |`
  );
}
