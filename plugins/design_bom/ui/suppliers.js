// Suppliers: who has which version, what was sent, and what they answered. A person writes down the answers: the app cannot see them.
let boardNeed = true
const PAIR_LOOK = { latest: ['ok', 'green'], opened: ['eye', 'blue'], waiting: ['clock', ''], late: ['bad', 'red'], old: ['warn', 'amber'], none: [null, 'faint'] }
const openSupplier = (id) => go('suppliers', { view: 'board', supplier: id })
/** What a pair is, in words: `B late 3 days`. */
function pairText(p) {
  if (p.stopped) return t('sup.stopped')
  if (p.state === 'none') return t('pair.none')
  if (p.obsolete && p.state === 'old') return t('sup.no_old_notice')
  return `${revText(p.state === 'old' ? p.sent_rev : p.rev)} ${p.state === 'late' ? t('sup.late', { n: p.days_late }) : t(`pair.${p.state}`)}`
}
/** One place of the board: a supplier and an item. */
function pairCell(p, onclick) {
  const [icon, color] = p.stopped ? [null, 'faint'] : PAIR_LOOK[p.state]
  const text = pairText(p)
  return h('button', { type: 'button', class: `cell ${color}`, 'aria-label': `${p.supplier_name}, ${p.item.name}: ${text}`, title: text, onclick: (e) => { e.stopPropagation(); onclick?.(e) } }, icon && svg(icon, 13), !p.stopped && p.state === 'none' ? '-' : text)
}

// ---------- one pair ----------
function pairPanel(p, close = () => {}) {
  const run = (f) => () => { close(); f() }
  const send = () => sendTo({ supplier: p.supplier, items: [p.item.id] })
  const stop = async () => { if (await act(() => call('suppliers.stop', { supplier: p.supplier, item: p.item.id, on: !p.stopped }))) say(t(p.stopped ? 'sup.started_said' : 'sup.stopped_said')) }
  const words = { late: ['red', 'bad', t('sup.note_late', { n: p.days_late })], old: ['', 'warn', t(p.obsolete ? 'sup.note_obsolete' : 'sup.note_old', { rev: revText(p.rev), old: revText(p.sent_rev) })], waiting: ['teal', 'clock', t('sup.note_waiting', { day: day(p.reply_due) })], opened: ['teal', 'eye', t('sup.note_opened')] }[p.state]
  const what = (l) => ({ sent: t('sup.log_sent', { rev: revText(l.rev) }), opened: t('sup.log_opened', { rev: revText(l.rev) }), confirmed: t('sup.log_confirmed', { rev: revText(l.rev) }), undone: t('sup.log_undone', { rev: revText(l.rev) }) })[l.kind]
  const answer = p.line != null && ['late', 'waiting', 'opened'].includes(p.state)
  return [
    h('h3', { class: 'pair-title' }, h('span', {}, `${p.supplier_name} · ${p.item.name}`)),
    p.stopped ? note('', 'cut', h('span', {}, t('sup.note_stopped'))) : words && note(words[0], words[1], h('span', {}, words[2])),
    p.log.length ? h('div', { class: 'pair-log' }, p.log.map((l) => h('div', { class: 'feed' }, h('span', { class: `dot ${l.kind}` }), h('div', {}, what(l), l.kind === 'sent' && l.how ? ` · ${t(`how.${l.how}`)}` : '', l.person ? ` · ${l.person}` : '', h('div', { class: 'small dim num' }, day(l.day), l.time ? ` ${l.time}` : ''), quoted(l.note))))) : h('p', { class: 'dim' }, t('sup.log_none')),
    h('div', { class: 'tools pair-acts' }, !p.stopped && [answer && btn(t('sup.write_confirm'), run(() => ackDialog({ delivery: p.delivery, line: p.line })), { cls: 'main small', id: 'pair-ack' }),
      ['old', 'none'].includes(p.state) && btn(t('sup.send_rev', { rev: revText(p.rev) }), run(send), { cls: 'main small', id: 'pair-send' })],
    p.delivery != null && btn(t('sup.open_delivery'), run(() => go('delivery', { id: p.delivery })), { cls: 'small' }), btn(t(p.stopped ? 'sup.start_again' : 'sup.stop'), run(stop), { cls: 'quiet small', id: 'pair-stop' })),
    h('p', { class: 'dim small' }, t('sup.hand_written')),
  ]
}
async function openPair(supplier, item, anchor) {
  try {
    const p = await call('suppliers.pair', { supplier, item })
    if (anchor?.isConnected) return pop(anchor, (close) => pairPanel(p, close), { cls: 'pair-pop', right: false })
    dialog((close) => ({ title: p.item.number, body: pairPanel(p, close) }), { cls: 'narrow' })
  } catch (e) { sayError(e) }
}

