import { frameCover, take } from './shots.mjs'

export async function seed(p) {
  await p.call('sample.load')
}

export async function shoot(b, p, s, lang, out) {
  const board = await p.call('board', { q: '', filter: { quick: [], any: [] }, sort: { key: 'pos', dir: 'asc' }, show: {} })
  const deal = board.lanes.flatMap((l) => l.cards).find((c) => c.calc.stuck).id
  await p.call('ai.summary', { id: deal })
  await p.call('ai.next', { id: deal })
  const text = p.m('paste.example_text')
  const read = await p.call('ai.paste', { text })
  // The pictures share one server, so the page that shows the check gets the answer without asking for it again.
  const answer = (page) => page.route('**/rpc', (route) => {
    const { method } = route.request().postDataJSON()
    if (method !== 'ai.paste') return route.continue()
    return route.fulfill({ json: { ok: true, value: read } })
  })
  const write = async (f, page) => { await answer(page); await f.locator('#paste').click(); await f.locator('#paste-text').fill(text) }
  const check = async (f, page) => { await write(f, page); await f.locator('#paste-read').click(); await f.locator('#paste-save').waitFor() }
  const open = async (f) => { await f.locator(`[data-id="${deal}"] .name`).click(); await f.locator('#summary').waitFor() }
  await take(b, p.base, lang, out, [
    { name: 'board', w: 1100, h: 688 },
    { name: 'record', w: 1100, h: 688, go: open },
    { name: 'paste', w: 1100, h: 688, go: check },
    { name: 'good-stuck', w: 1000, h: 625, go: async (f) => { await f.locator(`[data-id="${deal}"] .money`).click(); await f.locator('aside.side').waitFor() } },
    { name: 'good-history', w: 1000, h: 625, go: async (f) => { await open(f); await f.locator('#tab-activity').click() } },
    { name: 'good-list', w: 1000, h: 625, go: async (f) => { await f.locator('#nav-contact').click(); await f.locator('[data-id]').first().waitFor() } },
    { name: 'step-write', w: 1000, h: 625, go: write },
    { name: 'step-move', w: 1000, h: 625, go: async (f) => { await f.locator('#numbers').click() } },
    { name: 'step-today', w: 1000, h: 625, go: async (f) => { await f.locator('#nav-tasks').click(); await f.locator('[data-id]').first().waitFor() } },
  ])
  await frameCover(b, out, 'board', 1000)
}
