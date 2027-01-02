// Customers and saved items: their lists, a customer's own screen, and the windows that the form opens too.
const CURRENCIES = ['KRW', 'USD', 'EUR', 'JPY', 'CNY', 'GBP', 'AUD', 'BRL', 'CAD', 'CHF', 'CLP', 'CZK', 'DKK', 'HKD', 'IDR', 'ILS', 'INR', 'MXN', 'MYR', 'NOK', 'NZD', 'PHP', 'PLN', 'SEK', 'SGD', 'THB', 'TRY', 'TWD', 'VND', 'ZAR']
/** The person's own currency first, then the usual ones, and the one in use even when it is rare. */
const currencies = (...used) => [...new Set([S.settings.currency, ...used.filter(Boolean), ...CURRENCIES])]
const currencyName = (c) => { const name = new Intl.DisplayNames([lang], { type: 'currency' }).of(c); return name && name !== c ? `${c}, ${name}` : c }
const has = (q, ...texts) => texts.some((x) => String(x ?? '').toLowerCase().includes(q))

// ---------- windows with fields ----------
/** Fields of a window or a page, each with room under it for what is wrong. */
function fieldSet(prefix) {
  const el = {}, msg = {}
  const clear = (k) => { el[k]?.classList.remove('bad-in'); el[k]?.removeAttribute('aria-invalid'); msg[k]?.replaceChildren() }
  const mark = (k, text) => { el[k]?.classList.add('bad-in'); el[k]?.setAttribute('aria-invalid', 'true'); msg[k]?.replaceChildren(h('span', { class: 'bad-text' }, text)) }
  return {
    el, clear, mark,
    field(k, name, control, { req = false, wide = false, help = '' } = {}) {
      el[k] = control
      control.id ||= `${prefix}-${k}`
      // A number field says itself when it is right again.
      if (!control.matches('.num')) control.addEventListener('input', () => clear(k))
      msg[k] = h('div', { class: 'f-msg' })
      return h('div', { class: 'field' + (wide ? ' wide' : '') }, h('label', { for: control.id }, name, req && h('span', { class: 'req' }, '*')), control, help && h('small', {}, help), msg[k])
    },
    /** The process names a field by its path: "numbers.invoice.next" is `next` here. */
    show(problems) {
      let first = null
      for (const p of problems) {
        const k = p.field.split('.').reverse().find((x) => el[x]), text = say_(p.key, p.vars)
        if (k) { mark(k, text); first ??= el[k] } else say(text, { error: true, ms: 6000 })
      }
      first?.focus()
    },
  }
}
/** Saves what a window holds. False keeps it open, { reload } is the newer one to show instead. */
async function saveWindow(method, name, value, set, extra = {}) {
  let out
  try { out = await call(method, { [name]: value, ...extra }) } catch (e) { sayError(e); return false }
  if (out.ok) return out
  if (out.problems) { set.show(out.problems); return false }
  const what = out.conflict && (await askConflict(out.conflict))
  if (what === 'mine') return saveWindow(method, name, value, set, { force: true })
  if (what === 'new') return saveWindow(method, name, { ...value, id: null, rev: 0 }, set)
  if (what === 'load') return { reload: out.conflict.current }
  return what === 'leave' ? undefined : false
}
/** Asks before a window with something written in it is closed. */
const guardOf = (read) => { const start = JSON.stringify(read()); return async () => JSON.stringify(read()) === start || confirmAsk(t('ask.leave'), t('ask.leave_body'), t('act.leave'), true) }

/** Gives the saved customer, or undefined. `fill` is what a new one starts with. */
async function contactDialog(contact, fill = {}) {
  let out
  do out = await contactWindow(out?.reload ?? contact, fill); while (out?.reload)
  if (!out?.id) return undefined
  await changed()
  say(t(out.same_name ? 'contact.same_name' : 'say.saved'), out.same_name ? { ms: 7000 } : {})
  return S.contacts.find((c) => c.id === out.id)
}
function contactWindow(contact, fill) {
  const c = { id: null, rev: 0, name: '', company: '', emails: [], phone: '', billing: '', shipping: '', terms: '', currency: '', note: '', hidden: false, ...fill, ...(contact ?? {}) }
  const set = fieldSet('contact'), { field, el } = set
  const text = (k, max, props = {}) => h('input', { type: 'text', value: c[k], maxlength: max, autocomplete: 'off', ...props })
  const area = (k, rows, max) => h('textarea', { rows, value: c[k], maxlength: max })
  const body = h('div', { class: 'fields' },
    field('name', t('contact.name'), text('name', 100, { autofocus: true })),
    field('company', t('contact.company'), text('company', 100)),
    field('emails', t('col.email'), h('input', { type: 'text', inputmode: 'email', value: c.emails.join(', '), autocomplete: 'off' }), { help: t('contact.emails_help') }),
    field('phone', t('col.phone'), text('phone', 60)),
    field('billing', t('form.billing'), area('billing', 3, 500)),
    field('shipping', t('form.shipping'), area('shipping', 3, 500)),
    field('terms', t('terms.label'), select(c.terms, [['', t('contact.my_terms')], ...TERMS.filter((x) => x !== 'custom').map((x) => [x, t(`terms.${x}`)])], () => {})),
    field('currency', t('form.currency'), select(c.currency, [['', t('contact.my_currency', { currency: S.settings.currency })], ...currencies(c.currency).map((x) => [x, currencyName(x)])], () => {})),
    field('note', t('form.remarks'), area('note', 2, 1000), { wide: true, help: t('contact.note_help') }))
  const read = () => ({ ...c, name: el.name.value.trim(), company: el.company.value.trim(), emails: el.emails.value.split(/[\s,;]+/).filter(Boolean), phone: el.phone.value.trim(), billing: el.billing.value.trim(), shipping: el.shipping.value.trim(), terms: el.terms.value, currency: el.currency.value, note: el.note.value.trim() })
  return dialog({
    title: contact ? t('contact.edit') : t('new.contact'), body, width: 680, guard: guardOf(read),
    buttons: [{ label: t('act.save'), run: () => saveWindow('contact.save', 'contact', read(), set) }, { label: t('act.cancel') }],
  })
}

