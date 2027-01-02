import { test } from 'node:test'
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import vm from 'node:vm'
import { ROOT, languages, readJson } from '../lib.mjs'
import { findChrome, openChrome, serve } from '../harness/screen.mjs'

const PLUGIN = join(ROOT, 'plugins', 'daily_article')
const ui = (file) => readFileSync(join(PLUGIN, 'ui', file), 'utf8')
const texts = ui('core.js').split('// ---------- texts ----------')[1].split('// ---------- elements ----------')[0]
/** What the monitor says above the blogs when the server sends these numbers. */
const ruleText = (lang, rule) => {
  const h = (tag, props, ...kids) => kids.flat(Infinity).filter((k) => typeof k === 'string').join('')
  return vm.runInNewContext(`${texts}\n${ui('monitor.js')}\nsourcePanel({ sources: [], rule, opened_ever: rule.warm })`, { h, rule, lang, messages: readJson(join(PLUGIN, 'locales', `${lang}.json`)) })
}

test('daily_article: the monitor says over how many days it decides which blogs go, with the numbers of the server', () => {
  for (const lang of languages().required) {
    const said = ruleText(lang, { warm: 10, after_days: 21, within_days: 45, shown: 17, at_most: 6 })
    for (const n of [21, 45, 17, 6]) assert.match(said, new RegExp(`\\b${n}\\b`), lang)
  }
})

const NAME = 'A weekly letter about browsers, layout and everything that is drawn'
const counts = { shown: 1200, opened: 300, finished: 200, seconds: 45000, shorts: 20, saved: 3 }
const SOURCE = { id: 's', title: NAME, url: 'https://letter.example/', host: 'letter.example', found: true, keep: false, state: 'going', ...counts }
const ITEM = { id: 'i', source: 's', site: NAME, title: 'A post', summary: ['About it.'], topic: '', genres: [], tags: [], bucket: 'usual', status: 'ready', listed: true, listed_on: '2026-12-30', minutes: 3, score: 1, progress: 0, published_at: '2026-12-30T08:00:00Z', fetched_at: '2026-12-30T08:00:00Z' }
/** The answers of the server, without the server. */
const ANSWERS = {
  overview: { sources: [SOURCE], items: [ITEM], topics: [], goals: { fresh: 4, usual: 20, deep: 16 }, interests: 'browsers', earlier: 0, saved: 0, today: '2026-12-30', daily_time: '07:30', max_shorts: 10 },
  monitor: {
    days: 7, totals: counts, before: counts, listed: 40, topics: [], dropped: [], sources: [SOURCE], opened_ever: 300, rule: { warm: 10, after_days: 14, within_days: 30, shown: 15, at_most: 3 },
    mix: ['fresh', 'usual', 'deep'].map((bucket) => ({ bucket, goal: 20, now: 20, ...counts })), per_day: Array.from({ length: 7 }, (_, n) => ({ day: `2026-12-${24 + n}`, fresh: 1, usual: 2, deep: 3 })),
  },
}

test('daily_article: in a narrow window a long name of a blog is cut and the numbers of the monitor stay in their box', { skip: !findChrome() && 'no Chrome here' }, async (t) => {
  const chrome = await openChrome()
  t.after(() => chrome.stop())
  for (const lang of languages().required) {
    const opened = []
    const call = async (method, args) => { if (method === 'item') { opened.push(args.id); throw new Error('error.failed') } return ANSWERS[method] ?? null }
    const screen = await serve({ dir: PLUGIN, manifest: readJson(join(PLUGIN, 'plugin.json')), call }, lang)
    t.after(screen.stop)
    const page = await chrome.page(() => {})
    const wait = async (what, check) => { for (const end = Date.now() + 15_000; !(await check()); await new Promise((r) => setTimeout(r, 50))) assert.ok(Date.now() < end, `${lang}: ${what}`) }
    const until = (what, fn, ...args) => wait(what, () => page.run(fn, ...args).catch(() => false))
    const press = (id) => until(id, (id) => { const e = document.getElementById('f').contentDocument.getElementById(id); e?.click(); return !!e }, id)
    await page.size(480, 800)
    await page.go(screen.base)
    await press('as-list')
    await until('the list', () => !!document.getElementById('f').contentDocument.querySelector('.line .name'))
    for (const width of [480, 360]) {
      await page.size(width, 800)
      const [wide, cut, beside, title] = await page.run(() => { const d = document.getElementById('f').contentDocument, e = d.querySelector('.line .name'), b = e.getBoundingClientRect(); return [d.documentElement.scrollWidth - d.documentElement.clientWidth, e.scrollWidth > e.clientWidth, b.top < d.querySelector('.line .logo').getBoundingClientRect().bottom, d.elementFromPoint(b.left + 9, b.top + b.height / 2).title] })
      assert.deepEqual([wide, cut, beside, title], [0, true, true, NAME], `${lang}: the list at ${width}`)
    }
    await page.run(() => document.getElementById('f').contentDocument.querySelector('.line .name').click())
    await wait('the article is asked for', () => opened.length)
    assert.deepEqual(opened, ['i'], lang)
    await press('tab-monitor')
    await until('the monitor', () => !!document.getElementById('f').contentDocument.querySelector('#mix table'))
    for (const width of [1180, 900, 480, 360]) {
      await page.size(width, 800)
      const [wide, out] = await page.run(() => { const d = document.getElementById('f').contentDocument, box = d.getElementById('mix').getBoundingClientRect(); return [d.documentElement.scrollWidth - d.documentElement.clientWidth, [...d.querySelectorAll('#mix th, #mix td')].filter((e) => e.getBoundingClientRect().right > box.right - 16).map((e) => e.innerText)] })
      assert.deepEqual([wide, out], [0, []], `${lang}: the monitor at ${width}`)
    }
    await page.close()
  }
})
