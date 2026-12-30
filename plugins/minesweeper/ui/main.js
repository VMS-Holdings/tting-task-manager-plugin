// The screen around the board. `S` is what the server keeps; `U` is what only the screen knows.
let S = null
const U = { flags: false, active: true, focused: document.hasFocus(), ms: 0, since: null }

// ---------- the clock ----------
// It runs while the game is on and the window is in use, and goes to the server with every press and once a second.
const elapsed = () => Math.floor(U.ms + (U.since === null ? 0 : performance.now() - U.since))
function setClock() {
  U.ms = elapsed()
  U.since = S?.game.state === 'playing' && U.active && U.focused && !document.hidden && !byId('setup').open ? performance.now() : null
  drawClock()
}
function drawClock() {
  const node = byId('clock')
  if (!node) return
  const text = clockText(U.ms === 0 && U.since === null ? 0 : elapsed())
  if (node.textContent !== text) node.textContent = text
  const paused = S.game.state === 'playing' && U.since === null
  const box = node.parentElement
  if (box.dataset.paused === String(paused)) return
  box.dataset.paused = paused
  node.setAttribute('aria-label', t(paused ? 'bar.paused' : 'bar.time'))
  box.firstChild.replaceWith(line(paused ? 'pause' : 'timer', 20))
}
const keep = () => { if (S?.game.state === 'playing') call('keep', { game: S.game.id, ms: elapsed() }).catch((e) => console.error(e)) }
setInterval(drawClock, 200)
setInterval(() => { if (U.since !== null) keep() }, 1000)
function inUse(now) {
  Object.assign(U, now)
  const ran = U.since !== null
  setClock()
  if (ran && U.since === null) keep()
  peek()
}
document.addEventListener('visibilitychange', () => inUse({}))
addEventListener('blur', () => inUse({ focused: false }))
addEventListener('focus', () => inUse({ focused: true }))

// ---------- drawing ----------
function drawTop() {
  put('top',
    h('div', { class: 'levels', role: 'group', 'aria-label': t('level.label') }, S.levels.map((l) =>
      h('button', { type: 'button', 'data-id': l.id, 'aria-pressed': l.id === S.game.level, title: `${l.wide}×${l.high}`, onclick: () => fresh(l.id) },
        t(`level.${l.id}`)))),
    h('div', { class: 'tools' },
      btn([line('flag'), t('mode.flags')], () => { U.flags = !U.flags; drawTop(); byId('mode').focus() }, 'toggle', { id: 'mode', 'aria-pressed': U.flags, title: t('mode.about') }),
      btn([line('setup', 18)], () => openSetup(S.skin, { choose: (skin) => act(() => ['skin', { skin }]), moved: () => inUse({}) }), 'square', { id: 'setup-open', 'aria-label': t('setup.title'), title: t('setup.title') })))
  byId('panel').classList.toggle('flags', U.flags)
}
function drawBar() {
  const { left, state } = S.game
  const classic = S.skin === 'classic'
  put('bar',
    h('span', { class: 'count num', role: 'img', 'aria-label': t('bar.left', { n: left }) }, shape(S.skin, 'mine'), h('span', { id: 'left' }, classic ? `${left < 0 ? '-' : ''}${String(Math.abs(left)).padStart(left < 0 ? 2 : 3, '0')}` : comma(left))),
    btn(classic ? face(state) : t('bar.new'), () => fresh(S.game.level), 'key', { id: 'new', ...(classic && { 'aria-label': t('bar.new'), title: t('bar.new') }) }),
    h('span', { class: 'count num end' }, line('timer', 20), h('span', { id: 'clock', role: 'timer', 'aria-label': t('bar.time') })))
  drawClock()
}
function ending() {
  const { state, ms, best, helped } = S.game
  const time = clockText(ms, true)
  if (state === 'lost') {
    // The mines are shown by now, so what is still covered was safe.
    const left = [...S.game.cells].filter((c) => c === '#').length
    const wrong = S.game.lost_by === null ? 0 : around(S.game.lost_by).filter((i) => S.game.cells[i] === 'W').length
    return [shape(S.skin, 'mine'), h('span', { class: 'said-end' }, h('strong', {}, wrong ? t('end.wrong', { n: wrong }) : t('end.lost')), left > 0 && h('span', {}, t('end.left', { n: left })))]
  }
  if (helped) return [shape(S.skin, 'flag'), h('span', {}, t('end.helped'))]
  return [shape(S.skin, 'flag'), h('span', { class: 'said-end' }, h('strong', {}, t('end.won', { time })), best && h('span', { class: 'tag' }, t('end.best')))]
}
function drawFoot() {
  const { state, level } = S.game
  const r = S.records[level]
  // Written only when it says something new, so that a screen reader reads it once.
  const said = JSON.stringify([S.game.id, state, lang, S.skin])
  if (byId('line').dataset.said !== said) {
    byId('line').dataset.said = said
    byId('foot').dataset.state = state
    put('line', over() ? ending() : t(state === 'new' ? 'how.start' : 'how.play'))
  }
  put('after', S.back && btn([line('back'), t('bar.back')], goBack, 'small', { id: 'back' }))
  const record = (id, name, text) => h('div', {}, h('dt', {}, t(name)), h('dd', { class: 'num', id }, text))
  put('records',
    r.best_ms !== null && record('best', 'record.best', clockText(r.best_ms, true)),
    r.played > 0 && record('games', 'record.games', t('record.won_of', { won: r.won, played: r.played })))
}
/** Takes what the server says. The clock of the same game never goes back. */
function show(s, from = null) {
  const same = S?.game.id === s.game.id
  const playing = s.game.state === 'playing'
  // The game that is left keeps the time it was left at.
  if (S && !same) keep()
  if (!same || !playing) { U.ms = s.game.ms; U.since = null } else { U.ms = Math.max(elapsed(), s.game.ms); if (U.since !== null) U.since = performance.now() }
  S = s
  byId('app').dataset.skin = s.skin
  drawTop()
  drawBar()
  drawBoard(s.game, s.skin, from)
  drawFoot()
  setClock()
  byId('app').hidden = false
  fit()
}