/** Gives the saved item, `null` when it was deleted, or undefined. */
async function itemDialog(item, fill = {}) {
  let out
  do out = await itemWindow(out?.reload ?? item, fill); while (out?.reload)
  if (out?.gone) return null
  if (!out?.id) return undefined
  await changed()
  say(t('say.saved'))
  return S.items.find((i) => i.id === out.id)
}
function itemWindow(item, fill) {
  const i = { id: null, rev: 0, name: '', kind: 'service', unit: '', description: '', rate: '0', tax_id: null, ...fill, ...(item ?? {}) }
  const set = fieldSet('item'), { field, el } = set, cur = S.settings.currency
  let rate = i.rate, bad = false
  const taxes = () => [['', t('form.no_tax')], ...S.taxes.map((x) => [x.id, taxLabel(x)]), ['new', `+ ${t('new.tax')}`]]
  const tax = select(i.tax_id ?? '', taxes(), async (v) => {
    if (v !== 'new') return
    tax.value = i.tax_id ?? ''
    const made = await taxDialog()
    tax.replaceChildren(...taxes().map(([x, name]) => h('option', { value: x }, name)))
    tax.value = made?.id ?? i.tax_id ?? ''
  })
  const kind = (v) => h('label', { class: 'check' }, h('input', { type: 'radio', name: 'item-kind', value: v, checked: i.kind === v, onchange: () => { i.kind = v } }), t(`item.${v}`))
  const body = h('div', { class: 'fields' },
    field('name', t('col.name'), h('input', { type: 'text', value: i.name, maxlength: 200, autocomplete: 'off', autofocus: true }), { req: true, wide: true }),
    h('div', { class: 'field', role: 'radiogroup', 'aria-label': t('col.kind') }, h('span', { class: 'name' }, t('col.kind')), h('div', { class: 'radios' }, kind('service'), kind('goods'))),
    field('unit', t('col.unit'), h('input', { type: 'text', value: i.unit, maxlength: 20, placeholder: t('item.unit_hint'), autocomplete: 'off' })),
    field('rate', `${t('col.rate')} (${cur})`, numInput(t('col.rate'), i.rate, (v) => { rate = v }, { wrong: (on) => { bad = on; on ? set.mark('rate', t('bad.number')) : set.clear('rate') } })),
    field('tax_id', t('col.tax'), tax),
    field('description', t('col.description'), h('textarea', { rows: 3, value: i.description, maxlength: 1000 }), { wide: true, help: t('item.desc_help') }))
  const read = () => ({ ...i, name: el.name.value.trim(), unit: el.unit.value.trim(), description: el.description.value.trim(), rate: rate || '0', tax_id: Number(el.tax_id.value) || null })
  const remove = async () => {
    if (!(await confirmAsk(t('ask.delete', { n: 1 }), t('item.delete_body', { name: i.name }), t('act.clear'), true))) return false
    try { await call('item.delete', { ids: [i.id] }) } catch (e) { sayError(e); return false }
    await changed()
    say(t('say.deleted', { n: 1 }))
    return { gone: true }
  }
  return dialog({
    title: item ? t('item.edit') : t('new.item'), body, guard: guardOf(read),
    buttons: [{ label: t('act.save'), run: () => (bad ? (el.rate.focus(), false) : saveWindow('item.save', 'item', read(), set)) }, { label: t('act.cancel') }, item && { label: t('act.clear'), cls: 'bare push neg', id: 'item-delete', run: remove }].filter(Boolean),
  })
}

