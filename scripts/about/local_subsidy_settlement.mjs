import { frameCover, take } from './shots.mjs'

export async function seed(p) {
  const { project } = await p.call('sample.load')
  await p.call('suggest', { project })
}

export async function shoot(b, p, s, lang, out) {
  const { projects } = await p.call('state', {})
  const { id: project, year } = projects.find((x) => x.sample)
  const { rows } = await p.call('lines', { project, show: 'all' })
  const state = await p.call('state', { project })
  // Found by amount: the words of a line differ by language.
  const booked = rows.find((r) => r.out === 2_900_000).key
  const loose = rows.find((r) => r.out === 30_000).key
  const publicity = String(state.project.categories[3].id)
  // Made-up rows that follow the sample's last balance.
  const table = ['거래일\t적요\t출금\t입금\t잔액',
    `${year}-09-25\t수료식 꽃\t45,000\t\t2,020,230`,
    `${year}-09-28\t공방 청소 용품\t32,500\t\t1,987,730`,
    `${year}-09-30\t결산이자\t\t1,430\t1,989,160`].join('\n')

  // The pictures share one server, so each one goes to its own tab.
  const tab = async (f, page, name) => { await f.locator(`#tab-${name}`).click(); await page.waitForTimeout(600) }
  const line = async (f, page, key) => { await tab(f, page, 'bank'); await f.locator(`#rows [data-id="${key}"] .open`).click(); await f.locator('#side').waitFor() }
  const paste = async (f, page) => {
    await tab(f, page, 'bank')
    await f.locator('#import').click()
    await f.locator('#paste').fill(table)
    await f.locator('#import-read').click()
    await f.locator('#dialog-ok').waitFor()
  }
  const book = async (f, page) => {
    await line(f, page, loose)
    if (!await f.locator('#category').isVisible()) await f.locator('#kind').selectOption('spend')
    await f.locator('#category').selectOption(publicity)
    await f.locator('#by-rate').click()
  }

  await take(b, p.base, lang, out, [
    { name: 'review', w: 1100, h: 688, go: (f, page) => tab(f, page, 'review') },
    { name: 'bank', w: 1100, h: 688, go: (f, page) => line(f, page, booked) },
    { name: 'report', w: 1100, h: 688, go: async (f, page) => { await tab(f, page, 'report'); await f.locator('#form-legal').click() } },
    { name: 'step-import', w: 1000, h: 625, go: paste },
    { name: 'step-book', w: 1000, h: 625, go: book },
    { name: 'step-form', w: 1000, h: 625, go: async (f, page) => { await tab(f, page, 'report'); await f.locator('#form-funds').click() } },
  ])
  await frameCover(b, out, 'review', 1000)
}
