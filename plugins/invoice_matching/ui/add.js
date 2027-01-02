// Everything that brings something in: files, text and tables a person copied, and the first question about the AI.
const ACCEPT = { invoice: '.pdf,.png,.jpg,.jpeg,.txt', order: '.pdf,.png,.jpg,.jpeg,.xlsx,.csv,.txt' }
Object.assign(ACCEPT, { extra: ACCEPT.invoice, note: ACCEPT.order })
const AT_ONCE = 20
const LARGEST = 20 * 1024 * 1024

// ---------- the AI ----------
const AI_HELP = { title: 'upload.help_title', body: 'upload.help_body', yes: 'upload.help_with', no: 'upload.help_without' }
/**
 * Whether files and texts may go to the model. The first time the person is asked, and the answer is kept in the limits window.
 * Gives null when they closed the question: then nothing is to be sent at all. Whoever asks meanwhile gets the same answer.
 */
let asking = null
const aiAllowed = (use) => (asking ??= askAi(use).finally(() => { asking = null }))
async function askAi(use = {}) {
  const { title, body, yes, no } = { title: 'upload.ask_title', body: 'upload.ask_body', yes: 'upload.with_ai', no: 'upload.without_ai', ...use }
  if (SHARED.ai != null) return SHARED.ai
  const ai = await new Promise((done) => {
    const pick = (v) => { done(v); w.close(true) }
    const w = openWindow({ id: 'ai-ask', width: 460, closed: () => done(null), draw: () => ({
      title: t(title),
      body: [h('p', {}, t(body)), h('p', { class: 'sub' }, t('upload.ask_later'))],
      foot: [btn(t(no), () => pick(false), '', { id: 'without-ai' }), btn([svg('spark'), t(yes)], () => pick(true), 'main', { id: 'with-ai', autofocus: true })],
    }) })
  })
  if (ai === null) return null
  SHARED.ai = ai
  const { base_locked: _, ...now } = await call('settings.get')
  await call('settings.save', { ...now, ai })
  return ai
}

// ---------- files ----------
let picking = {}
const fileInput = h('input', { type: 'file', id: 'file-input', hidden: true, multiple: true, accept: ACCEPT.invoice, onchange: (e) => {
  const files = [...e.target.files], opts = picking
  e.target.value = ''
  forgetPick()
  if (files.length) sendFiles(files, opts)
}, oncancel: () => forgetPick() })
document.body.append(fileInput)
function forgetPick() { picking = {}; Object.assign(fileInput, { multiple: true, accept: ACCEPT.invoice }) }
/** Opens the file window of the computer. `done(answers)` gets what the server said to each file that was taken. */
function pickFiles({ what = 'invoice', invoice = null, order = null, accept = ACCEPT[what], done = null } = {}) {
  picking = { what, invoice, order, done }
  Object.assign(fileInput, { accept, multiple: what === 'extra' || (what === 'invoice' && invoice == null) })
  fileInput.setAttribute('aria-label', t(what === 'invoice' ? 'tab.upload' : 'order.pick_file'))
  fileInput.click()
}

/** What can be told of a file before it is read. The server looks at what is inside. */
function whyNot(file, what) {
  if (!ACCEPT[what].split(',').some((end) => file.name.toLowerCase().endsWith(end))) return t(what === 'order' || what === 'note' ? 'error.order_type' : 'error.type')
  if (file.size === 0) return t('error.empty_file')
  return file.size > LARGEST ? t('error.too_big') : null
}
let sending = Promise.resolve()
/** Puts files in, one after the other. `items` are files of the browser, or { path, name } of what the app was given. */
async function sendFiles(items, { what = 'invoice', invoice = null, order = null, done = null } = {}) {
  let ai
  try { ai = what === 'invoice' ? await aiAllowed() : undefined } catch (e) { sayError(e); return [] }
  if (ai === null) return []
  const before = sending
  let free
  sending = new Promise((ok) => { free = ok })
  await before
  const added = [], refused = [], same = []
  for (const [i, item] of items.entries()) {
    const why = i >= AT_ONCE ? t('error.too_many_files') : whyNot(item, what)
    if (why) { refused.push({ name: item.name, why }); continue }
    say(t('upload.sending', { name: item.name }), { ms: 600_000 })
    try {
      const from = item.path ? { path: item.path, name: item.name } : { name: item.name, data: await base64(item) }
      const r = await call('file.add', { ...from, what, invoice, order, ...(ai !== undefined && { ai }) })
      if (r.same) same.push({ name: item.name, id: r.same.id })
      else { added.push(r); if (what === 'invoice' && invoice == null) reread() }
    } catch (e) { refused.push({ name: item.name, why: errorText(e) }) }
  }
  put('say')
  free()
  tellSent(added, refused, same, what === 'invoice' && invoice == null)
  reread()
  if (added.length) await done?.(added)
  return added
}
function tellSent(added, refused, same, asInvoices) {
  const see = (id) => goTo(`invoices/${id}`)
  if (refused.length + same.length > 1 || (added.length && refused.length + same.length)) {
    const w = openWindow({ id: 'refused', width: 520, draw: () => ({
      title: t('upload.refused_title'),
      body: [added.length > 0 && asInvoices && h('p', {}, t('upload.added', { n: added.length })),
        h('ul', { class: 'refused' }, refused.map((r) => h('li', {}, svg('look'), h('span', {}, t('upload.refused', r)))),
          same.map((s) => h('li', {}, svg('copy'), h('span', {}, t('upload.same', s)), btn(t('upload.see'), () => see(s.id), 'small'))))],
      foot: btn(t('act.close'), () => w.close(), 'main'),
    }) })
  } else if (refused.length) say(t('upload.refused', refused[0]), { error: true })
  else if (same.length) say(t('upload.same', same[0]), { act: [t('upload.see'), () => see(same[0].id)], ms: 9000 })
  else if (added.length && asInvoices) say(t('upload.added', { n: added.length }), HERE.at === 'invoices' ? {} : { act: [t('act.open'), () => goTo('invoices')] })
}