// ---------- customers ----------
const CONTACTS = { filter: 'used', sort: 'name', dir: 1, tab: 'overview', span: null }
const TABS = ['overview', 'notes', 'deals', 'statement']
const unpaidText = (c) => c.unpaid.filter((u) => !zero(u.amount)).map((u) => money(u.amount, u.currency)).join(', ')
const initial = (c) => h('i', { class: 'orb-letter', 'aria-hidden': 'true' }, [...label(c)][0] ?? '')
function shownContacts(q) {
  const { filter, sort, dir } = CONTACTS, low = (q ?? '').toLowerCase()
  const own = (c) => c.unpaid.find((u) => u.currency === S.settings.currency)?.amount ?? c.unpaid[0]?.amount ?? 0
  const by = { name: (a, b) => (a.name || a.company).localeCompare(b.name || b.company, lang), company: (a, b) => a.company.localeCompare(b.company, lang), unpaid: (a, b) => own(a) - own(b) }[sort]
  return S.contacts.filter((c) => (filter === 'all' || c.hidden === (filter === 'hidden')) && (!low || has(low, c.name, c.company, c.phone, ...c.emails))).sort((a, b) => by(a, b) * dir)
}
const contactFilter = (at, redraw) => menu(at, ['used', 'hidden', 'all'].map((v) => ({ label: t(`contact.filter_${v}`), on: CONTACTS.filter === v, run: () => { CONTACTS.filter = v; redraw() } })))

