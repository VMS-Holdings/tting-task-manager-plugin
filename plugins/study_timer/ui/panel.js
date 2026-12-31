// The panel at the side. What is in it is made once, so nothing drawn behind it touches what is being written.
let P = null
function openPanel({ title, body, foot, submit, dirty = () => false, onclose, wide = false, first }) {
  const back = P ? P.back : keyOf(document.activeElement)
  P?.onclose?.()
  P = { dirty, onclose, back }
  byId('app').inert = true
  put('panel', h('div', { class: 'scrim', onclick: closePanel }), h('div', { class: 'sheet' + (wide ? ' wide' : ''), role: 'dialog', 'aria-modal': 'true', 'aria-label': title },
    h('header', {}, h('h2', {}, title), icoBtn('x', t('common.close'), closePanel, { id: 'close' })),
    h('form', { novalidate: true, onsubmit: (e) => { e.preventDefault(); submit?.() } }, h('div', { class: 'body' }, body), foot && h('footer', {}, foot))))
  ;(first ?? byId('close')).focus()
  tellPlace()
}
async function closePanel() {
  const mine = P
  if (!mine || mine.asking) return
  if (mine.dirty()) {
    mine.asking = true
    const go = await confirmAsk(t('common.leave_title'), t('common.leave_body'), t('common.leave'), true)
    mine.asking = false
    if (!go || P !== mine) return
  }
  shutPanel()
}
function shutPanel() {
  if (!P) return
  const { back, onclose } = P
  P = null
  byId('app').inert = false
  put('panel')
  onclose?.()
  if (back) document.querySelector(back)?.focus()
  tellPlace()
}
const saveBtn = (text = t('common.save')) => h('button', { class: 'btn accent', type: 'submit', id: 'keep' }, text)

// ---------- a list under a button ----------
let POP = null
const shutPop = (back) => POP?.close(back)
/** `make(el, close)` draws what opens under the button. */
function popover(button, make) {
  const at = h('div', { class: 'pop-at' }, button)
  const close = (back) => {
    if (POP?.at !== at) return
    POP.el.remove()
    POP = null
    button.setAttribute('aria-expanded', 'false')
    if (back) button.focus()
  }
  const open = () => {
    shutPop()
    const el = h('div', { class: 'pop' })
    POP = { at, el, close }
    at.append(el)
    button.setAttribute('aria-expanded', 'true')
    make(el, close)
    const over = el.getBoundingClientRect().right - (document.documentElement.clientWidth - 12)
    if (over > 0) el.style.left = `${-over}px`
    el.scrollIntoView({ block: 'nearest' })
  }
  button.setAttribute('aria-expanded', 'false')
  button.addEventListener('click', () => POP?.at === at ? close(true) : open())
  return at
}
for (const kind of ['pointerdown', 'focusin']) addEventListener(kind, (e) => { if (POP && !POP.at.contains(e.target)) shutPop() }, true)
