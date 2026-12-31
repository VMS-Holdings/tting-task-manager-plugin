import { frameCover, take } from './shots.mjs'

export async function seed(p) { await p.call('sample.load') }

export async function shoot(b, p, s, lang, out) {
  const tab = (name) => async (f) => { await f.locator(`#tab-${name}`).click() }
  const step = (n) => async (f) => { await tab('items')(f); await f.locator(`#step-${n}`).click() }
  // A wide window has room for the whole of the block, in the 16:10 the app shows.
  const around = (id) => async (f) => { const x = await f.locator(id).boundingBox(), width = x.width + 24; return { x: x.x - 12, y: x.y - 12, width, height: width / 1.6 } }
  await take(b, p.base, lang, out, [
    { name: 'due', w: 1100, h: 688 },
    { name: 'compare', w: 1100, h: 688, go: tab('compare') },
    { name: 'sheet', w: 1100, h: 688, go: step(2) },
    { name: 'good-reserve', w: 1000, h: 1800, go: async (f) => { await tab('compare')(f); await f.locator('#filter-all').click(); await f.locator('#reserve summary').click() }, clip: around('#reserve') },
    { name: 'good-ratio', w: 1000, h: 1600, go: step(4), clip: around('#table-local') },
    { name: 'step-bring', w: 1000, h: 625, go: async (f) => { await f.locator('#bring').click(); await f.locator('#bring-example').click() } },
    { name: 'step-decide', w: 1000, h: 625, go: async (f) => { await tab('compare')(f); await f.locator('[data-id="tax"] .cmp-name').click(); await f.locator('#pick-approved').click() } },
    { name: 'step-copy', w: 1000, h: 625, go: step(4) },
  ])
  await frameCover(b, out, 'due', 1000)
}