screens.contacts = async (route, root) => {
  let shown = null // the customer on the screen, as `contact.get` gave it
  const draw = () => (route.id ? drawSplit() : drawWide())
  root.refresh = async () => {
    const show = route.id ? await readDetail(true) : drawWide
    return () => { if (route.id) paintLane(); show() }
  }
  root.move = (r) => {
    if (r.at !== 'contacts') return false
    const split = !!route.id && !!r.id
    route = r
    if (r.tab) CONTACTS.tab = r.tab
    if (split) { paintLane(); load() } else draw()
    if (r.add) add()
    return true
  }
  root.esc = () => { if (!route.id) return false; go({ at: 'contacts', q: route.q }); return true }
  root.key = (e) => {
    const by = { ArrowUp: -1, ArrowDown: 1 }[e.key]
    if (!by || !route.id) return false
    const all = shownContacts(route.q), next = all[all.findIndex((c) => c.id === route.id) + by]
    if (next) go({ at: 'contacts', id: next.id, q: route.q }, { replace: true })
    return true
  }
  const add = async () => { const c = await contactDialog(null); if (c) go({ at: 'contacts', id: c.id }) }
  const title = (tag) => h(tag, {}, h('button', { type: 'button', id: 'title', 'aria-haspopup': 'menu', onclick: (e) => contactFilter(e.currentTarget, () => (route.id ? paintLane() : drawWide())) }, t(`contact.filter_${CONTACTS.filter}`), svg('down', tag === 'h1' ? 16 : 14)))
  const searching = () => route.q && h('div', { class: 'chips' }, h('span', { class: 'chip' }, h('span', { class: 'cut' }, route.q), icoBtn('x', t('act.all'), () => go({ at: 'contacts', id: route.id }))))
  const empty = () => (S.contacts.length
    ? h('div', { class: 'empty' }, h('p', {}, t('form.no_match')), h('div', {}, btn(t('act.all'), () => { CONTACTS.filter = 'all'; go({ at: 'contacts' }) })))
    : h('div', { class: 'empty' }, svg('user', 30), h('p', {}, t('contact.empty')), h('div', {}, btn([svg('plus', 14), t('new.contact')], add, 'pri'))))

  function drawWide() {
    const rows = shownContacts(route.q), { sort, dir } = CONTACTS
    const th = (k, name, cls) => h('th', { class: cls, 'aria-sort': sort === k ? (dir > 0 ? 'ascending' : 'descending') : null }, h('button', { type: 'button', onclick: () => { CONTACTS.dir = sort === k ? -dir : k === 'unpaid' ? -1 : 1; CONTACTS.sort = k; drawWide() } }, name, sort === k && svg(dir > 0 ? 'up' : 'down', 11)))
    root.replaceChildren(h('div', { class: 'body' },
      h('div', { class: 'head' }, title('h1'), h('span', { class: 'gap' }), btn([svg('plus', 15), t('new.contact')], add, 'pri', { id: 'new' })), searching() || '',
      rows.length ? h('table', { class: 'grid contacts' },
        h('thead', {}, h('tr', {}, th('name', t('col.name')), th('company', t('col.company'), 'hide7'), h('th', {}, t('col.email')), h('th', { class: 'hide7' }, t('col.phone')), th('unpaid', t('col.unpaid'), 'r'))),
        h('tbody', {}, rows.map((c) => h('tr', { class: 'press', 'data-contact': c.id, 'data-id': c.id, onclick: () => go({ at: 'contacts', id: c.id, q: route.q }) },
          h('td', { class: 'wide' }, h('div', { class: 'with-orb' }, initial(c), h('button', { class: 'link', type: 'button' }, h('span', { class: 'cut' }, c.name || c.company)), marks(c))),
          h('td', { class: 'hide7' }, h('span', { class: 'cut' }, c.name ? c.company : '')),
          h('td', {}, h('span', { class: 'cut' }, c.emails.join(', '))),
          h('td', { class: 'hide7' }, h('span', { class: 'cut' }, c.phone)),
          h('td', { class: 'r num' }, unpaidText(c) || h('span', { class: 'dim' }, money('0', c.currency || S.settings.currency))))))) : empty()))
  }
  const marks = (c) => [c.sample && h('span', { class: 'tag' }, t('state.sample')), c.hidden && h('span', { class: 'tag plain' }, t('contact.hidden'))]

  let lane, det
  function drawSplit() {
    lane = h('div', { class: 'lane' })
    det = h('div', { class: 'det' }, grayLines(6))
    root.replaceChildren(h('div', { class: 'split' }, lane, det))
    paintLane()
    load()
  }
  function paintLane() {
    const rows = shownContacts(route.q), at = lane.querySelector('.rows')?.scrollTop ?? 0
    lane.replaceChildren(...[
      h('div', { class: 'hd' }, title('h2'), h('span', { class: 'gap' }), icoBtn('plus', t('new.contact'), add, { class: 'icon fill', id: 'new' })), searching(),
      h('div', { class: 'rows' }, rows.map((c) => h('div', { class: 'it slim' + (c.id === route.id ? ' on' : ''), 'data-contact': c.id, 'data-id': c.id, onclick: () => go({ at: 'contacts', id: c.id, q: route.q }, { replace: true }) },
        h('button', { class: 'who', type: 'button', 'aria-current': c.id === route.id ? 'true' : null }, h('span', { class: 'cut' }, label(c))), marks(c),
        h('p', { class: 'num' }, unpaidText(c) || money('0', c.currency || S.settings.currency))))),
    ].filter(Boolean))
    lane.querySelector('.rows').scrollTop = at
    lane.querySelector('.on')?.scrollIntoView({ block: 'nearest' })
  }
  let turn = 0
  /** Reads the customer and gives what draws them, unless another one was asked for meanwhile. */
  async function readDetail(quiet = false) {
    const mine = ++turn, id = route.id, { months } = CONTACTS
    const now = () => mine === turn && root.isConnected && route.id === id
    try {
      const c = await call('contact.get', { id, ...(months?.id === id ? { currency: months.currency } : {}) })
      return () => { if (now()) { shown = { ...c, id }; drawDetail(quiet) } }
    } catch (e) { return () => { if (now()) { shown = null; det.replaceChildren(failed(e, load)) } } }
  }
  async function load() {
    if (shown?.id !== route.id) det.replaceChildren(grayLines(6))
    ;(await readDetail())()
  }
  function drawDetail(quiet) {
    const c = shown, scroll = det.querySelector('.scroll')?.scrollTop
    // The days of a statement are being chosen in fields: they stay, and only what comes from them is read again.
    const old = quiet && CONTACTS.tab === 'statement' && !route.tab ? det.querySelector('.contact-statement') : null
    const box = old ?? h('div', { class: 'contact-body' })
    // The words of a note being written outlive a reading of the rest.
    const words = quiet ? det.querySelector('#contact-note')?.value : ''
    if (route.tab) { CONTACTS.tab = route.tab; route.tab = undefined }
    const tab = (k) => h('button', { type: 'button', role: 'tab', 'data-tab': k, 'aria-selected': String(CONTACTS.tab === k), onclick: () => { CONTACTS.tab = k; for (const b of tabs.children) b.setAttribute('aria-selected', String(b.dataset.tab === k)); fill() } }, t(`contact.tab_${k}`))
    const tabs = h('div', { class: 'tabs', role: 'tablist' }, TABS.map(tab))
    const fill = () => { box.replaceChildren(); box.className = `scroll contact-${CONTACTS.tab}`; TAB[CONTACTS.tab](c, box); mark() }
    det.replaceChildren(
      h('div', { class: 'hd' }, icoBtn('left', t('nav.back'), () => go({ at: 'contacts', q: route.q }), { class: 'icon only-narrow' }), h('h1', { class: 'cut' }, label(c)), marks(c), h('span', { class: 'gap' }),
        btn([svg('pen', 14), t('do.edit')], () => contactDialog(S.contacts.find((x) => x.id === c.id) ?? c), '', { 'data-act': 'edit' }),
        btn([t('contact.make'), svg('down', 13)], (e) => menu(e.currentTarget, [
          { label: t('new.quote'), icon: 'quote', run: () => go({ at: 'form', kind: 'quote', contact_id: c.id }) }, { label: t('new.invoice'), icon: 'invoice', run: () => go({ at: 'form', kind: 'invoice', contact_id: c.id }) },
          { label: t('new.payment'), icon: 'pay', disabled: !owedBy(c).length, run: () => payFor(c, byId('make')) }], { right: true }), 'pri', { id: 'make', 'aria-haspopup': 'menu' }),
        icoBtn('more', t('act.more'), (e) => menu(e.currentTarget, [
          { label: t(c.hidden ? 'contact.use' : 'contact.hide'), act: 'hide', run: () => hide(c) }, { label: t('act.clear'), danger: true, act: 'delete', run: () => remove(c) }], { right: true }), { class: 'icon box', id: 'more', 'aria-haspopup': 'menu' }),
        icoBtn('x', t('act.close'), () => go({ at: 'contacts', q: route.q }), { id: 'close' })),
      tabs, box)
    if (old) return old.again()
    fill()
    if (words && byId('contact-note')) byId('contact-note').value = words
    if (quiet && scroll) box.scrollTop = scroll
  }
  async function hide(c) {
    await attempt(async () => { await call('contact.hide', { ids: [c.id], hidden: !c.hidden }); await changed(); say(t(c.hidden ? 'contact.used_now' : 'contact.hidden_now')) })
  }
  async function remove(c) {
    if (!(await confirmAsk(t('contact.delete', { name: label(c) }), t('ask.delete_body'), t('act.clear'), true))) return
    await attempt(async () => {
      const { done } = await call('contact.delete', { ids: [c.id] })
      if (!done) return say(t('contact.has_docs'), { error: true, ms: 8000, act: c.hidden ? null : [t('contact.hide'), () => hide(c)] })
      await reboot()
      await go({ at: 'contacts' })
      say(t('say.deleted', { n: 1 }))
    })
  }
  if (route.tab) CONTACTS.tab = route.tab
  draw()
  if (route.add) add()
}

