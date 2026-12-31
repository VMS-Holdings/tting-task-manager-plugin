// The daily list on made-up blogs: the plugin sorts, chooses, translates and films their posts for real, and a month of reading is added after.
import { createHash } from 'node:crypto'
import { createServer } from 'node:http'
import { DatabaseSync } from 'node:sqlite'
import { join } from 'node:path'
import { ROOT, readJson } from '../lib.mjs'
import { until } from './rig.mjs'
import { frameCover, frameRow, scrollTo, take } from './shots.mjs'

/** [{ host, title, beside, gone, posts: [{ slug, title, markdown }] }]. `gone`: only on the list of blogs taken off. */
const BLOGS = readJson(join(ROOT, 'scripts/about/samples/posts.json'))
const LIVE = BLOGS.filter((b) => !b.gone)
/** The person added this one by its address; the others were found. */
const OWN = 'paper-tuesday.example'
const LIST = 40
const DAY = 864e5
const ago = (days) => new Date(Date.now() - days * DAY)
const dayOf = (d) => [d.getFullYear(), d.getMonth() + 1, d.getDate()].map((n) => String(n).padStart(2, '0')).join('-')
const hash = (s) => [...s].reduce((a, c) => (a * 31 + c.codePointAt(0)) >>> 0, 7)
/** The same numbers every time. */
const dice = (seed) => { let x = seed || 1; return () => { x = (x * 48271) % 2147483647; return x / 2147483647 } }

// ---------- the made-up blogs ----------
function html(markdown) {
  const line = (s) => s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/`([^`]+)`/g, '<code>$1</code>').replace(/\*\*([^*]+)\*\*/g, '<b>$1</b>')
  return markdown.split(/(```[\s\S]*?```)/).map((part) => part.startsWith('```')
    ? `<pre><code>${part.replace(/^```.*\n|```$/g, '').replace(/&/g, '&amp;').replace(/</g, '&lt;')}</code></pre>`
    : part.split(/\n{2,}/).map((b) => b.trim()).filter(Boolean).map((b) => {
      if (/^#+ /.test(b)) { const [head, ...rest] = b.split('\n'); return `<h2>${line(head.replace(/^#+ /, ''))}</h2>${rest.length ? `<p>${line(rest.join(' '))}</p>` : ''}` }
      if (/^[-*] /.test(b)) return `<ul>${b.split(/\n(?=[-*] )/).map((x) => `<li>${line(x.slice(2))}</li>`).join('')}</ul>`
      if (/^\d+\. /.test(b)) return `<ol>${b.split(/\n(?=\d+\. )/).map((x) => `<li>${line(x.replace(/^\d+\. /, ''))}</li>`).join('')}</ol>`
      return `<p>${line(b)}</p>`
    }).join('')).join('')
}
const postedAt = (n, i) => new Date(Date.now() - (i * 5.2 + n * 0.6) * DAY - 2 * 36e5)
/** The one blog the person gave the address of is read for real, from this machine. */
async function serve(blog, n) {
  const server = createServer((req, res) => {
    const base = `http://${req.headers.host}`
    if (req.url === '/feed') {
      res.setHeader('content-type', 'application/rss+xml; charset=utf-8')
      res.end(`<?xml version="1.0"?><rss version="2.0" xmlns:content="http://purl.org/rss/1.0/modules/content/"><channel><title>${blog.title}</title><link>${base}/</link><description>sample</description>${blog.posts.map((p, i) => `<item><title>${p.title}</title><link>${base}/${p.slug}</link><guid>${base}/${p.slug}</guid><pubDate>${postedAt(n, i).toUTCString()}</pubDate><content:encoded><![CDATA[${html(p.markdown)}]]></content:encoded></item>`).join('')}</channel></rss>`)
      return
    }
    const p = blog.posts.find((x) => req.url === `/${x.slug}`)
    res.setHeader('content-type', 'text/html; charset=utf-8')
    res.end(p ? `<title>${p.title}</title><article><h1>${p.title}</h1>${html(p.markdown)}</article>` : `<title>${blog.title}</title><link rel="alternate" type="application/rss+xml" href="/feed">`)
  })
  await new Promise((r) => server.listen(0, '127.0.0.1', r))
  return { base: `http://127.0.0.1:${server.address().port}`, stop: () => server.close() }
}
const idOf = (url) => createHash('sha256').update(url.replace(/\/$/, '')).digest('hex').slice(0, 16)
const sourceOf = (b, about, added) => ({ id: idOf(`https://${b.host}/`), url: `https://${b.host}/`, kind: 'blog', feed_url: `https://${b.host}/feed`, title: b.title, added_at: added.toISOString(), checked_at: new Date().toISOString(), error: null, latest_at: null, origin: 'found', beside: !!b.beside, keep: false, about: about ?? '' })
/** The other blogs as a search would have left them: followed, with their posts read and not judged yet. The plugin
 * reads found blogs on the open internet only, so they cannot come from this machine. Until the list is made, their
 * feeds are at `base`, which is refused: a name nobody answers for would say that the network is down. */
