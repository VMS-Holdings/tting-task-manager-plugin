// One expense in a window, and the windows that open from it: splitting, shares, a pair that looks the same, several at once, limits.
const RECEIPT_TYPES = '.jpg,.jpeg,.png,.webp,.pdf'
const MAX_AMOUNT = 999_999_999_999
const later = (act, ms) => { let timer; return (...a) => { clearTimeout(timer); timer = setTimeout(() => act(...a), ms) } }
const same = (a, b) => JSON.stringify(a ?? null) === JSON.stringify(b ?? null)

/** Puts nodes in place only when they differ from what is there, so that a button being pressed is not taken away. */
function swap(id, nodes) {
  const box = byId(id), made = h('div', {}, nodes)
  const look = (x) => x.innerHTML + [...x.querySelectorAll('input')].map((i) => `${i.checked}${i.value}`).join()
  if (look(box) !== look(made)) box.replaceChildren(...made.childNodes)
}
/** A list to search in, under a button. `groups(q)` gives [{ title, wait, items: [{ text, hint, on, act }] }]; `keepOpen` for picking several. */
function picker(anchor, { label, groups, keepOpen = false }) {
  const input = h('input', { type: 'text', 'aria-label': t('act.search'), placeholder: t('act.search'), oninput: () => fill() })
  const list = h('div', { class: 'picks' })
  const close = (back) => {
    removeEventListener('pointerdown', outside, true)
    if (!box.isConnected) return
    put('over')
    if (back) (byId(anchor.id) ?? anchor).focus()
  }
  const outside = (e) => { if (!box.contains(e.target)) close() }
  const fill = () => {
    const at = [...list.querySelectorAll('button')].indexOf(document.activeElement)
    const found = groups(input.value.trim()).filter((g) => g && (g.items.length || g.wait))
    list.replaceChildren(...(found.length ? found : [{ items: [], title: t('expense.no_match') }]).flatMap((g) => [g.title && h('div', { class: 'sep' }, g.title, g.wait && spin()),
      ...g.items.map((i) => h('button', { type: 'button', class: i.cls ?? '', 'aria-pressed': String(!!i.on), onclick: async () => { if (!keepOpen) close(true); await i.act(); if (keepOpen && box.isConnected) { if (!i.on) input.value = ''; fill() } } }, h('span', { class: 'tick' }, i.on && svg('check', 14)), h('span', { class: 'say' }, h('span', { class: 'cut' }, i.text), i.hint && h('small', {}, i.hint))))].filter(Boolean)))
    if (at >= 0) list.querySelectorAll('button')[at]?.focus()
  }
  const box = h('div', { class: 'menu pick', role: 'dialog', 'aria-label': label, onkeydown: (e) => {
    if (e.isComposing) return
    const all = [...list.querySelectorAll('button')], at = all.indexOf(document.activeElement)
    if (e.key === 'Escape') { e.stopPropagation(); close(true) }
    if (e.key === 'Tab') { e.stopPropagation(); close(true) }
    if (e.key === 'Enter' && at < 0) { e.preventDefault(); all[0]?.click() }
    if (e.key === 'ArrowDown') { e.preventDefault(); all[Math.min(at + 1, all.length - 1)]?.focus() }
    if (e.key === 'ArrowUp') { e.preventDefault(); at <= 0 ? input.focus() : all[at - 1].focus() }
  } }, input, list)
  box.style.width = `${Math.max(240, anchor.getBoundingClientRect().width)}px`
  place(box, anchor)
  addEventListener('pointerdown', outside, true)
  fill()
  input.focus()
  return { fill, open: () => box.isConnected }
}

const asked = new Map()
/** A button that looks like a select and opens the categories: the recent ones, what the AI thinks, and all of them. `about()` gives what to ask about. */
function categoryButton(id, value, act, { about, none = true, extra = {} } = {}) {
  const c = categoryOf(value)
  return h('button', { type: 'button', class: 'combo' + (c ? '' : ' empty'), id, 'aria-haspopup': 'dialog', onclick: (ev) => {
    const draft = about?.()
    const key = draft?.shop && JSON.stringify([draft, S.categories.length])
    const item = (x, hint) => ({ text: x.full, hint, on: x.id === value, act: () => act(x.id, '') })
    const p = picker(ev.currentTarget, { label: t('col.category'), groups: (q) => {
      const usable = S.categories.filter((x) => x.on || x.id === value)
      const has = usable.filter((x) => plainText(`${x.full} ${x.code_used}`).includes(plainText(q)))
      const got = key && asked.get(key)
      const ai = (got?.list ?? []).filter((x) => usable.some((u) => u.id === x.category))
      return [
        !q && { title: t('expense.recent'), items: S.recent.categories.map((x) => usable.find((u) => u.id === x)).filter(Boolean).slice(0, 5).map((x) => item(x)) },
        !q && key && { title: t(got?.by === 'rules' ? 'expense.last_pick' : 'list.suggest_one'), wait: !got, items: ai.map((x) => ({ ...item(categoryOf(x.category), x.why), cls: 'ai', act: () => act(x.category, pickedBy(x.from)) })) },
        { title: q ? null : t('act.all'), items: has.map((x) => item(x)) },
        !q && none && value != null && { title: ' ', items: [{ text: t('list.no_category'), act: () => act(null, '') }] },
      ]
    } })
    if (key && !asked.get(key)) call('expense.suggest', { draft }).then((out) => asked.set(key, { by: out.by, list: out.list?.[0]?.picks ?? [] }), () => asked.set(key, { by: 'rules', list: [] })).then(() => p.open() && p.fill())
  }, ...extra }, h('span', { class: 'cut' }, c?.full ?? t('expense.pick_category')))
}
/** The people of an expense: the one who paid stays, the others come and go. */
function peopleButton(id, owner, chosen, act) {
  const add = async (name, inside) => {
    const out = await run(() => call('person.save', { name, team: '', inside }))
    if (out) await act([...chosen(), out.id])
  }
  return h('button', { type: 'button', class: 'icon plus', id, 'aria-label': t('expense.add_person'), title: t('expense.add_person'), 'aria-haspopup': 'dialog', onclick: (ev) => picker(ev.currentTarget, { label: t('col.attendees'), keepOpen: true, groups: (q) => {
    const now = chosen()
    const has = S.people.filter((p) => p.id !== owner() && (!p.hidden || now.includes(p.id)) && plainText(`${p.name} ${p.team}`).includes(plainText(q)))
    const item = (p) => ({ text: p.name, hint: [t(p.inside ? 'share.inside' : 'share.outside'), p.team].filter(Boolean).join(', '), on: now.includes(p.id), act: () => act(now.includes(p.id) ? now.filter((x) => x !== p.id) : [...now, p.id]) })
    const recent = S.recent.people.filter((x) => has.some((p) => p.id === x)).slice(0, 5)
    return [
      !q && { title: t('expense.recent'), items: recent.map((x) => item(personOf(x))) },
      { title: q ? null : t('act.all'), items: has.map(item) },
      q && q.length <= 40 && !S.people.some((p) => p.name === q && !p.hidden) && { title: t('expense.new_person'), items: [{ text: t('expense.add_inside', { name: q }), act: () => add(q, true) }, { text: t('expense.add_outside', { name: q }), act: () => add(q, false) }] },
    ]
  } }) }, svg('plus', 14))
}