// ---------- the parts of a customer's screen ----------
const owedBy = (c) => c.invoices.filter((r) => !zero(r.balance))
/** Records a payment: of the one invoice still open, or of the one chosen. */
function payFor(c, at) {
  const pay = (r) => go({ at: 'list', kind: 'invoice', id: r.id, pay: true }), owed = owedBy(c)
  if (owed.length === 1) return pay(owed[0])
  menu(at, owed.map((r) => ({ label: `${r.number}, ${money(r.balance, r.currency)}`, run: () => pay(r) })), { right: true })
}
const TAB = {
  overview(c, box) {
    const info = (name, value) => value && h('div', {}, h('small', {}, name), h('p', {}, value))
    box.append(
      h('section', { class: 'about' },
        h('h3', {}, t('contact.reach')),
        c.name && c.company && info(t('contact.name'), c.name),
        info(t('col.email'), c.emails.length > 0 && c.emails.map((m) => h('span', { class: 'mail-line' }, m, icoBtn('copy', t('contact.copy_mail'), async () => { await copyText(m); say(t('say.copied')) }, { class: 'icon sm' })))), info(t('col.phone'), c.phone),
        !c.emails.length && !c.phone && h('p', { class: 'dim' }, t('contact.no_reach')),
        h('h3', {}, t('contact.address')), info(t('form.billing'), c.billing), info(t('form.shipping'), c.shipping), !c.billing && !c.shipping && h('p', { class: 'dim' }, t('form.none')),
        h('h3', {}, t('contact.more')), info(t('terms.label'), t(c.terms ? `terms.${c.terms}` : 'contact.my_terms')), info(t('form.currency'), c.currency || t('contact.my_currency', { currency: S.settings.currency })), info(t('form.remarks'), c.note)),
      h('div', { class: 'worth' },
        h('section', { class: 'box' }, h('header', {}, h('h3', {}, t('col.unpaid')), h('span', { class: 'gap' }), link(t('contact.by_late'), () => go({ at: 'aging', tab: 'invoices', contact_id: c.id }))),
          c.unpaid.some((u) => !zero(u.amount))
            ? h('table', { class: 'owed num' }, h('tbody', {}, c.unpaid.filter((u) => !zero(u.amount)).map((u) => h('tr', {}, h('td', {}, u.currency), h('td', { class: 'r' }, link(money(u.amount, u.currency), () => go({ at: 'list', kind: 'invoice', filter: 'unpaid', contact_id: c.id })))))))
            : h('p', { class: 'none' }, t('contact.all_paid'))),
        months(c)))
  },
  notes(c, box) {
    const area = h('textarea', { id: 'contact-note', rows: 3, maxlength: 1000, placeholder: t('contact.note_hint'), 'aria-label': t('contact.note_hint') })
    const keep = async () => {
      if (!area.value.trim()) return area.focus()
      const ok = await attempt(async () => { await call('note.add', { contact_id: c.id, text: area.value.trim() }); return true })
      if (ok) { area.value = ''; TYPED.field = null; await changed() }
    }
    box.append(h('div', { class: 'write' }, area, btn(t('contact.note_add'), keep, '', { id: 'note-add' })),
      h('div', { class: 'past-notes' }, c.history.map((n) => h('div', { class: 'note' + (n.key ? '' : ' mine'), 'data-id': `note-${n.id}` },
        h('small', {}, when(n.at), n.number && h('span', {}, n.number), n.ai && h('span', { class: 'tag ai' }, 'AI'), h('span', { class: 'gap' }),
          !n.key && icoBtn('x', t('contact.note_delete'), async () => { if (await confirmAsk(t('contact.note_delete_ask'), t('ask.delete_body'), t('act.clear'), true)) { await attempt(() => call('note.delete', { id: n.id })); await changed() } }, { class: 'icon sm' })),
        h('p', {}, n.key ? say_(n.key, n.vars) : n.text))), !c.history.length && h('p', { class: 'dim' }, t('contact.note_none'))))
  },
  deals(c, box) {
    const group = (key, icon, rows, head, draw, add) => h('details', { class: 'box deal', open: rows.length > 0 },
      h('summary', {}, svg('right', 14), h('h3', {}, t(`nav.${key}`)), h('span', { class: 'dim num' }, comma(rows.length)), h('span', { class: 'gap' }), add && h('button', { class: 'btn sm bare a', type: 'button', onclick: (e) => { e.preventDefault(); add(e.currentTarget) } }, svg('plus', 13), t(key === 'payments' ? 'new.payment' : `new.${key}`))),
      rows.length ? h('table', { class: 'grid num' }, h('thead', {}, h('tr', {}, head)), h('tbody', {}, rows.map(draw))) : h('p', { class: 'none' }, t('contact.nothing')))
    const th = (k, cls) => h('th', { class: cls }, t(`col.${k}`))
    const doc = (r) => h('tr', { 'data-doc': r.id, 'data-id': `doc-${r.id}`, onclick: () => go({ at: 'list', kind: r.kind, id: r.id }) }, h('td', { class: 'day hide7' }, dayShort(r.date)), h('td', {}, h('button', { class: 'link', type: 'button' }, h('span', { class: 'cut' }, r.number))), h('td', {}, stateTag(r)), h('td', { class: 'day hide10' }, dayShort(r.due)), h('td', { class: 'r' }, money(r.total, r.currency)), r.kind === 'invoice' && h('td', { class: 'r hide7' }, r.balance === '' ? '' : money(r.balance, r.currency)))
    box.append(
      group('quote', 'quote', c.quotes, [th('date', 'hide7'), th('number'), th('state'), th('expiry', 'hide10'), th('total', 'r')], doc, () => go({ at: 'form', kind: 'quote', contact_id: c.id })),
      group('invoice', 'invoice', c.invoices, [th('date', 'hide7'), th('number'), th('state'), th('due', 'hide10'), th('total', 'r'), th('balance', 'r hide7')], doc, () => go({ at: 'form', kind: 'invoice', contact_id: c.id })),
      group('payments', 'pay', c.payments, [th('date'), h('th', {}, t('nav.invoice')), th('method', 'hide7'), th('amount', 'r')],
        (p) => h('tr', { class: 'press', 'data-id': `pay-${p.id}`, onclick: () => go({ at: 'list', kind: 'invoice', id: p.doc_id }) }, h('td', { class: 'day' }, dayShort(p.date), p.scheduled && h('span', { class: 'tag plain' }, t('state.scheduled'))), h('td', {}, h('button', { class: 'link', type: 'button' }, h('span', { class: 'cut' }, p.number))), h('td', { class: 'hide7' }, h('span', { class: 'cut' }, methodName(p.method))), h('td', { class: 'r' }, money(p.amount, p.currency))),
        owedBy(c).length > 0 && ((at) => payFor(c, at))))
  },
  statement: (c, box) => statementTab(c, box),
}

