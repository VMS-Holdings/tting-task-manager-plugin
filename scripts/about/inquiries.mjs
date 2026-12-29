// The sample inquiries of Customer Service, as a CSV file.
const DAY = 864e5
function random(seed) { let s = seed; return () => (s = (s * 48271) % 2147483647) / 2147483647 }

/** Inquiries added on each of the last days, today first. Yesterday has the most: it is the day the spike rule looks at. */
const EXTRA = [24, 28, 10, 4]

/** Nine weeks of inquiries; delivery ones jump in the last days and wait longer. */
export function inquiries(s, now = Date.now()) {
  const rnd = random(7)
  const pick = (values, weights) => { let r = rnd() * weights.reduce((a, b) => a + b); return values.find((_, i) => (r -= weights[i]) < 0) ?? values[0] }
  const today = Math.floor((now + 9 * 36e5) / DAY) * DAY
  const time = (t) => new Date(t).toISOString().slice(0, 16).replace('T', ' ')
  const rows = []
  for (let d = 62; d >= 0; d--) {
    const day = today - d * DAY, weekend = [0, 6].includes(new Date(day).getUTCDay()), late = d in EXTRA
    const n = Math.round((weekend ? 9 : 17) + rnd() * 6 + (EXTRA[d] ?? 0))
    for (let i = 0; i < n; i++) {
      const start = day + (9 + rnd() * 13) * 36e5
      const type = pick([0, 1, 2, 3, 4], [late ? 170 : 30, 20, 17, 22, 9])
      const wait = Math.round((type === 0 && late ? 95 : 22) * (0.4 + rnd() * 1.5))
      const score = Math.max(1, Math.min(5, Math.round((late && type === 0 ? 2.4 : 4.3) + (rnd() - 0.5) * 2)))
      const texts = s.texts[type]
      rows.push([`Q-${rows.length + 1001}`, time(start), time(start + wait * 6e4), pick(s.channels, [48, 22, 18, 12]), s.types[type], pick(s.regions, [55, 21, 11, 9, 4]), d < 2 && rnd() < 0.35 ? s.open : s.done, wait, score, texts[Math.floor(rnd() * texts.length)]])
    }
  }
  const c = s.columns
  return [[c.id, c.at, c.first, c.channel, c.type, c.region, c.status, c.wait, c.score, c.text], ...rows].map((r) => r.map((v) => `"${String(v).replaceAll('"', '""')}"`).join(',')).join('\n')
}
