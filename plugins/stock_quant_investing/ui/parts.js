// What the screen and the widgets write the same way: numbers, money, dates and signals.

/** `h` with the text among the properties. */
const el = (tag, { text, ...props } = {}, ...children) => h(tag, props, text, ...children)
/** A reason the server keeps: one of its texts, or what another server said. */
const reason = (text) => (typeof raw(text) === 'string' ? t(text) : text)
const openWeb = (url) => { if (/^https?:\/\//.test(url)) openUrl(url) }
/** Rising is red where people are used to that. */
const setEast = () => document.documentElement.classList.toggle('east', ['ko', 'ja', 'zh-Hans'].includes(lang))
/** While a character is being put together its field must stay: `draw` runs again after it. */
const later = (draw) => !!TYPED.composing && (TYPED.composing.then(draw), true)
function say(id, text) {
  byId(id).textContent = text
  byId(id).hidden = !text
}

const nf = (v, d = 0) => (v == null || Number.isNaN(Number(v)) ? '-' : new Intl.NumberFormat(lang, { minimumFractionDigits: d, maximumFractionDigits: d }).format(v))
const pct = (v, d = 2) => (v == null ? '-' : (v > 0 ? '+' : '') + nf(v, d) + '%')
const dir = (v) => (v > 0 ? 'up' : v < 0 ? 'down' : '')
const decimals = (cur) => (cur === 'KRW' || cur === 'JPY' ? 0 : 2)
function money(v, cur) {
  if (v == null) return '-'
  try { return new Intl.NumberFormat(lang, { style: 'currency', currency: cur || 'USD', maximumFractionDigits: decimals(cur) }).format(v) } catch { return nf(v, decimals(cur)) }
}
function cap(v, cur) {
  if (v == null) return '-'
  try { return new Intl.NumberFormat(lang, { style: 'currency', currency: cur || 'USD', notation: 'compact', maximumFractionDigits: 1 }).format(v) } catch { return nf(v) }
}
function when(iso, withTime = true) {
  if (!iso) return ''
  const d = new Date(iso)
  if (Number.isNaN(d.getTime())) return iso
  return new Intl.DateTimeFormat(lang, withTime ? { dateStyle: 'medium', timeStyle: 'short' } : { dateStyle: 'medium' }).format(d)
}
const day = (s) => (s ? when(s + 'T12:00:00', false) : '')

function sigEl(v, extra = '') {
  const n = Number(v) || 0
  const cls = n >= 2 ? 'p2' : n === 1 ? 'p1' : n <= -2 ? 'n2' : n === -1 ? 'n1' : ''
  return el('span', { class: `sig ${cls} ${extra}`, text: n > 0 ? '+' + n : String(n) })
}

function spark(closes, up) {
  const W = 340, H = 84, pad = 4
  const svg = document.createElementNS('http://www.w3.org/2000/svg', 'svg')
  svg.setAttribute('viewBox', `0 0 ${W} ${H}`)
  svg.setAttribute('preserveAspectRatio', 'none')
  svg.setAttribute('class', 'spark')
  if (closes.length < 2) return svg
  const lo = Math.min(...closes), hi = Math.max(...closes)
  const x = (i) => (i / (closes.length - 1)) * W
  const y = (v) => pad + (hi === lo ? 0.5 : 1 - (v - lo) / (hi - lo)) * (H - pad * 2)
  const line = closes.map((v, i) => `${i ? 'L' : 'M'}${x(i).toFixed(1)},${y(v).toFixed(1)}`).join('')
  const color = `var(${up ? '--up' : '--down'})`
  const area = document.createElementNS(svg.namespaceURI, 'path')
  area.setAttribute('d', `${line}L${W},${H}L0,${H}Z`)
  area.setAttribute('fill', `color-mix(in oklab, ${color} 12%, transparent)`)
  const path = document.createElementNS(svg.namespaceURI, 'path')
  path.setAttribute('d', line)
  path.setAttribute('fill', 'none')
  path.setAttribute('stroke', color)
  path.setAttribute('stroke-width', '1.6')
  path.setAttribute('vector-effect', 'non-scaling-stroke')
  svg.append(area, path)
  return svg
}

const pair = (k, v) => [el('dt', { text: k }), el('dd', {}, v)]