// ---------- pictures ----------
const paper = (w, hgt) => { let d = 'M4 6'; const step = (w - 8) / 20; for (let i = 0; i < 20; i++) d += `l${step} ${i % 2 ? -5 : 5}`; d += `V${hgt - 6}`; for (let i = 0; i < 20; i++) d += `l${-step} ${i % 2 ? 5 : -5}`; return `${d}z` }
const wide = (text) => [...String(text)].reduce((n, c) => n + (c.charCodeAt(0) > 0x2e80 ? 1 : 0.56), 0)
const clip = (text, max) => { let s = String(text ?? ''); if (wide(s) <= max) return s; while (wide(s) > max - 1) s = [...s].slice(0, -1).join(''); return `${s}…` }
/** A slip of the card, or a plain receipt, drawn from what is known of the expense. */
function expensePicture(e) {
  const NS = 'http://www.w3.org/2000/svg'
  const el = (tag, props, text) => { const n = document.createElementNS(NS, tag); for (const [k, v] of Object.entries(props)) n.setAttribute(k, v); if (text != null) n.textContent = text; return n }
  const card = e.method !== 'cash' && (e.last4 || e.approval_no)
  const rows = [
    card && [t('col.card'), [e.card_name, e.last4 && `**** ${e.last4}`].filter(Boolean).join(' ')], e.approval_no && [t('col.approval_no'), e.approval_no], [t('col.date'), `${day(e.date)} ${e.time ?? ''}`.trim()],
    e.biz_no && [t('col.biz_no'), e.biz_no], e.kind && [t('col.kind'), e.kind], e.address && [t('col.address'), e.address],
  ].filter(Boolean)
  const sums = [e.vat != null && e.vat > 0 && [t('col.supply'), money(e.amount - e.vat, e.currency)], e.vat != null && e.vat > 0 && [t('col.vat'), money(e.vat, e.currency)]].filter(Boolean)
  const H = 150 + rows.length * 21 + sums.length * 20
  const svg = el('svg', { xmlns: NS, viewBox: `0 0 230 ${H}`, width: 230, height: H, role: 'img', 'aria-label': `${e.shop} ${money(e.amount, e.currency)}`, 'font-family': '-apple-system, "Apple SD Gothic Neo", "Hiragino Sans", "PingFang SC", sans-serif' })
  svg.append(el('path', { d: paper(230, H), fill: '#ffffff', stroke: '#c9ccd2' }))
  svg.append(el('text', { x: 115, y: 32, 'text-anchor': 'middle', 'font-size': 10, fill: '#6a6e76' }, t(card ? 'expense.slip' : 'sample.receipt')), el('text', { x: 115, y: 53, 'text-anchor': 'middle', 'font-size': 15, 'font-weight': 700, fill: '#24262b' }, clip(e.shop, 12.5)))
  let y = 80
  const line = (a, b, big) => { svg.append(el('text', { x: 18, y, 'font-size': big ? 13 : 10.5, 'font-weight': big ? 700 : 400, fill: big ? '#24262b' : '#6a6e76' }, clip(a, 8)), el('text', { x: 212, y, 'text-anchor': 'end', 'font-size': big ? 14 : 10.5, 'font-weight': big ? 700 : 400, fill: '#24262b' }, clip(b, 12))); y += big ? 24 : 20 }
  const rule = () => { svg.append(el('path', { d: `M18 ${y - 8}h194`, stroke: '#a5a9b1', 'stroke-dasharray': '3 3' })); y += 12 }
  rows.forEach(([a, b]) => line(a, b))
  rule()
  sums.forEach(([a, b]) => line(a, b))
  y += 4
  line(t('sample.total'), `${money(e.amount, e.currency)} ${e.currency}`, true)
  return svg
}
const wholeFiles = new Map()
function fileOf(id) {
  if (!wholeFiles.has(id)) {
    if (wholeFiles.size > 24) wholeFiles.delete(wholeFiles.keys().next().value)
    wholeFiles.set(id, wholeFile(id).catch((e) => { wholeFiles.delete(id); throw e }))
  }
  return wholeFiles.get(id)
}
/** The whole picture of a file, in the place it is given. */
function bigPicture(id, act) {
  const box = h('button', { type: 'button', class: 'photo', 'aria-label': t('viewer.open'), title: t('viewer.open'), onclick: act }, spin())
  fileOf(id).then((f) => box.replaceChildren(f.type?.startsWith('image/') ? h('img', { alt: f.name, src: `data:${f.type};base64,${f.b64}` }) : h('span', { class: 'paperfile' }, svg('pdf', 34), h('span', { class: 'cut' }, f.name))), () => box.replaceChildren(h('span', { class: 'hint' }, t('viewer.gone'))))
  return box
}

// ---------- the limit, as a bar ----------
const barOf = ({ approved = 0, review = 0, open = 0 }, limit) => {
  const used = approved + review + open, whole = Math.max(limit, used) || 1
  const part = (cls, n) => n > 0 && h('i', { class: cls, style: `width:${(n / whole) * 100}%` })
  return h('div', { class: 'bar', role: 'img', 'aria-label': t('usage.bar', { used: money(used), limit: money(limit) }) }, limit === 0 && !used ? h('i', { class: 'd', style: 'width:100%' }) : [part('d', approved), part('r', review), part('o', open)])
}
const partOf = (state) => (state === 'approved' ? 'approved' : state === 'review' ? 'review' : 'open')
const legend = (u) => h('div', { class: 'legend' }, [['done', 'approved', u.approved], ['review', 'review', u.review], ['open', 'open', u.open]].map(([c, k, n]) => h('span', {}, h('i', { style: `background:var(--bar-${c})` }), t(`usage.${k}`), ' ', h('span', { class: 'num' }, money(n ?? 0)))))

// ---------- the window ----------
const WRONG_FIELD = { need_amount: 'amount', bad_amount: 'amount', need_shop: 'shop', need_date: 'date', bad_date: 'date', bad_time: 'time', need_method: 'method', bad_method: 'method', vat_over: 'vat', need_rate: 'rate', zero_base: 'rate', bad_currency: 'currency', need_memo: 'memo', long_memo: 'memo', share_sum: 'attendees', bad_refund: 'refund', limited_category: 'category' }
const ID_OF = { biz_no: 'f-biz', rate: 'f-rate' }
const fieldId = (name) => ID_OF[name] ?? `f-${name}`
const TOGETHER = [['amount', 'currency', 'rate'], ['method', 'last4'], ['attendees', 'share_mode', 'shares'], ['vat', 'vat_manual']]
const refundsByDefault = (method) => ['personal_card', 'other_card', 'cash'].includes(method)
/** The number of a rate with a point, or '' when it is none. */
function readRate(text) {
  let v = String(text ?? '').normalize('NFKC').replace(/\s/g, '')
  if ((1.1).toLocaleString(lang).includes(',')) v = v.replace(/\./g, '').replace(',', '.')
  v = v.replace(/,/g, '')
  return /^\d+(\.\d+)?$/.test(v) && Number(v) > 0 ? v : ''
}
const rateText = (rate) => (rate ? ((1.1).toLocaleString(lang).includes(',') ? String(rate).replace('.', ',') : String(rate)) : '')
const draftOf = (e) => ({
  amount: e.amount, currency: e.currency, rate: e.currency === baseCurrency() ? '' : e.rate ?? '', vat: e.vat ?? 0, vat_manual: !!e.vat_manual, shop: e.shop, biz_no: e.biz_no ?? '', date: e.date, time: e.time ?? '', method: e.method, last4: e.last4 ?? '',
  person: e.person, category: e.category ?? null, memo: e.memo ?? '', attendees: e.attendees.map((a) => a.person), share_mode: e.share_mode ?? 'equal', shares: e.share_mode === 'manual' ? e.attendees.map((a) => a.share) : null,
  refund: !!e.refund, refund_manual: e.refund_manual ?? null, report: e.report ?? null, receipts: [...e.receipts],
})
function newDraft(job) {
  const way = kept('way', { method: '', last4: '' })
  const found = job?.found ?? {}
  return { amount: job?.amount || null, currency: job?.currency || baseCurrency(), rate: '', vat: found.vat ?? 0, vat_manual: found.vat != null, shop: job?.shop ?? '', biz_no: found.biz_no ?? '', date: job ? job.date || '' : S.today, time: found.time ?? '', method: way.method, last4: way.last4,
    person: me().id, category: null, memo: '', attendees: [me().id], share_mode: 'equal', shares: null, refund: refundsByDefault(way.method), refund_manual: null, report: null, receipts: job?.file ? [job.file] : [] }
}