function found(data, s, base) {
  const db = new DatabaseSync(join(data, 'daily_article.sqlite'))
  db.prepare('INSERT OR REPLACE INTO kv (key, value) VALUES (?, ?)').run('interests', JSON.stringify(s.interests))
  LIVE.forEach((b, n) => {
    if (b.host === OWN) return
    const source = { ...sourceOf(b, s.about[b.host], ago(46)), feed_url: `${base}/${b.host}` }
    db.prepare('INSERT INTO sources (id, pos, data) VALUES (?, ?, ?)').run(source.id, n, JSON.stringify(source))
    b.posts.forEach((p, i) => {
      const post = { id: idOf(`https://${b.host}/${p.slug}`), source_id: source.id, url: `https://${b.host}/${p.slug}`, title: p.title, published_at: postedAt(n, i).toISOString(), added_at: new Date().toISOString(), excerpt: p.markdown.slice(0, 600), judge: null }
      db.prepare('INSERT INTO posts (id, source, added_at, published_at, judged, data, text) VALUES (?, ?, ?, ?, 0, ?, ?)').run(post.id, post.source_id, post.added_at, post.published_at, JSON.stringify(post), p.markdown)
    })
  })
  db.close()
}

// ---------- pictures ----------
const INKS = [['#0f3d3e', '#e2dcc8', '#f1a661'], ['#1b2a49', '#c9d6df', '#f08a5d'], ['#f4e8d1', '#2d4059', '#ea5455'], ['#e8f1f2', '#13293d', '#1b98e0'], ['#2b2024', '#f2d7d9', '#8ac6d1'], ['#eef0e5', '#304d30', '#b6c4b6'], ['#ffd8a9', '#3c2a21', '#e64848'], ['#22223b', '#f2e9e4', '#c9ada7']]
const svg = (w, h, body) => `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${w} ${h}" width="${w}" height="${h}">${body}</svg>`
const SHAPES = [
  (r, a, b) => Array.from({ length: 9 }, (_, i) => `<rect x="${90 + i * 116}" y="${500 - r() * 330}" width="64" height="600" fill="${i % 3 === 1 ? b : a}"/>`).join(''),
  (r, a, b) => Array.from({ length: 5 }, (_, i) => `<circle cx="${600}" cy="${315}" r="${270 - i * 52}" fill="none" stroke="${i === 2 ? b : a}" stroke-width="16"/>`).join(''),
  (r, a, b) => { const p = Array.from({ length: 8 }, (_, i) => [120 + i * 138, 480 - i * 34 - r() * 130]); return `<polyline points="${p.map((x) => x.join()).join(' ')}" fill="none" stroke="${a}" stroke-width="14"/>${p.map(([x, y], i) => `<circle cx="${x}" cy="${y}" r="${i === 5 ? 30 : 17}" fill="${i === 5 ? b : a}"/>`).join('')}` },
  (r, a, b) => Array.from({ length: 24 }, (_, i) => `<rect x="${180 + (i % 8) * 108}" y="${165 + Math.floor(i / 8) * 108}" width="84" height="84" rx="10" fill="${r() > 0.76 ? b : a}" opacity="${0.45 + r() * 0.55}"/>`).join(''),
  (r, a, b) => { const n = [[230, 180], [230, 450], [600, 315], [960, 160], [960, 315], [960, 470]]; return `<g stroke="${a}" stroke-width="9">${[[0, 2], [1, 2], [2, 3], [2, 4], [2, 5]].map(([x, y]) => `<line x1="${n[x][0]}" y1="${n[x][1]}" x2="${n[y][0]}" y2="${n[y][1]}"/>`).join('')}</g>${n.map(([x, y], i) => `<circle cx="${x}" cy="${y}" r="${i === 2 ? 76 : 46}" fill="${i === 2 ? b : a}"/>`).join('')}` },
  (r, a, b) => Array.from({ length: 6 }, (_, i) => `<rect x="${170 + i * 46}" y="${120 + i * 68}" width="${620 - r() * 260}" height="38" rx="8" fill="${i === 3 ? b : a}"/>`).join(''),
]
export function picture(slug) {
  const r = dice(hash(slug))
  const [ground, a, b] = INKS[hash(slug) % INKS.length]
  return svg(1200, 630, `<rect width="1200" height="630" fill="${ground}"/>${SHAPES[Math.floor(hash(slug) / 7) % SHAPES.length](r, a, b)}`)
}
export function icon(host) {
  const at = BLOGS.findIndex((b) => b.host === host)
  const [ground, a] = INKS[at % INKS.length]
  const n = at % 3
  return svg(64, 64, `<rect width="64" height="64" fill="${ground}"/>${n === 0 ? `<circle cx="32" cy="32" r="16" fill="${a}"/>` : n === 1 ? `<path d="M14 46 32 16l18 30z" fill="${a}"/>` : `<path d="M16 18h32v9H16zM16 37h22v9H16z" fill="${a}"/>`}`)
}
/** The browser of the pictures never asks for a favicon.ico, so the screen asks for the same icon by another name. */
const ICON = 'icon.svg'
async function pictures(context) {
  await context.route('**/articles.js', async (route) => {
    const answer = await route.fetch()
    await route.fulfill({ response: answer, body: (await answer.text()).replace('favicon.ico', ICON) })
  })
  await context.route(/^https:\/\/[a-z-]+\.example\//, (route) => {
    const url = new URL(route.request().url())
    return route.fulfill({ contentType: 'image/svg+xml', body: url.pathname === `/${ICON}` ? icon(url.host) : picture(url.pathname.slice(1, -4)) })
  })
}

