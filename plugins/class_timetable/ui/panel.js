// The panel at the side: a course, one thing on the list, a semester, or the text that was read.
let P = null
let panels = 0
/** { title, body, foot, state?, submit?, dirty?, wide? }. `state` is what the person types; `bad` is what the server found wrong with it. */
async function openPanel(made) {
  if (P && !(await mayLeave())) return
  P = { bad: {}, more: false, ...made, k: 'panel' + ++panels, back: P ? P.back : document.activeElement }
  P.was = JSON.stringify(P.state)
  byId('app').inert = true
  drawPanel()
  ;(byId('panel').querySelector('[data-first]') ?? byId('close')).focus()
}
function drawPanel() {
  marked()
  if (!P) return paint('panel')
  paint('panel', h('div', { class: 'scrim', onclick: closePanel }), h('div', { class: 'sheet' + (P.wide ? ' wide' : ''), 'data-k': P.k, role: 'dialog', 'aria-modal': 'true', 'aria-label': P.title() },
    h('header', {}, h('h2', {}, P.title()), icoBtn('x', t('common.close'), closePanel, { id: 'close' })),
    h('form', { onsubmit: (e) => { e.preventDefault(); if (P?.submit) solo('panel', P.submit) } }, h('div', { class: 'body' }, P.body()), P.foot && h('footer', {}, P.foot()))))
}
async function mayLeave() {
  const p = P
  if (p.asking) return false
  if (JSON.stringify(p.state) === p.was && !p.dirty?.()) return true
  p.asking = true
  const go = await confirmAsk(t('common.leave_title'), t('common.leave_body'), t('common.leave'), true)
  p.asking = false
  return go && P === p
}
async function closePanel() { if (P && await mayLeave()) shutPanel() }
function shutPanel() {
  const back = P?.back
  P = null
  byId('app').inert = false
  drawPanel()
  ;(back?.isConnected && back !== document.body ? back : byId('tab-' + U.tab))?.focus({ preventScroll: true })
}
/** Takes one typed value, and with it what was wrong with the last one. */
function typed(name, value, redraw = false) {
  P.state[name] = value
  if (P.bad[name]) { delete P.bad[name]; redraw = true }
  if (redraw) drawPanel()
}
function showWrong(wrong) {
  P.bad = Object.fromEntries(wrong.map((w) => [w.row == null ? w.field : `${w.field}.${w.row}`, w]))
  if (wrong.some((w) => P.folded?.includes(w.field))) P.more = true
  drawPanel()
  byId('panel').querySelector('[aria-invalid]')?.focus()
}
const saveBtn = (label = t('common.save')) => h('button', { class: 'btn accent', type: 'submit', id: 'save' }, label)
const moreBtn = (id) => h('button', { class: 'link more', type: 'button', id, 'aria-expanded': String(P.more), onclick: () => { P.more = !P.more; drawPanel() } }, svg(P.more ? 'down' : 'right', 14), t('common.more'))
addEventListener('keydown', (e) => { if (e.key === 'Escape' && P && !composing(e)) closePanel() })
