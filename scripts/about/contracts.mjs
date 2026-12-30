import { frameCover, take } from './shots.mjs'

export async function seed(p) { await p.call('sample.load') }

export async function shoot(b, p, s, lang, out) {
  const home = await p.call('home')
  const { rows: [wait] } = await p.call('contracts.list', { state: 'wait', page: 1, size: 20, sort: [] })
  const amount = (f) => f.locator('[data-field="amount"]').first()
  const open = (id, menu = '#nav-list') => async (f, page) => {
    await f.locator(menu).click()
    await f.locator(`[data-contract="${id}"]`).first().click()
    await amount(f).click()
    // The sheet moves to the words behind the value.
    await page.waitForTimeout(900)
  }
  const issue = async (f, page) => {
    await f.locator('#open-sample-review').click()
    await f.locator('[data-issue]').first().click()
    await f.locator('#issue-ok').waitFor()
    await page.waitForTimeout(900)
  }
  await take(b, p.base, lang, out, [
    { name: 'home', w: 1100, h: 688 },
    { name: 'detail', w: 1100, h: 688, go: open(home.soon[0].id) },
    { name: 'review', w: 1100, h: 688, go: issue },
    { name: 'step-add', w: 1000, h: 625, go: async (f) => { await f.locator('#new').click() } },
    { name: 'step-check', w: 1000, h: 625, go: open(wait.id, '#nav-wait') },
    { name: 'step-renew', w: 1000, h: 625, go: async (f) => { await f.locator('#nav-renew').click(); await f.locator('[data-work]').first().click(); await f.locator('#settle').waitFor() } },
  ])
  await frameCover(b, out, 'home', 912)
}