// ---------- the board and the list of deliveries ----------
screen('suppliers', {
  async load({ view = 'board', supplier, item }) {
    const [all, main, pair] = await Promise.all([call('suppliers.list'), view === 'board' ? call('suppliers.board', { need: boardNeed }) : call('deliveries.list', supplier != null ? { supplier } : {}), supplier != null && item != null && view === 'board' ? call('suppliers.pair', { supplier, item }).catch(() => null) : null])
    return { all: all.rows, main, pair }
  },
  draw(d, { view = 'board', supplier, item }) {
    const add = btn(t('sup.add'), () => supplierDialog(), { cls: 'main', icon: 'plus', id: 'new-supplier' })
    if (!d.all.length) return put('main', h('div', { class: 'page' }, h('div', { class: 'head' }, h('h1', {}, t('nav.suppliers'))), empty(t('sup.empty'), t('sup.empty_body'), add)))
    put('main', h('div', { class: 'page' }, h('div', { class: 'head wraps' }, h('h1', {}, t('nav.suppliers')), seg(t('sup.view'), view, [['board', t('sup.board')], ['deliveries', t('sup.deliveries')]], (v) => go('suppliers', { view: v }), { board: 'view-board', deliveries: 'view-deliveries' }),
      h('span', { class: 'gap' }), btn(t('sup.paste'), () => readReply(), { icon: 'ai', id: 'reply-paste' }), view === 'deliveries' ? btn(t('del.new'), () => deliveryDialog({ supplier }), { cls: 'main', icon: 'plus', id: 'new-delivery' }) : add),
      view === 'board' ? boardView(d, supplier, item) : deliveriesView(d, supplier)))
  },
})
/** Another place of the board, without opening the screen anew. */
function lookAt(supplier, item) { NOW.args = { view: 'board', supplier, item }; refresh() }
function boardView({ all, main, pair }, supplier, item) {
  const choose = (p) => (e) => innerWidth <= 800 ? openPair(p.supplier, p.item.id, e.currentTarget) : lookAt(p.supplier, p.item.id)
  const card = all.find((s) => s.id === supplier)
  return [
    h('div', { class: 'tools' }, check(t('sup.need_only'), boardNeed, (on) => { boardNeed = on; refresh() }, { id: 'board-need' }), h('span', { class: 'gap' }), h('span', { class: 'dim small' }, t('sup.hand_written'))),
    h('div', { class: 'split board' },
      main.rows.length ? h('div', { class: 'box scroll' }, h('table', {}, h('thead', {}, h('tr', {}, h('th', { class: 'stay' }, t('sup.item')), h('th', {}, t('sup.last_rev')), main.suppliers.map((s) => h('th', { 'aria-current': s.id === supplier ? 'true' : null }, h('button', { type: 'button', class: 'th-link', title: s.name, onclick: () => lookAt(s.id) }, h('span', { class: 'cut' }, s.name)))))),
        h('tbody', {}, main.rows.map((r) => h('tr', { 'data-id': r.item.id }, h('td', { class: 'stay' }, h('div', { class: 'item-cell' }, itemLink(r.item), h('span', { class: 'cut', title: r.item.name }, r.item.name))), h('td', {}, revision(r.item.last?.rev ?? r.item.rev)),
          r.pairs.map((p) => { const b = pairCell(p, choose(p)); b.setAttribute('aria-pressed', String(p.supplier === supplier && r.item.id === item)); return h('td', {}, b) }))))))
        : h('div', { class: 'box' }, empty(t(boardNeed ? 'sup.need_none' : 'sup.board_none'), t(boardNeed ? 'sup.need_none_body' : 'sup.board_none_body'), boardNeed ? btn(t('sup.show_all'), () => { boardNeed = false; refresh() }) : btn(t('del.new'), () => deliveryDialog({ supplier }), { icon: 'plus' }))),
      h('aside', { class: 'panel board-side', id: 'board-side' }, pair ? pairPanel(pair) : card ? supplierCard(card) : supplierList(all)))]
}
function supplierList(all) {
  const row = (s) => h('button', { type: 'button', class: 'sup-row', 'data-id': s.id, onclick: () => lookAt(s.id) }, h('span', { class: 'cut' }, h('b', {}, s.name), ' ', example(s.sample), h('span', { class: 'small dim cut block' }, s.person || s.mail || s.phone || t('sup.no_contact'))), s.waiting > 0 && h('span', { class: 'pill amber' }, t('sup.waiting', { n: s.waiting })), svg('right', 14))
  const ended = all.filter((s) => s.ended)
  return [h('h3', {}, t('sup.list', { n: all.length - ended.length })), all.filter((s) => !s.ended).map(row), ended.length > 0 && [h('h3', {}, t('sup.ended_list')), ended.map(row)], h('p', { class: 'dim small under-box' }, t('sup.pick_hint'))]
}
function supplierCard(s) {
  return [h('h3', {}, icoBtn('left', t('sup.back_list'), () => { NOW.args = { view: 'board' }; refresh() }, { size: 14 }), h('span', { class: 'gap' }), icoBtn('pen', `${t('common.edit')}: ${s.name}`, () => supplierDialog(s), { id: 'supplier-edit' }), icoBtn('bin', `${t('common.delete')}: ${s.name}`, () => deleteSupplier(s), { id: 'supplier-delete' })),
    h('h2', { class: 'card-name' }, s.name, ' ', example(s.sample), s.ended && h('span', { class: 'pill' }, t('sup.ended'))),
    h('div', { class: 'kv' }, h('span', {}, t('field.person')), h('span', {}, s.person || '-'), h('span', {}, t('field.mail')), h('span', { title: s.mail }, s.mail || '-'), h('span', {}, t('field.phone')), h('span', {}, s.phone || '-'), h('span', {}, t('field.memo')), h('span', { class: 'said-text' }, s.note || '-'), h('span', {}, t('sup.sent')), h('span', { class: 'num' }, comma(s.sent)), h('span', {}, t('pair.waiting')), h('span', { class: 'num' }, comma(s.waiting))),
    h('div', { class: 'tools pair-acts' }, btn(t('del.new'), () => deliveryDialog({ supplier: s.id }), { cls: 'main small', icon: 'plus', why: s.ended && t('sup.is_ended') }), btn(t('sup.its_deliveries'), () => go('suppliers', { view: 'deliveries', supplier: s.id }), { cls: 'small' }))]
}
const DEL_STATE = { ready: 'teal', sent: 'blue', done: 'green' }
const deliveryState = (d) => h('span', { class: `pill ${d.late ? 'red' : DEL_STATE[d.state]}` }, t(d.late ? 'pair.late' : `del.${d.state}`))
function deliveriesView({ all, main }, supplier) {
  const s = all.find((x) => x.id === supplier)
  const bar = h('div', { class: 'tools' }, pick(t('del.supplier'), supplier ?? '', [['', t('del.all_suppliers')], ...all.map((x) => [x.id, x.name])], (v) => { NOW.args = { view: 'deliveries', ...(v && { supplier: Number(v) }) }; refresh() }), h('span', { class: 'gap' }), h('span', { class: 'dim small' }, t('common.count', { n: main.rows.length })))
  if (!main.rows.length) return [bar, h('div', { class: 'box' }, empty(t('del.none'), t('del.none_body'), btn(t('del.new'), () => deliveryDialog({ supplier: s?.id }), { icon: 'plus' })))]
  const got = (d) => d.lines.filter((l) => l.confirmed).length
  return [bar, h('div', { class: 'box scroll' }, h('table', { class: 'deliveries' }, h('thead', {}, h('tr', {}, [t('del.supplier'), t('del.items'), t('nav.changes'), t('del.sent_day'), t('del.reply_due'), t('del.confirmed'), ''].map((x) => h('th', {}, x)))),
    h('tbody', {}, ['ready', 'sent', 'done'].flatMap((state) => { const rows = main.rows.filter((d) => d.state === state); return rows.length ? [h('tr', { class: 'group-row' }, h('th', { colspan: 7, scope: 'rowgroup' }, t(`del.${state}`), h('span', { class: 'dim' }, comma(rows.length)))), ...rows.map((d) => h('tr', { class: 'go', 'data-id': d.id, onclick: () => go('delivery', { id: d.id }) },
      h('td', {}, link(d.supplier.name, () => go('delivery', { id: d.id })), ' ', example(d.sample)), h('td', { class: 'wide', title: d.lines.map((l) => `${l.item.name} ${revText(l.rev)}`).join(', ') }, d.lines.map((l) => `${l.item.name} ${revText(l.rev)}`).join(', ')),
      h('td', {}, d.change ? link(d.change.number, () => openChange(d.change.id)) : h('span', { class: 'dim' }, '-')), h('td', { class: 'num' }, d.sends.length ? day(d.sends.at(-1).day) : '-'), h('td', { class: `num${d.late ? ' red-text' : ''}` }, day(d.reply_due)), h('td', { class: 'num' }, state === 'ready' ? '-' : `${got(d)} / ${d.lines.length}`), h('td', { class: 'right' }, d.late && deliveryState(d))))] : [] }))))]
}

