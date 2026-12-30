import { frameCover, take } from './shots.mjs'

const DAY = 1440
const crewDay = (at) => new Date(at * 60_000).toUTCString().slice(5, 16).toUpperCase()
/** Crews write these in English everywhere. The first one has no year and no time zone: those are the fields to check. */
const noonReports = (ship, last) => `MV ${ship.toUpperCase()}
NOON REPORT ${crewDay(last + DAY).slice(0, 6)} 1200LT
STEAMING 24.0 HRS / DIST 324 NM
HFO ME 21.9 MT, MGO AE 0.4 MT
ROB HFO 612.4 MGO 96.0

NOON REPORT ${crewDay(last + 2 * DAY)} 1200LT (UTC+5)
STEAMING 19.0 HRS / DIST 256 NM
HFO ME 17.4 MT, MGO AE 0.3 MT
ROB HFO 595.0 MGO 95.7`

export async function seed(p) { await p.call('sample.load') }

/** Has the AI read the noon reports. The pictures share this one answer. */
async function read(p, ship, text) {
  for (let left = 2; left; left--) {
    const answer = await p.call('read', { ship, text })
    if (answer.by === 'model' && answer.rows.length === 2) return answer
  }
  throw new Error('the AI did not read the two noon reports')
}

/** The statement to photograph. With --keep the one of the last run is there already. */
async function statementOf(p, ask) {
  const { rows } = await p.call('statements')
  if (rows.length) return rows[0].id
  const { stamp } = await p.call('statement.preview', ask)
  const made = await p.call('statement.create', { ...ask, stamp })
  if (!made.ok) throw new Error('no statement was made')
  return made.id
}

export async function shoot(b, p, s, lang, out) {
  const { ships, years, year } = await p.call('boot')
  const bulk = ships.find((x) => x.sample && x.kind === 'bulk')
  const { rows } = await p.call('voyages', { ship: bulk.id, q: '', scope: '', status: '', sort: 'date' })
  const voyage = rows.find((x) => x.from?.code === 'KRPUS' && x.to?.code === 'NLRTM')
  const { parties: [party] } = await p.call('voyage', { id: voyage.id })
  const text = noonReports(bulk.name, (await p.call('reports', { ship: bulk.id, offset: 0 })).rows[0].at)
  const answer = await read(p, bulk.id, text)

  const back = years.indexOf(year) - years.indexOf(new Date(voyage.start * 60_000).getUTCFullYear())
  const open = async (f, page, view) => {
    await f.locator(`[data-view=${view}]`).first().click()
    await f.locator('#pick-ship').selectOption(String(bulk.id))
    for (let n = 0; n < back; n++) await f.locator('#year-back').click()
    // A press on a row that is being drawn again is lost.
    await page.waitForTimeout(400)
  }
  const home = (f) => f.locator('#view [data-ship]').first().waitFor()
  const steps = async (f, page) => {
    await open(f, page, 'voyages')
    await f.locator(`#view [data-voyage="${voyage.id}"]`).first().click()
    // A wide window shows another voyage until this one is read.
    await page.waitForTimeout(800)
    await f.locator('#steps > summary').click()
    await f.locator('#steps').scrollIntoViewIfNeeded()
  }
  const paste = async (f, page) => {
    await page.route('**/rpc', (route) => (route.request().postDataJSON().method === 'read' ? route.fulfill({ json: { ok: true, value: answer } }) : route.fallback()))
    await f.locator('#pick-ship').selectOption(String(bulk.id))
    await f.locator('#put').click()
    await f.locator('#put-text').click()
    await f.locator('#paste-text').fill(text)
    await f.locator('#paste-read').click()
    await f.locator('#paste-save:enabled').waitFor()
  }
  const checks = async (f) => {
    await f.locator('nav [data-view=data]').first().click()
    await f.locator('[data-tab=checks]').click()
    await f.locator('[data-check]').first().waitFor()
  }
  const settle = async (f, page) => {
    await open(f, page, 'statements')
    await f.locator('#new-statement').click()
    await f.locator('#st-voyage').selectOption(voyage.id)
    await f.locator('#st-party').selectOption(String(party.id))
    await f.locator('#st-make:enabled').waitFor()
  }
  await take(b, p.base, lang, out, [
    { name: 'fleet', w: 1100, h: 688, go: home },
    { name: 'voyage', w: 1100, h: 688, go: steps },
    { name: 'step-read', w: 1000, h: 625, go: paste },
    { name: 'step-fix', w: 1000, h: 625, go: checks },
    { name: 'step-settle', w: 1000, h: 625, go: settle },
  ])

  const id = await statementOf(p, { kind: 'voyage', voyage: voyage.id, party: party.id, eua_price: 75, lang })
  const paper = async (f, page) => {
    await open(f, page, 'statements')
    await f.locator(`[data-statement="${id}"]`).first().click()
    await page.waitForTimeout(500)
    await f.locator('#view .paper').waitFor()
  }
  await take(b, p.base, lang, out, [{ name: 'statement', w: 1100, h: 688, go: paper }])
  await frameCover(b, out, 'fleet', 1000)
}
