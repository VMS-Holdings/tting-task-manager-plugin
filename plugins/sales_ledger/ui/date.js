// A date typed part by part: digits typed in a row go on to the next part by themselves. The browser's own field does not do so everywhere.
const dateBox = (() => {
const PARTS = { y: { name: 'year', len: 4, min: 1, max: 9999 }, m: { name: 'month', len: 2, min: 1, max: 12 }, d: { name: 'day', len: 2, min: 1, max: 31 }, h: { name: 'hour', len: 2, min: 0, max: 23 }, n: { name: 'minute', len: 2, min: 0, max: 59 } }
/** The part being typed. `moved`: typing went on to it by itself, so a → pressed out of habit must not skip it. */
let typing = { box: null, at: 0, digits: '', moved: false }

/** The parts and what stands between them, dates in the order of the language. */
function shape(type) {
  if (type === 'time') return ['h', ':', 'n']
  const parts = new Intl.DateTimeFormat(lang, { calendar: 'gregory', numberingSystem: 'latn', year: 'numeric', month: '2-digit', day: '2-digit' }).formatToParts(new Date(2024, 0, 1))
  return parts.map((p) => ({ year: 'y', month: 'm', day: 'd' })[p.type] ?? p.value)
}
const keysOf = (type) => shape(type).filter((p) => PARTS[p])
const whenText = (type, got) => shape(type).map((p) => PARTS[p] ? got[p] || '-'.repeat(PARTS[p].len) : p).join('')
/** `2027-01-04` or `11:30` in parts. */
function split(type, iso) {
  const [a = '', b = '', c = ''] = (iso || '').split(/[-:]/)
  return type === 'time' ? { h: a, n: b } : { y: a, m: b, d: c }
}
/** '' until every part is there and the day exists. */
function join(type, got) {
  if (!keysOf(type).every((k) => /^\d+$/.test(got[k]) && Number(got[k]) >= PARTS[k].min)) return ''
  if (type === 'time') return `${got.h}:${got.n}`
  return Number(got.y) >= 1000 && Number(got.d) <= lastDay(got) ? `${got.y}-${got.m}-${got.d}` : ''
}
const lastDay = ({ y, m }) => Number(m) ? new Date(Number(y) || 2024, Number(m), 0).getDate() : 31
/** A pasted date or time, year first or in the order of the language. */
function readWhen(type, text) {
  const n = text.normalize('NFKC').match(/\d+/g) ?? []
  const keys = type === 'time' ? ['h', 'n'] : n[0]?.length === 4 ? ['y', 'm', 'd'] : keysOf(type)
  if (n.length < keys.length) return ''
  const got = Object.fromEntries(keys.map((k, i) => [k, n[i].padStart(PARTS[k].len, '0')]))
  return keys.every((k) => got[k].length === PARTS[k].len && Number(got[k]) <= PARTS[k].max) ? join(type, got) : ''
}

const typeOf = (box) => box.dataset.when
function partsIn(box) {
  let at = 0
  return shape(typeOf(box)).flatMap((p) => { const from = at; at += PARTS[p]?.len ?? p.length; return PARTS[p] ? [{ k: p, from, to: at }] : [] })
}
const gotIn = (box) => Object.fromEntries(partsIn(box).map(({ k, from, to }) => [k, box.value.slice(from, to).replace(/-/g, '')]))
function pick(box, at, moved = false) {
  const parts = partsIn(box), n = Math.max(0, Math.min(at, parts.length - 1))
  typing = { box, at: n, digits: '', moved }
  box.setSelectionRange(parts[n].from, parts[n].to)
}
function show(box, got) {
  box.value = whenText(typeOf(box), got)
  box.toggleAttribute('data-empty', !Object.values(got).some(Boolean))
  const p = partsIn(box)[typing.at]
  if (document.activeElement === box && typing.box === box) box.setSelectionRange(p.from, p.to)
}
/** Sends the value on when it is whole, or when a part was emptied. */
function tell(box) {
  const got = gotIn(box), iso = join(typeOf(box), got)
  if ((!iso && Object.values(got).every(Boolean)) || iso === box.dataset.iso) return
  box.dataset.iso = iso
  box.onwhen?.(iso)
}
/** Ends the typing of a part: `9` is 09 and the year 27 is 2027. What cannot be is put back. */
function round(box) {
  const got = gotIn(box), was = split(typeOf(box), box.dataset.iso)
  if (got.y && Number(got.y) < 100) got.y = String(2000 + Number(got.y))
  if (got.y && Number(got.y) < 1000) got.y = was.y
  for (const k of ['m', 'd']) if (got[k] && !Number(got[k])) got[k] = was[k]
  if (got.d && Number(got.d) > lastDay(got)) got.d = String(lastDay(got))
  show(box, got)
  tell(box)
}
function digit(box, d) {
  const parts = partsIn(box), { k } = parts[typing.at], { len, max } = PARTS[k]
  let digits = typing.digits + d
  if (Number(digits) > max) digits = d
  typing = { ...typing, digits, moved: false }
  show(box, { ...gotIn(box), [k]: digits.padStart(len, '0') })
  tell(box)
  if (digits.length < len && (k === 'y' || Number(digits) * 10 <= max)) return
  if (typing.at < parts.length - 1) pick(box, typing.at + 1, true)
  else typing.digits = ''
}
function step(box, by) {
  const { k } = partsIn(box)[typing.at], { len, min, max } = PARTS[k], got = gotIn(box)
  const top = k === 'd' ? lastDay(got) : max, now = split(typeOf(box), typeOf(box) === 'date' ? S.today : '09:00')[k]
  const n = got[k] ? Number(got[k]) + by : Number(now)
  show(box, { ...got, [k]: String(n > top ? min : n < min ? top : n).padStart(len, '0') })
  typing.digits = ''
  tell(box)
}
function press(e) {
  const box = e.target, last = partsIn(box).length - 1
  if ((e.isComposing || e.keyCode === 229) || e.metaKey || e.ctrlKey || e.altKey) return
  const go = (by) => { const stay = by > 0 && typing.moved; stay ? (typing.moved = false) : (round(box), pick(box, typing.at + by)) }
  if (e.key === 'Enter') return round(box)
  if (e.key === 'Tab') { if (e.shiftKey ? typing.at === 0 : typing.at === last && !typing.moved) return; go(e.shiftKey ? -1 : 1) }
  else if (/^\d$/.test(e.key)) digit(box, e.key)
  else if (e.key === 'ArrowRight') go(1)
  else if (e.key === 'ArrowLeft') go(-1)
  else if (e.key === 'ArrowUp' || e.key === 'ArrowDown') step(box, e.key === 'ArrowUp' ? 1 : -1)
  else if (e.key === 'Backspace' || e.key === 'Delete') {
    const all = box.selectionStart === 0 && box.selectionEnd === box.value.length, { k } = partsIn(box)[typing.at], got = gotIn(box)
    if (!all && !got[k]) pick(box, typing.at - 1)
    else { typing.digits = ''; if (all) typing.at = 0; show(box, all ? {} : { ...got, [k]: '' }); tell(box) }
  } else if (/^[-./:, ]$/.test(e.key)) go(1)
  else if (e.key.length > 1) return
  e.preventDefault()
}
/** What came in other than by keys: a paste, or a Japanese keyboard's wide digits. */
function adopt(box, text) {
  const type = typeOf(box), iso = readWhen(type, text)
  show(box, split(type, iso || box.dataset.iso))
  if (iso) tell(box)
}
function clicked(e) {
  const box = e.target, s = getComputedStyle(box), pen = document.createElement('canvas').getContext('2d')
  pen.font = `${s.fontWeight} ${s.fontSize} ${s.fontFamily}`
  const beside = e.offsetX - parseFloat(s.paddingLeft) > pen.measureText(box.value).width + 4
  const at = partsIn(box).findIndex((p) => box.selectionStart <= p.to)
  pick(box, beside ? 0 : at < 0 ? partsIn(box).length - 1 : at)
}
/** `typed` hears every whole value, `done` the one there is when the field is left. Both get `2027-01-04`, `11:30` or ''. */
function when(type, value, { typed: ontyped, done, ...extra } = {}) {
  const iso = value ?? '', box = h('input', { type: 'text', inputmode: 'numeric', autocomplete: 'off', class: 'whenbox', 'data-when': type, 'data-iso': iso, 'data-empty': !iso, value: whenText(type, split(type, iso)), ...extra })
  box.onwhen = ontyped
  box.ondone = done
  let was
  const leave = () => { round(box); if (!box.dataset.iso) show(box, {}); if (box.dataset.iso !== was) box.ondone?.(was = box.dataset.iso) }
  // Drawn again while a day is half typed: the new box goes on where the old one was.
  const held = typing.box, nameOf = (b) => b.id || b.dataset.key
  if (TYPED.drawing && held && held === document.activeElement && nameOf(box) && nameOf(held) === nameOf(box) && held.dataset.iso === iso) {
    box.value = held.value
    box.toggleAttribute('data-empty', held.hasAttribute('data-empty'))
    typing.box = box
  }
  box.addEventListener('focus', () => { was = box.dataset.iso; if (!TYPED.drawing || typing.box !== box) pick(box, 0) })
  box.addEventListener('blur', leave)
  box.addEventListener('click', clicked)
  box.addEventListener('keydown', (e) => { press(e); if (e.key === 'Enter' && !(e.isComposing || e.keyCode === 229)) leave() })
  box.addEventListener('paste', (e) => { e.preventDefault(); adopt(box, e.clipboardData.getData('text')) })
  box.addEventListener('input', (e) => { if (!e.isComposing) adopt(box, box.value) })
  box.addEventListener('compositionend', (e) => {
    show(box, split(type, box.dataset.iso))
    for (const d of e.data.normalize('NFKC').match(/\d/g) ?? []) digit(box, d)
  })
  if (type === 'time') return box
  // The browser's own calendar, opened by its field lying unseen over the icon.
  const days = h('input', { type: 'date', tabindex: -1, 'aria-hidden': 'true', value: iso, disabled: extra.disabled, oninput: (e) => {
    const mine = e.target.closest('.dated').firstChild
    if (!e.target.value) return
    was = mine.dataset.iso
    show(mine, split(type, e.target.value))
    tell(mine)
    mine.ondone?.(was = mine.dataset.iso)
  } })
  return h('span', { class: 'dated' }, box, h('span', { class: 'dayicon' }, svg('calendar', 15), days))
}
return (value, extra) => when('date', value, extra)
})()