// ---------- a supplier ----------
function supplierDialog(s) {
  const F = { name: '', person: '', mail: '', phone: '', note: '', ended: false, ...s }
  const start = JSON.stringify(F)
  const field = (key, extra = {}) => label(t(`field.${key === 'note' ? 'memo' : key}`), h(key === 'note' ? 'textarea' : 'input', { type: key === 'note' ? null : 'text', id: `supplier-${key}`, value: F[key], oninput: (e) => { F[key] = e.target.value }, ...extra }), { class: key === 'name' || key === 'note' ? 'all' : null })
  const save = async (close, v) => {
    if (!F.name.trim()) return say(t('error.name'), { error: true })
    const out = await act(() => call('suppliers.save', { ...(s && { id: s.id, v: v ?? s.v }), name: F.name.trim(), person: F.person.trim(), mail: F.mail.trim(), phone: F.phone.trim(), note: F.note, ended: F.ended }), { again: (now) => save(close, now), seen: () => { close(); refresh() } })
    if (!out) return
    close(); say(t('common.saved'))
    if (!s) openSupplier(out.id)
  }
  const w = dialog((close) => ({ title: t(s ? 'sup.edit_title' : 'sup.add'), body: h('div', { class: 'form two' }, field('name', { maxlength: 120, 'data-first': true }), field('person'), field('phone', { inputmode: 'tel' }), h('div', { class: 'all' }, field('mail', { inputmode: 'email' })), field('note', { rows: 3 }), s && h('div', { class: 'all' }, check(t('sup.ended'), F.ended, (on) => { F.ended = on }, { id: 'supplier-ended' }), h('p', { class: 'dim small' }, t('sup.ended_body')))),
    foot: [h('span', { class: 'gap' }), btn(t('common.cancel'), () => w.shut()), btn(t('common.save'), () => save(close), { cls: 'main', id: 'supplier-save' })] }), { sure: () => JSON.stringify(F) === start || throwAway() })
}
async function deleteSupplier(s) {
  if (!await confirmAsk(t('sup.delete_title', { name: s.name }), t('sup.delete_body'), t('common.delete'), true)) return
  if (await act(async () => { const r = await call('suppliers.delete', { id: s.id }); NOW.args = { view: 'board' }; return r })) say(t('common.deleted'))
}

