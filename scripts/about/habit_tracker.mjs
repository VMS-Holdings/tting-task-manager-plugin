import { frameCover, take } from './shots.mjs'

const byModel = (what, by) => { if (by !== 'model') throw new Error(`the AI did not ${what}: ${by}`) }

export async function seed(p) {
  const { text } = await p.call('sample.load')
  await p.call('text.keep', { text })
  byModel('look back', (await p.call('review.run')).by)
}

/** Scrolls until the `block` edge of `locator` is 16 px from the edge of the screen. */
const bring = (locator, block = 'start') => locator.evaluate((e, to) => { e.style.scrollMarginBlock = '16px'; e.scrollIntoView({ block: to }) }, block)

export async function shoot(b, p, s, lang, out) {
  const text = p.m('sample.text')
  const answer = await p.call('read', { text })
  byModel('find the records', answer.by)
  // The pictures share one server, so the page that shows what was found gets the answer without asking for it again.
  const own = { read: answer, 'text.keep': {} }
  const write = async (f, page) => {
    await page.route('**/rpc', (route) => {
      const { method } = route.request().postDataJSON()
      return own[method] ? route.fulfill({ json: { ok: true, value: own[method] } }) : route.continue()
    })
    await f.locator('#text').fill(text)
    await bring(f.locator('#read'), 'nearest')
  }
  const found = async (f, page) => { await write(f, page); await f.locator('#read').click(); await f.locator('#save-found').waitFor() }
  const week = async (f) => { await f.locator('#tab-week').click(); await f.locator('[data-cell]').first().waitFor(); await bring(f.locator('#tab-week')) }
  const look = async (f) => { await f.locator('#tab-look').click(); await f.locator('#view [data-id]').first().waitFor(); await bring(f.locator('#tab-look')) }
  await take(b, p.base, lang, out, [
    { name: 'home', w: 1000, h: 625, go: (f) => f.locator('#view .hrow').first().waitFor() },
    { name: 'found', w: 1100, h: 688, go: async (f, page) => { await found(f, page); await bring(f.locator('#found')) } },
    { name: 'week', w: 1100, h: 688, go: week },
    { name: 'look', w: 1100, h: 688, go: look },
    { name: 'step-write', w: 1000, h: 625, go: write },
    { name: 'step-save', w: 1000, h: 625, go: async (f, page) => { await found(f, page); await bring(f.locator('#save-found'), 'end') } },
    { name: 'step-look', w: 1000, h: 625, go: async (f) => { await look(f); await bring(f.locator('#view [data-id]:has(.apply)').last(), 'center') } },
  ])
  await frameCover(b, out, 'home', 900)
}
