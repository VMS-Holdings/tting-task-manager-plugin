import { frameCover, take } from './shots.mjs'

export async function seed(p) { await p.call('sample.load') }

/** Scrolls what holds `locator` until it is at the top. */
const bring = (locator) => locator.evaluate((e) => { e.style.scrollMarginTop = '16px'; e.scrollIntoView({ block: 'start' }) })

export async function shoot(b, p, s, lang, out) {
  // The video saves what it reads, and so do the pictures below: both begin with the sample as it is made.
  const reset = async () => {
    await p.call('sample.clear')
    return (await p.call('sample.load')).id
  }
  const id = await reset()

  const open = async (f) => {
    await f.locator('.report[data-id]').first().click()
    await f.locator('#t-report').click()
    await f.locator('#sec-meetings').waitFor()
  }
  const meetings = async (f) => { await open(f); await bring(f.locator('#sec-meetings')) }
  const read = async (f) => {
    await open(f)
    await f.locator('#materials').click()
    await f.locator('#m-sample').click()
    await f.locator('#m-rules').click()
    await f.locator('.found').first().waitFor()
  }
  const save = async (f) => {
    await read(f)
    await f.locator('#m-save').click()
    await f.locator('#m-save').waitFor({ state: 'hidden' })
    await bring(f.locator('#sec-meetings'))
  }
  const check = async (f) => {
    await open(f)
    await f.locator('#open-check').click()
    await f.locator('.check[data-key]').first().waitFor()
  }
  const screen = { w: 1100, h: 688 }
  const before = [
    { name: 'window', w: 760, h: 475, go: open },
    { name: 'report', ...screen, go: meetings },
    { name: 'materials', ...screen, go: read },
    { name: 'check', ...screen, go: check },
    { name: 'step-read', ...screen, go: read },
  ]
  // The video does the steps one after another, so saving is seen being done.
  if (b.record) return take(b, p.base, lang, out, [before.at(-1), { name: 'step-save', ...screen, go: save }, { name: 'step-check', ...screen, go: check }])

  await take(b, p.base, lang, out, before)
  // Pictures are taken at the same time on one server: save once here instead of in each of them.
  const { sample_minutes: text } = await p.call('report', { id })
  const found = await p.call('material.read', { id, text, type: 'minutes', ai: false })
  await p.call('material.save', { id, name: '회의록', type: found.type, text: found.text, items: found.items })
  await take(b, p.base, lang, out, [
    { name: 'step-save', ...screen, go: meetings },
    { name: 'step-check', ...screen, go: check },
  ])
  await frameCover(b, out, 'window', 864)
  await reset()
}