// ---------- making a delivery ----------
/** Makes a delivery ready with the last release of each item and opens it. */
async function sendTo({ supplier, items }) {
  const out = await act(() => makeDelivery({ supplier, items: items.map((item) => ({ item })), reply_due: plusDays(S.today, 7) }))
  if (out) { go('delivery', { id: out.id }); say(t('del.made')) }
  return out
}
async function makeDelivery(x) {
  const out = await call('deliveries.save', { message: '', ...x })
  if (out.conflict || x.message) return out
  // The words need the saved lines, so they are written in a second step. Without them the delivery is still good.
  try { const now = await call('deliveries.get', { id: out.id }); if (!now.message) { const { text } = await call('deliveries.words', { id: out.id, lang }); await call('deliveries.save', { ...deliveryArgs(now), message: text }) } } catch (e) { console.error(e) }
  return out
}
const deliveryArgs = (d) => ({ id: d.id, v: d.v, supplier: d.supplier.id, items: d.lines.map((l) => ({ item: l.item.id, rel: l.rel })), reply_due: d.reply_due, message: d.message, ...(d.change && { change: d.change.id }) })
/** With `d` it changes a delivery that is still ready. */
async function deliveryDialog({ supplier, d } = {}) {
  let all
  try { all = (await call('suppliers.list')).rows.filter((s) => !s.ended || s.id === d?.supplier.id) } catch (e) { return sayError(e) }
  if (!all.length) return supplierDialog()
  const F = { supplier: d?.supplier.id ?? (all.some((s) => s.id === supplier) ? supplier : all.length === 1 ? all[0].id : null), due: d?.reply_due ?? plusDays(S.today, 7), lines: d ? d.lines.map((l) => ({ item: l.item, rel: l.rel, uses: [{ rel: l.rel, rev: l.rev, status: l.item.status }] })) : [] }
  let touched = false
  const versions = async (id) => { const it = await call('items.get', { id }); return { item: it, rel: it.last.rel, uses: [...it.when.uses].reverse() } }
  const add = async (ids) => { try { const more = await Promise.all(ids.map(versions)); F.lines.push(...more.filter((m) => !F.lines.some((l) => l.item.id === m.item.id))); touched = true; w.draw(); picker.reread() } catch (e) { sayError(e) } }
  const picker = itemPicker({ id: 'delivery-picker', title: t('del.pick_items'), add: t('change.put_in'), onadd: add, no: async (rows) => Object.fromEntries(rows.flatMap((r) => F.lines.some((l) => l.item.id === r.id) ? [[r.id, t('change.already')]] : r.last ? [] : [[r.id, t('lot.no_release')]])) })
  const save = async (close, now = d) => {
    const args = { supplier: F.supplier, items: F.lines.map((l) => ({ item: l.item.id, rel: l.rel })), reply_due: F.due }
    const again = async (v) => { try { save(close, { ...await call('deliveries.get', { id: d.id }), v }) } catch (e) { sayError(e) } }
    const out = d ? await act(() => call('deliveries.save', { ...deliveryArgs(now), ...args }), { again, seen: () => { close(); refresh() } }) : await act(() => makeDelivery(args))
    if (!out) return
    close()
    if (d) say(t('common.saved')); else { go('delivery', { id: out.id }); say(t('del.made')) }
  }
  const w = dialog((close) => ({
    title: t(d ? 'del.edit_title' : 'del.new'),
    body: h('div', { class: 'two-sides' }, h('div', {}, h('div', { class: 'form two' }, label(t('del.supplier'), pick(t('del.supplier'), F.supplier ?? '', [...(F.supplier == null ? [['', t('read.choose')]] : []), ...all.map((s) => [s.id, s.name])], (v) => { F.supplier = Number(v) || null; touched = true; w.draw() }, { id: 'delivery-supplier' })), label(t('del.reply_due'), h('input', { type: 'date', value: F.due, onchange: (e) => { F.due = e.target.value; touched = true; drawSoon(w.draw) } }))),
      h('h3', { class: 'dim small sub' }, t('del.items')), F.lines.length ? h('div', { class: 'box' }, F.lines.map((l) => h('div', { class: 'release', 'data-id': l.item.id }, h('span', { class: 'num dim' }, l.item.number), h('span', { class: 'cut' }, l.item.name),
        pick(`${t('field.rev')}: ${l.item.name}`, l.rel, l.uses.map((u) => [u.rel, revText(u.rev)]), (v) => { l.rel = Number(v); touched = true }), icoBtn('x', t('change.take_out_of', { name: l.item.name }), () => { F.lines = F.lines.filter((x) => x !== l); touched = true; w.draw(); picker.reread() }, { size: 14 })))) : h('p', { class: 'dim box pad center' }, t('del.items_none'))), picker),
    foot: [h('span', { class: 'gap' }), btn(t('common.cancel'), () => w.shut()), btn(t(d ? 'common.save' : 'del.make'), () => save(close), { cls: 'main', id: 'delivery-save', why: [F.supplier == null && t('del.supplier_first'), !F.lines.length && t('error.no_lines'), !F.due && t('change.day_first')] })],
  }), { cls: 'wide', sure: () => !touched || throwAway() })
}

