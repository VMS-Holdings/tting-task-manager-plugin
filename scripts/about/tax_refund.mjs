import { readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { until } from './rig.mjs'
import { frameCover, take } from './shots.mjs'

/** What the screen showed before the sample text was saved. It is gone from the plugin by the time the pictures are taken. */
const early = (p) => join(p.data, 'about-early.json')

async function twice(what, lang, once) {
  let last
  for (let n = 0; n < 2; n++) {
    const { value, wrong } = await once()
    if (value) return value
    last = wrong
  }
  throw new Error(`${lang} ${what}: ${last}`)
}

export async function seed(p, s, lang) {
  const empty = await p.call('state')
  await p.call('sample.load')
  const text = p.m('sample.text')
  const preview = await twice('read', lang, async () => {
    const got = await p.call('read', { text })
    return got.by === 'model' && got.n === 7 && got.after.amount === 1_852_076 ? { value: got } : { wrong: `${got.by}, ${got.n} rows, ${JSON.stringify(got.after)}` }
  })
  await p.call('draft.save', { text, preview })
  writeFileSync(early(p), JSON.stringify({ empty, checking: await p.call('state') }))
  const saved = await p.call('preview.save', { items: preview.items, text })
  if (saved.wrong) throw new Error(`${lang} save: ${JSON.stringify(saved.wrong)}`)
  await twice('find', lang, async () => {
    await p.call('finds.run', { turn: 'about' })
    const finds = await until(async () => (await p.call('state')).finds, `${lang} finds`, 100_000)
    const right = finds.by === 'model' && ['marriage', 'parent'].every((k) => finds.cards.some((c) => c.claim === k))
    return right ? { value: finds } : { wrong: `${finds.by}, ${finds.cards.map((c) => c.claim)}` }
  })
}

const LISTS = ['jobs', 'sides', 'family', 'spends', 'todos']
/** Without the band of the sample, which would fill the top of every picture. */
const plain = (state) => ({
  ...state, sample: 0, sample_try: false, sample_offer: false,
  ...Object.fromEntries(LISTS.map((k) => [k, state[k].map((x) => ({ ...x, sample: false }))])),
})

/** Opens the page on `state`. The pictures share one server, so what a page writes stays on that page. */
const show = (state) => async (f, page) => {
  const { preview } = state.draft ?? {}
  const own = {
    state, rev: { rev: state.rev, today: state.today }, 'draft.save': null,
    ...(preview && { 'preview.look': { items: preview.items, before: preview.before, after: preview.after, n: preview.n, checks: preview.checks } }),
  }
  await page.route('**/rpc', (route) => {
    const { method } = route.request().postDataJSON()
    return method in own ? route.fulfill({ json: { ok: true, value: own[method] } }) : route.continue()
  })
  await page.reload()
  await f.locator(state.empty ? '#text' : '#tab-mine').waitFor()
}

/** Scrolls until the `block` edge of `locator` is 16 px from the edge of the screen. */
const bring = (locator, block = 'start') => locator.evaluate((e, to) => { e.style.scrollMarginBlock = '16px'; e.scrollIntoView({ block: to }) }, block)

export async function shoot(b, p, s, lang, out) {
  const { empty, checking } = JSON.parse(readFileSync(early(p), 'utf8'))
  const home = show(plain(await p.call('state')))
  const write = async (f, page) => {
    await show(empty)(f, page)
    await f.locator('#text').fill(p.m('sample.text'))
    await f.locator('#text').evaluate((e) => { e.scrollTop = 0 })
    await bring(f.locator('#read'), 'nearest')
  }
  const check = async (f, page) => { await show(plain(checking))(f, page); await f.locator('#save').waitFor() }
  const find = async (f, page) => { await home(f, page); await f.locator('#tab-check').click(); await f.locator('.find-card').first().waitFor() }
  await take(b, p.base, lang, out, [
    { name: 'home', w: 1280, h: 800, go: home },
    { name: 'check', w: 1100, h: 688, go: async (f, page) => { await check(f, page); await bring(f.locator('#preview')) } },
    { name: 'find', w: 1100, h: 688, go: async (f, page) => { await find(f, page); await bring(f.locator('#tab-check')) } },
    { name: 'step-write', w: 1000, h: 625, go: write },
    { name: 'step-save', w: 1000, h: 625, go: async (f, page) => { await check(f, page); await (b.record ? bring(f.locator('#preview')) : bring(f.locator('#save'), 'end')) } },
    { name: 'step-find', w: 1000, h: 625, go: async (f, page) => { await find(f, page); await bring(f.locator('.find-card[data-claim=marriage]')) } },
  ])
  await frameCover(b, out, 'home', 1000)
}
