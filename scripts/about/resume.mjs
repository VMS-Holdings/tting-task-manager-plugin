import { frameCover, take } from './shots.mjs'

export async function seed(p) { await p.call('sample.load') }

/** A sentence from the model. The pictures share one server, so every page gets this one. */
async function suggestion(p, id) {
  const { doc } = await p.call('open', { id })
  const { f, did } = doc.sections.find((s) => s.kind === 'experience').entries[0]
  for (let i = 0; i < 3; i++) {
    const got = await p.call('ai.next', { id, section: 'experience', f, did, mode: 'blanks', not: [] })
    if (got.ok) return got
  }
  throw new Error('the AI did not write a sentence')
}

export async function shoot(b, p, s, lang, out) {
  const { id } = (await p.call('state')).list.find((r) => r.sample)
  const next = await suggestion(p, id)
  const open = async (f, tab) => {
    await f.locator('#as-grid').click()
    await f.locator(`.card[data-id="${id}"]`).click({ position: { x: 20, y: 20 } })
    await f.locator(`#tab-${tab}`).click()
  }
  const drawn = async (f, paper) => {
    await f.locator(paper).first().waitFor()
    await f.locator('body').evaluate((e) => e.ownerDocument.fonts.ready.then(() => null))
  }
  const finish = async (f) => { await open(f, 'finish'); await drawn(f, '#desk svg text') }
  const form = async (f, page) => {
    await page.route('**/rpc', (route) => (route.request().postDataJSON().method === 'ai.next' ? route.fulfill({ json: { ok: true, value: next } }) : route.continue()))
    await open(f, 'experience')
    await f.locator('#ai-next').click()
    await f.locator('#ai-take').waitFor()
    await f.locator('#ai-take').scrollIntoViewIfNeeded()
  }
  await take(b, p.base, lang, out, [
    { name: 'finish', w: 1000, h: 625, go: finish },
    { name: 'form', w: 1100, h: 688, go: form },
    { name: 'templates', w: 1100, h: 688, go: async (f) => { await finish(f); await f.locator('#templates').click(); await drawn(f, '[data-template] svg text') } },
    { name: 'step-new', w: 1000, h: 625, go: async (f) => { await f.locator('#new').click(); await f.locator('#make-name').waitFor() } },
    { name: 'step-write', w: 1000, h: 625, go: async (f) => { await open(f, 'contact'); await f.locator('#f-name').waitFor() } },
    { name: 'step-pdf', w: 1000, h: 625, go: async (f) => { await finish(f); await f.locator('#export-menu').click(); await f.locator('#docx').waitFor() } },
  ])
  await frameCover(b, out, 'finish', 1000)
}
