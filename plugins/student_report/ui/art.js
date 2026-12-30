// Pictures drawn here: the ten faces of the phrases, the welcome picture and the two charts of a report.
const EYES = {
  dots: '<circle cx="8.6" cy="10.4" r="1.25"/><circle cx="15.4" cy="10.4" r="1.25"/>',
  happy: '<path d="M6.9 11c.5-1.6 2.9-1.6 3.4 0M13.7 11c.5-1.6 2.9-1.6 3.4 0" fill="none" stroke="#5b3a12" stroke-width="1.4" stroke-linecap="round"/>',
  star: '<path d="m8.4 7.4.9 1.8 2 .3-1.5 1.4.4 2-1.8-1-1.8 1 .4-2-1.5-1.4 2-.3zM15.6 7.4l.9 1.8 2 .3-1.5 1.4.4 2-1.8-1-1.8 1 .4-2-1.5-1.4 2-.3z" fill="#c2410c"/>',
  wide: '<circle cx="8.5" cy="10" r="2" fill="#fff"/><circle cx="15.5" cy="10" r="2" fill="#fff"/><circle cx="8.8" cy="10.2" r="1.1"/><circle cx="15.2" cy="10.2" r="1.1"/>',
  wink: '<circle cx="8.6" cy="10.4" r="1.25"/><path d="M13.7 10.6c.7-1 2.6-1 3.3 0" fill="none" stroke="#5b3a12" stroke-width="1.4" stroke-linecap="round"/>',
  firm: '<circle cx="8.8" cy="11" r="1.2"/><circle cx="15.2" cy="11" r="1.2"/><path d="M7 8.4c.8-.9 2-1 2.9-.6M17 8.4c-.8-.9-2-1-2.9-.6" fill="none" stroke="#5b3a12" stroke-width="1.2" stroke-linecap="round"/>',
}
const MOUTHS = {
  laugh: '<path d="M7.6 13.6h8.8c-.3 2.7-2.1 4.2-4.4 4.2s-4.1-1.5-4.4-4.2z"/><path d="M9.5 16.7c1.4-.9 3.6-.9 5 0-.7.7-1.6 1.1-2.5 1.1s-1.8-.4-2.5-1.1z" fill="#ef6a5a"/>',
  smile: '<path d="M8.3 14.2c1.7 2.2 5.7 2.2 7.4 0" fill="none" stroke="#5b3a12" stroke-width="1.5" stroke-linecap="round"/>',
  open: '<ellipse cx="12" cy="15.6" rx="1.9" ry="2.2"/>',
  small: '<path d="M10 15.4c1.1.9 2.9.9 4 0" fill="none" stroke="#5b3a12" stroke-width="1.5" stroke-linecap="round"/>',
  flat: '<path d="M9.4 15.6c1-.6 3-.9 5.2-.1" fill="none" stroke="#5b3a12" stroke-width="1.5" stroke-linecap="round"/>',
  sad: '<path d="M9 16.6c1.2-1.6 4.8-1.6 6 0" fill="none" stroke="#5b3a12" stroke-width="1.5" stroke-linecap="round"/>',
}
const BLUSH = '<g fill="#f59a7a" opacity=".7"><ellipse cx="6.4" cy="13.6" rx="1.5" ry=".95"/><ellipse cx="17.6" cy="13.6" rx="1.5" ry=".95"/></g>'
const EXTRAS = {
  crown: '<path d="m6.2 5.4-.6-4 3.2 2L12 .5l3.2 2.9 3.2-2-.6 4c-3.6-1.6-8-1.6-11.6 0z" fill="#e8892b"/>',
  sparks: '<path d="m20.6 1.6.7 1.8 1.8.7-1.8.7-.7 1.8-.7-1.8-1.8-.7 1.8-.7zM3 3.2l.5 1.2 1.2.5-1.2.5L3 6.6l-.5-1.2-1.2-.5 1.2-.5z" fill="#e8892b"/>',
  medal: '<circle cx="19.4" cy="19" r="3.4" fill="#e8892b"/><path d="m19.4 17.1.6 1.2 1.3.2-.9.9.2 1.3-1.2-.6-1.2.6.2-1.3-.9-.9 1.3-.2z" fill="#fff"/>',
  flame: '<path d="M20 13.4c2.2 1.8 3 3.6 3 5.2a3.1 3.1 0 0 1-6.2 0c0-1 .5-1.8 1.2-2.5.2.8.6 1.2 1 1.3-.2-1.4 0-2.9 1-4z" fill="#ef5d3a"/><path d="M20 18c.9.7 1.2 1.3 1.2 1.9a1.3 1.3 0 0 1-2.6 0c0-.7.6-1.2 1.4-1.9z" fill="#ffd45e"/>',
  arrow: '<circle cx="19.4" cy="18.8" r="3.6" fill="#0f7b6c"/><path d="M17.7 18.8h3.2m-1.3-1.4 1.4 1.4-1.4 1.4" fill="none" stroke="#fff" stroke-width="1.1" stroke-linecap="round" stroke-linejoin="round"/>',
  band: '<path d="M2.7 8.5C6.5 5.7 17.5 5.7 21.3 8.5l-.6-2.2C17 3.7 7 3.7 3.3 6.3z" fill="#d6455d"/>',
  heart: '<path d="M19.5 22.2c-2.6-1.7-3.7-3-3.7-4.4a1.9 1.9 0 0 1 3.7-.7 1.9 1.9 0 0 1 3.7.7c0 1.4-1.1 2.7-3.7 4.4z" fill="#e0496b"/>',
  sweat: '<path d="M19.2 4.2c1.3 1.8 1.8 2.8 1.8 3.6a1.8 1.8 0 0 1-3.6 0c0-.8.5-1.8 1.8-3.6z" fill="#5aa5ee"/>',
  sprout: '<path d="M12 5V1.8" stroke="#3c8f4d" stroke-width="1.3" stroke-linecap="round"/><path d="M12 2.8C9.7 3.2 8.2 2.2 7.9.4c2.3-.3 3.8.6 4.1 2.4zM12 2.8c2.3.4 3.8-.6 4.1-2.4-2.3-.3-3.8.6-4.1 2.4z" fill="#55b368"/>',
}
/** eyes, mouth, extra of phrases 1 to 10 */
const FACES = [['happy', 'laugh', 'crown'], ['star', 'laugh', 'sparks'], ['dots', 'smile', 'arrow'], ['happy', 'smile', 'medal'], ['firm', 'smile', 'flame'],
  ['wink', 'smile', null], ['firm', 'laugh', 'band'], ['wide', 'small', 'heart'], ['dots', 'flat', 'sweat'], ['dots', 'small', 'sprout']]
