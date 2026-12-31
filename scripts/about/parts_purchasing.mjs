import { frameCover, take } from './shots.mjs'

export async function seed(p) { await p.call('sample.load') }

export async function shoot(b, p, s, lang, out) {
  const { rows } = await p.call('quotes.list', {})
  const quote = [...rows].sort((a, b) => (b.asked?.answered ?? 0) - (a.asked?.answered ?? 0))[0]
  const needs = await Promise.all((await p.call('frame', {})).ships.map(async ({ id }) => ({ id, n: (await p.call('stock.needs', { ship: id })).rows.filter((r) => r.fill > 0).length })))
  const ship = needs.sort((a, b) => b.n - a.n)[0].id

  const home = async (f) => { await f.locator('[data-todo]').first().waitFor() }
  const stock = async (f) => {
    await f.locator('#nav-stock').click()
    await f.locator('#main [data-id]').first().waitFor()
  }
  // Nothing below saves: the pictures share one server.
  const need = async (f) => {
    await stock(f)
    await f.locator('#ship').selectOption(String(ship))
    await f.locator('#needs').click()
    await f.locator('#needs-go').waitFor()
  }
  const compare = async (f) => {
    await f.locator('#nav-quotes').click()
    await f.locator(`#main [data-id="${quote.id}"]`).first().click()
    await f.locator('#to-compare').click()
    await f.locator('#cheapest').click()
    await f.locator('#make-orders:not([disabled])').waitFor()
  }
  const order = async (f) => {
    await compare(f)
    await f.locator('#make-orders').click()
    await f.locator('#orders-go').waitFor()
  }
  await take(b, p.base, lang, out, [
    { name: 'home', w: 1100, h: 688, go: home },
    { name: 'compare', w: 1100, h: 688, go: compare },
    { name: 'stock', w: 1100, h: 688, go: stock },
    { name: 'step-needs', w: 1000, h: 625, go: need },
    { name: 'step-compare', w: 1000, h: 625, go: compare },
    { name: 'step-order', w: 1000, h: 625, go: order },
  ])
  await frameCover(b, out, 'home', 1000)
}
