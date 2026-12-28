// End-to-end checks of "find blogs from my interests" (find_sources · add_sources): the plugin's own screen in WebKit,
// a fake model and made-up blogs on 127.0.0.1. Needs a debug build with the `e2e` feature in the repo's target/ (the
// feature lets the addresses the model suggests be on this machine; release builds never have it) and a
// tting-task-manager checkout for the color tokens and Playwright (TTM_APP, as for scripts/about; unset, it is
// ../tting-task-manager/apps beside this repository, and a value given must be an absolute path):
//   (cd plugins/daily_article && CARGO_TARGET_DIR=../../target cargo build --features e2e)
//   node --test --test-force-exit plugins/daily_article/e2e/*.e2e.mjs
// A failed test can leave its made-up sites and the plugin running: --test-force-exit ends the run anyway, and each
// test has a time limit so one that waits on an answer that never comes fails instead of hanging.
import { after, before, test } from 'node:test'
import assert from 'node:assert/strict'
import { cpSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync } from 'node:fs'
import { createServer } from 'node:http'
import { tmpdir } from 'node:os'
import { dirname, join } from 'node:path'
import { fileURLToPath } from 'node:url'
import { BUNDLE_ALLOW } from '../../../scripts/lib.mjs'
import { start, until } from '../../../scripts/about/rig.mjs'
import { launch } from '../../../scripts/about/shots.mjs'

const PLUGIN = join(dirname(fileURLToPath(import.meta.url)), '..')
const BIN = process.env.DAILY_ARTICLE_BIN ?? join(PLUGIN, '..', '..', 'target', 'debug', 'daily_article')
const KO = JSON.parse(readFileSync(join(PLUGIN, 'locales', 'ko.json'), 'utf8'))
const ko = (key, vars = {}) => Object.entries(vars).reduce((s, [k, v]) => s.replaceAll(`{${k}}`, String(v)), key.split('.').reduce((o, k) => o?.[k], KO))
/** The `other` branch of a plural message with its count: `plural('ui.find_add', 2)`. */
const plural = (key, count) => /other \{([^}]*)\}/.exec(ko(key))[1].replaceAll('#', String(count))
const INTEREST = 'AI agent 개발자, 트렌드와 최신 논문'
const MAX_SHORTS = 10
const DAY = 864e5
const LIMIT = { timeout: 180_000 }
const NOW = Date.now()
const temps = []
let browser

/** The plugin as the app gets it: the bundled files of plugins/daily_article and the debug binary in bin/. */
function bundle() {
  const dir = mkdtempSync(join(tmpdir(), 'daily-article-e2e-'))
  temps.push(dir)
  for (const name of BUNDLE_ALLOW) if (name !== 'bin' && existsSync(join(PLUGIN, name))) cpSync(join(PLUGIN, name), join(dir, name), { recursive: true })
  mkdirSync(join(dir, 'bin'))
  cpSync(BIN, join(dir, 'bin', 'daily_article'))
  return dir
}

/** One made-up site: `routes(base)` maps a path to { type, body }. Counts the requests of each path. */
async function site(routes) {
  const hits = {}
  let table = {}
  const server = createServer((req, res) => {
    const path = req.url.split('?')[0]
    hits[path] = (hits[path] ?? 0) + 1
    const r = table[path]
    if (!r) { res.statusCode = 404; res.end('not found'); return }
    res.setHeader('content-type', r.type)
    res.end(r.body)
  })
  await new Promise((r) => server.listen(0, '127.0.0.1', r))
  const base = `http://127.0.0.1:${server.address().port}`
  table = routes(base)
  return { base, hits, stop: () => server.close() }
}

const html = (title, head = '') => ({ type: 'text/html; charset=utf-8', body: `<html><head><title>${title}</title>${head}</head><body><h1>${title}</h1><p>Home page</p></body></html>` })
const rss = (title, link, posts) => ({
  type: 'application/rss+xml; charset=utf-8',
  body: `<?xml version="1.0"?><rss version="2.0" xmlns:content="http://purl.org/rss/1.0/modules/content/"><channel><title>${title}</title><link>${link}</link><description>e2e</description>${posts.map((p) => `<item><title>${p.title}</title><link>${p.url}</link><guid>${p.url}</guid><pubDate>${new Date(p.at).toUTCString()}</pubDate><content:encoded><![CDATA[<p>${`${p.title}. A paragraph long enough to be the text of the post without opening its page. `.repeat(12)}</p>]]></content:encoded></item>`).join('')}</channel></rss>`,
})
const posts = (base, name, times) => times.map((at, i) => ({ title: `${name} ${i + 1}`, url: `${base}/posts/${name.toLowerCase().replaceAll(' ', '-')}-${i + 1}`, at }))