/** Opens an expense; `ids` is the order the arrows go through. Without an id it is a new one. */
function openExpense(id, ids = [], { job = null } = {}) {
  let e, d, start, text, wrong, preview, more, busy, rateNote, touched, asks, shownPhoto, by
  const w = {}
  const isNew = () => e == null
  const readOnly = () => e?.state === 'approved' || e?.state === 'trash'
  const locked = () => !!e?.locked || readOnly()
  const foreign = () => d.currency !== baseCurrency()
  const seat = (expense) => {
    e = expense
    start = e ? draftOf(e) : newDraft(job)
    d = structuredClone(start)
    text = { amount: moneyText(d.amount, d.currency), vat: isNew() && !d.vat_manual ? '' : moneyText(d.vat), rate: rateText(d.rate), refund: '' }
    wrong = {}; preview = null; more = { remember: false, existing: false }; busy = false; rateNote = ''; touched = new Set(); asks = null; shownPhoto = 0; by = ''
  }
  const changed = () => Object.keys(d).filter((k) => !same(d[k], start[k]))
  const dirty = () => !readOnly() && (changed().length > 0 || more.remember)
  const auto = (k) => touched.has(`auto_${k}`)

  // ---------- what the server thinks of it while it is typed ----------
  let asking = 0
  const canAsk = () => (d.amount > 0 || d.shop.trim()) && !readOnly()
  const look = async () => {
    const mine = ++asking
    if (!canAsk()) { if (preview) { preview = null; paint() } return }
    let p
    try { p = await call('expense.preview', args(true)) } catch { return }
    if (mine !== asking || !w.open()) return
    preview = p
    if (!d.vat_manual && p.vat_auto != null) {
      const moved = isNew() || start.amount !== d.amount || start.method !== d.method || start.currency !== d.currency
      d.vat = moved ? p.vat_auto : start.vat
      if (document.activeElement?.id !== 'f-vat') text.vat = moneyText(d.vat)
    }
    if (isNew() && !touched.has('category') && p.rule && !same(d.category, p.rule.category)) { d.category = p.rule.category; touched.add('auto_category') }
    if (isNew() && !touched.has('memo') && p.rule?.memo && d.memo !== p.rule.memo) { d.memo = p.rule.memo; touched.add('auto_memo') }
    paint()
  }
  const lookSoon = later(look, 260)
  const args = (all) => {
    const keys = new Set(isNew() || all ? Object.keys(d) : [...changed(), ...e.doubts.filter((k) => k in d)])
    if (!isNew()) for (const group of TOGETHER) if (group.some((k) => keys.has(k))) group.forEach((k) => keys.add(k))
    if (e?.locked) for (const k of ['amount', 'currency', 'rate', 'vat', 'vat_manual', 'shop', 'date']) keys.delete(k)
    if (!all) for (const k of ['category', 'memo']) if (auto(k)) keys.delete(k)
    const out = Object.fromEntries([...keys].map((k) => [k, d[k]]))
    if (foreign() && 'vat' in out) out.vat = 0
    if (out.shares == null) delete out.shares
    if ('category' in out && by) out.category_by = by
    return e ? { id: e.id, ...out } : out
  }

  // ---------- changing it ----------
  const clearManualRefund = async () => {
    if (d.refund_manual == null) return true
    asks ??= confirmAsk(t('expense.refund_reset'), t('expense.refund_reset_body'), t('expense.go_on')).finally(() => setTimeout(() => { asks = null }))
    if (!(await asks)) return false
    d.refund_manual = null
    return true
  }
  const evenAgain = () => { if (d.share_mode === 'manual') { d.share_mode = 'equal'; d.shares = null; say(t('share.reset')) } }
  /** The mistake of a field goes away as soon as the field is typed in, without drawing the window again. */
  const fine = (k) => {
    if (!wrong[k]) return
    delete wrong[k]
    const node = byId(fieldId(k))
    node?.removeAttribute('aria-invalid')
    node?.closest('.field')?.querySelectorAll('.wrong').forEach((x) => x.remove())
  }
  const set = (k, v, redraw = true) => { d[k] = v; touched.add(k); touched.delete(`auto_${k}`); fine(k); if (redraw) w.draw(); lookSoon() }
  const pickCategory = async (v, from) => { if (v !== d.category && (await clearManualRefund())) { by = from; set('category', v) } else w.draw() }
  const setPeople = async (list) => { if (!(await clearManualRefund())) return; d.attendees = list; evenAgain(); set('attendees', list) }
  const setPerson = async (v) => { const old = d.person; d.person = v; await setPeople([v, ...d.attendees.filter((x) => x !== old && x !== v)]) }
  const amountDone = async () => {
    if (d.amount === (text.kept ?? start.amount)) return
    if (!(await clearManualRefund())) d.amount = text.kept ?? start.amount
    else { if (d.share_mode === 'manual') setTimeout(() => w.draw(), 200); evenAgain(); text.kept = d.amount }
    if (d.amount != null) text.amount = moneyText(d.amount, d.currency)
    // Drawing the window again here would take away the button whose press ended the typing.
    if (byId('f-amount')) byId('f-amount').value = text.amount
    paint(); lookSoon()
  }
  const fetchRate = async () => {
    if (!foreign() || !d.date || locked()) return
    const [currency, date] = [d.currency, d.date]
    rateNote = t('expense.rate_wait')
    w.draw()
    const out = await call('rate.get', { currency, date }).catch(() => null)
    if (!w.open() || currency !== d.currency || date !== d.date) return
    if (out?.rate && !touched.has('rate')) { d.rate = String(out.rate); text.rate = rateText(d.rate); delete wrong.rate }
    rateNote = out?.rate ? t('expense.rate_of', { date: day(out.date || date) }) : t('expense.rate_none')
    w.draw(); lookSoon()
  }
  const setCurrency = (v) => { d.currency = v; touched.delete('rate'); d.rate = ''; text.rate = ''; rateNote = ''; d.amount = readMoney(text.amount, v); if (d.amount != null) text.amount = moneyText(d.amount, v); w.draw(); foreign() ? fetchRate() : lookSoon() }
  const attach = async (files) => {
    if (readOnly()) return
    files = files.filter((f) => /\.(jpe?g|png|webp|pdf)$/i.test(f.name))
    if (!files.length) return say(t('error.file_type'), { error: true })
    if (d.receipts.length + files.length > 5) return say(t('expense.five'), { error: true })
    if (files.some((f) => f.size > 10 * 1024 * 1024)) return say(t('error.file_big'), { error: true })
    try {
      const { ids: added = [] } = await call('file.put', { files: files.map(({ name, b64, path }) => (path ? { name, path } : { name, b64 })) })
      d.receipts = [...d.receipts, ...added]
      shownPhoto = d.receipts.length - 1
      w.draw(); lookSoon()
    } catch (x) { sayError(x) }
  }

  // ---------- saving ----------
  const check = () => {
    const bad = (k, key) => ({ [k]: t(`error.${key}`) })
    if (!text.amount.trim()) return bad('amount', 'need_amount')
    if (!(d.amount > 0) || d.amount > MAX_AMOUNT) return bad('amount', 'bad_amount')
    if (!d.shop.trim()) return bad('shop', 'need_shop')
    if (d.shop.length > 100) return bad('shop', 'too_long')
    if (!d.date) return bad('date', 'need_date')
    if (!d.method) return bad('method', 'need_method')
    if (foreign() && !d.rate) return bad('rate', 'need_rate')
    if (!foreign() && (d.vat == null || d.vat < 0 || d.vat > d.amount)) return bad('vat', 'vat_over')
    if (categoryOf(d.category)?.need_memo && !d.memo.trim()) return bad('memo', 'need_memo')
    if (d.memo.length > 200) return bad('memo', 'long_memo')
    if (d.share_mode === 'manual' && d.shares.reduce((a, n) => a + n, 0) !== d.amount) return bad('attendees', 'share_sum')
    return null
  }
  const stopAt = (found) => { wrong = found; w.draw(); byId(fieldId(Object.keys(found)[0]))?.focus() }
  const send = (extra = {}) => call('expense.save', { ...args(), ...(e ? { rev: e.rev } : {}), ...(job && !e ? { job: job.id } : {}), ...(more.remember ? { remember: true, remember_existing: more.existing } : {}), ...extra })
  const shownValue = (k, v) => {
    if (v == null || v === '') return ''
    if (k === 'amount') return `${money(v, d.currency)} ${d.currency}`
    if (['vat', 'refund_manual'].includes(k)) return money(v)
    if (k === 'category') return categoryOf(v)?.full ?? ''
    if (k === 'person') return personOf(v)?.name ?? ''
    if (k === 'attendees') return v.map((x) => personOf(x.person ?? x)?.name).join(', ')
    if (k === 'method') return t(`method.${v}`)
    if (k === 'report') return reportOf(v)?.title ?? ''
    if (k === 'date') return day(v)
    if (k === 'receipts') return comma(v.length)
    if (typeof v === 'boolean') return t(v ? 'sheet.yes' : 'sheet.no')
    return String(v)
  }
  const labelOf = (k) => t({ receipts: 'col.receipt', rate: 'expense.rate', refund_manual: 'col.refund_amount' }[k] ?? `col.${k}`)
  const settle = async ({ gone, now, fields = [] }) => {
    const seen = ['vat_manual', 'share_mode', 'shares']
    const answer = await askConflict(gone, fields.filter((k) => k in d && !seen.includes(k)).map((k) => [labelOf(k), shownValue(k, now?.[k]), shownValue(k, d[k])]))
    if (answer === 'now') { await load(); const latest = expenseOf(e.id); if (latest) { seat(latest); w.draw(); look() } else w.close(); return null }
    if (answer !== 'mine') return null
    if (gone === 'purged') { const was = e; e = null; try { return await send() } catch (x) { e = was; throw x } }
    if (gone === 'trash') { await call('expense.restore', { ids: [e.id] }) }
    return send({ force: true })
  }
  /** Gives the id when it is saved. */
  const save = async () => {
    if (busy) return null
    if (asks) await asks
    if (!e && d.amount == null) d.amount = readMoney(text.amount, d.currency)
    if (d.refund_manual != null && start.refund_manual === d.refund_manual && d.amount !== start.amount && !(await clearManualRefund())) return null
    const found = check()
    if (found) { stopAt(found); return null }
    busy = true
    paint()
    let out
    try {
      out = await send()
      while (out?.conflict) { const next = await settle(out.conflict); if (!next) return null; out = next }
    } catch (x) {
      const key = /error\.([a-z_]+)/.exec(String(x?.message ?? x))?.[1]
      if (WRONG_FIELD[key]) stopAt({ [WRONG_FIELD[key]]: errorText(x) })
      else sayError(x)
      return null
    } finally { busy = false; if (w.open()) paint() }
    if (isNew()) keep('way', { method: d.method, last4: d.last4 })
    start = structuredClone(d)
    more = { remember: false, existing: false }
    const saved = out.id ?? e?.id
    await load()
    const notes = (out.notes ?? []).map((k) => t(k)).filter(Boolean)
    const latest = expenseOf(saved)
    if (latest && !isListed(latest) && U.tab === 'expenses') say([t('expense.saved_hidden'), ...notes].join(' '), { act: [t('act.reset'), clearFilter] })
    else say([t('said.saved'), ...notes].join(' '))
    return saved ?? 0
  }
  const saveAndClose = async () => { if (!dirty() && !isNew() && !e.doubts.length) return w.close(); if ((await save()) != null) w.close() }
  const step = async (n) => {
    const at = ids.indexOf(e?.id), next = ids[at + n]
    if (next == null) return
    if (dirty() && (await save()) == null && !(await confirmAsk(t('expense.not_saved'), t('expense.not_saved_body'), t('expense.go_on')))) return
    const to = expenseOf(next)
    if (!to) { ids = ids.filter((x) => x !== next); return step(0) }
    seat(to)
    w.draw(); look()
  }

  // ---------- drawing ----------
  const line = (label, name, nodes, { need, apart, below } = {}) => {
    const box = field(label, h('div', { class: 'row' }, nodes), { need, apart, wrong: wrong[name] })
    box.firstChild.htmlFor = fieldId(name)
    if (below) box.lastChild.append(...[below].flat().filter(Boolean))
    return box
  }
  const invalid = (name) => ({ 'aria-invalid': wrong[name] ? 'true' : null })
  const doubt = (name) => (e?.doubts?.includes(name) && same(d[name], start[name]) ? ' doubt' : '')
  const doubtNote = (name) => doubt(name) && h('p', { class: 'hint warn' }, t('expense.look_again'))
  const enter = (ev) => { if (ev.key === 'Enter' && !ev.isComposing) { ev.preventDefault(); ev.target.blur(); saveAndClose() } }
  const input = (name, props = {}) => h('input', { type: 'text', id: fieldId(name), value: d[name], readOnly: readOnly(), class: doubt(name), oninput: (ev) => set(name, ev.target.value, false), onkeydown: enter, autocomplete: 'off', ...invalid(name), ...props })

  const alerts = () => {
    const [bad, odd] = isNew() && !(d.amount > 0) ? [[], []] : [preview?.violations ?? e?.violations ?? [], preview?.odd ?? e?.odd ?? []]
    return [
      e?.returned && h('div', { class: 'alert' }, svg('back', 15), h('span', {}, t('expense.returned', { date: day(e.returned.date), reason: e.returned.reason }))),
      e?.exported_on && h('div', { class: 'alert calm' }, svg('save', 15), h('span', {}, t('expense.exported', { date: day(e.exported_on) }))),
      bad.length > 0 && h('div', { class: 'alert' }, h('span', { class: 'mark', 'aria-hidden': 'true' }, '!'), h('ul', {}, bad.map((v) => h('li', {}, ['duplicate', 'each', 'day', 'month'].includes(v.kind) && (e || v.kind !== 'duplicate') ? h('button', { type: 'button', class: 'link', onclick: () => openRule({ ...(e ?? {}), ...d, id: e?.id }, v) }, ruleText(v)) : ruleText(v))))),
      odd.length > 0 && h('div', { class: 'alert odd' }, h('span', { class: 'mark odd', 'aria-hidden': 'true' }, '?'), h('ul', {}, odd.map((o) => h('li', {}, oddText(o))))),
    ].filter(Boolean)
  }
  const limitBox = () => {
    const u = preview?.limit
    if (!u || u.limit == null || !(d.amount > 0) || preview.base == null) return []
    const each = u.kind === 'each'
    const shares = preview.shares ?? []
    const used = each ? preview.base ?? d.amount : u.used, whole = each ? u.limit * Math.max(1, shares.length) : u.limit
    const parts = each ? { [partOf(e?.state)]: used } : u
    const over = each ? preview.violations.some((v) => v.kind === 'each') : used > whole
    return [h('div', { class: 'limit' }, barOf(parts, whole),
      h('div', { class: 'limit-line' }, h('span', { class: 'num' }, h('b', { class: over ? 'over' : '' }, money(used)), ` / ${money(whole)}`, each && shares.length > 1 && ` (${t('expense.per_person', { amount: money(u.limit) })})`), h('span', { class: 'gap' }), h('span', { class: 'num' }, t(over ? 'expense.over_by' : 'expense.left', { amount: money(each ? (over ? used - shares.reduce((a, s) => a + s.counted, 0) : Math.max(0, whole - used)) : over ? used - whole : u.left) })), link(t('expense.limit_detail'), () => openUsage(d.person, d.category, d.date), { id: 'limit-detail' })),
      !each && legend(u))]
  }
  const refundBits = () => {
    const can = preview?.refund_max ?? e?.refund_max ?? null
    const now = d.refund_manual ?? (d.refund ? (preview?.base === null || !(d.amount > 0) ? null : preview?.refund_amount) ?? (isNew() ? null : e.refund_amount) : 0)
    const off = readOnly()
    const act = (on) => { d.refund = on; if (!on) d.refund_manual = null; set('refund', on) }
    return [toggle(d.refund, t('col.refund'), act, { id: 'f-refund', disabled: off }),
      touched.has('hand') && d.refund ? [h('input', { type: 'text', inputmode: 'decimal', id: 'f-refund-amount', class: 'num right', style: 'width:130px', value: text.refund, 'aria-label': t('col.refund_amount'), oninput: (ev) => { text.refund = ev.target.value; d.refund_manual = readMoney(text.refund); fine('refund') }, onkeydown: enter }), can != null && h('span', { class: 'hint num' }, t('expense.refund_max', { amount: money(can) })), link(t('expense.refund_auto'), () => { touched.delete('hand'); set('refund_manual', null) })]
        : d.refund ? [h('span', { class: 'num strong' }, now == null ? '' : money(now)), d.refund_manual != null && tag(t('expense.by_hand')), !off && now != null && link(t(d.refund_manual != null ? 'act.edit' : 'expense.refund_hand'), () => { touched.add('hand'); text.refund = money(now); w.draw(); byId('f-refund-amount')?.select() }, { id: 'refund-hand' })] : h('span', { class: 'hint' }, t('expense.no_refund'))]
  }
  const rememberBits = () => (readOnly() || !d.shop.trim() || (d.category == null && !d.memo.trim()) ? [] : [
    h('label', { class: 'check' }, h('input', { type: 'checkbox', id: 'f-remember', checked: more.remember, onclick: (ev) => { more.remember = ev.target.checked; if (!more.remember) more.existing = false; paint() } }), h('span', {}, t('expense.remember'))),
    more.remember && preview?.existing > 0 && h('label', { class: 'check' }, h('input', { type: 'checkbox', id: 'f-remember-existing', checked: more.existing, onclick: (ev) => { more.existing = ev.target.checked } }), h('span', {}, t('expense.remember_existing', { n: preview.existing }))),
  ].filter(Boolean))
  const vatHint = () => [d.vat_manual && preview?.vat_auto != null && preview.vat_auto > 0 && preview.vat_auto !== d.vat && !locked() && link(t('expense.vat_again'), () => { d.vat_manual = false; d.vat = preview.vat_auto; text.vat = moneyText(d.vat); fine('vat'); paint(true) }, { id: 'vat-again' }), categoryOf(d.category)?.no_deduct && h('span', { class: 'tag bad' }, t('expense.no_deduct'))].filter(Boolean)
  const baseHint = () => { const n = preview?.base ?? (d.amount > 0 && d.rate ? Math.round((d.amount / 10 ** digitsOf(d.currency)) * Number(d.rate) * 10 ** digitsOf(baseCurrency())) : null); return [n != null && h('b', { class: 'num' }, `= ${moneyFull(n)}`)].filter(Boolean) }
  /** What changes while a person types is put in its place; the field that is typed in is left alone. */
  const paint = (vatToo) => {
    if (!w.open() || !byId('expense-alerts')) return
    swap('expense-alerts', alerts()); swap('expense-limit', limitBox()); swap('expense-remember', rememberBits())
    if (document.activeElement?.id !== 'f-refund-amount') { const had = document.activeElement?.id; swap('expense-refund', refundBits()); if (had && document.activeElement?.id !== had && byId('expense-refund').querySelector(`#${had}`)) byId(had).focus() }
    if (byId('vat-hint')) swap('vat-hint', vatHint())
    if (byId('base-hint')) swap('base-hint', baseHint())
    const vat = byId('f-vat'), memo = byId('f-memo'), category = byId('f-category')
    if (vat && (vatToo || document.activeElement !== vat)) vat.value = text.vat
    if (memo && document.activeElement !== memo) memo.value = d.memo
    if (category) { category.firstChild.textContent = categoryOf(d.category)?.full ?? t('expense.pick_category'); category.classList.toggle('empty', d.category == null) }
    const button = byId('save')
    if (button) { button.disabled = busy; if (busy !== !!button.querySelector('.spin')) button.replaceChildren(...[busy && spin(), t('act.save')].filter(Boolean)) }
  }

  const methodSelect = () => {
    const now = d.last4 ? `${d.method}|${d.last4}` : d.method
    const cards = S.cards.map((c) => [`${c.kind}|${c.last4}`, `${c.name || t(`method.${c.kind}`)} ${c.last4}`])
    if (d.last4 && !cards.some(([v]) => v === now)) cards.push([now, `${e?.card_name || t(`method.${d.method}`)} ${d.last4}`])
    return h('div', { class: 'way' }, h('div', { class: 'row' }, d.method ? methodArt(d.method) : null, select(now, [...(d.method ? [] : [['', t('expense.pick_method')]]), ...cards, ...METHODS.map((m) => [m, t(`method.${m}`)])], (v) => {
      const [method, last4 = ''] = v.split('|')
      if (!touched.has('refund')) d.refund = refundsByDefault(method)
      if (!d.refund) d.refund_manual = null
      d.last4 = last4
      set('method', method)
    }, { id: 'f-method', 'aria-label': t('col.method'), disabled: readOnly(), class: doubt('method').trim(), ...invalid('method') })), wrong.method && h('p', { class: 'wrong', role: 'alert' }, wrong.method), doubtNote('method'))
  }
  const receiptSide = () => {
    const files = d.receipts, at = Math.min(shownPhoto, files.length - 1), off = readOnly()
    const slip = !files.length && e && (e.card_line != null || e.source === 'card')
    const chooser = (label, cls, id) => fileButton(label, RECEIPT_TYPES, attach, { many: true, cls, id })
    return h('div', { class: 'left' }, methodSelect(),
      files.length ? h('div', { class: 'photo-box' }, bigPicture(files[at], () => openViewer(files, at)), !off && icoBtn('x', t('expense.detach'), () => { d.receipts = files.filter((_, n) => n !== at); shownPhoto = Math.max(0, at - 1); w.draw(); lookSoon() }, { class: 'icon detach' }))
        : slip || off ? h('div', { class: 'photo-box slip' }, expensePicture({ ...e, ...d, amount: d.amount ?? 0 }))
          : h('div', { class: 'drop' }, svg('scan', 30), h('span', {}, t('expense.drop')), chooser(t('act.pick_file'), 'line small', 'pick-receipt'), h('span', { class: 'hint' }, t('expense.drop_kinds'))),
      h('div', { class: 'strip' }, files.map((f, n) => h('button', { type: 'button', class: 'thumb-button', 'data-id': f, 'aria-pressed': String(n === at), 'aria-label': t('expense.receipt_n', { n: n + 1 }), onclick: () => { shownPhoto = n; w.draw() } }, receiptThumb(f))),
        (files.length > 0 || slip) && files.length < 5 && !off && chooser(slip ? t('expense.attach') : t('act.add'), 'small'), h('span', { class: 'gap' }), e?.notes.map((n) => tag(t(`note.${n}`), n === 'ai_read' ? 'ai' : n === 'card_canceled' ? 'odd' : ''))))
  }
  const drafts = () => S.reports.filter((r) => r.state === 'draft' || r.id === d.report)
  const fields = () => {
    const c = categoryOf(d.category), off = readOnly(), fixed = locked(), stuck = e?.state === 'review' || off
    const amount = h('input', { type: 'text', inputmode: 'decimal', id: 'f-amount', class: 'amount' + doubt('amount'), value: text.amount, readOnly: fixed, autocomplete: 'off', 'data-first': isNew() ? '' : null, ...invalid('amount'), onfocus: (ev) => { if (!fixed) ev.target.select() }, oninput: (ev) => { text.amount = ev.target.value; d.amount = readMoney(text.amount, d.currency); fine('amount'); lookSoon() }, onblur: () => { if (!drawing) amountDone() }, onkeydown: enter })
    const memoCount = h('span', { class: 'hint num', id: 'memo-count' }, d.memo.length > 160 ? `${d.memo.length} / 200` : '')
    return h('div', { class: 'fields' },
      line(t('col.amount'), 'amount', [amount, select(d.currency, S.settings.currencies.map((x) => [x.code, x.code]), setCurrency, { id: 'f-currency', style: 'width:84px;flex:none', 'aria-label': t('col.currency'), disabled: fixed })], { need: true, below: [doubtNote('amount'), e?.locked && !off && h('p', { class: 'hint' }, t('expense.locked'))] }),
      foreign() && line(t('expense.rate'), 'rate', [h('input', { type: 'text', inputmode: 'decimal', id: 'f-rate', class: 'num right', style: 'width:110px', value: text.rate, readOnly: fixed, ...invalid('rate'), onkeydown: enter, oninput: (ev) => { text.rate = ev.target.value; d.rate = readRate(text.rate); touched.add('rate'); fine('rate'); lookSoon(); swap('base-hint', baseHint()) } }), h('span', { id: 'base-hint', class: 'cut' }, baseHint())], { need: true, below: rateNote && h('p', { class: 'hint' }, rateNote) }),
      !foreign() && line(t('col.vat'), 'vat', [h('input', { type: 'text', inputmode: 'decimal', id: 'f-vat', class: 'num right' + doubt('vat'), value: text.vat, readOnly: fixed, ...invalid('vat'), onkeydown: enter, onfocus: (ev) => { if (!fixed) ev.target.select() }, oninput: (ev) => { text.vat = ev.target.value; d.vat = text.vat.trim() ? readMoney(text.vat) : 0; d.vat_manual = true; fine('vat'); swap('vat-hint', vatHint()); lookSoon() }, onchange: () => { if (d.vat != null) { text.vat = moneyText(d.vat); byId('f-vat').value = text.vat } } }), h('span', { id: 'vat-hint', class: 'side-hint' }, vatHint())], { below: doubtNote('vat') }),
      line(t('col.shop'), 'shop', input('shop', { readOnly: fixed }), { need: true, below: doubtNote('shop') }),
      line(t('expense.biz_no'), 'biz_no', input('biz_no', { inputmode: 'numeric', maxlength: 30 })),
      line(t('col.date'), 'date', [whenInput('date', d.date, (v) => { set('date', v); fetchRate() }, { id: 'f-date', class: doubt('date'), disabled: fixed, ...invalid('date') }), whenInput('time', d.time, (v) => set('time', v.slice(0, 5)), { id: 'f-time', style: 'width:104px;flex:none', 'aria-label': t('col.time'), disabled: off, ...invalid('time') })], { need: true, below: [wrong.time && h('p', { class: 'wrong', role: 'alert' }, wrong.time), d.date > S.today && h('p', { class: 'hint warn' }, t('expense.future')), doubtNote('date')] }),
      line(t('col.person'), 'person', select(String(d.person), S.people.filter((p) => (p.inside && !p.hidden) || p.id === d.person).map((p) => [String(p.id), p.name]), (v) => setPerson(Number(v)), { id: 'f-person', disabled: off }), { apart: true }),
      line(t('col.category'), 'category', categoryButton('f-category', d.category, pickCategory, { extra: { disabled: off, ...invalid('category') }, about: () => ({ shop: d.shop.trim(), kind: e?.kind ?? '', amount: d.amount, time: d.time, memo: d.memo }) }), { below: auto('category') && h('p', { class: 'hint' }, t('expense.by_rule')) }),
      h('div', { id: 'expense-limit' }, limitBox()),
      line(t('col.attendees'), 'attendees', [h('span', { class: 'people' }, d.attendees.map((x) => { const p = personOf(x), own = x === d.person; return h('span', { 'data-id': `person-${x}`, class: 'pill person' + (p?.inside ? '' : ' outside'), title: p?.inside ? null : t('share.outside') }, h('span', { class: 'cut' }, p?.name ?? ''), !own && !off && h('button', { type: 'button', 'aria-label': t('expense.remove_person', { name: p?.name ?? '' }), onclick: () => setPeople(d.attendees.filter((y) => y !== x)) }, svg('x', 11))) }), !off && peopleButton('f-attendees', () => d.person, () => d.attendees, setPeople)), d.attendees.length > 1 && link(t(d.share_mode === 'manual' ? 'share.by_hand' : 'share.title'), openShares, { id: 'shares' })], { apart: true }),
      line(t('col.memo'), 'memo', [input('memo', { placeholder: c?.memo_hint || null, oninput: (ev) => { set('memo', ev.target.value, false); memoCount.textContent = d.memo.length > 160 ? `${d.memo.length} / 200` : '' } }), memoCount, !off && S.recent.memos.length > 0 && icoBtn('down', t('expense.recent_memos'), (ev) => menu(ev.currentTarget, S.recent.memos.slice(0, 5).map((m) => ({ node: h('span', { class: 'cut' }, m), act: () => set('memo', m) }))), { id: 'memo-recent' })], { need: c?.need_memo }),
      line(t('col.report'), 'report', [select(d.report == null ? '' : String(d.report), [['', t('state.loose')], ...drafts().map((r) => [String(r.id), r.title])], (v) => set('report', v ? Number(v) : null), { id: 'f-report', disabled: stuck }), d.report != null && link(t('act.open'), async () => { const to = d.report; if (dirty() && !(await leave())) return; w.close(); while (windows.length) windows.at(-1).close(); openReport(to) }, { id: 'open-report' })]),
      line(t('col.refund'), 'refund', h('div', { class: 'row', id: 'expense-refund' }, refundBits())))
  }
  const removeIt = async () => { if (await askTrash([e.id])) { start = d; w.close() } }
  const foot = () => {
    if (e?.state === 'trash') return [btn(t('list.purge'), async () => { if (await purgeExpenses([e.id])) w.close() }, 'red'), h('span', { class: 'gap' }), btn(t('act.close'), () => w.close(), 'bare'), btn([svg('back', 15), t('act.undo')], async () => { if (await restoreExpenses([e.id])) w.close() }, 'fill', { id: 'restore-one' })]
    if (readOnly()) return [h('span', { class: 'hint' }, t('expense.read_only')), h('span', { class: 'gap' }), btn(t('act.close'), () => w.close(), '', { id: 'close-expense' })]
    return [!isNew() && btn([svg('split', 14), t('split.open')], async () => { if (dirty() && (await save()) == null) return; openSplit(e.id, w) }, '', { id: 'split' }), !isNew() && icoBtn('trash', t('act.delete'), removeIt, { id: 'trash-one' }), h('span', { class: 'gap' }), h('div', { id: 'expense-remember' }, rememberBits()), btn(t('act.cancel'), () => w.ask(), 'bare', { id: 'cancel' }), btn([busy && spin(), t('act.save')], saveAndClose, 'fill', { id: 'save', disabled: busy })]
  }
  const leave = async () => !dirty() || (await confirmAsk(t('expense.leave'), t('expense.leave_body'), t('expense.leave_do'), true))
  const openShares = () => shareWindow({ people: d.attendees, amount: d.amount, currency: d.currency, mode: d.share_mode, shares: d.shares ?? preview?.shares?.map((s) => s.share), readOnly: readOnly(), ask: (mode, shares) => call('expense.preview', { ...args(true), share_mode: mode, ...(mode === 'manual' ? { shares } : {}) }), apply: async (mode, shares) => { if (!(await clearManualRefund())) return; d.share_mode = mode; d.shares = mode === 'manual' ? shares : null; set('attendees', d.attendees) } })

  seat(id == null ? null : expenseOf(id))
  if (id != null && !e) return say(t('error.gone'), { error: true })
  let live = true
  w.open = () => live
  const real = openWindow({ id: 'window-expense', leave, closed: () => { live = false }, draw: () => {
    const at = ids.indexOf(e?.id)
    return {
      title: t(isNew() ? 'expense.new' : readOnly() ? 'expense.view' : 'expense.edit'),
      side: [e && statePill(e.state), h('span', { class: 'gap' }), e && ids.length > 1 && at >= 0 && [h('span', { class: 'num hint' }, `${comma(at + 1)} / ${comma(ids.length)}`), icoBtn('left', t('act.previous'), () => step(-1), { id: 'prev', disabled: at === 0 }), icoBtn('right', t('act.next'), () => step(1), { id: 'next', disabled: at === ids.length - 1 })]].flat(),
      alerts: h('div', { id: 'expense-alerts', class: 'alerts' }, alerts()),
      body: h('div', { class: 'expense' }, receiptSide(), fields()),
      foot: foot(),
    }
  } })
  w.draw = () => live && real.draw()
  w.close = real.close
  w.ask = real.ask
  real.files = attach
  real.saved = () => {
    if (!e || busy) return
    const latest = expenseOf(e.id)
    if (!latest) return
    if (latest.rev === e.rev) {
      // A receipt that was read in the back can be attached without the expense itself changing.
      const come = latest.receipts.filter((x) => !start.receipts.includes(x))
      if (!come.length) return
      start.receipts = [...latest.receipts]
      d.receipts = [...d.receipts, ...come.filter((x) => !d.receipts.includes(x))].slice(0, 5)
      return w.draw()
    }
    // After the shared code has put back what was typed in the field: it would write the old text over the new value.
    queueMicrotask(() => { if (live && !dirty()) { seat(latest); w.draw(); look() } })
  }
  look()
  return real
}

