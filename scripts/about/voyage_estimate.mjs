import { frameCover, take } from './shots.mjs'

const MAIL = `Subject: Firm cargo - coal, Taboneo to Gwangyang

Dear Sirs,
Please offer your vessel for the following:
Account Gaon Trading
55,000 MT 10% MOLOO steam coal in bulk
Load: Taboneo, 10,000 MT per day SHINC
Discharge: Gwangyang, 20,000 MT per day SHINC
Freight USD 14.50 per MT
Commission 3.75% address plus 1.25% brokerage
Best regards`

async function ids(p) {
  const [estimate] = (await p.call('estimates.list')).rows
  const voyage = (await p.call('voyages.list', { state: 'open' })).rows[0]
  return { estimate: estimate.id, options: estimate.options.map((o) => o.id), voyage: voyage.id }
}

export async function seed(p) {
  await p.call('sample.load')
  // The compare screen opens with what was picked last: both voyage options and the time charter.
  const [first, second, , charter] = (await ids(p)).options
  await p.call('compare.keep', { ids: [first, second, charter], base: first, by: 'cargo' })
}

export async function shoot(b, p, s, lang, out) {
  const { estimate, voyage } = await ids(p)
  const open = (f) => f.locator(`[data-id="${estimate}"]`).first().click()
  const result = async (f) => {
    await f.locator('#tab-voyages').click()
    await f.locator(`[data-id="${voyage}"] button`).first().click()
    await f.locator('#tab-result').click()
    await f.locator('#write-why').waitFor()
  }
  // Nothing here saves: the pictures share one set of data.
  const read = async (f) => {
    await f.locator('#read-cargo').click()
    await f.locator('#win textarea').fill(MAIL)
    await f.locator('#win .btn.main').first().click()
    await f.locator('#win input[type="checkbox"]').first().waitFor({ timeout: 120_000 })
  }
  const speed = async (f) => {
    await open(f)
    await f.locator('#menu-analyze').click()
    await f.locator('#win-speed').click()
    await f.locator('#win table').first().waitFor()
  }
  await take(b, p.base, lang, out, [
    { name: 'estimate', go: async (f) => { await open(f); await f.locator('#more-result').waitFor() } },
    { name: 'result', go: result },
    { name: 'compare', go: async (f) => { await f.locator('#tab-compare').click(); await f.locator('#write-compare').waitFor() } },
    { name: 'step-read', w: 1100, h: 688, go: read },
    { name: 'step-speed', w: 1100, h: 688, go: speed },
    { name: 'step-voyage', w: 1100, h: 688, go: result },
  ])
  await frameCover(b, out, 'estimate', 1000)
}