function faceSvg(n, size = 18) {
  const [eyes, mouth, extra] = FACES[n - 1] ?? FACES[0]
  return `<svg xmlns="http://www.w3.org/2000/svg" width="${size}" height="${size}" viewBox="0 0 24 24" fill="#5b3a12"><circle cx="12" cy="12.5" r="10" fill="#ffd15c"/><path d="M2.3 14.8a10 10 0 0 0 19.4 0c-3.8 6.8-15.6 6.8-19.4 0z" fill="#f2b233"/>${n === 9 ? '' : BLUSH}${EYES[eyes]}${MOUTHS[mouth]}${extra ? EXTRAS[extra] : ''}</svg>`
}

/** An attendance sheet that becomes a report. */
const WELCOME = `<svg width="380" height="176" viewBox="0 0 380 176" fill="none" aria-hidden="true">
<ellipse cx="190" cy="164" rx="168" ry="9" fill="var(--soft)"/>
<g transform="rotate(-4 92 88)"><rect x="24" y="24" width="140" height="126" rx="10" fill="var(--card)" stroke="var(--edge)" stroke-width="1.5"/><path d="M24 34a10 10 0 0 1 10-10h120a10 10 0 0 1 10 10v14H24z" fill="var(--brand-soft)"/>
<g fill="var(--brand)" opacity=".75"><rect x="34" y="33" width="26" height="6" rx="3"/><rect x="76" y="33" width="10" height="6" rx="3"/><rect x="98" y="33" width="10" height="6" rx="3"/><rect x="120" y="33" width="10" height="6" rx="3"/><rect x="142" y="33" width="10" height="6" rx="3"/></g>
<g fill="var(--edge)"><rect x="34" y="59" width="30" height="6" rx="3"/><rect x="34" y="82" width="24" height="6" rx="3"/><rect x="34" y="105" width="32" height="6" rx="3"/><rect x="34" y="128" width="26" height="6" rx="3"/></g>
<path d="M24 73.5h140M24 96.5h140M24 119.5h140" stroke="var(--edge2)" stroke-width="1.5"/>
<g stroke-width="2.2" stroke-linecap="round"><g stroke="var(--here)"><circle cx="81" cy="62" r="4"/><circle cx="103" cy="62" r="4"/><circle cx="147" cy="62" r="4"/><circle cx="81" cy="85" r="4"/><circle cx="125" cy="85" r="4"/><circle cx="147" cy="85" r="4"/><circle cx="103" cy="108" r="4"/><circle cx="125" cy="108" r="4"/><circle cx="81" cy="131" r="4"/><circle cx="103" cy="131" r="4"/><circle cx="147" cy="131" r="4"/></g>
<path d="m122 59 6 6m0-6-6 6M144 105l6 6m0-6-6 6" stroke="var(--absent)"/><path d="m103 81 4 7h-8zM81 104l4 7h-8zM125 127l4 7h-8z" stroke="var(--early)" stroke-linejoin="round"/></g></g>
<path d="M176 92h24m-8-8 8 8-8 8" stroke="var(--brand)" stroke-width="3.5" stroke-linecap="round" stroke-linejoin="round"/>
<g transform="rotate(3 284 86)"><rect x="222" y="10" width="124" height="150" rx="11" fill="var(--card)" stroke="var(--edge)" stroke-width="1.5"/><rect x="234" y="22" width="54" height="7" rx="3.5" fill="var(--text3)"/><rect x="234" y="35" width="36" height="5" rx="2.5" fill="var(--edge)"/>
<g fill="none" stroke-width="11"><circle cx="258" cy="71" r="17" stroke="var(--here)"/><path d="M258 54a17 17 0 0 1 14.7 8.5" stroke="var(--early)"/><path d="M272.7 62.5A17 17 0 0 1 275 71" stroke="var(--absent)"/></g>
<g><rect x="292" y="66" width="8" height="28" rx="2" fill="var(--here)"/><rect x="302" y="74" width="8" height="20" rx="2" fill="var(--average)"/><rect x="316" y="56" width="8" height="38" rx="2" fill="var(--here)"/><rect x="326" y="70" width="8" height="24" rx="2" fill="var(--average)"/></g>
<rect x="234" y="108" width="100" height="5" rx="2.5" fill="var(--edge)"/><rect x="234" y="119" width="86" height="5" rx="2.5" fill="var(--edge)"/></g>
<g transform="translate(318 118)">${faceSvg(1, 44)}</g></svg>`

