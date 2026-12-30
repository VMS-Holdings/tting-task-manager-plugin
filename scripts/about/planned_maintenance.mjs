import { frameCover, take } from './shots.mjs'

export async function seed(p) { await p.call('sample.load') }

/** Lets `change` rewrite what one method of the plugin answers on this page. */
const answer = (page, method, change) => page.route('**/rpc', async (route) => {
  if (route.request().postDataJSON().method !== method) return route.fallback()
  return route.fulfill({ json: { ok: true, value: await change(route) } })
})
const ready = async (f) => { await f.locator('#view').waitFor(); await f.locator('.loading').first().waitFor({ state: 'hidden' }) }
const click = (f, ...where) => where.reduce((before, w) => before.then(() => f.locator(w).first().click()).then(() => ready(f)), Promise.resolve())

export async function shoot(b, p, s, lang, out) {
  // Read once: every picture of the log shows the same answer.
  let log
  const readLog = async (route) => (log ??= (await (await route.fetch({ timeout: 120_000 })).json()).value)
  // The sample is already in, so the first screen is shown by hiding its ships from this page.
  const first = async (f, page) => {
    await answer(page, 'state', async (route) => ({ ...(await (await route.fetch()).json()).value, vessels: [], sample: false, view: null }))
    await page.reload()
    await f.locator('#load-sample').waitFor()
  }
  const def = (tab, which = '') => async (f) => { await click(f, '#tab-fleet', `article.def${which} .name`); await f.locator('#def').waitFor(); await click(f, `#def-${tab}`) }
  await take(b, p.base, lang, out, [
    { name: 'home', w: 1100, h: 688, go: (f) => click(f, '#tab-status', '#subs-now') },
    { name: 'parts', w: 1100, h: 688, go: async (f) => { await click(f, '#tab-vessels', '.fleet.list tbody tr', '#subs-parts'); await f.locator('.node[data-part] .line').nth(1).click(); await ready(f) } },
    { name: 'year', w: 1100, h: 688, go: async (f) => { await click(f, '#tab-status', '#subs-year'); await f.locator('#year').selectOption(String(new Date().getFullYear() + 1)); await ready(f) } },
    { name: 'good-fleet', w: 1000, h: 625, go: def('apply') },
    { name: 'good-move', w: 1000, h: 625, go: async (f) => { await click(f, '#tab-status', '#subs-now', '#card-moves .slip'); await f.locator('#card-moves').evaluate((e) => e.scrollIntoView({ inline: 'center' })) } },
    { name: 'step-start', w: 1000, h: 625, go: first },
    { name: 'step-cycle', w: 1000, h: 625, go: def('cycle', ':has(.pill.blue + .pill.blue)') },
    { name: 'step-log', w: 1000, h: 625, go: async (f, page) => { await answer(page, 'read.log', readLog); await click(f, '#open-log', '#log-example', '#log-read'); await f.locator('#log-save').waitFor({ timeout: 120_000 }) } },
  ])
  await frameCover(b, out, 'home', 1000)
}