/** An address on this machine where nothing answers. */
async function closedPort() {
  const gone = await site(() => ({}))
  gone.stop()
  return gone.base
}

/** The blogs a person interested in AI agents might be pointed to, each a case the check has to tell apart. */
async function web() {
  const agents = await site((b) => ({ '/': html('Agent Loop Notes', '<link rel="alternate" type="application/rss+xml" href="/rss.xml">'), '/rss.xml': rss('Agent Loop Notes', `${b}/`, posts(b, 'Agent loop', [1, 3, 5, 7, 9, 11].map((d) => NOW - d * DAY))) }))
  const papers = await site((b) => ({ '/rss/cs.MA': rss('Paper Firehose', `${b}/`, posts(b, 'Paper', Array.from({ length: 30 }, (_, i) => NOW - (i + 1) * 15 * 60e3))) }))
  const quiet = await site((b) => ({ '/': html('Quiet Garden'), '/feed.xml': rss('Quiet Garden', `${b}/`, posts(b, 'Quiet', [400, 420, 440].map((d) => NOW - d * DAY))) }))
  const mirror = await site((b) => ({ '/mirror.xml': rss('Lab Notes (copy)', 'https://lab-notes.example/', posts(b, 'Lab note', [1, 2, 4].map((d) => NOW - d * DAY))) }))
  const nofeed = await site(() => ({ '/': html('No Feed Here') }))
  const sites = { agents, papers, quiet, mirror, nofeed }
  const suggestions = [
    { name: 'Agent Loop Notes', url: `${agents.base}/` },
    { name: 'Paper Firehose', url: `${papers.base}/rss/cs.MA` },
    { name: 'Quiet Garden', url: `${quiet.base}/` },
    { name: 'Lab Notes', url: `${mirror.base}/mirror.xml` },
    { name: 'No Feed Here', url: `${nofeed.base}/` },
    { name: 'Gone', url: `${await closedPort()}/` },
    { name: 'Agent Loop Notes feed', url: `${agents.base}/rss.xml` },
  ].map((s) => ({ ...s, about: 'AI agents', fits: INTEREST }))
  return { sites, suggestions, stop: () => Object.values(sites).forEach((s) => s.stop()) }
}

/**
 * host.model_json in place of the app: the search (`sources`), its ranking (`feeds`) and the short writer (`scenes`).
 * `suggest(n)` answers the n-th search with a list of sources, or an Error.
 */
function fakeModel({ suggest, write = 0 }) {
  const calls = { suggest: [], rank: [], write: 0 }
  const answer = async (params) => {
    const input = typeof params.input === 'string' ? JSON.parse(params.input) : params.input
    const props = params.schema?.properties ?? {}
    if (props.sources) {
      const got = suggest(calls.suggest.length)
      calls.suggest.push(input)
      await new Promise((r) => setTimeout(r, 2000))
      return got instanceof Error ? { error: { code: -32000, message: got.message } } : { result: { value: { sources: got } } }
    }
    if (props.feeds) {
      calls.rank.push(input)
      return { result: { value: { feeds: [...input.feeds].reverse().map((f) => ({ id: f.id, reason: `${f.title}: ${f.latest_posts[0]}` })) } } }
    }
    if (props.scenes) {
      calls.write++
      await new Promise((r) => setTimeout(r, write))
      const scene = (n) => ({ narration: `Scene ${n}`, diagram: { kind: n ? 'list' : 'title', heading: `H${n}`, left: '', right: '', items: [{ label: 'a', detail: 'b', value: '', side: '' }] } })
      return { result: { value: { title: `Short: ${input.title}`, summary: ['one', 'two', 'three'], article: 'Body', scenes: [0, 1, 2].map(scene) } } }
    }
    return { error: { code: -32601, message: 'unexpected model call' } }
  }
  return { calls, answer }
}

async function open(model) {
  const data = mkdtempSync(join(tmpdir(), 'daily-article-e2e-data-'))
  temps.push(data)
  const p = await start('daily_article', 'ko', {
    dir: bundle(),
    data,
    config: { max_shorts: MAX_SHORTS, voice: false },
    host: { 'host.model_json': model.answer, 'host.run': async () => ({ result: { code: 1, stdout: '', stderr: 'not installed' } }) },
  })
  const page = await browser.newPage({ viewport: { width: 1100, height: 1000 }, locale: 'ko-KR' })
  await page.goto(`${p.base}/?theme=light`)
  const f = page.frameLocator('#f')
  await f.locator('#find').waitFor()
  return { p, f, close: async () => { await page.close(); p.stop() } }
}

const idle = (p) => until(async () => { const o = await p.call('overview'); return !o.job && o.items.every((i) => !['queued', 'working'].includes(i.status)) && o }, 'idle', 90_000)
const row = (f, name) => f.locator('#candidates > li').filter({ hasText: name })
const box = (f, name) => row(f, name).locator('input[type=checkbox]')
const hit = (s, path) => s.hits[path] ?? 0

