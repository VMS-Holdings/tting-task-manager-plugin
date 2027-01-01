// Where the person is, and drawing it.
const PATHS = [
  [/^inbox$/, () => ['inbox', {}]],
  [/^templates$/, () => ['templates', {}]],
  [/^trash$/, () => ['trash', {}]],
  [/^ship\/(\d+)\/settings$/, (m) => ['ship', { ship: +m[1] }]],
  [/^ship\/(\d+)\/report\/(\d+)$/, (m) => ['report', { ship: +m[1], id: +m[2] }]],
  [/^ship\/(\d+)\/report\/new-(dep|noon|arr)$/, (m) => ['report', { ship: +m[1], id: null, kind: m[2] }]],
  [/^ship\/(\d+)\/voyage\/(\d+)$/, (m) => ['voyage', { ship: +m[1], first: +m[2] }]],
  [/^ship\/(\d+)$/, (m) => ['home', { ship: +m[1] }]],
]
function setPlace(path) {
  const hit = PATHS.map(([re, make]) => [re.exec(path), make]).find(([m]) => m)
  const [name, args] = hit ? hit[1](hit[0]) : ['home', {}]
  SCREENS[NOW.name]?.leave?.(NOW.args)
  Object.assign(NOW, { name, args, path: hit ? path : '' })
}
let turn = 0
/** Reads what the place needs and draws it. */
async function show(instead = false) {
  const mine = ++turn
  try {
    const draw = await read()
    if (mine !== turn) return
    draw()
    markPlace(NOW.path, instead)
  } catch (e) {
    if (mine !== turn) return
    if (/error\.gone/.test(e?.message) && NOW.path) { sayError(e); return go('') }
    put('app', h('div', { class: 'empty', id: 'failed' }, h('p', {}, errorText(e)), btn(t('c.try_again'), () => show())))
  }
}
async function read() {
  const { name, args } = NOW
  const [state, data] = await Promise.all([call('state'), SCREENS[name].load?.(args)])
  NOW.state = state
  // Read for a place the person has left meanwhile: read once more for the one they are at.
  return () => { if (NOW.args === args) put('app', SCREENS[name].draw(data, args)); else refresh() }
}
/** The one way to another screen. `instead`: the one before is over. */
function go(path, instead = false) {
  DLG?.close()
  POP?.()
  setPlace(path)
  return show(instead)
}
onPlace((at) => { DLG?.close(); POP?.(); setPlace(at); show() })
addEventListener('resize', () => POP?.())
addEventListener('keydown', (e) => {
  if (DLG || e.isComposing || e.defaultPrevented) return
  SCREENS[NOW.name]?.keys?.(e, NOW.args)
})
start({
  init(m) { placeFrom(m); show() },
  route: placeFrom,
  reload: () => {
    const { args, path } = NOW
    return read().catch((e) => {
      // A tool has deleted what stands here.
      if (!/error\.gone/.test(e?.message) || !path) throw e
      if (NOW.args === args) { sayError(e); go('') }
    })
  },
  files(m) { SCREENS[NOW.name]?.files?.(m) },
})