/** The six months in one currency; the others are one choice away and never added in. */
function months(c) {
  const box = h('section', { class: 'box' })
  const draw = (now) => box.replaceChildren(h('header', {}, h('h3', {}, t('contact.six_months')), h('span', { class: 'gap' }),
    now.months_currencies.length > 1 && select(now.months_currency, now.months_currencies.map((x) => [x, x]), async (currency) => { CONTACTS.months = { id: c.id, currency }; const got = await attempt(() => call('contact.get', { id: c.id, currency })); if (got) draw(got) }, { id: 'months-currency', 'aria-label': t('form.currency') }),
    h('span', { class: 'key-dot a' }, t('contact.invoiced')), h('span', { class: 'key-dot b' }, t('contact.received'))), monthBars(now))
  draw(c)
  return box
}
/** What was invoiced and received in each of the last six months. */
function monthBars(c) {
  const top = Math.max(0, ...c.months.flatMap((m) => [Number(m.invoiced), Number(m.received)])), H = 120
  if (!top) return h('p', { class: 'none' }, t('contact.no_months'))
  const step = [1, 2, 2.5, 5, 10].map((x) => x * 10 ** Math.floor(Math.log10(top / 2))).find((x) => x * 2 >= top) ?? top / 2, high = step * 2
  const short = new Intl.NumberFormat(lang, { notation: 'compact', maximumFractionDigits: 1 }), tall = (v) => (Number(v) > 0 ? Math.max(2, (Number(v) / high) * H) : 0)
  const name = (m) => new Intl.DateTimeFormat(lang, { month: 'short' }).format(asDate(`${m}-01`))
  const said = (m) => `${new Intl.DateTimeFormat(lang, { year: 'numeric', month: 'long' }).format(asDate(`${m.month}-01`))}: ${t('contact.invoiced')} ${money(m.invoiced, c.months_currency)}, ${t('contact.received')} ${money(m.received, c.months_currency)}`
  const art = h('div', { class: 'bars-art' }), note = h('p', { class: 'bars-note num', 'aria-live': 'polite' })
  const bars = (m, i) => { const x = i * 100, one = (v, at, cls) => { const y = tall(v); return y ? `<path class="${cls}" d="M${x + at} ${H}v${-Math.max(0, y - 2)}q0-2 2-2h18q2 0 2 2v${Math.max(0, y - 2)}z"/>` : '' }; return `<g>${one(m.invoiced, 27, 'inv')}${one(m.received, 51, 'rec')}</g>` }
  art.innerHTML = `<svg viewBox="0 0 600 ${H}" preserveAspectRatio="none" aria-hidden="true">${[0, H / 2, H].map((y) => `<line x1="0" x2="600" y1="${y}" y2="${y}"/>`).join('')}${c.months.map(bars).join('')}</svg>`
  const total = (k) => c.months.reduce((n, m) => addUp([n, m[k]]), '0')
  const rest = () => { note.textContent = t('contact.months_sum', { invoiced: money(total('invoiced'), c.months_currency), received: money(total('received'), c.months_currency) }) }
  rest()
  return h('div', { class: 'bars' }, h('div', { class: 'bars-axis num', 'aria-hidden': 'true' }, [high, step, 0].map((v) => h('span', {}, short.format(v)))),
    h('div', { class: 'bars-in' }, art, h('div', { class: 'bars-hit' }, c.months.map((m) => { const tell = () => { note.textContent = said(m) }; return h('button', { type: 'button', 'aria-label': said(m), onmouseenter: tell, onfocus: tell, onmouseleave: rest, onblur: rest }) })), h('div', { class: 'bars-names', 'aria-hidden': 'true' }, c.months.map((m) => h('span', {}, name(m.month))))), note)
}
/** Adds money as whole numbers of its smallest unit, never as fractions. */
function addUp(list) {
  const d = 6, whole = (v) => { const m = /^(-?)(\d*)\.?(\d*)$/.exec(v || '0'); return BigInt(m[1] + (m[2] || '0') + m[3].padEnd(d, '0').slice(0, d)) }
  const sum = list.reduce((n, v) => n + whole(String(v)), 0n), s = String(sum < 0n ? -sum : sum).padStart(d + 1, '0')
  return `${sum < 0n ? '-' : ''}${s.slice(0, -d)}.${s.slice(-d)}`.replace(/\.?0+$/, '')
}

