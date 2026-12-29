import { until } from './rig.mjs'
import { frameCover, take } from './shots.mjs'

const LIMIT = 200_000
/** The sample chat holds four things to put in and one without its hours. */
const FOUND = 4

export async function seed(p) { await p.call('sample.load') }

/** Has the AI read the sample chat and returns how many rows are ready to apply. */
async function read(p) {
  const { ledger: { month, sample_text: text } } = await p.call('state')
  const { started } = await p.call('read', { month, text })
  if (!started) throw new Error('the chat was not given to the AI')
  const { jobs, ledger } = await until(async () => { const s = await p.call('state', { month }); return !s.jobs.read?.busy && s }, 'read', LIMIT)
  if (jobs.read) return 0
  const rows = ledger.draft?.rows ?? []
  return rows.some((r) => r.state === 'fix') ? rows.filter((r) => r.on).length : 0
}

export async function shoot(b, p, s, lang, out) {
  // With --keep the month of the last run is still closed.
  const fresh = async () => { await p.call('sample.clear'); await p.call('sample.load') }

  await fresh()
  const { ledger } = await p.call('state')
  const { month } = ledger
  const who = ledger.lines.find((x) => x.number === 'E003').staff
  const overtime = ledger.items.find((x) => x.code === 'overtime').id

  const table = (f) => f.locator('[data-cell]').first().waitFor()
  const panel = async (f) => {
    await table(f)
    // In a narrow window it opens only when asked for.
    if (!await f.locator('#input').isVisible()) await f.locator('#open-input').click()
    await f.locator('#input-text').waitFor()
  }
  await take(b, p.base, lang, out, [{ name: 'step-read', w: 1000, h: 625, go: panel }])

  let found = await read(p)
  if (found !== FOUND) { await fresh(); found = await read(p) }
  if (found !== FOUND) throw new Error(`the AI found ${found} of ${FOUND} rows`)
  // The rows stay on the server, so every page shows them without asking the AI again.
  const check = async (f) => {
    await panel(f)
    await f.locator('#draft [data-row]').first().waitFor()
    await f.locator('#input-in').evaluate((e) => { e.scrollTop += e.querySelector('#draft').getBoundingClientRect().top - e.getBoundingClientRect().top })
  }
  await take(b, p.base, lang, out, [
    { name: 'check', w: 1100, h: 688, go: check },
    { name: 'step-apply', w: 1000, h: 625, go: check },
  ])

  await p.call('draft.apply', { month })
  // The row without hours would keep the panel open over the table.
  await p.call('draft.clear', { month })
  await take(b, p.base, lang, out, [
    { name: 'home', w: 1280, h: 800, go: table },
    { name: 'basis', w: 1280, h: 800, go: async (f) => { await table(f); await f.locator(`[data-cell="${who}:${overtime}"]`).click(); await f.locator('#basis .formula').waitFor() } },
  ])

  // Payslips of an open month carry a large draft mark.
  await p.call('ledger.close', { month, anyway: true })
  const slip = async (f) => {
    await table(f)
    await f.locator('#open-slip').click()
    await f.locator(`#slip-list [data-key="see${who}"]`).click()
    await f.locator('#slip-page', { hasText: 'E003' }).waitFor()
  }
  await take(b, p.base, lang, out, [
    { name: 'slip', w: 1280, h: 800, go: slip },
    { name: 'step-slip', w: 1000, h: 625, go: slip },
  ])
  await frameCover(b, out, 'home', 1000)
}
