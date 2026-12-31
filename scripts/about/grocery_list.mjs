import { readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { frameCover, take } from './shots.mjs'

const keptFile = (p) => join(p.data, 'about-sorted.json')

/** Sorts the sample note with the model. Putting it on the list empties the note, so the state before that is kept in a file for the pictures. */
export async function seed(p) {
  const { memo } = await p.call('sample.load')
  const { preview } = await p.call('sort', { text: memo, req: 'about' })
  if (preview?.by !== 'model') throw new Error(`the AI did not sort the note: ${preview?.by}`)
  writeFileSync(keptFile(p), JSON.stringify(await p.call('state')))
  const put = await p.call('preview.put', { preview })
  if (put.bad) throw new Error(`the sorted note was not put on the list: ${JSON.stringify(put.bad)}`)
}

/** Scrolls until the `block` edge of `locator` is `off` px from the edge of the screen. */
const bring = (locator, block = 'start', off = 16) => locator.evaluate((e, [to, px]) => { e.style.scrollMarginBlock = `${px}px`; e.scrollIntoView({ block: to }) }, [block, off])

export async function shoot(b, p, s, lang, out) {
  // Without the band of the sample, which would fill the top of the cover.
  const sorted = { ...JSON.parse(readFileSync(keptFile(p), 'utf8')), sample: 0 }
  const listed = { ...await p.call('state'), sample: 0 }
  const noted = { ...sorted, draft: { text: sorted.draft.text, preview: null } }

  // The pictures share one server, so what a page changes stays on that page.
  const open = (from) => async (f, page) => {
    let state = from
    const own = {
      state: () => state,
      rev: () => ({ rev: state.rev, today: state.today }),
      'draft.save': () => ({}),
      'preview.save': ({ preview }) => ({ preview }),
      buy: ({ ids }) => {
        const got = state.to_buy.filter((x) => ids.includes(x.id))
        const bought = got.map((x) => ({ ...x, on: state.today, times: 1 }))
        state = { ...state, rev: state.rev + 1, to_buy: state.to_buy.filter((x) => !ids.includes(x.id)), bought: [...bought, ...state.bought].slice(0, 30) }
        return { n: got.length, name: got[0]?.name, undo: 'about' }
      },
    }
    await page.route('**/rpc', (route) => {
      const { method, args } = route.request().postDataJSON()
      return own[method] ? route.fulfill({ json: { ok: true, value: own[method](args ?? {}) } }) : route.continue()
    })
    await page.reload()
    await f.locator('#text').waitFor()
    await page.waitForTimeout(800)
  }
  const check = async (f, page) => { await open(sorted)(f, page); await f.locator('#preview [data-id] .name').first().waitFor() }
  const shop = async (f, page) => {
    await open(listed)(f, page)
    for (let i = 0; i < 2; i++) {
      await f.locator('#list [data-id] .done').first().click()
      await page.waitForTimeout(600)
    }
    await bring(f.locator('#list'), 'start', 72)
  }
  await take(b, p.base, lang, out, [
    { name: 'home', w: 1080, h: 720, go: open(listed) },
    { name: 'check', w: 1100, h: 688, go: async (f, page) => { await check(f, page); await bring(f.locator('#preview')) } },
    { name: 'due', w: 1000, h: 625, go: async (f, page) => { await open(listed)(f, page); await f.locator('#due [data-id]').first().waitFor(); await bring(f.locator('#due')) } },
    { name: 'step-write', w: 1000, h: 625, go: open(noted) },
    { name: 'step-put', w: 1000, h: 625, go: async (f, page) => { await check(f, page); await bring(f.locator('#preview'), 'end'); await bring(f.locator('#put'), 'nearest') } },
    { name: 'step-shop', w: 1000, h: 625, go: shop },
  ])
  await frameCover(b, out, 'home', 940)
}
