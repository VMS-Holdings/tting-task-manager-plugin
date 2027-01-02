import { at, frameCover, scrollTo, take } from './shots.mjs'

export async function seed(p) {
  await p.call('sample.load')
  await p.call('finding.explain', { id: (await p.call('state')).findings[0].id })
}

/** The sample as a site of one's own, with `change` made to what the screen reads. The pictures need no BBOT. */
const own = (change, go) => async (f, page) => {
  await page.route('**/rpc', async (route) => {
    if (JSON.parse(route.request().postData()).method !== 'state') return route.continue()
    const body = await (await route.fetch()).json()
    const s = body.value
    Object.assign(s, { sample: false, engine: { version: '3.1.1' } })
    s.targets.forEach((x) => { x.sample = false })
    change?.(s)
    await route.fulfill({ json: body })
  })
  await page.reload()
  await f.locator('#tabs').waitFor()
  await go?.(f)
}
const tab = (name) => (f) => f.locator(`#tab-${name}`).click()
const fail = (s) => { s.targets[0].scans = [{ ...s.targets[0].scans[0], status: 'failed', error: 'error.unreachable' }] }
const fix = (s) => { s.findings.slice(0, 2).forEach((x) => { x.state = 'gone' }) }

export async function shoot(b, p, s, lang, out) {
  await take(b, p.base, lang, out, [
    { name: 'findings', w: 1000, h: 625, go: own() },
    { name: 'detail', w: 1000, h: 625, go: own(null, async (f) => { await f.locator('.finding > button').first().click(); await scrollTo(f.locator('.finding').first()) }) },
    { name: 'sources', w: 1000, h: 625, go: own(null, tab('sources')) },
    { name: 'good-honest', w: 560, h: 900, go: own(fail, tab('targets')), clip: (f) => f.locator('[data-level=web]').boundingBox().then((box) => ({ x: box.x - 18, y: box.y - 40, width: box.width + 36, height: (box.width + 36) / 1.6 })) },
    { name: 'step-install', w: 1000, h: 625, go: own((x) => { x.engine = { version: null } }) },
    { name: 'step-add', w: 1000, h: 625, go: own(null, async (f) => { await tab('targets')(f); await f.locator('#target').fill('shop.example'); await f.locator('#promise').check() }) },
    { name: 'step-fix', w: 1000, h: 625, go: own(fix, (f) => at(f, p.m('tab.findings')).click().then(() => f.locator('[data-state=gone]').click())) },
  ])
  await frameCover(b, out, 'findings', 960)
}
