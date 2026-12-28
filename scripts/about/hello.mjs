import { frameCover, take } from './shots.mjs'

export async function seed(p) { await p.call('sample.load') }
export async function shoot(b, p, s, lang, out) {
  const greet = async (f) => {
    await f.locator('#text').fill(s.names.join(', '))
    await f.locator('#read').click()
    await f.locator('#save').waitFor({ timeout: 120_000 })
  }
  await take(b, p.base, lang, out, [
    { name: 'window', w: 760, h: 475 },
    { name: 'greet', w: 1000, h: 625, go: greet },
  ])
  await frameCover(b, out, 'window', 864)
}
