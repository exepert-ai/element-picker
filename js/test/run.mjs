// Tests for picker.js. No dependencies beyond Node 22 (fetch, WebSocket) and
// an installed Edge or Chrome, driven headless through the DevTools
// protocol with its own scratch profile. Pointer and keys are sent into that
// headless page with Input.dispatch*, never as system input.
//
//   node test/run.mjs            all tests
//   EDGE_PATH=... node test/run.mjs   a browser that is not in the usual place
//
// Part 1 (no browser): picker.js renders the core crate's golden files to
// the same JSON text and Markdown as element-picker-core.
// Part 2 (headless browser): pick known elements on the fixture pages and
// compare the record with what the page itself reports.

import { spawn } from 'node:child_process';
import fs from 'node:fs';
import http from 'node:http';
import os from 'node:os';
import path from 'node:path';
import vm from 'node:vm';
import { fileURLToPath } from 'node:url';
import { bookmarklet } from '../make-bookmarklet.mjs';

const JS_DIR = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const REPO = path.resolve(JS_DIR, '..');
const PICKER_SRC = fs.readFileSync(path.join(JS_DIR, 'picker.js'), 'utf8');
const SCHEMA = JSON.parse(fs.readFileSync(path.join(REPO, 'schema', 'pick.schema.json'), 'utf8'));
const GOLDEN = path.join(REPO, 'crates', 'element-picker-core', 'tests', 'golden');
const OVERALL_TIMEOUT_MS = 150_000;
// --screenshots <dir>: also save README pictures of the highlight and the card.
const SHOTS = process.argv.includes('--screenshots') ? path.resolve(process.argv[process.argv.indexOf('--screenshots') + 1]) : null;
async function shot(cdp, name, clip) {
  if (!SHOTS) return;
  fs.mkdirSync(SHOTS, { recursive: true });
  const r = await cdp.send('Page.captureScreenshot', { format: 'png', clip: { ...clip, scale: 1 } });
  fs.writeFileSync(path.join(SHOTS, name), Buffer.from(r.data, 'base64'));
}
// Every pick the tests start stops by itself after this many seconds.
const PICK_TIMEOUT_S = 8;

let failures = 0;
let passes = 0;
function ok(cond, what, detail) {
  if (cond) {
    passes++;
  } else {
    failures++;
    console.log(`  FAIL ${what}${detail !== undefined ? `\n       ${typeof detail === 'string' ? detail : JSON.stringify(detail)}` : ''}`);
  }
}
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const readLf = (p) => fs.readFileSync(p, 'utf8').replace(/\r\n/g, '\n');

// ---------------------------------------------------------- schema check

// Enough of JSON Schema for pick.schema.json: type, const, enum, required,
// properties, additionalProperties, items, minLength, minimum, $ref.
function validate(schema, value, at = '$', root = schema) {
  const errors = [];
  if (schema.$ref) {
    const name = schema.$ref.replace('#/$defs/', '');
    const rest = { ...schema };
    delete rest.$ref;
    return [...validate(root.$defs[name], value, at, root), ...validate(rest, value, at, root)];
  }
  const type = Array.isArray(value) ? 'array' : value === null ? 'null' : typeof value;
  if ('const' in schema && value !== schema.const) errors.push(`${at}: should be ${JSON.stringify(schema.const)}`);
  if (schema.enum && !schema.enum.includes(value)) errors.push(`${at}: ${JSON.stringify(value)} not in ${schema.enum}`);
  if (schema.type) {
    const good = schema.type === 'integer' ? Number.isInteger(value) : schema.type === type;
    if (!good) return [`${at}: should be ${schema.type}, is ${type}`];
  }
  if (type === 'string' && schema.minLength && value.length < schema.minLength) errors.push(`${at}: too short`);
  if (type === 'string' && 'maxLength' in schema && Array.from(value).length > schema.maxLength) errors.push(`${at}: longer than ${schema.maxLength}`);
  if (type === 'array' && 'maxItems' in schema && value.length > schema.maxItems) errors.push(`${at}: more than ${schema.maxItems} items`);
  if (type === 'object' && 'maxProperties' in schema && Object.keys(value).length > schema.maxProperties) errors.push(`${at}: more than ${schema.maxProperties} properties`);
  if (type === 'object' && schema.propertyNames) for (const k of Object.keys(value)) errors.push(...validate(schema.propertyNames, k, `${at}[${JSON.stringify(k)}]`, root));
  if (type === 'number' && 'minimum' in schema && value < schema.minimum) errors.push(`${at}: below ${schema.minimum}`);
  if (type === 'object') {
    for (const k of schema.required || []) if (!(k in value)) errors.push(`${at}: missing ${k}`);
    for (const [k, v] of Object.entries(value)) {
      if (schema.properties && k in schema.properties) errors.push(...validate(schema.properties[k], v, `${at}.${k}`, root));
      else if (schema.additionalProperties === false) errors.push(`${at}: unexpected ${k}`);
      else if (typeof schema.additionalProperties === 'object') errors.push(...validate(schema.additionalProperties, v, `${at}.${k}`, root));
    }
  }
  if (type === 'array' && schema.items) value.forEach((v, i) => errors.push(...validate(schema.items, v, `${at}[${i}]`, root)));
  return errors;
}

// ------------------------------------------------------- part 1: goldens

