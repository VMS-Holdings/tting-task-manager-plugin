import { until } from './rig.mjs'
import { frameCover, take } from './shots.mjs'

const LIMIT = 200_000
/** The sample text holds two missing clock-outs and two leave requests. */
const FOUND = 4

export async function seed(p) { await p.call('sample.load') }

/** Has the AI read the sample text and returns how many rows are ready to apply. */
async function read(p) {
  const { input, today } = await p.call('state')
  const { by } = await p.call('read', { text: input.text, base: input.base ?? today })
  if (by !== 'model') throw new Error(`the text was not given to the AI: ${by}`)
  const { reading, draft } = await until(async () => { const s = await p.call('state'); return s.reading?.state !== 'reading' && s }, 'draft', LIMIT)
  return reading ? 0 : draft?.rows.filter((r) => r.on).length ?? 0
}

/** Scrolls until the `block` edge of `locator` is 16 px from the edge of what scrolls. */
const bring = (locator, block = 'start') => locator.evaluate((e, to) => { e.style.scrollMarginBlock = '16px'; e.scrollIntoView({ block: to }) }, block)

export async function shoot(b, p, s, lang, out) {
  // With --keep the rows of the last time are still applied.
  const fresh = async () => { await p.call('sample.clear'); await p.call('sample.load') }

  await fresh()
  const home = async (f) => {
    // Closed, so that the calendar comes up into the picture.
    await f.locator('#text').waitFor()
    await f.locator('#open-input').click()
    await f.locator('#text').waitFor({ state: 'hidden' })
    await f.locator('#calendar').waitFor()
  }
  const write = async (f) => { await f.locator('#text').waitFor(); await bring(f.locator('#read'), 'nearest') }
  await take(b, p.base, lang, out, [
    { name: 'home', w: 1280, h: 800, go: home },
    { name: 'step-read', w: 1000, h: 625, go: write },
  ])

  let found = await read(p)
  if (found !== FOUND) { await fresh(); found = await read(p) }
  if (found !== FOUND) throw new Error(`the AI found ${found} of ${FOUND} rows`)
  const draft = async (f) => { await f.locator('#draft [data-row]').first().waitFor(); await bring(f.locator('#draft')) }
  await take(b, p.base, lang, out, [
    { name: 'draft', w: 1100, h: 688, go: draft },
    { name: 'step-apply', w: 1000, h: 625, go: async (f) => { await draft(f); await bring(f.locator('#apply'), 'nearest') } },
  ])

  await p.call('draft.apply')
  await take(b, p.base, lang, out, [
    { name: 'leave', w: 1100, h: 688, go: async (f) => { await f.locator('#tab-leave').click(); await f.locator('#balances').waitFor() } },
    { name: 'step-approve', w: 1000, h: 625, go: async (f) => { await f.locator('#issues [data-act="approve"]').first().waitFor(); await bring(f.locator('#issues')) } },
  ])
  await frameCover(b, out, 'home', 1000)
}
