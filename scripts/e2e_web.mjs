#!/usr/bin/env node
/**
 * Zero-dependency real Headless Chrome CDP E2E regression test for `twig web`.
 *
 * Spins up:
 *   1. An isolated temp Git repository + isolated XDG state/config dirs
 *   2. A deterministic local OpenAI-compatible SSE mock LLM server
 *   3. The real compiled `twig web` binary
 *   4. A real headless Chrome/Chromium browser controlled over raw CDP WebSocket
 *
 * Verifies end-to-end: login flow, all 6 `/assets/*.js` modules (0 console/page errors),
 * workspace + isolation badge, `/pin` focus file command, real tool execution (`read`),
 * streaming reasoning/delta SSE, live ProgressOrb mode transitions to `complete`,
 * and top-bar Usage + Context Ring popovers.
 */

import assert from 'node:assert/strict';
import { execFileSync, spawn } from 'node:child_process';
import fs from 'node:fs';
import http from 'node:http';
import net from 'node:net';
import os from 'node:os';
import path from 'node:path';

const REPO_ROOT = path.resolve(path.dirname(new URL(import.meta.url).pathname), '..');
const TWIG_BIN = process.env.TWIG_BIN || [
  path.join(REPO_ROOT, 'target/release/twig'),
  path.join(REPO_ROOT, 'target/debug/twig'),
].filter(p => fs.existsSync(p))
 .sort((a, b) => fs.statSync(b).mtimeMs - fs.statSync(a).mtimeMs)[0];

const CHROME_BIN = process.env.CHROME_BIN || [
  '/usr/bin/google-chrome-stable',
  '/usr/bin/google-chrome',
  '/usr/bin/chromium',
  '/usr/bin/chromium-browser',
].find(p => fs.existsSync(p));

if (!TWIG_BIN) {
  console.error('E2E_ERROR: twig binary not found (run `cargo build` first or set TWIG_BIN)');
  process.exit(2);
}
if (!CHROME_BIN) {
  console.error('E2E_ERROR: headless Chrome/Chromium binary not found (set CHROME_BIN)');
  process.exit(2);
}

const sleep = ms => new Promise(r => setTimeout(r, ms));

function getFreePort() {
  return new Promise((resolve, reject) => {
    const srv = net.createServer();
    srv.listen(0, '127.0.0.1', () => {
      const { port } = srv.address();
      srv.close(() => resolve(port));
    });
    srv.on('error', reject);
  });
}

function createTempWorkspace() {
  const base = fs.mkdtempSync(path.join(os.tmpdir(), 'twig-web-e2e-'));
  const repo = path.join(base, 'demo-repo');
  const xdgState = path.join(base, 'state');
  const xdgConfig = path.join(base, 'config');
  fs.mkdirSync(path.join(repo, 'src'), { recursive: true });
  fs.mkdirSync(xdgState, { recursive: true });
  fs.mkdirSync(xdgConfig, { recursive: true });
  fs.writeFileSync(path.join(repo, 'Cargo.toml'), '[package]\nname = "demo-repo"\nversion = "0.1.0"\n');
  fs.writeFileSync(path.join(repo, 'src/lib.rs'), 'pub fn answer() -> i32 {\n    42\n}\n');
  execFileSync('git', ['-C', repo, 'init', '-q']);
  execFileSync('git', ['-C', repo, 'add', '.']);
  execFileSync('git', [
    '-C', repo,
    '-c', 'user.name=e2e', '-c', 'user.email=e2e@localhost', '-c', 'commit.gpgsign=false',
    'commit', '-qm', 'initial',
  ]);
  return { base, repo, xdgState, xdgConfig };
}

