import { frameCover, take } from './shots.mjs'

export async function seed(p) {
  await p.call('sample.load')
  await p.call('care.think', {})
}

export async function shoot(b, p, s, lang, out) {
  const text = p.m('home.example')
  const read = await p.call('ai.read', { text, kind: 'quote' })
  const late = (await p.call('docs.list', { kind: 'invoice', filter: 'overdue', sort: 'due', dir: 'desc', offset: 0 })).rows[0]
  // The pictures share one server, so the page gets the answer without asking for it again.
  const answer = (page) => page.route('**/rpc', (route) => (route.request().postDataJSON().method === 'ai.read' ? route.fulfill({ json: { ok: true, value: read } }) : route.continue()))
  // The name of a menu item shows while the pointer is on it.
  const away = (page) => page.mouse.move(600, 20)
  const ask = async (f) => { await f.locator('#ask').click(); await f.locator('#ask').fill(text) }
  const open = async (f) => { await f.locator('#nav-invoice').click(); await f.locator(`[data-doc="${late.id}"]`).first().click(); await f.locator('[data-act=edit]').first().waitFor() }
  await take(b, p.base, lang, out, [
    { name: 'home', w: 1100, h: 688 },
    { name: 'invoice', w: 1280, h: 800, go: async (f, page) => { await open(f); await away(page) } },
    { name: 'aging', w: 1100, h: 688, go: async (f, page) => { await f.locator('#nav-aging').click(); await f.locator('[data-tab=invoices]').waitFor(); await away(page) } },
    { name: 'step-ask', w: 1000, h: 625, go: ask },
    { name: 'step-form', w: 1000, h: 625, go: async (f, page) => { await answer(page); await ask(f); await f.locator('#ask-quote').click(); await f.locator('#form').waitFor() } },
    { name: 'step-remind', w: 1000, h: 625, go: async (f) => { await open(f); await f.locator('[data-next=remind]').click(); await f.locator('#mail-open').waitFor() } },
  ])
  await frameCover(b, out, 'home', 1000)
}
