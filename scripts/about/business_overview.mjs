import { readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { until } from './rig.mjs'
import { frameCover, take } from './shots.mjs'

const TODAY = { date: '2026-12-29' }
const MONTH = '2026-11'
/** The states before the draft is put in. A file, because `--keep` takes the pictures without seeding. */
const kept = (p) => join(p.data, 'about-states.json')

async function read(p, text) {
  await p.call('read', { text, csv: false })
  return until(async () => {
    const state = await p.call('state')
    return ['ready', 'failed'].includes(state.draft?.status) && state
  }, 'reading', 200_000)
}
async function look(p) {
  await p.call('look', { month: MONTH })
  return until(async () => {
    const state = await p.call('state', { month: MONTH })
    return !state.looking && state
  }, 'the look', 200_000)
}

export async function seed(p) {
  await p.call('clock.set', TODAY)
  await p.call('sample.load')
  const typed = await p.call('state')
  const { text } = typed.draft
  let ready = await read(p, text)
  if (ready.draft.status === 'failed') ready = await read(p, text)
  if (ready.draft.status === 'failed') throw new Error('the reports were not read')
  writeFileSync(kept(p), JSON.stringify({ typed, ready }))

  const put = await p.call('apply', { cards: ready.draft.cards })
  if (put.wrong) throw new Error(`the draft has to be corrected: ${JSON.stringify(put.draft.cards.map((c) => c.bad))}`)
  let now = await look(p)
  if (now.look_failed) now = await look(p)
  if (now.look_failed || !now.look) throw new Error('no look at the month')
  if (now.profit.value === null) throw new Error(`no profit, missing: ${now.profit.missing}`)
}

const toTop = (locator, off = 16) => locator.evaluate((e, o) => { e.style.scrollMarginTop = `${o}px`; e.scrollIntoView({ block: 'start' }) }, off)
const toEnd = (locator) => locator.evaluate((e) => { e.style.scrollMarginBottom = '24px'; e.scrollIntoView({ block: 'end' }) })

export async function shoot(b, p, s, lang, out) {
  await p.call('clock.set', TODAY)
  const { typed, ready } = JSON.parse(readFileSync(kept(p), 'utf8'))

  const home = (f) => f.locator('[data-card="sales"]').waitFor()
  // The pictures share one server, where the draft is already put in. `rev` stays the real one, or the page would ask again and again.
  const input = (state) => async (f, page) => {
    await page.route('**/rpc', async (route) => {
      if (route.request().postDataJSON().method !== 'state') return route.continue()
      const response = await route.fetch()
      const { value } = await response.json()
      return route.fulfill({ json: { ok: true, value: { ...state, rev: value.rev } } })
    })
    await page.reload()
    await home(f)
    if (!(await f.locator('#input-close').isVisible())) await f.locator('#open-input').click()
    await f.locator(state === ready ? '#apply' : '#paste').waitFor()
  }
  const draft = async (f, page) => {
    await input(ready)(f, page)
    if (!(await f.locator('[data-draft-open][aria-expanded="true"]').count())) await f.locator('[data-draft-open]').first().click()
  }
  const apply = async (f, page) => {
    await input(ready)(f, page)
    await toEnd(f.locator('#apply'))
  }
  const profit = async (f) => {
    await f.locator('#tab-profit').click()
    await f.locator('[data-group="sales"][aria-expanded="true"]').first().waitFor()
  }
  const act = async (f) => {
    await f.locator('[data-act="0"]').waitFor()
    await toTop(f.locator('[data-act="0"]'), 160)
  }
  await take(b, p.base, lang, out, [
    { name: 'home', w: 1000, h: 625, go: home },
    { name: 'draft', w: 1100, h: 688, go: draft },
    { name: 'profit', w: 1200, h: 750, go: profit },
    { name: 'step-paste', w: 1000, h: 625, go: input(typed) },
    { name: 'step-apply', w: 1000, h: 625, go: apply },
    { name: 'step-look', w: 1000, h: 625, go: act },
  ])
  await frameCover(b, out, 'home', 1000)
}
