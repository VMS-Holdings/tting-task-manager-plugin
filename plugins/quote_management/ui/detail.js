// One document beside its list: what to do with it next, its paper, its comments and history, and mail.
const D = { id: null, doc: null, paper: null, folds: {} }

/** Reads the document of the place. A deleted one leaves `doc` empty. */
async function readDetail(id) {
  const [doc, paper] = await Promise.all([call('docs.get', { id }), call('paper', { id, as: 'own' })])
  return () => Object.assign(D, { id, doc, paper })
}
async function drawDetail(id, box) {
  const mine = here(), done = waitingIn(box)
  if (D.id !== id) D.folds = {}
  let keep
  try { keep = await readDetail(id) } catch (e) {
    if (mine()) box.replaceChildren(h('div', { class: 'doc-head' }, h('span', { class: 'gap' }), icoBtn('x', t('close'), () => go(U.at.split('/')[0]))), h('div', { class: 'empty', role: 'alert' }, h('p', {}, errorText(e))))
    return
  } finally { done() }
  if (!mine()) return
  keep()
  const { kind, number, customer_name: name } = D.doc
  S.recent = [{ owner: 'doc', id, kind, number, name }, ...S.recent.filter((r) => r.owner !== 'doc' || r.id !== id)].slice(0, 10)
  paintDetail()
}
const kindAt = (doc) => PLACES[doc.kind]
const may = (doc, what) => doc.can.includes(what)
const closeDetail = (doc) => go(kindAt(doc))
/** Changes the document that is open and says so, with a way back when there is one. */
const setStatus = (doc, to) => (e) => change('docs.status', { ids: [doc.id], to, revs: revsOf([doc]) }, t(`detail.now.${to}`), e?.currentTarget)

function paintDetail() {
  const { doc } = D
  if (!byId('doc-side') || !doc) return
  put('doc-side',
    h('div', { class: 'doc-head' }, icoBtn('left', t('detail.to_list'), () => closeDetail(doc), { class: 'back' }), h('h1', { id: 'doc-title', class: 'clip', title: doc.number }, doc.number), h('span', { class: 'gap' }),
      btn([svg('chat'), h('span', { class: 'wide-only' }, t('comments.title'))], () => openComments('doc', doc.id), 'quiet small', { id: 'comments', 'aria-label': t('comments.title') }),
      icoBtn('x', t('close'), () => closeDetail(doc), { class: 'wide-only' })),
    h('div', { class: 'tools', id: 'tools' }, tools(doc)),
    h('div', { class: 'scroll doc-scroll', id: 'doc-scroll' }, bands(doc), folds(doc), drawPaper(D.paper), besides(doc)))
}
/** What the server lets a person do with the document now. What it keeps back for a reason stays, off, with the reason. */
const deed = (doc, what, text, icon, act, more = {}) => (may(doc, what) || doc.why[what]) && { text, icon, do: act, disabled: !may(doc, what), why: doc.why[what] ? t(doc.why[what]) : null, ...more }
function tools(doc) {
  const { kind, id } = doc
  const pdf = (as) => (e) => savePdf({ what: 'docs', ids: [id], as }, e?.currentTarget)
  const papers = [{ text: t('detail.pdf_get'), icon: 'pdf', do: pdf('own') }, 'line', kind === 'invoice' && { text: t('detail.as.delivery'), icon: 'delivery', do: () => openPreview(doc, 'delivery') }, { text: t('detail.as.packing'), icon: 'item', do: () => openPreview(doc, 'packing') }]
  const pay = [[svg('payment'), t('detail.pay')], () => openPay(id)]
  return [
    btn([svg('pen'), t('edit')], () => go(`${kindAt(doc)}/${id}/edit`), '', { id: 'edit', disabled: !may(doc, 'edit'), title: doc.why.edit ? t(doc.why.edit) : null }),
    btn([svg('mail'), t('detail.mail')], () => openMail({ what: 'doc', id }), '', { 'data-key': 'mail' }),
    kind === 'quote' ? btn([svg('pdf'), t('detail.pdf')], pdf('own'), '', { 'data-key': 'pdf' }) : split([svg('pdf'), t('detail.pdf')], pdf('own'), t('detail.pdf_more'), papers, '', { 'data-key': 'pdf' }),
    may(doc, 'invoice') && btn([svg('invoice'), t('detail.to_invoice')], () => openDocForm('invoice', { from: id })),
    may(doc, 'pay') && (may(doc, 'lose') ? split(...pay, t('detail.pay_more'), [{ text: t('detail.lose'), icon: 'x', do: () => openLose(doc) }]) : btn(...pay)),
    icoBtn('more', t('detail.more'), (e) => openMenu(e.currentTarget, detailMenu(doc)), { id: 'doc-more', 'aria-haspopup': 'menu' }),
  ]
}
function detailMenu(doc) {
  const { kind, id } = doc, sent = kind === 'delivery' ? 'issued' : 'sent'
  const all = [
    deed(doc, 'delivery', t('detail.to_delivery'), 'delivery', () => openDocForm('delivery', { from: id })),
    deed(doc, 'copy', t('detail.copy'), 'copy', () => openDocForm(kind, { copy: id })), 'line',
    deed(doc, 'send', t(`detail.mark_${sent}`), 'check', setStatus(doc, sent)),
    deed(doc, 'accept', t('detail.accept'), 'check', setStatus(doc, 'accepted')),
    deed(doc, 'decline', t('detail.decline'), 'x', setStatus(doc, 'declined')),
    deed(doc, 'promise', t(doc.promise ? 'detail.promise_change' : 'detail.promise'), 'clock', () => openPromise(doc)),
    deed(doc, 'draft', t('detail.to_draft'), 'undo', setStatus(doc, 'draft')),
    deed(doc, 'void', t('detail.void'), 'x', () => openVoid(doc)), 'line',
    { text: t('delete'), icon: 'trash', danger: true, do: () => removeDocs(kind, [doc]) },
  ].filter(Boolean)
  return all.filter((x, n) => x !== 'line' || all[n - 1] !== 'line')
}

