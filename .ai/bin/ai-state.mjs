#!/usr/bin/env node
import fs from 'node:fs';
import path from 'node:path';
import url from 'node:url';
import { execFileSync, execSync, spawnSync } from 'node:child_process';

function fail(msg, code = 2) {
  process.stderr.write('ai-state: ' + msg + '\n');
  process.exit(code);
}

function findRoot() {
  try {
    const here = path.dirname(url.fileURLToPath(import.meta.url));
    const candidate = path.resolve(here, '..', '..');
    if (fs.existsSync(path.join(candidate, '.git')) || fs.existsSync(path.join(candidate, '.ai'))) {
      return candidate;
    }
  } catch {
    // fall through to git
  }
  try {
    const out = execSync('git rev-parse --show-toplevel', { encoding: 'utf8', stdio: ['ignore', 'pipe', 'ignore'] });
    return out.trim();
  } catch {
    fail('no se pudo determinar la raiz del repo (ni por import.meta.url ni por git)', 2);
  }
}

const ROOT = findRoot();
const AI = path.join(ROOT, '.ai');

function tryGit(args, opts = {}) {
  try {
    const stdout = execFileSync('git', args, { cwd: ROOT, encoding: 'utf8', stdio: ['ignore', 'pipe', 'pipe'], ...opts });
    return { ok: true, stdout: stdout ?? '', stderr: '' };
  } catch (e) {
    return { ok: false, stdout: e.stdout ? String(e.stdout) : '', stderr: e.stderr ? String(e.stderr) : String(e.message) };
  }
}

function git(args) {
  const r = tryGit(args);
  if (!r.ok) fail('git ' + args.join(' ') + ' failed: ' + r.stderr.trim(), 2);
  return r.stdout;
}

function readText(p) {
  return fs.readFileSync(p, 'utf8');
}

function writeText(p, s) {
  fs.writeFileSync(p, s, 'utf8');
}

function parseArgs(argv) {
  const opts = { _: [] };
  for (let i = 0; i < argv.length; i++) {
    const a = argv[i];
    if (a === '-m' || a === '--message') { opts.message = argv[++i]; }
    else if (a === '--next') { opts.next = argv[++i]; }
    else if (a === '--harness') { opts.harness = argv[++i]; }
    else if (a === '--dry') { opts.dry = true; }
    else if (a === '--force') { opts.force = true; }
    else if (a.startsWith('--')) {
      const key = a.slice(2);
      const nxt = argv[i + 1];
      if (nxt !== undefined && !nxt.startsWith('-')) { opts[key] = nxt; i++; }
      else { opts[key] = true; }
    } else if (a.startsWith('-')) {
      opts._.push(a);
    } else {
      opts._.push(a);
    }
  }
  return opts;
}

function detectHarness(opts) {
  if (opts && opts.harness) return opts.harness;
  if (process.env.AI_HARNESS) return process.env.AI_HARNESS;
  if (process.env.CLAUDECODE || process.env.CLAUDE_CODE_ENTRYPOINT) return 'claude-code';
  if (process.env.GEMINI_CLI) return 'gemini-cli';
  if (process.env.OPENCODE || process.env.OPENCODE_SESSION_ID) return 'opencode';
  if (Object.keys(process.env).some((k) => k.startsWith('DSH_'))) return 'deepseek';
  return 'unknown';
}

function isoNow() {
  return new Date().toISOString();
}

function readState() {
  const p = path.join(AI, 'state.json');
  if (!fs.existsSync(p)) fail('falta ' + path.relative(ROOT, p) + '; crea la capa de estado primero', 2);
  let obj;
  try {
    obj = JSON.parse(fs.readFileSync(p, 'utf8'));
  } catch (e) {
    fail('state.json invalido: ' + e.message, 2);
  }
  return { path: p, obj };
}

const STATE_MD = path.join(AI, 'STATE.md');
const HEADER_RE = /<!-- lastCommit: (\S+) \| lastHarness: (\S+) \| updatedAt: (\S+) -->/;

function readStateHeader() {
  if (!fs.existsSync(STATE_MD)) fail('falta .ai/STATE.md', 2);
  const txt = fs.readFileSync(STATE_MD, 'utf8');
  const m = txt.match(HEADER_RE);
  if (!m) fail('cabecera de STATE.md no encontrada (<!-- lastCommit: ... -->)', 2);
  return { text: txt, match: m, lastCommit: m[1], lastHarness: m[2], updatedAt: m[3] };
}

