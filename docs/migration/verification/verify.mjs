import assert from 'node:assert/strict';
import { spawn, spawnSync } from 'node:child_process';
import { once } from 'node:events';
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { createServer } from 'node:net';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { setTimeout as sleep } from 'node:timers/promises';
import { inspect } from 'node:util';

const [mode, source, binary] = process.argv.slice(2);
const count = Number(process.env.REQUEST_ROUNDS ?? 100);
assert(['parity', 'bench'].includes(mode));
assert(Number.isSafeInteger(count) && count > 0, 'REQUEST_ROUNDS must be a positive integer');
const scratch = mkdtempSync(join(tmpdir(), 'recall-verify-'));
const token = 'recall-verification-fixture';
const text = 'Orchard apples grow in the verification garden.';
const python = process.env.PYTHON ?? 'python3';
const src = join(resolve(source), 'src');
const children = new Set();
let interrupted = false;
for (const signal of ['SIGINT', 'SIGTERM']) process.once(signal, () => {
  interrupted = true;
  for (const child of children) child.kill();
});

async function freePort() {
  const server = createServer().listen(0, '127.0.0.1');
  await once(server, 'listening');
  const { port } = server.address();
  await new Promise((ok, fail) => server.close(err => err ? fail(err) : ok()));
  return port;
}

function runtime(kind) {
  const home = join(scratch, kind);
  mkdirSync(home);
  const tokenFile = join(home, 'fixture-token');
  writeFileSync(tokenFile, token, { mode: 0o600 });
  const env = { PATH: process.env.PATH, HOME: home, RECALL_HOME: home,
    PYTHONPATH: src, PYTHONDONTWRITEBYTECODE: '1', TZ: 'UTC', LANG: 'C.UTF-8' };
  const args = kind === 'python' ? [python, '-m', 'recall'] : [resolve(binary)];
  return { env, args, tokenFile, home, kind };
}

async function http(port, path, options = {}) {
  const { body, auth, method, raw } = options;
  const headers = { Connection: 'close', Accept: 'application/json, text/event-stream' };
  if (auth) headers.Authorization = `Bearer ${auth}`;
  if (body !== undefined) headers['Content-Type'] = 'application/json';
  const res = await fetch(`http://127.0.0.1:${port}${path}`, { method, headers,
    body: body === undefined ? undefined : raw ? body : JSON.stringify(body),
    signal: AbortSignal.timeout(5000), redirect: 'error' });
  const content = await res.text();
  return { status: res.status, body: content && res.headers.get('content-type')?.includes('application/json')
    ? JSON.parse(content) : content };
}

async function start(rt, service) {
  assert(!interrupted, 'interrupted');
  const port = await freePort();
  const flags = service === 'mcp' ? ['--http', '--host', '127.0.0.1', '--token-file', rt.tokenFile] : [];
  const [cmd, ...args] = rt.args;
  const child = spawn(cmd, [...args, service, ...flags, '--port', String(port)],
    { cwd: rt.home, env: rt.env, stdio: ['ignore', 'ignore', 'pipe'] });
  children.add(child);
  child.once('close', () => children.delete(child));
  let log = '';
  child.stderr.on('data', chunk => { log = (log + chunk).slice(-4096); });
  child.on('error', err => { log += err.message; });
  const path = service === 'mcp' ? '/health' : '/api/docs';
  for (let i = 0; i < 100; i++) {
    if (interrupted || !child.pid || child.exitCode !== null || child.signalCode !== null) break;
    const response = await http(port, path).catch(() => null);
    if (response?.status === 200 && child.exitCode === null) return { child, port };
    await sleep(50);
  }
  throw new Error(`${rt.kind} ${service} failed to start: ${log}`);
}

