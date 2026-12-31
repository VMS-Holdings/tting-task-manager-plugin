// The panels at the side and the window of one day. One can open over another.
/** `{ cls, draw() => { title, body, foot }, dirty?, submit?, load?, first? }` */
const LAYERS = []
let layerSeq = 0
const topLayer = () => LAYERS.at(-1)

function openLayer(layer) {
  U.pop = null
  LAYERS.push(Object.assign(layer, { n: ++layerSeq, back: document.activeElement }))
  drawPanel()
  const el = layerEl(layer)
  ;(el.querySelector(layer.first ?? '#close') ?? el.querySelector('#close')).focus()
}
const layerEl = (layer) => document.querySelector(`[data-k="layer-${layer.n}"]`)
function drawPanel() {
  byId('app').inert = LAYERS.length > 0
  paint('panel', LAYERS.map((layer) => {
    const { title, body, foot } = layer.draw(), top = layer === topLayer()
    return h('div', { class: 'layer', 'data-k': `layer-${layer.n}`, inert: !top },
      h('div', { class: 'scrim', onclick: closeLayer }),
      h('div', { class: layer.cls, role: 'dialog', 'aria-modal': 'true', 'aria-label': title },
        h('header', {}, h('h2', {}, title), icoBtn('x', t('common.close'), closeLayer, { id: top && 'close' })),
        h('form', { novalidate: true, onsubmit: (e) => { e.preventDefault(); layer.submit?.() }, onkeydown: (e) => { if (e.key === 'Enter' && (e.metaKey || e.ctrlKey) && !composing(e)) { e.preventDefault(); layer.submit?.() } } },
          h('div', { class: 'body' }, body), foot && h('footer', {}, foot))))
  }))
  tellPlace()
}
async function closeLayer() {
  const layer = topLayer()
  if (!layer || layer.asking) return
  if (layer.dirty?.()) {
    layer.asking = true
    const go = await confirmAsk(t('common.leave_title'), t('common.leave_body'), t('common.leave'), true)
    layer.asking = false
    if (!go) return
  }
  shutLayer(layer)
}
/** Shuts it and what is open over it. */
function shutLayer(layer) {
  const at = LAYERS.indexOf(layer)
  if (at < 0) return
  U.pop = null
  LAYERS.splice(at)
  drawPanel()
  const { back } = layer
  ;(back?.isConnected ? back : document.querySelector(keyOf(back) || 'none'))?.focus({ preventScroll: true })
}
const saveBtn = (text = t('common.save'), extra = {}) => h('button', { class: 'btn accent', type: 'submit', id: 'keep', ...extra }, text)
/** What is said when it was changed somewhere else, with the two ways on. */
const conflictBar = (text, mine, reopen) => [h('p', { class: 'warnbox', role: 'alert' }, text), h('div', { class: 'bar' }, btn(t('day.mine'), mine, '', { id: 'keep-mine' }), btn(t('day.reopen'), reopen, '', { id: 'reopen' }))]
const nowText = (value) => t('day.now', { value: value || '-' })

/** `U.pop` names the one that is open. */
function popover(name, button, make, cls = '') {
  const open = U.pop === name
  button.setAttribute('aria-expanded', String(open))
  button.setAttribute('aria-haspopup', 'true')
  listen(button, 'click', () => {
    U.pop = open ? null : name
    redraw()
    const el = document.querySelector('.pop')
    if (!el) return
    const over = el.getBoundingClientRect().right - (document.documentElement.clientWidth - 12)
    if (over > 0) el.style.left = `${-over}px`
    el.scrollIntoView({ block: 'nearest' })
    el.querySelector('button')?.focus({ preventScroll: true })
  })
  return h('div', { class: 'pop-at', 'data-k': 'at-' + name }, button, open && h('div', { class: 'pop ' + cls, role: 'group', 'data-k': 'pop-' + name, onkeydown: movePop }, make()))
}
function movePop(e) {
  const step = { ArrowDown: 1, ArrowRight: 1, ArrowUp: -1, ArrowLeft: -1 }[e.key]
  if (!step) return
  e.preventDefault()
  const all = [...e.currentTarget.querySelectorAll('button')]
  all[(all.indexOf(document.activeElement) + step + all.length) % all.length]?.focus()
}
function shutPop(back = false) {
  if (!U.pop) return
  const button = document.querySelector(`[data-k="at-${CSS.escape(U.pop)}"] > button`)
  U.pop = null
  redraw()
  if (back) button?.focus()
}
const popItem = (text, work, extra = {}) => h('button', { class: 'item', type: 'button', onclick: () => { shutPop(true); work() }, ...extra }, text)