// ---------- what comes next ----------
const nextBand = (text, ...buttons) => h('div', { class: 'next' }, h('p', {}, text), buttons)
/** A sentence with one part of it strong: `{name}` in the text. */
function strongIn(key, name, value, vars = {}) {
  const [a, b = ''] = t(key, { ...vars, [name]: '\u0001' }).split('\u0001')
  return [a, h('b', {}, value), b]
}
function bands(doc) {
  const { status, next, kind, left, credit } = doc
  const first = (text, onclick) => btn(text, onclick, 'fill small', { id: 'next' }), second = (text, onclick) => btn(text, onclick, 'small')
  const mark = kind === 'delivery' ? 'issued' : 'sent'
  const step = {
    send: () => nextBand(t('detail.next.send'), second(t(`detail.mark_${mark}`), setStatus(doc, mark)), first(t('detail.send'), () => openMail({ what: 'doc', id: doc.id }))),
    answer: () => nextBand(t(doc.due ? 'detail.next.answer_until' : 'detail.next.answer', { day: day(doc.due) }), second(t('detail.decline'), setStatus(doc, 'declined')), first(t('detail.accept'), setStatus(doc, 'accepted'))),
    invoice: () => nextBand(t(`detail.next.${status}`), first(t('detail.to_invoice'), () => openDocForm('invoice', { from: doc.id }))),
    pay: () => nextBand(strongIn(`detail.next.${status}`, 'left', money(left), { paid: money(doc.paid), day: day(doc.due), n: doc.late_days }), first(t(doc.paid > 0 ? 'detail.pay_rest' : 'detail.pay'), () => openPay(doc.id))),
  }[next]
  return h('div', { class: 'bands' }, step?.(),
    doc.promise && may(doc, 'promise') && h('div', { class: 'notice calm' }, h('p', { class: 'gap' }, t('detail.promised', { day: day(doc.promise.date) }), doc.promise.note && h('span', { class: 'sub' }, ` ${doc.promise.note}`)), btn(t('edit'), () => openPromise(doc), 'small quiet')),
    credit > 0 && may(doc, 'lose') && h('div', { class: 'next' }, h('p', {}, strongIn('detail.credit', 'credit', money(credit))), btn(t('detail.credit_use'), () => openCredit(doc), 'small', { id: 'credit' })),
    doc.mail && mailBand(doc),
    status === 'void' && h('div', { class: 'notice calm' }, h('p', { class: 'gap' }, t('detail.voided', { reason: doc.void_reason })), btn(t('detail.to_draft'), setStatus(doc, 'draft'), 'small')),
    doc.lost && h('div', { class: 'notice calm' }, h('p', { class: 'gap' }, t('detail.lost', { day: day(doc.lost.date), amount: money(doc.lost.amount) }), h('span', { class: 'sub' }, ` ${doc.lost.reason}`)), btn(t('detail.unlose'), (e) => change('docs.unlose', { id: doc.id }, t('detail.unlost'), e.currentTarget), 'small')))
}
function mailBand({ mail, id }) {
  const again = (e) => work(async () => { await call('mail.retry', { id: mail.id }); await refresh() }, e.currentTarget)
  if (mail.status === 'scheduled') return h('div', { class: 'notice calm' }, svg('clock'), h('p', { class: 'gap' }, t('detail.mail_at', { at: moment(mail.send_at) })), btn(t('detail.mail_cancel'), (e) => change('mail.cancel', { id: mail.id }, t('detail.mail_canceled'), e.currentTarget), 'small'))
  return h('div', { class: 'notice' }, svg('mail'), h('p', { class: 'gap' }, t(`detail.mail_state.${mail.status}`), mail.error && h('span', { class: 'sub' }, ` ${/^\w+\.\w+/.test(mail.error) ? t(mail.error) : mail.error}`)),
    mail.status === 'sending' ? spin() : mail.status === 'failed' ? btn(t('detail.mail_again'), again, 'small') : btn(t('detail.mail_write'), () => openMail({ what: 'doc', id }), 'small'))
}