const request = (method, params) => ({ jsonrpc: '2.0', id: 1, method, params });
const post = (port, body, auth = token) => http(port, '/mcp', { method: 'POST', body, auth });
const call = (name, args = {}) => request('tools/call', { name, arguments: args });
function result(reply) {
  assert.equal(reply.status, 200);
  assert.equal(reply.body.id, 1);
  assert.equal(reply.body.jsonrpc, '2.0');
  assert.ok(reply.body.result && !reply.body.result.isError, inspect(reply));
  return reply.body.result;
}
const content = reply => result(reply).content[0].text;
const jsonContent = reply => JSON.parse(content(reply));
const volatile = new Set(['created', 'updated', 'last_used', 'last_update', 'first_event', 'ts', 'last', 'ms']);
function stable(value) {
  if (Array.isArray(value)) return value.map(stable);
  if (value === null || typeof value !== 'object') return value;
  return Object.fromEntries(Object.entries(value).map(([key, item]) =>
    [key, volatile.has(key) && typeof item === 'number' ? '<number>' : stable(item)]));
}

async function scenario(rt) {
  const mcp = await start(rt, 'mcp');
  const web = await start(rt, 'serve');
  const rpc = body => post(mcp.port, body);
  const tool = async (name, args) => content(await rpc(call(name, args)));
  const get = path => http(web.port, path);
  const httpCases = {
    health: await http(mcp.port, '/health'),
    unauthorized: await post(mcp.port, request('tools/list'), ''),
    wrongToken: await post(mcp.port, request('tools/list'), 'wrong'),
    noSse: await http(mcp.port, '/mcp'),
    malformed: await http(mcp.port, '/mcp', { method: 'POST', body: '{', raw: true, auth: token }),
    notification: await rpc({ jsonrpc: '2.0', method: 'notifications/initialized' }),
    initialize: result(await rpc(request('initialize', {}))),
    tools: result(await rpc(request('tools/list'))),
  };
  for (const [name, status] of Object.entries({ health: 200, unauthorized: 401, wrongToken: 401,
    noSse: 405, malformed: 400, notification: 202 })) assert.equal(httpCases[name].status, status, name);
  assert.equal(httpCases.initialize.serverInfo.name, 'recall');
  assert.ok(httpCases.tools.tools.some(t => t.name === 'recall_save'));
  const save = { text, title: 'Orchard fixture', project: 'verify' };
  const saved = await tool('recall_save', save);
  assert.match(saved, /^new: \S+$/);
  const id = saved.slice(5);
  const dup = await tool('recall_save', save);
  assert.equal(dup, `dup: ${id}`);
  const found = await tool('recall_get', { id });
  assert.ok(found.includes(text));
  const recent = JSON.parse(await tool('recall_recent', { project: 'verify' }));
  const searched = jsonContent(await rpc(call('recall_search', { query: 'orchard', project: 'verify' })));
  assert.equal(recent[0]?.id, id);
  assert.equal(searched[0]?.id, id);
  const stats = JSON.parse(await tool('recall_stats'));
  const overview = await get('/api/overview');
  const listed = await get('/api/docs?project=verify');
  const detail = await get(`/api/doc?id=${encodeURIComponent(id)}`);
  const missing = await get('/api/doc?id=missing');
  const webSearch = await get('/api/docs?q=orchard&project=verify');
  assert.equal(overview.status, 200);
  assert.equal(listed.body[0]?.id, id);
  assert.equal(webSearch.body[0]?.id, id);
  assert.equal(detail.body.text, text);
  assert.equal(missing.status, 404);
  // Query the fixture database after writes, independent of either service's response rendering.
  const db = spawnSync(python, ['-c', `import json, sqlite3, sys
with sqlite3.connect(sys.argv[1]) as db:
 print(json.dumps(db.execute('SELECT id,title,text,kind,project,source,status,uses FROM docs ORDER BY id').fetchall()))`,
  join(rt.home, 'recall.db')], { env: rt.env, encoding: 'utf8' });
  assert.equal(db.status, 0, db.stderr);
  const cli = {};
  for (const [name, args, expected] of [
    ['version', ['--version'], /recall\s+\d/],
    ['save', ['save', 'CLI fixture for verification', '--title', 'CLI fixture'], /saved \S+/],
    ['show', ['show', id], /Orchard apples grow/],
    ['recent', ['recent', '--project', 'verify'], /Orchard fixture/],
  ]) {
    const [cmd, ...prefix] = rt.args;
    const run = spawnSync(cmd, [...prefix, ...args], { env: rt.env, cwd: rt.home, encoding: 'utf8', timeout: 5000 });
    cli[`cli/${name}`] = { status: run.status, valid: expected.test(run.stdout ?? ''),
      stdout: (run.stdout ?? '').trim(), stderr: (run.stderr ?? '').trim() };
  }
  return { ...httpCases, saved, dup, found, recent, searched, stats, overview, listed, detail, missing,
    webSearch, database: JSON.parse(db.stdout), ...cli };
}

