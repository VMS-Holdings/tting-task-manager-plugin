import { frameCover, take } from './shots.mjs'

const NOW = Date.parse('2026-12-29T18:00:00+09:00')

/** The ideas by the model are kept for the pictures. */
export async function seed(p) {
  await p.call('clock.set', { now: NOW })
  await p.call('sample.load')
  const { refs } = await p.call('state')
  await p.call('ideas.draft', { ref_id: refs.find((r) => r.hit && !r.ideas).id })
}

/** Scrolls until the `block` edge of `locator` is 16 px from the edge of the screen. */
const bring = (locator, block = 'start') => locator.evaluate((e, to) => { e.style.scrollMarginBlock = '16px'; e.scrollIntoView({ block: to }) }, block)

export async function shoot(b, p, s, lang, out) {
  await p.call('clock.set', { now: NOW })
  const kept = await p.call('state')
  const made = (i) => i.suggested
  // Without the band of the sample, which would fill the top of the cover.
  const state = { ...kept, sample: 0 }
  const read = await p.call('ref.read', { text: s.note })
  if (read.by !== 'model') throw new Error('the AI did not read the note')
  const base = kept.reels.find((r) => r.id === kept.winners[0])
  const options = await p.call('version.suggest', { reel_id: base.id, part: 'hook' })

  // The pictures share one server, so what a page shows is answered here.
  const open = (tab, ideas = kept.ideas.filter((i) => !made(i))) => async (f, page) => {
    const own = { state: { ...state, ideas }, 'ref.read': read, 'version.suggest': options }
    await page.route('**/rpc', (route) => {
      const { method } = route.request().postDataJSON()
      return own[method] ? route.fulfill({ json: { ok: true, value: own[method] } }) : route.continue()
    })
    await page.reload()
    await f.locator('#tab-' + tab).click()
  }
  const at = (tab, ideas) => async (f, page) => { await open(tab, ideas)(f, page); await bring(f.locator('#tabs')) }
  await take(b, p.base, lang, out, [
    { name: 'home', w: 1280, h: 800, go: open('wins') },
    { name: 'ideas', w: 1100, h: 688, go: at('ideas') },
    { name: 'trials', w: 1100, h: 688, go: at('trials') },
    { name: 'step-write', w: 1000, h: 625, go: async (f, page) => { await at('refs')(f, page); await f.locator('#text').fill(s.note); await f.locator('#read').click(); await f.locator('#f-hook').waitFor() } },
    { name: 'step-ideas', w: 1000, h: 625, go: at('ideas', kept.ideas) },
    { name: 'step-version', w: 1000, h: 625, go: async (f, page) => { await at('trials')(f, page); await f.locator('#new-version').click(); await f.locator('#suggest').click(); await f.locator('[data-option="1"]').click() } },
  ])
  await frameCover(b, out, 'home', 1000)
}