function porcelainPath(line) {
  let p = line.length >= 3 ? line.slice(3) : line;
  if (p.includes(' -> ')) p = p.split(' -> ').pop();
  p = p.trim();
  if (p.startsWith('"') && p.endsWith('"') && p.length >= 2) p = p.slice(1, -1);
  return p;
}
function isContinuityPath(line) {
  const p = porcelainPath(line).replace(/\\/g, '/');
  return p === '.ai' || p.startsWith('.ai/');
}

function cmdStatus() {
  const { obj: state } = readState();
  const hdr = readStateHeader();
  const headShort = git(['rev-parse', '--short', 'HEAD']).trim();
  const branch = (git(['branch', '--show-current']).trim() || git(['symbolic-ref', '--short', 'HEAD']).trim() || 'detached');
  const porcRaw = git(['status', '--porcelain']);
  const allDirty = porcRaw.split(/\r?\n/).filter((l) => l.trim() !== '');
  // El propio .ai/ cambia en cada checkpoint: no cuenta como trabajo sin registrar.
  const dirtyLines = allDirty.filter((l) => !isContinuityPath(l));
  const continuityDirty = allDirty.length - dirtyLines.length;
  const inFlight = Array.isArray(state.inFlight) ? state.inFlight : [];
  let recorded = 0;
  let unrecorded = 0;
  for (const line of dirtyLines) {
    const p = porcelainPath(line);
    const isRecorded = inFlight.some((e) => typeof e === 'string' && e.includes(p));
    if (isRecorded) recorded++;
    else unrecorded++;
  }

  let commitsSince = null;
  let unknownCommit = false;
  const rev = tryGit(['rev-list', '--count', hdr.lastCommit + '..HEAD']);
  if (!rev.ok) unknownCommit = true;
  else commitsSince = parseInt(rev.stdout.trim(), 10);

  const lockPath = path.join(AI, 'SESSION.lock');
  let locked = false;
  let lockInfo = null;
  if (fs.existsSync(lockPath)) {
    try {
      lockInfo = JSON.parse(fs.readFileSync(lockPath, 'utf8'));
    } catch (e) {
      fail('SESSION.lock invalido: ' + e.message, 2);
    }
    const started = new Date(lockInfo.startedAt).getTime();
    if (Number.isNaN(started)) fail('SESSION.lock.startedAt invalido', 2);
    const ageMs = Date.now() - started;
    if (ageMs < 30 * 60 * 1000 && lockInfo.pid !== process.pid && isPidAlive(lockInfo.pid)) locked = true;
  }

  process.stdout.write('STATE header: lastCommit=' + hdr.lastCommit + ' | lastHarness=' + hdr.lastHarness + ' | updatedAt=' + hdr.updatedAt + '\n');
  process.stdout.write('Branch: ' + branch + '  HEAD: ' + headShort + '\n');
  if (unknownCommit) process.stdout.write('Commits since lastCommit: UNKNOWN (commit no existe en el repo)\n');
  else process.stdout.write('Commits since lastCommit: ' + commitsSince + '\n');
  process.stdout.write('Dirty files: total=' + dirtyLines.length + ' recorded=' + recorded + ' unrecorded=' + unrecorded + (continuityDirty > 0 ? ' (+' + continuityDirty + ' en .ai/)' : '') + '\n');
  const blockers = Array.isArray(state.blockers) ? state.blockers : [];
  process.stdout.write('Blockers: ' + (blockers.length ? blockers.join(' | ') : '(ninguno)') + '\n');
  process.stdout.write('Next step: ' + (state.nextStep ?? '(sin definir)') + '\n');

  let verdict = 'OK';
  if (locked) verdict = 'LOCKED';
  else if (unknownCommit) verdict = 'STALE_UNKNOWN';
  else if (commitsSince > 0) verdict = 'STALE';
  else if (unrecorded > 0) verdict = 'DIRTY_UNRECORDED';

  process.stdout.write('VERDICT: ' + verdict + '\n');

  if (verdict === 'LOCKED') process.exit(3);
  if (verdict === 'OK') process.exit(0);
  process.exit(1);
}
function updateStateJson(fields) {
  const { path: p, obj } = readState();
  for (const [k, v] of Object.entries(fields)) obj[k] = v;
  writeText(p, JSON.stringify(obj, null, 2) + '\n');
}

function sessionFilePath(harness) {
  const now = new Date();
  const pad = (n) => String(n).padStart(2, '0');
  const stamp = now.getUTCFullYear() + '-' + pad(now.getUTCMonth() + 1) + '-' + pad(now.getUTCDate()) + 'T' + pad(now.getUTCHours()) + '-' + pad(now.getUTCMinutes());
  return path.join(AI, 'sessions', stamp + '_' + harness + '.md');
}

