import { frameCover, take } from './shots.mjs'

/** Statements of facts are written in English everywhere. */
const LOG = `STATEMENT OF FACTS - LOADING
07 Dec 2026 0430 Vessel arrived at anchorage
07 Dec 2026 0600 NOR tendered
07 Dec 2026 0630 NOR accepted
07 Dec 2026 2000-2400 Loading
08 Dec 2026 0400-1000 Rain, hatches closed
09 Dec 2026 0800-1200 Shore crane breakdown
11 Dec 2026 1400 Loading completed`
/** Two calculations of the same case: one is read on the screen, the other has the log in already. */
const BEFORE = '2701', AFTER = '2702'

const rows = async (p) => (await p.call('list', {})).rows
const save = (p, id, set) => p.call('save', { id, set })

async function read(p, id, port) {
  for (let left = 2; left; left--) {
    const draft = await p.call('import.read', { id, port, text: LOG, ai: true })
    const found = draft.ports[0]
    if (draft.by === 'ai' && found?.records.length >= 2 && found.times.some((x) => x.key === 'end')) return draft
  }
  throw new Error('the AI did not read the port log')
}

async function newCase(p, voyage) {
  const view = await p.call('create', { set: { vessel: p.m('sample.vessel1'), voyage, party: p.m('sample.party1') } })
  const { id } = view.calc, [port] = view.calc.ports
  const values = { name: p.m('sample.port1'), cargo: p.m('sample.cargo1'), qty: '30000', rate: '10000', dem: '12000' }
  await save(p, id, Object.entries(values).map(([k, value]) => ({ at: `port/${port.id}/${k}`, old: port[k], value })))
  return { id, port: port.id }
}

export async function seed(p) {
  await p.call('sample.load')
  // The estimate tab is empty until a real rate is written in.
  const dem = (await rows(p)).find((x) => x.sample && !x.running && x.kind === 'demurrage')
  const { calc } = await p.call('open', { id: dem.id })
  await save(p, dem.id, calc.ports.filter((x) => !x.est.rate).map((x) => ({ at: `port/${x.id}/est/rate`, old: x.est.rate, value: String(Number(x.rate) * 0.9) })))

  await newCase(p, BEFORE)
  const after = await newCase(p, AFTER)
  const draft = await read(p, after.id, after.port)
  const [found] = draft.ports
  await p.call('import.apply', {
    id: after.id, v: draft.v, mode: 'add',
    parts: [{
      port: after.port,
      times: found.times.filter((x) => x.ok).map(({ key, at }) => ({ key, at })),
      records: found.records.filter((x) => x.ok && x.kind).map(({ kind, from, to, why, quote }) => ({ kind, from, to, why, quote, src: 'ai' })),
    }],
  })
}

export async function shoot(b, p, s, lang, out) {
  const all = await rows(p)
  const dem = all.find((x) => x.sample && !x.running && x.kind === 'demurrage')
  const running = all.find((x) => x.sample && x.running)
  const before = all.find((x) => x.voyage === BEFORE), after = all.find((x) => x.voyage === AFTER)
  const demView = await p.call('open', { id: dem.id })
  const [pool] = demView.calc.pools
  const afterView = await p.call('open', { id: after.id })
  const begins = (sum) => sum.rows.find((x) => x.begins).from
  const beforeView = await p.call('open', { id: before.id })
  // The pictures share this one answer of the AI.
  const draft = await read(p, before.id, beforeView.calc.ports[0].id)

  const open = async (f, id) => {
    await f.locator(`[data-calc="${id}"] button.open`).click()
    await f.locator('#app[data-view="calc"]').waitFor()
  }
  const line = async (f, from) => {
    const row = f.locator(`tr[data-from="${from}"]`).first()
    await row.waitFor()
    await row.evaluate((e) => e.scrollIntoView({ block: 'center' }))
  }
  const time = async (f) => {
    await open(f, dem.id)
    await f.locator(`[data-pool="${pool.id}"]`).click()
    await line(f, begins(demView.pools[pool.id]))
  }
  const paste = async (f, page) => {
    await page.route('**/rpc', (route) => (route.request().postDataJSON().method === 'import.read' ? route.fulfill({ json: { ok: true, value: draft } }) : route.fallback()))
    await open(f, before.id)
    await f.locator('#import').first().click()
    await f.locator('#import-text').fill(LOG)
  }
  const check = async (f, page) => {
    await paste(f, page)
    await f.locator('#import-read').click()
    await f.locator('#import-apply').waitFor()
  }
  const paper = async (f) => {
    await open(f, dem.id)
    await f.locator('#paper').click()
    await f.locator('#paper-page').first().waitFor()
  }
  await take(b, p.base, lang, out, [
    { name: 'time', w: 1100, h: 688, go: time },
    { name: 'check', w: 1100, h: 688, go: check },
    { name: 'paper', w: 1100, h: 688, go: paper },
    { name: 'good-running', w: 1000, h: 625, go: (f) => open(f, running.id) },
    { name: 'good-cuts', w: 1000, h: 625, go: async (f) => { await time(f); await f.locator('#view-cuts').click() } },
    { name: 'good-estimate', w: 1000, h: 625, go: async (f) => { await open(f, dem.id); await f.locator('#tab-estimate').click(); await f.locator('#app[data-tab="estimate"]').waitFor() } },
    { name: 'step-paste', w: 1000, h: 625, go: paste },
    { name: 'step-check', w: 1000, h: 625, go: check },
    { name: 'step-sum', w: 1000, h: 625, go: async (f) => { await open(f, after.id); await line(f, begins(afterView.ports[afterView.calc.ports[0].id])) } },
  ])
  await frameCover(b, out, 'time', 1000)
}