// ---------- the data ----------
const state = (p) => p.call('overview')
const settled = (p, what, ms = 1_800_000) => until(async () => { const v = await state(p); return !v.job && !v.side && v.items.length && v.items.every((i) => !['queued', 'working'].includes(i.status)) && v }, what, ms)

/** Two lists were made on one day, so some of the day's shorts went to the earlier ones. The list gets as many as on any day. */
export async function fillShorts(p) {
  const o = await state(p)
  const best = o.items.filter((i) => !i.short_ms).sort((a, b) => b.score - a.score)
  for (const { id } of best.slice(0, Math.max(0, o.max_shorts - o.items.filter((i) => i.short_ms).length))) {
    await p.call('make_short', { id })
    await settled(p, 'one more short')
  }
}

/** How much each blog is read, 0 to 1. The one at 0 is about to be taken off. */
const LIKED = { 'agent-notes.example': 0.62, 'eval-room.example': 0.5, 'paint-layout.example': 0.55, 'paper-tuesday.example': 0.4, 'millisecond.example': 0.36, 'small-models.example': 0.3, 'query-plan.example': 0.22, 'team-of-six.example': 0.26, 'edge-of-cloud.example': 0, 'design-margin.example': 0.24 }

/** A month of reading before today, as the plugin would have counted it. */
function month(db, hostOf) {
  const roll = dice(20)
  const items = db.prepare('SELECT data FROM items WHERE listed = 1').all().map((r) => JSON.parse(r.data))
  const add = db.prepare('INSERT INTO views (item, day, source, topic, bucket, shown, opens, seconds, progress, short, saved, origin) VALUES (?, ?, ?, ?, ?, 1, ?, ?, ?, ?, ?, ?)')
  for (let back = 45; back > 0; back--) {
    const day = ago(back)
    const busy = [0, 6].includes(day.getDay()) ? 0.45 : 1
    items.forEach((i, n) => {
      if (roll() > 0.34) return
      const open = roll() < LIKED[hostOf(i.source_id)] * busy * 1.25
      const progress = open ? Math.min(100, Math.round(25 + roll() * 110)) : 0
      add.run(`past-${back}-${n}`, dayOf(day), i.source_id, i.topic, i.bucket, Number(open), open ? Math.round(40 + roll() * 260) : 0, progress, open && i.short && roll() > 0.5 ? 100 : 0, Number(open && roll() > 0.85), Number(open && roll() > 0.8))
    })
  }
}

