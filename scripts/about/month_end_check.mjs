import { frameCover, take } from './shots.mjs'

export async function seed(p) { await p.call('sample.load') }

export async function shoot(b, p, s, lang, out) {
  const { orgs } = await p.call('state', { org: 0 })
  const org = orgs.find((o) => o.name === p.m('sample.org_a')) ?? orgs[0]
  // The server keeps the organization of the last `state`, so every page opens on this one.
  const { month, issues } = await p.call('state', { org: org.id })
  const key = (group) => issues.find((i) => i.group === group).key

  const names = p.m('sample.names').split('|')
  const statement = [
    ['date', 'payer', 'memo', 'in', 'balance'].map((c) => p.m(`field.${c}`)),
    [`${month}-22`, names[0], p.m('sample.memo_plain'), '50,000', '12,700,000'],
    [`${month}-23`, names[2], p.m('sample.memo_plain'), '30,000', '12,730,000'],
  ].map((row) => row.join('\t')).join('\n')

  const settled = async (f, page) => {
    await page.waitForTimeout(400)
    await f.locator('.spin').first().waitFor({ state: 'hidden', timeout: 120_000 })
  }
  const share = async (f, page) => {
    await f.locator(`#list [data-id="${key('shares')}"]`).click()
    await f.locator('#do-link').waitFor()
    await settled(f, page)
  }
  const spend = async (f, page) => {
    await f.locator(`#list [data-id="${key('spending')}"]`).click()
    await f.locator('#detail [data-share] input').first().waitFor()
    await settled(f, page)
  }
  const close = async (f) => {
    await f.locator('#tab-close').click()
    await f.locator('#figures [data-id="shares_in"]').waitFor()
  }
  const bring = async (f, page) => {
    await f.locator('#import').click()
    await f.locator('#paste').fill(statement)
    await f.locator('#import-next').click()
    await f.locator('#import-save').waitFor({ timeout: 120_000 })
    await settled(f, page)
  }

  // Nothing here saves: the pictures share one server. The video points at the button a step's title names.
  await take(b, p.base, lang, out, [
    { name: 'share', w: 1100, h: 688, go: share },
    { name: 'spend', w: 1100, h: 688, go: spend },
    { name: 'close', w: 1100, h: 688, go: close },
    { name: 'step-import', w: 1000, h: 625, go: bring },
    { name: 'step-link', w: 1000, h: 625, go: share },
    { name: 'step-close', w: 1000, h: 625, go: close },
  ])
  await frameCover(b, out, 'share', 1000)
}
