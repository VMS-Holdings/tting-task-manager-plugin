// Reads a delivery note or a message into lines: rules at once, then the model for what a person has not touched.
function openReader(form) {
  const { kind } = form, partnerKind = Sheet.partnerKind(kind)
  const AI_WAIT = 65000
  let rows = null, job = 0, state = ''
  let partner = null, unknown = '', at = null, badDate = false
  const touched = { partner: false, at: false, gone: [] }

  const box = h('textarea', { id: 'read-box', placeholder: t('read.hint'), 'aria-label': t('read.hint'), oninput: () => { goBtn.disabled = !box.value.trim() } })
  const goBtn = btn(t('read.go'), go, { icon: 'spark', cls: 'ai', id: 'read-go', disabled: true })
  const right = h('div', { class: 'read-out' }), note = h('div', { class: 'read-note', role: 'status' }), head = h('div', { class: 'fields' }), list = h('div', { class: 'lines' })
  const skipped = h('span', { class: 'sub' })
  const apply = btn(t('act.apply'), use, { cls: 'main', id: 'read-apply', disabled: true })

  function example() {
    const first = S.partners.find((p) => p.kind === partnerKind && !p.deleted_at)
    box.value = t(`read.sample_${kind}`, { partner: first?.name ?? '', date: ymd(addDays(Date.now(), -1)) }).trim()
    goBtn.disabled = false
    goBtn.focus()
  }
  async function go() {
    const text = box.value.trim()
    if (!text) return say(t('error.nothing'), { error: true })
    if ([...text].length > 10000 || text.split('\n').length > 200) return say(t('error.too_long'), { error: true, ms: 8000 })
    const mine = ++job
    Object.assign(touched, { partner: false, at: false, gone: [] })
    goBtn.disabled = true
    let first
    try { first = await call('read.text', { kind, text, ai: false }) } catch (e) { if (mine === job) { goBtn.disabled = false; sayError(e) } return }
    if (mine !== job) return
    rows = null
    take(first)
    state = 'asking'
    draw()
    let got = null
    try { got = await Promise.race([call('read.text', { kind, text, ai: true }), new Promise((r) => setTimeout(() => r(null), AI_WAIT))]) } catch (e) { console.error(e) }
    if (mine !== job) return
    goBtn.disabled = false
    if (got?.by === 'model') { take(got); state = '' } else state = 'rules'
    draw()
  }
  function stop() { job++; state = 'stopped'; goBtn.disabled = false; drawNote(); count() }

  /** Takes an answer in. Lines, the partner and the date that a person changed stay as they are. */
  function take(got) {
    if (!touched.partner) { const p = got.partner?.id != null ? partnerOf(got.partner.id) : null; partner = p && !p.deleted_at ? p.id : null; unknown = partner ? '' : got.partner?.name ?? '' }
    if (!touched.at) { at = got.at ?? null; badDate = !!got.bad_date }
    const next = got.rows.map((r) => ({ src: r.src, item: r.item != null && itemOf(r.item) ? r.item : null, text: plain(r.qty), check: !!r.check, hand: false }))
    for (const src of touched.gone) { const n = next.findIndex((r) => r.src === src && !r.hand); if (n >= 0) next.splice(n, 1) }
    ;(rows ?? []).forEach((old, n) => {
      if (!old.hand) return
      const same = next.findIndex((r) => r.src === old.src && !r.hand)
      if (same >= 0) next[same] = old
      else next.splice(Math.min(n, next.length), 0, old)
    })
    rows = next
  }

  // ---------- what was read ----------
  const notes = {
    asking: () => h('div', { class: 'note' }, spin(), h('span', { class: 'gap' }, t('read.asking')), link(t('act.stop'), stop, { id: 'read-stop' })),
    rules: () => h('div', { class: 'note soon' }, svg('info', 17), h('span', {}, t('read.by_rules'))),
    stopped: () => h('div', { class: 'note soon' }, svg('info', 17), h('span', {}, t('read.stopped'))),
  }
  const drawNote = () => refill(note, notes[state]?.())
  function drawHead() {
    const suggest = unknown && !partner && h('div', { class: 'unknown' }, h('span', { class: 'cut' }, unknown), link(t('partner.suggest'), () => {
      if (typeof openPartnerForm !== 'function') return say(t('error.failed'), { error: true })
      openPartnerForm({ kind: partnerKind, name: unknown }, async (id) => { if (!partnerOf(id)) await load({ quiet: true }); partner = id; unknown = ''; touched.partner = true; drawHead() })
    }))
    refill(head, partnerKind && h('div', { class: 'field' }, h('span', { class: 'sub' }, t('field.partner')), Sheet.partnerField(partner, partnerKind, (id) => { partner = id; touched.partner = true; if (id) { unknown = ''; drawHead() } }), suggest),
      h('div', { class: 'field' }, h('span', { class: 'sub' }, t('field.date')), Sheet.whenPicker({ value: at, onchange: (v) => { at = v; touched.at = true; badDate = false; warn.hidden = true } })))
    const warn = h('p', { class: 'warn', hidden: !badDate }, t('read.bad_date'))
    head.append(warn)
  }
  /** The words of a line without the quantity at its end: a start for the name of a new item. */
  const nameIn = (row) => (row.text ? row.src.replace(new RegExp(`\\s*[x×]?\\s*${row.text.replace(/[.,]/g, '\\$&')}\\s*[^\\s\\d]{0,5}\\s*$`), '') : row.src).trim() || row.src
  function line(row, n) {
    const node = h('div', { class: 'ln', 'data-row': n, 'data-id': n })
    const own = () => { row.hand = true; row.check = false }
    const create = (name) => Sheet.newItem({ name }, (i) => { row.item = i.id; own(); face(); count() })
    const picker = () => itemPicker({ label: t('pick.choose'), hint: t('pick.choose'), icon: 'search', onpick: (i) => { row.item = i.id; own(); face(); count(); node.querySelector('input.num')?.focus() }, onadd: (typed) => create(typed || nameIn(row)) })
    function face() {
      const item = row.item && itemOf(row.item)
      const qty = h('input', { class: 'num', value: row.text, inputmode: 'decimal', autocomplete: 'off', 'aria-label': `${row.src} ${t('field.qty')}`,
        oninput: () => { row.text = qty.value; own(); mark(); count() },
        onkeydown: (e) => { if (e.key === 'Enter' && !e.isComposing) { e.preventDefault(); (node.nextElementSibling?.querySelector('input.num') ?? apply).focus() } } })
      Sheet.grab(qty)
      const pill = h('span', { class: 'pill soon' }, t('read.check'))
      const mark = () => { const doubt = row.check || !item || !row.text.trim(); pill.hidden = !doubt; qty.classList.toggle('over', doubt && !!item); qty.setAttribute('aria-invalid', String(Sheet.badQty(kind, row.text))); qty.title = Sheet.badQty(kind, row.text) ? Sheet.qtyError(kind) : '' }
      const chosen = item ? h('button', { class: 'chosen', type: 'button', title: t('pick.choose'), onclick: () => { const p = picker(); chosen.replaceWith(p); p.input.focus(); p.input.addEventListener('blur', () => setTimeout(() => { if (p.isConnected && popped?.anchor !== p && document.activeElement !== p.input) face() }, 200)) } }, thing(item, 32), svg('down', 14))
        : h('span', { class: 'lost' }, picker(), link(t('read.new_item'), () => create(nameIn(row))))
      refill(node, h('span', { class: 'src sub' }, row.src), chosen, qty, h('span', { class: 'doubt' }, pill),
        icoBtn('x', t('sheet.file_remove', { name: row.src }), () => { touched.gone.push(row.src); rows.splice(rows.indexOf(row), 1); drawRows() }, { size: 13 }))
      mark()
    }
    face()
    return node
  }
  function drawRows() {
    if (rows.length) refill(list, h('div', { class: 'hd' }, h('span', {}, t('read.source')), h('span', {}, t('field.item')), h('span', {}, t(kind === 'adjust' ? 'sheet.new_qty' : 'field.qty'))), rows.map(line))
    else refill(list, h('p', { class: 'empty' }, t('read.nothing')))
    count()
  }
  function count() {
    const good = (rows ?? []).filter((r) => r.item && itemOf(r.item)), lost = (rows ?? []).length - good.length
    refill(skipped, lost > 0 && t('read.skipped', { n: lost }))
    apply.disabled = !good.length || good.some((r) => Sheet.badQty(kind, r.text))
  }
  function draw() {
    if (popped && right.contains(popped.anchor)) closePop()
    // Keeps the cursor in the quantity that is being typed when the model's answer arrives.
    const on = document.activeElement?.closest?.('[data-row]'), row = on && list.contains(on) && document.activeElement.matches('input.num') ? list.rows?.[Number(on.dataset.row)] : null
    if (!note.isConnected) refill(right, note, head, list)
    refill(goBtn, svg('spark', 17), t('read.again'))
    drawNote(); drawHead(); drawRows()
    list.rows = [...rows]
    const back = row && rows.indexOf(row)
    if (back != null && back >= 0) list.querySelector(`[data-row="${back}"] input.num`)?.focus()
  }

  /** The same item twice adds up; an adjustment takes the last. */
  function use() {
    const sums = new Map()
    for (const r of rows) {
      if (!r.item || !itemOf(r.item)) continue
      const qty = Sheet.qtyOf(kind, r.text)
      if (kind === 'adjust') sums.set(r.item, qty ?? sums.get(r.item) ?? null)
      else sums.set(r.item, qty == null ? sums.get(r.item) ?? null : sum([sums.get(r.item), qty]))
    }
    job++
    const out = { lines: [...sums].map(([item, qty]) => ({ item, qty })), partner, at }
    d.close()
    form.take(out)
  }

  const d = dialog({ title: t('read.title'), cls: 'big2 full read', focus: '#read-box', onclose: () => { job++ },
    keep: () => (!box.value.trim() && !rows) || confirmAsk(t('safety.leave'), t('item.leave_body'), t('act.close'), true),
    body: h('div', { class: 'read' }, h('div', { class: 'read-in' }, box, h('div', { class: 'acts' }, goBtn, btn(t('read.example'), example, { cls: 'text', id: 'read-example' })), h('p', { class: 'sub' }, t('read.sent'))), right),
    foot: [skipped, h('span', { class: 'gap' }), btn(t('act.cancel'), () => d.leave()), apply] })
  refill(right, h('div', { class: 'empty' }, svg('spark', 40, 1.3), h('p', {}, t('read.start'))))
}