// ---------- payments, documents, files ----------
function keptFold(key, title, count, body) {
  const el = fold(title, count, body, !!D.folds[key])
  el.firstChild.addEventListener('click', () => { D.folds[key] = !D.folds[key] })
  return el
}
function folds(doc) {
  const { payments, links, files } = doc
  const rows = (...x) => h('ul', { class: 'fold-rows' }, x)
  const all = [
    payments.length > 0 && keptFold('payments', t('detail.payments'), payments.length, () => rows(payments.map((p) => h('li', {},
      h('span', {}, day(p.date)), link(p.number, () => go(`payments/${p.payment}`), { class: 'link clip' }), h('span', { class: 'sub gap clip' }, p.credit ? t('detail.from_credit') : p.method), h('b', { class: 'num' }, money(p.amount)),
      p.credit && btn(t('undo'), (e) => change('credits.back', { alloc: p.alloc }, t('detail.credit_back'), e.currentTarget), 'small quiet'))))),
    links.length > 0 && keptFold('links', t('detail.links'), links.length, () => rows(links.map((l) => h('li', {},
      svg(l.kind), link(l.number, () => go(`${PLACES[l.kind]}/${l.id}`), { class: 'link clip' }), h('span', { class: 'sub' }, day(l.date)), h('span', { class: 'gap' }, state(l.status)), h('b', { class: 'num' }, money(l.total)))))),
    files.length > 0 && keptFold('files', t('detail.files'), files.length, () => rows(files.map((f) => h('li', {},
      svg('clip'), h('span', { class: 'gap clip' }, f.name, h('span', { class: 'sub' }, ` ${size(f.size)}`)), btn(t('detail.file_get'), (e) => work(async () => saveFiles((await call('file.save', { id: f.id })).files), e.currentTarget), 'small quiet'))))),
  ].filter(Boolean)
  return all.length > 0 && h('div', { class: 'stack folds' }, all)
}
/** What is kept with the document and does not stand on its paper. */
function besides(doc) {
  const rows = [doc.staff_name && [t('list.col.staff'), doc.staff_name], doc.recurring && [t('kind.recurring'), link(doc.recurring.name, () => go(`recurring/${doc.recurring.id}`))], ...S.settings.fields[doc.kind].filter((f) => !f.print && doc.fields?.[f.name]).map((f) => [f.name, doc.fields[f.name]])].filter(Boolean)
  return rows.length > 0 && h('dl', { class: 'besides' }, rows.map(([a, b]) => [h('dt', { class: 'sub' }, a), h('dd', {}, b)]))
}

// ---------- the paper ----------
const IMAGES = {}
/** The company's logo or signature. Read once for each state of the settings. */
function imageOf(which, cls) {
  const img = h('img', { class: cls, alt: '', hidden: true })
  const key = `${which}:${S.rev}`
  IMAGES[which] = IMAGES[which]?.key === key ? IMAGES[which] : { key, src: call('image.get', { which }).then((x) => x.src) }
  IMAGES[which].src.then((src) => { if (src) Object.assign(img, { src, hidden: false }) }, (e) => { delete IMAGES[which]; console.error(e) })
  return img
}
const isDark = (hex) => { const [r, g, b] = [1, 3, 5].map((n) => parseInt(hex.slice(n, n + 2), 16)); return r * 0.299 + g * 0.587 + b * 0.114 < 150 }
/** The same paper as in the PDF. The server has put every text in the language of the document. */
function drawPaper(p) {
  const lines = (all) => all.filter(Boolean).map((x) => h('p', {}, x))
  let strong = 0
  const cell = (row, c) => h('td', { class: c.num ? 'num' : '' }, c.key === 'item' ? [h('b', {}, row.cells.item), row.detail && h('p', { class: 'sub' }, row.detail)] : row.cells[c.key])
  return h('article', { class: 'paper', lang: p.lang, 'aria-label': `${p.title} ${p.number}`, style: p.color ? `--paper-tint:${p.color};--paper-tint-ink:${isDark(p.color) ? '#fff' : '#2a2826'}` : null },
    p.status && h('span', { class: 'ribbon', 'data-st': p.status }, t(`st.${p.status}`)),
    h('div', { class: 'paper-top' + (p.status ? ' with-ribbon' : '') },
      h('div', { class: 'paper-from' }, p.logo && imageOf('logo', 'paper-logo'), h('b', { class: 'paper-company' }, p.company.name), p.company.lines.map((x) => h('p', { class: 'sub' }, x))),
      h('div', { class: 'paper-name' }, h('div', { class: 'paper-title' }, p.title), h('p', { class: 'sub num' }, p.number), p.big && [h('p', { class: 'num sub paper-big' }, p.big.label), h('p', { class: 'num strong paper-company' }, p.big.value)])),
    h('div', { class: 'paper-who' + (p.ship ? '' : ' one') }, h('div', {}, h('p', { class: 'sub' }, p.to.label), h('b', {}, p.to.name), lines(p.to.lines)),
      p.ship && h('div', {}, h('p', { class: 'sub' }, p.ship.label), lines(p.ship.lines)),
      h('dl', {}, p.facts.map((f) => [h('dt', { class: 'sub' }, f.label), h('dd', {}, f.value)]))),
    h('div', { class: 'wide' }, h('table', {}, h('thead', {}, h('tr', {}, p.columns.map((c) => h('th', { class: c.num ? 'num' : '', 'data-col': c.key }, c.label)))),
      h('tbody', {}, p.rows.map((r) => (r.part ? h('tr', { class: 'part' }, h('td', { colspan: p.columns.length }, r.cells.item, r.detail && h('p', { class: 'sub' }, r.detail))) : h('tr', {}, p.columns.map((c) => cell(r, c)))))))),
    p.sums.length > 0 && h('dl', { class: 'paper-sum' }, p.sums.map((s) => { const cls = s.strong ? (strong++ ? 'strong' : 'all') : ''; return [h('dt', { class: cls }, s.label), h('dd', { class: cls }, s.value)] })),
    (p.notes.length > 0 || p.closing) && h('div', { class: 'paper-notes' }, p.notes.map((n) => h('div', {}, h('p', { class: 'sub' }, n.label), n.text)), p.closing && h('p', {}, p.closing)),
    (p.sign || p.sign_label) && h('div', { class: 'paper-sign' }, p.sign && imageOf('sign', 'paper-stamp'), p.sign_label && h('div', { class: 'paper-line' }, p.sign_label)))
}
/** The document as a delivery note or a packing list. Nothing new is made. */
const openPreview = (doc, as) => work(async () => {
  const paper = await call('paper', { id: doc.id, as })
  const d = openDialog(t(`detail.as.${as}`), h('div', { class: 'preview' }, drawPaper(paper)), [h('span', { class: 'gap' }), btn(t('close'), () => d.close(), 'quiet'), btn([svg('pdf'), t('detail.pdf_get')], (e) => savePdf({ what: 'docs', ids: [doc.id], as }, e.currentTarget), 'fill', { id: 'preview-pdf' })], { width: 840 })
})