/** Where the reason of a mark leads. */
function openRule(e, v) {
  if (v.kind === 'duplicate' && e.id != null && v.others?.length) return openPair(e.id, v.others[0])
  if (['each', 'day', 'month'].includes(v.kind)) return openUsage(v.person ?? e.person, v.category ?? e.category, e.date)
  if (e.id != null) openExpense(e.id)
}

// ---------- shares ----------
function shareWindow({ people, amount, currency, mode, shares, readOnly, ask, apply }) {
  let got = null, turnNo = 0
  let texts = people.map((_, n) => moneyText(shares?.[n] ?? 0, currency))
  const values = () => texts.map((x) => (x.trim() ? readMoney(x, currency) : 0))
  const left = () => (amount == null || values().includes(null) ? null : amount - values().reduce((a, n) => a + n, 0))
  const look = async () => {
    const mine = ++turnNo
    if (mode === 'manual' && left() !== 0) { got = null; return paint() }
    const p = await ask(mode, values()).catch(() => null)
    if (mine !== turnNo || !p?.shares) return
    got = p.shares
    if (mode === 'equal') texts = got.map((s) => moneyText(s.share, currency))
    paint()
  }
  const soon = later(look, 260)
  const paint = () => {
    if (!byId('share-left')) return
    people.forEach((_, n) => { byId(`share-counted-${n}`).textContent = got?.[n]?.counted == null ? '' : money(got[n].counted); if (mode === 'equal') byId(`share-${n}`).value = texts[n] })
    const n = left()
    put('share-left', mode === 'equal' ? '' : n == null ? t('share.unread') : n === 0 ? t('share.fits') : t(n > 0 ? 'share.left' : 'share.too_much', { amount: money(Math.abs(n), currency) }))
    byId('share-left').className = n === 0 || mode === 'equal' ? 'hint' : 'wrong'
    if (byId('share-save')) byId('share-save').disabled = mode === 'manual' && n !== 0
  }
  const w = openWindow({ id: 'window-share', width: 560, draw: () => ({
    title: t('share.title'),
    body: [h('div', { class: 'share-top' }, !readOnly && segment(mode, [['equal', t('share.equal')], ['manual', t('share.manual')]], (v) => { mode = v; w.draw(); look() }, t('share.title')), h('span', { class: 'gap' }), h('span', {}, t('col.amount'), ' ', h('b', { class: 'num' }, amount == null ? '' : money(amount, currency)))),
      h('table', { class: 'plain' }, h('thead', {}, h('tr', {}, h('th', {}, t('share.who')), h('th', { style: 'width:80px' }, t('share.where')), h('th', { class: 'r', style: 'width:140px' }, t('share.share')), h('th', { class: 'r', style: 'width:110px' }, t('share.counted')))),
        h('tbody', {}, people.map((id, n) => h('tr', {}, h('td', {}, personOf(id)?.name), h('td', { class: 'hint' }, t(personOf(id)?.inside ? 'share.inside' : 'share.outside')), h('td', { class: 'r' }, h('input', { type: 'text', inputmode: 'decimal', class: 'num right', id: `share-${n}`, 'aria-label': `${personOf(id)?.name} ${t('share.share')}`, value: texts[n], readOnly: readOnly || mode === 'equal', oninput: (e) => { texts[n] = e.target.value; paint(); soon() }, onfocus: (e) => e.target.select() })), h('td', { class: 'r num', id: `share-counted-${n}` }, got?.[n]?.counted == null ? '' : money(got[n].counted)))))),
      h('p', { id: 'share-left', role: 'status', class: 'hint' })],
    foot: readOnly ? [h('span', { class: 'gap' }), btn(t('act.close'), () => w.close())] : [h('span', { class: 'gap' }), btn(t('act.cancel'), () => w.close(), 'bare'), btn(t('act.apply'), () => { w.close(); apply(mode, values()) }, 'fill', { id: 'share-save' })],
  }) })
  paint()
  look()
}

