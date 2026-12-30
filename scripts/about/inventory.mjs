import { frameCover, take } from './shots.mjs'

export async function seed(p) { await p.call('sample.load') }

export async function shoot(b, p, s, lang, out) {
  const names = p.m('sample.items').split('|')
  const { items } = await p.call('state')
  const [first, , , , , , , , added] = names.map((name) => items.find((i) => i.name === name))
  const nav = (f, name) => f.locator(`[data-nav=${name}]`).click()
  const paste = async (f) => {
    await nav(f, 'in')
    await f.locator('#read-text').click()
    await f.locator('#read-example').click()
  }
  // The pictures share one server, so the model reads the text once for all of them.
  let answer
  const read = async (f, page) => {
    await page.route('**/rpc', async (route) => {
      const { method, args } = route.request().postDataJSON()
      if (method !== 'read.text' || !args.ai) return route.continue()
      answer ??= p.call('read.text', args).catch((e) => ({ failed: e.message }))
      return route.fulfill({ json: { ok: true, value: await answer } })
    })
    await paste(f)
    const done = page.waitForResponse((r) => r.url().endsWith('/rpc') && r.request().postDataJSON().method === 'read.text' && r.request().postDataJSON().args.ai, { timeout: 120_000 })
    await Promise.all([done, f.locator('#read-go').click()])
    const { by, failed } = await answer
    if (by !== 'model') throw new Error(`the model did not read the text: ${failed ?? by}`)
    await f.locator('[data-row="0"]').waitFor()
  }
  const add = async (f) => {
    await f.locator('#add-item').click()
    for (const [id, value] of [['name', added.name], ['sku', added.sku], ['buy', added.buy], ['sell', added.sell], ['safety', added.safety], ['initial', added.stock]]) await f.locator(`#f-${id}`).fill(String(value))
  }
  await take(b, p.base, lang, out, [
    { name: 'home', w: 1280, h: 800, go: (f) => f.locator(`[data-item="${first.id}"]`).click() },
    { name: 'read', w: 1100, h: 688, go: read },
    { name: 'low', w: 1100, h: 688, go: (f) => nav(f, 'low') },
    { name: 'step-add', w: 1000, h: 625, go: add },
    { name: 'step-read', w: 1000, h: 625, go: paste },
    { name: 'step-low', w: 1000, h: 625, go: async (f) => { await nav(f, 'low'); await f.locator('#set-safety').click(); await f.locator(`[data-safety="${first.id}"]`).waitFor() } },
  ])
  await frameCover(b, out, 'home', 1000)
}