// ---------- small questions ----------
function openVoid(doc) {
  const v = { reason: '' }
  askDialog(t('detail.void_title', { number: doc.number }), (bad) => [h('p', { class: 'sub' }, t('detail.void_body')), field(t('detail.reason'), h('textarea', { rows: 2, value: v.reason, maxlength: 300, oninput: (e) => { v.reason = e.target.value } }), { need: true, error: bad.reason, name: 'reason' })],
    t('detail.void_do'), async () => {
      if (!v.reason.trim()) return must('reason', 'detail.reason_needed')
      const { undo } = await call('docs.status', { ids: [doc.id], to: 'void', reason: v.reason.trim() })
      sayDone(t('detail.now.void'), undo)
    })
}
function openLose(doc) {
  const v = { date: S.today, reason: '' }
  askDialog(t('detail.lose_title', { number: doc.number }), (bad) => [h('p', { class: 'sub' }, t('detail.lose_body', { left: money(doc.left) })),
    field(t('detail.date'), h('input', { type: 'date', value: v.date, oninput: (e) => { v.date = e.target.value } }), { need: true, error: bad.date, name: 'date' }),
    field(t('detail.reason'), h('textarea', { rows: 2, value: v.reason, maxlength: 300, oninput: (e) => { v.reason = e.target.value } }), { need: true, error: bad.reason, name: 'reason' })],
  t('detail.lose_do'), async () => {
    if (!v.date) return must('date', 'detail.date_needed')
    if (!v.reason.trim()) return must('reason', 'detail.reason_needed')
    const { undo } = await call('docs.lose', { id: doc.id, date: v.date, reason: v.reason.trim() })
    sayDone(t('detail.now.lost'), undo)
  })
}
function openPromise(doc) {
  const v = { date: doc.promise?.date ?? '', note: doc.promise?.note ?? '' }
  const d = askDialog(t('detail.promise_title', { number: doc.number }), (bad) => [
    field(t('detail.date'), h('input', { type: 'date', value: v.date, oninput: (e) => { v.date = e.target.value } }), { need: true, error: bad.date, name: 'date', hint: t('detail.promise_hint') }),
    field(t('detail.note'), h('input', { value: v.note, maxlength: 300, oninput: (e) => { v.note = e.target.value } }))],
  t('save'), async () => {
    if (!v.date) return must('date', 'detail.date_needed')
    const { undo } = await call('docs.promise', { id: doc.id, date: v.date, note: v.note.trim() })
    sayDone(t('detail.promised', { day: day(v.date) }), undo)
  }, { foot: () => doc.promise && btn(t('detail.promise_drop'), () => { d.close(); change('docs.promise', { id: doc.id, date: null, note: '' }, t('detail.promise_dropped')) }, 'quiet danger') })
}
function openCredit(doc) {
  const v = { amount: plain(Math.min(doc.left, doc.credit)) }
  askDialog(t('detail.credit_title'), (bad) => [h('dl', { class: 'pairs' }, h('dt', {}, t('detail.credit_has')), h('dd', { class: 'num' }, money(doc.credit)), h('dt', {}, t('detail.credit_left', { number: doc.number })), h('dd', { class: 'num' }, money(doc.left))),
    field(t('detail.credit_amount'), number(v.amount, (x) => { v.amount = x }), { need: true, error: bad.amount, name: 'amount' })],
  t('detail.credit_use'), async () => {
    if (!v.amount) return must('amount', 'detail.amount_needed')
    const { undo } = await call('credits.use', { invoice: doc.id, amount: v.amount })
    sayDone(t('detail.credit_used'), undo)
  }, { width: 420 })
}

