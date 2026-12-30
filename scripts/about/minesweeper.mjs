import { frameCover, take } from './shots.mjs'

const WIDE = 16
const around = (i) => [-1, 0, 1].flatMap((r) => [-1, 0, 1].map((c) => [Math.floor(i / WIDE) + r, (i % WIDE) + c]))
  .filter(([r, c]) => r >= 0 && r < WIDE && c >= 0 && c < WIDE).map(([r, c]) => r * WIDE + c).filter((x) => x !== i)

/** A game in the middle: a wide area is open, and each number whose covered cells are all mines has its flags. */
export async function seed(p) {
  let s
  for (let k = 0; k < 40; k++) {
    s = await p.call('new', { level: 'medium' })
    s = await p.call('open', { game: s.game.id, at: 120, ms: 0 })
    const open = [...s.game.cells].filter((c) => c !== '#').length
    if (open > 70 && open < 130) break
  }
  const { id } = s.game
  for (let i = 0; i < WIDE * WIDE; i++) {
    const near = around(i).filter((x) => '#F'.includes(s.game.cells[x]))
    if (Number(s.game.cells[i]) !== near.length) continue
    for (const at of near) if (s.game.cells[at] === '#') s = await p.call('flag', { game: id, at, ms: 72_000 })
  }
}
export async function shoot(b, p, s, lang, out) {
  // The clock stands still in a window that is not in use.
  const use = (f) => f.locator('body').evaluate(() => dispatchEvent(new Event('focus')))
  await take(b, p.base, lang, out, [
    { name: 'window', w: 880, h: 620, go: use },
    { name: 'board', w: 1000, h: 625, go: use },
    { name: 'skins', w: 1000, h: 625, go: (f) => f.locator('#setup-open').click() },
  ])
  await frameCover(b, out, 'window', 864)
}