// ---------- splitting ----------
function openSplit(id, parent) {
  const e = expenseOf(id)
  let rows = [{ category: null, text: '' }], first = e.category, wrong = '', busy = false
  const value = (r) => (r.text.trim() ? readMoney(r.text, e.currency) : null)
  const rest = () => e.amount - rows.reduce((a, r) => a + (value(r) ?? 0), 0)
  const paint = () => { const f = byId('split-first'); if (f) { f.value = money(rest(), e.currency); f.setAttribute('aria-invalid', String(rest() < 1)) } }
  const save = async () => {
    const at = rows.findIndex((r) => !(value(r) > 0))
    if (at >= 0 || rest() < 1) { wrong = t('error.split_rows'); w.draw(); return byId(`split-amount-${Math.max(at, 0)}`)?.focus() }
    if (busy) return
    busy = true
    const out = await run(() => call('expense.split', { id, rev: e.rev, first: { category: first }, rows: rows.map((r) => ({ category: r.category, amount: value(r) })) }))
    busy = false
    if (!out) return
    if (out.conflict) return say(t('conflict.title'), { error: true })
    w.close()
    parent?.close()
    say(t('split.done', { n: out.ids?.length ?? rows.length + 1 }))
  }
  const w = openWindow({ id: 'window-split', width: 560, leave: () => (first === e.category && rows.every((r) => !r.text.trim() && r.category == null)) || confirmAsk(t('expense.leave'), t('expense.leave_body'), t('expense.leave_do'), true), draw: () => ({
    title: t('split.title'),
    body: [h('div', { class: 'split-row head' }, h('span', {}, `${t('split.before')}: ${t('col.category')}`), h('span', { class: 'r' }, `${t('col.amount')} (${e.currency})`), h('span')),
      h('div', { class: 'split-row was' }, h('input', { type: 'text', value: e.category_name || t('list.no_category'), readOnly: true, tabindex: -1, 'aria-label': t('split.first') }), h('input', { type: 'text', class: 'num right', readOnly: true, tabindex: -1, value: money(e.amount, e.currency), 'aria-label': t('col.amount') }), h('span')),
      h('div', { class: 'split-row head' }, h('span', {}, t('split.after'))),
      h('div', { class: 'split-row' }, categoryButton('split-category-first', first, (v) => { first = v; w.draw() }), h('input', { type: 'text', id: 'split-first', class: 'num right', readOnly: true, value: money(rest(), e.currency), 'aria-label': t('split.first_amount'), 'aria-invalid': String(rest() < 1) }), h('span')),
      rows.map((r, n) => h('div', { class: 'split-row' }, categoryButton(`split-category-${n}`, r.category, (v) => { r.category = v; w.draw() }), h('input', { type: 'text', inputmode: 'decimal', id: `split-amount-${n}`, class: 'num right', value: r.text, 'data-first': n === 0 ? '' : null, 'aria-label': t('split.amount_n', { n: n + 2 }), 'aria-invalid': wrong && !(value(r) > 0) ? 'true' : null, oninput: (ev) => { r.text = ev.target.value; paint() }, onchange: () => { const v = value(r); if (v != null) { r.text = money(v, e.currency); byId(`split-amount-${n}`).value = r.text } }, onkeydown: (ev) => { if (ev.key === 'Enter' && !ev.isComposing) save() } }), rows.length > 1 ? icoBtn('x', t('split.remove', { n: n + 2 }), () => { rows.splice(n, 1); w.draw() }) : h('span'))),
      wrong && h('p', { class: 'wrong', role: 'alert' }, wrong),
      rows.length < 19 && btn([svg('plus', 14), t('split.add')], () => { rows.push({ category: null, text: '' }); w.draw(); byId(`split-amount-${rows.length - 1}`).focus() }, 'small', { id: 'split-add' }),
      h('p', { class: 'hint', style: 'margin-top:12px' }, t(e.card_line != null ? 'split.card_hint' : 'split.hint'))],
    foot: [h('span', { class: 'gap' }), btn(t('act.cancel'), () => w.ask(), 'bare'), btn(t('act.save'), save, 'fill', { id: 'split-save' })],
  }) })
}