function startMockLlm(port) {
  let chatCalls = 0;
  let sawToolResult = false;
  const server = http.createServer((req, res) => {
    if (req.method === 'GET' && req.url === '/v1/models') {
      res.writeHead(200, { 'Content-Type': 'application/json' });
      res.end(JSON.stringify({ data: [{ id: 'mock/e2e-model', context_window: 128000 }] }));
      return;
    }
    if (req.method === 'POST' && req.url === '/v1/chat/completions') {
      let body = '';
      req.on('data', c => { body += c; });
      req.on('end', async () => {
        const parsed = JSON.parse(body || '{}');
        const msgs = Array.isArray(parsed.messages) ? parsed.messages : [];
        const hasToolMsg = msgs.some(m => m.role === 'tool' && String(m.content || '').includes('42'));
        if (hasToolMsg) sawToolResult = true;

        // Auto-title helper requests (no tools array) return short title immediately
        if (!Array.isArray(parsed.tools) || parsed.tools.length === 0) {
          res.writeHead(200, { 'Content-Type': 'application/json' });
          res.end(JSON.stringify({
            id: 'title-1',
            model: 'mock/e2e-model',
            choices: [{ index: 0, message: { role: 'assistant', content: 'Inspect lib.rs answer' }, finish_reason: 'stop' }],
            usage: { prompt_tokens: 20, completion_tokens: 5 },
          }));
          return;
        }

        chatCalls++;
        const wantStream = parsed.stream !== false;
        if (wantStream) {
          res.writeHead(200, {
            'Content-Type': 'text/event-stream',
            'Cache-Control': 'no-cache',
            Connection: 'keep-alive',
          });
          const sendChunk = obj => res.write(`data: ${JSON.stringify(obj)}\n\n`);
          if (!hasToolMsg) {
            sendChunk({ id: 'c1', model: 'mock/e2e-model', choices: [{ index: 0, delta: { reasoning_content: 'Checking src/lib.rs to verify answer().' }, finish_reason: null }] });
            await sleep(160);
            sendChunk({
              id: 'c1',
              model: 'mock/e2e-model',
              choices: [{
                index: 0,
                delta: {
                  tool_calls: [{
                    index: 0,
                    id: 'call_read_lib',
                    type: 'function',
                    function: { name: 'read', arguments: JSON.stringify({ path: 'src/lib.rs' }) },
                  }],
                },
                finish_reason: null,
              }],
            });
            await sleep(80);
            sendChunk({
              id: 'c1',
              model: 'mock/e2e-model',
              choices: [{ index: 0, delta: {}, finish_reason: 'tool_calls' }],
              usage: { prompt_tokens: 180, completion_tokens: 24 },
            });
          } else {
            sendChunk({ id: 'c2', model: 'mock/e2e-model', choices: [{ index: 0, delta: { reasoning_content: 'Confirmed answer() returns 42.' }, finish_reason: null }] });
            await sleep(140);
            sendChunk({ id: 'c2', model: 'mock/e2e-model', choices: [{ index: 0, delta: { content: 'Verified: `answer()` in `src/lib.rs` returns **42**.' }, finish_reason: null }] });
            await sleep(80);
            sendChunk({
              id: 'c2',
              model: 'mock/e2e-model',
              choices: [{ index: 0, delta: {}, finish_reason: 'stop' }],
              usage: { prompt_tokens: 260, completion_tokens: 18 },
            });
          }
          res.write('data: [DONE]\n\n');
          res.end();
        } else {
          res.writeHead(200, { 'Content-Type': 'application/json' });
          res.end(JSON.stringify({
            id: 'c-sync',
            model: 'mock/e2e-model',
            choices: [{ index: 0, message: { role: 'assistant', content: 'Verified: returns **42**.' }, finish_reason: 'stop' }],
            usage: { prompt_tokens: 100, completion_tokens: 10 },
          }));
        }
      });
      return;
    }
    res.writeHead(404);
    res.end('not found');
  });

  return new Promise((resolve, reject) => {
    server.listen(port, '127.0.0.1', () => resolve({
      server,
      stats: () => ({ chatCalls, sawToolResult }),
    }));
    server.on('error', reject);
  });
}

async function waitForHttp(url, timeoutMs = 10000) {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    try {
      const r = await fetch(url);
      if (r.status > 0) return;
    } catch (_) {}
    await sleep(100);
  }
  throw new Error(`Timed out waiting for ${url}`);
}