before(async () => { browser = await launch() })
after(async () => {
  await browser?.close()
  for (const d of temps) rmSync(d, { recursive: true, force: true })
})

test('first use: interests come first, found feeds are checked, only the picked ones go in, one fetch', LIMIT, async () => {
  const w = await web()
  const model = fakeModel({ suggest: () => w.suggestions })
  const { p, f, close } = await open(model)
  try {
    // No blog yet: the interest box is the first thing, the address box is still there below it.
    assert.ok((await f.locator('#interests').boundingBox()).y < (await f.locator('#url').boundingBox()).y)
    assert.equal(await f.locator('#find-open').isVisible(), false)
    assert.equal(await f.locator('#find-close').isVisible(), false)

    // Interests in, find: the step shows while it works.
    await f.locator('#interests').fill(INTEREST)
    await f.locator('#find-btn').click()
    await f.locator('#find-status').filter({ hasText: ko('ui.find_asking') }).waitFor()
    await until(async () => (await f.locator('#candidates > li').count()) === 4, 'four checked feeds', 60_000)
    assert.equal(model.calls.suggest[0].interests, INTEREST)
    assert.deepEqual(model.calls.suggest[0].already, [])

    // Only the feeds that opened are candidates, each with its latest post, its rate and a reason.
    for (const name of ['Agent Loop Notes', 'Paper Firehose', 'Quiet Garden', 'Lab Notes (copy)']) {
      assert.ok((await row(f, name).innerText()).includes(ko('ui.find_latest').split('{date}')[0]), `${name}: latest post`)
    }
    for (const gone of ['No Feed Here', 'Gone']) assert.equal(await row(f, gone).count(), 0, `${gone} is not a candidate`)
    assert.ok((await row(f, 'Paper Firehose').innerText()).includes(plural('ui.find_per_day', 30)))
    assert.ok((await row(f, 'Agent Loop Notes').innerText()).includes('Agent Loop Notes: Agent loop 1'))
    assert.equal(await f.locator('#find-dropped').innerText(), plural('ui.find_dropped', 3), 'no feed, unreachable and the same feed twice')
    // The ranking saw only the feeds that answered, each with its own latest titles.
    const ranked = model.calls.rank[0].feeds
    assert.deepEqual(ranked.map((x) => x.title).sort(), ['Agent Loop Notes', 'Lab Notes (copy)', 'Paper Firehose', 'Quiet Garden'])
    assert.deepEqual(ranked.find((x) => x.title === 'Quiet Garden').latest_posts, ['Quiet 1', 'Quiet 2', 'Quiet 3'])

    // Ticked by default only when recent and not more posts a day than shorts per fetch. A copy on another host is
    // marked but stays ticked.
    assert.equal(await box(f, 'Agent Loop Notes').isChecked(), true)
    assert.equal(await box(f, 'Lab Notes (copy)').isChecked(), true)
    assert.ok((await row(f, 'Lab Notes (copy)').innerText()).includes(ko('ui.flag_mirror')))
    assert.equal(await box(f, 'Paper Firehose').isChecked(), false)
    assert.ok((await row(f, 'Paper Firehose').innerText()).includes(ko('ui.flag_busy')))
    assert.ok((await row(f, 'Paper Firehose').innerText()).includes(ko('ui.off_busy', { max: MAX_SHORTS })))
    assert.equal(await box(f, 'Quiet Garden').isChecked(), false)
    assert.ok((await row(f, 'Quiet Garden').innerText()).includes(ko('ui.flag_stale')))
    assert.ok((await row(f, 'Quiet Garden').innerText()).includes(ko('ui.off_stale', { days: 180 })))

    // Change the picks and add them in one go: only those become blogs, and each feed is fetched once.
    await box(f, 'Lab Notes (copy)').uncheck()
    await box(f, 'Quiet Garden').check()
    assert.equal(await f.locator('#find-add').innerText(), plural('ui.find_add', 2))
    const { agents, quiet, papers, mirror } = w.sites
    const was = { agents: hit(agents, '/rss.xml'), quiet: hit(quiet, '/feed.xml'), papers: hit(papers, '/rss/cs.MA'), mirror: hit(mirror, '/mirror.xml') }
    await f.locator('#find-add').click()
    await until(async () => (await f.locator('#sources > li').count()) === 2, 'two blogs')
    const o = await idle(p)
    assert.deepEqual(o.sources.map((s) => s.title).sort(), ['Agent Loop Notes', 'Quiet Garden'])
    assert.equal(hit(agents, '/rss.xml') - was.agents, 1, 'one fetch of the first blog')
    assert.equal(hit(quiet, '/feed.xml') - was.quiet, 1, 'one fetch of the second blog')
    assert.equal(hit(papers, '/rss/cs.MA') - was.papers, 0, 'unpicked feeds are not fetched')
    assert.equal(hit(mirror, '/mirror.xml') - was.mirror, 0, 'unpicked feeds are not fetched')
    assert.equal(model.calls.write, 9, 'every new post of the two blogs became a short')

    // A blog without a new post for over 180 days is marked, nothing more.
    assert.ok((await f.locator('#sources > li').filter({ hasText: 'Quiet Garden' }).innerText()).includes(ko('ui.flag_stale')))
    assert.equal(await f.locator('#sources > li').filter({ hasText: 'Agent Loop Notes' }).filter({ hasText: ko('ui.flag_stale') }).count(), 0)

    // With blogs, the box is behind "find more": it opens with the saved interests, and followed blogs are never
    // candidates.
    assert.equal(await f.locator('#find').isVisible(), false)
    await f.locator('#find-open').click()
    assert.equal(await f.locator('#interests').inputValue(), INTEREST)
    await f.locator('#find-btn').click()
    // One job at a time: no fetch while the search runs.
    await f.locator('#find-status').filter({ hasText: ko('ui.find_asking') }).waitFor()
    assert.equal(await f.locator('#fetch').isDisabled(), true)
    assert.deepEqual(await p.call('fetch_now'), { started: false })
    await until(async () => model.calls.rank.length === 2 && !(await p.call('overview')).job, 'second search', 60_000)
    await until(async () => (await f.locator('#candidates > li').count()) === 2, 'two candidates left')
    for (const name of ['Agent Loop Notes', 'Quiet Garden']) assert.equal(await row(f, name).count(), 0, `${name} is already followed`)
    assert.deepEqual(model.calls.suggest[1].already.map((s) => s.name).sort(), ['Agent Loop Notes', 'Quiet Garden'], 'the model is told what is followed')
  } finally {
    await close()
    w.stop()
  }
})