// ---------- two that look the same ----------
const PAIR_FIELDS = ['amount', 'shop', 'date', 'time', 'method', 'category', 'person', 'memo', 'report']
function openPair(a, b) {
  let merging = false
  const take = {}
  const both = () => [expenseOf(a), expenseOf(b)]
  if (both().some((e) => !e || e.state === 'trash')) return say(t('error.gone'), { error: true })
  const shown = (e, k) => ({ amount: `${money(e.amount, e.currency)} ${e.currency}`, date: day(e.date), method: `${t(`method.${e.method}`)} ${e.last4}`.trim(), category: e.category_name, person: personOf(e.person)?.name, report: reportOf(e.report)?.title ?? t('state.loose') })[k] ?? e[k]
  const act = async (args, done) => { const out = await run(() => call('expense.pair', { a, b, ...args })); if (out) { w.close(); say(t(done)) } }
  const w = openWindow({ id: 'window-pair', draw: () => {
    const two = both()
    if (two.some((e) => !e)) return { title: t('pair.title'), body: h('p', {}, t('error.gone')) }
    const stuck = two.some((e) => e.state === 'review' || e.state === 'approved')
    const card = two.findIndex((e) => e.locked)
    const forced = (k) => card >= 0 && ['amount', 'shop', 'date'].includes(k)
    const differs = (k) => shown(two[0], k) !== shown(two[1], k)
    for (const k of PAIR_FIELDS) take[k] = forced(k) ? 'ab'[card] : take[k] ?? (two[0][k] == null || two[0][k] === '' ? 'b' : 'a')
    const side = (e, n) => h('section', { class: 'pair-side', 'aria-label': e.shop },
      h('div', { class: 'pair-photo' }, e.receipts.length ? bigPicture(e.receipts[0], () => openViewer(e.receipts, 0)) : expensePicture(e)),
      h('div', { class: 'pair-head' }, statePill(e.state), h('span', { class: 'gap' }), e.notes.slice(0, 2).map((x) => tag(t(`note.${x}`)))),
      h('dl', {}, PAIR_FIELDS.map((k) => {
        const v = shown(e, k) || t('act.none'), pick = merging && differs(k)
        return [h('dt', {}, t(`col.${k}`)), h('dd', { class: differs(k) ? 'differs' : '' }, pick ? h('label', { class: 'check' }, h('input', { type: 'radio', name: `take-${k}`, id: `take-${k}-${n}`, checked: take[k] === 'ab'[n], disabled: forced(k), onclick: () => { take[k] = 'ab'[n]; w.draw() } }), h('span', {}, v)) : v)]
      })),
      !merging && btn([svg('trash', 14), t('act.delete')], async () => { if (await askTrash([e.id])) w.close() }, 'red small', { id: `pair-delete-${n}`, disabled: e.state === 'approved', 'aria-label': t('pair.delete_n', { n: n + 1 }) }))
    return {
      title: t('pair.title'),
      body: [h('p', { class: 'hint pair-say' }, merging ? t(card >= 0 ? 'pair.merge_card' : 'pair.merge_hint') : t('pair.hint')), h('div', { class: 'pair' }, two.map(side))],
      foot: merging ? [h('span', { class: 'gap' }), btn(t('act.cancel'), () => { merging = false; w.draw() }, 'bare'), btn(t('pair.merge'), () => act({ act: 'merge', take: Object.fromEntries(PAIR_FIELDS.filter(differs).map((k) => [k, take[k]])) }, 'pair.merged'), 'fill', { id: 'pair-merge-do' })]
        : [stuck && h('span', { class: 'hint' }, t('error.pair_state')), h('span', { class: 'gap' }), btn(t('pair.keep'), () => act({ act: 'keep' }, 'pair.kept'), 'line', { id: 'pair-keep' }), btn(t('pair.merge'), () => { merging = true; w.draw() }, 'fill', { id: 'pair-merge', disabled: stuck })],
    }
  } })
  w.saved = w.draw
}

