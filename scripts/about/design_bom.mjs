import { frameCover, take } from './shots.mjs'

export async function seed(p) { await p.call('sample.load') }

const tap = async (f, page, ...ids) => { for (const id of ids) { await f.locator(id).first().click(); await page.waitForTimeout(500) } }
/** Opens an item by its number, through the search at the top. */
const item = async (f, page, number) => {
  await f.locator('#find').fill(number)
  await f.locator('#hit-0').click()
  await page.waitForTimeout(700)
}

export async function shoot(b, p, s, lang, out) {
  const change = async (f, page) => {
    await tap(f, page, '#nav-changes')
    await f.locator('tr[data-id]').filter({ hasText: 'ECO-00003' }).locator('.link').first().click()
    await page.waitForTimeout(700)
  }
  await take(b, p.base, lang, out, [
    { name: 'home', w: 1100, h: 688 },
    { name: 'item', w: 1100, h: 688, go: (f, page) => item(f, page, '100-00002') },
    { name: 'board', w: 1100, h: 688, go: (f, page) => tap(f, page, '#nav-suppliers') },
    { name: 'step-add', w: 1000, h: 625, go: async (f, page) => { await item(f, page, '800-00002'); await tap(f, page, '#bom-import') } },
    { name: 'step-change', w: 1000, h: 625, go: change },
    { name: 'step-send', w: 1000, h: 625, go: (f, page) => tap(f, page, '#nav-suppliers', '#view-deliveries') },
  ])
  await frameCover(b, out, 'home', 1000)
}
