import { frameCover, take } from './shots.mjs'

export async function seed(p) { await p.call('sample.load') }

export async function shoot(b, p, s, lang, out) {
  const boot = await p.call('boot')
  const who = (rank) => boot.crew.find((c) => c.rank === `#${rank}`).id
  const day = new Date(`${boot.today}T00:00:00Z`)
  day.setUTCDate(day.getUTCDate() - 1)
  const yesterday = day.toISOString().slice(0, 10)
  // The last line of the hint is a sentence with two people in it, in every language.
  const text = p.m('log.hint').split('\n').at(-1)
  const read = await p.call('log.read', { text, date: boot.today })
  if (read.by !== 'model') throw new Error('the model did not answer: run it again with --keep')

  const sheet = async (f, rank) => { await f.locator(`[data-crew="${who(rank)}"] .who-link`).click(); await f.locator('.bar').first().waitFor() }
  const worked = async (f) => {
    await sheet(f, 'able_seaman')
    const cell = f.locator(`[data-date="${yesterday}"]`)
    // On a Monday the 1st yesterday is on the page of the month before.
    if (!await cell.count()) await f.locator('#month-prev').click()
    await cell.click()
    await f.locator('#activity').waitFor()
  }
  const write = async (f, page) => {
    // The pictures share one answer, so the model is asked once for each language.
    await page.route('**/rpc', (route) => (route.request().postDataJSON().method === 'log.read' ? route.fulfill({ json: { ok: true, value: read } }) : route.continue()))
    await f.locator('#log-open').click()
    await f.locator('#log-text').fill(text)
    await f.locator('#log-read').click()
    await f.locator('#log-save').waitFor()
  }
  const change = async (f) => {
    await sheet(f, 'chief_engineer')
    await f.locator('#sub-schedule').click()
    await f.locator('#schedule-edit').click()
    await f.locator('#schedule-start').click()
    await f.locator('#schedule-save').waitFor()
  }
  const missing = async (f) => { await f.locator('#tab-issues').click(); await f.locator('#fill-causes').waitFor() }

  await take(b, p.base, lang, out, [
    { name: 'now', w: 1100, h: 688 },
    { name: 'day', w: 1100, h: 688, go: worked },
    { name: 'log', w: 1100, h: 688, go: write },
    { name: 'step-schedule', w: 1000, h: 625, go: change },
    { name: 'step-day', w: 1000, h: 625, go: worked },
    { name: 'step-issues', w: 1000, h: 625, go: missing },
  ])
  await frameCover(b, out, 'now', 1000)
}