export async function seed(p, s, lang) {
  await state(p)
  const own = LIVE.findIndex((b) => b.host === OWN)
  const { base, stop } = await serve(LIVE[own], own)
  try {
    found(p.data, s, base)
    await p.call('add_source', { url: `${base}/` })
    let o = await settled(p, 'the first list')
    if (o.items.length !== LIST) throw new Error(`the list has ${o.items.length} articles`)
    // The new ones were read, and the list was filled again: they are the earlier ones.
    await p.call('track', { events: o.items.filter((i) => i.bucket === 'fresh').map((i, n) => ({ id: i.id, shown: true, open: true, seconds: 90 + n * 20, progress: n % 3 ? 100 : 60 })) })
    await p.call('fetch_now')
    o = await settled(p, 'the second list')
    for (const i of o.items.filter((x) => x.status === 'failed')) {
      await p.call('regenerate', { id: i.id })
      o = await settled(p, 'an article again')
    }
    await fillShorts(p)
    o = await state(p)
    const wrong = o.items.filter((i) => i.status !== 'ready')
    if (wrong.length || o.earlier < 4) throw new Error(`${wrong.length} articles are not ready, ${o.earlier} are earlier ones`)
    const off = Object.entries(o.goals).filter(([b, n]) => o.items.filter((i) => i.bucket === b).length !== n)
    if (off.length) console.error(`[about] ${lang}: not the shape it should have: ${off.map(([b]) => `${b} ${o.items.filter((i) => i.bucket === b).length}`).join(', ')}`)
  } finally { stop() }
  return () => {
    const db = new DatabaseSync(join(p.data, 'daily_article.sqlite'))
    const change = (table, to) => { for (const { id, data } of db.prepare(`SELECT id, data FROM ${table}`).all()) db.prepare(`UPDATE ${table} SET data = ? WHERE id = ?`).run(JSON.stringify(to(JSON.parse(data.replaceAll(base, `https://${OWN}`).replaceAll('127.0.0.1', OWN)))), id) }
    const hosts = new Map()
    change('sources', (x) => { hosts.set(x.id, new URL(x.url).host); return { ...x, feed_url: new URL('/feed', x.url).href, added_at: ago(46).toISOString(), checked_at: new Date().toISOString(), error: null } })
    change('items', (x) => ({ ...x, image: `${x.url}.svg` }))
    month(db, (id) => hosts.get(id))
    BLOGS.filter((b) => b.gone).forEach((b, n) => {
      const at = ago(3 + n * 6).toISOString()
      const source = sourceOf(b, '', ago(40))
      db.prepare('INSERT INTO dropped (id, at, data) VALUES (?, ?, ?)').run(source.id, at, JSON.stringify({ at, by: 'usage', shown: 21 + n * 5, opened: 1 - n, source }))
    })
    db.close()
  }
}

// ---------- the photographs ----------
/** What the plugin tells while the first list is made. The list itself was made before, so nothing is searched for here. */
const WORKING = [{ step: 'check', done: 7, total: 12, stopped: false }, { step: 'judge', done: 60, total: 96 }, { step: 'make', done: 18, total: LIST }]
/** The screen of someone who has not written anything yet, until they ask for blogs. */
const untouched = async (context) => {
  await pictures(context)
  let read = -1
  await context.route('**/rpc', async (route) => {
    const { method } = route.request().postDataJSON()
    if (method === 'find_sources') { read = 0; return route.fulfill({ json: { ok: true, value: { started: true } } }) }
    // The film may be over before the plugin has answered.
    const answer = await route.fetch().catch(() => null)
    if (!answer) return
    const body = await answer.json()
    if (method === 'overview' && read < WORKING.length) {
      Object.assign(body.value, { items: [], sources: [], topics: [], earlier: 0, saved: 0, job: null, side: null, research: null, trouble: null }, read < 0 ? { interests: '' } : { job: { kind: 'feed', item: null, ...WORKING[read++] } })
    }
    await route.fulfill({ response: answer, json: body })
  })
}