// ---------- text ----------
function openPaste() {
  let text = '', error = ''
  const go = async () => {
    if (!text.trim()) { error = t('error.nothing'); return w.redraw() }
    const ai = await aiAllowed()
    if (ai === null) return
    try { await call('invoice.paste', { text, ai }) } catch (e) { error = errorText(e); return w.redraw() }
    text = ''
    w.close(true)
    say(t('reading.waits'))
    if (HERE.at === 'invoices') await reread()
    else await goTo('invoices')
  }
  const w = openWindow({ id: 'paste-window', width: 640, keep: () => !!text.trim(), draw: () => ({
    title: t('upload.paste_title'),
    body: [labeled(t('upload.paste_label'), h('textarea', { class: 'field', id: 'paste-text', rows: 12, value: text, oninput: (e) => { text = e.target.value } })), badLine(error)],
    foot: [btn(t('act.cancel'), () => w.close()), workBtn(t('upload.paste_go'), go, 'main', { id: 'paste-go' })],
  }) })
}
/** Brings what a window has to say into view: its fields can be longer than the window. */
const inView = (el) => { requestAnimationFrame(() => el.scrollIntoView({ block: 'nearest' })); return el }
const badLine = (text) => text && inView(h('p', { class: 'bad', role: 'alert' }, svg('look'), h('span', {}, text)))

// ---------- tables ----------
const TABLE_FIELDS = {
  invoice: ['text', 'part_no', 'qty', 'unit', 'price', 'discount', 'amount'], order: ['text', 'part_no', 'qty', 'unit', 'price', 'discount', 'amount', 'received'],
  cost: ['ship', 'voyage', 'kind', 'first', 'revised', 'before'],
}
const columnName = (as) => (as ? t(as === 'received' ? 'field.received_qty' : `field.${as}`) : t('table.skip'))
/** A table copied from a sheet or a mail: read, shown as it was understood, and given to `done(lines)`. */
function openPasteTable({ kind, currency = '', done }) {
  let text = '', error = '', read = null
  const look = async (columns) => {
    if (!text.trim()) { error = t('error.nothing'); return w.redraw() }
    try { read = await call('table.read', { text, kind, currency, ...(columns && { columns }) }); error = '' } catch (e) { error = errorText(e) }
    w.redraw()
  }
  const add = async () => {
    try { await done(read.lines) } catch (e) { error = errorText(e); return w.redraw() }
    w.close(true)
  }
  const meaning = (c) => h('select', { class: 'field', 'aria-label': `${t('table.which')} ${c.head || c.i + 1}`, onchange: (e) => look(read.columns.map((x) => (x.i === c.i ? e.target.value : x.as))) },
    ['', ...TABLE_FIELDS[kind]].map((as) => h('option', { value: as, selected: as === c.as }, columnName(as))))
  const shown = () => [h('p', { class: read.ask ? 'note look' : 'sub' }, t('table.which')),
    h('div', { class: 'scroll framed' }, h('table', { class: 'read-table' }, h('thead', {}, h('tr', {}, read.columns.map((c) => h('th', { scope: 'col' }, meaning(c), c.head && h('small', { class: 'cut' }, c.head))))),
      h('tbody', {}, read.rows.map((row) => h('tr', {}, row.map((x) => h('td', {}, h('span', { class: 'two' }, x)))))))),
    h('p', { role: 'status' }, read.lines.length ? t('table.check', { n: read.lines.length }) : t('table.none'))]
  const w = openWindow({ id: 'table-window', width: 720, keep: () => !!text.trim(), draw: () => ({
    title: t(kind === 'cost' ? 'cost.paste' : 'table.title'),
    body: [read ? shown() : labeled(t('table.label'), h('textarea', { class: 'field mono', id: 'table-text', rows: 10, value: text, oninput: (e) => { text = e.target.value } }),
      kind === 'cost' && TABLE_FIELDS.cost.map(columnName).join(', ')), badLine(error)],
    foot: read
      ? [btn(t('act.back'), () => { read = null; error = ''; w.redraw() }), h('span', { class: 'gap' }), workBtn(t('act.add'), add, 'main', { id: 'table-add', disabled: !read.lines.length })]
      : [btn(t('act.cancel'), () => w.close()), workBtn(t('order.read'), () => look(), 'main', { id: 'table-read' })],
  }) })
}