class CdpClient {
  constructor(ws) {
    this.ws = ws;
    this.nextId = 1;
    this.pending = new Map();
    this.listeners = new Map();
    ws.addEventListener('message', ev => {
      const msg = JSON.parse(String(ev.data));
      if (msg.id && this.pending.has(msg.id)) {
        const { resolve, reject } = this.pending.get(msg.id);
        this.pending.delete(msg.id);
        if (msg.error) reject(new Error(msg.error.message || JSON.stringify(msg.error)));
        else resolve(msg.result);
      } else if (msg.method) {
        const fns = this.listeners.get(msg.method) || [];
        for (const fn of fns) fn(msg.params);
      }
    });
  }
  on(method, fn) {
    if (!this.listeners.has(method)) this.listeners.set(method, []);
    this.listeners.get(method).push(fn);
  }
  send(method, params = {}) {
    const id = this.nextId++;
    return new Promise((resolve, reject) => {
      this.pending.set(id, { resolve, reject });
      this.ws.send(JSON.stringify({ id, method, params }));
    });
  }
  async evalJs(expression) {
    const res = await this.send('Runtime.evaluate', {
      expression,
      awaitPromise: true,
      returnByValue: true,
    });
    if (res.exceptionDetails) {
      throw new Error(`Page JS error: ${res.exceptionDetails.text || JSON.stringify(res.exceptionDetails)}`);
    }
    return res.result ? res.result.value : undefined;
  }
  async waitFor(expression, timeoutMs = 15000, label = expression) {
    const deadline = Date.now() + timeoutMs;
    while (Date.now() < deadline) {
      const val = await this.evalJs(expression);
      if (val) return val;
      await sleep(120);
    }
    throw new Error(`Timed out waiting for: ${label}`);
  }
  close() {
    try { this.ws.close(); } catch (_) {}
  }
}

async function launchHeadlessChrome(userDataDir) {
  const cdpPort = await getFreePort();
  let stderrBuf = '';
  const proc = spawn(CHROME_BIN, [
    '--headless=new',
    '--window-size=1440,900',
    '--no-sandbox',
    '--disable-gpu',
    '--disable-dev-shm-usage',
    '--disable-crash-reporter',
    '--no-first-run',
    '--no-default-browser-check',
    `--user-data-dir=${userDataDir}`,
    `--remote-debugging-port=${cdpPort}`,
    'about:blank',
  ], { stdio: ['ignore', 'pipe', 'pipe'] });
  proc.stderr.on('data', c => { stderrBuf += String(c); });

  try {
    await waitForHttp(`http://127.0.0.1:${cdpPort}/json/list`, 10000);
  } catch (err) {
    proc.kill('SIGTERM');
    throw new Error(`${err.message}\nChrome stderr:\n${stderrBuf.slice(0, 1200)}`);
  }
  const targets = await (await fetch(`http://127.0.0.1:${cdpPort}/json/list`)).json();
  const page = targets.find(t => t.type === 'page' && t.webSocketDebuggerUrl);
  assert.ok(page, 'No Chrome CDP page target found');

  const ws = new WebSocket(page.webSocketDebuggerUrl);
  await new Promise((resolve, reject) => {
    ws.addEventListener('open', resolve, { once: true });
    ws.addEventListener('error', reject, { once: true });
  });
  return { proc, cdp: new CdpClient(ws) };
}