test('a failed search says why in the language of the screen', LIMIT, async () => {
  const gone = await closedPort()
  const model = fakeModel({ suggest: (n) => (n === 0 ? new Error('model unavailable') : [{ name: 'Gone', url: `${gone}/` }]) })
  const { f, close } = await open(model)
  try {
    await f.locator('#interests').fill(INTEREST)
    await f.locator('#find-btn').click()
    await f.locator('#find-error').filter({ hasText: ko('error.research_model') }).waitFor({ timeout: 30_000 })
    assert.equal(await f.locator('#candidates > li').count(), 0)
    // Every suggested address unreachable: a network problem, not a model one.
    await f.locator('#find-btn').click()
    await f.locator('#find-error').filter({ hasText: ko('error.research_network') }).waitFor({ timeout: 30_000 })
    assert.equal(await f.locator('#candidates > li').count(), 0)
  } finally {
    await close()
  }
})

test('one job at a time: while a fetch runs the search waits, then runs and adds', LIMIT, async () => {
  const w = await web()
  const model = fakeModel({ suggest: () => w.suggestions, write: 1500 })
  const { p, f, close } = await open(model)
  try {
    // One blog added by its address, in the box below the search: its fetch starts at once.
    await f.locator('#url').fill(`${w.sites.agents.base}/`)
    await f.locator('#add-btn').click()
    await until(async () => (await p.call('overview')).job?.kind === 'fetch', 'fetch running')
    await f.locator('#find-open').click()
    await f.locator('#interests').fill(INTEREST)
    await until(() => f.locator('#find-btn').isDisabled(), 'the search waits for the fetch', 10_000)
    await assert.rejects(p.call('find_sources', { interests: INTEREST }), /error\.busy/)
    assert.equal(model.calls.suggest.length, 0)

    // Once the fetch is over the search runs; the followed blog is not a candidate.
    await idle(p)
    await until(async () => !(await f.locator('#find-btn').isDisabled()), 'search open again')
    await f.locator('#find-btn').click()
    await until(async () => (await f.locator('#candidates > li').count()) === 3, 'three candidates', 60_000)
    assert.equal(await row(f, 'Agent Loop Notes').count(), 0)
    await box(f, 'Quiet Garden').check()
    await box(f, 'Lab Notes (copy)').uncheck()
    const was = hit(w.sites.quiet, '/feed.xml')
    await f.locator('#find-add').click()
    await until(async () => (await f.locator('#sources > li').count()) === 2, 'two blogs')
    const o = await idle(p)
    assert.deepEqual(o.sources.map((s) => s.title).sort(), ['Agent Loop Notes', 'Quiet Garden'])
    assert.equal(hit(w.sites.quiet, '/feed.xml') - was, 1, 'one fetch of the added blog')
    assert.equal(model.calls.write, 9, 'the first blog\'s posts once, then the second\'s')
  } finally {
    await close()
    w.stop()
  }
})
