import { frameCover, take } from './shots.mjs'

/** A made-up tax invoice and card slip in the language of the picture. */
function evidence(m, year) {
  const doc = (kind, number, date, vendor, purpose, supply, vat) => [
    m(`evidence.${kind}`), `${m('col.number')}: ${number}`, `${m(`date_name.${kind}`)}: ${year}-${date}`, `${m('col.vendor')}: ${m(vendor)}`,
    `${m('col.purpose')}: ${m(purpose)}`, `${m('col.supply')}: ${supply}`, `${m('col.vat')}: ${vat}`,
  ].join('\n')
  return [
    doc('etax', `${year}0812-41000012-34567890`, '08-12', 'sample.stationery_to', 'sample.stationery', '300,000', '30,000'),
    doc('card', '30412987', '08-13', 'sample.snack_to', 'sample.snack', '80,000', '8,000'),
  ].join('\n\n')
}

export async function seed(p) { await p.call('sample.load') }

export async function shoot(b, p, s, lang, out) {
  const text = evidence(p.m, (await p.call('state')).project.year)
  const read = async (left = 2) => {
    const got = await p.call('ai.expenses', { text })
    if (got.by === 'model' && got.items.length === 2) return got
    if (left > 1) return read(left - 1)
    throw new Error(`${lang} read: ${got.by}, ${got.items.length} drafts`)
  }
  const drafts = await read()

  // The app opens on the page seen last, and the pictures share one server: each goes to its own page first.
  const check = async (f) => { await f.locator('#nav-check').click(); await f.locator('.finding').first().waitFor() }
  const write = async (f) => {
    await f.locator('#nav-spend').click()
    await f.locator('#write').click()
    await f.locator('#text').fill(text)
  }
  const draft = async (f, page) => {
    await page.route('**/rpc', (route) => (route.request().postDataJSON().method === 'ai.expenses' ? route.fulfill({ json: { ok: true, value: drafts } }) : route.continue()))
    await write(f)
    await f.locator('#read').click()
    await f.locator('#put').waitFor()
    // The budget item is suggested a moment later, and may not be.
    await f.locator('.suggested').first().waitFor({ timeout: 25000 }).catch(() => {})
  }
  await take(b, p.base, lang, out, [
    { name: 'check', w: 1100, h: 688, go: check },
    { name: 'draft', w: 1100, h: 688, go: draft },
    { name: 'report', w: 1100, h: 688, go: async (f) => { await f.locator('#nav-report').click(); await f.locator('#r-summary').click(); await f.locator('#page table').first().waitFor() } },
    { name: 'step-rules', w: 1000, h: 625, go: async (f) => { await f.locator('#nav-rules').click(); await f.locator('[data-rule]').first().waitFor() } },
    { name: 'step-write', w: 1000, h: 625, go: write },
    { name: 'step-fix', w: 1000, h: 625, go: async (f) => { await check(f); await f.locator('.finding[data-rule="none"] .fix').click(); await f.locator('.panel [data-f]').first().waitFor() } },
  ])
  await frameCover(b, out, 'check', 1000)
}