const ticksPerSecond = Number(spawnSync('getconf', ['CLK_TCK'], { encoding: 'utf8' }).stdout);
function sample(child) {
  assert.ok(ticksPerSecond > 0, 'cannot read CLK_TCK');
  const base = `/proc/${child.pid}`;
  const stat = readFileSync(`${base}/stat`, 'utf8');
  const fields = stat.slice(stat.lastIndexOf(')') + 2).split(' ');
  const ticks = Number(fields[11]) + Number(fields[12]);
  const status = readFileSync(`${base}/status`, 'utf8');
  const kib = key => Number(status.match(new RegExp(`^${key}:\\s+(\\d+) kB`, 'm'))[1]);
  return { ticks, rss: kib('VmRSS'), peak: kib('VmHWM') };
}

async function benchmark(rt) {
  const mcp = await start(rt, 'mcp');
  const web = await start(rt, 'serve');
  const seeded = content(await post(mcp.port, call('recall_save', { text, project: 'verify' })));
  assert.match(seeded, /^new: \S+$/);
  const id = seeded.slice(5);
  const mcpRound = async () => {
    const found = jsonContent(await post(mcp.port, call('recall_search', { query: 'orchard' })));
    assert.equal(found[0]?.id, id);
    assert.equal(found[0]?.text, text);
  };
  const webRound = async () => {
    const reply = await http(web.port, `/api/doc?id=${encodeURIComponent(id)}`);
    assert.equal(reply.status, 200);
    assert.equal(reply.body.text, text);
  };
  await mcpRound();
  await webRound();
  await sleep(200);
  const services = [mcp, web];
  const before = services.map(({ child }) => sample(child));
  const started = performance.now();
  for (let i = 0; i < count; i++) {
    assert(!interrupted, 'interrupted');
    await mcpRound();
    await webRound();
  }
  const wall_ms = performance.now() - started;
  const measurements = services.map(({ child }, i) => {
    const after = sample(child);
    return { cpu_ms: (after.ticks - before[i].ticks) * 1000 / ticksPerSecond, idle_rss_kib: before[i].rss, peak_rss_kib: after.peak };
  });
  return { rounds: count, requests: 2 * count, wall_ms, mcp: measurements[0], web: measurements[1] };
}

async function stop() {
  await Promise.all([...children].map(async child => {
    const closed = new Promise(ok => child.once('close', ok));
    child.kill();
    const force = setTimeout(() => child.kill('SIGKILL'), 2000);
    await closed;
    clearTimeout(force);
  }));
}

try {
  const output = {};
  for (const kind of ['python', 'rust']) {
    output[kind] = await (mode === 'bench' ? benchmark : scenario)(runtime(kind));
    await stop();
  }
  if (mode === 'bench') console.log(JSON.stringify(output, null, 2));
  else {
    for (const [name, expected] of Object.entries(output.python)) {
      try {
        if (name.startsWith('cli/')) assert.ok(expected.status === 0 && expected.valid, 'baseline CLI failed');
        assert.deepEqual(stable(output.rust[name]), stable(expected));
        console.log(`PASS ${name}`);
      } catch (err) {
        console.error(`FAIL ${name}\n${err.message}`);
        process.exitCode = 1;
      }
    }
  }
} finally {
  await stop();
  rmSync(scratch, { recursive: true, force: true });
}