async function main() {
  const ws = createTempWorkspace();
  const mockPort = await getFreePort();
  const webPort = await getFreePort();
  const token = 'e2e-token-0123456789abcd';
  const mock = await startMockLlm(mockPort);

  let twigProc = null;
  let chrome = null;
  const pageErrors = [];
  const consoleErrors = [];
  const assetStatuses = new Map();
  const badResponses = [];

  try {
    twigProc = spawn(TWIG_BIN, [
      'web',
      '--port', String(webPort),
      '--bind', '127.0.0.1',
      '--repo', ws.repo,
      '--token', token,
    ], {
      env: {
        ...process.env,
        XDG_STATE_HOME: ws.xdgState,
        XDG_CONFIG_HOME: ws.xdgConfig,
        TWIG_BASE_URL: `http://127.0.0.1:${mockPort}/v1`,
        TWIG_API_KEY: 'e2e-dummy-key',
        TWIG_MODEL: 'mock/e2e-model',
      },
      stdio: ['ignore', 'pipe', 'pipe'],
    });

    await waitForHttp(`http://127.0.0.1:${webPort}/`, 10000);

    chrome = await launchHeadlessChrome(path.join(ws.base, 'chrome-profile'));
    const { cdp } = chrome;
    await cdp.send('Page.enable');
    await cdp.send('Runtime.enable');
    await cdp.send('Network.enable');

    cdp.on('Runtime.exceptionThrown', params => {
      pageErrors.push(params.exceptionDetails?.exception?.description || params.exceptionDetails?.text || 'exception');
    });
    cdp.on('Runtime.consoleAPICalled', params => {
      if (params.type === 'error') {
        consoleErrors.push((params.args || []).map(a => a.value || a.description || '').join(' '));
      }
    });
    cdp.on('Network.responseReceived', params => {
      const url = params.response?.url || '';
      const status = params.response?.status || 0;
      const m = url.match(/\/assets\/([a-z0-9_.-]+\.js)/);
      if (m) assetStatuses.set(m[1], status);
      if (status >= 400 && !url.endsWith(`:${webPort}/`)) {
        badResponses.push(`${status} ${url}`);
      }
    });

    // 1. Open login gate and authenticate with the real cookie form
    await cdp.send('Page.navigate', { url: `http://127.0.0.1:${webPort}/` });
    await cdp.waitFor(`!!document.getElementById('pw')`, 8000, 'login token input (#pw)');
    await cdp.evalJs(`(() => {
      const inp = document.getElementById('pw');
      inp.value = ${JSON.stringify(token)};
      inp.dispatchEvent(new Event('input', { bubbles: true }));
      document.getElementById('sub-btn').click();
    })()`);

    // 2. Wait for authenticated Web Cockpit + all 6 modular JS files + Inspector & trust hydration
    await cdp.waitFor(`typeof TwigLive === 'object' && !!wsTrust && !!document.getElementById('inp') && document.getElementById('env-proj')?.textContent === 'demo-repo'`, 10000, 'authenticated cockpit load');

    for (const mod of ['state.js', 'markdown.js', 'timeline.js', 'orb.js', 'settings.js', 'composer.js']) {
      assert.equal(assetStatuses.get(mod), 200, `Expected 200 OK for /assets/${mod}, got ${assetStatuses.get(mod)}`);
    }
    const isoText = await cdp.evalJs(`document.getElementById('env-iso-slot')?.textContent || ''`);
    assert.match(isoText, /(SANDBOX|WORKTREE|HOST)/, `Visible isolation badge missing in Inspector: ${isoText}`);

    // 3. Test `/pin src/lib.rs` focus file command (instant, zero LLM calls) + visible #pin-strip pill
    await cdp.evalJs(`(() => {
      const inp = document.getElementById('inp');
      inp.value = '/pin src/lib.rs';
      inp.dispatchEvent(new Event('input', { bubbles: true }));
      primaryAction();
    })()`);
    await cdp.waitFor(`(document.getElementById('tl-inner')?.textContent || '').includes('src/lib.rs') && document.getElementById('pin-strip')?.classList.contains('show') && (document.getElementById('pin-strip')?.textContent || '').includes('lib.rs')`, 10000, '/pin confirmation and #pin-strip capsule');
    assert.equal(mock.stats().chatCalls, 0, '/pin must not consume an LLM call');

    // 4. Send real prompt -> exercise read tool + streaming reasoning/delta + live ProgressOrb transitions
    await cdp.evalJs(`(() => {
      window.__e2eOrbModes = [];
      window.__e2eObs = setInterval(() => {
        const m = document.getElementById('tp-sphere')?.dataset?.orbMode;
        if (m && window.__e2eOrbModes[window.__e2eOrbModes.length - 1] !== m) window.__e2eOrbModes.push(m);
      }, 40);
      const inp = document.getElementById('inp');
      inp.value = 'Inspect src/lib.rs and report the return value of answer()';
      inp.dispatchEvent(new Event('input', { bubbles: true }));
      primaryAction();
    })()`);

    await cdp.waitFor(`(document.getElementById('tl-inner')?.textContent || '').includes('42') && !(detail && detail.running) && document.getElementById('tp-sphere')?.dataset?.orbMode === 'complete'`, 15000, 'final assistant reply with 42 and complete orb');
    const orbModes = await cdp.evalJs(`(() => { clearInterval(window.__e2eObs); return window.__e2eOrbModes; })()`);
    const finalOrbMode = await cdp.evalJs(`document.getElementById('tp-sphere')?.dataset?.orbMode || ''`);
    const spdLabel = await cdp.evalJs(`document.getElementById('spd-dial-lbl')?.textContent || ''`);
    const timelineTxt = await cdp.evalJs(`document.getElementById('tl-inner')?.textContent || ''`);

    assert.equal(mock.stats().chatCalls, 2, `Expected 2 LLM calls (tool + final), got ${mock.stats().chatCalls}`);
    assert.equal(mock.stats().sawToolResult, true, 'Mock LLM must have received real read tool output containing 42');
    assert.ok(timelineTxt.includes('42'), 'Final assistant response missing in timeline');
    assert.equal(finalOrbMode, 'complete', `Expected final orb mode complete, got ${finalOrbMode} (history: ${orbModes.join(' -> ')})`);
    assert.match(spdLabel, /\d+\.\d+ tok\/s/, `Expected live/settled tok/s reading, got ${spdLabel}`);
    assert.notEqual(spdLabel, '1.0 tok/s', `Speedometer must not be stuck at 1.0 tok/s (got ${spdLabel})`);

    // 5. Verify all 4 editorial palettes are pairwise distinct across dark & light modes
    const themeMatrix = await cdp.evalJs(`(() => {
      const pals = ['studio', 'obsidian', 'claude', 'codex'];
      const out = { dark: [], light: [] };
      for (const m of ['dark', 'light']) {
        setColorMode(m);
        for (const p of pals) {
          setPalette(p);
          const cs = getComputedStyle(document.documentElement);
          out[m].push({
            p,
            bg: cs.getPropertyValue('--bg').trim(),
            sidebar: cs.getPropertyValue('--sidebar').trim(),
            action: cs.getPropertyValue('--action-bg').trim(),
          });
        }
      }
      setColorMode('dark');
      setPalette('studio');
      return out;
    })()`);
    assert.equal(new Set(themeMatrix.dark.map(x => x.bg)).size, 4, 'All 4 dark palettes must have distinct --bg');
    assert.equal(new Set(themeMatrix.dark.map(x => x.action)).size, 4, 'All 4 dark palettes must have distinct --action-bg');
    assert.equal(new Set(themeMatrix.light.map(x => x.bg)).size, 4, 'All 4 light palettes must have distinct --bg');
    assert.equal(new Set(themeMatrix.light.map(x => x.sidebar)).size, 4, 'All 4 light palettes must have distinct --sidebar');

    // 5b. Verify Command Palette Live Preview switches theme on hover/selection and restores on Esc cancel
    const livePreviewCheck = await cdp.evalJs(`(() => {
      openCmdk();
      const idx = cmdkItems.findIndex(x => x.t.includes('Claude Organic'));
      if (idx < 0) return { ok: false, reason: 'missing Claude Organic cmdk item' };
      previewCmdkItem(idx);
      const during = document.documentElement.getAttribute('data-theme');
      closeCmdk(false);
      const after = document.documentElement.getAttribute('data-theme');
      return { ok: during === 'claude-dark' && after === 'studio-dark', during, after };
    })()`);
    assert.equal(livePreviewCheck.ok, true, `Command Palette live preview failed: ${JSON.stringify(livePreviewCheck)}`);

    // 6. Exercise Usage & Context Ring popovers
    await cdp.evalJs(`document.getElementById('usage-top-btn')?.click()`);
    await sleep(180);
    await cdp.evalJs(`document.getElementById('ctx-ring-btn')?.click()`);
    await sleep(180);

    assert.deepEqual(pageErrors, [], `Uncaught page JS errors: ${pageErrors.join('; ')}`);
    assert.deepEqual(consoleErrors, [], `Console errors: ${consoleErrors.join('; ')}`);
    assert.deepEqual(badResponses, [], `Unexpected HTTP >=400 responses: ${badResponses.join('; ')}`);

    console.log(`E2E_WEB_PASS (6/6 modules 200 OK, 2 LLM calls, tool verified, orb transitions: ${orbModes.join(' -> ') || finalOrbMode})`);
  } finally {
    if (chrome) {
      chrome.cdp.close();
      chrome.proc.kill('SIGTERM');
    }
    if (twigProc) twigProc.kill('SIGTERM');
    mock.server.close();
    fs.rmSync(ws.base, { recursive: true, force: true });
  }
}

main().catch(err => {
  console.error('E2E_WEB_FAIL:', err);
  process.exit(1);
});
