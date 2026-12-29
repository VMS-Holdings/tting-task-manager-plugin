import { frameCover, take } from './shots.mjs'

export async function seed(p) { await p.call('sample.load') }

/** With --keep the changes of the last run are still there: the example starts over. */
async function fresh(p) {
  const { draft, dates } = await p.call('state')
  if (!draft.left && !dates.length) return
  await p.call('sample.clear')
  await p.call('sample.load')
}

/** The memo holds four decided changes. A picture with fewer, or with one to correct, is not worth taking. */
async function read(p, { text, date }) {
  for (let i = 0; i < 3; i++) {
    const { rows } = await p.call('read', { text, date, mode: 'replace' })
    if (rows?.length === 4 && rows.every((r) => r.on && r.status === 'new')) return
  }
  throw new Error('the memo was not read as four changes')
}

async function register(p) {
  const done = await p.call('draft.commit')
  if (!done.ok) throw new Error(`not registered: ${done.problems.map((x) => x.code).join(', ')}`)
  const ids = (await p.call('notice.open', { batch: done.batch })).rows.filter((r) => r.on).map((r) => r.id)
  const tone = 'polite'
  const { by, title, open, close } = await p.call('notice.write', { ids, tone })
  await p.call('notice.save', { batch: done.batch, ids, tone, title, open, close, by })
  return done
}

const panel = async (f) => {
  await f.locator('#side').waitFor()
  if (!await f.locator('#panel').isVisible()) await f.locator('#write').click()
  await f.locator('#panel').waitFor()
}

export async function shoot(b, p, s, lang, out) {
  await fresh(p)
  const { input, today } = await p.call('state')
  const write = async (f) => {
    await panel(f)
    if (!await f.locator('#text').inputValue()) await f.locator('#text').fill(input.text)
  }
  await take(b, p.base, lang, out, [
    { name: 'home', w: 1280, h: 800, go: (f) => f.locator('#side').waitFor() },
    { name: 'step-write', w: 1000, h: 625, go: write },
  ])

  // The read changes stay on the server, so every page shows them without asking the AI again.
  await read(p, { text: input.text, date: input.date ?? today })
  const check = async (f) => { await panel(f); await f.locator('#draft [data-row]').first().waitFor() }
  await take(b, p.base, lang, out, [
    { name: 'check', w: 1100, h: 688, go: check },
    { name: 'step-check', w: 1000, h: 625, go: check },
  ])

  // From here on the org chart has planned days.
  const { batch, first } = await register(p)
  const led = (await p.call('state', { date: first })).orgs.find((o) => o.lead_changed)
  const after = async (f, page) => {
    await f.locator(`[data-jump="${first}"]`).click()
    await page.waitForTimeout(800)
    if (led) await f.locator(`[data-org="${led.id}"]`).scrollIntoViewIfNeeded()
  }
  const notice = async (f) => {
    await f.locator('#tab-moves').click()
    await f.locator(`[data-notice="${batch}"]`).click()
    await f.locator('#notice-title').waitFor()
  }
  await take(b, p.base, lang, out, [
    { name: 'after', w: 1280, h: 800, go: after },
    { name: 'step-notice', w: 1000, h: 625, go: notice },
  ])
  await frameCover(b, out, 'home', 1000)
}
