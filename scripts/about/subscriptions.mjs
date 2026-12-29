import { frameCover, take } from './shots.mjs'

const TODAY = '2026-12-29'
const byModel = (what, by) => { if (by !== 'model') throw new Error(`the AI did not ${what}: ${by}`) }

/** Asks the model for both answers. The draft and the review keep them for the pictures. */
export async function seed(p) {
  await p.call('clock.set', { today: TODAY })
  const { text } = await p.call('sample.text')
  // Before the sample is loaded: after it, every row found would be one that is there already.
  const { preview } = await p.call('find', { text })
  byModel('find the subscriptions', preview?.by)
  await p.call('sample.load')
  await p.call('draft.save', { text, preview })
  await p.call('review.run')
  byModel('look for what to cancel', (await p.call('state')).review.by)
}

/** Scrolls until the `block` edge of `locator` is 16 px from the edge of the screen. */
const bring = (locator, block = 'start') => locator.evaluate((e, to) => { e.style.scrollMarginBlock = '16px'; e.scrollIntoView({ block: to }) }, block)

export async function shoot(b, p, s, lang, out) {
  await p.call('clock.set', { today: TODAY })
  const kept = await p.call('state')
  const { text, preview } = kept.draft
  // Without the band and the marks of the sample, which would fill the top of the cover.
  const state = { ...kept, sample: 0, subs: kept.subs.map((x) => ({ ...x, sample: false })) }

  // The pictures share one server, so what a page writes stays on that page.
  const open = async (f, page) => {
    let draft = { text: '', preview: null, finding: false }
    const own = {
      state: () => ({ ...state, draft }),
      find: (args) => { draft = { text: args.text, preview, finding: false }; return { preview } },
      'draft.save': (args) => { draft = { text: args.text ?? '', preview: args.preview ?? null, finding: false }; return null },
      'review.run': () => ({}),
    }
    await page.route('**/rpc', (route) => {
      const { method, args } = route.request().postDataJSON()
      return own[method] ? route.fulfill({ json: { ok: true, value: own[method](args) } }) : route.continue()
    })
    await page.reload()
    await f.locator('#top').waitFor()
  }
  const write = async (f, page) => {
    await open(f, page)
    await f.locator('#open-box').click()
    await f.locator('#text').fill(text)
    await f.locator('#text').evaluate((e) => { e.scrollTop = 0 })
    await bring(f.locator('#find'), 'nearest')
  }
  const check = async (f, page) => { await write(f, page); await f.locator('#find').click(); await f.locator('#save').waitFor() }
  const review = async (f, page) => { await open(f, page); await f.locator('#tab-review').click(); await f.locator('.look[data-card="0"]').waitFor() }
  await take(b, p.base, lang, out, [
    { name: 'home', w: 1280, h: 800, go: open },
    { name: 'check', w: 1100, h: 688, go: async (f, page) => { await check(f, page); await bring(f.locator('#preview')) } },
    { name: 'review', w: 1100, h: 688, go: async (f, page) => { await review(f, page); await bring(f.locator('#tab-review')) } },
    { name: 'step-write', w: 1000, h: 625, go: write },
    { name: 'step-save', w: 1000, h: 625, go: async (f, page) => { await check(f, page); await bring(f.locator('#save'), 'end') } },
    { name: 'step-review', w: 1000, h: 625, go: async (f, page) => { await review(f, page); await bring(f.locator('.look[data-card="0"]')) } },
  ])
  await frameCover(b, out, 'home', 1000)
}
