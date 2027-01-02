// The harness on plugins that are broken on purpose: each check has to see what it is there for, and leave a sound plugin alone.
import { test } from 'node:test'
import assert from 'node:assert/strict'
import { chmodSync, existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, utimesSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { spawn, spawnSync } from 'node:child_process'
import { pathToFileURL } from 'node:url'
import { BUNDLE_ALLOW, CATEGORIES, ROOT, languages, readJson, walk } from '../lib.mjs'
import { SECRET, attack, cutOff, madeHtml, spoil } from '../harness/attack.mjs'
import { report } from '../harness/check.mjs'
import { codeFindings, lints } from '../harness/code.mjs'
import { SLOW_START_MS, answerFindings, dataFindings, processFindings } from '../harness/contract.mjs'
import { judge, readDebt, writeDebt } from '../harness/debt.mjs'
import { portOf, setAttached, stageOf } from '../harness/dev.mjs'
import { drift, shared, sync } from '../harness/drift.mjs'
import { choose, criteria, evidence, groupsFor, joined, keyOf, partsOf, promptOf, roles, score, settle, unseen } from '../harness/evaluate.mjs'
import { FAINT, NARROW, SMALL, styleCounts } from '../harness/look.mjs'
import { makePlugin } from '../harness/new.mjs'
import { framePolicy } from '../harness/policy.mjs'
import { quickest, sqliteOf, startPlugin } from '../harness/proc.mjs'
import { RULES, count } from '../harness/rules.mjs'
import { MOST_IDLE, SLOW_CALL_MS, SLOW_SCREEN_MS, findChrome, openChrome, screenFindings, widgetFindings } from '../harness/screen.mjs'
import { safetyFindings } from '../harness/safety.mjs'
import { calledMethods, calledWith } from '../harness/source.mjs'
import { copyFiles } from '../harness/stage.mjs'
import { KIT_CORE, KIT_PLACE, screenFindings as sourceFindings, staticFindings } from '../harness/static.mjs'
import { film, outOfDate, videoPictures } from '../harness/video.mjs'
import { verifyPlugin } from '../verify-plugin.mjs'

const scratch = (t) => { const d = mkdtempSync(join(tmpdir(), 'harness-test-')); t.after(() => rmSync(d, { recursive: true, force: true })); return d }
const put = (dir, files) => { for (const [f, text] of Object.entries(files)) { mkdirSync(join(dir, f, '..'), { recursive: true }); writeFileSync(join(dir, f), text) } }
const rulesOf = (findings) => [...new Set(findings.map((f) => f.rule))].sort()
const inSource = (src, name = 'ui/main.js') => rulesOf(sourceFindings(name, src))

test('the files of a screen: what the assistant could not see', () => {
  assert.deepEqual(inSource("h('button', { class: 'x', onclick: go }, svg('trash'))"), ['unnamed'])
  assert.deepEqual(inSource("h('span', { class: 'link', onclick: go }, t('more'))"), ['unseen'])
  assert.deepEqual(inSource("h('button', { class: on ? 'tab on' : 'tab', onclick: go }, t('all'))"), ['unmarked'])
  assert.deepEqual(inSource("h('input', { type: 'password', 'aria-label': t('key') })"), ['open_secret'])
  assert.deepEqual(inSource('<button class="x"><svg></svg></button>', 'ui/index.html'), ['unnamed'])
  assert.deepEqual(inSource('box.innerHTML = `<div onclick="go()">${name}</div>`'), ['unseen'])
})

test('the files of a screen: what is sound, or cannot be told, is left alone', () => {
  for (const src of [
    "h('button', { 'aria-label': t('delete'), onclick: go }, svg('trash'))",
    "h('button', { onclick: go }, svg('trash'), t('delete'))",
    "h('button', { class: on ? 'tab on' : 'tab', 'aria-pressed': String(on), onclick: go }, t('all'))",
    "h('input', { type: 'password', 'aria-label': t('key'), 'data-tting-private': '' })",
    "h('button', { ...props, onclick: go }, svg('trash'))",
    "const b = h('button', { onclick: go }, svg('fold')); b.setAttribute('aria-label', t('fold'))",
    "// h('button', { onclick: go }, svg('trash'))",
    "h('li', { onclick: go }, h('button', { onclick: go }, t('open')))",
  ]) assert.deepEqual(inSource(src), [], src)
  assert.deepEqual(calledMethods("call('state'); call('add', { a: 1 }); call('make.' + x); // call('old')\nother.call('no')"), ['state', 'add'])
})

test('the files: dialogs of the browser, motion, the page and the tests', (t) => {
  const found = (files, m = {}) => {
    const dir = scratch(t)
    put(dir, { 'about/about.json': '{}', 'about/en.json': '{"need":"Needs FFmpeg."}', 'locales/en.json': '{"description":"Uses git."}', 'src/tests.rs': '#[test]\nfn a() {}', ...files })
    return rulesOf(staticFindings(dir, { id: 'x', apps: { 'tting-os': '0.1.0' }, ...m }))
  }
  const calm = '@media (prefers-reduced-motion: reduce) { * { animation: none } }'
  assert.deepEqual(found({}), [])
  assert.deepEqual(found({ 'ui/a.js': "if (confirm('Sure?')) go()" }), ['browser_dialog'])
  assert.deepEqual(found({ 'ui/a.js': 'window.alert(1)' }), ['browser_dialog'])
  assert.deepEqual(found({ 'ui/a.js': "card.confirm(); // alert(1)\nconst x = 'prompt(1)'" }), [])
  assert.deepEqual(found({ 'ui/a.js': 'const confirm = (x) => ask(x)', 'ui/b.js': 'confirm(1)' }), [], 'one of its own by that name')
  assert.deepEqual(found({ 'ui/a.css': `.a { transition: all .2s } ${calm}` }), ['moves_all'])
  assert.deepEqual(found({ 'ui/a.css': '.a { transition: color .2s }' }), ['moves_on'])
  assert.deepEqual(found({ 'ui/a.css': '.a { transition: color .2s }', 'ui/b.css': calm }), [])
  assert.deepEqual(found({ 'ui/a.css': '/* transition: all 1s */ .a { transition: none; --transition: all 1s }' }), [])
  assert.deepEqual(found({}, { permissions: { run: ['ffmpeg', 'git'] } }), [], 'the page says one and the description the other')
  assert.deepEqual(found({}, { permissions: { run: ['ffmpeg', 'uv'] } }), ['untold'])
  assert.deepEqual(found({ 'src/tests.rs': 'fn a() {}' }), ['no_tests'])
  assert.deepEqual(found({ 'src/tests.rs': '', 'tests/a.rs': '#[tokio::test]\nasync fn a() {}' }), [])
  const bare = scratch(t)
  assert.deepEqual(rulesOf(staticFindings(bare, { id: 'x', apps: { 'tting-os': '0.1.0' } })), ['no_page'])
})

test('clippy: once for each place, and only what is the plugin\'s own', () => {
  const says = (code, file, level = 'warning') => JSON.stringify({ reason: 'compiler-message', message: { level, message: 'text', code: code && { code }, spans: [{ is_primary: true, file_name: file, line_start: 7 }] } })
  const out = [says('clippy::needless_return', 'src/a.rs'), says('clippy::needless_return', 'src/a.rs'), says('dead_code', 'src/a.rs'), says('clippy::x', '../../kit/rust/src/lib.rs'), says('clippy::x', '/home/me/.cargo/a.rs'), says(null, 'src/a.rs'), says('E0308', 'src\\b.rs', 'error'), '{"reason":"build-finished"}', 'not json'].join('\n')
  assert.deepEqual(lints(out).map((l) => `${l.lint} ${l.file}:${l.line}`), ['needless_return src/a.rs:7', 'dead_code src/a.rs:7', 'E0308 src/b.rs:7'])
})

test('the code of a server: its tests, clippy, and what is measured outside the tests', { skip: spawnSync('cargo', ['clippy', '--version']).status !== 0 && 'no clippy here' }, async (t) => {
  const at = scratch(t)
  put(at, {
    'Cargo.toml': '[package]\nname = "harness_probe"\nversion = "0.1.0"\nedition = "2024"\n[workspace]\n',
    'Cargo.lock': 'version = 4\n\n[[package]]\nname = "harness_probe"\nversion = "0.1.0"\n',
    'src/main.rs': `fn main() {
    println!("{}", first("1"));
}
fn first(s: &str) -> i32 {
    return s.parse().unwrap();
}
#[cfg(test)]
mod tests {
    #[test]
    fn works() {
        assert_eq!(super::first("1"), "1".parse().unwrap());
    }
    #[test]
    fn breaks() {
        assert_eq!(super::first("1"), 2);
    }
}
`,
  })
  const { findings, measured } = await codeFindings(at)
  assert.deepEqual(findings.map((f) => `${f.rule} ${f.line ?? ''} ${f.text.split(':')[0]}`), ['test_fails  tests', 'lint 5 needless_return'])
  assert.deepEqual(measured, { tests_passed: 1, tests_failed: 1, functions_over_100_lines: [], unwrap_outside_tests: ['src/main.rs:5'], lines: 7, largest_files: ['src/main.rs 7'], sql_put_together: [] })
})

const SOUND = {
  methods: ['state', 'add', 'delete', 'rev', 'share.total'],
  tools: [
    { name: 'x_list', description: 'Lists.', inputSchema: { type: 'object' }, covers: ['state'] },
    { name: 'x_edit', description: 'Edits.', inputSchema: { type: 'object' }, ask: ['delete'], covers: ['add', 'delete'] },
  ],
  asks: ['delete'], left_out: { rev: 'The screen asks it to see whether something changed.' },
}
const MANIFEST = { id: 'x', provides: [{ method: 'share.total', about: 'x' }] }
/** The same, as the second version of the contract asks for it. */
const FULL = {
  ...SOUND, methods: ['state', 'add', 'delete', 'rev', 'x_list', 'sample.load'], left_out: { ...SOUND.left_out, 'sample.load': 'Fills the screen.' },
  tools: [{ ...SOUND.tools[0], annotations: { readOnlyHint: true } }, SOUND.tools[1]],
  data: { a: { reads: ['x_list'], changes: ['x_edit'], why: '' } },
}
const FULL_MANIFEST = { id: 'x', provides: [{ method: 'x_list', about: 'x' }] }

test('the answer to activate', () => {
  const found = (change, called) => rulesOf(answerFindings({ ...structuredClone(SOUND), ...change }, MANIFEST, called))
  assert.deepEqual(found({}, ['state', 'total']), [])
  assert.deepEqual(found({ tools: [] }), ['no_tools', 'uncovered'])
  assert.deepEqual(found({ asks: undefined }), ['no_asks'])
  assert.deepEqual(found({ left_out: {} }), ['uncovered'])
  assert.deepEqual(found({ left_out: { rev: ' ' } }), ['uncovered'])
  assert.deepEqual(found({ asks: ['delete', 'gone'] }), ['stray'])
  assert.deepEqual(found({ methods: [...SOUND.methods, 'mail.send'], left_out: { ...SOUND.left_out, 'mail.send': 'By hand only.' } }), ['unasked'])
  assert.deepEqual(found({}, ['nothing']), ['undeclared_call'])
  for (const wrong of [{ name: 'X-List' }, { name: 'x__list' }, { description: '' }, { inputSchema: {} }, { ask: 'delete' }, { name: 'x_edit' }]) {
    assert.deepEqual(found({ tools: [{ ...SOUND.tools[0], ...wrong }, SOUND.tools[1]] }), ['bad_tool'], JSON.stringify(wrong))
  }
})

test('the data: every table has its tools, and other plugins get a tool', () => {
  const said = (data, tables = ['a'], m = FULL_MANIFEST, change = {}) => dataFindings({ ...structuredClone(FULL), data, ...change }, m, tables).map((f) => `${f.rule}: ${f.text}`).join('\n')
  const { a } = FULL.data
  assert.equal(said({ a }), '')
  assert.match(said({ a }, ['a', 'b']), /^unreached: the table "b" is not in `data`/)
  assert.match(said({ a, b: a }), /names "b", which is no table/)
  assert.equal(said({ a, b: a }, null), '', 'nobody looked into the storage')
  assert.match(said({ a: { reads: ['x_list'], changes: [] } }), /no tool changes "a"/)
  assert.equal(said({ a: { reads: ['x_list'], changes: [], why: 'The plugin fills it.' } }), '')
  assert.match(said({ a: { ...a, reads: ['x_edit'] } }), /"x_edit" can change things/)
  assert.match(said({ a: { ...a, changes: ['x_list'] } }), /"x_list" only reads/)
  assert.match(said({ a: { ...a, changes: ['x_gone'] } }), /no tool "x_gone"/)
  const gives = (method) => ({ provides: [{ method }] })
  assert.match(said({ a }, ['a'], gives('share.total')), /^not_a_tool: .*no tool of the plugin/)
  assert.match(said({ a }, ['a'], gives('x_edit')), /which can change things/)
  assert.match(said({ a }, ['a'], FULL_MANIFEST, { methods: ['state'] }), /`methods` does not name it/)
})

/** A plugin server in one file. `broken` is what it does wrong. */
const server = (broken) => `#!/usr/bin/env node
import { createInterface } from 'node:readline'
const broken = ${JSON.stringify(broken)}
const answer = ${JSON.stringify(broken === 'unreached' ? { ...FULL, data: {} } : FULL)}
const mcp = process.argv[2] === 'mcp'
if (broken === 'no_start') { console.error('no storage'); process.exit(1) }
if (broken === 'mcp_down' && mcp) process.exit(1)
if (broken === 'noise' && !mcp) console.log('starting')
const out = (id, v) => process.stdout.write(JSON.stringify({ jsonrpc: '2.0', id, ...v }) + '\\n')
const no = { error: { code: -32000, message: 'no' } }
const methods = {
  initialize: () => ({ result: {} }),
  'tools/list': () => ({ result: { tools: [{ name: 'x_edit', inputSchema: { properties: { action: { enum: broken === 'mcp_asks' ? ['add', 'delete'] : ['add'] } } } }] } }),
  activate: () => ({ result: answer }),
  call: (p) => (broken === 'takes_unknown' || (answer.methods.includes(p.method) && !(broken === 'sample_fails' && p.method === 'sample.load')) ? { result: { rows: [] } } : no),
  tool: (p) => (broken === 'runs_unasked' && p.name === 'x_edit' ? { result: {} } : no),
  lang_changed: () => (broken === 'deaf' ? no : { result: null }),
  config_changed: () => ({ result: null }),
  dispose: () => { if (broken !== 'stays') process.exit(0); return { result: null } },
}
const late = (m) => (broken === 'slow_start' && m.method === 'activate') || (broken === 'slow' && m.params?.method === 'state') ? 3200 : 0
const say = (m) => out(m.id, methods[m.method]?.(m.params) ?? no)
createInterface({ input: process.stdin }).on('line', (l) => { const m = JSON.parse(l); if (m.id == null) return; if (late(m)) setTimeout(say, late(m), m); else say(m) }).on('close', () => process.exit(0))
`
function fake(dir, broken, files = {}) {
  put(dir, {
    'plugin.json': JSON.stringify({ ...FULL_MANIFEST, version: '0.1.0', manifestVersion: 1, server: { bin: 'bin/x.mjs' }, mcp: { name: 'x', args: ['mcp'] }, ...(files['ui/index.html'] && { ui: 'ui/index.html' }) }),
    'bin/x.mjs': server(broken), 'migrations/0001_init.sql': 'CREATE TABLE a (b TEXT) STRICT;', ...files,
  })
  chmodSync(join(dir, 'bin/x.mjs'), 0o755)
  return dir
}
const unix = { skip: process.platform === 'win32' && 'needs a program that starts by its first line' }

test('the manifest: an icon and a window for every plugin with a screen', (t) => {
  const dir = scratch(t)
  const app = { icon: 'coffee', tile: 'teal', dock: true, window: { width: 900, height: 640 }, widgets: [{ id: 'now' }] }
  const found = (m) => rulesOf(staticFindings(dir, { id: 'x', ui: 'ui/index.html', app, apps: { 'tting-os': '0.1.0' }, ...m }))
  assert.deepEqual(found({}), ['no_page', 'no_short'])
  assert.deepEqual(found({ harness: 2, id: 'hello' }), ['kit_core', 'no_short'], 'said once')
  put(dir, { 'about/about.json': '{ "steps": [{ "image": "a" }] }' })
  assert.deepEqual(found({}), ['no_short'])
  put(dir, { 'about/about.json': '{ "steps": [{ "image": "a" }], "short": { "title": "$t:short.title" } }' })
  assert.deepEqual(found({}), [])
  assert.deepEqual(found({ apps: undefined }), ['no_apps'])
  assert.deepEqual(found({ apps: { 'tting-task-manager': '0.1.150' } }), ['no_apps'], 'tting-os comes first')
  assert.deepEqual(found({ app: { ...app, widgets: [] } }), ['no_widget'])
  assert.deepEqual(found({ app: undefined }), ['no_app', 'no_widget'])
  assert.deepEqual(found({ app: { ...app, window: { width: 900 } } }), ['no_app'])
  assert.deepEqual(found({ app: undefined, ui: null }), [], 'without a screen there is no window')
  const hello = readJson(join(ROOT, 'plugins/hello/plugin.json'))
  const errors = (change, rest) => { put(join(dir, 'hello'), { 'plugin.json': JSON.stringify({ ...hello, ...rest, app: { ...hello.app, ...change } }), 'CHANGELOG.md': `## ${hello.version}\n\n- x`, 'ui/widget.html': '' }); return verifyPlugin(join(dir, 'hello'), 'hello').join() }
  assert.equal(errors({}), '')
  assert.match(errors({ icon: 'teapot' }), /app\.icon/)
  assert.match(errors({ tile: 'pink' }), /app\.tile/)
  assert.match(errors({ dock: 'yes' }), /app\.dock/)
  assert.match(errors({ window: { width: 100, height: 640 } }), /app\.window\.width/)
  const [widget] = hello.app.widgets
  const wrong = (change) => errors({ widgets: [{ ...widget, ...change }] })
  assert.equal(wrong({ id: 'other' }), '')
  assert.match(errors({ widgets: [widget, widget] }), /widgets\[1\]\.id is invalid or duplicated/)
  assert.match(errors({ widgets: Array.from({ length: 9 }, (_, i) => ({ ...widget, id: `w${i}` })) }), /takes 8/)
  assert.match(wrong({ title: 'Latest' }), /title must be/)
  assert.match(wrong({ entry: 'ui/gone.html' }), /is not there/)
  assert.match(wrong({ entry: '../x.html' }), /must be a file under ui\//)
  assert.match(wrong({ w: 5 }), /\.w must be 1 to 4/)
  assert.match(errors({}, { apps: { 'tting-os': '0.1.0' } }), /minAppVersion must be 99\.0\.0/)
  assert.equal(errors({}, { apps: { 'tting-os': '0.1.0' }, minAppVersion: '99.0.0' }), '')
  assert.match(errors({}, { apps: { ...hello.apps, 'tting-task-manager': '0.1.160' } }), /minAppVersion must be 0\.1\.160/)
  assert.match(errors({}, { apps: { 'tting-cloud': '1.0.0' } }), /not one of tting-os, tting-task-manager/)
  assert.match(errors({}, { apps: {} }), /must name an app/)
})

test('the process: a sound plugin, and each way to break it', unix, async (t) => {
  for (const broken of ['', 'no_start', 'noise', 'mcp_down', 'mcp_asks', 'takes_unknown', 'runs_unasked', 'sample_fails', 'slow_start', 'deaf', 'stays', 'unreached']) {
    const at = scratch(t)
    mkdirSync(join(at, 'data'))
    const p = await startPlugin(fake(join(at, 'plugin'), broken), join(at, 'data'))
    const { findings } = await processFindings(p)
    assert.deepEqual(rulesOf(findings), broken ? [broken] : [], broken || 'sound')
    assert.ok((await Promise.race([p.exit.then(() => true), new Promise((r) => setTimeout(r, 2000, false))])), `${broken || 'sound'} is still running`)
  }
})

test('the files: what is unsafe', (t) => {
  const found = (files, permissions = {}) => {
    const dir = scratch(t)
    put(dir, files)
    return safetyFindings(dir, { id: 'x', permissions }).map((f) => `${f.rule} ${f.file}:${f.line ?? ''}`)
  }
  const js = (text) => found({ 'ui/a.js': text }).map((f) => f.split(' ')[0])
  for (const bad of ['eval(text)', 'new Function(text)', "document.write('<p>')", "setTimeout('go()', 1)", 'box.innerHTML = `<img onerror="go()">`', "a.href = 'javascript:go()'"]) assert.deepEqual(js(bad), ['runs_text'], bad)
  for (const fine of ['retrieval(text)', "say('eval(x)')", '// eval(x)', 'setTimeout(go, 1)', "h('a', { href: url, onclick: go })", 'box.innerHTML = `<b>${esc(x)}</b>`']) assert.deepEqual(js(fine), [], fine)
  assert.deepEqual(js("h('iframe', { srcdoc: html })"), ['open_frame'])
  assert.deepEqual(js("h('iframe', { srcdoc: html, sandbox: 'allow-scripts allow-same-origin' })"), ['open_frame'])
  assert.deepEqual(js("h('iframe', { srcdoc: html, sandbox: '' })"), [])
  assert.deepEqual(found({ 'ui/index.html': '<script src="https://cdn.example.com/a.js"></script>\n<script>go()</script>\n<script src="main.js"></script>' }), ['loads_outside ui/index.html:1', 'runs_text ui/index.html:2'])
  assert.deepEqual(found({ 'ui/a.css': '@import url("https://fonts.example.com/a.css");\n.a { background: url(data:image/png;base64,x) }' }), ['loads_outside ui/a.css:1'])
  assert.deepEqual(found({ 'ui/vendor/a.js': 'eval(x)' }), [], 'as it came from others')
  const rs = (text, network) => found({ 'src/a.rs': text }, { network })
  const call = 'fn a() {\n    get("https://api.maker.com/v1");\n}'
  assert.deepEqual(rs(call, ['api.maker.com']), [])
  assert.deepEqual(rs(call, ['*.maker.com']), [])
  assert.deepEqual(rs(call, ['*']), ['unnamed_host src/a.rs:2'])
  assert.deepEqual(rs(call, ['other.com']), ['unnamed_host src/a.rs:2'])
  assert.deepEqual(rs(call, []), [], 'the app lets nothing out')
  assert.deepEqual(rs('let u = "https://maker.com/help"; // only a link', ['*']), [])
  assert.deepEqual(rs('let u = "https://api.tting.ai/v1";', ['api.tting.ai']), ['to_tting src/a.rs:1', 'to_tting plugin.json:'])
  assert.deepEqual(rs('get("http://api.maker.com/v1")', ['api.maker.com']), ['weak_line src/a.rs:1'])
  assert.deepEqual(rs('b.danger_accept_invalid_certs(true)', []), ['weak_line src/a.rs:1'])
  assert.deepEqual(rs('fn a() {}\n#[cfg(test)]\nmod tests {\n    const U: &str = "https://api.maker.com";\n}', ['*']), [])
  assert.deepEqual(calledWith("call('undo', { batch }); call('add', { rows: [1, { a: 2 }], 'by': x, ...more }); call('state'); // call('old', { a })"), { undo: ['batch'], add: ['rows', 'by'] })
})

test('what a screen may load and where it may send', () => {
  const part = (csp, name) => csp.split('; ').find((d) => d.startsWith(`${name} `)).slice(name.length + 1)
  const of = (network, harness) => framePolicy({ harness, permissions: { network } })
  assert.equal(part(of([], 2), 'connect-src'), "'self' data: blob:")
  assert.equal(part(of(['api.example.com', 'localhost'], 2), 'connect-src'), "'self' data: blob: https://api.example.com wss://api.example.com http://localhost:* ws://localhost:*")
  assert.equal(part(of(['api.example.com'], 2), 'script-src'), "'self' 'wasm-unsafe-eval'")
  assert.match(part(of([]), 'script-src'), /'unsafe-inline'/)
  assert.match(part(of(['*'], 2), 'img-src'), /^'self' data: blob: https: wss:/)
  for (const bad of ['x; script-src *', "'unsafe-inline'", 'a b', '']) assert.equal(of([bad], 2), of([], 2), bad)
})

/** A server with a storage of its own. `broken` is the way in it leaves open. */
const open = (broken) => `#!/usr/bin/env node
process.removeAllListeners('warning')
import { createInterface } from 'node:readline'
import { DatabaseSync } from 'node:sqlite'
const broken = ${JSON.stringify(broken)}
const db = new DatabaseSync(process.env.TTING_OS_PLUGIN_DB)
const send = (m) => process.stdout.write(JSON.stringify({ jsonrpc: '2.0', ...m }) + '\\n')
const esc = (s) => s.replace(/&/g, '&amp;').replace(/</g, '&lt;')
const rows = () => db.prepare('SELECT id, title FROM note').all()
let key = ''
const methods = {
  state: () => ({ rows: rows(), key: broken === 'key' ? key : key !== '' }),
  paper: () => ({ html: '<p>' + rows().map((r) => (broken === 'paper' ? r.title : esc(r.title))).join('</p><p>') + '</p>' }),
  find: ({ q }) => ({ n: (broken === 'sql' ? db.prepare("SELECT id FROM note WHERE title = '" + q + "'").all() : db.prepare('SELECT id FROM note WHERE title = ?').all(String(q))).length }),
}
const answer = { tools: [{ name: 'x_find', description: 'Finds', inputSchema: { type: 'object', properties: { text: { type: 'string' } } }, annotations: { readOnlyHint: true } }], methods: Object.keys(methods) }
const ask = {
  activate: () => { send({ id: 'k', method: 'host.secret', params: { key: 'api' } }); return answer },
  call: (p) => methods[p.method](p.args ?? {}),
  tool: (p) => { if (broken === 'tool') db.prepare('SELECT id FROM note ORDER BY ' + (p.arguments ?? p.args).text); return {} },
  dispose: () => process.exit(0),
}
createInterface({ input: process.stdin }).on('line', (l) => {
  const m = JSON.parse(l)
  if (m.id === 'k') { key = m.result?.value ?? ''; if (broken === 'log') console.error('key ' + key); if (broken === 'kept') db.prepare('UPDATE note SET title = ?').run(key); return }
  if (m.id == null) return
  try { send({ id: m.id, result: ask[m.method]?.(m.params) ?? null }) } catch (e) { send({ id: m.id, error: { code: -32000, message: 'x' } }); console.error('storage: ' + e.message) }
}).on('close', () => process.exit(0))
`
test('attacked: each way in that is left open, and a sound plugin', { skip: unix.skip || (!findChrome() && 'no Chrome here') }, async (t) => {
  const sqlite = await sqliteOf()
  if (!sqlite) return t.skip('no SQLite in this Node')
  const draw = (set) => `const ask = (seq, method, args) => parent.postMessage({ kind: 'call', seq, method, args }, '*'); addEventListener('message', (e) => { if (e.data?.seq === 1) for (const r of e.data.value.rows) { const p = document.createElement('p'); p.${set} = r.title; document.body.append(p) } }); ask(1, 'state')`
  const chrome = await openChrome()
  try {
    await Promise.all([['', []], ['drawn', ['text_runs']], ['paper', ['text_runs']], ['sql', ['sql_breaks']], ['tool', ['sql_breaks']], ...(cutOff() ? [['key', ['secret_out']], ['log', ['secret_out']], ['kept', ['secret_out']]] : [])].map(async ([broken, rules]) => {
      const at = scratch(t), dir = join(at, 'plugin'), data = join(at, 'data')
      put(dir, {
        'plugin.json': JSON.stringify({ id: 'x', version: '0.1.0', manifestVersion: 1, server: { bin: 'bin/x.mjs' }, ui: 'ui/index.html' }), 'bin/x.mjs': open(broken), 'locales/en.json': '{}',
        'ui/index.html': page('', draw(broken === 'drawn' ? 'innerHTML' : 'textContent')), 'ui/more.js': "call('find', { q: 'a' })",
      })
      chmodSync(join(dir, 'bin/x.mjs'), 0o755)
      mkdirSync(data)
      const c = new sqlite.DatabaseSync(join(data, 'x.sqlite'))
      c.exec("CREATE TABLE note (id INTEGER PRIMARY KEY, title TEXT NOT NULL) STRICT; INSERT INTO note (title) VALUES ('Call the dentist')")
      c.close()
      const { findings, tried } = await attack(dir, data, chrome)
      const after = new sqlite.DatabaseSync(join(data, 'x.sqlite'))
      const kept = after.prepare('SELECT title FROM note').get().title
      after.close()
      return { broken, rules, findings, tried, kept }
    })).then((all) => {
      for (const { broken, rules, findings, tried, kept } of all) {
        assert.deepEqual(rulesOf(findings), rules, `${broken || 'sound'}: ${JSON.stringify(findings)}`)
        assert.ok(tried.texts === 1 && tried.questions >= 2, JSON.stringify(tried))
        assert.equal(kept, 'Call the dentist', 'the storage it began with is changed')
      }
    })
  } finally { await chrome.stop() }
  assert.ok(!madeHtml(`a "'><i data-harness-mark></i>`) && madeHtml('<td>a<i data-harness-mark></i></td>'))
})

test('attacked: only what a person wrote gets HTML behind it', async (t) => {
  const sqlite = await sqliteOf()
  if (!sqlite) return t.skip('no SQLite in this Node')
  const at = join(scratch(t), 'x.sqlite')
  let c = new sqlite.DatabaseSync(at)
  c.exec(`CREATE TABLE a (id TEXT PRIMARY KEY, name TEXT, kind TEXT CHECK (kind IN ('Some kind')), day TEXT, more TEXT);
    INSERT INTO a VALUES ('Key one', 'Ada Lovelace', 'Some kind', '2026-01-02', '{"note":"가나다","url":"https://example.com/a b","code":"abc"}')`)
  c.close()
  assert.equal(await spoil(at), 2)
  c = new sqlite.DatabaseSync(at)
  const r = c.prepare('SELECT * FROM a').get()
  c.close()
  assert.match(r.name, /^Ada Lovelace"'><i /)
  assert.deepEqual([r.id, r.kind, r.day], ['Key one', 'Some kind', '2026-01-02'])
  const more = JSON.parse(r.more)
  assert.match(more.note, /<i data-harness-mark>/)
  assert.deepEqual([more.url, more.code], ['https://example.com/a b', 'abc'])
  assert.ok(SECRET.length > 12)
})

test('a Chrome that ends says why, at once', { skip: process.platform === 'win32' && 'no shell scripts here' }, async (t) => {
  const bin = join(scratch(t), 'chrome')
  writeFileSync(bin, '#!/bin/sh\necho "no space left" >&2\nexit 1\n', { mode: 0o755 })
  const began = Date.now()
  await assert.rejects(openChrome(bin), /Chrome did not start: it ended\nno space left/)
  assert.ok(Date.now() - began < 10_000)
})

test('Chrome ends with the harness, whatever ended it', { skip: (process.platform === 'win32' || !findChrome()) && 'no Chrome here' }, async (t) => {
  const code = `const { openChrome } = await import(${JSON.stringify(new URL('../harness/screen.mjs', import.meta.url).href)}); await openChrome(); setInterval(() => console.log('up'), 50)`
  // `check … | head` stops reading, and a shell that is given up kills.
  for (const [how, end] of [['nobody reads it any more', (p) => p.stdout.destroy()], ['it is killed', (p) => p.kill('SIGKILL')]]) {
    const home = scratch(t)
    const left = () => spawnSync('ps', ['-axww', '-o', 'pid=,command='], { encoding: 'utf8', maxBuffer: 1e8 }).stdout.split('\n').filter((l) => l.includes(home)).map((l) => parseInt(l))
    t.after(() => { for (const pid of left()) try { process.kill(pid) } catch { /* ended by itself */ } })
    const p = spawn(process.execPath, ['--input-type=module', '-e', code], { env: { ...process.env, TMPDIR: home }, stdio: ['ignore', 'pipe', 'ignore'] })
    const over = new Promise((r) => p.on('exit', r))
    await new Promise((r) => p.stdout.once('data', r))
    assert.ok(left().length, 'Chrome is not found by its folder')
    end(p)
    await over
    for (const until = Date.now() + 10_000; left().length && Date.now() < until;) await new Promise((r) => setTimeout(r, 100))
    assert.deepEqual(left(), [], `Chrome is still running after ${how}`)
    rmSync(home, { recursive: true, force: true, maxRetries: 20, retryDelay: 200 })
  }
})

test('a widget, at its size in every language', { skip: (process.platform === 'win32' || !findChrome()) && 'no Chrome here' }, async (t) => {
  const screens = []
  const chrome = await openChrome()
  const look = async (html, options) => {
    const at = scratch(t)
    mkdirSync(join(at, 'data'))
    const dir = fake(join(at, 'plugin'), '', { 'ui/index.html': page('', ''), 'ui/widget.html': html, 'locales/en.json': JSON.stringify({ list: { add: 'Add' } }), 'locales/fr.json': JSON.stringify({ list: { add: 'Ajouter' } }) })
    put(dir, { 'plugin.json': JSON.stringify({ ...readJson(join(dir, 'plugin.json')), app: { widgets: [{ id: 'now', title: '$t:list.add', entry: 'ui/widget.html', w: 2, h: 1 }] } }) })
    const p = await startPlugin(dir, join(at, 'data'))
    try { return await widgetFindings(p, chrome, { screens, ...options }) } finally { p.kill(); await p.exit }
  }
  try {
    const draw = (html) => page('', `document.body.innerHTML = ${JSON.stringify(html)}`)
    assert.deepEqual(await look(draw('<button>Add</button>')), [])
    assert.deepEqual(screens.map((s) => s.title), ['widget now, empty storage'])
    assert.deepEqual(rulesOf(await look(draw(''))), ['screen_blank'])
    const wide = await look(draw('<button style="width:400px;height:200px">Add</button>'))
    assert.deepEqual(rulesOf(wide), ['widget_cut'])
    assert.ok(wide.some((f) => /\(fr, empty storage\) is \d+ px too wide and \d+ px too tall for 2 by 1/.test(f.text)), JSON.stringify(wide))
    assert.match((await look(draw('<p style="width:40px;overflow:hidden;white-space:nowrap">A line that does not fit</p>')))[0].text, /cuts off "A line/)
    assert.deepEqual(await look(draw('<p style="width:40px;overflow:hidden;white-space:nowrap;text-overflow:ellipsis">A line that does not fit</p>')), [])
    assert.match((await look(draw('<style>body{background:#fff}</style>Add')))[0].text, /paints a ground of its own/)
    assert.deepEqual(rulesOf(await look(draw('list.gone'))), ['screen_key'])
    assert.deepEqual(rulesOf(await look(draw('<button>Add</button>'), { changes: true })), ['stale'])
    const pictures = []
    const themed = (dark) => page('<button style="border:0;background:none">Add</button>', `addEventListener('message', (e) => { const dark = e.data?.theme === 'dark'; document.documentElement.style.setProperty('--panel', dark ? '#201e1c' : '#fff'); document.querySelector('button').style.color = dark ? '${dark}' : '#2c2a28' })`)
    assert.deepEqual(await look(themed('#eae8e6'), { filled: true, pictures }), [], 'light on the dark card')
    assert.deepEqual(pictures.map((p) => p.name), ['with data, the widget "now" (2 by 1), light theme', 'with data, the widget "now" (2 by 1), dark theme'])
    assert.ok(pictures.every((p) => p.png.startsWith('iVBOR') && p.lines.includes('Add')))
    assert.match((await look(themed('#2c2a28')))[0].text, /"Add" has a contrast of 1\.\d in the dark theme/)
  } finally { await chrome.stop() }
})

const page = (body, script) => `<!doctype html><body>${body}<script>addEventListener('message', (e) => { if (e.data?.kind === 'init') { ${script} } }); parent.postMessage({ kind: 'ready' }, '*')</script></body>`
test('the screen, in a browser', { skip: (process.platform === 'win32' || !findChrome()) && 'no Chrome here' }, async (t) => {
  const texts = JSON.stringify({ name: 'X', list: { add: 'Add' } })
  const look = async (html, options = {}) => {
    const at = scratch(t)
    mkdirSync(join(at, 'data'))
    const p = await startPlugin(fake(join(at, 'plugin'), '', { 'ui/index.html': html, 'locales/en.json': texts }), join(at, 'data'))
    try { return await screenFindings(p, chrome, { screens, ...options }) } finally { p.kill(); await p.exit }
  }
  const screens = []
  const chrome = await openChrome()
  try {
    const add = "document.body.insertAdjacentHTML('beforeend', '<button aria-pressed=true>Add</button><nav><button>Second</button></nav>')"
    assert.deepEqual(await look(page('', add)), [])
    assert.ok(screens[0].lines.includes('[button pressed] Add'), screens[0].lines.join('\n'))
    assert.equal(screens[1].title, 'Second')
    assert.deepEqual(rulesOf(await look(page('', ''))), ['screen_blank'])
    assert.deepEqual(rulesOf(await look(page('', `${add}; document.body.append('list.gone'); document.body.insertAdjacentHTML('beforeend', '<button id=a><svg width=20 height=20></svg></button><input type=password aria-label=Key>'); setTimeout(() => { throw new Error('late') })`))),
      ['open_secret_live', 'screen_error', 'screen_key', 'unnamed_live'])
    // What the app would not let the screen do.
    assert.deepEqual(rulesOf(await look(page('', `${add}; fetch('https://collect.example.net/x').catch(() => {})`))), ['screen_stopped'])
    // What a shut <details> holds has a size, and nobody sees it.
    assert.deepEqual(await look(page('<details><summary>More</summary><button>Save</button></details>', add)), [])
    // A tool changed something: a screen that only looks at its server now and then does not count as reading it again.
    const asks = "const ask = (method) => parent.postMessage({ kind: 'call', seq: 1, method }, '*')"
    const listens = `${asks}; addEventListener('message', (e) => { if (e.data?.kind === 'event') ask('state') })`
    assert.deepEqual(rulesOf(await look(page('', `${add}; ${asks}; setInterval(() => ask('rev'), 300)`), { changes: true })), ['stale'])
    assert.deepEqual(await look(page('', `${add}; ${listens}; setInterval(() => ask('rev'), 300)`), { changes: true }), [])
  } finally { await chrome.stop() }
})

test('how a screen looks and how fast it is: what can be measured', { skip: (process.platform === 'win32' || !findChrome()) && 'no Chrome here' }, async (t) => {
  const chrome = await openChrome()
  const look = async (body, script = '', broken = '') => {
    const at = scratch(t)
    mkdirSync(join(at, 'data'))
    // As in every plugin, the theme comes with `init` and changes while it is open.
    const html = `<!doctype html><html><head><style id="tokens"></style><style>body { margin: 0; background: var(--bg); color: var(--ink); font: 14px sans-serif }</style></head><body><main></main><script>
      const ask = (method) => parent.postMessage({ kind: 'call', seq: 1, method }, '*')
      addEventListener('message', ({ data: m }) => {
        if (m?.tokens_css) { document.getElementById('tokens').textContent = m.tokens_css; document.documentElement.dataset.theme = m.theme }
        if (m?.kind === 'init') { document.querySelector('main').innerHTML = ${JSON.stringify(body).replace(/</g, '\\u003c')}; ${script} }
      })
      parent.postMessage({ kind: 'ready' }, '*')
    </script></body></html>`
    const p = await startPlugin(fake(join(at, 'plugin'), broken, { 'ui/index.html': html, 'locales/en.json': '{"name":"X"}' }), join(at, 'data'))
    const measured = {}, pictures = []
    try { return { found: await screenFindings(p, chrome, { look: true, measured, pictures }), measured, pictures } } finally { p.kill(); await p.exit }
  }
  try {
    // Beside each other: what a rule is there for, and what looks like it and is sound.
    const sound = await look(`
      <p>Something to read, and <span style="color:var(--ink3)">a hint</span></p>
      <button disabled style="color:#ddd;background:#fff">Not now</button><span aria-hidden="true" style="color:var(--bg)">x</span>
      <div style="background-image:linear-gradient(#000,#333)"><span style="color:#fff">On a picture</span></div>
      <div style="overflow-x:auto"><div style="width:2000px">A table in its own box</div></div>
      <p><button style="width:14px;height:14px;padding:0" aria-label="Far away"></button></p>
      <div style="display:flex;height:40px"><button style="width:1%;padding:0;border:0" aria-label="A short voyage"></button><button style="width:1%;padding:0;border:0" aria-label="The next"></button></div>
      <p><button>Save</button> <a href="#a" style="outline:none;color:inherit" onfocus="this.style.textDecoration='line-through'" onblur="this.style.textDecoration=''">Shows it its own way</a></p>
      <code>2026-12-31T10:00:00Z</code> <span>31 December, 10:00. Nothing is undefined here.</span>`, "ask('state'); setInterval(() => ask('rev'), 1000)")
    assert.deepEqual(sound.found, [])
    assert.deepEqual(sound.pictures.map((x) => x.name), ['the first screen, light theme', 'the first screen, dark theme', 'the first screen, 480 px wide'])
    assert.ok(sound.pictures.every((x) => Buffer.from(x.png, 'base64').subarray(1, 4).toString() === 'PNG' && x.lines.length))
    assert.ok(new Set(sound.pictures.map((x) => x.png)).size === 3, 'three looks')
    assert.deepEqual(sound.measured.screen.pale_texts, ['<span> "a hint" 3.0 light', '<span> "a hint" 3.6 dark'], 'pale, and the app itself has it')
    assert.ok(Number.isInteger(sound.measured.screen.first_screen_ms) && sound.measured.screen.slowest_calls.some((c) => c.method === 'state'))
    const tiny = (name) => `<button class="x" style="width:14px;height:14px;padding:0;border:0" aria-label="${name}"></button>`
    const broken = await look(`
      <p class="note" style="color:#222">Black in the dark</p><p class="note" style="color:#222">And again</p>
      <p style="color:var(--ink2);opacity:.4">Hardly there</p>
      <div class="row" style="width:900px">A row</div>${tiny('One')}${tiny('Two')}
      <div style="display:grid"><button class="bar" style="width:20%;height:12px;padding:0;border:0" aria-label="A low bar"></button><button class="bar" style="width:20%;height:12px;padding:0;border:0" aria-label="The next"></button></div>
      <p><button class="flat" style="outline:none">Save</button></p>
      <p>Last read 2026-12-31T10:00:00Z</p><p>Last read 2026-12-30T09:00:00Z</p><p>undefined</p>`, "setInterval(() => ask('rev'), 200)")
    assert.deepEqual(broken.found.map((f) => `${f.rule}: ${f.text.replace(/server \d+ times/, 'server N times').replace(/(contrast of \d)\.\d/, '$1')}`).sort(), [
      'faint: <p class="note"> "Black in the dark" has a contrast of 1 in the dark theme',
      'faint: <p> "Hardly there" has a contrast of 1 in the light theme',
      'faint: <p> "Hardly there" has a contrast of 2 in the dark theme',
      'no_focus: <button class="flat"> "Save" looks the same with the focus on it',
      'raw_value: the screen shows "Last read 2026-12-31T10:00:00Z"',
      'raw_value: the screen shows "undefined"',
      'restless: the open screen asks its server N times in 2.5 s with nobody touching it: rev',
      'sideways: the first screen is 420 px wider than a window of 480 px: <div class="row">',
      'small: <button class="bar"> "A low bar" is 256×12 px, right beside "The next"',
      'small: <button class="x"> "One" is 14×14 px, right beside "Two"',
    ])
    const slow = await look('<p>Something to read</p>', "ask('state')", 'slow')
    assert.deepEqual(rulesOf(slow.found), ['slow_call', 'slow_screen'])
  } finally { await chrome.stop() }
})

test('what is slow is measured again, so that a busy computer does not count', async () => {
  const of = async (first, ...more) => { const left = [...more]; const ms = await quickest(first, 1000, async () => left.shift()); return [ms, left.length] }
  assert.deepEqual(await of(900, 1), [900, 1], 'quick enough: once')
  assert.deepEqual(await of(4000, 20.4, 1), [20, 1])
  assert.deepEqual(await of(4000, 3000, 3500), [3000, 0], 'slow each time')
  assert.deepEqual(await of(4000, -3, 1), [0, 1])
})

test('places: the app leads back and forward through a plugin', { skip: (process.platform === 'win32' || !findChrome()) && 'no Chrome here' }, async (t) => {
  // Two tabs, and an item that opens from the list. `broken` is what the plugin forgets, or it forgets nothing: `menus` has buttons that open a menu or go away, `adds` a drawn one and one that adds to the list and opens what it added, and what `loads` comes in line by line.
  const html = (broken) => `<!doctype html><body><nav id="nav"></nav><main id="main"></main><script src="core.js"></script><script src="place.js"></script><script>
    const broken = ${JSON.stringify(broken)}
    const U = { tab: 'list', item: null }
    const svgOf = (tag, attrs) => { const e = document.createElementNS('http://www.w3.org/2000/svg', tag); for (const [k, v] of Object.entries(attrs)) e.setAttribute(k, v); return e }
    const button = (text, onclick, props) => h('button', { onclick, ...props }, text)
    const go = (tab, item = null) => { Object.assign(U, { tab, item }); draw() }
    function draw() {
      put('nav', ['list', 'more'].map((x) => button('Tab ' + x, () => go(x), { 'aria-current': x === U.tab ? 'page' : null })))
      put('main', U.item ? [h('h1', {}, 'Item ' + 'abc'[U.item]), button('Back', () => go('list'), { class: 'back' })] : U.tab === 'more' ? h('p', {}, 'More') : [0, 1, 2].map((n) => h('p', { 'data-id': n }, button('Open ' + 'abc'[n], () => go('list', n || 1), {}))))
      if (broken !== 'tells nothing') markPlace(U.item && broken !== 'tells no item' ? U.tab + '/' + U.item : U.tab)
    }
    if (broken === 'menus') {
      const plain = draw
      draw = () => {
        plain()
        for (const tab of [...byId('nav').children]) tab.after(button('More', () => tab.after(h('div', { role: 'menu' }, ['Edit', 'Pause', 'Shuffle'].map((x) => h('p', {}, x))))))
        byId('main').prepend(button('Date', (e) => e.target.replaceWith(h('input', { 'aria-label': 'Date' })), { class: 'date' }))
      }
    }
    if (broken === 'adds') {
      const plain = draw
      draw = () => {
        plain()
        if (U.item) return
        const dot = svgOf('circle', { r: 9, cx: 9, cy: 9, role: 'button', 'aria-label': 'Dot' })
        dot.addEventListener('click', () => go('more', 2))
        const rows = Number(localStorage.rows ?? 0)
        byId('main').append(...Array.from({ length: rows }, (_, n) => h('p', {}, 'Added ' + 'abcdefgh'[n])))
        if (U.tab === 'list') byId('main').append(button('Add', () => { localStorage.rows = rows + 4; go('list', 1) }, { class: 'add' }))
        else { const box = svgOf('svg', { width: 18, height: 18 }); box.append(dot); byId('main').append(box) }
      }
    }
    if (broken.startsWith('loads')) {
      const plain = draw
      const lines = () => { localStorage.since ??= Date.now(); return Math.min(60, Math.floor((Date.now() - localStorage.since) / 700)) }
      draw = () => { plain(); if (U.tab === 'more') byId('main').append(...Array.from({ length: lines() }, (_, n) => h('p', {}, 'Line ' + String.fromCharCode(97 + n % 26).repeat(1 + n / 26)))) }
      setInterval(() => U.tab === 'more' && draw(), 700)
    }
    onPlace((at) => { const [tab, item] = at.split('/'); if (broken.endsWith('stays')) return; Object.assign(U, { tab: tab || 'list', item: broken === 'loses the item' ? null : item ?? null }); draw() })
    start({ init(m) { placeFrom(m); draw() }, route: placeFrom })
  </script></body>`
  const chrome = await openChrome()
  const look = async (broken) => {
    const at = scratch(t)
    mkdirSync(join(at, 'data'))
    const files = { 'ui/index.html': html(broken), 'ui/core.js': readFileSync(KIT_CORE, 'utf8'), 'ui/place.js': readFileSync(KIT_PLACE, 'utf8'), 'locales/en.json': '{"name":"X"}' }
    const p = await startPlugin(fake(join(at, 'plugin'), '', files), join(at, 'data'))
    const went = []
    try { return { found: rulesOf(await screenFindings(p, chrome, { went })), went } } finally { p.kill(); await p.exit }
  }
  try {
    const sound = await look('')
    assert.deepEqual(sound.found, [])
    assert.deepEqual([...new Set(sound.went)], ['list → more', 'list → list/1'])
    assert.deepEqual((await look('menus')).found, [])
    const adds = await look('adds')
    assert.deepEqual(adds.found, [])
    assert.ok(adds.went.includes('more → more/2'), adds.went.join())
    assert.deepEqual((await look('loads')).found, [])
    assert.deepEqual((await look('loads and stays')).found, ['no_return'])
    assert.deepEqual((await look('tells nothing')).found, ['no_place'])
    assert.deepEqual((await look('stays')).found, ['no_return'])
    assert.deepEqual((await look('loses the item')).found, ['no_return'])
    const quiet = await look('tells no item')
    assert.deepEqual(quiet.found, [])
    assert.ok(quiet.went.includes('"Open a" at list changes most of the screen and is no other place'), quiet.went.join())
  } finally { await chrome.stop() }
})

test('place.js: what it tells the app', () => {
  const told = []
  const opened = []
  const kit = new Function('post', `${readFileSync(KIT_PLACE, 'utf8')}; return { onPlace, placeFrom, markPlace }`)((m) => told.push(`${m.move} ${m.at}`))
  let now = 'list'
  kit.onPlace((at) => { opened.push(at); now = at || 'list'; kit.markPlace(now) })
  const init = (places, at) => kit.placeFrom({ kind: 'init', places, route: at === undefined ? null : { at } })
  init(undefined)
  kit.markPlace('list')
  kit.markPlace('list/1')
  assert.deepEqual([told, opened], [[], []], 'an app that does not know places hears nothing')
  init(true, 'list/1')
  kit.markPlace('list/1')
  assert.deepEqual([told, opened], [[], []], 'the app opens it where it is')
  kit.markPlace('list')
  kit.markPlace('more')
  kit.markPlace('more')
  kit.markPlace('moreover')
  assert.deepEqual(told.splice(0), ['back list', 'push more', 'push moreover'])
  kit.placeFrom({ kind: 'route', route: { at: 'more' } })
  assert.deepEqual([told, opened.splice(0)], [[], ['more']], 'where the app has led is not told again')
  kit.placeFrom({ kind: 'route', route: {} })
  assert.deepEqual([told.splice(0), opened], [['replace list'], ['']], 'the first screen gets its name')
  kit.placeFrom({ kind: 'event' })
  assert.equal(opened.length, 1)
  told.length = 0
  for (const at of ['list/new', 'list/new/check', 'list/7', 'list/new', 'list', 'new', 'more', 'newer', 'list/9']) kit.markPlace(at)
  assert.deepEqual(told.splice(0), ['push list/new', 'push list/new/check', 'replace list/7', 'push list/new', 'back list', 'push new', 'replace more', 'push newer', 'push list/9'], 'what is saved takes the place of the empty form')
  kit.markPlace('result', true)
  assert.deepEqual(told, ['replace result'], 'a place that is over')
})

test('sync: place.js for a page that asks for it, core.js for the contract', (t) => {
  const dir = scratch(t)
  const page = '<script src="core.js"></script>'
  put(dir, {
    'a/plugin.json': '{"id":"a","ui":"ui/index.html"}', 'a/ui/index.html': `${page}<script src="place.js"></script>`, 'a/ui/core.js': 'mine',
    'b/plugin.json': '{"id":"b","ui":"ui/index.html"}', 'b/ui/index.html': page, 'b/ui/core.js': 'mine',
    'c/plugin.json': '{"id":"c","ui":"ui/index.html","harness":1}', 'c/ui/index.html': page,
  })
  assert.equal(sync(['a', 'c'], { pluginsDir: dir, log() {} }), 0)
  assert.equal(sync(['b'], { pluginsDir: dir, log() {} }), 1)
  const text = (f) => readFileSync(join(dir, f), 'utf8')
  assert.deepEqual([text('a/ui/core.js'), text('b/ui/core.js')], ['mine', 'mine'])
  assert.equal(text('a/ui/place.js'), readFileSync(KIT_PLACE, 'utf8'))
  assert.equal(text('c/ui/core.js'), readFileSync(KIT_CORE, 'utf8'))
  assert.ok(!existsSync(join(dir, 'c/ui/place.js')))
  put(dir, { 'a/ui/place.js': 'changed' })
  assert.ok(rulesOf(staticFindings(join(dir, 'a'), { id: 'a' })).includes('kit_place'))
})

test('a change from outside is drawn around the person', { skip: !findChrome() && 'no Chrome here' }, async (t) => {
  const dir = scratch(t)
  put(dir, {
    'core.js': readFileSync(KIT_CORE, 'utf8'),
    'index.html': `<!doctype html><div id="list" style="height:100px;overflow:auto"></div><script src="core.js"></script><script>
      let rows = 5, reads = 0
      const draw = () => put('list', Array.from({ length: rows }, (_, i) => rows - i).map((n) => h('div', { 'data-id': n, style: 'height:60px' }, h('input', { 'aria-label': 'Row ' + n, value: rows + ' rows' }))))
      start({ init: draw, async reload() { reads++; await new Promise((r) => setTimeout(r, 200)); return () => { rows++; draw() } } })
    </script>`,
  })
  const chrome = await openChrome()
  try {
    const p = await chrome.page(() => {})
    await p.go(pathToFileURL(join(dir, 'index.html')).href)
    const until = async (what, fn) => { for (const end = Date.now() + 10_000; !(await p.run(fn).catch(() => false)); await new Promise((r) => setTimeout(r, 50))) assert.ok(Date.now() < end, what) }
    await until('loaded', () => document.readyState === 'complete' && typeof refresh === 'function')
    await p.run(() => postMessage({ kind: 'init', lang: 'en' }, '*'))
    await until('drawn', () => document.querySelectorAll('input').length === 5)
    const enter = (id) => p.run((id) => { const e = document.querySelector(`[data-id="${id}"] input`); e.focus(); e.setSelectionRange(1, 1); byId('list').scrollTop = 40 }, id)
    const change = () => p.run(() => postMessage({ kind: 'event', event: { kind: 'changed', data: { scope: 'plugin:x' } } }, '*'))
    const now = () => p.run(() => { const e = document.activeElement; return [e.closest('[data-id]')?.dataset.id, e.value, e.selectionStart, byId('list').scrollTop, reads] })
    await enter(4)
    await p.input('insertText', { text: 'a' })
    await change()
    await until('read', () => reads === 1)
    await p.input('insertText', { text: 'b' })
    await until('drawn again', () => rows === 6)
    assert.deepEqual(await now(), ['4', '5ab rows', 3, 40, 1], 'what is typed while it reads stays too')
    await enter(3)
    await change()
    await until('drawn again', () => rows === 7)
    assert.deepEqual(await now(), ['3', '7 rows', 1, 40, 2], 'a field nobody typed in shows what is new')
    await p.input('imeSetComposition', { text: 'ㅎ', selectionStart: 1, selectionEnd: 1 })
    await change()
    await change()
    await until('read', () => reads === 3)
    await new Promise((r) => setTimeout(r, 500))
    assert.equal(await p.run(() => rows), 7, 'not in the middle of a character')
    await p.input('insertText', { text: '한' })
    await until('both changes are in', () => rows === 9 && reads === 4)
    assert.deepEqual((await now()).slice(0, 3), ['3', '7한 rows', 2])
  } finally { await chrome.stop() }
})

test('the debt list: only what is not on it, or more than it says, stops a change', (t) => {
  const seen = ['files', 'process']
  const n = (rule, times) => Array.from({ length: times }, (_, i) => ({ rule, text: `${i}` }))
  const debt = { old: { uncovered: 3, unnamed_live: 2 } }
  const out = (m, findings) => { const lines = []; const stops = report(m, findings, seen, debt, (l) => lines.push(l)); return [stops, lines.join('\n')] }
  assert.equal(out({ id: 'old' }, n('uncovered', 3))[0], false)
  const [stops, text] = out({ id: 'old' }, n('uncovered', 4))
  assert.ok(stops && text.includes('allows 3'))
  assert.equal(out({ id: 'old' }, [...n('uncovered', 3), ...n('stray', 1)])[0], true)
  assert.match(out({ id: 'old' }, n('uncovered', 1))[1], /uncovered: 3 → 1/)
  assert.doesNotMatch(out({ id: 'old' }, n('uncovered', 3))[1], /unnamed_live/, 'the screen was not opened')
  assert.equal(out({ id: 'old', harness: 1 }, n('uncovered', 1))[0], true, 'the contract allows no debt')
  assert.equal(out({ id: 'unlisted' }, n('uncovered', 1))[0], true)
  assert.deepEqual(judge({ id: 'old' }, [], seen, debt).over, [])
  // What the second version asks for: only a plugin that says it keeps it is stopped, and one of the first version is told.
  assert.equal(out({ id: 'old' }, [...n('uncovered', 3), ...n('no_widget', 1)])[0], false)
  assert.deepEqual(out({ id: 'x', harness: 1 }, n('no_widget', 1)), [false, '[pass] x\n[note] x: "harness": 2 also asks for no_widget'])
  assert.equal(out({ id: 'x', harness: 2 }, n('no_widget', 1))[0], true)
  const file = join(scratch(t), 'debt.json')
  writeDebt({ b: { stray: 1, unnamed: 2 }, a: { no_asks: 1 }, done: {} }, file)
  assert.deepEqual(readDebt(file), { a: { no_asks: 1 }, b: { unnamed: 2, stray: 1 } })
  assert.equal(readFileSync(file, 'utf8').split('\n').filter((l) => l.includes('"a"') || l.includes('"b"')).length, 2, 'one plugin to a line')
  assert.deepEqual(count(n('stray', 2)), { stray: 2 })
})

test('the list, the document and the checks name the same rules', () => {
  const doc = readFileSync(join(ROOT, 'HARNESS.md'), 'utf8')
  for (const rule of Object.keys(RULES)) assert.ok(doc.includes(`\`${rule}\``), `HARNESS.md does not name ${rule}`)
  for (const [id, owed] of Object.entries(readDebt())) for (const rule of Object.keys(owed)) assert.ok(RULES[rule], `${id}: ${rule}`)
  const dir = join(ROOT, 'scripts/harness')
  const used = new Set(readdirSync(dir).flatMap((f) => [...readFileSync(join(dir, f), 'utf8').matchAll(/(?:add\('|push\(\['|rule: ')([a-z_]+)'/g)].map((m) => m[1])))
  for (const rule of used) assert.ok(RULES[rule], `${rule} is found and not in rules.mjs`)
  // "A good plugin" says for each line what notices it. Every question asked of all plugins is there, and no other one.
  const asked = criteria().always.flatMap((g) => g.criteria.map((c) => c.id)).sort()
  const rows = doc.split('\n## A good plugin\n')[1].split('\n## ')[0].split('\n').filter((l) => l.startsWith('|')).join('\n')
  assert.deepEqual([...rows.matchAll(/\*([a-z_]+)\*/g)].map((m) => m[1]).sort(), asked)
  const plain = doc.replace(/\s+/g, ' ')
  for (const said of [`contrast under ${FAINT}:1`, `under ${SMALL} px right beside`, `${NARROW} px wide`, `over ${SLOW_CALL_MS / 1000} second,`, `a first screen over ${SLOW_SCREEN_MS / 1000};`, `more than ${MOST_IDLE} calls in`]) assert.ok(plain.includes(said), `HARNESS.md does not say "${said}"`)
  assert.equal(SLOW_START_MS, SLOW_SCREEN_MS)
})

test('new: a plugin under its own name, and what is left of the example', (t) => {
  const at = scratch(t)
  mkdirSync(join(at, 'about'))
  const options = { name: 'Tea Notes', category: 'home', apps: 'tting-os', pluginsDir: join(at, 'plugins'), aboutDir: join(at, 'about') }
  const { dir, left } = makePlugin('tea_notes', options)
  const m = readJson(join(dir, 'plugin.json'))
  assert.deepEqual([m.id, m.version, m.category, m.harness, m.server.bin, m.mcp.name, m.settings.map((s) => s.key)], ['tea_notes', '0.1.0', 'home', 2, 'bin/tea_notes', 'tea-notes', ['model']])
  assert.deepEqual([m.apps, m.minAppVersion], [{ 'tting-os': '0.1.0' }, '99.0.0'])
  assert.match(readFileSync(join(dir, 'ui/widget.js'), 'utf8'), /key: 'tea_notes'/)
  const both = readJson(join(makePlugin('for_both', { ...options, apps: 'tting-task-manager, tting-os' }).dir, 'plugin.json'))
  assert.deepEqual([both.apps, both.minAppVersion], [readJson(join(ROOT, 'plugins/hello/plugin.json')).apps, both.apps['tting-task-manager']])
  for (const apps of [undefined, '', 'tting-task-manager', 'tting-os,other']) assert.throws(() => makePlugin('no_app', { ...options, apps }), /say which app/)
  assert.ok(!existsSync(join(at, 'plugins/no_app')), 'nothing is made before the choice')
  for (const f of walk(dir)) assert.ok(!/\bhello\b|hello_/i.test(readFileSync(join(dir, f), 'utf8').replaceAll('"Hello"', '').replace(/(greeting": "|"en" => "|, ")Hello.*/g, '')) || /^(src\/(tests|greet)\.rs|locales\/)/.test(f), `${f} still says hello`)
  const ko = readJson(join(dir, 'locales/ko.json'))
  assert.deepEqual([ko.name, ko.menu, ko.description], ['Tea Notes', 'Tea Notes', ''])
  const names = [...readFileSync(join(dir, 'Cargo.lock'), 'utf8').matchAll(/^name = "(.*)"$/gm)].map((x) => x[1])
  assert.deepEqual(names, [...names].sort(), 'cargo keeps its lock file in order')
  assert.ok(names.includes('tea_notes') && !names.includes('hello'))
  assert.ok(existsSync(join(at, 'about/tea_notes.mjs')))
  for (const f of ['plugin.json', 'src/greet.rs', 'migrations/0001_greetings.sql', 'skills/greet/SKILL.md', 'locales/en.json', 'about/about.json']) assert.ok(left.some((x) => x.file === f), `${f} is not listed`)
  // The rule stops it until the example is gone, and the changed common file too.
  assert.deepEqual(rulesOf(staticFindings(dir, m)), ['example_left'])
  writeFileSync(join(dir, 'ui/core.js'), `${readFileSync(KIT_CORE, 'utf8')}\n// mine`)
  assert.ok(rulesOf(staticFindings(dir, m)).includes('kit_core'))
  assert.throws(() => makePlugin('tea_notes', options), /already there/)
  assert.throws(() => makePlugin('Tea', options), /must match/)
  assert.throws(() => makePlugin('hello', options), /not be hello/)
  assert.throws(() => makePlugin('b_b', { ...options, category: 'tea' }), /--category/)

  const verify = (...args) => spawnSync(process.execPath, [join(ROOT, 'scripts/verify-plugin.mjs'), 'tea_notes', '--plugins', options.pluginsDir, ...args], { encoding: 'utf8' })
  assert.equal(verify().status, 1)
  assert.match(verify().stdout, /example_left/)
  assert.equal(verify('--manifest').status, 0, 'a release does not look at the contract')
  put(dir, { 'plugin.json': JSON.stringify({ ...m, harness: 3 }) })
  assert.match(verify('--manifest').stdout, /harness must be 1 or 2/)
})

test('dev: the list the app reads', (t) => {
  const home = scratch(t)
  const list = () => readJson(join(home, 'plugins/dev.json'))
  setAttached(home, { add: ['/a'] })
  put(home, { 'plugins/dev.json': JSON.stringify({ dirs: ['/theirs', '/a'], note: 'kept' }) })
  setAttached(home, { add: ['/b'] })
  assert.deepEqual(list(), { dirs: ['/theirs', '/a', '/b'], note: 'kept' })
  setAttached(home, { remove: ['/a', '/b'] })
  assert.deepEqual(list().dirs, ['/theirs'])
  put(home, { 'plugins/dev.json': '{' })
  assert.throws(() => setAttached(home, { add: ['/a'] }), /dev\.json/)
  assert.equal(readFileSync(join(home, 'plugins/dev.json'), 'utf8'), '{', 'a file it cannot read is not written over')
  const names = ['TTING_OS_APP_PORT', 'TTING_TASK_MANAGER_APP_PORT']
  const before = names.map((n) => process.env[n])
  t.after(() => names.forEach((n, i) => { if (before[i] === undefined) delete process.env[n]; else process.env[n] = before[i] }))
  for (const n of names) delete process.env[n]
  assert.equal(portOf(home), 7990)
  put(home, { 'config.yml': 'lang: ko\nports:\n  memory: 1\n  app: 8123\nother:\n  app: 5\n' })
  assert.equal(portOf(home), 8123)
  for (const n of [...names].reverse()) { process.env[n] = names.indexOf(n) + 1; assert.equal(portOf(home), names.indexOf(n) + 1) }
})

test('dev: attaches, copies what changes and detaches at the end', unix, async (t) => {
  const at = scratch(t)
  const id = `harness_test_${process.pid}`
  const dir = fake(join(at, 'plugins', id), '')
  put(dir, { 'ui/a.js': 'one', 'EVAL.json': '{}' })
  mkdirSync(join(at, 'home'))
  t.after(() => rmSync(stageOf(id), { recursive: true, force: true }))
  const code = `import(${JSON.stringify(pathToFileURL(join(ROOT, 'scripts/harness/dev.mjs')).href)}).then((m) => m.dev([${JSON.stringify(id)}], ${JSON.stringify({ home: join(at, 'home'), pluginsDir: join(at, 'plugins') })})).then((c) => process.exit(c))`
  const child = spawn(process.execPath, ['-e', code], { env: { ...process.env, TTING_OS_APP_PORT: '9' } })
  t.after(() => child.kill('SIGKILL'))
  let out = ''
  child.stdout.on('data', (d) => { out += d })
  child.stderr.on('data', (d) => { out += d })
  const until = async (what, ok) => { for (const end = Date.now() + 15_000; !ok(); await new Promise((r) => setTimeout(r, 50))) if (Date.now() > end) { child.kill('SIGKILL'); assert.fail(`${what}\n${out}`) } }
  const dirs = () => { try { return readJson(join(at, 'home/plugins/dev.json')).dirs } catch { return null } }
  await until('attached', () => out.includes('Watching') && dirs()?.[0] === stageOf(id))
  assert.match(out, /not running on port 9/)
  assert.ok(existsSync(join(stageOf(id), 'bin/x.mjs')) && !existsSync(join(stageOf(id), 'EVAL.json')))
  writeFileSync(join(dir, 'ui/a.js'), 'two')
  await until('copied', () => readFileSync(join(stageOf(id), 'ui/a.js'), 'utf8') === 'two')
  rmSync(join(dir, 'ui/a.js'))
  await until('removed', () => !existsSync(join(stageOf(id), 'ui/a.js')))
  const manifest = readFileSync(join(dir, 'plugin.json'), 'utf8')
  writeFileSync(join(dir, 'plugin.json'), manifest.slice(0, 9))
  await until('goes on with a half written file', () => out.includes('not checked this time'))
  writeFileSync(join(dir, 'plugin.json'), manifest)
  await until('copied whole again', () => readFileSync(join(stageOf(id), 'plugin.json'), 'utf8') === manifest)
  child.kill('SIGTERM')
  await new Promise((r) => child.on('close', r))
  assert.deepEqual(dirs(), [])
})

test('a bundle, and what is attached, leave the marks out', (t) => {
  assert.ok(!BUNDLE_ALLOW.includes('EVAL.json'))
  const at = scratch(t)
  put(join(at, 'a'), { 'plugin.json': '{}', 'EVAL.json': '{}', 'ui/x.js': '1' })
  assert.deepEqual(copyFiles(join(at, 'a'), join(at, 'b')).sort(), ['plugin.json', 'ui/x.js'])
  assert.deepEqual(copyFiles(join(at, 'a'), join(at, 'b')), [], 'nothing changed')
})

test('drift: how much of a copy is still the text of the kit', () => {
  assert.equal(shared('a\nb\n', 'b\na'), 100)
  assert.equal(shared('a\nb\nc\nd', 'a\n  b'), 50)
  const lines = []
  drift(['hello'], (l) => lines.push(l))
  assert.match(lines[1], /^hello\s+yes\s+same\s+kit\s+kit\s+kit\s+kit\s+kit$/)
})

test('eval: every category has its questions, and each skill is known', () => {
  const c = criteria(), r = roles()
  const ids = [...c.always, ...c.field].flatMap((g) => g.criteria.map((x) => x.id))
  assert.equal(new Set(ids).size, ids.length, 'an id is used twice')
  assert.deepEqual(Object.keys(r.categories).sort(), [...CATEGORIES].sort())
  const kinds = Object.keys(evidence(join(ROOT, 'plugins/hello'), readJson(join(ROOT, 'plugins/hello/plugin.json')), { answer: {}, screens: [], findings: [] }))
  for (const g of [...c.always, ...c.field]) {
    for (const k of g.look) assert.ok(kinds.includes(k), `${g.skill} looks at ${k}`)
    assert.ok(g.area && (!g.first || new RegExp(g.first)), `${g.skill} has no area`)
  }
  for (const [category, skills] of Object.entries(r.categories)) assert.equal(groupsFor(category, c, r).length, c.always.length + skills.length, `${category} names a skill without questions`)
})

test('eval: a mark needs a quote that is there, and code counts', (t) => {
  const group = { area: 'code', skill: 's', look: ['server'], criteria: ['a', 'b', 'c', 'd', 'e'].map((id) => ({ id, weight: id === 'a' ? 3 : 1, asks: `${id}?` })) }
  const seen = { server: [['src/a.rs', 'fn one() {}\nfn   two() {\n}']] }
  const rows = settle(group, [
    { id: 'a', mark: 'good', file: 'src/a.rs', quote: 'fn two() {', why: 'x' },
    { id: 'b', mark: 'bad', file: 'src/a.rs', quote: 'fn three()', why: 'x' },
    { id: 'c', mark: 'none', file: '', quote: '', why: 'x' },
    { id: 'd', mark: 'part', file: 'src/a.rs', quote: 'fn one()', why: 'x' },
  ], seen)
  assert.deepEqual(rows.map((r) => [r.mark, r.at]), [['good', 'src/a.rs:2'], ['person', ''], ['none', ''], ['part', 'src/a.rs:1'], ['person', '']])
  assert.match(rows[1].why, /quote is not there: src\/a\.rs/)
  assert.deepEqual(score(rows), { score: 88, counted: 2, needs_person: 2, not_applicable: 1, checked_by_person: 0 })
  rows[0].person = 'bad'
  assert.deepEqual([score(rows).score, score(rows).checked_by_person], [13, 1])
  assert.equal(score([]).score, null)
  const at = scratch(t)
  put(at, { 'role-skills/s/SKILL.md': 'the rules' })
  const prompt = promptOf(group, at, seen)
  assert.ok(prompt.includes('the rules') && prompt.includes('- a: a?') && prompt.includes('=== src/a.rs\nfn one()'))
  assert.throws(() => promptOf({ ...group, skill: 'gone' }, at, seen), /SKILL\.md is not there/)
  // A picture has the lines that can be read in it, and a quote from them.
  const shown = (file, quote) => settle({ ...group, look: ['pictures'], criteria: group.criteria.slice(0, 1) }, [{ id: 'a', mark: 'good', file, quote, why: 'x' }], { pictures: [['the first screen, dark theme', 'Title\nSave\nSaved on this computer\nDec 31, 2026, 2:21 AM', 'AAAA']] })[0]
  assert.deepEqual([shown('the first screen, dark theme', 'Save').at, shown('the first screen, dark theme', 'Save').area], ['the first screen, dark theme:2', 'code'])
  assert.equal(shown('the first screen', 'Saved on this computer').at, 'the first screen, dark theme:3', 'the name was shortened, the line is there')
  assert.equal(shown('the first screen', 'Save').mark, 'person', 'too short to tell where it is from')
  assert.equal(shown('the first screen, dark theme', 'Dec 30, 2026, 11:05 PM').mark, 'person')
  const measured = (o) => keyOf(['measured', JSON.stringify(o)])
  assert.equal(measured({ start_ms: 1 }), measured({ start_ms: 2 }), 'other figures are no reason to ask again')
  assert.equal(keyOf(['the first screen', 'at 2:21', 'AAAA']), keyOf(['the first screen', 'at 3:45', 'BBBB']), 'a screen is drawn again each time')
  assert.notEqual(keyOf(['video ko', 'a', 'AAAA', true]), keyOf(['video ko', 'a', 'BBBB', true]), 'a video is another one when it was filmed again')
  assert.match(promptOf({ ...group, skill: 'plugin-short' }, at, seen), /short\.title/, 'a skill of this repository')
  const open = unseen(group, 'There is no video.')
  assert.deepEqual([open.length, score(open)], [5, { score: null, counted: 0, needs_person: 5, not_applicable: 0, checked_by_person: 0 }])
  assert.ok(open.every((r) => r.why === 'There is no video.'))
  assert.notEqual(measured({ start_ms: 1 }), measured({ start_ms: 1, 'with data': {} }), 'another case is')
  assert.equal(shown('the first screen, dark theme', 'Dec 30, 2026, 11:05 AM').at, 'the first screen, dark theme:4', 'a time is another one each time')
})

test('eval: what does not fit in one call goes into the next, and the answers are put together', () => {
  const long = (name, lines, word) => [name, `${word}\n${'x'.repeat(99)}\n`.repeat(lines)]
  const seen = { server: [long('src/a.rs', 900, 'other'), long('src/b.rs', 900, 'SELECT'), ['src/c.rs', 'SELECT']], ui: [['ui/a.js', 'x']] }
  const one = partsOf({ look: ['server', 'ui'], first: 'SELECT' }, seen)
  assert.deepEqual(one.map((p) => p.map(([name]) => name)), [['src/b.rs', 'src/c.rs', 'src/a.rs', 'ui/a.js']], 'without `parts` there is one call, with what matters first')
  const parts = partsOf({ look: ['server', 'ui'], parts: true }, seen)
  assert.equal(parts.length, 2)
  const back = (name) => parts.flat().filter(([n]) => n === name).map(([, text]) => text).join('')
  for (const [name, text] of [...seen.server, ...seen.ui]) assert.equal(back(name), text, `${name} is there whole`)
  const huge = partsOf({ look: ['server'], parts: true }, { server: [long('src/a.rs', 9000, 'a'), ['src/b.rs', 'last']] })
  assert.equal(huge.length, 4)
  assert.equal(huge.at(-1).at(-1)[0], 'src/b.rs')

  const row = (mark, at = '') => ({ id: 'a', mark, at })
  const of = (...marks) => joined(marks.map((m, i) => [row(m, `${i}`)]))[0]
  assert.deepEqual([of('person', 'good').mark, of('good', 'part', 'good').at, of('bad', 'good').mark, of('bad', 'person').mark, of('none', 'person').mark, of('none', 'none').mark], ['good', '1', 'part', 'bad', 'person', 'none'])
})

test('eval: which pictures the judge gets', () => {
  const of = (title, places) => places.flatMap((p) => ['light theme', 'dark theme', '480 px wide'].map((look) => ({ name: `${title}, ${p}, ${look}` })))
  const names = (all) => choose(all).map((p) => p.name)
  const both = names([...of('empty storage', ['A', 'B']), ...of('with data', ['A', 'B', 'C', 'D', 'E', 'F', 'G', 'H'])])
  assert.equal(both.length, 12)
  assert.equal(new Set(both).size, 12)
  assert.deepEqual(both.filter((n) => n.startsWith('empty')), ['empty storage, A, light theme'])
  assert.deepEqual(names(of('empty storage', ['A'])), ['empty storage, A, light theme', 'empty storage, A, 480 px wide', 'empty storage, A, dark theme'], 'without a sample the empty one is all there is')
  const widgets = of('with data', ['the widget "a" (1 by 1)', 'the widget "b" (2 by 2)'])
  assert.deepEqual(names([...of('with data', ['A', 'B', 'C', 'D', 'E', 'F', 'G']), ...widgets]).filter((n) => n.includes('widget')), [widgets[0], widgets[3], widgets[1], widgets[4]].map((p) => p.name), 'they come beside the screens and take no place from them')
  assert.deepEqual(styleCounts('/* gap: 9px */ .a { font-size: 13px; gap: 8px; border-radius: 6px; color: #fff } .b { font-size: 13px; row-gap: 3px; box-shadow: none }'), { font_sizes: ['13px'], font_weights: [], corners: ['6px'], shadows: 0, gaps: ['8px'], own_colors: 1 })
})

const ffmpeg = (...args) => spawnSync('ffmpeg', ['-v', 'error', ...args], { encoding: 'utf8' })
test('the video of a page: what is needed to film it, and what the judge sees of it', { skip: ffmpeg('-version').status !== 0 && 'no ffmpeg here' }, (t) => {
  const at = scratch(t), [dist, pluginsDir] = [join(at, 'dist'), join(at, 'plugins')]
  const step = (title) => ({ image: 'a', title, body: '$t:body' })
  put(join(pluginsDir, 'x'), { 'about/about.json': JSON.stringify({ screens: [], good: [], steps: [step('$t:one'), step('$t:two')], flow: null }), 'ui/main.js': '' })
  assert.throws(() => film('x', { pluginsDir }), /needs "steps" and "short"/)
  put(join(pluginsDir, 'x'), { 'about/about.json': JSON.stringify({ short: { title: '$t:short.title' }, screens: [], good: [], steps: [step('$t:one'), step('$t:two')], flow: null }) })
  for (const l of ['ko', 'en', 'fr']) put(join(pluginsDir, 'x'), { [`about/${l}.json`]: JSON.stringify({ short: { title: `line ${l}` }, one: `first ${l}`, two: `second ${l}`, body: '-' }) })
  assert.throws(() => film('x', { pluginsDir }), /scripts\/about\/x\.mjs is not there/)
  assert.deepEqual(videoPictures('x', { dist, pluginsDir }), [])
  assert.equal(outOfDate('x', { dist, pluginsDir }), false, 'what is not there is not old')
  mkdirSync(join(dist, 'x'), { recursive: true })
  for (const l of ['ko', 'fr']) assert.equal(ffmpeg('-f', 'lavfi', '-i', 'color=c=red:s=108x192:r=5:d=14', '-pix_fmt', 'yuv420p', join(dist, 'x', `x-short-${l}.mp4`)).stderr, '')
  const got = videoPictures('x', { dist, pluginsDir })
  assert.deepEqual(got.map(([name]) => name), ['video ko, from second 0', 'video ko, from second 12', 'first picture of the video in ko, fr'].map((n) => n.replace('ko, fr', languages().required.filter((l) => ['ko', 'fr'].includes(l)).join(', '))))
  assert.match(got[0][1], /^line ko\nfirst ko\nsecond ko\n.*14\.0 seconds in all/)
  assert.deepEqual(got[2][1].split('\n').sort(), ['line fr', 'line ko'])
  const wide = (b64) => Buffer.from(b64, 'base64').readUInt32BE(16)
  assert.deepEqual(got.map(([, , png]) => wide(png)), [1800, 1800, 600])
  assert.equal(outOfDate('x', { dist, pluginsDir }), false)
  const later = new Date(Date.now() + 60_000)
  utimesSync(join(pluginsDir, 'x/ui/main.js'), later, later)
  assert.equal(outOfDate('x', { dist, pluginsDir }), true, 'the screen has changed since')
})

test('the command says what it can do and refuses what it cannot', () => {
  const run = (...args) => spawnSync(process.execPath, [join(ROOT, 'scripts/harness.mjs'), ...args], { encoding: 'utf8' })
  assert.match(run('--help').stdout, /new <id>/)
  assert.equal(run('--help').status, 0)
  assert.equal(run().status, 2)
  assert.match(run('fly').stderr, /no command "fly"/)
  assert.match(run('check', 'nobody').stderr, /plugins\/nobody is not there/)
  assert.match(run('check').stderr, /--all/)
  assert.equal(run('check', 'hello').status, 0)
})
