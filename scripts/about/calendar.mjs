import { frameCover, take } from './shots.mjs'

// In the middle of a month the sample fills several weeks.
const NOW = '2026-12-15T13:00'
const byModel = (what, by) => { if (by !== 'model') throw new Error(`the AI did not ${what}: ${by}`) }

export async function seed(p) {
  await p.call('clock.set', { now: NOW })
  await p.call('sample.load')
  const { look } = await p.call('look.run')
  byModel('look at the next 7 days', look?.by)
}

/** Scrolls until the `block` edge of `locator` is `gap` px from the edge of what scrolls. */
const bring = (locator, block = 'start', gap = 16) => locator.evaluate((e, [to, px]) => { e.style.scrollMarginBlock = `${px}px`; e.scrollIntoView({ block: to }) }, [block, gap])

export async function shoot(b, p, s, lang, out) {
  await p.call('clock.set', { now: NOW })
  const { text } = await p.call('sample.text')
  const { preview } = await p.call('read', { text })
  byModel('find the events', preview?.by)
  await p.call('draft.save', { text: '', preview: null })
  const kept = await p.call('state', { view: 'month' })
  // Without the band and the marks of the sample, which would fill the top of the cover.
  const state = {
    ...kept,
    sample: 0,
    others: kept.others.map((o) => ({ ...o, status: 'ok', sample: false })),
    items: Object.fromEntries(Object.entries(kept.items).map(([key, item]) => [key, { ...item, sample: false }])),
  }

  // The pictures share one server, so what a page writes or chooses stays on that page.
  const open = async (f, page, look = kept.next.look) => {
    let draft = null
    const own = {
      state: () => ({ ...state, next: { ...state.next, look }, draft }),
      rev: () => ({ rev: state.rev, today: state.today, now: state.now }),
      'others.read': () => ({ status: 'ok', changed: false }),
      read: (args) => { draft = { text: args.text, preview, reading: false }; return { preview } },
      'draft.save': (args) => { draft = args.text || args.preview ? { text: args.text ?? '', preview: args.preview ?? null, reading: false } : null; return {} },
    }
    await page.route('**/rpc', (route) => {
      const { method, args } = route.request().postDataJSON()
      return own[method] ? route.fulfill({ json: { ok: true, value: own[method](args) } }) : route.continue()
    })
    await page.reload()
    await f.locator('#grid [data-day]').first().waitFor()
  }
  const write = async (f, page) => {
    await open(f, page)
    await f.locator('#open-write').click()
    await f.locator('#text').fill(text)
    await f.locator('#text').evaluate((e) => { e.scrollTop = 0 })
  }
  const found = async (f, page) => { await write(f, page); await f.locator('#read').click(); await f.locator('#rows .found').first().waitFor() }
  const cards = async (f, page) => { await open(f, page); await f.locator('#week-ahead [data-id]').first().waitFor(); await bring(f.locator('#week-ahead')) }
  await take(b, p.base, lang, out, [
    { name: 'home', w: 1280, h: 800, go: (f, page) => open(f, page, null) },
    { name: 'write', w: 1100, h: 688, go: async (f, page) => { await found(f, page); await bring(f.locator('#rows'), 'start', 56) } },
    // Below 900 px the column goes under the calendar and the cards get the whole width.
    { name: 'look', w: 880, h: 550, go: cards },
    { name: 'step-write', w: 1000, h: 625, go: write },
    { name: 'step-save', w: 1000, h: 625, go: async (f, page) => { await found(f, page); await bring(f.locator('#save-rows'), 'end') } },
    { name: 'step-look', w: 1000, h: 625, go: cards },
  ])
  await frameCover(b, out, 'home', 1000)
}
