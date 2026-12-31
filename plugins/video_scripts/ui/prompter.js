// The teleprompter: the script in large letters that roll by themselves.

const SIZES = { min: 32, max: 96, step: 4, first: 48 }
const SPEEDS = { min: 0.5, max: 2, step: 0.1 }
let ROLL = null
const still = () => matchMedia('(prefers-reduced-motion: reduce)').matches
const sentencesOf = (p) => (window.Intl?.Segmenter ? [...new Intl.Segmenter(D.row.language, { granularity: 'sentence' }).segment(p)].map((s) => s.segment) : p.match(/[^.!?。！？]+[.!?。！？]*\s*/g) ?? []).map((x) => x.trim()).filter(Boolean)
function openRoll(data) {
  if (ROLL?.node.isConnected && ROLL.id === D.id) {
    if (ROLL.text !== data.paragraphs.join('\n')) { Object.assign(ROLL, { text: data.paragraphs.join('\n'), seconds: data.seconds }); fillRoll(data) }
    return
  }
  closeRoll()
  hideBar()
  const kept = { size: SIZES.first, speed: 1, ...S.prefs.prompter }
  const roll = h('div', { class: 'roll' })
  const count = h('div', { class: 'count-down', role: 'status', hidden: true })
  const ctl = h('div', { class: 'ctl', role: 'toolbar', 'aria-label': t('prompter.title') })
  const node = h('section', { id: 'prompter', tabindex: -1, 'aria-label': t('prompter.title'), onpointermove: wakeRoll, onfocusin: wakeRoll, onwheel: (e) => { e.preventDefault(); moveRoll(ROLL.at + e.deltaY) } },
    h('span', { class: 'eye', 'aria-hidden': 'true' }, svg('play', 26)), roll, count, h('p', { class: 'tip' }, t(still() ? 'prompter.still' : 'prompter.window')), ctl)
  ROLL = { id: D.id, node, roll, count, ctl, at: 0, state: 'pause', seconds: data.seconds, text: data.paragraphs.join('\n'), ...kept, tops: [], tall: 0 }
  put('place', node)
  fillRoll(data)
  drawCtl()
  wakeRoll()
  node.focus({ preventScroll: true })
}
function closeRoll() {
  if (!ROLL) return
  cancelAnimationFrame(ROLL.frame)
  clearTimeout(ROLL.idle)
  clearInterval(ROLL.counting)
  ROLL.node.remove()
  ROLL = null
}
function fillRoll(data) {
  const lines = data.paragraphs.flatMap(sentencesOf)
  ROLL.roll.replaceChildren(...(lines.length ? lines.map((s) => h('p', {}, s)) : [h('p', { class: 'lit' }, t('error.no_text'))]))
  ROLL.empty = !lines.length
  measureRoll()
}
/** Letters of another size are other lines: the sentence that is read stays where it is. */
function measureRoll() {
  const r = ROLL, was = r.tops.length > 1 ? r.lit ?? 0 : 0
  const into = r.tops.length > 1 ? (r.at - r.tops[was]) / Math.max(1, (r.tops[was + 1] ?? r.tall) - r.tops[was]) : 0
  r.roll.style.fontSize = `${r.size}px`
  r.lines = [...r.roll.children]
  r.tops = r.lines.map((p) => p.offsetTop)
  r.tall = r.roll.scrollHeight
  moveRoll(r.tops[was] + into * ((r.tops[was + 1] ?? r.tall) - r.tops[was]))
}
function moveRoll(to) {
  const r = ROLL
  r.at = Math.max(0, Math.min(to, r.tall))
  r.roll.style.transform = `translateY(${-r.at}px)`
  const lit = Math.max(0, r.tops.findLastIndex((y) => y <= r.at + r.size * 0.5))
  if (lit !== r.lit || !r.lines[lit]?.classList.contains('lit')) { r.lines[r.lit]?.classList.remove('lit'); r.lines[lit]?.classList.add('lit'); r.lit = lit }
}
function drawCtl() {
  const r = ROLL, on = r.state !== 'pause', quiet = still()
  const b = (icon, key, work, extra) => icoBtn(icon, t(`prompter.${key}`), (e) => { work(); if (e.detail) r.node.focus({ preventScroll: true }) }, extra)
  drawAround(() => r.ctl.replaceChildren(
    b('rotate-ccw', 'first', () => moveRoll(0)), b(on ? 'pause' : 'play', on ? 'pause' : 'play', playRoll, { id: 'prompter-play', disabled: r.empty || quiet, title: quiet ? t('prompter.still') : null }), h('i'),
    b('minus', 'smaller', () => sizeRoll(-1), { disabled: r.size <= SIZES.min }), h('span', { class: 'num' }, `${r.size}px`), b('plus', 'bigger', () => sizeRoll(1), { disabled: r.size >= SIZES.max }), h('i'),
    b('chevron-left', 'slower', () => speedRoll(-1), { disabled: r.speed <= SPEEDS.min }), h('span', { class: 'num' }, t('prompter.speed', { n: r.speed })), b('chevron-right', 'faster', () => speedRoll(1), { disabled: r.speed >= SPEEDS.max }), h('i'),
    b('x', 'close', leaveRoll, { id: 'prompter-close' })))
}
const keepRoll = () => { S.prefs.prompter = { size: ROLL.size, speed: ROLL.speed }; call('prefs.save', { key: 'prompter', value: S.prefs.prompter }).catch(sayError) }
function sizeRoll(way) { ROLL.size = Math.max(SIZES.min, Math.min(SIZES.max, ROLL.size + way * SIZES.step)); measureRoll(); drawCtl(); keepRoll() }
function speedRoll(way) { ROLL.speed = Math.max(SPEEDS.min, Math.min(SPEEDS.max, Math.round((ROLL.speed + way * SPEEDS.step) * 10) / 10)); drawCtl(); keepRoll() }
const leaveRoll = () => go(`scripts/${D.id}/script`, { instead: true })
function wakeRoll() {
  const r = ROLL
  if (!r) return
  r.node.classList.remove('idle')
  clearTimeout(r.idle)
  r.idle = setTimeout(() => r.node.classList.add('idle'), 3000)
}
/** Counts three seconds down, then rolls. Pressed again it stops. */
function playRoll() {
  const r = ROLL
  if (r.empty || still()) return
  clearInterval(r.counting)
  cancelAnimationFrame(r.frame)
  r.count.hidden = true
  if (r.state !== 'pause') { r.state = 'pause'; return drawCtl() }
  r.state = 'count'
  if (r.at >= r.tall - 1) moveRoll(0)
  let left = 3
  r.count.textContent = left
  r.count.hidden = false
  r.node.querySelector('.tip').hidden = true
  drawCtl()
  r.counting = setInterval(() => {
    r.count.textContent = --left
    if (left) return
    clearInterval(r.counting)
    r.count.hidden = true
    r.state = 'roll'
    let last = performance.now()
    const step = (now) => {
      if (ROLL !== r || r.state !== 'roll') return
      moveRoll(r.at + (Math.min(100, now - last) / 1000) * (r.tall / Math.max(1, r.seconds)) * r.speed)
      last = now
      if (r.at >= r.tall) { r.state = 'pause'; return drawCtl() }
      r.frame = requestAnimationFrame(step)
    }
    r.frame = requestAnimationFrame(step)
  }, 1000)
}
function rollKey(e) {
  if (!ROLL || e.metaKey || e.ctrlKey || e.altKey) return
  const by = still() ? innerHeight * 0.6 : ROLL.size * 1.45
  const work = { ' ': playRoll, ArrowDown: () => moveRoll(ROLL.at + by), ArrowUp: () => moveRoll(ROLL.at - by), PageDown: () => moveRoll(ROLL.at + innerHeight * 0.6), PageUp: () => moveRoll(ROLL.at - innerHeight * 0.6), '+': () => sizeRoll(1), '=': () => sizeRoll(1), '-': () => sizeRoll(-1), Escape: leaveRoll }[e.key]
  // A button that was reached with Tab is pressed with the space key as everywhere.
  if (!work || (e.key === ' ' && e.target.tagName === 'BUTTON' && e.target.id !== 'prompter-play')) return
  e.preventDefault()
  work()
}
addEventListener('resize', () => { if (ROLL) measureRoll() })