// ---------- several at once ----------
function openBulk(ids) {
  const on = new Set(), v = { category: null, memo: '', method: 'personal_card', attendees: [], refund: true }
  let wrong = ''
  const save = async () => {
    if (!on.size) { wrong = t('bulk.none'); return w.draw() }
    if (on.has('memo') && v.memo.length > 200) { wrong = t('error.long_memo'); return w.draw() }
    const out = await run(() => call('expense.bulk', { ids, set: Object.fromEntries([...on].map((k) => [k, v[k]])) }))
    if (!out) return
    w.close()
    say(t('bulk.done', { n: out.changed ?? 0 }) + skippedText(out.skipped))
  }
  const use = (k) => { on.add(k); wrong = '' }
  const w = openWindow({ id: 'window-bulk', width: 500, draw: () => {
    const nodes = {
      category: categoryButton('bulk-category', v.category, (x) => { v.category = x; use('category'); w.draw() }),
      memo: h('input', { type: 'text', id: 'bulk-memo', value: v.memo, 'aria-label': t('col.memo'), oninput: (e) => { v.memo = e.target.value; if (!on.has('memo')) { use('memo'); w.draw() } } }),
      method: select(v.method, METHODS.map((m) => [m, t(`method.${m}`)]), (x) => { v.method = x; use('method'); w.draw() }, { id: 'bulk-method', 'aria-label': t('col.method') }),
      attendees: h('div', { class: 'people' }, v.attendees.map((x) => h('span', { 'data-id': `person-${x}`, class: 'pill person' }, h('span', { class: 'cut' }, personOf(x)?.name), h('button', { type: 'button', 'aria-label': t('expense.remove_person', { name: personOf(x)?.name }), onclick: () => { v.attendees = v.attendees.filter((y) => y !== x); w.draw() } }, svg('x', 11)))), peopleButton('bulk-attendees', () => null, () => v.attendees, (list) => { v.attendees = list; use('attendees'); w.draw() })),
      refund: segment(v.refund, [[true, t('bulk.refund_on')], [false, t('bulk.refund_off')]], (x) => { v.refund = x; use('refund'); w.draw() }, t('col.refund')),
    }
    return {
      title: t('bulk.title', { n: ids.length }),
      body: [h('p', { class: 'hint', style: 'margin-bottom:10px' }, t('bulk.hint')), h('div', { class: 'bulk' }, Object.entries(nodes).map(([k, node]) => h('div', { class: 'bulk-row' + (on.has(k) ? ' on' : '') }, toggle(on.has(k), t(`col.${k}`), (x) => { x ? use(k) : on.delete(k); w.draw() }, { id: `bulk-on-${k}` }), h('span', {}, t(`col.${k}`)), node))), on.has('attendees') && h('p', { class: 'hint' }, t('bulk.people_hint')), wrong && h('p', { class: 'wrong', role: 'alert' }, wrong)],
      foot: [h('span', { class: 'gap' }), btn(t('act.cancel'), () => w.close(), 'bare'), btn(t('act.apply'), save, 'fill', { id: 'bulk-save', disabled: !on.size })],
    }
  } })
}

