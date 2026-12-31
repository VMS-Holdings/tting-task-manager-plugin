import { frameCover, take } from './shots.mjs'

export async function seed(p) { await p.call('sample.load') }

export async function shoot(b, p, s, lang, out) {
  const { rows: orders } = await p.call('orders.list', { states: ['draft'], limit: 10 })
  const { rows: receipts } = await p.call('receipts.list', { show: 'open', limit: 10 })
  const draft = orders.at(-1), receipt = receipts.at(-1)
  const { receipt: { lines: [first] } } = await p.call('receipts.get', { id: receipt.id })

  // In a narrow window the tabs stand in a menu.
  const tab = async (f, name) => {
    const one = f.locator(`#tab-${name}`)
    if (!await one.isVisible()) await f.locator('#tab-pick').click()
    await f.locator(`#tab-${name}:visible`).click()
  }
  const opened = (kind, id) => async (f) => { await tab(f, kind); await f.locator(`#page [data-id="${id}"] .open, #page button[data-id="${id}"]`).first().click() }
  const need = async (f) => { await tab(f, 'need'); await f.locator('#order-all').waitFor() }
  const order = async (f) => { await opened('orders', draft.id)(f); await f.locator('#order-next').waitFor() }
  const catalog = async (f) => { await order(f); await f.locator('#open-catalog').click(); await f.locator('#suggest-days').fill('45'); await f.locator('#suggest-days').press('Tab'); await f.locator('#add-all:enabled').waitFor() }
  // It stops at the question about the rest: nothing is saved, so every picture shows the same stock.
  const less = async (f) => {
    await opened('receipts', receipt.id)(f)
    await f.locator('input[data-qty]').first().fill(new Intl.NumberFormat(lang).format(Math.max(1, Math.floor(first.due_qty / 2000))))
    await f.locator('input[data-qty]').first().press('Tab')
    await f.locator('#receipt-done').click()
    await f.locator('#rest-later').waitFor()
  }
  const owed = async (f) => { await tab(f, 'owed'); await f.locator('#owed-day').waitFor() }

  await take(b, p.base, lang, out, [
    { name: 'home', w: 1200, h: 750 },
    { name: 'catalog', w: 1200, h: 750, go: catalog },
    { name: 'owed', w: 1200, h: 750, go: owed },
    { name: 'good-less', w: 1000, h: 625, go: less },
    { name: 'good-items', w: 1000, h: 625, go: async (f) => { await tab(f, 'items'); await f.locator('#page [data-id]').first().waitFor() } },
    { name: 'step-need', w: 1000, h: 625, go: need },
    { name: 'step-order', w: 1000, h: 625, go: order },
    { name: 'step-receive', w: 1000, h: 625, go: less },
    { name: 'step-owed', w: 1000, h: 625, go: owed },
  ])
  await frameCover(b, out, 'home', 1000)
}
