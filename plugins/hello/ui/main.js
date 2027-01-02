// The screen: write, check what was read, save, and the list. Everything is drawn from `S` (what is saved) and `U` (what only the screen knows).
let S = null
const U = { rows: null, by: null, reading: null, running: false, active: true, shown: 0 }
let turn = 0

// ---------- writing ----------
const box = h('textarea', { id: 'text', rows: 3, onkeydown: (e) => { if (e.key === 'Enter' && (e.metaKey || e.ctrlKey) && !e.isComposing) read() } })
function drawComposer() {
  const busy = !!U.reading
  box.placeholder = t('write.placeholder')
  box.readOnly = busy
  put('composer', h('label', { for: 'text' }, t('write.label')), box, h('div', { class: 'bar' },
    h('span', { class: 'hint' }, t('write.sent_to_ai')), h('span', { class: 'gap' }),
    busy && btn(t('write.stop'), stop, 'quiet', { id: 'stop' }),
    btn([busy && spin(), t(busy ? 'write.reading' : 'write.read')], read, 'accent', { id: 'read', disabled: busy })))
}
const onButton = (id) => document.activeElement === byId(id)
/** A model may take a minute. Whoever stops waiting goes on writing, and an answer that comes after that is not drawn. */
async function read() {
  if (U.reading) return
  const mine = U.reading = {}
  const pressed = onButton('read')
  unsay()
  drawAround(drawComposer)
  if (pressed) byId('stop').focus()
  const answer = await call('read', { text: box.value }).catch((error) => ({ error }))
  if (U.reading !== mine) return
  U.reading = null
  if (answer.error) sayError(answer.error)
  else if (!answer.rows.length) say(t('check.nobody'))
  else Object.assign(U, { by: answer.by, rows: answer.rows.map((r) => ({ ...r, on: true })) })
  // The button that had the focus goes away: on to what comes next.
  const waited = onButton('stop')
  drawAround(drawComposer)
  drawPreview()
  if (waited) toCheck()
}
const toCheck = () => (document.querySelector('#preview .who') ?? byId('read')).focus()
function stop() {
  U.reading = null
  drawComposer()
  box.focus()
}

// ---------- checking ----------
function drawPreview() {
  if (!U.rows) return put('preview')
  const on = U.rows.filter((r) => r.on).length
  put('preview', h('section', { class: 'card' },
    h('header', {}, h('h2', {}, t('check.title', { n: U.rows.length }))),
    U.by === 'rules' && h('p', { class: 'hint' }, t('check.by_rules')),
    h('div', {}, U.rows.map((r, n) => h('div', { class: 'row', 'data-id': n },
      h('input', { type: 'checkbox', checked: r.on, 'aria-label': t('check.include', { name: r.name }), onchange: (e) => { r.on = e.target.checked; drawAround(drawPreview) } }),
      h('input', { class: 'who' + (r.check ? ' guess' : ''), value: r.name, maxlength: S?.limits.name, 'aria-label': t('check.name'), title: r.check ? t('check.not_written') : null, oninput: (e) => { r.name = e.target.value } }),
      h('textarea', { class: 'greeting', rows: 2, value: r.text, maxlength: S?.limits.text, 'aria-label': t('check.greeting'), oninput: (e) => { r.text = e.target.value } })))),
    h('div', { class: 'bar' }, !on && h('span', { class: 'hint' }, t('check.none')), h('span', { class: 'gap' }),
      btn(t('check.discard'), discard, 'quiet'),
      btn(t('check.save', { n: on }), save, 'accent', { id: 'save', disabled: !on }))))
}
function discard() {
  const { rows } = U
  U.rows = null
  drawPreview()
  box.focus()
  say(t('check.discarded'), { act: [t('list.undo'), () => { unsay(); U.rows = rows; drawPreview(); toCheck() }] })
}
async function save() {
  const rows = U.rows.filter((r) => r.on).map(({ name, text }) => ({ name, text }))
  await run(async () => {
    const { batch } = await call('add', { rows })
    U.rows = null
    box.value = ''
    drawPreview()
    say(t('list.saved', { n: rows.length }), { act: [t('list.undo'), () => run(() => call('undo', { batch }))] })
  })
}