// ---------- comments and history ----------
const MARKED = /\*\*(.+?)\*\*|__(.+?)__|(?<![A-Za-z0-9_])_(.+?)_(?![A-Za-z0-9_])/gs
/** `**bold**`, `_italic_` and `__underlined__` as elements. */
function withMarks(text) {
  const out = []
  let from = 0
  for (const m of text.matchAll(MARKED)) {
    out.push(text.slice(from, m.index), h(m[1] != null ? 'b' : m[2] != null ? 'u' : 'i', {}, withMarks(m[1] ?? m[2] ?? m[3])))
    from = m.index + m[0].length
  }
  return [...out, text.slice(from)].filter((x) => x !== '')
}
/** What was written in the box, with the marks. */
function marksOf(node) {
  let out = ''
  for (const c of node.childNodes) {
    if (c.nodeType === 3) { out += c.data.replaceAll('\u00a0', ' '); continue }
    if (c.nodeName === 'BR') { out += '\n'; continue }
    const inner = marksOf(c), mark = { B: '**', STRONG: '**', I: '_', EM: '_', U: '__' }[c.nodeName]
    const [, before, text, after] = /^(\s*)([\s\S]*?)(\s*)$/.exec(inner)
    if (mark) out += text ? before + mark + text + mark + after : inner
    else out += (['DIV', 'P'].includes(c.nodeName) && out && !out.endsWith('\n') ? '\n' : '') + inner
  }
  return out
}
function writer(text, saveText, onsave, oncancel) {
  const box = h('div', { class: 'write', contenteditable: 'true', role: 'textbox', 'aria-multiline': 'true', 'aria-label': t('comments.write'), 'data-empty': t('comments.write'), onpaste: (e) => { e.preventDefault(); document.execCommand('insertText', false, e.clipboardData.getData('text/plain')) },
    onkeydown: (e) => { if (e.key === 'Enter' && (e.metaKey || e.ctrlKey)) { e.preventDefault(); save.click() } }, oninput: () => paint() }, withMarks(text))
  const tool = (what, letter) => h('button', { class: `icon small mark-${what}`, type: 'button', 'aria-label': t(`comments.${what}`), title: t(`comments.${what}`), 'aria-pressed': 'false', onmousedown: (e) => e.preventDefault(), onclick: () => { box.focus(); document.execCommand('styleWithCSS', false, false); document.execCommand(what); paint() } }, letter)
  const kit = [tool('bold', 'B'), tool('italic', 'I'), tool('underline', 'U')]
  const read = () => marksOf(box).trim()
  const save = btn(saveText, (e) => { if (read()) onsave(read(), e.currentTarget) }, 'small', { id: oncancel ? null : 'comment-save' })
  const paint = () => {
    save.disabled = !read()
    if (!read() && box.querySelector('br') && !box.textContent) box.replaceChildren()
    kit.forEach((b, n) => b.setAttribute('aria-pressed', String(document.activeElement === box && document.queryCommandState(['bold', 'italic', 'underline'][n]))))
  }
  box.addEventListener('keyup', paint)
  box.addEventListener('mouseup', paint)
  const el = h('div', { class: 'writer' }, h('div', { class: 'row write-tools' }, kit), box, h('div', { class: 'row write-foot' }, save, oncancel && btn(t('cancel'), oncancel, 'small quiet')))
  paint()
  return Object.assign(el, { box, holds: () => read() !== text })
}
/** The comments of a document, a customer or a payment, and what has happened to it. It can stand in a panel or in a page. */
function commentsOf(owner, id) {
  let rows = [], editing = null, own
  const list = h('div', { class: 'talk' })
  const load = async () => { rows = (await call('comments.list', { owner, id })).rows.reverse(); paint() }
  const send = (comment) => (text, button) => work(async () => { await call('comments.save', { owner, id, comment, text }); editing = null; if (!comment) { own.box.replaceChildren(); own.box.dispatchEvent(new Event('input')) } await load() }, button)
  const remove = async (c) => { if (await confirmAsk(t('comments.delete_ask'), '', t('delete'), true)) work(async () => { await call('comments.delete', { comment: c.id }); await load() }) }
  const paint = () => list.replaceChildren(...(rows.length ? rows.map((c) => {
    if (c.kind === 'event') return h('div', { class: 'event', 'data-id': c.id }, h('p', {}, eventText(c.data)), h('time', { class: 'sub' }, moment(c.at)))
    if (editing?.id === c.id) return editing.el
    return h('div', { class: 'comment', 'data-id': c.id }, h('div', { class: 'row between' }, h('time', { class: 'sub' }, moment(c.at)), h('span', { class: 'row' }, icoBtn('pen', t('edit'), () => { editing = { id: c.id, el: writer(c.text, t('save'), send(c.id), () => { editing = null; paint() }) }; paint(); editing.el.box.focus() }, { class: 'small' }), icoBtn('trash', t('delete'), () => remove(c), { class: 'small' }))), h('p', { class: 'said-text' }, withMarks(c.text)))
  }) : [h('p', { class: 'sub calm' }, t('comments.none'))]))
  own = writer('', t('comments.add'), (text, button) => send()(text, button))
  const el = h('div', { class: 'comments' }, h('p', { class: 'sub' }, t('comments.private')), own, list)
  load().catch((e) => list.replaceChildren(h('p', { class: 'bad', role: 'alert' }, errorText(e))))
  return Object.assign(el, { holds: () => own.holds() || !!editing?.el.holds(), reload: load })
}
function openComments(owner, id) {
  const talk = commentsOf(owner, id)
  openPanel(t('comments.title'), talk, null, { id: 'comments-panel', holds: talk.holds })
}
/** What happened, in words. `data` holds what it was and the values it needs. */
function eventText(data) {
  const { what, ...v } = data
  const vars = { ...v, amount: typeof v.amount === 'number' ? money(v.amount) : v.amount, to: v.to && typeof raw(`st.${v.to}`) === 'string' ? t(`st.${v.to}`) : v.to, day: v.date ? day(v.date) : '' }
  vars.fields = (v.fields ?? []).map((f) => (typeof raw(f) === 'string' ? t(f) : f)).join(', ')
  if (what === 'changed' && !vars.fields) return t('comments.ev.changed_plain')
  const key = `comments.ev.${what === 'promise' && !v.date ? 'promise_off' : what === 'sent' && v.to === 'issued' ? 'issued' : what}`
  if (typeof raw(key) !== 'string') { console.error(`no text for the event ${what}`); return '' }
  return [t(key, vars), (v.reason || v.note) && h('span', { class: 'sub' }, ` ${v.reason || v.note}`)].filter(Boolean)
}

