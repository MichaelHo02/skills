#!/usr/bin/env node
/**
 * Language-agnostic black-box parity judge for `skills` CLI (TS vs Rust).
 *
 * Usage:
 *   TARGET_BIN="node /Users/michaelho/Projects/skills/bin/cli.mjs" node parity/judge.mjs
 *   TARGET_BIN="/Users/michaelho/Projects/skills/rust/target/release/skills" node parity/judge.mjs
 *
 * Exit code 0 iff every test passes.
 */

import assert from 'node:assert/strict';
import { execFileSync, spawn, spawnSync } from 'node:child_process';
import {
  existsSync,
  lstatSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  rmSync,
  writeFileSync,
} from 'node:fs';
import http from 'node:http';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';

const TARGET_BIN = process.env.TARGET_BIN || 'node /Users/michaelho/Projects/skills/bin/cli.mjs';
const EXPECTED_VERSION = JSON.parse(
  readFileSync(new URL('../package.json', import.meta.url), 'utf8')
).version;

function parseTarget(spec) {
  const parts = spec.trim().split(/\s+/);
  return { cmd: parts[0], baseArgs: parts.slice(1) };
}

const target = parseTarget(TARGET_BIN);

function makeEnv(rootDir, extra = {}) {
  const home = join(rootDir, 'home');
  const xdgConfig = join(rootDir, 'xdg-config');
  const xdgState = join(rootDir, 'xdg-state');
  mkdirSync(home, { recursive: true });
  mkdirSync(xdgConfig, { recursive: true });
  mkdirSync(xdgState, { recursive: true });
  return {
    PATH: process.env.PATH || '/usr/bin:/bin:/usr/local/bin:/opt/homebrew/bin',
    HOME: home,
    USERPROFILE: home,
    XDG_CONFIG_HOME: xdgConfig,
    XDG_STATE_HOME: xdgState,
    NO_COLOR: '1',
    DISABLE_TELEMETRY: '1',
    DO_NOT_TRACK: '1',
    // Clear agent-detection env vars so runs behave deterministically regardless of caller harness.
    TERM: 'dumb',
    ...extra,
  };
}

function runCli(args, { cwd, env, timeout = 15000 } = {}) {
  const res = spawnSync(target.cmd, [...target.baseArgs, ...args], {
    cwd,
    env,
    encoding: 'utf8',
    timeout,
    stdio: ['pipe', 'pipe', 'pipe'],
    input: '',
  });
  return {
    status: res.status ?? (res.error ? -1 : 1),
    stdout: res.stdout || '',
    stderr: res.stderr || '',
    combined: `${res.stdout || ''}\n${res.stderr || ''}`,
    error: res.error,
  };
}

function runCliAsync(args, { cwd, env, timeout = 15000 } = {}) {
  return new Promise((resolvePromise) => {
    const child = spawn(target.cmd, [...target.baseArgs, ...args], {
      cwd,
      env,
      stdio: ['pipe', 'pipe', 'pipe'],
    });
    let stdout = '';
    let stderr = '';
    const timer = setTimeout(() => {
      child.kill('SIGKILL');
    }, timeout);
    child.stdout.on('data', (chunk) => { stdout += chunk; });
    child.stderr.on('data', (chunk) => { stderr += chunk; });
    child.stdin.end();
    child.on('close', (code) => {
      clearTimeout(timer);
      resolvePromise({
        status: code ?? -1,
        stdout,
        stderr,
        combined: `${stdout}\n${stderr}`,
      });
    });
    child.on('error', (error) => {
      clearTimeout(timer);
      resolvePromise({ status: -1, stdout, stderr, combined: String(error), error });
    });
  });
}

