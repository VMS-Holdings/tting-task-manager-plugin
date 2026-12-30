import { frameCover, take } from './shots.mjs'

/** Tall enough to hold a whole screen, so that a picture can be cut from any part of it. */
const TALL = 3200
/** A 16:10 piece of the screen that begins at `top` and reaches down to the end of `last`. */
const cut = (w, { top, above = 24, last }) => async (f) => {
  const h = w / 1.6
  const from = top && await f.locator(top).first().boundingBox()
  const to = last && await f.locator(last).first().boundingBox()
  return { x: 0, y: Math.max(0, from ? from.y - above : 0, to ? to.y + to.height + 24 - h : 0), width: w, height: h }
}

export async function seed(p) { await p.call('sample.load') }

/** The samples as they were: a run with --keep finds what the last one saved. */
async function fresh(p) {
  await p.call('sample.clear')
  await p.call('sample.load')
}

async function twice(what, lang, once) {
  let last
  for (let n = 0; n < 2; n++) {
    const { value, wrong } = await once()
    if (value) return value
    last = wrong
  }
  throw new Error(`${lang} ${what}: ${last}`)
}

const read = (p, lang, text) => twice('read', lang, async () => {
  const { preview } = await p.call('read', { text })
  const count = (group) => preview.rows.filter((r) => r.on && r.calc.group === group).length
  const got = `${preview.by}, ${count('changed')} changed, ${count('new')} new, ${count('same')} same, ${preview.net.to}`
  const right = preview.by === 'model' && count('changed') === 6 && count('new') === 1 && count('same') === 2 && (lang !== 'ko' || preview.net.to === 73_410_200)
  return right ? { value: preview } : { wrong: got }
})

const explain = (p, lang) => twice('look', lang, async () => {
  const { changes: { a, b } } = await p.call('state')
  await p.call('look', { a, b })
  const { look } = await p.call('state', { a, b })
  return look?.by === 'model' && look.cards.length ? { value: look } : { wrong: JSON.stringify(look) }
})

const write = (text) => async (f) => {
  await f.locator('#open:visible, #text:visible').first().waitFor()
  if (!await f.locator('#text').isVisible()) await f.locator('#open').click()
  await f.locator('#text').fill(text)
}
const checked = (f) => f.locator('#save').waitFor()
/** Scrolls until `locator` begins 16 px below the top of the screen. */
const bring = (locator) => locator.evaluate((e) => { e.style.scrollMarginBlock = '16px'; e.scrollIntoView({ block: 'start' }) })
const trend = async (f) => { await f.locator('#tab-trend').click(); await f.locator('.fact').first().waitFor() }

// The pictures share one server, so it goes through the steps one by one: the draft it keeps is what each page opens with.
export async function shoot(b, p, s, lang, out) {
  await fresh(p)
  /** In the narrow window of the video the result is below what the page begins with. */
  const down = (go, to) => async (f) => { await go(f); if (b.record) await bring(f.locator(to).first()) }
  const { text } = await p.call('sample.text')
  await p.call('draft.save', { text, preview: null })
  await take(b, p.base, lang, out, [
    { name: 'step-write', w: 1000, h: TALL, go: write(text), clip: cut(1000, { last: '#read' }) },
  ])

  const preview = await read(p, lang, text)
  await p.call('draft.save', { text, preview })
  await take(b, p.base, lang, out, [
    { name: 'check', w: 1100, h: TALL, go: checked, clip: cut(1100, { top: '#preview' }) },
    { name: 'step-save', w: 1000, h: TALL, go: down(checked, '#preview'), clip: cut(1000, { top: '#preview', last: '#save' }) },
  ])

  const saved = await p.call('preview.save', { preview })
  if (saved.wrong) throw new Error(`${lang} save: ${JSON.stringify(saved.wrong)}`)
  await explain(p, lang)
  await take(b, p.base, lang, out, [
    { name: 'home', w: 1100, h: 688, go: (f) => f.locator('#tab-items').waitFor() },
    { name: 'why', w: 1100, h: TALL, go: trend, clip: cut(1100, { top: '#from', above: 72, last: '.look' }) },
    { name: 'step-why', w: 1000, h: TALL, go: down(trend, '.look'), clip: cut(1000, { last: '.look' }) },
  ])
  await frameCover(b, out, 'home', 1000)
}