// ---------- mail ----------
const isMail = (s) => /^[^\s@<>,;]+@[^\s@<>,;]+\.[^\s@<>,;]+$/.test(s)
/** Mail addresses as chips. What is typed becomes one with Enter, a comma or when the field is left. */
function addresses(list, people, label, id, taken = () => list) {
  const chips = h('span', { class: 'addresses' })
  const add = (text) => { const bad = []; for (const a of text.split(/[\s,;]+/).filter(Boolean)) if (!isMail(a)) bad.push(a); else if (!list.includes(a)) list.push(a); return bad.join(' ') }
  const left = () => people.filter((p) => p.email && !taken().includes(p.email))
  const box = combo({ label, extra: { id }, load: (q) => left().filter((p) => `${p.name} ${p.email}`.toLowerCase().includes(q.trim().toLowerCase())).map((p) => ({ name: p.name || p.email, sub: p.name ? p.email : '', onpick: () => { list.push(p.email); box.box.value = ''; paint(); box.box.focus() } })) })
  const take = () => { const rest = add(box.box.value); box.box.value = rest; box.box.setAttribute('aria-invalid', String(!!rest)); paint() }
  box.box.addEventListener('keydown', (e) => {
    if (e.isComposing || e.defaultPrevented) return
    if (['Enter', ',', ';'].includes(e.key)) { e.preventDefault(); take() }
    if (e.key === 'Backspace' && !box.box.value && list.length) { list.pop(); paint() }
  })
  box.box.addEventListener('blur', () => { if (box.box.value.trim()) take() })
  const paint = () => chips.replaceChildren(...list.map((a, n) => { const p = people.find((x) => x.email === a); return h('span', { class: 'chip' }, h('span', { class: 'clip', title: a }, p?.name ? `${p.name} ${a}` : a), icoBtn('x', t('mail_ui.drop', { who: a }), () => { list.splice(n, 1); paint(); box.box.focus() })) }))
  paint()
  return Object.assign(h('div', { class: 'to' }, chips, box), { take, rest: () => box.box.value.trim() })
}
/** Writes a mail with a document or a statement. Without a connected address it helps to send it from the person's own mail. */
const openMail = ({ what, id, params, later = false }) => work(async () => {
  const m = await call('mail.draft', { what, id, params })
  const was = JSON.stringify([m.to, m.cc, m.bcc, m.subject, m.body, m.attach]), mine = { what, id, params }
  const ai = { open: false, tone: 'polite', ask: '', turn: 0 }
  let problem = {}, wrong = []
  const doc = what === 'doc' ? (D.doc?.id === id ? D.doc : Object.values(LISTS).flatMap((L) => L.rows).find((r) => r.id === id)) : null
  const taken = () => [...m.to, ...m.cc, ...m.bcc]
  const to = addresses(m.to, m.people, t('mail_ui.to'), 'mail-to', taken), cc = addresses(m.cc, m.people, t('mail_ui.cc'), 'mail-cc', taken), bcc = addresses(m.bcc, m.people, t('mail_ui.bcc'), 'mail-bcc', taken)
  let more = m.cc.length + m.bcc.length > 0
  const body = h('div', { class: 'mail' })
  const subject = h('input', { value: m.subject, id: 'mail-subject', maxlength: 300, oninput: (e) => { m.subject = e.target.value } })
  const text = h('textarea', { rows: Math.max(7, Math.min(13, m.body.split('\n').length + 1)), value: m.body, id: 'mail-body', oninput: (e) => { m.body = e.target.value; if (wrong.length) { wrong = []; paint() } } })
  const aiBox = h('div', { class: 'ai' })
  const paintAi = () => aiBox.replaceChildren(...(ai.open ? [
    h('div', { class: 'row wrap' }, seg([['polite', t('mail_ui.polite')], ['short', t('mail_ui.short')]], ai.tone, (x) => { ai.tone = x; paintAi() }, t('mail_ui.tone')),
      h('input', { class: 'gap', 'aria-label': t('mail_ui.ask'), placeholder: t('mail_ui.ask'), value: ai.ask, maxlength: 300, oninput: (e) => { ai.ask = e.target.value } }),
      ai.busy ? [h('span', { class: 'row sub' }, spin(), t('mail_ui.writing')), btn(t('mail_ui.stop'), () => { ai.turn++; ai.busy = false; paintAi() }, 'small')] : btn(t('mail_ui.write'), write, 'small', { id: 'mail-write' })),
    h('p', { class: 'sub' }, t('mail_ui.ai_note')), ai.kept && h('div', { class: 'row wrap', role: 'status' }, h('span', { class: 'gap' }, t('mail_ui.kept_yours')), btn(t('mail_ui.use_ai'), () => putIn(ai.kept), 'small', { id: 'mail-use' })), ai.error && h('p', { class: 'bad', role: 'alert' }, ai.error)] : []).flat().filter(Boolean))
  const written = () => ({ subject: m.subject, body: m.body })
  const same = (a, b) => a.subject === b.subject && a.body === b.body
  const putIn = (out) => {
    const before = { ...written(), wrong }, now = { subject: out.subject, body: out.body }
    Object.assign(m, now)
    wrong = out.wrong
    ai.kept = null
    paintAi()
    paint()
    say(t('mail_ui.written'), { act: [t('undo'), () => {
      if (!same(written(), now)) return say(t('error.undo_changed'), { error: true })
      Object.assign(m, { subject: before.subject, body: before.body })
      wrong = before.wrong
      paint()
    }] })
  }
  const write = async () => {
    const turn = ++ai.turn, before = written()
    Object.assign(ai, { busy: true, error: null, kept: null })
    paintAi()
    try {
      const out = await call('mail.write', { ...mine, tone: ai.tone, ask: ai.ask })
      await TYPED.composing
      if (turn !== ai.turn || !body.isConnected) return
      if (same(written(), before)) putIn(out)
      else ai.kept = out
    } catch (e) { if (turn === ai.turn) ai.error = errorText(e) } finally { if (turn === ai.turn) { ai.busy = false; paintAi() } }
  }
  const row = (name, control, bad) => h('div', { class: 'letter-row' }, h('label', { for: control.querySelector?.('input')?.id ?? control.id }, name), h('div', {}, control, bad && h('p', { class: 'bad', role: 'alert' }, bad)))
  const paint = () => {
    subject.value = m.subject
    text.value = m.body
    drawAround(() => body.replaceChildren(...[
      !m.connected && h('div', { class: 'notice calm' }, h('p', { class: 'gap' }, t('mail_ui.not_connected')), btn(t('mail_ui.connect'), async () => { if (await mayLose(d)) { d.close(); go('settings/mail') } }, 'small')),
      m.connected && h('div', { class: 'letter-row' }, h('span', {}, t('mail_ui.from')), h('span', { class: 'clip fixed' }, m.from)),
      row(t('mail_ui.to'), h('div', { class: 'row start' }, to, !more && link(t('mail_ui.more'), () => { more = true; paint(); byId('mail-cc').focus() })), problem.to),
      more && row(t('mail_ui.cc'), cc, problem.cc), more && row(t('mail_ui.bcc'), bcc, problem.bcc),
      row(t('mail_ui.subject'), subject, problem.subject),
      h('div', { class: 'letter-row' }, h('label', { for: 'mail-body' }, t('mail_ui.body')), h('div', { class: 'stack' }, text,
        wrong.length > 0 && h('p', { class: 'notice', role: 'alert' }, t('mail_ui.wrong', { values: wrong.join(', ') })),
        h('div', {}, btn([svg('text'), t('mail_ui.ai')], () => { ai.open = !ai.open; paintAi(); paint(); if (ai.open) aiBox.scrollIntoView({ block: 'nearest' }) }, 'small', { 'aria-expanded': ai.open, id: 'mail-ai' })), aiBox)),
      m.attach.length > 0 && h('div', { class: 'letter-row' }, h('span', {}, t('mail_ui.attach')), h('div', { class: 'stack attach' }, m.attach.map((a) => h('label', { class: 'check' }, h('input', { type: 'checkbox', checked: a.on, disabled: !m.connected, onchange: (e) => { a.on = e.target.checked } }), svg(a.key.startsWith('file:') ? 'clip' : 'pdf'), h('span', { class: 'clip' }, a.name))))),
    ].filter(Boolean)))
  }
  const ready = () => {
    for (const x of [to, cc, bcc]) x.take()
    problem = {}
    for (const [name, x] of [['to', to], ['cc', cc], ['bcc', bcc]]) if (x.rest()) problem[name] = t('mail_ui.bad_address', { what: x.rest() })
    if (!m.to.length && !problem.to) problem.to = t('mail_ui.no_to')
    if (!m.subject.trim()) problem.subject = t('mail_ui.no_subject')
    paint()
    const first = Object.keys(problem)[0]
    if (first) byId(`mail-${first}`)?.focus()
    return !first
  }
  const send = async (at, button) => {
    if (!ready()) return false
    const checked = await work(() => call('mail.check', { ...mine, subject: m.subject, body: m.body }), button)
    if (!checked) return false
    wrong = checked.wrong
    paint()
    const on = m.attach.filter((a) => a.on)
    const asked = [t('mail_ui.ask_to', { who: [...m.to, ...m.cc, ...m.bcc].join(', ') }), on.length ? t('mail_ui.ask_with', { what: on.map((a) => a.name).join(', ') }) : t('mail_ui.ask_alone'), at && t('mail_ui.ask_at', { at: moment(at) }), wrong.length && t('mail_ui.wrong', { values: wrong.join(', ') })].filter(Boolean).join('\n')
    if (!(await confirmAsk(t(at ? 'mail_ui.later_ask' : 'mail_ui.send_ask'), asked, t(at ? 'mail_ui.later_do' : 'mail_ui.send')))) return false
    return !!(await work(async () => {
      const { mail } = await call('mail.send', { ...mine, to: m.to, cc: m.cc, bcc: m.bcc, subject: m.subject, body: m.body, attach: on.map((a) => a.key), ...(at && { at }) }).catch(async (e) => {
        // It may have gone out: with the letter still open, the next press could send it twice.
        if (String(e.message).includes('mail_unsure')) { d.close(); await refresh() }
        throw e
      })
      d.close()
      await refresh()
      if (mail.status === 'failed') say(t('detail.mail_state.failed'), { error: true })
      else say(at ? t('mail_ui.later_done', { at: moment(at) }) : t('mail_ui.sent'))
      return true
    }, button))
  }
  const draft = doc?.status === 'draft', mark = doc?.kind === 'delivery' ? 'issued' : 'sent'
  const foot = m.connected
    ? [btn(t('mail_ui.send'), (e) => send(null, e.currentTarget), 'fill', { id: 'mail-send', 'data-key': 'save' }), btn(t('mail_ui.later'), () => openLater(send)), btn(t('cancel'), async () => { if (await mayLose(d)) d.close() }, 'quiet')]
    : [btn([svg('pdf'), t('detail.pdf_get')], (e) => savePdf(what === 'doc' ? { what: 'docs', ids: [id], as: 'own' } : { what: 'statement', id, params }, e.currentTarget), 'fill', { id: 'mail-pdf' }),
      btn([svg('copy'), t('mail_ui.copy')], () => (copyText(`${m.subject}\n\n${m.body}`) ? say(t('mail_ui.copied')) : say(t('mail_ui.not_copied'), { error: true })), '', { id: 'mail-copy' }),
      draft && btn(t(`detail.mark_${mark}`), async (e) => { if (await change('docs.status', { ids: [id], to: mark }, t(`detail.now.${mark}`), e.currentTarget)) d.close() }, '', { id: 'mail-mark' })]
  paint()
  const d = openDialog(what === 'doc' ? t('mail_ui.title', { number: doc?.number ?? '' }) : t('mail_ui.title_statement'), body, foot, { width: 720, id: 'mail', holds: () => JSON.stringify([m.to, m.cc, m.bcc, m.subject, m.body, m.attach]) !== was })
  if (m.to.length) (m.connected ? d.box : byId('mail-pdf')).focus({ preventScroll: true })
  if (later && m.connected) openLater(send)
})
function openLater(send) {
  const soon = new Date(Math.ceil((Date.now() + 36e5) / 36e5) * 36e5), two = (n) => String(n).padStart(2, '0')
  const v = { date: `${soon.getFullYear()}-${two(soon.getMonth() + 1)}-${two(soon.getDate())}`, time: `${two(soon.getHours())}:00` }
  const bad = h('div')
  const d = openDialog(t('mail_ui.later'), h('div', {}, h('div', { class: 'range' }, h('input', { type: 'date', 'aria-label': t('detail.date'), value: v.date, oninput: (e) => { v.date = e.target.value } }), h('input', { type: 'time', 'aria-label': t('mail_ui.time'), value: v.time, oninput: (e) => { v.time = e.target.value } })), bad),
    [h('span', { class: 'gap' }), btn(t('cancel'), () => d.close(), 'quiet'), btn(t('mail_ui.later_do'), () => {
      const at = new Date(`${v.date}T${v.time}`).getTime()
      if (!(at > Date.now())) return bad.replaceChildren(h('p', { class: 'bad', role: 'alert' }, t('mail_ui.past')))
      d.close()
      send(at)
    }, 'fill', { id: 'dialog-save' })], { width: 400 })
}
/** The app's frame gives no clipboard permission, so the text is chosen and copied as a person would. */
function copyText(text) {
  const box = h('textarea', { value: text, readonly: true, style: 'position:fixed;top:0;left:-9999px' })
  const back = document.activeElement
  ;(OVER.at(-1)?.el ?? document.body).append(box)
  box.select()
  const ok = document.execCommand('copy')
  box.remove()
  back?.focus({ preventScroll: true })
  return ok
}
