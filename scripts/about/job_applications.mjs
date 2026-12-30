import { frameCover, take } from './shots.mjs'

const NOW = '2026-12-29T13:00'
const byModel = (what, by) => { if (by !== 'model') throw new Error(`the AI did not ${what}: ${by}`) }
const firstDeadline = (state) => state.todo.find((x) => x.type === 'deadline')

/** Asks the model for both answers. The plugin keeps them for the pictures. */
export async function seed(p) {
  await p.call('clock.set', { now: NOW })
  await p.call('sample.load')
  const { question_id } = firstDeadline(await p.call('state'))
  const { draft } = await p.call('draft.write', { question_id, kind: 'new', experiences: null, answers: null, extra: '' })
  byModel('write the draft', draft?.by)
  const { text } = await p.call('read.sample')
  const { preview } = await p.call('read', { text })
  byModel('read the posting', preview?.by)
}

export async function shoot(b, p, s, lang, out) {
  await p.call('clock.set', { now: NOW })
  const { paste, ...kept } = await p.call('state')
  // Without the band and the marks of the sample, which would fill the top of the cover.
  const columns = kept.columns.map((c) => ({ ...c, cards: c.cards.map((x) => ({ ...x, sample: false })) }))
  const state = { ...kept, columns, sample: { cards: 0, experiences: 0 } }

  /** What a page writes stays on that page: the pictures share one server. */
  const open = (shown) => async (f, page) => {
    const own = { state: { ...state, paste: { text: '', open: false, preview: null, running: false, ...shown } }, 'paste.save': {} }
    await page.route('**/rpc', (route) => {
      const { method } = route.request().postDataJSON()
      return own[method] ? route.fulfill({ json: { ok: true, value: own[method] } }) : route.continue()
    })
    await page.reload()
    await f.locator('#board').waitFor()
  }
  const home = open({})
  const write = async (f, page) => {
    await home(f, page)
    await f.locator(`[data-todo="${firstDeadline(state).card_id}"]`).first().click()
    await f.locator('#draft').waitFor()
  }
  await take(b, p.base, lang, out, [
    { name: 'home', w: 1280, h: 800, go: home },
    { name: 'draft', w: 1200, h: 750, go: write },
    { name: 'check', w: 1100, h: 688, go: async (f, page) => { await open({ text: paste.text, open: true, preview: paste.preview })(f, page); await f.locator('#save-cards').waitFor() } },
    { name: 'step-paste', w: 1000, h: 625, go: async (f, page) => { await open({ text: paste.text, open: true })(f, page); await f.locator('#read').waitFor() } },
    // In the narrow window of the video the draft is below the answer.
    { name: 'step-write', w: 1000, h: 625, go: async (f, page) => { await write(f, page); if (b.record) await f.locator('#tab-draft').evaluate((e) => { e.style.scrollMarginTop = '16px'; e.scrollIntoView({ block: 'start' }) }) } },
    { name: 'step-move', w: 1000, h: 625, go: home },
  ])
  await frameCover(b, out, 'home', 1000)
}