// ---------- playing ----------
let turn = 0
let line_up = Promise.resolve()
/**
 * Presses run one after another in the order they were made, however fast they come. `what` is asked when its turn comes, since the
 * press before it may have changed the cell. A press on a board that is gone by then does nothing.
 */
function act(what, from = null) {
  const sent = { game: S.game.id, ms: elapsed() }
  const mine = ++turn
  line_up = line_up.then(async () => {
    const [method, args] = (S.game.id === sent.game && what()) || []
    if (!method) return
    try {
      const s = await call(method, { ...sent, ...args })
      // The answer to an older press still counts; an older reading of the state does not.
      if (mine >= turn || s.rev >= S.rev) drawAround(() => show(s, from))
    } catch (e) { sayError(e) }
  })
  return line_up
}
const fresh = (level) => act(() => ['new', { level }])
const goBack = async (e) => { await act(() => ['back']); if (e.isTrusted) focusCell(GRID.at) }
const over = () => S.game.state === 'won' || S.game.state === 'lost'
const flag = (at, own) => act(() => !over() && '#F'.includes(S.game.cells[at]) && ['flag', { at, helped: !own }], at)
function press(at, own) {
  const { flags } = U
  act(() => {
    const c = S.game.cells[at]
    if (over()) return null
    if (isNumber(c)) return ['around', { at, helped: !own }]
    if (flags) return '#F'.includes(c) && ['flag', { at, helped: !own }]
    return c === '#' && ['open', { at, helped: !own }]
  }, at)
}
listenBoard({ press, flag })

// ---------- the state ----------
async function load() {
  const mine = ++turn
  try {
    const s = await call('state')
    if (mine === turn) show(s)
  } catch (e) {
    if (S) return sayError(e)
    byId('app').hidden = false
    put('line', errorText(e))
    put('after', btn(t('error.retry'), load, 'small'))
  }
}
/** An assistant outside the app has nobody to say that it changed something, so the screen looks too. */
let peeking = false
async function peek() {
  if (!S || !U.active || document.hidden || peeking) return
  peeking = true
  try { if ((await call('rev')).rev > S.rev) await refresh() } catch (e) { console.error(e) } finally { peeking = false }
}
setInterval(peek, 2000)

// ---------- the app ----------
start({
  init(m) {
    U.active = m.active !== false
    load()
  },
  async reload() {
    const mine = ++turn
    const s = await call('state')
    return () => { if (mine === turn && (!S || s.rev >= S.rev)) show(s) }
  },
  active(m) { inUse({ active: m.active !== false }) },
})
