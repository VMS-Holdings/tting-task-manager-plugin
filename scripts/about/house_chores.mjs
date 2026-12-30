import { frameCover, take } from './shots.mjs'

export async function seed(p) { await p.call('sample.load') }

export async function shoot(b, p, s, lang, out) {
  const [room] = (await p.call('state')).rooms
  const words = { bulk: p.m('bulk.hint'), tell: p.m('tell.hint') }
  const [bulk, split, tell] = await Promise.all([p.call('bulk.read', { text: words.bulk }), p.call('split.read', { room: room.id }), p.call('tell.read', { text: words.tell })])
  const answers = { 'bulk.read': bulk, 'split.read': split, 'tell.read': tell }
  // Light and dark are two pages, so the model is asked once here and both get that answer.
  const answer = (page) => page.route('**/rpc', (route) => {
    const value = answers[route.request().postDataJSON().method]
    return value ? route.fulfill({ json: { ok: true, value } }) : route.continue()
  })
  const inside = async (f) => { await f.locator('#tab-rooms').click(); await f.locator(`[data-room="${room.id}"] .body`).click(); await f.locator('#split').waitFor() }
  const home = async (f) => { await f.locator('#tab-home').click(); await f.locator('[data-span="week"]').waitFor() }
  const write = async (f, page) => {
    await answer(page)
    await f.locator('#tab-rooms').click()
    await f.locator('#add-room').click()
    await f.locator('.fab-menu button').filter({ hasText: p.m('rooms.bulk') }).click()
    await f.locator('#bulk-text').fill(words.bulk)
    await f.locator('#bulk-read').click()
    await f.locator('#bulk-make').waitFor()
  }
  // Everyone's day, only on this page: the server keeps showing one person's.
  const together = (page) => page.route('**/rpc', async (route) => {
    const { method } = route.request().postDataJSON()
    if (method === 'view.set') return route.fulfill({ json: { ok: true, value: {} } })
    if (method !== 'state') return route.continue()
    const got = await (await route.fetch()).json()
    got.value.view.all = true
    return route.fulfill({ json: got })
  })
  await take(b, p.base, lang, out, [
    { name: 'day', w: 1080, h: 675, go: (f) => f.locator('[data-task]').first().waitFor() },
    { name: 'together', w: 1080, h: 675, go: async (f, page) => { await together(page); await f.locator('#all').click(); await f.locator('#all[aria-pressed="true"]').waitFor() } },
    { name: 'rooms', w: 1080, h: 675, go: inside },
    { name: 'house', w: 1080, h: 675, go: home },
    { name: 'good-week', w: 1000, h: 625, go: async (f) => { await f.locator('#amounts').click(); await f.locator('#layers [role=dialog]').waitFor() } },
    { name: 'good-fair', w: 1000, h: 625, go: async (f, page) => { await answer(page); await inside(f); await f.locator('#split').click(); await f.locator('#split-go').click(); await f.locator('#split-apply').waitFor() } },
    { name: 'good-kids', w: 1000, h: 625, go: async (f) => { await home(f); await f.locator('#go-review').click(); await f.locator('[data-record] .yes').first().waitFor() } },
    { name: 'step-write', w: 1000, h: 625, go: write },
    { name: 'step-done', w: 1000, h: 625, go: async (f) => { await f.locator('[data-task] .body').first().click(); await f.locator('.acts .done').waitFor() } },
    { name: 'step-tell', w: 1000, h: 625, go: async (f, page) => { await answer(page); await f.locator('#tell-text').fill(words.tell); await f.locator('#tell-send').click(); await f.locator('#tell-apply').waitFor() } },
  ])
  await frameCover(b, out, 'together', 864)
}
