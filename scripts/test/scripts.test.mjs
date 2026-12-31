import { test } from 'node:test'
import assert from 'node:assert/strict'
import { join, dirname } from 'node:path'
import { fileURLToPath } from 'node:url'
import { cpSync, mkdirSync, mkdtempSync, existsSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { parseMessage, signature } from '../icu.mjs'
import { gate, htmlLiterals } from '../i18n-gate.mjs'
import { verifyPlugin, VIEW_SLOTS, APP_SCOPES, APP_ACTIONS } from '../verify-plugin.mjs'
import { appsOf, buildRegistry, comparable, currentRepo } from '../build-registry.mjs'
import { connectionErrors, connectionsText, inRange } from '../connections.mjs'
import { plan } from '../plan-release.mjs'
import { groupAssets, publishAll } from '../publish.mjs'
import { aboutOf, images } from '../about/about.mjs'
import { namedIn, pieces, plan as schedule, planStep, shared, watched } from '../about/film.mjs'
import { filesOf, lastOf } from '../about/publish.mjs'
import { inquiries } from '../about/inquiries.mjs'
import { packagePlugin } from '../package.mjs'
import { NOTES_MAX_CHARS, changelogSection, languages, readJson } from '../lib.mjs'

const HERE = dirname(fileURLToPath(import.meta.url))
const FIX = join(HERE, 'fixtures')
const PLUGINS = join(FIX, 'plugins')

test('icu: argument names, plural selectors and quoting', () => {
  const { args } = parseMessage("{count, plural, one {# file in {folder}} other {# files}} '{not}' it''s")
  assert.deepEqual([...args.keys()].sort(), ['count', 'folder'])
  assert.deepEqual(args.get('count').selectors[0], ['one', 'other'])
  assert.equal(signature('Hello {name}, {n, number}'), 'n:number,name')
  assert.throws(() => parseMessage('{count, plural, one {x}}'), /other/)
  assert.throws(() => parseMessage('broken {name'), /unclosed|expected/)
})

test('gate: a complete plugin passes in all seven languages', () => {
  const r = gate(['good'], { pluginsDir: PLUGINS, root: FIX })
  assert.deepEqual(r.failed, [])
  assert.deepEqual(r.passed, ['good'])
  assert.equal(r.languages.length, 7)
})

test('gate: a missing language, placeholder drift, manifest literal and static HTML text fail', () => {
  const r = gate(['missing_ko', 'bad_placeholder', 'literal_manifest', 'html_literal'], { pluginsDir: PLUGINS, root: FIX })
  assert.deepEqual(r.passed, [])
  const why = Object.fromEntries(r.failed.map((f) => [f.id, f.reasons.join('\n')]))
  assert.match(why.missing_ko, /missing locales\/ko\.json/)
  assert.match(why.bad_placeholder, /fr: "notice\.done" placeholders differ/)
  assert.match(why.literal_manifest, /plugin\.json description must be "\$t:<key>"/)
  assert.match(why.html_literal, /ui\/index\.html: static text/)
})

test('gate: html literal detection ignores scripts, styles and markup', () => {
  assert.deepEqual(htmlLiterals('<div data-i18n="a"></div><script>const x = "Hello"</script><style>.a{}</style>'), [])
  assert.deepEqual(htmlLiterals('<p>Hello</p>'), ['Hello'])
})

test('verify: a complete manifest is valid and bad manifests are reported', () => {
  assert.deepEqual(verifyPlugin(join(PLUGINS, 'good'), 'good'), [])
  assert.ok(verifyPlugin(join(PLUGINS, 'good'), 'other').some((e) => /folder name/.test(e)))
})

test('verify: views and app permissions follow the tting-task-manager manifest', () => {
  const dir = mkdtempSync(join(tmpdir(), 'views-'))
  try {
    cpSync(join(PLUGINS, 'good'), join(dir, 'good'), { recursive: true })
    const file = join(dir, 'good', 'plugin.json')
    const base = readJson(file)
    const write = (patch) => writeFileSync(file, JSON.stringify({ ...base, ...patch }))
    write({ contributes: { views: [{ slot: 'tasks.view', id: 'folder', label: '$t:name', entry: 'ui/index.html' }] }, permissions: { ...base.permissions, app: ['tasks:read', 'app.finish'] } })
    assert.deepEqual(verifyPlugin(join(dir, 'good'), 'good'), [])
    write({ contributes: { views: [{ slot: 'tasks.view', id: 'Bad', label: '$t:name', entry: '../x.html', replaces: 'list' }] }, permissions: { ...base.permissions, app: ['settings:write'] } })
    const errors = verifyPlugin(join(dir, 'good'), 'good').join('\n')
    assert.match(errors, /permissions\.app: unknown "settings:write"/)
    assert.match(errors, /\.id is invalid/)
    assert.match(errors, /\.entry must be/)
    assert.match(errors, /\.replaces must be/)
    write({ contributes: { views: [{ slot: 'tasks.view', id: 'folder', label: 'Folders', entry: 'ui/index.html' }] } })
    const r = gate(['good'], { pluginsDir: dir, root: FIX })
    assert.match(r.failed[0]?.reasons.join('\n') ?? '', /contributes\.views\[0\]\.label/)
  } finally {
    rmSync(dir, { recursive: true, force: true })
  }
})

test('verify: the six view slots and every app scope and action of tting-task-manager are accepted', () => {
  assert.deepEqual(VIEW_SLOTS, ['tasks.view', 'today.view', 'people.view', 'note.view', 'graph.view', 'trigger.view'])
  assert.equal(APP_SCOPES.length, 16)
  assert.equal(APP_ACTIONS.length, 14)
  const dir = mkdtempSync(join(tmpdir(), 'slots-'))
  try {
    cpSync(join(PLUGINS, 'good'), join(dir, 'good'), { recursive: true })
    const file = join(dir, 'good', 'plugin.json')
    const base = readJson(file)
    const write = (patch) => writeFileSync(file, JSON.stringify({ ...base, ...patch }))
    const view = (slot, i) => ({ slot, id: `v${i}`, label: '$t:name', entry: 'ui/index.html' })
    write({ contributes: { views: VIEW_SLOTS.map(view) }, permissions: { ...base.permissions, app: [...APP_SCOPES, ...APP_ACTIONS] } })
    assert.deepEqual(verifyPlugin(join(dir, 'good'), 'good'), [])
    write({ contributes: { views: [view('mail.view', 0)] } })
    assert.match(verifyPlugin(join(dir, 'good'), 'good').join('\n'), /\.slot must be one of tasks\.view, today\.view, people\.view, note\.view, graph\.view, trigger\.view/)
    write({ menu: { label: '$t:menu' } })
    assert.match(verifyPlugin(join(dir, 'good'), 'good').join('\n'), /menu needs section and label/)
    write({ menu: { section: 'work', label: '$t:menu', header: 'own' } })
    assert.deepEqual(verifyPlugin(join(dir, 'good'), 'good'), [])
    write({ menu: { section: 'work', label: '$t:menu', header: 'none' } })
    assert.match(verifyPlugin(join(dir, 'good'), 'good').join('\n'), /menu\.header/)
    write({ menu: null })
    assert.deepEqual(verifyPlugin(join(dir, 'good'), 'good'), [])
  } finally {
    rmSync(dir, { recursive: true, force: true })
  }
})

test('verify: provides and requires.plugins name their calls', () => {
  const dir = mkdtempSync(join(tmpdir(), 'provides-'))
  try {
    cpSync(join(PLUGINS, 'good'), join(dir, 'good'), { recursive: true })
    const file = join(dir, 'good', 'plugin.json')
    const base = readJson(file)
    const errors = (patch) => {
      writeFileSync(file, JSON.stringify({ ...base, ...patch }))
      return verifyPlugin(join(dir, 'good'), 'good').join('\n')
    }
    assert.equal(errors({ provides: [{ method: 'share.month_total', about: 'One month.' }], requires: { plugins: [{ id: 'other', range: '^0.1', methods: ['state'] }], mcp: [] } }), '')
    assert.match(errors({ provides: [{ method: 'Bad', about: '' }] }), /provides\[0\]\.method is invalid[^]*provides\[0\]\.about/)
    assert.match(errors({ provides: [{ method: 'a', about: 'x' }, { method: 'a', about: 'y' }] }), /provides\[1\]\.method is invalid or duplicated/)
    assert.match(errors({ provides: {} }), /provides must be an array/)
    assert.match(errors({ requires: { plugins: [{ id: 'other', range: '0.1.0' }], mcp: [] } }), /range must look like[^]*methods must list/)
  } finally {
    rmSync(dir, { recursive: true, force: true })
  }
})

test('connections: a call must be provided by a plugin of a fitting version', () => {
  assert.deepEqual(['0.0.9', '0.1.0', '0.1.12', '0.2.0'].map((v) => inRange(v, '^0.1')), [false, true, true, false])
  assert.deepEqual(['1.1.9', '1.2.0', '1.9.0', '2.0.0'].map((v) => inRange(v, '^1.2')), [false, true, true, false])
  const dir = mkdtempSync(join(tmpdir(), 'connections-'))
  try {
    const put = (id, m) => {
      mkdirSync(join(dir, id), { recursive: true })
      writeFileSync(join(dir, id, 'plugin.json'), JSON.stringify({ id, version: '0.1.0', ...m }))
    }
    const asks = (want) => put('reader', { requires: { plugins: [{ id: 'giver', range: '^0.1', methods: ['share.total'], ...want }] } })
    put('giver', { provides: [{ method: 'share.total', about: 'One | total.' }] })
    asks({})
    assert.deepEqual(connectionErrors(dir), [])
    assert.match(connectionsText(dir), /\| `giver` \| `share\.total` \| One \\\| total\. \| `reader` \|/)
    asks({ methods: ['entries.delete'] })
    assert.match(connectionErrors(dir).join(), /does not provide "entries\.delete"/)
    asks({ range: '^0.2' })
    assert.match(connectionErrors(dir).join(), /0\.1\.0 is not in \^0\.2/)
    asks({ id: 'nobody' })
    assert.match(connectionErrors(dir).join(), /is not a plugin here/)
  } finally {
    rmSync(dir, { recursive: true, force: true })
  }
})

test('changelog: a version gets its own section, without its heading', () => {
  const text = '# Changelog\r\n\r\n## 0.10.0\r\n\r\n- Ten.\r\n\r\n### Details\r\n\r\nMore.\r\n\r\n## 0.1.0\r\n\r\n- One.\r\n\r\n## 0.0.9\r\n'
  assert.equal(changelogSection(text, '0.10.0'), '- Ten.\n\n### Details\n\nMore.')
  assert.equal(changelogSection(text, '0.1.0'), '- One.')
  assert.equal(changelogSection(text, '0.0.9'), null)
  assert.equal(changelogSection(text, '0.1'), null)
})

test('verify: a plugin without a known category or icon is refused', () => {
  const tmp = mkdtempSync(join(tmpdir(), 'category-'))
  try {
    const dir = join(tmp, 'good')
    cpSync(join(PLUGINS, 'good'), dir, { recursive: true })
    const m = readJson(join(dir, 'plugin.json'))
    for (const category of [undefined, 'productivity']) {
      writeFileSync(join(dir, 'plugin.json'), JSON.stringify({ ...m, category }))
      assert.match(verifyPlugin(dir, 'good').join(), /^category must be one of money/)
    }
    writeFileSync(join(dir, 'plugin.json'), JSON.stringify(m))
    mkdirSync(join(dir, 'about'), { recursive: true })
    writeFileSync(join(dir, 'about', 'about.json'), JSON.stringify({ icon: 'no-such-icon' }))
    assert.match(verifyPlugin(dir, 'good').join(), /icon "no-such-icon"/)
  } finally { rmSync(tmp, { recursive: true, force: true }) }
})

test('verify: a version without its own changelog text is refused', () => {
  const dir = mkdtempSync(join(tmpdir(), 'notes-'))
  try {
    cpSync(join(PLUGINS, 'good'), join(dir, 'good'), { recursive: true })
    const at = join(dir, 'good')
    writeFileSync(join(at, 'plugin.json'), JSON.stringify({ ...readJson(join(at, 'plugin.json')), version: '0.2.0' }))
    assert.deepEqual(verifyPlugin(at, 'good'), ['CHANGELOG.md has no text under "## 0.2.0"'])
    writeFileSync(join(at, 'CHANGELOG.md'), '# Changelog\n\n## 0.2.0\n\n- New.\n\n## 0.1.0\n\n- First version.\n')
    assert.deepEqual(verifyPlugin(at, 'good'), [])
    writeFileSync(join(at, 'CHANGELOG.md'), `# Changelog\n\n## 0.2.0\n\n${'x'.repeat(NOTES_MAX_CHARS + 1)}\n`)
    assert.match(verifyPlugin(at, 'good').join('\n'), /longer than 8000 characters/)
  } finally {
    rmSync(dir, { recursive: true, force: true })
  }
})

test('plan: only passing plugins with a version that is not released are built, once per platform', () => {
  const m = plan({ passed: ['good'], failed: [{ id: 'missing_ko', reasons: [] }] }, () => false, PLUGINS)
  assert.deepEqual(m.include.map((e) => [e.id, e.platform]), [['good', 'any']])
  assert.deepEqual(plan({ passed: ['good'], failed: [] }, () => true, PLUGINS).include, [])
  assert.deepEqual(plan({ passed: ['good'], failed: [] }, () => false, PLUGINS, 'linux-x64').include.map((e) => e.platform), ['any'], 'a plugin without a build of its own is still planned')
  const dir = mkdtempSync(join(tmpdir(), 'plan-'))
  try {
    mkdirSync(join(dir, 'built'))
    writeFileSync(join(dir, 'built/plugin.json'), JSON.stringify({ id: 'built', version: '0.1.0', platforms: ['windows-x64', 'macos-x64', 'linux-x64'] }))
    const on = (only) => plan({ passed: ['built'], failed: [] }, () => false, dir, only).include.map((e) => e.platform)
    assert.deepEqual([on(), on('linux-x64')], [['windows-x64', 'macos-x64', 'linux-x64'], ['linux-x64']])
  } finally { rmSync(dir, { recursive: true, force: true }) }
})

test('publish: assets are grouped by plugin version', () => {
  const g = groupAssets(['good-any/good-0.1.0-any.tar.gz', 'good-any/good-0.1.0-any.tar.gz.sha256', 'x/readme.txt'])
  assert.deepEqual(g, [{ id: 'good', version: '0.1.0', files: ['good-any/good-0.1.0-any.tar.gz', 'good-any/good-0.1.0-any.tar.gz.sha256'] }])
})

/** GitHub as `gh` shows it: `broken` says how many times publishing a tag fails, and what it leaves behind */
function fakeGithub(broken = {}) {
  const at = {}
  const ok = (stdout = '') => ({ status: 0, stdout, stderr: '' })
  const no = { status: 1, stdout: '', stderr: 'HTTP 500' }
  const gh = ([, verb, tag]) => {
    if (verb === 'view') return at[tag] ? ok(`${at[tag] === 'draft'}\n`) : { ...no, stderr: 'release not found' }
    if (verb === 'upload') return ok()
    const b = broken[tag]
    if (b?.times > 0) {
      b.times--
      at[tag] = b.leaves
      return no
    }
    at[tag] = 'published'
    return ok()
  }
  return { at, gh }
}
const release = (tag) => ({ tag, paths: ['a.tar.gz'], create: [] })

test('publish: a release GitHub failed on is tried again, also when it left a draft', async () => {
  const { at, gh } = fakeGithub({ a: { times: 1 }, b: { times: 2, leaves: 'draft' } })
  const waits = []
  assert.deepEqual(await publishAll([release('a'), release('b'), release('c')], gh, async (ms) => waits.push(ms)), [])
  assert.deepEqual(at, { a: 'published', b: 'published', c: 'published' })
  assert.deepEqual(waits, [15_000, 15_000, 30_000])
})

test('publish: one that does not get through is named, and the others still go out', async () => {
  const { at, gh } = fakeGithub({ a: { times: 9 } })
  assert.deepEqual(await publishAll([release('a'), release('b')], gh, async () => {}), ['a'])
  assert.equal(at.b, 'published')
})

test('registry: lists passing plugins, delists failing or removed ones', () => {
  const langs = languages(FIX)
  const asset = (id) => ({ name: `${id}-0.1.0-any.tar.gz`, url: `https://github.com/o/r/releases/download/${id}-v0.1.0/${id}-0.1.0-any.tar.gz`, size: 10, sha256: 'a'.repeat(64) })
  const releases = [
    { tag: 'good-v0.1.0', publishedAt: '2026-12-13T15:57:32Z', assets: [asset('good')] },
    { tag: 'missing_ko-v0.1.0', assets: [asset('missing_ko')] },
    { tag: 'gone-v0.1.0', assets: [asset('gone')] },
    { tag: 'registry-v3', assets: [] },
  ]
  const gateResult = gate(['good', 'missing_ko'], { pluginsDir: PLUGINS, root: FIX })
  const reg = buildRegistry({
    repo: 'o/r', serial: 4, now: '2026-12-13T00:00:00Z', releases, gateResult, pluginsDir: PLUGINS, langs,
    manifestAt: (id) => readJson(join(PLUGINS, existsSync(join(PLUGINS, id)) ? id : 'good', 'plugin.json')),
  })
  assert.deepEqual(reg.plugins.map((p) => p.id), ['good'])
  assert.equal(reg.plugins[0].name.ko, '예제')
  assert.deepEqual([reg.plugins[0].category, reg.plugins[0].shelf], ['productivity', 'common'])
  assert.equal(reg.plugins[0].versions[0].assets.any.sha256, 'a'.repeat(64))
  assert.equal(reg.plugins[0].versions[0].notes, '- First version.')
  assert.equal(reg.plugins[0].versions[0].releasedAt, '2026-12-13T15:57:32Z')
  assert.deepEqual(reg.delisted, [{ id: 'gone', reason: 'removed' }, { id: 'missing_ko', reason: 'i18n' }])
  assert.equal(comparable(reg), comparable({ ...reg, serial: 9, generated_at: 'later' }))
})

test('registry: repo and asset URLs carry the name of the repository', () => {
  assert.equal(currentRepo({ GITHUB_REPOSITORY: 'o/plugins' }), 'o/plugins')
  const langs = languages(FIX)
  const gateResult = gate(['good'], { pluginsDir: PLUGINS, root: FIX })
  const build = (repo, urlRepo) => buildRegistry({
    repo, serial: 1, now: '2026-12-20T00:00:00Z', gateResult, pluginsDir: PLUGINS, langs,
    releases: [{ tag: 'good-v0.1.0', assets: [{ name: 'good-0.1.0-any.tar.gz', url: `https://github.com/${urlRepo}/releases/download/good-v0.1.0/good-0.1.0-any.tar.gz`, size: 10, sha256: 'a'.repeat(64) }] }],
    manifestAt: () => readJson(join(PLUGINS, 'good', 'plugin.json')),
  })
  const reg = build('o/plugins', 'o/plugins')
  assert.equal(reg.repo, 'o/plugins')
  assert.ok(reg.plugins[0].versions[0].assets.any.url.startsWith('https://github.com/o/plugins/releases/download/'))
  assert.throws(() => build('o/plugins', 'o/elsewhere'), /is not a release of o\/plugins/)
})

/** A copy of the fixtures where `good` has an introduction. */
function withAbout(t, change = () => {}) {
  const pluginsDir = mkdtempSync(join(tmpdir(), 'about-'))
  t.after(() => rmSync(pluginsDir, { recursive: true, force: true }))
  cpSync(join(PLUGINS, 'good'), join(pluginsDir, 'good'), { recursive: true })
  const files = {
    about: {
      icon: 'hand',
      screens: [{ image: 'now', title: '$t:now', body: '$t:now_body' }],
      good: [],
      steps: [{ image: 'step-one', title: '$t:one' }],
      flow: { from: [{ title: '$t:from' }], work: [{ title: '$t:work', ai: true }], to: [] },
    },
    ...Object.fromEntries(languages(FIX).required.map((l) => [l, Object.fromEntries(['now', 'now_body', 'one', 'from', 'work'].map((k) => [k, `${k} ${l}`]))])),
  }
  change(files)
  mkdirSync(join(pluginsDir, 'good/about'))
  for (const [name, body] of Object.entries(files)) writeFileSync(join(pluginsDir, 'good/about', `${name}.json`), JSON.stringify(body))
  return pluginsDir
}

test('about: texts come in each language and the pictures are named once', (t) => {
  const pluginsDir = withAbout(t)
  assert.deepEqual(gate(['good'], { pluginsDir, root: FIX }).failed, [])
  const about = aboutOf('good', 'ko', pluginsDir)
  assert.deepEqual(about.screens, [{ image: 'now', title: 'now ko', body: 'now_body ko' }])
  assert.deepEqual(about.flow.work, [{ title: 'work ko', ai: true }])
  assert.deepEqual(images(about), ['cover', 'now', 'step-one'])
})

test('about: the Customer Service sample raises the spike alert on every weekday and hour', () => {
  const sample = readJson(join(HERE, '../about/samples/ko.json')).customer_service
  const day = 864e5
  for (let hour = 0; hour < 7 * 24; hour++) {
    const now = Date.UTC(2026, 11, 27, hour) - 9 * 36e5
    const perDay = {}
    for (const row of inquiries(sample, now).split('\n').slice(1).map((line) => line.slice(1, -1).split('","'))) {
      if (row[4] === sample.types[0]) perDay[row[1].slice(0, 10)] = (perDay[row[1].slice(0, 10)] ?? 0) + 1
    }
    const [yesterday, ...base] = Array.from({ length: 15 }, (_, k) => perDay[new Date(now + 9 * 36e5 - (k + 1) * day).toISOString().slice(0, 10)] ?? 0)
    const mean = base.reduce((a, b) => a + b) / base.length
    const sd = Math.sqrt(base.reduce((a, v) => a + (v - mean) ** 2, 0) / (base.length - 1))
    assert.ok((yesterday - mean) / sd > 3, `${new Date(now).toISOString()}: ${yesterday} against ${mean} ± ${sd}`)
  }
})

test('about: the gate reports a missing language, key and a text written in place', (t) => {
  const pluginsDir = withAbout(t, (f) => {
    delete f.ja
    delete f.ko.work
    f.fr.old = 'x'
    f.about.steps[0].title = 'Type a name'
    f.about.steps[0].image = '../one'
  })
  const why = gate(['good'], { pluginsDir, root: FIX }).failed[0].reasons.join('\n')
  assert.match(why, /missing about\/ja\.json/)
  assert.match(why, /about\/ko\.json: missing work/)
  assert.match(why, /about\/fr\.json: unused one, old/)
  assert.match(why, /"Type a name" must be/)
  assert.match(why, /bad picture name "\.\.\/one"/)
})

test('registry: carries the color and the first line of the video that is out', (t) => {
  const langs = languages(FIX)
  const app = { icon: 'hand', tile: 'teal' }
  const build = (change, over = {}, { fileAt, film } = {}) => {
    const pluginsDir = withAbout(t, change)
    const file = join(pluginsDir, 'good/plugin.json')
    writeFileSync(file, JSON.stringify({ ...readJson(file), category: 'money', ...over }))
    const asset = (tag, name) => ({ name, url: `https://github.com/o/r/releases/download/${tag}/${name}`, size: 1, sha256: 'a'.repeat(64) })
    return buildRegistry({
      repo: 'o/r', serial: 1, now: '2026-12-21T00:00:00Z', gateResult: { passed: ['good'], failed: [] }, pluginsDir, langs, manifestAt: () => readJson(file), fileAt,
      releases: [
        { tag: 'good-v0.1.0', assets: [asset('good-v0.1.0', 'good-0.1.0-any.tar.gz')] },
        { tag: 'good-about-v2', assets: langs.required.flatMap((l) => [`good-about-${l}.tar.gz`, ...(film ? [`good-short-${l}.mp4`] : [])]).map((name) => asset('good-about-v2', name)) },
      ],
    }).plugins[0]
  }
  const titled = (f) => {
    f.about.short = { title: '$t:short' }
    for (const l of langs.required) f[l].short = `short ${l}`
  }
  const each = (word) => Object.fromEntries(langs.required.map((l) => [l, `${word} ${l}`]))
  const now = build(titled, { app })
  assert.deepEqual([now.tile, now.headline], ['teal', each('short')])
  const plain = build()
  assert.deepEqual([plain.tile, plain.headline], ['green', each('now')], 'the video takes the color of the category and the first picture')
  assert.equal('headline' in build((f) => { delete f.ja.now }), false, 'a line in some languages only is not shown')

  const then = { 'plugin.json': { category: 'study' }, 'about/about.json': { screens: [], good: [], steps: [], short: { title: '$t:t' } } }
  const fileAt = (tag, id, name) => (tag === 'good-about-v2' && id === 'good' ? (then[name] ?? { t: `then ${name.slice(6, -5)}` }) : null)
  const older = build(titled, { app }, { fileAt, film: true })
  assert.deepEqual([older.tile, older.headline], ['amber', each('then')], 'the plugin has changed since its video was made')
  assert.equal(build(titled, { app }, { fileAt }).tile, 'teal', 'without a video there is nothing to match')
  assert.equal(build(titled, { app }, { film: true }).tile, 'teal', 'the page was released before its plugin was merged')
})

test('registry: carries the newest introduction that has a pack for every language', () => {
  const langs = languages(FIX)
  const pack = (n, lang) => ({ name: `good-about-${lang}.tar.gz`, url: `https://github.com/o/r/releases/download/good-about-v${n}/good-about-${lang}.tar.gz`, size: n, sha256: 'b'.repeat(64) })
  const build = (...abouts) => buildRegistry({
    repo: 'o/r', serial: 1, now: '2026-12-21T00:00:00Z', gateResult: gate(['good'], { pluginsDir: PLUGINS, root: FIX }), pluginsDir: PLUGINS, langs,
    releases: [{ tag: 'good-v0.1.0', assets: [{ name: 'good-0.1.0-any.tar.gz', url: 'https://github.com/o/r/releases/download/good-v0.1.0/good-0.1.0-any.tar.gz', size: 10, sha256: 'a'.repeat(64) }] }, ...abouts],
    manifestAt: () => readJson(join(PLUGINS, 'good', 'plugin.json')),
  }).plugins[0].about
  const whole = (n) => ({ tag: `good-about-v${n}`, assets: langs.required.map((l) => pack(n, l)) })
  assert.equal(build(), undefined)
  assert.equal(build({ tag: 'good-about-v1', assets: [pack(1, 'en')] }), undefined)
  const about = build(whole(9), whole(10), { tag: 'good-about-v11', assets: [pack(11, 'en')] })
  assert.equal(about.version, 10)
  assert.deepEqual(Object.keys(about.packs).sort(), [...langs.required].sort())
  assert.deepEqual(about.packs['pt-BR'], { url: 'https://github.com/o/r/releases/download/good-about-v10/good-about-pt-BR.tar.gz', sha256: 'b'.repeat(64), size: 10 })
  const short = (lang) => ({ ...pack(12, lang), name: `good-short-${lang}.mp4`, url: `https://github.com/o/r/releases/download/good-about-v12/good-short-${lang}.mp4` })
  const film = (langsOf) => build({ ...whole(12), assets: [...whole(12).assets, ...langsOf.map(short)] })
  assert.equal(about.shorts, undefined)
  assert.equal(film(['en']).shorts, undefined, 'a video in some languages only is not shown')
  assert.deepEqual(Object.keys(film(langs.required).shorts).sort(), [...langs.required].sort())
  assert.ok(film(langs.required).shorts.ko.url.endsWith('/good-short-ko.mp4'))
})

test('registry: says which app each version runs in', () => {
  const old = (minAppVersion, ...app) => appsOf({ minAppVersion, permissions: { app } })
  assert.deepEqual(old('0.1.150', 'tasks:read'), { 'tting-os': '0.1.0', 'tting-task-manager': '0.1.150' })
  assert.deepEqual(old('0.1.154'), { 'tting-os': '0.1.0', 'tting-task-manager': '0.1.154' })
  assert.deepEqual(old('0.1.158'), { 'tting-task-manager': '0.1.158' }, 'tting-os does not have what came later')
  assert.deepEqual(old('0.1.150', 'process:read'), { 'tting-task-manager': '0.1.150' })
  assert.deepEqual(appsOf({ minAppVersion: '99.0.0', apps: { 'tting-os': '0.1.3' } }), { 'tting-os': '0.1.3' })
})

test('package: builds a tar.gz with a matching sha256 file', () => {
  const out = mkdtempSync(join(tmpdir(), 'pkg-'))
  try {
    const r = packagePlugin('good', 'any', { out, pluginsDir: PLUGINS })
    assert.ok(existsSync(r.file))
    assert.equal(readFileSync(`${r.file}.sha256`, 'utf8').split(/\s+/)[0], r.sha256)
    assert.throws(() => packagePlugin('good', 'windows-x64', { out, pluginsDir: PLUGINS }), /does not target/)
  } finally { rmSync(out, { recursive: true, force: true }) }
})

const pressed = (key, state, more = {}) => ({ act: 'click', key, x: 100, y: 200, states: [state], ...more })
const filmed = (events, last) => ({ image: 'step', w: 480, h: 600, states: [], events, last, box: null })

test('video: a step shows its presses in order and ends on its last picture', () => {
  const p = planStep(filmed([pressed('a', 1), { states: [2] }, pressed('b', 3)], 4))
  assert.equal(p.acts, 2)
  assert.deepEqual(p.states.map((s) => s.state), [0, 1, 2, 3, 4])
  for (const track of [p.states, p.cursor, p.camera, p.presses]) assert.ok(track.every((k, i) => !i || k.t >= track[i - 1].t), 'time only goes forward')
  assert.ok(p.long >= p.t + 1 && p.long <= 7.5, `${p.long} s`)
})

test('video: a long step keeps what is done last', () => {
  const many = Array.from({ length: 12 }, (_, i) => pressed(`k${i}`, i + 1))
  const p = planStep(filmed(many, 12))
  assert.ok(p.acts < 12 && p.long <= 7.5, `${p.acts} presses in ${p.long} s`)
  assert.equal(p.states.at(-1).state, 12)
  assert.equal(p.states[0].state, 12 - p.acts, 'it begins at the picture before the first press it shows')
})

test('video: a step does not repeat the presses the step before began with', () => {
  const one = filmed([pressed('open', 1)], 1), two = filmed([pressed('open', 1), pressed('save', 2)], 2)
  assert.equal(shared(undefined, one), 0)
  assert.equal(shared(one, two), 1)
  // The answer that came by itself was seen in the step before, unless it is all this step shows.
  const asked = filmed([pressed('ask', 1), { states: [2] }], 2)
  assert.equal(shared(asked, filmed([pressed('ask', 1), { states: [2] }, { states: [3] }, pressed('save', 4)], 4)), 3)
  assert.equal(shared(asked, filmed([pressed('ask', 1), { states: [2] }], 2)), 1)
  assert.equal(shared(asked, filmed([pressed('other', 1)], 1)), 0)
  const p = schedule([one, two], ['One', 'Two'])
  assert.deepEqual(p.parts.map((x) => x.acts), [1, 1])
  assert.equal(p.parts[1].states[0].state, 1)
  assert.equal(p.parts[1].from, p.parts[0].from + p.parts[0].long)
  assert.ok(p.long > p.end)
})

test('video: the cursor goes to the button a title names, and the next step does not press it again', () => {
  assert.deepEqual(namedIn('‘기록 넣기’에 글을 붙이고 ‘읽기’를 눌러요'), ['읽기', '기록 넣기'])
  assert.deepEqual(namedIn('See at once which ship’s survey is due'), [])
  assert.deepEqual(namedIn('Dans « Ajouter », cliquez sur « Lire »'), ['Lire', 'Ajouter'])
  const one = filmed([{ ...pressed('point Read', 0), point: true, label: 'Read', states: [] }], 0)
  const two = filmed([{ ...pressed('click #read', 1), label: 'Read' }, { states: [2] }, { ...pressed('click #save', 3), label: 'Save' }], 3)
  const p = schedule([one, two], ['One', 'Two'])
  assert.deepEqual(p.parts.map((x) => x.acts), [1, 1])
  assert.equal(p.parts[1].states[0].state, 2, 'it begins with what was read')
})

test('video: a line breaks between words, and never inside the name of a button', () => {
  const whole = (lang, text, ...parts) => { const cut = pieces(text, lang); assert.equal(cut.join(''), text); for (const x of parts) assert.ok(cut.some((w) => w.includes(x)), `${x} is cut: ${cut.join('/')}`) }
  whole('en', 'See at once which ship’s survey is due', 'ship’s')
  whole('ko', '사람을 적고 ‘인사말 만들기’를 눌러요', '‘인사말 만들기’를')
  whole('fr', 'Cliquez sur « Revoir les dates »', '« Revoir les dates »')
  whole('ja', '船員を追加し、「予定勤務」を塗ります', '「予定勤務」を')
  whole('ja', '「新しい契約」で契約書をアップロードします', '契約書を')
  whole('ja', '忘れていたサブスクを見つける', 'サブスクを')
  whole('ja', '「要対応」を1つずつ片付けます', '1つずつ')
  whole('zh-Hans', '在“入库”中打开“读取文字”，粘贴文字', '“读取文字”，')
  whole('zh-Hans', '查看当天的架构图，撰写通知', '架构图，')
  whole('zh-Hans', '像说话一样写，账就记好了', '写，')
  assert.ok(!pieces('像说话一样写，账就记好了', 'zh-Hans').some((w) => /，./.test(w)), 'a line may begin after a comma')
})

test('video: only what a person does on the plugin is noted as a press, on the real parts of the page', async () => {
  const done = []
  const part = (name) => ({ name, boundingBox() {}, locator: (x) => part(`${name} ${x?.name ?? x}`), count: async () => 2, click: async () => 'clicked' })
  const rec = { act: async (t, kind, args) => { done.push([t.name, kind, args]); return t[kind](...args) }, look: async () => { done.push('look') } }
  const page = watched(part('page'), rec)
  const row = page.locator('row')
  assert.equal(await page.locator(row).locator('button').click({ force: true }), 'clicked')
  assert.equal(await row.count(), 2)
  assert.deepEqual(done, [['page page row button', 'click', [{ force: true }]], 'look'])
})

test('video: a step begins with the page its script loaded again', async () => {
  const p = planStep({ ...filmed([pressed('open', 2)], 2), began: 1 })
  assert.equal(p.states[0].state, 1)
  const done = []
  const page = { locator: () => null, reload: async () => { done.push('reload') } }
  await watched(page, { begin: async () => { done.push('begin') }, look: async () => { done.push('look') } }).reload()
  assert.deepEqual(done, ['reload', 'begin'])
})

test('video: a page is released with a pack and a video of every language', () => {
  const have = new Set(['x-about-ko.tar.gz', 'x-short-ko.mp4', 'x-short-en.mp4'])
  const r = filesOf('x', ['ko', 'en'], (f) => have.has(f))
  assert.deepEqual([r.files.length, r.packs, r.shorts], [4, ['x-about-en.tar.gz'], []])
  assert.equal(lastOf('x', ['x-about-v2', 'x-about-v10', 'xx-about-v11', 'x-v3']), 10)
  assert.equal(lastOf('y', ['x-about-v2']), 0)
})