// ---------- the list ----------
const when = (at) => new Intl.DateTimeFormat(lang, { dateStyle: 'medium', timeStyle: 'short' }).format(at)
function draw() {
  put('banner', S.sample > 0 && h('div', { class: 'banner' }, h('span', {}, t('sample.on')), btn(t('sample.clear'), () => run(() => call('sample.clear')), 'small', { id: 'clear-sample' })))
  put('head', h('h1', {}, t('name')))
  box.maxLength = S.limits.note
  put('list', h('section', { class: 'card' },
    h('header', {}, h('h2', {}, t('list.title'))),
    S.rows.length ? h('div', {}, S.rows.map(line)) : [h('p', { class: 'empty' }, t('list.empty')), btn(t('sample.load'), () => run(() => call('sample.load')), '', { id: 'load-sample' })],
    S.rows.length < S.count && h('div', { class: 'bar' }, h('span', { class: 'hint num' }, `${comma(S.rows.length)} / ${comma(S.count)}`), h('span', { class: 'gap' }), btn(t('list.more'), showOlder, 'small', { id: 'more' }))))
}
function showOlder() {
  const n = S.rows.length
  return run(() => { U.shown = n + S.limits.rows }, () => document.querySelectorAll('#list .icon')[n] ?? box)
}
const line = (g) => h('div', { class: 'row', 'data-id': g.id },
  g.name && h('span', { class: 'name' }, g.name), h('span', { class: 'what' }, g.text), h('span', { class: 'hint num' }, when(g.at)),
  icoBtn('x', t('list.delete', { name: g.name }), () => remove(g)))
async function remove(g) {
  const n = S.rows.indexOf(g)
  await run(async () => {
    const { removed } = await call('delete', { ids: [g.id] })
    // The assistant may have been first.
    if (removed.length) say(t('list.deleted'), { act: [t('list.undo'), () => run(() => call('restore', { removed }))] })
  }, () => document.querySelectorAll('#list .icon')[Math.min(n, S.rows.length - 1)] ?? box)
}

// ---------- the state ----------
const saved = () => call('state', { shown: U.shown })
async function load() {
  const mine = ++turn
  let s
  try { s = await saved() } catch (e) {
    if (S) return sayError(e)
    byId('app').hidden = false
    return put('list', h('div', { class: 'card' }, h('p', {}, errorText(e)), btn(t('error.retry'), load)))
  }
  if (mine !== turn) return
  S = s
  drawAround(draw)
  byId('app').hidden = false
}
/** One change at a time, then what is saved is read again. A second press while it runs does nothing.
 * When the button that was pressed is gone after that, whoever uses the keyboard goes on from `next`. */
async function run(work, next = () => box) {
  if (U.running) return
  U.running = true
  const at = document.activeElement
  unsay()
  try { await work() } catch (e) { sayError(e) }
  await load()
  if (at !== document.body && document.activeElement === document.body) next().focus()
  U.running = false
}
/** The app says when its assistant has changed something. An assistant outside the app has nobody to say it, so the screen looks too. */
let peeking = false
let timer
async function peek() {
  if (!S || peeking) return
  peeking = true
  try { if ((await call('rev')).rev !== S.rev) await refresh() } catch (e) { console.error(e) } finally { peeking = false }
}
/** Only while somebody can see the screen. */
function watch() {
  clearInterval(timer)
  if (!U.active || document.hidden) return
  peek()
  timer = setInterval(peek, 2000)
}
document.addEventListener('visibilitychange', watch)

// ---------- the app ----------
start({
  init(m) {
    U.active = m.active !== false
    drawComposer()
    drawPreview()
    load()
    watch()
  },
  async reload() {
    const mine = ++turn
    const s = await saved()
    return () => { if (mine === turn) { S = s; draw() } }
  },
  active(m) { U.active = m.active !== false; watch() },
})
