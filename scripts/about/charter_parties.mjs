import { frameCover, take } from './shots.mjs'

const rows = async (p) => (await p.call('list', {})).rows
const pick = (all, kind, side) => all.filter((x) => x.kind === kind && x.side === side)

export async function seed(p) {
  await p.call('sample.load')
  // One option would leave the screen of options almost empty.
  const day = (n) => new Date(Date.now() + n * 86400000).toISOString().slice(0, 10)
  for (const [side, list, value] of [
    ['out', 'extensions', { n: '3', unit: 'month', rate: '14500', rate_unit: 'day', deadline: day(18), remind: 14, note: '' }],
    ['in', 'purchases', { what: 'right', price: '18500000', currency: 'USD', price_date: day(120), deadline: day(75), remind: 30, note: '' }],
  ]) {
    const { id, v } = await p.call('open', { id: pick(await rows(p), 'tc', side)[0].id })
    const saved = await p.call('save', { id, v, set: [{ at: `${list}/+`, old: null, value }] })
    if (saved.bad || saved.conflict) throw new Error(`the option was not saved: ${JSON.stringify(saved.bad ?? saved.conflict)}`)
  }
  // The sample contract has all its liftings, so planning is shown on a copy that has none.
  const [coa] = pick(await rows(p), 'coa', 'out')
  const draft = await p.call('copy', { id: coa.id, side: 'same' })
  await p.call('save', { id: null, v: draft.v, kind: 'coa', side: 'out', set: [{ at: '*', value: { ...draft.doc, start: '2027-07-01', end: '2028-02-28' } }] })
}

async function read(p) {
  const { text } = await p.call('read.sample')
  for (let left = 2; left; left--) {
    const found = await p.call('read', { text, what: 'terms' })
    if (found.by === 'model' && found.items.length >= 6) return found
  }
  throw new Error('the AI did not read the recap')
}

export async function shoot(b, p, s, lang, out) {
  const all = await rows(p)
  const [tc] = pick(all, 'tc', 'in')
  const coa = pick(all, 'coa', 'out').sort((x, y) => y.id - x.id)[0]
  const hire = (await p.call('due', { kind: 'hire' })).rows.find((x) => x.contract === tc.id)
  // The pictures share this one answer of the AI.
  const found = await read(p)

  const open = async (f, id, tab) => {
    await f.locator('#tab-contracts').click()
    await f.locator(`#screen [data-id="${id}"]`).first().click()
    await f.locator(`#sub-${tab}`).click()
    await f.locator(`#sub-${tab}[aria-selected="true"]`).waitFor()
  }
  const due = (f) => f.locator('#screen .line[data-id]').first().waitFor()
  const paste = async (f, page) => {
    await page.route('**/rpc', (route) => (route.request().postDataJSON().method === 'read' ? route.fulfill({ json: { ok: true, value: found } }) : route.fallback()))
    await f.locator('#read-open').click()
    await f.locator('#read-sample').click()
    await f.locator('#read-go:not(:disabled)').waitFor()
  }
  const check = async (f, page) => {
    await paste(f, page)
    await f.locator('#read-go').click()
    await f.locator('#read-make').waitFor()
  }
  const turn = async (f) => {
    await open(f, tc.id, 'turns')
    const row = f.locator(`#ct-turn-rows tr[data-id="${hire.row}"]`)
    if (!(await row.locator('[aria-expanded="true"]').count())) await row.locator('.flip').click()
    await row.evaluate((e) => e.scrollIntoView({ block: 'start' }))
  }
  await take(b, p.base, lang, out, [
    { name: 'due', w: 1100, h: 688, go: due },
    { name: 'hire', w: 1100, h: 688, go: turn },
    { name: 'read', w: 1100, h: 688, go: check },
    { name: 'good-option', w: 1000, h: 625, go: async (f) => { await f.locator('#tab-options').click(); await f.locator('#screen [data-id]').first().waitFor() } },
    { name: 'good-plan', w: 1000, h: 625, go: async (f) => { await open(f, coa.id, 'liftings'); await f.locator('#plan-open').click(); await f.locator('#dlg tr[data-id]').first().waitFor() } },
    { name: 'good-vessels', w: 1000, h: 625, go: async (f) => { await f.locator('#tab-schedule').click(); await f.locator('#sch-vessels').click(); await f.locator('#sch-chart [data-id]').first().waitFor() } },
    { name: 'step-paste', w: 1000, h: 625, go: paste },
    { name: 'step-check', w: 1000, h: 625, go: check },
    { name: 'step-due', w: 1000, h: 625, go: due },
  ])
  await frameCover(b, out, 'due', 1000)
}
