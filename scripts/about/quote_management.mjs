import { frameCover, take } from './shots.mjs'

const READ_MS = 200_000

export async function seed(p) {
  await p.call('sample.load')
}

/** The quote the request became, accepted by the customer: the second step goes on from the first. */
async function acceptedQuote(p, doc) {
  const { rows } = await p.call('docs.list', { kind: 'quote', view: 'accepted', limit: 100 })
  const made = rows.find((r) => !r.sample)
  if (made) return made.id
  const saved = await p.call('docs.save', { doc, rev: null, once: 'about-quote' })
  if (!saved.ok) throw new Error(`the quote read from the sample request was not saved: ${JSON.stringify(saved.problems)}`)
  for (const to of ['sent', 'accepted']) await p.call('docs.status', { ids: [saved.id], to })
  return saved.id
}

export async function shoot(b, p, s, lang, out) {
  const { sample_texts: texts } = await p.call('state')
  const request = await p.call('read.doc', { text: texts.request, kind: 'quote' })
  const quote = await acceptedQuote(p, request.doc)
  const bank = await p.call('read.bank', { text: texts.bank })
  const { rows: [partial] } = await p.call('docs.list', { kind: 'invoice', view: 'partial', limit: 1 })

  // The pictures share one server, so the pages that show an answer get it without asking the model again.
  const answers = { 'read.doc': request, 'read.bank': bank }
  const answer = (page) => page.route('**/rpc', (route) => {
    const { method } = route.request().postDataJSON()
    return answers[method] ? route.fulfill({ json: { ok: true, value: answers[method] } }) : route.continue()
  })
  const open = (f, place) => f.locator('body').evaluate((_, to) => go(to), place)

  const read = async (f, page) => {
    await answer(page)
    await f.locator('#read').click()
    await f.locator('#read-text').fill(texts.request)
    await f.locator('#read-go').click()
    await f.locator('#form-total').waitFor({ timeout: READ_MS })
  }
  // The step ends where the items are: they are what the request became.
  const readToLines = async (f, page) => { await read(f, page); await f.locator('[data-line="1"]').evaluate((line) => line.scrollIntoView({ block: 'center', behavior: 'instant' })) }
  const invoice = async (f) => {
    await open(f, `quotes/${quote}`)
    await f.locator('#next').waitFor()
    await f.locator('#next').click()
    await f.locator('#form-total').waitFor()
  }
  const match = async (f, page) => {
    await answer(page)
    await open(f, 'payments/match')
    await f.locator('#bank-text').fill(texts.bank)
    await f.locator('#bank-read').click()
    await f.locator('#bank-save').waitFor({ timeout: READ_MS })
  }

  await take(b, p.base, lang, out, [
    { name: 'home', w: 1180, h: 738 },
    { name: 'read', w: 1180, h: 738, go: read },
    { name: 'match', w: 1180, h: 738, go: match },
    { name: 'good-late', w: 1000, h: 625, go: (f) => open(f, 'todos') },
    { name: 'good-paper', w: 1000, h: 625, go: async (f) => { await open(f, `invoices/${partial.id}`); await f.locator('.paper').waitFor() } },
    { name: 'good-repeat', w: 1000, h: 625, go: async (f) => { await open(f, 'recurring'); await f.locator('tr[data-id]').first().waitFor() } },
    { name: 'step-read', w: 1000, h: 625, go: readToLines },
    { name: 'step-invoice', w: 1000, h: 625, go: invoice },
    { name: 'step-match', w: 1000, h: 625, go: match },
  ])
  await frameCover(b, out, 'home', 1000)
}
