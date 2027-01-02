import { frameCover, take } from './shots.mjs'

const NUMBER = 'BR-1042'

export async function seed(p) { await p.call('sample.load') }

const open = async (f) => {
  const item = f.locator('#part-list [data-id]').filter({ hasText: NUMBER }).first()
  await item.or(f.locator('#to-cost')).filter({ visible: true }).first().waitFor()
  if (await item.isVisible()) await item.click()
  await f.locator('#to-cost').waitFor()
}
const drawing = async (f) => { await open(f); await f.locator('#sheet .band').first().waitFor() }
const finding = async (f) => {
  await open(f)
  await tight(f)
}
/** The band of the tight tolerance, or the first one. */
const tight = async (f) => {
  await f.locator('#sheet .band').first().waitFor()
  const band = f.locator('#sheet .band[aria-label*="0.01"]')
  await (await band.count() ? band : f.locator('#sheet .band')).first().click()
}
const cost = async (f) => { await open(f); await f.locator('#to-cost').click() }
const draft = async (f) => {
  await cost(f)
  await f.locator('#draft').click()
  await f.locator('#draft-use').waitFor()
  await f.locator('[aria-busy="true"]').first().waitFor({ state: 'detached', timeout: 90_000 })
}
const similar = async (f) => {
  await cost(f)
  await f.locator('#similar').click()
  await f.locator('#cards [data-id]').first().click()
}

export async function shoot(b, p, s, lang, out) {
  // Pictures and video share one server, and each begins with a part that has no cost yet.
  await p.call('sample.clear')
  const { part } = await p.call('sample.load')
  const step = { w: 1100, h: 688 }
  if (b.record) return take(b, p.base, lang, out, [
    { name: 'step-found', ...step, go: finding },
    { name: 'step-draft', ...step, go: async (f) => { await draft(f); await f.locator('#draft-use').click(); await f.locator('#margin').waitFor() } },
    { name: 'step-price', ...step, go: async (f) => { await cost(f); await f.locator('#margin').fill('25') } },
  ])
  await take(b, p.base, lang, out, [
    { name: 'home', w: 1280, h: 800, go: drawing },
    { name: 'step-found', ...step, go: finding },
    { name: 'step-draft', ...step, go: draft },
  ])
  const { draft: made } = await p.call('draft', { part })
  await p.call('draft.use', { part, stamp: made.stamp, keys: made.lines.filter((l) => l.on).map((l) => l.key) })
  await p.call('price.margin', { part, bp: 2500 })
  const price = async (f) => { await cost(f); await f.locator('#margin').scrollIntoViewIfNeeded() }
  await take(b, p.base, lang, out, [
    { name: 'cost', w: 1280, h: 800, go: cost },
    { name: 'similar', w: 1280, h: 800, go: similar },
    { name: 'step-price', ...step, go: price },
  ])
  await frameCover(b, out, 'home', 1000)
}
