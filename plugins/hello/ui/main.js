// The screen: write, check what was read, save, and the list. Everything is drawn from `S` (what is saved) and `U` (what only the screen knows).
let S = null
const U = { rows: null, by: null, busy: false, active: true }
let turn = 0

// ---------- writing ----------
const box = h('textarea', { id: 'text', rows: 3, maxlength: 2000, onkeydown: (e) => { if (e.key === 'Enter' && (e.metaKey || e.ctrlKey) && !e.isComposing) read() } })
function drawComposer() {
  box.placeholder = t('write.placeholder')
  box.setAttribute('aria-label', t('write.label'))
  box.readOnly = U.busy
  put('composer', box, h('div', { class: 'bar' },
    h('span', { class: 'hint' }, t('write.sent_to_ai')), h('span', { class: 'gap' }),
    btn([U.busy && spin(), t(U.busy ? 'write.reading' : 'write.read')], read, 'accent', { id: 'read', disabled: U.busy })))
}
async function read() {
  if (U.busy) return
  U.busy = true
  drawComposer()
  try {
    const { by, rows } = await call('read', { text: box.value })
    U.by = by
    U.rows = rows.map((r) => ({ ...r, on: true }))
    if (!rows.length) { U.rows = null; say(t('check.nobody')) }
  } catch (e) { sayError(e) }
  U.busy = false
  drawComposer()
  drawPreview()
}

// ---------- checking ----------
function drawPreview() {
  if (!U.rows) return put('preview')
  const on = U.rows.filter((r) => r.on).length
  put('preview', h('section', { class: 'card' },
    h('header', {}, h('h2', {}, t('check.title', { n: U.rows.length }))),
    U.by === 'rules' && h('p', { class: 'hint' }, t('check.by_rules')),
    h('div', {}, U.rows.map((r, n) => h('div', { class: 'row' },
      h('input', { type: 'checkbox', checked: r.on, 'aria-label': t('check.include', { name: r.name }), onchange: (e) => { r.on = e.target.checked; drawPreview() } }),
      h('input', { class: 'who' + (r.check ? ' guess' : ''), value: r.name, maxlength: 40, 'aria-label': t('check.name'), title: r.check ? t('check.not_written') : null, oninput: (e) => { r.name = e.target.value } }),
      h('input', { class: 'greeting', value: r.text, maxlength: 200, 'aria-label': t('check.greeting'), oninput: (e) => { r.text = e.target.value } }),
      icoBtn('x', t('check.leave_out'), () => { U.rows.splice(n, 1); if (!U.rows.length) U.rows = null; drawPreview() })))),
    h('div', { class: 'bar' }, h('span', { class: 'gap' }),
      btn(t('check.discard'), () => { U.rows = null; drawPreview() }, 'quiet'),
      btn(t('check.save', { n: on }), save, 'accent', { id: 'save', disabled: !on }))))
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
  put('head', h('h1', {}, t('name')), h('p', { class: 'lead' }, t('description')))
  put('list', h('section', { class: 'card' },
    h('header', {}, h('h2', {}, t('list.title')), S.count > 0 && h('span', { class: 'hint num' }, comma(S.count))),
    S.rows.length ? h('div', {}, S.rows.map(line)) : [h('p', { class: 'empty' }, t('list.empty')), btn(t('sample.load'), () => run(() => call('sample.load')), '', { id: 'load-sample' })]))
}
const line = (g) => h('div', { class: 'row', 'data-id': g.id },
  h('span', { class: 'what' }, g.text || g.name), h('span', { class: 'hint num' }, when(g.at)),
  icoBtn('x', t('list.delete', { name: g.name }), () => remove(g)))
async function remove(g) {
  await run(async () => {
    const { removed } = await call('delete', { ids: [g.id] })
    say(t('list.deleted'), { act: [t('list.undo'), () => run(() => call('restore', { removed }))] })
  })
}

// ---------- the state ----------
async function load() {
  const mine = ++turn
  let s
  try { s = await call('state') } catch (e) {
    if (S) return sayError(e)
    byId('app').hidden = false
    return put('list', h('div', { class: 'card' }, h('p', {}, errorText(e)), btn(t('error.retry'), load)))
  }
  if (mine !== turn) return
  S = s
  draw()
  byId('app').hidden = false
}
/** One change, then what is saved is read again. */
async function run(work) {
  try { await work() } catch (e) { sayError(e) }
  await load()
}
/** What the assistant changes shows up by itself. */
let peeking = false
async function peek() {
  if (!S || !U.active || document.hidden || peeking) return
  peeking = true
  try { if ((await call('rev')).rev !== S.rev) await load() } catch (e) { console.error(e) } finally { peeking = false }
}
setInterval(peek, 2000)
document.addEventListener('visibilitychange', peek)

// ---------- the app ----------
function setTheme(m) {
  document.documentElement.dataset.theme = m.theme || 'light'
  if (!m.tokens_css) return
  const style = byId('tokens') || Object.assign(document.createElement('style'), { id: 'tokens' })
  style.textContent = m.tokens_css
  document.head.prepend(style)
}
addEventListener('message', (e) => {
  if (e.source !== parent) return
  const m = e.data || {}
  if (m.kind === 'init') {
    lang = m.lang || 'en'
    messages = m.locale_messages || {}
    document.documentElement.lang = lang
    document.documentElement.dir = m.dir || 'ltr'
    document.title = t('name')
    setTheme(m)
    U.active = m.active !== false
    drawComposer()
    drawPreview()
    load()
  }
  if (m.kind === 'theme') setTheme(m)
  if (m.kind === 'result' || m.kind === 'confirm_result') settle(m)
  if (m.kind === 'active') { U.active = m.active !== false; peek() }
})
post({ kind: 'ready' })
