import { frameCover, take } from './shots.mjs'

const ago = (day, n) => new Date(Date.parse(day) - n * 86_400_000).toISOString().slice(0, 10)
/** The sample lives in this year, so the days of the pasted text are moved to the last days of it. */
function recent(text, today) {
  const back = [9, 6, 2]
  return text.replace(/\d{4}-\d{2}-\d{2}/g, () => [`${today.slice(0, 4)}-01-01`, ago(today, back.shift() ?? 0)].sort()[1])
}

export async function seed(p) { await p.call('sample.load') }

export async function shoot(b, p, s, lang, out) {
  const { today, year } = await p.call('state', { project: 0 })
  const { rows } = await p.call('orders', { project: 0, year, done: false })
  const paid = rows.find((o) => o.pays > 0)
  const text = recent(p.m('demo.text'), today)

  // The pictures share one server: the model is asked each thing once, and no page leaves its tab to the next.
  const answers = new Map()
  const shared = (go) => async (f, page) => {
    await page.route('**/rpc', async (route) => {
      const body = route.request().postData(), { method } = JSON.parse(body)
      if (method === 'keep') return route.fulfill({ json: { ok: true, value: {} } })
      if (!['read', 'ask'].includes(method)) return route.continue()
      if (!answers.has(body)) answers.set(body, route.fetch({ timeout: 150_000 }).then((r) => r.json(), () => null))
      const json = await answers.get(body)
      return json ? route.fulfill({ json }) : route.abort()
    })
    await go(f, page)
  }
  const paste = async (f) => { await f.locator('#open-add').click(); await f.locator('#text').fill(text) }
  const check = async (f) => { await paste(f); await f.locator('#read').click(); await f.locator('#check').waitFor({ timeout: 150_000 }) }
  const orders = async (f) => { await f.locator('#tab-orders').click(); await f.locator(`tr[data-order="${paid.id}"]`).click(); await f.locator('#pay').waitFor() }
  const ask = async (f) => { await f.locator('#ask').fill(p.m('demo.ask')); await f.locator('#ask-go').click(); await f.locator('#answer').waitFor({ timeout: 150_000 }) }

  await take(b, p.base, lang, out, [
    { name: 'report', w: 1100, h: 688, go: (f) => f.locator('#left').waitFor() },
    { name: 'check', w: 1100, h: 688, go: shared(check) },
    { name: 'orders', w: 1100, h: 688, go: shared(orders) },
    { name: 'step-paste', w: 1000, h: 625, go: shared(paste) },
    { name: 'step-check', w: 1000, h: 625, go: shared(check) },
    { name: 'step-ask', w: 1000, h: 625, go: shared(ask) },
  ])
  await frameCover(b, out, 'report', 1000)
}