function appendSession(harness, message, iso) {
  const fp = sessionFilePath(harness);
  const header = '# ' + iso + ' \u2014 ' + harness;
  let content = '';
  if (fs.existsSync(fp)) {
    const existing = fs.readFileSync(fp, 'utf8');
    if (existing.includes(header)) {
      content = existing.endsWith('\n') ? existing : existing + '\n';
      content += '- ' + message + '\n';
    } else {
      content = existing.endsWith('\n') ? existing : existing + '\n';
      content += '\n' + header + '\n\n- ' + message + '\n';
    }
  } else {
    fs.mkdirSync(path.dirname(fp), { recursive: true });
    content = header + '\n\n- ' + message + '\n';
  }
  writeText(fp, content);
  return fp;
}

function rewriteStateHeader(fields) {
  const txt = readText(STATE_MD);
  const newHeader = '<!-- lastCommit: ' + fields.lastCommit + ' | lastHarness: ' + fields.lastHarness + ' | updatedAt: ' + fields.updatedAt + ' -->';
  const out = txt.replace(HEADER_RE, newHeader);
  if (out === txt && !HEADER_RE.test(txt)) fail('cabecera de STATE.md no encontrada', 2);
  writeText(STATE_MD, out);
}

function cmdCheckpoint(opts) {
  const message = (opts.message || '').trim();
  if (!message) fail('checkpoint requiere -m "mensaje" no vacio', 2);
  const harness = detectHarness(opts);
  const headShort = git(['rev-parse', '--short', 'HEAD']).trim();
  const branch = (git(['branch', '--show-current']).trim() || git(['symbolic-ref', '--short', 'HEAD']).trim() || 'detached');
  const porcRaw = git(['status', '--porcelain']);
  const dirtyFiles = porcRaw.split(/\r?\n/).filter((l) => l.trim() !== '').filter((l) => !isContinuityPath(l));
  const updatedAt = isoNow();
  updateStateJson({ lastCommit: headShort, branch: branch, lastHarness: harness, updatedAt: updatedAt, dirtyFiles: dirtyFiles });
  appendSession(harness, message, updatedAt);
  rewriteStateHeader({ lastCommit: headShort, lastHarness: harness, updatedAt: updatedAt });
  process.stdout.write('checkpoint: ' + headShort + ' ' + branch + ' ' + harness + ' ' + updatedAt + ' (' + dirtyFiles.length + ' dirty)\n');
}

