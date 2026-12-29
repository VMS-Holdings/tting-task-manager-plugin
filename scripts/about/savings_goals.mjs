import { frameCover, take } from './shots.mjs'

const byModel = (what, { by }) => { if (by !== 'model') throw new Error(`the AI did not ${what}: ${by}`) }
/** Scrolls until the `block` edge of `locator` is 16 px from the edge of the screen. */
const bring = (locator, block = 'start') => locator.evaluate((e, to) => { e.style.scrollMarginBlock = '16px'; e.scrollIntoView({ block: to }) }, block)

export async function seed(p) { await p.call('sample.load') }

export async function shoot(b, p, s, lang, out) {
  const text = `${p.m('write.try_ring')}\n${p.m('write.try_camp')}`
  const preview = await p.call('read', { text })
  // The server keeps what it read as the draft, which would show in every picture.
  await p.call('draft.save', { text: '', preview: null })
  byModel('read the goals', preview)
  const { capacity, pool, places, goals } = await p.call('state')
  const words = p.m('replan.try')
  const replan = await p.call('replan.run', { capacity, text: words })
  byModel('move the dates', replan)
  const laptop = goals.find((g) => g.kind === 'gadget').id
  const fresh = String(Math.round((pool * 2) / 9 / 10 ** places))

  // The pictures share one server, so what a page writes stays on that page.
  const open = async (f, page) => {
    let draft = { text: '', preview: null }
    const own = {
      read: (args) => { draft = { text: args.text, preview }; return preview },
      'draft.save': (args) => { draft = args; return null },
      'replan.run': () => replan,
    }
    await page.route('**/rpc', async (route) => {
      const { method, args } = route.request().postDataJSON()
      if (own[method]) return route.fulfill({ json: { ok: true, value: own[method](args) } })
      if (method !== 'state') return route.continue()
      const { value } = await (await route.fetch()).json()
      // Without the band of the sample, which would fill the top of the cover.
      return route.fulfill({ json: { ok: true, value: { ...value, draft, sample: { goals: 0, records: 0 } } } })
    })
    await page.reload()
    await f.locator('#sum').waitFor()
  }
  const check = async (f, page) => {
    await open(f, page)
    await f.locator('#open-write').click()
    await f.locator('#text').fill(text)
    await f.locator('#read').click()
    await f.locator('#save').waitFor()
    await bring(f.locator('#text'))
  }
  const split = async (f, page) => { await open(f, page); await f.locator('#open-split').click(); await f.locator('[data-row]').first().waitFor() }
  const ask = async (f, page) => { await open(f, page); await f.locator('#open-replan').click(); await f.locator('#replan-text').fill(words) }
  await take(b, p.base, lang, out, [
    { name: 'home', w: 1100, h: 688, go: open },
    { name: 'split', w: 1100, h: 688, go: split },
    { name: 'replan', w: 1100, h: 688, go: async (f, page) => {
      await ask(f, page)
      await f.locator('#replan-run').click()
      await f.locator(`[data-plan="${laptop}"]`).waitFor()
      await bring(f.locator('[data-plan]').first(), 'center')
    } },
    { name: 'step-write', w: 1000, h: 625, go: check },
    { name: 'step-split', w: 1000, h: 625, go: async (f, page) => { await split(f, page); await f.locator('#fresh').fill(fresh); await page.waitForTimeout(600) } },
    { name: 'step-replan', w: 1000, h: 625, go: ask },
  ])
  await frameCover(b, out, 'home', 1000)
}
