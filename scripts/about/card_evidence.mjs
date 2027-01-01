import { frameCover, take } from './shots.mjs'

export async function seed(p) {
  await p.call('sample.load')
  // The notice about the AI model would cover the table that is read for the pictures.
  await p.call('prefs.save', { told: true })
}

// A made-up statement, pasted and read but never saved, so every picture starts from the same data.
function statement(p) {
  const shops = p.m('sampledata.shops').split('|')
  const day = (ago) => new Date(Date.now() - ago * 86400e3).toLocaleDateString('sv')
  const head = ['day', 'shop', 'amount', 'approval'].map((k) => p.m(`field.${k}`))
  const rows = [[1, 0, 32000], [2, 3, 12500], [2, 4, 41800], [3, 2, 99000]].map(([ago, shop, amount], i) => [day(ago), shops[shop], amount, `0007310${i}`])
  return [head, ...rows].map((r) => r.join('\t')).join('\n')
}

export async function shoot(b, p, s, lang, out) {
  const list = async (f) => { await f.locator('#uses [data-id]').first().waitFor() }
  const read = async (f) => {
    await f.locator('#import-open').click()
    await f.locator('#import-paste').click()
    await f.locator('#import-text').fill(statement(p))
    await f.locator('#import-read').click()
    await f.locator('#import-save').waitFor({ timeout: 120_000 })
  }
  const compare = async (f) => {
    await f.locator('#nav-inbox').click()
    await f.locator('#papers [data-id]').first().click()
    await f.locator('#inbox-link').waitFor()
  }
  const bundles = async (f) => {
    await f.locator('#nav-projects').click()
    await f.locator('#projects [data-id]').first().waitFor()
  }
  const bundle = async (f) => {
    await bundles(f)
    await f.locator('#projects [data-id]').first().click()
    await f.locator('#project-pdf').waitFor()
  }
  await take(b, p.base, lang, out, [
    { name: 'home', w: 1100, h: 688, go: list },
    { name: 'compare', w: 1100, h: 688, go: compare },
    { name: 'projects', w: 1000, h: 625, go: bundles },
    { name: 'step-read', w: 1000, h: 625, go: read },
    { name: 'step-link', w: 1000, h: 625, go: compare },
    { name: 'step-out', w: 1000, h: 625, go: bundle },
  ])
  await frameCover(b, out, 'home', 1000)
}