/** `parts`: [count, css color]. From three o'clock, clockwise. One part alone is a ring without a seam. */
function ringSvg(parts, { size = 128, label = '' } = {}) {
  const r = 48, around = 2 * Math.PI * r, sum = parts.reduce((a, [n]) => a + n, 0)
  let at = 0
  const arcs = parts.filter(([n]) => n > 0).map(([n, color]) => {
    const len = (n / sum) * around
    const arc = `<circle cx="64" cy="64" r="${r}" stroke="${color}" ${n === sum ? '' : `stroke-dasharray="${len} ${around - len}" stroke-dashoffset="${-at}"`}/>`
    at += len
    return arc
  }).join('')
  return `<svg class="ring" width="${size}" height="${size}" viewBox="0 0 128 128" fill="none" role="img" aria-label="${label}"><mask id="ring-sweep" maskUnits="userSpaceOnUse" x="0" y="0" width="128" height="128"><circle class="sweep" cx="64" cy="64" r="${r}" stroke="#fff" stroke-width="26" stroke-dasharray="${around} ${around}" style="--around:${around}"/></mask><g stroke-width="24" mask="url(#ring-sweep)">${arcs}</g><text x="64" y="69.5" text-anchor="middle" font-size="16" font-weight="700" fill="var(--text)">${sum}</text></svg>`
}

const BAR = { step: 68, side: 16, box: 134, tall: 106, thick: 20, gap: 4 }
/** `bars`: { day: 'MM.dd', score, average, full, scoreText, averageText }. `average` null leaves its bar out. The number is the score itself. */
function barLayout(bars) {
  const high = (v, full) => Math.max(0, Math.min(100, Math.round((v / full) * 100)))
  const wide = (text) => text.length * 7
  return bars.map((b, i) => {
    const mid = BAR.side + BAR.step * i + BAR.step / 2
    const two = b.average != null
    const place = (v, x) => { const h = (high(v, b.full) / 100) * BAR.tall; return { x, h, top: BAR.box - h, say: BAR.box - h - 6 } }
    const own = place(b.score, two ? mid - BAR.thick - BAR.gap / 2 : mid - BAR.thick / 2)
    const avg = two ? place(b.average, mid + BAR.gap / 2) : null
    own.at = own.x + BAR.thick / 2
    if (avg) {
      own.at = Math.min(own.at, mid - 1 - wide(b.scoreText) / 2)
      avg.at = Math.max(avg.x + BAR.thick / 2, mid + 1 + wide(b.averageText) / 2)
    }
    return { ...b, mid, own, avg }
  })
}
function barsSvg(bars, least = 354) {
  const need = bars.length * BAR.step + BAR.side * 2, width = Math.max(need, least), shift = (width - need) / 2
  const bar = ({ x, h, top }, color) => (h < 1 ? '' : `<path d="M${x} ${BAR.box}V${top + Math.min(4, h)}q0-${Math.min(4, h)} ${Math.min(4, h)}-${Math.min(4, h)}h${BAR.thick - 2 * Math.min(4, h)}q${Math.min(4, h)} 0 ${Math.min(4, h)} ${Math.min(4, h)}V${BAR.box}z" fill="${color}"/>`)
  const num = ({ at, say }, text, color) => `<text x="${at}" y="${say}" text-anchor="middle" font-size="12" font-weight="700" fill="${color}">${text}</text>`
  return `<svg width="${width}" height="${BAR.box + 24}" viewBox="0 0 ${width} ${BAR.box + 24}" role="img"><rect width="${width}" height="${BAR.box}" rx="12" fill="var(--soft)"/><g transform="translate(${shift} 0)">${barLayout(bars).map((b) =>
    (b.avg ? bar(b.avg, 'var(--average)') + num(b.avg, b.averageText, 'var(--average-ink)') : '') + bar(b.own, 'var(--here)') + num(b.own, b.scoreText, 'var(--text)') +
    `<text x="${b.mid}" y="${BAR.box + 18}" text-anchor="middle" font-size="12" fill="var(--text3)">${b.day}</text>`).join('')}</g></svg>`
}
