// The app's messages and the keys.
/** `…?screen=orders&step=buy` opens that screen with those conditions. */
function useRoute(route) {
  const q = typeof route === 'object' && route ? route : Object.fromEntries(new URLSearchParams(String(route || '').split('?')[1] || ''))
  const { screen, ...set } = q
  if (!screen || !SCREENS[screen]) return false
  open(screen, Object.keys(set).length && !SCREENS[screen].under ? set : undefined)
  return true
}
const typing = () => ['INPUT', 'TEXTAREA', 'SELECT'].includes(document.activeElement?.tagName) && document.activeElement.type !== 'checkbox'
function refreshQuietly() { if (UI.active && M.base && !typing() && !HOLD.compose && !BUSY.size) load() }

addEventListener('keydown', (e) => {
  if (HOLD.compose || e.isComposing) return
  if (e.key === 'F2') { e.preventDefault(); document.querySelector('main [data-search]')?.click() }
  if (e.key !== 'Escape') return
  if (UI.pops.length) closePop()
  else if (UI.fx) { UI.fx = false; draw() }
})
addEventListener('click', (e) => { if (UI.fx && e.target.isConnected && !e.target.closest('.fxbox')) { UI.fx = false; draw() } })
setInterval(refreshQuietly, 60000)
start({
  init(m) {
    UI.active = m.active !== false
    byId('app').hidden = false
    // The app says `init` again when the language changes: the screens stay as they are.
    const route = JSON.stringify(m.route ?? null), again = UI.route === route
    UI.route = route
    placeFrom(m)
    if (again || !useRoute(m.route)) { draw(); load() }
  },
  reload: () => readLists(),
  route(m) { if (!useRoute(m.route)) placeFrom(m) },
  files(m) { if (m.items?.length) SCREENS[UI.cur].files ? SCREENS[UI.cur].files(m.items) : toast(t('common.no_drop'), 'info') },
  tick: refreshQuietly,
  active(m) { UI.active = m.active !== false; refreshQuietly() },
})