const SPANS = ['month', 'last_month', 'quarter', 'year', 'custom']
function spanOf(kind) {
  const [y, m] = S.today.split('-').map(Number), from = (yy, mm) => iso(new Date(yy, mm, 1, 12)), to = (yy, mm) => iso(new Date(yy, mm + 1, 0, 12)), q = Math.floor((m - 1) / 3) * 3
  return { month: [from(y, m - 1), to(y, m - 1)], last_month: [from(y, m - 2), to(y, m - 2)], quarter: [from(y, q), to(y, q + 2)], year: [from(y, 0), to(y, 11)] }[kind]
}
/** What went back and forth with a customer in a span of days, on paper. */
function statementTab(c, box) {
  const now = CONTACTS.span ??= { kind: 'month', from: spanOf('month')[0], to: spanOf('month')[1] }
  let turn = 0
  if (CONTACTS.money?.id !== c.id) CONTACTS.money = { id: c.id }
  const args = () => ({ contact_id: c.id, from: now.from, to: now.to, ...(CONTACTS.money.currency ? { currency: CONTACTS.money.currency } : {}) })
  const from = h('input', { type: 'date', value: now.from, 'aria-label': t('statement.from'), max: '9999-12-31', onchange: () => custom() }), to = h('input', { type: 'date', value: now.to, 'aria-label': t('statement.to'), max: '9999-12-31', onchange: () => custom() })
  const span = select(now.kind, SPANS.map((k) => [k, t(`statement.${k}`)]), (k) => {
    now.kind = k
    if (k === 'custom') return from.focus()
    ;[now.from, now.to] = spanOf(k)
    from.value = now.from
    to.value = now.to
    read()
  }, { 'aria-label': t('statement.span'), id: 'statement-span' })
  const custom = () => { now.kind = span.value = 'custom'; now.from = from.value; now.to = to.value; read() }
  const cur = h('span', {}), wrong = h('div', { class: 'f-msg' }), facts = h('div', { class: 'facts num' }), paper = h('div', {})
  const out = (work) => async (e) => { const b = e.currentTarget; b.disabled = true; await attempt(work); b.disabled = false }
  const acts = h('div', { class: 'bar' },
    btn([svg('pdf', 14), 'PDF'], out(async () => { const r = await call('pdf', { statement: args() }); for (const f of r.files) await saveFile(f); say(t('say.file', { name: r.names[0] })) }), '', { id: 'statement-pdf' }),
    btn(t('do.print'), out(async () => { openUrl((await call('print', { statement: args() })).url); say(t('say.print')) }), '', { id: 'statement-print' }),
    btn([svg('mail', 14), t('do.mail')], () => go({ at: 'mail', use: 'statement', statement: args() }), '', { id: 'statement-mail' }))
  box.append(h('div', { class: 'bar statement-bar' }, span, from, h('span', { class: 'dim' }, '~'), to, cur, h('span', { class: 'gap' }), acts), wrong, facts, paper)
  async function read() {
    const bad = !now.from || !now.to ? 'bad.date' : now.to < now.from ? 'bad.span' : null, mine = ++turn
    wrong.replaceChildren(bad ? h('span', { class: 'bad-text' }, t(bad)) : '')
    for (const b of acts.children) b.disabled = !!bad
    if (bad) return
    if (!paper.childNodes.length) paper.replaceChildren(grayLines(5))
    try {
      const s = await call('statement', args())
      if (mine !== turn || !box.isConnected) return
      cur.replaceChildren(s.currencies.length > 1 ? select(s.currency, s.currencies.map((x) => [x, x]), (v) => { CONTACTS.money.currency = v; read() }, { 'aria-label': t('form.currency') }) : '')
      facts.replaceChildren(...[['opening', s.opening], ['invoiced', s.invoiced], ['received', s.received], ['closing', s.closing]].map(([k, v]) => h('div', {}, h('small', {}, t(`statement.${k}`)), h('b', { class: Number(v) < 0 ? 'neg' : null }, money(v, s.currency)))))
      paper.replaceChildren(paperView(s.pages, s.logo))
    } catch (e) { if (mine === turn) paper.replaceChildren(failed(e, read)) }
  }
  box.again = read
  read()
}

