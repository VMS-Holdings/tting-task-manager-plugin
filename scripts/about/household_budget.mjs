import { frameCover, take } from './shots.mjs'

export async function seed(p) {
  await p.call('sample.load')
  await p.call('look')
}

export async function shoot(b, p, s, lang, out) {
  const { preview } = await p.call('read', { text: p.m('first.try_b') })
  await p.call('draft.save', {})
  // The pictures share one server, so the page that shows the check gets the answer without asking for it again.
  const answer = (page) => page.route('**/rpc', (route) => {
    const { method } = route.request().postDataJSON()
    if (!['read', 'draft.save'].includes(method)) return route.continue()
    return route.fulfill({ json: { ok: true, value: method === 'read' ? { preview } : null } })
  })
  const write = async (f, page) => { await answer(page); await f.locator('#text').fill(p.m('first.try_b')) }
  const check = async (f, page) => { await write(f, page); await f.locator('#read').click(); await f.locator('#save').waitFor() }
  await take(b, p.base, lang, out, [
    { name: 'home', w: 1280, h: 960 },
    { name: 'check', w: 1100, h: 688, go: check },
    { name: 'look', w: 1100, h: 1000, clip: (f) => f.locator('.look').boundingBox().then((x) => ({ x: x.x - 16, y: x.y - 16, width: x.width + 32, height: (x.width + 32) / 1.6 })) },
    { name: 'step-write', w: 1000, h: 625, go: write },
    { name: 'step-save', w: 1000, h: 625, go: check },
    { name: 'step-budget', w: 1000, h: 625, go: async (f) => { await f.locator('#budgets').click(); await f.locator('[data-target=total]').waitFor() } },
  ])
  await frameCover(b, out, 'home', 1000)
}
