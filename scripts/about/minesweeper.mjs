import { frameCover, take } from './shots.mjs'

/** A game in the middle: an area is open, and each number whose covered cells are all mines has its flags. */
export async function seed(p) {
  const { game } = await p.call('new', { level: 'medium' })
  let s = await p.call('open', { game: game.id, at: 120, ms: 0 })
  const around = (i) => [-1, 0, 1].flatMap((r) => [-1, 0, 1].map((c) => [Math.floor(i / 16) + r, (i % 16) + c])).filter(([r, c]) => r >= 0 && r < 16 && c >= 0 && c < 16).map(([r, c]) => r * 16 + c).filter((x) => x !== i)
  for (let i = 0; i < 256; i++) {
    const near = around(i).filter((x) => '#F'.includes(s.game.cells[x]))
    if (Number(s.game.cells[i]) !== near.length) continue
    for (const at of near) if (s.game.cells[at] === '#') s = await p.call('flag', { game: game.id, at, ms: 72_000 })
  }
}
export async function shoot(b, p, s, lang, out) {
  await take(b, p.base, lang, out, [
    { name: 'window', w: 880, h: 700 },
    { name: 'board', w: 1000, h: 625 },
  ])
  await frameCover(b, out, 'window', 760)
}