// ---------- one delivery ----------
/** The words for the supplier while they are being written: { id, text, v }. `v` is the delivery they were begun on. */
let deliveryWords = null
const writeWords = (d, text) => { deliveryWords = { id: d.id, text, v: deliveryWords?.id === d.id ? deliveryWords.v : d.v } }
const wordsOf = (d) => deliveryWords?.id === d.id ? deliveryWords.text : d.message
screen('delivery', {
  nav: 'suppliers',
  load: ({ id }) => call('deliveries.get', { id }),
  dirty: () => deliveryWords != null && NOW.data != null && deliveryWords.text !== NOW.data.message,
  leave() { deliveryWords = null },
  draw(d) {
    const ready = d.state === 'ready'
    const ack = (l, kind) => { const a = l[kind]; return a ? h('span', { class: 'acked' }, h('span', { class: `cell ${kind === 'confirmed' ? 'green' : 'blue'}`, title: a.note || null }, svg(kind === 'confirmed' ? 'ok' : 'eye', 13), h('span', { class: 'cut' }, `${day(a.day)}${a.time ? ` ${a.time}` : ''}`, a.person && h('span', { class: 'small dim cut block' }, a.person))), icoBtn('x', t('del.unack', { name: l.item.name }), () => unack(l, kind), { size: 12, cls: 'tiny' }))
      : ready ? h('span', { class: 'dim' }, '-') : btn(t(kind === 'confirmed' ? 'pair.latest' : 'pair.opened'), () => ackDialog({ delivery: d.id, line: l.id, kind }), { cls: 'small', 'aria-label': `${t(kind === 'confirmed' ? 'pair.latest' : 'pair.opened')}: ${l.item.name}` }) }
    const shown = wordsOf(d), changed = shown !== d.message
    put('main', h('div', { class: 'page' },
      h('div', { class: 'head wraps' }, icoBtn('left', t('del.to_list'), () => go('suppliers', { view: 'deliveries' })), h('h1', {}, d.supplier.name), deliveryState(d), example(d.sample), h('span', { class: 'gap' }),
        ready && [btn(t('common.delete'), () => deleteDelivery(d), { cls: 'danger', icon: 'bin' }), btn(t('common.edit'), () => deliveryDialog({ d }), { icon: 'pen', id: 'delivery-edit' })],
        btn(t('del.pack'), async () => { const out = await act(() => call('deliveries.pack', { id: d.id })); if (out) keep(out.files) }, { icon: 'box', id: 'delivery-pack' }), btn(t(ready ? 'del.sent_yes' : 'del.send_again'), () => sentDialog(d), { cls: ready ? 'main' : '', icon: 'mail', id: 'delivery-sent' })),
      d.late && note('red', 'bad', h('span', {}, t('del.late', { day: day(d.reply_due) })), h('span', { class: 'gap' }), btn(t('sup.write_confirm'), () => ackDialog({ delivery: d.id }), { cls: 'small' })),
      ready && note('teal', 'mail', h('span', {}, t('del.how_to'))),
      h('div', { class: 'split board' }, h('div', {},
        h('div', { class: 'box scroll' }, h('table', { class: 'acks' }, h('thead', {}, h('tr', {}, [t('field.number'), t('field.name'), t('field.rev'), t('pair.opened'), t('pair.latest')].map((x) => h('th', {}, x)))),
          h('tbody', {}, d.lines.map((l) => h('tr', { 'data-id': l.id }, h('td', {}, itemLink(l.item)), h('td', { class: 'wide', title: l.item.name }, l.item.name), h('td', {}, revision(l.rev)), h('td', {}, l.opened || !l.confirmed ? ack(l, 'opened') : h('span', { class: 'dim small' }, t('del.with_confirm'))), h('td', {}, ack(l, 'confirmed'))))))),
        !ready && h('div', { class: 'tools under-box' }, btn(t('sup.paste'), () => readReply({ delivery: d.id }), { cls: 'small', icon: 'ai' }), h('span', { class: 'dim small' }, t('sup.hand_written'))),
        h('div', { class: 'panel words' }, h('h3', {}, t('del.message'), h('span', { class: 'gap' }), ready && btn(t('change.write_ai'), () => wordsDialog({ kind: 'delivery', id: d.id, use: (text) => { writeWords(d, text); redraw() } }), { cls: 'quiet small', icon: 'ai' }), btn(t('common.copy'), () => copyText(byId('delivery-words').value), { cls: 'small', icon: 'copy', id: 'delivery-copy' })),
          h('textarea', { rows: 13, id: 'delivery-words', 'aria-label': t('del.message'), value: shown, readOnly: !ready, oninput: (e) => { writeWords(d, e.target.value); byId('words-save').hidden = e.target.value === d.message } }),
          h('div', { class: 'tools', id: 'words-save', hidden: !changed }, h('span', { class: 'dim small' }, t('del.not_saved')), h('span', { class: 'gap' }), btn(t('common.undo'), () => { deliveryWords = null; redraw() }, { cls: 'small' }), btn(t('common.save'), () => saveWords(d), { cls: 'main small', id: 'words-keep' })))),
      h('aside', { class: 'panel board-side' }, h('h3', {}, t('del.about')), h('div', { class: 'kv' }, h('span', {}, t('del.reply_due')), h('b', { class: `num${d.late ? ' red-text' : ''}` }, day(d.reply_due)), h('span', {}, t('nav.changes')), h('span', {}, d.change ? link(d.change.number, () => openChange(d.change.id)) : '-'), h('span', {}, t('field.person')), h('span', {}, d.supplier.person || '-'), h('span', {}, t('field.mail')), h('span', { title: d.supplier.mail }, d.supplier.mail || '-', ' ', d.supplier.mail && icoBtn('copy', t('del.copy_mail'), () => copyText(d.supplier.mail), { size: 13, cls: 'tiny' })), h('span', {}, t('field.phone')), h('span', {}, d.supplier.phone || '-')),
        h('h3', { class: 'later' }, t('del.sends')), d.sends.length ? d.sends.map((s) => h('div', { class: 'feed' }, h('span', { class: 'dot sent' }), h('div', {}, t(`how.${s.how}`), h('div', { class: 'small dim num' }, day(s.day))))) : h('p', { class: 'dim small' }, t('del.not_sent'))))))
  },
})
async function saveWords(d, v = deliveryWords?.v ?? d.v) {
  const text = wordsOf(d)
  const again = async (now) => { try { Object.assign(d, await call('deliveries.get', { id: d.id }), { v: now }); deliveryWords = { id: d.id, text, v: now }; saveWords(d, now) } catch (e) { sayError(e) } }
  if (await act(async () => { const r = await call('deliveries.save', { ...deliveryArgs(d), v, message: text }); if (!r.conflict) { deliveryWords = TYPED.field = null; Object.assign(d, { message: text, v: r.v }) } return r }, { again, seen: () => { deliveryWords = null; refresh() } })) { say(t('common.saved')); redraw() }
}
async function deleteDelivery(d) {
  if (!await confirmAsk(t('del.delete_title'), t('del.delete_body'), t('common.delete'), true)) return
  if (await act(async () => { const r = await call('deliveries.delete', { id: d.id }); deliveryWords = null; Object.assign(NOW, { name: 'suppliers', args: { view: 'deliveries' }, data: null, ready: false }); return r })) { say(t('common.deleted')); show(true) }
}
async function unack(l, kind) { if (await act(() => call('deliveries.unack', { line: l.id, kind }))) say(t('del.unacked')) }
async function sentDialog(d) {
  if (deliveryWords?.id === d.id && deliveryWords.text !== d.message) { await saveWords(d); if (deliveryWords) return }
  const F = { day: S.today, how: 'mail' }
  const start = JSON.stringify(F)
  const save = async (close, v = d.v) => { if (await act(() => call('deliveries.sent', { id: d.id, v, ...F }), { again: (now) => save(close, now), seen: () => { close(); refresh() } })) { close(); say(t('del.sent_said')) } }
  const w = dialog((close) => ({ title: t(d.state === 'ready' ? 'del.sent_yes' : 'del.send_again'), body: h('div', { class: 'form' }, h('p', { class: 'dim' }, t('del.sent_body')), label(t('field.day'), h('input', { type: 'date', value: F.day, max: S.today, onchange: (e) => { F.day = e.target.value; drawSoon(w.draw) } })), h('div', {}, h('span', { class: 'dim small' }, t('del.how')), h('div', {}, seg(t('del.how'), F.how, ['mail', 'chat', 'hand', 'other'].map((x) => [x, t(`how.${x}`)]), (x) => { F.how = x; w.draw() })))),
    foot: [h('span', { class: 'gap' }), btn(t('common.cancel'), () => w.shut()), btn(t('change.write'), () => save(close), { cls: 'main', id: 'sent-yes', why: !F.day && t('change.day_first') })] }), { cls: 'narrow', sure: () => JSON.stringify(F) === start || throwAway() })
}
/** Lines that already had the answer are left as they were. */
const sayAcked = ({ n, skipped }) => say([(n > 0 || !skipped) && t('del.acked', { n }), skipped > 0 && t('del.acked_before', { n: skipped })].filter(Boolean).join(' '))
/** Writes down what a supplier answered about the lines of one delivery. */
async function ackDialog({ delivery, line, kind = 'confirmed' }) {
  let d
  try { d = await call('deliveries.get', { id: typeof delivery === 'object' ? delivery.id : delivery }) } catch (e) { return sayError(e) }
  const F = { kind, day: S.today, time: '', person: d.supplier.person ?? '', note: '', on: new Set(line != null ? [line] : d.lines.filter((l) => !l[kind]).map((l) => l.id)) }
  const looks = () => JSON.stringify([F.kind, F.day, F.time, F.person, F.note, [...F.on].sort()])
  const start = looks()
  const w = dialog((close) => ({
    title: t('del.ack_title', { name: d.supplier.name }),
    body: h('div', { class: 'form two' }, h('div', { class: 'all' }, seg(t('del.which'), F.kind, [['opened', t('pair.opened'), 'eye'], ['confirmed', t('pair.latest'), 'ok']], (k) => { F.kind = k; w.draw() })),
      h('div', { class: 'all box' }, d.lines.map((l) => h('div', { class: 'release', 'data-id': l.id }, check(l.item.number, F.on.has(l.id), (on) => { on ? F.on.add(l.id) : F.on.delete(l.id); w.draw() }, { 'aria-label': `${l.item.number} ${l.item.name}` }), h('span', { class: 'cut' }, l.item.name), h('b', { class: 'num' }, revText(l.rev))))),
      label(t('field.day'), h('input', { type: 'date', id: 'ack-day', value: F.day, max: S.today, onchange: (e) => { F.day = e.target.value; drawSoon(w.draw) } })), label(t('del.time_free'), h('input', { type: 'time', value: F.time, onchange: (e) => { F.time = e.target.value } })),
      label(t('del.person'), h('input', { type: 'text', id: 'ack-person', value: F.person, oninput: (e) => { F.person = e.target.value } }), { class: 'all' }), label(t('del.ground'), h('textarea', { rows: 2, placeholder: t('del.ground_hint'), value: F.note, oninput: (e) => { F.note = e.target.value } }), { class: 'all' }), h('p', { class: 'dim small all' }, t('sup.hand_written'))),
    foot: [h('span', { class: 'gap' }), btn(t('common.cancel'), () => w.shut()), btn(t('change.write'), async () => {
      const rows = [...F.on].map((x) => ({ line: x, kind: F.kind, day: F.day, time: F.time || null, person: F.person.trim(), note: F.note.trim() }))
      const out = await act(() => call('deliveries.ack', { rows }))
      if (out) { close(); sayAcked(out) }
    }, { cls: 'main', id: 'ack-yes', why: [!F.on.size && t('error.no_lines'), !F.day && t('change.day_first'), F.day > S.today && t('del.day_ahead')] })],
  }), { cls: 'narrow', sure: () => looks() === start || throwAway() })
}
