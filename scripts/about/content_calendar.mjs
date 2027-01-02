import { frameCover, take } from './shots.mjs'

export async function seed(p) { await p.call('sample.load') }

export async function shoot(b, p, s, lang, out) {
  const { posts, channels } = await p.call('state')
  const due = posts.find((x) => x.due), draft = posts.find((x) => x.status === 'draft' && x.channels.length > 1)
  const filled = await p.call('ai.fill', { weeks: 2, channels: channels.map((x) => x.id) })
  // The pictures share one server: no page may leave its view to the next one, and the plan is asked for once.
  const alone = (page) => page.route('**/rpc', (route) => {
    const { method } = route.request().postDataJSON()
    if (!['settings.set', 'ai.fill'].includes(method)) return route.continue()
    return route.fulfill({ json: { ok: true, value: method === 'ai.fill' ? filled : {} } })
  })
  const month = async (f, page) => { await alone(page); await f.locator('[data-post]').first().waitFor() }
  const ideas = async (f, page) => { await alone(page); await f.locator('#go-plan').click(); await f.locator('[data-idea]').first().waitFor() }
  const card = async (f, page, id) => { await month(f, page); await f.locator(`[data-post="${id}"]`).first().click(); await f.locator('.pop.view').waitFor() }
  const small = { w: 1000, h: 625 }, wide = { w: 1100, h: 688 }
  await take(b, p.base, lang, out, [
    { name: 'calendar', ...wide, go: month },
    { name: 'compose', ...wide, go: async (f, page) => { await card(f, page, draft.id); await f.locator('.pop.view #edit-post').click(); await f.locator('#compose #text').waitFor() } },
    { name: 'ideas', ...wide, go: ideas },
    { name: 'good-many', ...small, go: async (f, page) => { await month(f, page); await f.locator('[data-v=board]').click() } },
    { name: 'good-gap', ...small, go: async (f, page) => { await month(f, page); await f.locator(`[data-channel="${due.channels[0]}"]`).click(); await f.locator('[data-tab=queue]').waitFor() } },
    { name: 'good-notes', ...small, go: async (f, page) => { await ideas(f, page); await f.locator('[data-v=gallery]').click() } },
    { name: 'step-ideas', ...small, go: async (f, page) => { await ideas(f, page); await f.locator('#make-ideas').click(); await f.locator('#ideas-what').fill(p.m('ideas.what_ph')); await f.locator('#ideas-whom').fill(p.m('ideas.whom_ph')) } },
    { name: 'step-fill', ...small, go: async (f, page) => { await month(f, page); await f.locator('#fill').click(); await f.locator('#fill-go').click(); await f.locator('#fill-save').waitFor() } },
    { name: 'step-post', ...small, go: (f, page) => card(f, page, due.id) },
  ])
  await frameCover(b, out, 'calendar', 1000)
}