function offlineTests() {
  console.log('picker.js renders the core golden files');
  const sandbox = { console };
  sandbox.globalThis = sandbox;
  vm.createContext(sandbox);
  const api = vm.runInContext(PICKER_SRC, sandbox);
  ok(api && api.version === '0.1.0', 'evaluating picker.js returns the API');
  const cases = fs.readdirSync(GOLDEN).filter((f) => f.endsWith('.json')).sort();
  ok(cases.length >= 4, 'golden cases found', cases);
  for (const file of cases) {
    const text = readLf(path.join(GOLDEN, file));
    const pick = JSON.parse(text);
    ok(api.toJSON(pick) + '\n' === text, `${file}: JSON.stringify gives the same text as to_json`);
    ok(api.label(pick) === pick.label, `${file}: label`, api.label(pick));
    const md = api.toMarkdown(pick);
    const expected = readLf(path.join(GOLDEN, file.replace(/\.json$/, '.md')));
    if (md !== expected) {
      const a = md.split('\n');
      const b = expected.split('\n');
      const i = a.findIndex((l, n) => l !== b[n]);
      ok(false, `${file}: Markdown matches the Rust rendering`, `line ${i + 1}:\n       js:   ${a[i]}\n       rust: ${b[i]}`);
    } else {
      ok(true, file);
    }
    ok(validate(SCHEMA, pick).length === 0, `${file}: valid against the schema`, validate(SCHEMA, pick));
  }
  const limitsDir = path.join(REPO, 'crates', 'element-picker-core', 'tests', 'limits');
  const over = JSON.parse(readLf(path.join(limitsDir, 'over-input.json')));
  ok(validate(SCHEMA, over).length > 0, 'the over-limit input is invalid against the schema');
  const cutDown = api.applyLimits(over);
  ok(api.toJSON(cutDown) + '\n' === readLf(path.join(limitsDir, 'over-output.json')), 'applyLimits gives the same record as Pick::apply_limits');
  ok(validate(SCHEMA, cutDown).length === 0, 'the cut record is valid', validate(SCHEMA, cutDown));

  console.log('the extension asks for no more than it needs');
  const manifest = JSON.parse(fs.readFileSync(path.join(REPO, 'extension', 'manifest.json'), 'utf8'));
  ok(manifest.manifest_version === 3, 'Manifest V3');
  ok(JSON.stringify(manifest.permissions) === JSON.stringify(['activeTab', 'scripting', 'clipboardWrite', 'storage']),
    'permissions are activeTab, scripting, clipboardWrite and storage only', manifest.permissions);
  ok(!manifest.host_permissions && !manifest.optional_host_permissions && !manifest.content_scripts && !manifest.externally_connectable,
    'no host permissions, content scripts or outside connections');
  ok(manifest.version === api.version, 'the extension version matches picker.js', manifest.version);
  for (const f of ['background.js', 'options.js', 'options.html', 'picker.js']) {
    const text = fs.readFileSync(path.join(REPO, 'extension', f), 'utf8');
    ok(!/\bfetch\(|XMLHttpRequest|WebSocket|importScripts|<script[^>]+src=["']https?:/.test(text), `${f}: no network or remote code`);
  }
  const extCopy = path.join(REPO, 'extension', 'picker.js');
  ok(fs.existsSync(extCopy) && readLf(extCopy) === readLf(path.join(JS_DIR, 'picker.js')),
    'extension/picker.js is the same file as js/picker.js (run npm run sync-extension)');
}

// ------------------------------------------------------- part 2: browser

function findBrowser() {
  if (process.env.EDGE_PATH) return process.env.EDGE_PATH;
  const candidates = process.platform === 'win32'
    ? [
        path.join(process.env['ProgramFiles(x86)'] || 'C:\\Program Files (x86)', 'Microsoft', 'Edge', 'Application', 'msedge.exe'),
        path.join(process.env.ProgramFiles || 'C:\\Program Files', 'Microsoft', 'Edge', 'Application', 'msedge.exe'),
        path.join(process.env.ProgramFiles || 'C:\\Program Files', 'Google', 'Chrome', 'Application', 'chrome.exe'),
      ]
    : process.platform === 'darwin'
      ? ['/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge', '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome']
      : ['/usr/bin/microsoft-edge', '/usr/bin/microsoft-edge-stable', '/usr/bin/google-chrome', '/usr/bin/chromium', '/usr/bin/chromium-browser'];
  return candidates.find((p) => fs.existsSync(p));
}

function serve() {
  const types = { '.html': 'text/html; charset=utf-8', '.js': 'text/javascript; charset=utf-8', '.json': 'application/json' };
  const server = http.createServer((req, res) => {
    const url = new URL(req.url, 'http://x');
    const file = path.normalize(path.join(JS_DIR, decodeURIComponent(url.pathname)));
    if (!file.startsWith(JS_DIR) || !fs.existsSync(file) || fs.statSync(file).isDirectory()) {
      res.writeHead(404);
      res.end('not found');
      return;
    }
    res.writeHead(200, { 'content-type': types[path.extname(file)] || 'application/octet-stream', 'cache-control': 'no-store' });
    fs.createReadStream(file).pipe(res);
  });
  return new Promise((resolve) => server.listen(0, '127.0.0.1', () => resolve(server)));
}

class Cdp {
  constructor(ws) {
    this.ws = ws;
    this.id = 0;
    this.pending = new Map();
    this.listeners = [];
    ws.addEventListener('message', (ev) => {
      const msg = JSON.parse(ev.data);
      if (msg.id && this.pending.has(msg.id)) {
        const { resolve, reject } = this.pending.get(msg.id);
        this.pending.delete(msg.id);
        if (msg.error) reject(new Error(msg.error.message)); else resolve(msg.result);
      } else if (msg.method) {
        this.listeners.forEach((fn) => fn(msg));
      }
    });
  }
  static connect(url) {
    return new Promise((resolve, reject) => {
      const ws = new WebSocket(url);
      ws.addEventListener('open', () => resolve(new Cdp(ws)));
      ws.addEventListener('error', (e) => reject(new Error(`websocket: ${e.message || 'error'}`)));
    });
  }
  send(method, params = {}) {
    const id = ++this.id;
    this.ws.send(JSON.stringify({ id, method, params }));
    return new Promise((resolve, reject) => this.pending.set(id, { resolve, reject }));
  }
  async eval(expression, awaitPromise = false) {
    const r = await this.send('Runtime.evaluate', { expression, returnByValue: true, awaitPromise });
    if (r.exceptionDetails) throw new Error(`page threw: ${r.exceptionDetails.exception?.description || r.exceptionDetails.text}`);
    return r.result.value;
  }
}

async function launch(exe) {
  const profile = fs.mkdtempSync(path.join(os.tmpdir(), 'element-picker-test-'));
  const args = [
    '--headless=new', '--remote-debugging-port=0', `--user-data-dir=${profile}`,
    '--no-first-run', '--no-default-browser-check', '--disable-sync', '--disable-extensions',
    '--disable-background-networking', '--disable-component-update', '--window-size=1280,800',
    '--force-device-scale-factor=1', 'about:blank',
  ];
  const child = spawn(exe, args, { stdio: 'ignore' });
  const portFile = path.join(profile, 'DevToolsActivePort');
  for (let i = 0; i < 150 && !fs.existsSync(portFile); i++) await sleep(100);
  if (!fs.existsSync(portFile)) throw new Error('the browser did not open its DevTools port');
  const port = fs.readFileSync(portFile, 'utf8').split('\n')[0].trim();
  let page;
  for (let i = 0; i < 50 && !page; i++) {
    const list = await fetch(`http://127.0.0.1:${port}/json/list`).then((r) => r.json()).catch(() => []);
    page = list.find((t) => t.type === 'page');
    if (!page) await sleep(100);
  }
  if (!page) throw new Error('no page target');
  const version = await fetch(`http://127.0.0.1:${port}/json/version`).then((r) => r.json());
  return { child, profile, port, pageWs: page.webSocketDebuggerUrl, browserWs: version.webSocketDebuggerUrl, product: version.Browser };
}

async function open(cdp, url) {
  await cdp.send('Page.navigate', { url });
  for (let i = 0; i < 200; i++) {
    const ready = await cdp.eval('window.__fixtureReady === true').catch(() => false);
    if (ready) return;
    await sleep(50);
  }
  throw new Error(`fixture did not get ready: ${url}`);
}

const move = (cdp, x, y) => cdp.send('Input.dispatchMouseEvent', { type: 'mouseMoved', x, y });
async function click(cdp, x, y, button = 'left') {
  const buttons = button === 'left' ? 1 : 2;
  await cdp.send('Input.dispatchMouseEvent', { type: 'mousePressed', x, y, button, buttons, clickCount: 1 });
  await cdp.send('Input.dispatchMouseEvent', { type: 'mouseReleased', x, y, button, buttons: 0, clickCount: 1 });
}
const frames = (cdp) => cdp.eval('new Promise(r => requestAnimationFrame(() => requestAnimationFrame(() => r(true))))', true);

function near(a, b) {
  return Math.abs(a - b) <= 1;
}

// Starts a pick; returns a promise for its result once picking is under way.
async function startPick(cdp, options) {
  await cdp.eval(PICKER_SRC);
  const pending = cdp.send('Runtime.evaluate', {
    expression: `ElementPicker.start(${JSON.stringify(options)})`,
    awaitPromise: true,
    returnByValue: true,
  });
  for (let i = 0; i < 40; i++) {
    if (await cdp.eval('ElementPicker.isPicking()')) break;
    await sleep(25);
  }
  // The browser routes pointer events by the last frame it drew; wait until
  // a frame with the shield is on screen before moving.
  await frames(cdp);
  await sleep(30);
  const result = pending.then((r) => {
    if (r.exceptionDetails) throw new Error(r.exceptionDetails.text);
    return r.result.value;
  });
  return { result };
}

// Each case: a fixture, an expression for the target's box in the top
// viewport (computed by the page, not by the picker), and what to expect.
const CASES = [
  {
    name: 'plain: a button with an id',
    page: 'plain.html',
    shot: 'web-highlight.png',
    rect: `document.querySelector('#save').getBoundingClientRect()`,
    expect: {
      element: 'button', label: '<button>', name: 'Save changes', role: 'button',
      path: ['html', 'body', 'main#app', 'div.toolbar', 'button#save.btn.btn-primary'],
      styles: { color: 'rgb(255, 255, 255)', backgroundColor: 'rgb(37, 99, 235)', fontSize: '14px', borderRadius: '6px' },
      attributes: { id: 'save', class: 'btn btn-primary', type: 'submit', 'data-testid': 'save-button' },
      htmlStarts: '<button id="save"',
    },
  },
  {
    name: 'plain: same-class siblings get :nth-of-type',
    page: 'plain.html',
    rect: `document.querySelectorAll('.btn-ghost')[1].getBoundingClientRect()`,
    expect: {
      element: 'button', name: 'More actions',
      path: ['html', 'body', 'main#app', 'div.toolbar', 'button.btn.btn-ghost:nth-of-type(3)'],
      styles: { color: 'rgb(17, 24, 39)', backgroundColor: 'rgba(0, 0, 0, 0)', fontSize: '14px' },
    },
  },
  {
    name: 'plain: an input named by its label',
    page: 'plain.html',
    rect: `document.querySelector('#email').getBoundingClientRect()`,
    expect: {
      element: 'input', name: 'Email address', role: 'textbox',
      path: ['html', 'body', 'main#app', 'input#email'],
      styles: { fontSize: '16px', width: '240px', display: 'inline-block' },
    },
  },
  {
    name: 'plain: text is collapsed, a throwing expando does not break the pick',
    page: 'plain.html',
    setup: `Object.defineProperty(document.querySelector('p.long'), '__vueParentComponent', { get() { throw new Error('hostile'); } })`,
    rect: `document.querySelector('p.long').getBoundingClientRect()`,
    expect: {
      element: 'p', text: 'A paragraph with irregular whitespace that the picker collapses into single spaces.',
      path: ['html', 'body', 'main#app', 'p.long'],
      styles: { width: '480px', lineHeight: '20px', display: 'block' },
      noComponent: true,
    },
  },
  {
    name: 'shadow DOM: through an open shadow root',
    page: 'shadow.html',
    rect: `document.querySelector('#card').shadowRoot.querySelectorAll('.badge')[1].getBoundingClientRect()`,
    expect: {
      element: 'span', name: 'Status',
      path: ['html', 'body', 'status-card#card', '#shadow-root', 'div.wrap', 'span.badge:nth-of-type(2)'],
      styles: { color: 'rgb(180, 83, 9)', fontSize: '15px', display: 'block' }, // a flex item is blockified
      note: 'open shadow root of <status-card>',
    },
  },
  {
    name: 'shadow DOM: a shadow root inside a shadow root',
    page: 'shadow.html',
    rect: `document.querySelector('#card').shadowRoot.querySelector('inner-chip').shadowRoot.querySelector('b.chip').getBoundingClientRect()`,
    expect: {
      element: 'b', text: 'nested',
      path: ['html', 'body', 'status-card#card', '#shadow-root', 'div.wrap', 'inner-chip', '#shadow-root', 'b.chip'],
      styles: { color: 'rgb(5, 150, 105)', fontSize: '13px', display: 'inline-block' },
      note: 'open shadow root of <inner-chip>',
    },
  },
  {
    name: 'frames: into a same-origin frame',
    page: 'iframe.html',
    rect: `(() => { const f = document.querySelector('#same'); const r = f.getBoundingClientRect(); const cs = getComputedStyle(f);
      const b = f.contentDocument.querySelector('#inner').getBoundingClientRect();
      const x = r.left + f.clientLeft + parseFloat(cs.paddingLeft), y = r.top + f.clientTop + parseFloat(cs.paddingTop);
      return { left: b.left + x, top: b.top + y, width: b.width, height: b.height }; })()`,
    frameClicks: `document.querySelector('#same').contentWindow.__clicks`,
    expect: {
      element: 'button', name: 'Inside the frame',
      path: ['html', 'body', 'iframe#same', '#document', 'html', 'body', 'button#inner'],
      styles: { color: 'rgb(220, 38, 38)', fontSize: '18px', display: 'inline-block' },
      note: 'same-origin frame', frameUrl: '/fixtures/frame-inner.html',
    },
  },
  {
    name: 'frames: a cross-origin frame is reported, not entered',
    page: 'iframe.html',
    rect: `document.querySelector('#cross').getBoundingClientRect()`,
    label: 'iframe \u00b7 cross-origin, cannot enter',
    expect: {
      element: 'iframe', path: ['html', 'body', 'iframe#cross'],
      styles: { display: 'block', width: '420px', borderRadius: '0px' },
      note: 'cross-origin frame',
    },
  },
  {
    name: 'React 18 development build: component and source',
    page: 'react.html',
    rect: `document.querySelector('button.save').getBoundingClientRect()`,
    expect: {
      element: 'button', name: 'Save draft',
      path: ['html', 'body', 'div#root', 'main', 'div.toolbar', 'button.save'],
      styles: { color: 'rgb(255, 255, 255)', backgroundColor: 'rgb(124, 58, 237)', fontSize: '15px' },
      component: { framework: 'react', name: 'SaveButton', file: 'src/SaveButton.jsx', line: 4, column: 10 },
      framework: 'react',
    },
  },
  {
    name: 'Vue 3 development build: component, file and scope id',
    page: 'vue.html',
    rect: `document.querySelector('.pill').getBoundingClientRect()`,
    expect: {
      element: 'span', role: 'status',
      path: ['html', 'body', 'div#app', 'section.panel', 'span.pill'],
      styles: { color: 'rgb(4, 120, 87)', fontSize: '13px', borderRadius: '999px' },
      attributes: { 'data-v-1a2b3c4d': '', class: 'pill', role: 'status' }, // Vue writes the scope id first
      component: { framework: 'vue', name: 'StatusPill', file: 'src/components/StatusPill.vue' },
      framework: 'vue',
    },
  },
  {
    name: 'Svelte development metadata',
    page: 'svelte-meta.html',
    rect: `document.querySelector('a.nav').getBoundingClientRect()`,
    expect: {
      element: 'a', role: 'link', name: 'Home',
      path: ['html', 'body', 'nav', 'a.nav'],
      styles: { color: 'rgb(234, 88, 12)', fontSize: '14px', display: 'inline' },
      component: { framework: 'svelte', name: 'Nav', file: 'src/lib/Nav.svelte', line: 3, column: 2 },
    },
  },
  {
    name: 'hostile DOM: a form whose controls shadow its methods',
    page: 'hostile.html',
    rect: `Element.prototype.getBoundingClientRect.call(document.getElementById('hostile'))`,
    point: `(() => { const b = Element.prototype.getBoundingClientRect.call(document.getElementById('hostile')); return { x: b.left + 8, y: b.top + 8 }; })()`,
    expect: {
      element: 'form', role: 'form', path: ['html', 'body', 'form#hostile.f'],
      attributes: { id: 'hostile', class: 'f' },
      styles: { width: '420px', backgroundColor: 'rgb(250, 250, 240)', display: 'block' },
      htmlStarts: '<form id="hostile" class="f">',
    },
  },
  {
    name: 'hostile DOM: an element whose own properties throw',
    page: 'hostile.html',
    rect: `Element.prototype.getBoundingClientRect.call(document.getElementById('trap'))`,
    expect: {
      element: 'div', text: 'A div whose own properties throw', path: ['html', 'body', 'div#trap.trap'],
      attributes: { id: 'trap', class: 'trap' }, styles: { color: 'rgb(10, 20, 30)', width: '200px', display: 'block' },
    },
  },
  {
    name: 'hostile DOM: SVG, where className is an object',
    page: 'hostile.html',
    rect: `document.querySelector('rect').getBoundingClientRect()`,
    expect: {
      element: 'rect', path: ['html', 'body', 'svg', 'rect.shape.wide'],
      styles: { display: 'inline', width: '200px' },
    },
  },
  {
    name: 'sensitive: a password field',
    page: 'sensitive.html',
    rect: `document.getElementById('pw').getBoundingClientRect()`,
    expect: {
      element: 'input', role: 'textbox', name: 'Password', path: ['html', 'body', 'form#login', 'input#pw'],
      attributes: { id: 'pw', type: 'password', name: 'pw', value: '[hidden by element-picker]' },
      styles: { fontSize: '14px' }, excludes: ['hunter2'], note: 'Form values are hidden',
    },
  },
  {
    name: 'sensitive: a form holding a hidden token, a text field and a textarea',
    page: 'sensitive.html',
    rect: `document.getElementById('login').getBoundingClientRect()`,
    point: `(() => { const b = document.getElementById('login').getBoundingClientRect(); return { x: b.left + 6, y: b.top + 6 }; })()`,
    expect: {
      element: 'form', path: ['html', 'body', 'form#login'], styles: { width: '360px' },
      excludes: ['tok-123', 'hunter2', 'textarea-secret', 'typed-before-load'], note: 'Form values are hidden',
      htmlStarts: '<form id="login" action="/login">',
    },
  },
  {
    name: 'sensitive: a textarea gives no text',
    page: 'sensitive.html',
    rect: `document.getElementById('msg').getBoundingClientRect()`,
    expect: { element: 'textarea', role: 'textbox', path: ['html', 'body', 'form#login', 'textarea#msg'], styles: { fontSize: '14px' }, excludes: ['textarea-secret'] },
  },
  {
    name: 'a modal dialog: the picker works above it',
    page: 'dialog.html',
    rect: `document.getElementById('inside').getBoundingClientRect()`,
    expect: { element: 'button', name: 'Inside the dialog', path: ['html', 'body', 'dialog#d', 'button#inside'], styles: { color: 'rgb(200, 0, 0)', fontSize: '16px' } },
  },
];

async function pickCase(cdp, base, c) {
  console.log(`- ${c.name}`);
  await open(cdp, base + c.page);
  if (c.setup) await cdp.eval(c.setup);
  const r = await cdp.eval(`(() => { const b = ${c.rect}; return { left: b.left, top: b.top, width: b.width, height: b.height }; })()`);
  const pt = c.point ? await cdp.eval(c.point) : { x: r.left + r.width / 2, y: r.top + r.height / 2 };
  const x = Math.round(pt.x);
  const y = Math.round(pt.y);
  const { result } = await startPick(cdp, { timeout: PICK_TIMEOUT_S });
  // Two moves: a pointer that does not move sends no pointermove.
  await move(cdp, x - 2, y - 2);
  await move(cdp, x, y);
  await frames(cdp);
  // Moves over an out-of-process (cross-origin) frame are hit-tested
  // asynchronously by the browser, so allow them a moment to arrive.
  let st = await cdp.eval('ElementPicker.state()');
  for (let i = 0; i < 20 && st.picking && !st.box; i++) {
    await sleep(25);
    st = await cdp.eval('ElementPicker.state()');
  }
  ok(st.picking, `${c.name}: picking`);
  ok(st.box && near(st.box.left, r.left) && near(st.box.top, r.top) && near(st.box.width, r.width) && near(st.box.height, r.height),
    `${c.name}: the highlight covers the element`, { box: st.box, rect: r, moves: st.moves });
  ok(st.label === (c.label || c.expect.element), `${c.name}: the highlight's label`, st.label);
  if (c.shot) await shot(cdp, c.shot, { x: 0, y: 0, width: 640, height: 260 });
  await click(cdp, x, y);
  const json = await result;
  ok(typeof json === 'string', `${c.name}: the promise resolves with JSON`, json);
  if (typeof json !== 'string') return;
  const pick = JSON.parse(json);
  const e = c.expect;
  const errors = validate(SCHEMA, pick);
  ok(errors.length === 0, `${c.name}: valid against the schema`, errors);
  ok(json === JSON.stringify(pick, null, 2), `${c.name}: the JSON is the record's pretty form`);
  ok(pick.source === 'web' && pick.version === 1, `${c.name}: source and version`);
  ok(pick.element === e.element, `${c.name}: element`, pick.element);
  if (e.label) ok(pick.label === e.label, `${c.name}: label`, pick.label);
  for (const k of ['name', 'role', 'text']) if (k in e) ok(pick[k] === e[k], `${c.name}: ${k}`, pick[k]);
  ok(JSON.stringify(pick.path) === JSON.stringify(e.path), `${c.name}: path`, pick.path);
  for (const [k, v] of Object.entries(e.styles || {})) ok(pick.styles[k] === v, `${c.name}: style ${k}`, `${pick.styles[k]} (expected ${v})`);
  if (!e.fallback) ok(JSON.stringify(Object.keys(pick.styles)) === JSON.stringify(await cdp.eval('ElementPicker.styleKeys')), `${c.name}: the fixed style list, in order`);
  if (e.attributes) ok(JSON.stringify(pick.attributes) === JSON.stringify(e.attributes), `${c.name}: attributes in document order`, pick.attributes);
  if (e.noNotes) ok(pick.notes.length === 0, `${c.name}: no notes`, pick.notes);
  const pr = pick.rect;
  ok(pr.space === 'viewport' && near(pr.left, r.left) && near(pr.top, r.top) && near(pr.width, r.width) && near(pr.height, r.height),
    `${c.name}: rect within a pixel`, { pick: pr, page: r });
  if (e.component) ok(JSON.stringify(pick.component) === JSON.stringify(e.component), `${c.name}: component`, pick.component);
  if (e.noComponent) ok(!('component' in pick), `${c.name}: no component`, pick.component);
  if (e.framework) ok(pick.context.framework === e.framework, `${c.name}: context.framework`, pick.context.framework);
  if (e.note) ok(pick.notes.some((n) => n.includes(e.note)), `${c.name}: note`, pick.notes);
  if (e.frameUrl) ok((pick.context.frame_url || '').endsWith(e.frameUrl), `${c.name}: frame url`, pick.context.frame_url);
  if (e.htmlStarts) ok((pick.html || '').startsWith(e.htmlStarts), `${c.name}: html`, pick.html);
  for (const secret of e.excludes || []) ok(!json.includes(secret), `${c.name}: the pick does not contain ${secret}`);
  ok(pick.context.url === base + c.page && pick.context.viewport.width === 1280, `${c.name}: context`, pick.context);
  ok(!Number.isNaN(Date.parse(pick.picked_at)), `${c.name}: picked_at`);
  await sleep(50);
  ok((await cdp.eval('window.__clicks')) === 0, `${c.name}: the page did not get the click`);
  if (c.frameClicks) ok((await cdp.eval(c.frameClicks)) === 0, `${c.name}: the frame did not get the click`);
  ok((await cdp.eval(`document.querySelectorAll('[data-element-picker]').length`)) === 0, `${c.name}: the picker removed everything it added`);
  ok((await cdp.eval('ElementPicker.isPicking()')) === false, `${c.name}: picking has stopped`);
  ok((await cdp.eval(`[...document.querySelectorAll('iframe')].every(f => !f.hasAttribute('style'))`)) === true,
    `${c.name}: frames got their own style back`);
  const md = await cdp.eval(`ElementPicker.toMarkdown(${json})`);
  if (SHOTS && c.shot) fs.writeFileSync(path.join(SHOTS, c.shot.replace(/\.png$/, '.md')), md);
  ok(md.includes('#### PATH\n`' + e.path.join(' > ')), `${c.name}: Markdown path`);
}

async function cancelCases(cdp, base) {
  console.log('- Esc cancels');
  await open(cdp, base + 'plain.html');
  let { result } = await startPick(cdp, { timeout: PICK_TIMEOUT_S });
  await move(cdp, 100, 60);
  await frames(cdp);
  await cdp.send('Input.dispatchKeyEvent', { type: 'keyDown', key: 'Escape', code: 'Escape', windowsVirtualKeyCode: 27 });
  await cdp.send('Input.dispatchKeyEvent', { type: 'keyUp', key: 'Escape', code: 'Escape', windowsVirtualKeyCode: 27 });
  ok((await result) === null, 'Esc resolves with null');
  await sleep(50);
  ok((await cdp.eval(`document.querySelectorAll('[data-element-picker]').length`)) === 0, 'Esc: nothing left behind');

  console.log('- a right click cancels, and the page gets no context menu');
  await cdp.eval(`window.__menus = 0; document.addEventListener('contextmenu', () => window.__menus++)`);
  ({ result } = await startPick(cdp, { timeout: PICK_TIMEOUT_S }));
  const r = await cdp.eval(`(() => { const b = document.querySelector('#save').getBoundingClientRect(); return { x: b.left + 5, y: b.top + 5 }; })()`);
  await move(cdp, r.x, r.y);
  await click(cdp, r.x, r.y, 'right');
  ok((await result) === null, 'a right click resolves with null');
  await sleep(700);
  ok((await cdp.eval('window.__menus')) === 0, 'the page saw no contextmenu event');
  ok((await cdp.eval('window.__clicks')) === 0, 'the page saw no click');
  ok((await cdp.eval(`document.querySelectorAll('[data-element-picker]').length`)) === 0, 'right click: nothing left behind');

  console.log('- the timeout cancels');
  const t0 = Date.now();
  ({ result } = await startPick(cdp, { timeout: 1 }));
  ok((await result) === null, 'the timeout resolves with null');
  const took = Date.now() - t0;
  ok(took >= 900 && took < 3000, 'the timeout took about a second', took);

  console.log('- format markdown, and pickAt without the UI');
  ({ result } = await startPick(cdp, { timeout: PICK_TIMEOUT_S, format: 'markdown' }));
  const s = await cdp.eval(`(() => { const b = document.querySelector('#save').getBoundingClientRect(); return { x: b.left + 10, y: b.top + 10 }; })()`);
  await move(cdp, s.x - 2, s.y);
  await move(cdp, s.x, s.y);
  await frames(cdp);
  await click(cdp, s.x, s.y);
  const md = await result;
  ok(typeof md === 'string' && md.startsWith('### Picked element: `<button>`'), 'format markdown resolves with Markdown', md && md.slice(0, 60));
  const at = await cdp.eval(`ElementPicker.pickAt(${s.x}, ${s.y})`);
  ok(at && at.element === 'button' && at.path.at(-1) === 'button#save.btn.btn-primary', 'pickAt picks without UI', at && at.path);

  console.log('- the bookmarklet');
  const url = bookmarklet(PICKER_SRC);
  ok(url.startsWith('javascript:'), 'the bookmarklet is a javascript: URL');
  await open(cdp, base + 'plain.html');
  await cdp.eval(decodeURIComponent(url.slice('javascript:'.length)));
  ok(await cdp.eval('ElementPicker.isPicking()'), 'the bookmarklet starts picking');
  await frames(cdp);
  await sleep(30);
  const bs = await cdp.eval(`(() => { const b = document.querySelector('#save').getBoundingClientRect(); return { x: b.left + 10, y: b.top + 10 }; })()`);
  await move(cdp, bs.x - 2, bs.y);
  await move(cdp, bs.x, bs.y);
  await frames(cdp);
  await click(cdp, bs.x, bs.y);
  await sleep(150);
  const bmCard = await cdp.eval('ElementPicker.uiText()');
  ok(bmCard.includes('<button>') && bmCard.includes('PATH'), 'the bookmarklet shows the card after a pick');
  ok((await cdp.eval('window.__clicks')) === 0, 'the bookmarklet\'s pick did not reach the page');
  await cdp.eval('ElementPicker.closeCard()');

  console.log('- the card after a pick');
  ({ result } = await startPick(cdp, { timeout: PICK_TIMEOUT_S, card: true }));
  await move(cdp, s.x + 2, s.y);
  await move(cdp, s.x, s.y);
  await frames(cdp);
  await click(cdp, s.x, s.y);
  await result;
  await sleep(50);
  const cardText = await cdp.eval('ElementPicker.uiText()');
  ok((await cdp.eval(`[...document.querySelectorAll('[data-element-picker]')].every(h => h.shadowRoot === null)`)) === true, 'the page cannot open the card\'s shadow root');
  for (const part of ['<button>', 'ELEMENT', 'PATH', 'ATTRIBUTES', 'COMPUTED STYLES', 'POSITION & SIZE']) ok(cardText.includes(part), `the card shows ${part}`);
  // Hovering the tag opens the card.
  const chipBox = (await cdp.eval('ElementPicker.cardState()')).chip;
  const chip = { x: chipBox.left + 12, y: chipBox.top + chipBox.height / 2 };
  await move(cdp, chip.x - 1, chip.y);
  await move(cdp, chip.x, chip.y);
  await sleep(100);
  const cardOpen = (await cdp.eval('ElementPicker.cardState()')).open;
  ok(cardOpen === true, 'hovering the tag opens the card', cardOpen);
  await shot(cdp, 'web-card.png', { x: 0, y: 0, width: 640, height: 640 });
  await cdp.send('Input.dispatchKeyEvent', { type: 'keyDown', key: 'Escape', code: 'Escape', windowsVirtualKeyCode: 27 });
  await sleep(50);
  ok((await cdp.eval(`document.querySelectorAll('[data-element-picker]').length`)) === 0, 'Esc closes the card');
}

// Moves to the centre of the box `rectExpr` (evaluated in the page) and
// clicks there; `send` runs the start expression (in the page's world, or
// an isolated one).
async function pickByUi(cdp, rectExpr, startExpr, contextId) {
  const r = await cdp.eval(`(() => { const b = ${rectExpr}; return { x: b.left + b.width / 2, y: b.top + b.height / 2 }; })()`);
  const pending = cdp.send('Runtime.evaluate', { expression: startExpr, awaitPromise: true, returnByValue: true, contextId });
  const picking = `ElementPicker.isPicking()`;
  for (let i = 0; i < 40; i++) {
    const v = await cdp.send('Runtime.evaluate', { expression: picking, returnByValue: true, contextId });
    if (v.result && v.result.value) break;
    await sleep(25);
  }
  await frames(cdp);
  await sleep(30);
  await move(cdp, Math.round(r.x) - 2, Math.round(r.y));
  await move(cdp, Math.round(r.x), Math.round(r.y));
  await frames(cdp);
  return { point: r, result: pending };
}

async function robustnessCases(cdp, base) {
  console.log('- a capture that throws still ends the pick, with a note');
  await open(cdp, base + 'plain.html');
  await cdp.eval(PICKER_SRC);
  let { point, result } = await pickByUi(cdp, `document.querySelector('#save').getBoundingClientRect()`, `ElementPicker.start({ timeout: 8, testFailCapture: true })`);
  await click(cdp, Math.round(point.x), Math.round(point.y));
  let r = await result;
  const failed = JSON.parse(r.result.value);
  ok(failed.element === 'button' && failed.notes.some((n) => n.includes('could not read this element fully')), 'the fallback pick has the tag and a note', failed);
  ok(validate(SCHEMA, failed).length === 0, 'the fallback pick is valid', validate(SCHEMA, failed));
  await sleep(50);
  ok((await cdp.eval(`document.querySelectorAll('[data-element-picker]').length`)) === 0, 'the page is not left covered');
  ok((await cdp.eval('window.__clicks')) === 0, 'the click did not reach the page');
  ok((await cdp.eval('ElementPicker.defaultTimeout')) === 30, 'picking stops after 30 s when no timeout is given');

  console.log('- URLs lose their query values and fragment unless asked');
  await open(cdp, base + 'plain.html?token=abc123&x=1#section-secret');
  await cdp.eval(PICKER_SRC);
  const at = await cdp.eval(`(() => { const b = document.querySelector('#save').getBoundingClientRect(); return { x: b.left + 5, y: b.top + 5 }; })()`);
  const scrubbed = await cdp.eval(`ElementPicker.pickAt(${at.x}, ${at.y})`);
  ok(scrubbed.context.url === base + 'plain.html?token=&x=', 'query values and the fragment are removed', scrubbed.context.url);
  ok(!JSON.stringify(scrubbed).includes('abc123') && !JSON.stringify(scrubbed).includes('section-secret'), 'no query value or fragment anywhere in the pick');
  ok(scrubbed.notes.some((n) => n.includes('Query values and the fragment were removed')), 'a note says so');
  const kept = await cdp.eval(`ElementPicker.pickAt(${at.x}, ${at.y}, { keepQuery: true })`);
  ok(kept.context.url === base + 'plain.html?token=abc123&x=1#section-secret', 'keepQuery keeps them', kept.context.url);

  console.log('- text typed into a React-controlled input stays out');
  await open(cdp, base + 'react.html');
  await cdp.eval(PICKER_SRC);
  await cdp.eval(`document.getElementById('controlled').focus()`);
  await cdp.send('Input.insertText', { text: 'secret-typed' });
  await sleep(50);
  const mirrored = await cdp.eval(`document.getElementById('controlled').getAttribute('value')`);
  ok(mirrored === 'secret-typed', 'React 18 mirrors typed text into the value attribute (what this test guards against)', mirrored);
  ({ point, result } = await pickByUi(cdp, `document.getElementById('controlled').getBoundingClientRect()`, `ElementPicker.start({ timeout: 8 })`));
  await click(cdp, Math.round(point.x), Math.round(point.y));
  r = await result;
  ok(typeof r.result.value === 'string' && !r.result.value.includes('secret-typed'), 'the pick of a controlled input does not contain what was typed');
  ok(JSON.parse(r.result.value).attributes.value === '[hidden by element-picker]', 'its value attribute is the marker');
}

// The extension runs the picker in an isolated world and asks the page's
// world only for component data, which it takes as untrusted.
async function isolatedCases(cdp, base) {
  async function world() {
    const tree = await cdp.send('Page.getFrameTree');
    const w = await cdp.send('Page.createIsolatedWorld', { frameId: tree.frameTree.frame.id, worldName: 'element-picker-test' });
    const inWorld = async (expression, awaitPromise = false) => {
      const r = await cdp.send('Runtime.evaluate', { expression, contextId: w.executionContextId, returnByValue: true, awaitPromise });
      if (r.exceptionDetails) throw new Error(`isolated world threw: ${r.exceptionDetails.exception?.description || r.exceptionDetails.text}`);
      return r.result.value;
    };
    await inWorld(PICKER_SRC);
    return { id: w.executionContextId, inWorld };
  }

  console.log('- isolated world: the page cannot see, forge or drive the picker');
  await open(cdp, base + 'react.html');
  let w = await world();
  ok((await cdp.eval('typeof ElementPicker')) === 'undefined', 'the page\'s world has no ElementPicker');
  // The page forges an ElementPicker and patches the DOM in its own world.
  await cdp.eval(`window.ElementPicker = { version: '0.1.0', start: () => Promise.resolve('{"forged":true}'),
    componentOfMarked: () => ({ framework: 'react', name: 'N'.repeat(5000), file: { evil: 1 }, line: -3, column: 2.5, extra: 'x' }) };
    Element.prototype.getAttribute = function () { return 'evil'; };`);
  let { point, result } = await pickByUi(cdp, `document.querySelector('button.save').getBoundingClientRect()`, `ElementPicker.start({ timeout: 8 })`, w.id);
  await cdp.eval(`(() => { const h = document.querySelector('[data-element-picker]'); const o = { bubbles: true, clientX: ${Math.round(point.x)}, clientY: ${Math.round(point.y)}, button: 0 };
    h.dispatchEvent(new MouseEvent('mousedown', o)); h.dispatchEvent(new MouseEvent('click', o));
    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true })); })()`);
  ok((await w.inWorld('ElementPicker.isPicking()')) === true, 'synthetic clicks and Esc from the page do nothing');
  await click(cdp, Math.round(point.x), Math.round(point.y));
  let r = await result;
  let pick = JSON.parse(r.result.value);
  ok(pick.attributes.class === 'save' && pick.path.at(-1) === 'button.save', 'a patched Element.prototype in the page does not reach the isolated picker', pick.attributes);
  ok(!pick.component, 'the isolated world cannot see React\'s data by itself');
  await w.inWorld(`ElementPicker.markLast('probe-1')`);
  await cdp.eval(PICKER_SRC); // the extension injects picker.js into the page's world for the lookup
  const forged = await cdp.eval(`ElementPicker.componentOfMarked('probe-1')`);
  const accepted = JSON.parse(await w.inWorld(`JSON.stringify(ElementPicker.acceptComponent(${JSON.stringify(pick)}, ${JSON.stringify(forged)}))`));
  ok(accepted.component.name.length === 200 && !('file' in accepted.component) && !('line' in accepted.component) && accepted.component.column === 2,
    'forged component data is checked and cut', accepted.component);
  ok(validate(SCHEMA, accepted).length === 0, 'the record stays valid', validate(SCHEMA, accepted));
  await w.inWorld('ElementPicker.unmarkLast()');
  ok((await cdp.eval(`document.querySelectorAll('[data-element-picker-probe]').length`)) === 0, 'the probe mark is removed');

  console.log('- isolated world: the component comes from the page\'s world');
  await open(cdp, base + 'react.html');
  w = await world();
  ({ point, result } = await pickByUi(cdp, `document.querySelector('button.save').getBoundingClientRect()`, `ElementPicker.start({ timeout: 8 })`, w.id));
  await click(cdp, Math.round(point.x), Math.round(point.y));
  r = await result;
  pick = JSON.parse(r.result.value);
  await w.inWorld(`ElementPicker.markLast('probe-2')`);
  await cdp.eval(PICKER_SRC);
  const raw = await cdp.eval(`ElementPicker.componentOfMarked('probe-2')`);
  const honest = JSON.parse(await w.inWorld(`JSON.stringify(ElementPicker.acceptComponent(${JSON.stringify(pick)}, ${JSON.stringify(raw)}))`));
  ok(JSON.stringify(honest.component) === JSON.stringify({ framework: 'react', name: 'SaveButton', file: 'src/SaveButton.jsx', line: 4, column: 10 }),
    'the component arrives through the probe', honest.component);
  await w.inWorld('ElementPicker.unmarkLast()');
}

async function browserTests() {
  const exe = findBrowser();
  if (!exe) {
    ok(false, 'a browser to test with (set EDGE_PATH)');
    return;
  }
  const server = await serve();
  const port = server.address().port;
  const base = `http://127.0.0.1:${port}/fixtures/`;
  let b;
  try {
    b = await launch(exe);
    console.log(`\npicker.js in ${b.product} (headless, scratch profile)`);
    const cdp = await Cdp.connect(b.pageWs);
    await cdp.send('Page.enable');
    await cdp.send('Emulation.setDeviceMetricsOverride', { width: 1280, height: 800, deviceScaleFactor: 1, mobile: false });
    await cdp.send('Runtime.enable');
    for (const c of CASES) await pickCase(cdp, base, c);
    await cancelCases(cdp, base);
    await robustnessCases(cdp, base);
    await isolatedCases(cdp, base);
    const browser = await Cdp.connect(b.browserWs);
    await browser.send('Browser.close').catch(() => {});
  } finally {
    server.close();
    if (b) {
      await sleep(300);
      try { b.child.kill(); } catch { /* gone */ }
      for (let i = 0; i < 10; i++) {
        try { fs.rmSync(b.profile, { recursive: true, force: true }); break; } catch { await sleep(300); }
      }
    }
  }
}

// Part 3: the extension loads in a scratch profile (Extensions.loadUnpacked
// over a DevTools pipe) and its service worker starts with the documented
// permissions. A pick through it needs a real toolbar click (activeTab), so
// that part is not automated.
async function extensionTest(exe) {
  console.log('\nthe extension loads');
  const profile = fs.mkdtempSync(path.join(os.tmpdir(), 'element-picker-ext-'));
  const child = spawn(exe, ['--headless=new', '--remote-debugging-pipe', '--enable-unsafe-extension-debugging',
    `--user-data-dir=${profile}`, '--no-first-run', '--no-default-browser-check', 'about:blank'],
  { stdio: ['ignore', 'ignore', 'ignore', 'pipe', 'pipe'] });
  const out = child.stdio[3];
  const inp = child.stdio[4];
  let buf = '';
  let n = 0;
  const waiters = new Map();
  inp.on('data', (d) => {
    buf += d.toString();
    let i;
    while ((i = buf.indexOf('\0')) >= 0) {
      const m = JSON.parse(buf.slice(0, i));
      buf = buf.slice(i + 1);
      if (m.id && waiters.has(m.id)) { waiters.get(m.id)(m); waiters.delete(m.id); }
    }
  });
  const send = (method, params = {}, sessionId) => new Promise((resolve) => {
    const id = ++n;
    waiters.set(id, resolve);
    out.write(JSON.stringify({ id, method, params, sessionId }) + '\0');
  });
  try {
    const loaded = await send('Extensions.loadUnpacked', { path: path.join(REPO, 'extension') });
    ok(loaded.result && loaded.result.id, 'Extensions.loadUnpacked accepts the extension', loaded.error);
    if (!loaded.result) return;
    let sw;
    for (let i = 0; i < 30 && !sw; i++) {
      const t = await send('Target.getTargets');
      sw = t.result.targetInfos.find((x) => x.type === 'service_worker' && x.url.includes(loaded.result.id));
      if (!sw) await sleep(100);
    }
    ok(sw && sw.url.endsWith('/background.js'), 'its service worker starts');
    if (!sw) return;
    const a = await send('Target.attachToTarget', { targetId: sw.targetId, flatten: true });
    // The worker may still be starting: ask until it answers.
    let v = null;
    for (let i = 0; i < 30 && !v; i++) {
      const e = await send('Runtime.evaluate', {
        expression: 'JSON.stringify({ p: chrome.runtime.getManifest().permissions, h: chrome.runtime.getManifest().host_permissions || [], l: chrome.action.onClicked.hasListeners() })',
        returnByValue: true,
      }, a.result.sessionId);
      const value = e.result && e.result.result && e.result.result.value;
      if (typeof value === 'string') v = JSON.parse(value); else await sleep(100);
    }
    ok(v, 'the service worker answers');
    if (!v) return;
    ok(JSON.stringify(v.p) === JSON.stringify(['activeTab', 'scripting', 'clipboardWrite', 'storage']) && v.h.length === 0,
      'the browser grants exactly the documented permissions', v);
    ok(v.l === true, 'the toolbar button has its listener');
  } finally {
    await Promise.race([send('Browser.close'), sleep(1000)]);
    await sleep(300);
    try { child.kill(); } catch { /* gone */ }
    for (let i = 0; i < 10; i++) {
      try { fs.rmSync(profile, { recursive: true, force: true }); break; } catch { await sleep(300); }
    }
  }
}

const watchdog = setTimeout(() => {
  console.log(`FAIL the tests took longer than ${OVERALL_TIMEOUT_MS / 1000} s`);
  process.exit(1);
}, OVERALL_TIMEOUT_MS);

try {
  offlineTests();
  if (!process.argv.includes('--offline')) {
    await browserTests();
    const exe = findBrowser();
    if (exe) await extensionTest(exe);
  }
} catch (e) {
  failures++;
  console.log(`FAIL ${e.stack || e}`);
}
clearTimeout(watchdog);
console.log(`\n${passes} passed, ${failures} failed`);
process.exit(failures ? 1 : 0);
