// The panel at the side. Its boxes are made once; what the server says is painted around them.
let P = null
/** WebKit does not focus a button that is pressed, so the way back is remembered here. */
let pressed = null
addEventListener('click', (e) => { if (!P) pressed = spot(e.target.closest?.('button')) }, true)
/**
 * `ready` says whether it can be saved, `dirty` whether something would be lost, `refresh` runs when what is kept has changed.
 * `goal`: the panel shows this goal, so it is a place. The others are dialogs.
 */
function openPanel({ title, name, body, foot = [], save, enter = false, first, goal = null, ...p }) {
  const back = P ? P.back : spot(document.activeElement) ?? pressed
  P?.leave?.()
  const me = P = { ready: () => true, dirty: () => false, refresh() {}, ...p, back, saving: false }
  me.button = h('button', { class: 'btn accent', type: 'submit', id: save.id })
  me.label = (text) => { me.button.textContent = text }
  me.label(t(save.text))
  me.paint = () => { me.button.disabled = me.saving || !me.ready() }
  const onkeydown = (e) => { if (!enter && e.key === 'Enter' && e.target.matches('input')) e.preventDefault() }
  byId('app').inert = true
  put('panel', h('div', { class: 'scrim', onclick: closePanel }), h('div', { class: 'sheet', role: 'dialog', 'aria-modal': 'true', 'aria-label': name ? `${title}, ${name}` : title },
    h('header', {}, h('div', { class: 'what' }, h('h2', {}, title), name && h('p', { class: 'sub' }, name)), icoBtn('x', t('goal.close'), closePanel, { id: 'close' })),
    h('form', { novalidate: true, onkeydown, onsubmit: (e) => { e.preventDefault(); submitPanel(me) } }, body, h('footer', {}, foot, h('span', { class: 'gap' }), me.button))))
  me.paint()
  if (first) first.focus()
  else byId('close').focus()
  U.goal = goal
  markPlace(placeOf())
  return me
}
async function submitPanel(me) {
  if (me.saving || me.button.disabled) return
  me.saving = true
  me.paint()
  try { await me.submit() } catch (e) { P === me && me.refused ? me.refused(e) : sayError(e) } finally {
    me.saving = false
    if (P === me) me.paint()
  }
}
/** Asks once before something that was not saved is lost. */
async function mayLeave() {
  const me = P
  if (!me) return true
  if (me.asking || me.saving) return false
  if (!me.dirty()) return true
  me.asking = true
  const go = await confirmAsk(t('goal.close_title'), t('goal.close_ask'), t('goal.close_yes'), true)
  me.asking = false
  return go && P === me
}
async function closePanel() { if (P && await mayLeave()) shutPanel() }
function shutPanel() {
  const back = P?.back
  P?.leave?.()
  P = null
  byId('app').inert = false
  put('panel')
  ;(back && document.querySelector(back) || byId('open-split') || box).focus({ preventScroll: true })
  U.goal = null
  markPlace(placeOf())
}
/** Saved from a panel: it closes, the screen is read again, and the save can be taken back. */
async function savedPanel(text, r) {
  shutPanel()
  await load()
  sayUndo(text, r)
}
/** A change made on the spot, without a panel of its own. */
const change = (key, work, text) => once(key, async () => {
  const r = await work()
  await load()
  sayUndo(text(), r)
})