export async function shoot(b, p, s, lang, out) {
  // Today so far: some are read, one to the end, one short was watched.
  const { items, sources } = await state(p)
  const hardlyRead = sources.filter((x) => !LIKED[x.host]).map((x) => x.id)
  const read = items.filter((i) => !hardlyRead.includes(i.source))
  const today = [[0, 100, 0], [1, 45, 0], [4, 100, 100], [11, 30, 0], [17, 100, 0], [25, 60, 0]]
  await p.call('track', { events: [...items.map((i) => ({ id: i.id, shown: true })), ...today.map(([n, progress, short]) => ({ id: read[n].id, open: true, seconds: 70 + progress * 2, progress, short }))] })
  const shorts = items.filter((i) => i.short_ms)
  const reading = shorts.find((i) => i.bucket === 'deep' && !i.opened && read.includes(i)) ?? shorts[2]
  const open = async (f, page, item) => { await f.locator(`#open-${item.id}`).click(); await page.waitForTimeout(700); await f.locator('body').evaluate((e) => e.ownerDocument.defaultView.scrollTo(0, 0)) }
  const tab = (name) => async (f, page) => { await f.locator(`#tab-${name}`).click(); await page.waitForTimeout(900); await f.locator('body').evaluate((e) => e.ownerDocument.defaultView.scrollTo(0, 0)) }
  const scene = async (f, page, n) => { await f.locator('.part').nth(n).click(); await page.waitForTimeout(2600); await f.locator('#play').click() }
  /** The video shows the short running, on a screen that is lower than the short. */
  const film = async (f, page, n) => { await f.locator('.part').nth(n).click(); await scrollTo(f.locator('.stage'), 12); await page.waitForTimeout(2200) }
  /** On a narrow screen the filters lie over the list, so they are opened and put away again. */
  const deep = async (f, page) => {
    const hidden = !await f.locator('#bucket-deep').isVisible()
    if (hidden) await f.locator('#side-toggle').click()
    await f.locator('#bucket-deep').click()
    await page.waitForTimeout(400)
    if (hidden) await f.locator('#side-toggle').click()
  }
  const ask = async (f) => {
    await f.locator('#wish').fill(s.interests)
    if (!b.record) return
    await f.locator('#find-first').click()
    await f.locator('.cards .card').first().waitFor({ timeout: 20_000 })
  }
  /** The title and the summary, and in the video the text after them. */
  const text = async (f, page) => {
    await open(f, page, reading)
    await scrollTo(f.locator('.paper .text > h1'), 24)
    if (!b.record) return
    await page.waitForTimeout(500)
    await scrollTo(f.locator('#body'), 24)
  }
  const panel = (id) => (f) => f.locator(id).boundingBox()
  const frames = [[shorts[0], 0], [shorts[1], 2], [shorts[3], 1]]
  const shots = [
    { name: 'list', w: 1280, h: 800 },
    { name: 'read', w: 1280, h: 800, go: (f, page) => open(f, page, reading) },
    { name: 'shorts', w: 1280, h: 800, go: tab('shorts') },
    { name: 'monitor', w: 1280, h: 800, go: tab('monitor') },
    { name: 'good-mix', w: 1280, h: 1000, go: tab('monitor'), clip: panel('#mix') },
    // The last 30 days are what a blog is judged by.
    { name: 'good-use', w: 1000, h: 1100, go: async (f, page) => { await tab('monitor')(f, page); await f.locator('#range-30').click(); await page.waitForTimeout(700); await scrollTo(f.locator('#usage'), 16) }, clip: async (f) => { const r = await f.locator('#usage').boundingBox(); return { ...r, height: r.width / 1.6 } } },
    { name: 'step-ask', w: 1000, h: 625, before: untouched, go: ask, opens: 'result' },
    { name: 'step-filter', w: 1000, h: 625, go: deep },
    { name: 'step-read', w: 1000, h: 625, go: text },
    { name: 'step-watch', w: 1000, h: 625, go: async (f, page) => { await open(f, page, reading); await (b.record ? film : scene)(f, page, 1) } },
    ...frames.map(([item, n], i) => ({ name: `scene-${i}`, w: 1280, h: 1000, go: async (f, page) => { await open(f, page, item); await scene(f, page, n) }, clip: panel('.stage') })),
  ]
  await take(b, p.base, lang, out, shots.map((x) => ({ before: pictures, ...x })))
  await frameCover(b, out, 'list', 1100)
  await frameRow(b, out, 'good-short', ['scene-0', 'scene-1', 'scene-2'], { width: 700, height: 438, tall: 196, top: 28 })
}
