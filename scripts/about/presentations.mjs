import { until } from './rig.mjs'
import { frameCover, take } from './shots.mjs'

export async function seed(p) { await p.call('sample.load') }

const ALL = { find: '', sort: 'edited', show: 'all', before: 0 }
const go = (f, place) => f.locator('body').evaluate((el, at) => el.ownerDocument.defaultView.eval(`goTo(${JSON.stringify(at)})`), place)
const ready = (f) => f.locator('.deck .shot svg').first().waitFor()
/** A narrow window keeps some buttons of the editor in its menu. */
async function press(f, id) {
  if (!await f.locator(id).first().isVisible()) await f.locator('#more').click()
  await f.locator(id).first().click()
}

export async function shoot(b, p, s, lang, out) {
  const had = await p.call('decks', ALL)
  const deck = had.rows.filter((r) => r.sample).sort((x, y) => y.slides - x.slides)[0].id
  const draft = had.drafts[0].id
  const topic = (await p.call('start')).ideas[0]
  const words = (await p.call('draft.get', { id: draft })).items.map((i) => i.text).join('\n---\n')

  const editor = async (f) => { await ready(f); await go(f, `decks/${deck}`); await f.locator('.leaf .paper svg').first().waitFor() }
  const paste = async (f, page) => {
    // The text is only shown: a saved draft would be in the pictures taken after this one.
    await page.route('**/rpc', (route) => (route.request().postDataJSON().method === 'draft.save' ? route.fulfill({ json: { ok: true, value: null } }) : route.continue()))
    await f.locator('#new').click()
    await f.locator('#way-text').click()
    await f.locator('#source').fill(words)
  }
  await take(b, p.base, lang, out, [
    { name: 'home', w: 800, h: 500, go: ready },
    { name: 'outline', w: 1000, h: 625, go: async (f) => { await ready(f); await go(f, `drafts/${draft}`); await f.locator('.item:not(.waiting)').first().waitFor() } },
    { name: 'editor', w: 1180, h: 738, go: editor },
    { name: 'good-file', w: 1000, h: 625, go: async (f) => { await f.locator('#new').click(); await f.locator('#way-file').click() } },
    { name: 'good-text', w: 1000, h: 625, go: paste },
    { name: 'good-export', w: 1000, h: 625, go: async (f) => { await editor(f); await press(f, '#export'); await f.locator('#export-go').waitFor() } },
  ])

  const write = async (f) => { await f.locator('#new').click(); await f.locator('#topic').fill(topic) }
  const outline = async (f, page) => {
    await write(f)
    await f.locator('#outline-ai').click()
    await f.locator('.item:not(.waiting)').first().waitFor({ timeout: 180_000 })
    // The words run in after the answer.
    await page.waitForTimeout(1500)
  }
  const make = async (f, page) => {
    await outline(f, page)
    await f.locator('#make-ai').click()
    await f.locator('.film .frame').first().waitFor({ timeout: 30_000 })
    await until(async () => (await p.call('decks', ALL)).rows.every((r) => !r.making), 'the slides', 900_000)
    await f.locator('.making').first().waitFor({ state: 'hidden', timeout: 300_000 })
    await page.waitForTimeout(1500)
  }
  const show = async (f, page) => {
    await make(f, page)
    await press(f, '#show')
    await f.locator('.showing svg').first().waitFor()
    // How to leave is told for the first two seconds.
    await page.waitForTimeout(2500)
  }
  try {
    await take(b, p.base, lang, out, [
      { name: 'step-topic', w: 1000, h: 625, go: write },
      { name: 'step-outline', w: 1000, h: 625, go: outline },
      { name: 'step-make', w: 1000, h: 625, go: make },
      { name: 'step-show', w: 1000, h: 625, go: show },
    ])
  } finally {
    // The video is filmed after the pictures and opens with the first screen as it was.
    const now = await p.call('decks', ALL)
    const made = now.rows.filter((r) => !had.rows.some((x) => x.id === r.id)).map((r) => r.id)
    if (made.length) { await p.call('deck.trash', { ids: made }); await p.call('deck.purge', { ids: made }) }
    for (let left = now.drafts; left.length;) {
      const extra = left.filter((d) => !had.drafts.some((x) => x.id === d.id))
      if (!extra.length) break
      for (const d of extra) await p.call('draft.delete', { id: d.id })
      left = (await p.call('decks', ALL)).drafts
    }
  }
  await frameCover(b, out, 'home', 912)
}
