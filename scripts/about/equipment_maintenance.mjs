import { frameCover, take } from './shots.mjs'

export async function seed(p) { await p.call('sample.load') }

/** Opens a screen, and one of its lines by its number in the list. */
const at = (view, line = 0) => async (f) => {
  await f.locator(`#nav-${view}`).click()
  await f.locator('#list .row .open').nth(line).click()
  await f.locator('#detail .dhead').waitFor()
}

export async function shoot(b, p, s, lang, out) {
  const state = await p.call('state')
  const pending = state.requests.filter((r) => r.status === 'pending')
  const belt = state.parts.find((x) => x.risk === 'high') ?? state.parts.find((x) => x.risk === 'top')
  const open = (view, kind, id) => async (f) => {
    await f.locator(`#nav-${view}`).click()
    await f.locator(`#row-${kind}-${id} .open`).click()
    await f.locator('#detail .dhead').waitFor()
  }
  const first = open('requests', 'request', pending[0].id)
  const doing = state.works.find((w) => w.status === 'doing') ?? state.works.find((w) => w.status === 'open')
  await take(b, p.base, lang, out, [
    { name: 'home', w: 1240, h: 775, go: first },
    { name: 'forecast', w: 1240, h: 775, go: async (f, page) => { await open('parts', 'part', belt.id)(f, page); await f.locator('#forecast').click(); await f.locator('.dates').waitFor(); await page.waitForTimeout(500) } },
    { name: 'alert', w: 1240, h: 775, go: async (f, page) => { await at('alerts')(f, page); await f.locator('#detail .chart svg').first().waitFor(); await page.waitForTimeout(500) } },
    { name: 'step-tell', w: 1000, h: 625, go: async (f) => { await f.locator('#nav-requests').click(); await f.locator('#new').click(); await f.locator('#tell').fill(`${pending[0].title}. ${pending[0].about}`) } },
    { name: 'step-approve', w: 1000, h: 625, go: async (f) => { await first(f); await f.locator('#approve').click(); await f.locator('#save').waitFor() } },
    { name: 'step-finish', w: 1000, h: 625, go: async (f) => { await open('work', 'work', doing.id)(f); await f.locator('#status-done').click(); await f.locator('#finish').waitFor() } },
  ])
  await frameCover(b, out, 'home', 1000)
}