function stripAnsi(s) {
  return s.replace(/\x1b\[[0-9;]*m/g, '');
}

function withTemp(fn) {
  const dir = mkdtempSync(join(tmpdir(), 'skills-parity-'));
  try {
    return fn(dir);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
}

function writeSkill(dir, name, description, extraFrontmatter = '', extraFiles = {}) {
  mkdirSync(dir, { recursive: true });
  const fm = `---\nname: ${name}\ndescription: ${description}\n${extraFrontmatter}---\n\n# ${name}\n\nBody for ${name}.\n`;
  writeFileSync(join(dir, 'SKILL.md'), fm);
  for (const [rel, content] of Object.entries(extraFiles)) {
    const full = join(dir, rel);
    mkdirSync(resolve(full, '..'), { recursive: true });
    writeFileSync(full, content);
  }
}

function createLocalSkillRepo(baseDir, skills = [{ name: 'alpha', desc: 'Alpha skill' }]) {
  const repoDir = join(baseDir, 'repo');
  mkdirSync(repoDir, { recursive: true });
  for (const s of skills) {
    writeSkill(join(repoDir, 'skills', s.name), s.name, s.desc, s.extraFm || '', s.files || {});
  }
  return repoDir;
}

function initBareGitRepo(baseDir, skillName = 'git-skill', description = 'From bare git repo') {
  const work = join(baseDir, 'git-work');
  const bare = join(baseDir, 'remote.git');
  mkdirSync(work, { recursive: true });
  mkdirSync(bare, { recursive: true });
  writeSkill(join(work, 'skills', skillName), skillName, description, '', {
    'references/guide.md': '# Guide v1\n',
  });
  const gitEnv = {
    ...process.env,
    GIT_AUTHOR_NAME: 'Parity Bot',
    GIT_AUTHOR_EMAIL: 'parity@example.com',
    GIT_COMMITTER_NAME: 'Parity Bot',
    GIT_COMMITTER_EMAIL: 'parity@example.com',
  };
  execFileSync('git', ['init', '--bare', bare], { env: gitEnv, stdio: 'ignore' });
  execFileSync('git', ['init', '-b', 'main', work], { env: gitEnv, stdio: 'ignore' });
  execFileSync('git', ['-C', work, 'add', '.'], { env: gitEnv, stdio: 'ignore' });
  execFileSync('git', ['-C', work, 'commit', '-m', 'init v1'], { env: gitEnv, stdio: 'ignore' });
  execFileSync('git', ['-C', work, 'remote', 'add', 'origin', bare], { env: gitEnv, stdio: 'ignore' });
  execFileSync('git', ['-C', work, 'push', '-u', 'origin', 'main'], { env: gitEnv, stdio: 'ignore' });
  return { work, bare, gitEnv };
}

function startMockServer() {
  return new Promise((resolvePromise) => {
    const server = http.createServer((req, res) => {
      const url = new URL(req.url || '/', 'http://127.0.0.1');
      if (url.pathname === '/api/search') {
        const q = url.searchParams.get('q') || '';
        const owner = url.searchParams.get('owner') || '';
        res.writeHead(200, { 'content-type': 'application/json' });
        const all = [
          { id: 'acme/skills/react-perf', name: 'react-perf', installs: 1234, source: 'acme/skills' },
          { id: 'vercel/skills/deploy-app', name: 'deploy-app', installs: 5678, source: 'vercel/skills' },
        ];
        const filtered = all.filter(
          (item) =>
            (!owner || item.source.toLowerCase().startsWith(`${owner.toLowerCase()}/`)) &&
            (item.name.includes(q.toLowerCase()) || item.source.includes(q.toLowerCase()) || q === 'all')
        );
        res.end(JSON.stringify({ skills: filtered }));
        return;
      }
      if (url.pathname === '/.well-known/skills/index.json') {
        res.writeHead(200, { 'content-type': 'application/json' });
        res.end(
          JSON.stringify({
            skills: [
              {
                name: 'wk-hello',
                description: 'Well-known hello skill',
                files: ['SKILL.md'],
              },
            ],
          })
        );
        return;
      }
      if (url.pathname === '/.well-known/skills/wk-hello/SKILL.md') {
        res.writeHead(200, { 'content-type': 'text/markdown' });
        res.end('---\nname: wk-hello\ndescription: Well-known hello skill\n---\n\n# wk-hello\n');
        return;
      }
      res.writeHead(404, { 'content-type': 'application/json' });
      res.end(JSON.stringify({ error: 'not found' }));
    });
    server.listen(0, '127.0.0.1', () => {
      const addr = server.address();
      resolvePromise({ server, baseUrl: `http://127.0.0.1:${addr.port}` });
    });
  });
}

const tests = [
  ['01. --version outputs exact semver', () => {
    withTemp((dir) => {
      const r = runCli(['--version'], { cwd: dir, env: makeEnv(dir) });
      assert.equal(r.status, 0, r.combined);
      assert.equal(r.stdout.trim(), EXPECTED_VERSION);
    });
  }],

  ['02. -v outputs exact semver', () => {
    withTemp((dir) => {
      const r = runCli(['-v'], { cwd: dir, env: makeEnv(dir) });
      assert.equal(r.status, 0, r.combined);
      assert.equal(r.stdout.trim(), EXPECTED_VERSION);
    });
  }],

  ['03. --help exits 0 and lists core commands', () => {
    withTemp((dir) => {
      const r = runCli(['--help'], { cwd: dir, env: makeEnv(dir) });
      assert.equal(r.status, 0, r.combined);
      const out = stripAnsi(r.stdout);
      for (const kw of ['Usage:', 'add', 'remove', 'list', 'find', 'update', 'migrate', 'install', 'init', 'sync', 'config', 'use']) {
        assert.ok(out.includes(kw), `missing "${kw}" in --help`);
      }
    });
  }],

  ['04. -h exits 0 and matches --help', () => {
    withTemp((dir) => {
      const env = makeEnv(dir);
      const h1 = runCli(['--help'], { cwd: dir, env });
      const h2 = runCli(['-h'], { cwd: dir, env });
      assert.equal(h2.status, 0);
      assert.equal(stripAnsi(h2.stdout), stripAnsi(h1.stdout));
    });
  }],

  ['05. no args exits 0 (banner when not in agent)', () => {
    withTemp((dir) => {
      const r = runCli([], { cwd: dir, env: makeEnv(dir) });
      assert.equal(r.status, 0, r.combined);
    });
  }],

  ['06. unknown command exits non-zero', () => {
    withTemp((dir) => {
      const r = runCli(['does-not-exist-cmd'], { cwd: dir, env: makeEnv(dir) });
      assert.notEqual(r.status, 0, 'expected non-zero exit for unknown command');
    });
  }],

  ['07. init creates valid SKILL.md in named directory', () => {
    withTemp((dir) => {
      const r = runCli(['init', 'my-test-skill'], { cwd: dir, env: makeEnv(dir) });
      assert.equal(r.status, 0, r.combined);
      const skillFile = join(dir, 'my-test-skill', 'SKILL.md');
      assert.ok(existsSync(skillFile), 'expected my-test-skill/SKILL.md');
      const content = readFileSync(skillFile, 'utf8');
      assert.ok(content.includes('name: my-test-skill'), content);
      assert.ok(content.includes('description:'), content);
    });
  }],

  ['08. init is idempotent if SKILL.md already exists', () => {
    withTemp((dir) => {
      const env = makeEnv(dir);
      const skillDir = join(dir, 'existing');
      mkdirSync(skillDir, { recursive: true });
      writeFileSync(join(skillDir, 'SKILL.md'), 'CUSTOM CONTENT');
      const r = runCli(['init', 'existing'], { cwd: dir, env });
      assert.equal(r.status, 0, r.combined);
      assert.equal(readFileSync(join(skillDir, 'SKILL.md'), 'utf8'), 'CUSTOM CONTENT');
    });
  }],

  ['09. add local repo with --list discovers skills without installing', () => {
    withTemp((dir) => {
      const repo = createLocalSkillRepo(dir, [
        { name: 'alpha', desc: 'Alpha skill desc' },
        { name: 'beta', desc: 'Beta skill desc' },
      ]);
      const ws = join(dir, 'ws');
      mkdirSync(ws, { recursive: true });
      const r = runCli(['add', repo, '--list'], { cwd: ws, env: makeEnv(dir) });
      assert.equal(r.status, 0, r.combined);
      const out = stripAnsi(r.stdout);
      assert.ok(out.includes('alpha') && out.includes('beta'), out);
      assert.ok(!existsSync(join(ws, '.agents')), 'should not install during --list');
    });
  }],

  ['10. add local repo with -a cursor -y installs canonically and writes v2 skills-lock.json', () => {
    withTemp((dir) => {
      const repo = createLocalSkillRepo(dir, [
        { name: 'alpha', desc: 'Alpha skill', files: { 'references/note.md': 'hello\r\nworld\r\n' } },
      ]);
      const ws = join(dir, 'ws');
      mkdirSync(ws, { recursive: true });
      const r = runCli(['add', repo, '-a', 'cursor', '-y'], { cwd: ws, env: makeEnv(dir) });
      assert.equal(r.status, 0, r.combined);
      assert.ok(existsSync(join(ws, '.agents', 'skills', 'alpha', 'SKILL.md')));
      assert.ok(existsSync(join(ws, '.agents', 'skills', 'alpha', 'references', 'note.md')));
      const lock = JSON.parse(readFileSync(join(ws, 'skills-lock.json'), 'utf8'));
      assert.equal(lock.version, 2);
      assert.ok(lock.skills.alpha, 'missing alpha in skills-lock.json');
      assert.equal(lock.skills.alpha.sourceType, 'local');
      assert.match(lock.skills.alpha.computedHash, /^[0-9a-f]{64}$/);
    });
  }],

  ['11. add local repo with -a claude-code -y installs into .claude/skills', () => {
    withTemp((dir) => {
      const repo = createLocalSkillRepo(dir, [{ name: 'alpha', desc: 'Alpha skill' }]);
      const ws = join(dir, 'ws');
      mkdirSync(ws, { recursive: true });
      const r = runCli(['add', repo, '-a', 'claude-code', '-y'], { cwd: ws, env: makeEnv(dir) });
      assert.equal(r.status, 0, r.combined);
      const claudeEntry = join(ws, '.claude', 'skills', 'alpha');
      assert.ok(existsSync(join(claudeEntry, 'SKILL.md')), 'expected .claude/skills/alpha/SKILL.md');
    });
  }],

  ['12. add local repo with --copy -a claude-code -y copies files instead of symlink', () => {
    withTemp((dir) => {
      const repo = createLocalSkillRepo(dir, [{ name: 'alpha', desc: 'Alpha skill' }]);
      const ws = join(dir, 'ws');
      mkdirSync(ws, { recursive: true });
      const r = runCli(['add', repo, '--copy', '-a', 'claude-code', '-y'], {
        cwd: ws,
        env: makeEnv(dir),
      });
      assert.equal(r.status, 0, r.combined);
      const claudeEntry = join(ws, '.claude', 'skills', 'alpha');
      assert.ok(existsSync(join(claudeEntry, 'SKILL.md')));
      assert.equal(lstatSync(claudeEntry).isSymbolicLink(), false, 'expected copy, not symlink');
    });
  }],

  ['13. add local repo with -s filters multi-skill repository', () => {
    withTemp((dir) => {
      const repo = createLocalSkillRepo(dir, [
        { name: 'alpha', desc: 'Alpha' },
        { name: 'beta', desc: 'Beta' },
      ]);
      const ws = join(dir, 'ws');
      mkdirSync(ws, { recursive: true });
      const r = runCli(['add', repo, '-s', 'beta', '-a', 'cursor', '-y'], {
        cwd: ws,
        env: makeEnv(dir),
      });
      assert.equal(r.status, 0, r.combined);
      assert.ok(existsSync(join(ws, '.agents', 'skills', 'beta', 'SKILL.md')));
      assert.ok(!existsSync(join(ws, '.agents', 'skills', 'alpha')));
    });
  }],

  ['14. add --json -y emits valid JSON stdout', () => {
    withTemp((dir) => {
      const repo = createLocalSkillRepo(dir, [{ name: 'alpha', desc: 'Alpha' }]);
      const ws = join(dir, 'ws');
      mkdirSync(ws, { recursive: true });
      const r = runCli(['add', repo, '-a', 'cursor', '-y', '--json'], {
        cwd: ws,
        env: makeEnv(dir),
      });
      assert.equal(r.status, 0, r.combined);
      const parsed = JSON.parse(r.stdout);
      assert.ok(Array.isArray(parsed) && parsed.length === 1, r.stdout);
      assert.equal(parsed[0].name, 'alpha');
      assert.equal(parsed[0].status, 'installed');
    });
  }],

  ['15. add -g -a cursor -y installs into global HOME and writes v3 lockfile', () => {
    withTemp((dir) => {
      const repo = createLocalSkillRepo(dir, [{ name: 'glob-skill', desc: 'Global skill' }]);
      const ws = join(dir, 'ws');
      mkdirSync(ws, { recursive: true });
      const env = makeEnv(dir);
      const r = runCli(['add', repo, '-g', '-a', 'cursor', '-y'], { cwd: ws, env });
      assert.equal(r.status, 0, r.combined);
      assert.ok(existsSync(join(env.HOME, '.agents', 'skills', 'glob-skill', 'SKILL.md')));
      const lockPath = join(env.XDG_STATE_HOME, 'skills', '.skill-lock.json');
      assert.ok(existsSync(lockPath), `expected global lockfile at ${lockPath}`);
      const lock = JSON.parse(readFileSync(lockPath, 'utf8'));
      assert.equal(lock.version, 3);
      assert.ok(lock.skills['glob-skill']);
    });
  }],

  ['16. add from local bare git repo installs and records git sourceType', () => {
    withTemp((dir) => {
      const { bare } = initBareGitRepo(dir, 'git-skill', 'Git skill');
      const ws = join(dir, 'ws');
      mkdirSync(ws, { recursive: true });
      const r = runCli(['add', `file://${bare}`, '-a', 'cursor', '-y'], {
        cwd: ws,
        env: makeEnv(dir),
      });
      assert.equal(r.status, 0, r.combined);
      assert.ok(existsSync(join(ws, '.agents', 'skills', 'git-skill', 'SKILL.md')));
      const lock = JSON.parse(readFileSync(join(ws, 'skills-lock.json'), 'utf8'));
      assert.ok(lock.skills['git-skill']);
      assert.equal(lock.skills['git-skill'].sourceType, 'git');
    });
  }],

  ['17. add invalid source / missing SKILL.md fails with non-zero exit', () => {
    withTemp((dir) => {
      const empty = join(dir, 'empty-dir');
      mkdirSync(empty, { recursive: true });
      const ws = join(dir, 'ws');
      mkdirSync(ws, { recursive: true });
      const r = runCli(['add', empty, '-a', 'cursor', '-y'], { cwd: ws, env: makeEnv(dir) });
      assert.notEqual(r.status, 0, 'expected non-zero exit when no skills exist');
    });
  }],

  ['18. add --rename installs skill under safe new name and rejects traversal', () => {
    withTemp((dir) => {
      const repo = createLocalSkillRepo(dir, [{ name: 'alpha', desc: 'Alpha' }]);
      const ws = join(dir, 'ws');
      mkdirSync(ws, { recursive: true });
      const env = makeEnv(dir);
      const ok = runCli(['add', repo, '--rename', 'renamed-alpha', '-a', 'cursor', '-y'], {
        cwd: ws,
        env,
      });
      assert.equal(ok.status, 0, ok.combined);
      assert.ok(existsSync(join(ws, '.agents', 'skills', 'renamed-alpha', 'SKILL.md')));
      const bad = runCli(['add', repo, '--rename', '../escape', '-a', 'cursor', '-y'], {
        cwd: ws,
        env,
      });
      assert.notEqual(bad.status, 0, 'expected path traversal rename to fail');
    });
  }],

  ['19. list --json returns exact schema for project skills', () => {
    withTemp((dir) => {
      const repo = createLocalSkillRepo(dir, [{ name: 'alpha', desc: 'Alpha' }]);
      const ws = join(dir, 'ws');
      mkdirSync(ws, { recursive: true });
      const env = makeEnv(dir);
      assert.equal(runCli(['add', repo, '-a', 'cursor', '-a', 'claude-code', '-y'], { cwd: ws, env }).status, 0);
      const r = runCli(['list', '--json'], { cwd: ws, env });
      assert.equal(r.status, 0, r.combined);
      const rows = JSON.parse(r.stdout);
      assert.equal(rows.length, 1);
      assert.equal(rows[0].name, 'alpha');
      assert.equal(rows[0].scope, 'project');
      assert.equal(rows[0].sourceType, 'local');
      assert.equal(rows[0].status, 'tracked');
      assert.ok(Array.isArray(rows[0].agents));
      assert.ok(Array.isArray(rows[0].agentIds));
      assert.ok(rows[0].agentIds.includes('claude-code'), JSON.stringify(rows[0]));

      const ls = runCli(['ls', '-a', 'aider-desk', '--json'], { cwd: ws, env });
      assert.equal(ls.status, 0, ls.combined);
      assert.deepEqual(JSON.parse(ls.stdout), []);
    });
  }],

  ['20. remove -y --json deletes skill files and lockfile entry', () => {
    withTemp((dir) => {
      const repo = createLocalSkillRepo(dir, [
        { name: 'alpha', desc: 'Alpha' },
        { name: 'beta', desc: 'Beta' },
      ]);
      const ws = join(dir, 'ws');
      mkdirSync(ws, { recursive: true });
      const env = makeEnv(dir);
      assert.equal(runCli(['add', repo, '-a', 'cursor', '-y'], { cwd: ws, env }).status, 0);
      const rm = runCli(['rm', 'alpha', '-y', '--json'], { cwd: ws, env });
      assert.equal(rm.status, 0, rm.combined);
      const payload = JSON.parse(rm.stdout);
      assert.ok(payload, rm.stdout);
      assert.ok(!existsSync(join(ws, '.agents', 'skills', 'alpha')));
      assert.ok(existsSync(join(ws, '.agents', 'skills', 'beta')));
      const lock = JSON.parse(readFileSync(join(ws, 'skills-lock.json'), 'utf8'));
      assert.equal(lock.skills.alpha, undefined);
      assert.ok(lock.skills.beta);
    });
  }],

  ['21. install restores missing skill from skills-lock.json', () => {
    withTemp((dir) => {
      const repo = createLocalSkillRepo(dir, [{ name: 'restore-me', desc: 'Restore test' }]);
      const ws = join(dir, 'ws');
      mkdirSync(ws, { recursive: true });
      const env = makeEnv(dir);
      assert.equal(runCli(['add', repo, '-a', 'cursor', '-y'], { cwd: ws, env }).status, 0);
      rmSync(join(ws, '.agents'), { recursive: true, force: true });
      const r = runCli(['install', '-a', 'cursor'], { cwd: ws, env });
      assert.equal(r.status, 0, r.combined);
      assert.ok(existsSync(join(ws, '.agents', 'skills', 'restore-me', 'SKILL.md')));
    });
  }],

  ['22. migrate --dry-run and migrate -y move legacy .windsurf/skills into .agents/skills', () => {
    withTemp((dir) => {
      const ws = join(dir, 'ws');
      writeSkill(join(ws, '.windsurf', 'skills', 'legacy-one'), 'legacy-one', 'Legacy skill');
      const env = makeEnv(dir);
      const dry = runCli(['migrate', '--dry-run', '--all', '--json'], { cwd: ws, env });
      assert.equal(dry.status, 0, dry.combined);
      assert.ok(!existsSync(join(ws, '.agents', 'skills', 'legacy-one')), 'dry-run must not move files');

      const real = runCli(['migrate', '--all', '-y'], { cwd: ws, env });
      assert.equal(real.status, 0, real.combined);
      assert.ok(existsSync(join(ws, '.agents', 'skills', 'legacy-one', 'SKILL.md')));
    });
  }],

  ['23. config set/get/unset/list/validate works on local YAML config', () => {
    withTemp((dir) => {
      const ws = join(dir, 'ws');
      mkdirSync(ws, { recursive: true });
      const env = makeEnv(dir);
      const s = runCli(['config', 'set', 'mode', 'copy'], { cwd: ws, env });
      assert.equal(s.status, 0, s.combined);
      const g = runCli(['config', 'get', 'mode'], { cwd: ws, env });
      assert.equal(g.status, 0, g.combined);
      assert.equal(stripAnsi(g.stdout).trim(), 'copy');
      const l = runCli(['config', 'list', '--json'], { cwd: ws, env });
      assert.equal(l.status, 0, l.combined);
      assert.ok(l.stdout.includes('copy'));
      const v = runCli(['config', 'validate'], { cwd: ws, env });
      assert.equal(v.status, 0, v.combined);
      const u = runCli(['config', 'unset', 'mode'], { cwd: ws, env });
      assert.equal(u.status, 0, u.combined);

      writeFileSync(join(ws, 'skills.config.yaml'), 'mode: [invalid\n');
      const bad = runCli(['config', 'validate'], { cwd: ws, env });
      assert.notEqual(bad.status, 0, 'expected invalid YAML to fail validate');
    });
  }],

  ['24. sync -y discovers and links skills from node_modules package', () => {
    withTemp((dir) => {
      const ws = join(dir, 'ws');
      mkdirSync(ws, { recursive: true });
      const pkgDir = join(ws, 'node_modules', 'demo-pkg');
      mkdirSync(pkgDir, { recursive: true });
      writeFileSync(
        join(pkgDir, 'package.json'),
        JSON.stringify({ name: 'demo-pkg', version: '1.0.0' }, null, 2)
      );
      writeSkill(join(pkgDir, 'skills', 'pkg-skill'), 'pkg-skill', 'From node_modules');
      writeFileSync(
        join(ws, 'package.json'),
        JSON.stringify({ name: 'ws-app', version: '1.0.0', dependencies: { 'demo-pkg': '1.0.0' } }, null, 2)
      );
      const r = runCli(['sync', '-y', '-a', 'cursor'], { cwd: ws, env: makeEnv(dir) });
      assert.equal(r.status, 0, r.combined);
      assert.ok(existsSync(join(ws, '.agents', 'skills', 'pkg-skill', 'SKILL.md')));
    });
  }],

  ['25. find queries SKILLS_API_URL mock server', async () => {
    const { server, baseUrl } = await startMockServer();
    try {
      const dir = mkdtempSync(join(tmpdir(), 'skills-parity-'));
      try {
        const env = makeEnv(dir, { SKILLS_API_URL: baseUrl });
        const r = await runCliAsync(['find', 'react'], { cwd: dir, env });
        assert.equal(r.status, 0, r.combined);
        const out = stripAnsi(r.stdout);
        assert.ok(out.includes('react-perf'), out);
        assert.ok(out.includes('acme/skills'), out);
      } finally {
        rmSync(dir, { recursive: true, force: true });
      }
    } finally {
      server.close();
    }
  }],

  ['26. update pulls new commit from local bare git repo', () => {
    withTemp((dir) => {
      const { work, bare, gitEnv } = initBareGitRepo(dir, 'git-skill', 'Git skill v1');
      const ws = join(dir, 'ws');
      mkdirSync(ws, { recursive: true });
      const env = makeEnv(dir);
      assert.equal(
        runCli(['add', `file://${bare}`, '-a', 'cursor', '-y'], { cwd: ws, env }).status,
        0
      );
      // Push v2 commit
      writeFileSync(join(work, 'skills', 'git-skill', 'references', 'guide.md'), '# Guide v2\n');
      execFileSync('git', ['-C', work, 'add', '.'], { env: gitEnv, stdio: 'ignore' });
      execFileSync('git', ['-C', work, 'commit', '-m', 'update v2'], { env: gitEnv, stdio: 'ignore' });
      execFileSync('git', ['-C', work, 'push', 'origin', 'main'], { env: gitEnv, stdio: 'ignore' });

      const upd = runCli(['update', '-p', '-y'], { cwd: ws, env });
      assert.equal(upd.status, 0, upd.combined);
      const guide = readFileSync(
        join(ws, '.agents', 'skills', 'git-skill', 'references', 'guide.md'),
        'utf8'
      );
      assert.ok(guide.includes('v2'), `expected v2 after update, got: ${guide}`);
    });
  }],

  ['27. use prints prompt for local skill without installing', () => {
    withTemp((dir) => {
      const repo = createLocalSkillRepo(dir, [{ name: 'alpha', desc: 'Alpha use test' }]);
      const ws = join(dir, 'ws');
      mkdirSync(ws, { recursive: true });
      const r = runCli(['use', repo, '-s', 'alpha'], { cwd: ws, env: makeEnv(dir) });
      assert.equal(r.status, 0, r.combined);
      const out = stripAnsi(r.stdout);
      assert.ok(out.includes('alpha') || out.includes('Body for alpha'), out);
      assert.ok(!existsSync(join(ws, '.agents', 'skills', 'alpha')), 'use must not install');
    });
  }],

  ['28. frontmatter CRLF + trailing delimiter whitespace works during add', () => {
    withTemp((dir) => {
      const skillDir = join(dir, 'repo', 'skills', 'crlf-skill');
      mkdirSync(skillDir, { recursive: true });
      writeFileSync(
        join(skillDir, 'SKILL.md'),
        '---  \r\nname: crlf-skill\r\ndescription: CRLF test skill\r\n---   \r\n\r\n# CRLF\r\n'
      );
      const ws = join(dir, 'ws');
      mkdirSync(ws, { recursive: true });
      const r = runCli(['add', join(dir, 'repo'), '-a', 'cursor', '-y'], {
        cwd: ws,
        env: makeEnv(dir),
      });
      assert.equal(r.status, 0, r.combined);
      assert.ok(existsSync(join(ws, '.agents', 'skills', 'crlf-skill', 'SKILL.md')));
    });
  }],

  ['29. unknown CLI option fails with non-zero exit', () => {
    withTemp((dir) => {
      const r = runCli(['list', '--definitely-unknown-flag'], { cwd: dir, env: makeEnv(dir) });
      assert.notEqual(r.status, 0, 'expected non-zero exit for unknown flag');
    });
  }],

  ['30. add from local well-known HTTP server installs skill', async () => {
    const { server, baseUrl } = await startMockServer();
    try {
      const dir = mkdtempSync(join(tmpdir(), 'skills-parity-'));
      try {
        const ws = join(dir, 'ws');
        mkdirSync(ws, { recursive: true });
        const env = makeEnv(dir);
        const r = await runCliAsync(['add', baseUrl, '-a', 'cursor', '-y'], { cwd: ws, env });
        assert.equal(r.status, 0, r.combined);
        assert.ok(existsSync(join(ws, '.agents', 'skills', 'wk-hello', 'SKILL.md')));
      } finally {
        rmSync(dir, { recursive: true, force: true });
      }
    } finally {
      server.close();
    }
  }],
];

async function main() {
  console.log(`Parity Judge running ${tests.length} tests against: ${TARGET_BIN}`);
  let passed = 0;
  let failed = 0;
  const failures = [];
  for (const [name, fn] of tests) {
    try {
      await fn();
      passed++;
      console.log(`  PASS  ${name}`);
    } catch (err) {
      failed++;
      const msg = err && err.message ? err.message : String(err);
      failures.push({ name, msg });
      console.log(`  FAIL  ${name}\n        ${msg.split('\n')[0]}`);
    }
  }
  console.log(`\nSummary: ${passed}/${tests.length} passed, ${failed} failed.`);
  if (failed > 0) {
    process.exitCode = 1;
  }
}

main();
