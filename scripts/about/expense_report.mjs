import { until } from './rig.mjs'
import { frameCover, take } from './shots.mjs'

export async function seed(p) {
  await p.call('sample.load')
  await p.call('receipt.sample')
  await until(async () => (await p.call('state')).jobs.every((j) => j.state !== 'reading'), 'the sample receipt')
}

export async function shoot(b, p, s, lang, out) {
  const { reports } = await p.call('state')
  const { id } = reports.find((r) => r.state === 'review')
  const review = await p.call('review.run', { report: id })
  const { rows } = await p.call('journal', { exported: 'no' })
  const entry = rows.find((r, n) => n > 0 && r.debit.length > 1) ?? rows[1]
  // Every picture opens its own page: they all get the answer above instead of asking again.
  const answered = (page) => page.route('**/rpc', (route) => (
    route.request().postDataJSON().method === 'review.run' ? route.fulfill({ json: { ok: true, value: review } }) : route.fallback()))

  const report = async (f) => { await f.locator('#tab-reports').click(); await f.locator(`[data-report="${id}"]`).click(); await f.locator('#report').waitFor() }
  const checked = async (f, page) => {
    await answered(page)
    await report(f)
    await f.locator('#review').click()
    await page.waitForTimeout(800)
    await f.locator('#review').evaluate((e) => e.scrollIntoView({ block: 'start' }))
  }
  const journal = async (f) => { await f.locator('#tab-journal').click(); await f.locator(`[data-entry="${entry.expense}"]`).click() }
  await take(b, p.base, lang, out, [
    { name: 'home', w: 1280, h: 800 },
    { name: 'whole', w: 1040, h: 720, go: report },
    { name: 'report', w: 1100, h: 688, go: checked },
    { name: 'journal', w: 1100, h: 688, go: journal },
    { name: 'step-in', w: 1000, h: 625, go: async (f) => { await f.locator('#read-receipts').click(); await f.locator('#window-receipts').waitFor() } },
    { name: 'step-review', w: 1000, h: 625, go: async (f, page) => { await answered(page); await f.locator('#tab-reports').click(); await f.locator('#review-all').click(); await page.waitForTimeout(800) } },
    { name: 'step-out', w: 1000, h: 625, go: async (f) => { await f.locator('#tab-journal').click(); await f.locator('#export').click(); await f.locator('#window-export').waitFor() } },
  ])
  // The totals stand at the right edge, so the whole width stays in the cover.
  await frameCover(b, out, 'whole', 864)
}