// ---------- how much of a limit is used ----------
const monthName = dayFormat({ year: 'numeric', month: 'long' })
function movedDay(date, days, months) {
  const at = asDate(date)
  if (days) at.setUTCDate(at.getUTCDate() + days)
  if (months) { const d = at.getUTCDate(); at.setUTCDate(1); at.setUTCMonth(at.getUTCMonth() + months); at.setUTCDate(Math.min(d, new Date(Date.UTC(at.getUTCFullYear(), at.getUTCMonth() + 1, 0)).getUTCDate())) }
  return at.toISOString().slice(0, 10)
}
function openUsage(person = me().id, category = null, date = S.today) {
  const limited = () => S.categories.filter((c) => c.limit_kind !== 'none')
  if (category == null || !limited().some((c) => c.id === category)) category = limited()[0]?.id ?? null
  let u = null, only = 'all', overOnly = false, failed = false, turnNo = 0
  const look = async () => {
    if (category == null) return
    const mine = ++turnNo
    let out = null
    try { out = await call('usage', { person, category, on: date }) } catch (e) { sayError(e) }
    if (mine !== turnNo || !windows.includes(w)) return
    u = out?.rows ? out : null
    failed = !u
    w.draw()
  }
  const kindOf = () => categoryOf(category)?.limit_kind
  const move = (n) => { date = kindOf() === 'day' ? movedDay(date, n, 0) : movedDay(date, 0, n); look() }
  const w = openWindow({ id: 'window-usage', draw: () => {
    if (category == null) return { title: t('usage.title'), body: h('div', { class: 'blank' }, h('h2', {}, t('usage.empty')), h('p', { class: 'hint' }, t('usage.empty_hint')), h('div', { class: 'row' }, btn(t('usage.to_policy'), () => { while (windows.length) windows.at(-1).close(); open('policy') }, 'fill'))) }
    const daily = kindOf() === 'day'
    const group = (r) => partOf(r.state)
    const rows = (u?.rows ?? []).filter((r) => (only === 'all' || group(r) === only) && (!overOnly || r.over))
    const count = (k) => u?.rows.filter((r) => k === 'all' || group(r) === k).length ?? 0
    return {
      title: t('usage.title'),
      body: [
        h('div', { class: 'usage-top' }, select(String(person), S.people.filter((p) => !p.hidden || p.id === person).map((p) => [String(p.id), p.name]), (v) => { person = Number(v); look() }, { id: 'usage-person', 'aria-label': t('col.person') }), select(String(category), limited().map((c) => [String(c.id), c.full]), (v) => { category = Number(v); look() }, { id: 'usage-category', 'aria-label': t('col.category') }),
          h('div', { class: 'stepper' }, icoBtn('left', t(daily ? 'usage.day_before' : 'usage.month_before'), () => move(-1), { id: 'usage-prev' }), h('b', { class: 'num' }, daily ? day(date) : monthName(date)), icoBtn('right', t(daily ? 'usage.day_after' : 'usage.month_after'), () => move(1), { id: 'usage-next' }))),
        !u ? h('div', { class: 'blank' }, failed ? btn(t('error.retry'), look) : spin()) : [
          h('div', { class: 'usage-card' + (u.over ? ' bad' : '') }, h('div', { class: 'limit-line' }, h('b', {}, t(`limit.${u.kind}`)), u.over > 0 && h('span', { class: 'tag bad' }, t('usage.is_over')), h('span', { class: 'gap' }), legend(u)), u.kind !== 'each' && barOf(u, u.limit),
            h('div', { class: 'limit-line' }, h('span', { class: 'num' }, h('b', { class: 'usage-sum' + (u.over ? ' over' : '') }, money(u.used)), u.kind === 'each' ? ` (${t('usage.each', { limit: money(u.limit) })})` : ` / ${money(u.limit)}`), u.kind !== 'each' && h('span', { class: 'num' }, t('usage.left', { amount: money(u.left) })))),
          h('div', { class: 'usage-pills' }, ['all', 'open', 'review', 'approved'].map((k) => h('button', { type: 'button', class: 'pill', id: `usage-${k}`, 'aria-pressed': String(only === k), onclick: () => { only = k; w.draw() } }, k === 'all' ? t('act.all') : t(`usage.${k}`), h('span', { class: 'num' }, comma(count(k))))), h('span', { class: 'gap' }), h('label', { class: 'check', for: 'usage-over' }, t('usage.only_over')), toggle(overOnly, t('usage.only_over'), (v) => { overOnly = v; w.draw() }, { id: 'usage-over' })),
          rows.length ? h('div', { class: 'usage-table' }, h('table', {}, h('colgroup', {}, h('col', { style: 'width:84px' }), h('col'), h('col', { style: 'width:104px' }), h('col', { style: 'width:104px' }), h('col', { class: 'less', style: 'width:90px' }), h('col', { style: 'width:150px' }), h('col', { class: 'less', style: 'width:86px' })),
            h('thead', {}, h('tr', {}, h('th', {}, t('col.date')), h('th', {}, t('col.shop')), h('th', { class: 'r' }, t('usage.amount_share')), h('th', { class: 'r' }, t('share.counted')), h('th', { class: 'less' }, t('col.person')), h('th', {}, t('col.report')), h('th', { class: 'less' }, t('col.submitted_on')))),
            h('tbody', {}, rows.map((r) => h('tr', { tabindex: 0, class: r.over ? 'over-row' : '', onclick: onRow(() => openExpense(r.expense, rows.map((x) => x.expense))), onkeydown: (e) => { if (e.key === 'Enter' && e.target === e.currentTarget) openExpense(r.expense, rows.map((x) => x.expense)) } }, h('td', { class: 'num' }, shortDay(r.date)), h('td', { title: r.shop }, r.over > 0 && [h('span', { class: 'mark tiny', role: 'img', 'aria-label': t('usage.is_over') }, '!'), ' '], goBtn(`usage-go-${r.expense}`, two(r.shop), () => openExpense(r.expense, rows.map((x) => x.expense)))), h('td', { class: 'r' }, h('span', { class: 'money' + (r.over ? ' over' : '') }, money(r.base)), h('small', { class: 'foreign' }, money(r.share))), h('td', { class: 'r num' }, money(r.counted)), h('td', { class: 'less' }, two(personOf(r.person)?.name)), h('td', { title: reportOf(r.report)?.title }, h('span', { class: 'shop' }, h('small', {}, statePill(r.state)), reportOf(r.report) && h('span', { class: 'cut' }, reportOf(r.report).title))), h('td', { class: 'num less' }, r.submitted_on ? shortDay(r.submitted_on) : '')))))) : h('p', { class: 'usage-none hint' }, t(overOnly ? 'usage.none_over' : 'usage.none'))],
      ],
    }
  } })
  w.saved = look
  look()
}