function cmdHandoff(opts) {
  const raw = opts.next;
  if (!raw || !String(raw).trim()) fail('handoff requiere --next "a; b; c"', 2);
  const items = String(raw).split(/[;\n]/).map((s) => s.trim()).filter(Boolean);
  if (items.length === 0) fail('handoff: lista vacia', 2);
  if (!fs.existsSync(STATE_MD)) fail('falta .ai/STATE.md', 2);
  const txt = readText(STATE_MD);
  const headingRe = /^## SIGUIENTE PASO\b.*$/m;
  const m = txt.match(headingRe);
  if (!m) fail('seccion "## SIGUIENTE PASO" no encontrada en STATE.md', 2);
  const start = m.index;
  const afterHeading = start + m[0].length;
  const rest = txt.slice(afterHeading);
  const nextIdx = rest.search(/\n## /);
  const end = nextIdx === -1 ? txt.length : afterHeading + nextIdx;
  const list = items.map((it, i) => (i + 1) + '. ' + it).join('\n');
  const newSection = m[0] + '\n' + list + '\n';
  const out = txt.slice(0, start) + newSection + txt.slice(end);
  writeText(STATE_MD, out);

  const first = items[0];
  cmdCheckpoint({ message: 'handoff: ' + first, harness: opts.harness });
}
function extractVerifyBlock(text) {
  const verifyIdx = text.search(/^## Verify\b/m);
  if (verifyIdx === -1) return null;
  const after = text.slice(verifyIdx);
  const fenceMatch = after.match(new RegExp('```(?:bash)?\\s*\\n([\\s\\S]*?)```'));
  if (!fenceMatch) return null;
  const lines = fenceMatch[1].split(/\r?\n/).map((l) => l.trim()).filter((l) => l && !l.startsWith('#'));
  return lines;
}

function cmdCheck(opts) {
  const hdr = readStateHeader();
  const lines = extractVerifyBlock(hdr.text);
  if (!lines) fail('bloque ```bash tras "## Verify" no encontrado en STATE.md', 2);
  if (opts.dry) {
    for (const c of lines) process.stdout.write(c + '\n');
    return;
  }
  let anyFail = false;
  for (const c of lines) {
    process.stdout.write('$ ' + c + '\n');
    const res = spawnSync(c, { shell: true, stdio: 'inherit' });
    const code = res.status === null ? 1 : res.status;
    if (code === 0) process.stdout.write('PASS\n');
    else { process.stdout.write('FAIL (exit ' + code + ')\n'); anyFail = true; }
  }
  if (anyFail) process.exit(1);
}

function isPidAlive(pid) {
  if (!Number.isInteger(pid) || pid <= 0) return false;
  try {
    process.kill(pid, 0);
    return true;
  } catch (e) {
    return e.code === 'EPERM';
  }
}

function cmdLock(opts) {
  const harness = detectHarness(opts);
  const lockPath = path.join(AI, 'SESSION.lock');
  if (fs.existsSync(lockPath)) {
    let existing;
    try {
      existing = JSON.parse(fs.readFileSync(lockPath, 'utf8'));
    } catch (e) {
      fail('SESSION.lock invalido: ' + e.message, 2);
    }
    const started = new Date(existing.startedAt).getTime();
    if (Number.isNaN(started)) fail('SESSION.lock.startedAt invalido', 2);
    const ageMs = Date.now() - started;
    const alive = isPidAlive(existing.pid);
    if (existing.pid !== process.pid && alive && ageMs < 30 * 60 * 1000) {
      fail('lock activo por pid ' + existing.pid + ' (harness ' + existing.harness + ')', 3);
    }
    if (alive && ageMs >= 30 * 60 * 1000) {
      process.stderr.write('ai-state: robando lock viejo (pid ' + existing.pid + ', ' + Math.round(ageMs / 60000) + ' min)\n');
    }
  }
  const lock = { harness: harness, pid: process.pid, startedAt: isoNow() };
  fs.writeFileSync(lockPath, JSON.stringify(lock, null, 2) + '\n', 'utf8');
  process.stdout.write('lock: ' + harness + ' pid ' + process.pid + '\n');
}

function cmdUnlock(opts) {
  const lockPath = path.join(AI, 'SESSION.lock');
  if (!fs.existsSync(lockPath)) {
    process.stdout.write('unlock: no lock presente\n');
    return;
  }
  let existing;
  try {
    existing = JSON.parse(fs.readFileSync(lockPath, 'utf8'));
  } catch (e) {
    fail('SESSION.lock invalido: ' + e.message, 2);
  }
  if (!opts.force) {
    const sameHarness = existing.harness === detectHarness(opts);
    if (!sameHarness && isPidAlive(existing.pid)) {
      fail('lock activo por ' + existing.harness + ' pid ' + existing.pid + '; usa --force', 3);
    }
  }
  fs.rmSync(lockPath, { force: true });
  process.stdout.write('unlock: lock eliminado\n');
}

function printUsage() {
  const usage = 'Uso: node .ai/bin/ai-state.mjs <comando> [opciones]\n\n' +
    'Comandos:\n' +
    '  status                      Estado y veredicto de continuidad\n' +
    '  checkpoint -m "msg"         Sella estado (preserva blockers/inFlight/verify/nextStep)\n' +
    '  handoff --next "a; b; c"    Reescribe SIGUIENTE PASO y hace checkpoint\n' +
    '  check [--dry]               Ejecuta (o lista) los comandos de ## Verify\n' +
    '  lock                        Crea SESSION.lock\n' +
    '  unlock [--force]            Elimina SESSION.lock\n\n' +
    'Opciones:\n' +
    '  --harness <nombre>          Harness actual\n' +
    '  -m, --message <msg>         Mensaje de checkpoint\n' +
    '  --next <lista>              Lista separada por ; o saltos de linea\n' +
    '  --dry                       Solo imprimir comandos de check\n' +
    '  --force                     Forzar unlock\n' +
    '  --help                      Esta ayuda\n';
  process.stdout.write(usage);
}

function main() {
  const opts = parseArgs(process.argv.slice(2));
  const command = opts._.length ? opts._[0] : null;
  if (process.argv.includes('--help') || process.argv.includes('-h')) {
    printUsage();
    process.exit(0);
  }
  if (!command) {
    printUsage();
    process.exit(0);
  }
  switch (command) {
    case 'status': cmdStatus(); break;
    case 'checkpoint': cmdCheckpoint(opts); break;
    case 'handoff': cmdHandoff(opts); break;
    case 'check': cmdCheck(opts); break;
    case 'lock': cmdLock(opts); break;
    case 'unlock': cmdUnlock(opts); break;
    default:
      process.stderr.write('ai-state: comando desconocido: ' + command + '\n');
      printUsage();
      process.exit(2);
  }
}

try {
  main();
} catch (e) {
  fail(e && e.message ? e.message : String(e), 2);
}