// ---------- saved items ----------
const ITEMS = { sort: 'name', dir: 1 }
screens.items = async (route, root) => {
  const add = () => itemDialog(null)
  const draw = () => {
    const low = (route.q ?? '').toLowerCase(), { sort, dir } = ITEMS
    const by = { name: (a, b) => a.name.localeCompare(b.name, lang), kind: (a, b) => a.kind.localeCompare(b.kind), rate: (a, b) => a.rate - b.rate }[sort]
    const rows = S.items.filter((i) => !low || has(low, i.name, i.description)).sort((a, b) => by(a, b) * dir)
    const th = (k, name, cls) => h('th', { class: cls, 'aria-sort': sort === k ? (dir > 0 ? 'ascending' : 'descending') : null }, h('button', { type: 'button', onclick: () => { ITEMS.dir = sort === k ? -dir : 1; ITEMS.sort = k; draw() } }, name, sort === k && svg(dir > 0 ? 'up' : 'down', 11)))
    root.replaceChildren(h('div', { class: 'body' },
      h('div', { class: 'head' }, h('h1', {}, t('nav.items')), h('span', { class: 'gap' }), btn([svg('plus', 15), t('new.item')], add, 'pri', { id: 'new' })),
      route.q ? h('div', { class: 'chips' }, h('span', { class: 'chip' }, h('span', { class: 'cut' }, route.q), icoBtn('x', t('act.all'), () => go({ at: 'items' })))) : '',
      rows.length ? h('table', { class: 'grid items num' }, h('thead', {}, h('tr', {}, th('name', t('col.name')), th('kind', t('col.kind'), 'hide7'), h('th', { class: 'hide7' }, t('col.unit')), h('th', {}, t('col.description')), th('rate', t('col.rate'), 'r'))),
        h('tbody', {}, rows.map((i) => h('tr', { class: 'press', 'data-item': i.id, 'data-id': i.id, onclick: () => itemDialog(i) },
          h('td', { class: 'item-name' }, h('button', { class: 'link', type: 'button' }, h('span', { class: 'cut' }, i.name)), i.sample && h('span', { class: 'tag' }, t('state.sample'))),
          h('td', { class: 'hide7' }, t(`item.${i.kind}`)), h('td', { class: 'hide7' }, h('span', { class: 'cut' }, i.unit)), h('td', { class: 'wide dim' }, h('span', { class: 'cut' }, i.description)), h('td', { class: 'r' }, money(i.rate, S.settings.currency))))))
        : S.items.length
          ? h('div', { class: 'empty' }, h('p', {}, t('form.no_match')), h('div', {}, btn(t('act.all'), () => go({ at: 'items' }))))
          : h('div', { class: 'empty' }, svg('box', 30), h('p', {}, t('item.empty')), h('div', {}, btn([svg('plus', 14), t('new.item')], add, 'pri')))))
  }
  root.refresh = () => draw
  root.move = (r) => { if (r.at !== 'items') return false; route = r; draw(); if (r.add) add(); return true }
  draw()
  if (route.add) add()
}
