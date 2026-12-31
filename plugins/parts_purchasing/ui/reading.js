// A text somebody sent, read into the fields of a document. Nothing is saved here: `done` gets what was read.
const READ_FILES = '.xlsx,.csv,.txt,.eml,.pdf'

/** The text it was read from. `show(quote)` marks a passage and brings it into sight. */
function sourceBox(text, quote) {
  const box = h('div', { class: 'source', tabindex: 0, role: 'region', 'aria-label': t('reading.source') })
  box.show = (q) => {
    const at = q ? text.indexOf(q) : -1
    if (at < 0) return box.replaceChildren(text)
    const mark = h('mark', {}, q)
    box.replaceChildren(text.slice(0, at), mark, text.slice(at + q.length))
    if (box.isConnected) box.scrollTo({ top: mark.offsetTop - box.offsetTop - box.clientHeight / 3, behavior: 'instant' })
  }
  box.show(quote)
  return box
}
/** Who read it, beside the title of the window that shows the result. */
const readTag = (by) => (by === 'model' ? state(t('reading.by_model'), 'sea') : state(t('reading.by_rules'), 'wait'))
const rulesNote = (by) => by === 'rules' && h('p', { class: 'hint wait' }, t('reading.rules_note'))
/** A number the text does not have: the field says so until something is typed. */
function unsureField(node, unsure) {
  if (!unsure) return node
  const control = node.querySelector('input, select')
  const note = h('span', { class: 'bad' }, t('reading.unsure'))
  control.setAttribute('aria-invalid', 'true')
  node.append(note)
  control.addEventListener('input', () => { note.remove(); control.removeAttribute('aria-invalid') }, { once: true })
  return node
}

/** `kind`: request, quote (`id` of the asked supplier), answer or delivery (`id` of the order). */
function readWin({ kind, id = null, title, ship = null, done }) {
  let text = '', file = null, busy = null, failed = null, turn = 0
  const area = h('textarea', { id: 'read-text', rows: 9, 'data-first': true, 'aria-label': t('reading.text'), placeholder: t(`reading.hint_${kind}`), oninput: (e) => { text = e.target.value; fresh() } })
  const has = () => !!file || !!text.trim()
  const fresh = () => { go1.disabled = !has() || !!busy }
  const take1 = (f) => { file = f; failed = null; win.draw() }
  const stop = () => { turn++; busy = null; win.draw() }
  async function read(rules = false) {
    if (!has() || busy) return
    const mine = ++turn
    failed = null
    busy = file ? 'file' : 'text'
    win.draw()
    try {
      const token = file ? await sendFile(file) : null
      if (mine !== turn) return
      const r = await call('read', { kind, id, ship, ...(token ? { token } : { text }), rules })
      if (mine !== turn) return
      busy = null
      if (r.stale) {
        win.draw()
        if (await confirmAsk(t('reading.stale_title'), t('reading.stale_body'), t('reading.again')) && mine === turn) read(rules)
        return
      }
      await win.close(true)
      done(r)
    } catch (e) {
      if (mine !== turn) return
      busy = null; failed = errText(e)
      win.draw()
    }
  }
  const go1 = btn(t('reading.go'), () => read(), 'main', { id: 'read-go', disabled: true })
  const zone = dropZone(t('reading.file'), (f) => take1(f), { accept: READ_FILES })
  const win = openWin({
    title: () => title ?? t(`reading.title_${kind}`), w: 600, dirty: () => !!text.trim() || !!file, onclose: () => { turn++ },
    body: () => {
      area.readOnly = !!busy
      return h('div', { class: 'reading' },
        file ? h('div', { class: 'chips' }, h('span', { class: 'chip' }, svg('clip', 14), h('span', { class: 'clip' }, file.name)), !busy && icoBtn('x', t('reading.file_out'), () => { file = null; win.draw() })) : area,
        busy && h('div', { class: 'waitbox', role: 'status' }, spin(), h('span', {}, h('b', {}, t(`reading.busy_${kind}`)), h('span', { class: 'sub', style: 'display:block' }, t('reading.busy_note'))), h('span', { class: 'gap' }), btn(t('common.stop'), stop)),
        failed && h('div', { class: 'trouble', role: 'alert' }, h('span', {}, failed), h('span', { class: 'gap' }), btn(t('reading.with_rules'), () => read(true)), btn(t('error.retry'), () => read())))
    },
    foot: () => { fresh(); return [!busy && !file && zone, h('span', { class: 'gap' }), h('span', { class: 'sub' }, t('reading.sends')), go1] },
  })
  win.box.addEventListener('dragover', (e) => e.preventDefault())
  win.box.addEventListener('drop', (e) => { if (busy || !e.dataTransfer.files[0]) return; e.preventDefault(); take1(e.dataTransfer.files[0]) })
}
