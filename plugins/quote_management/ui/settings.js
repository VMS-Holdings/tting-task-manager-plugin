// Settings, which save by themselves when a field is left, and the dialogs for files coming in and going out and for the keys.
const PREFS = ['company', 'numbers', 'tax', 'columns', 'mail', 'people', 'fields', 'defaults']
/** `waiting` is what was typed and not sent yet, `mail` the account being typed in, `blank` where a new
 * field has no name yet, `preview` draws the paper again. */
const PREF = { waiting: {}, timer: 0, sending: Promise.resolve(), preview: null, mail: null, blank: null, columns: 'delivery', texts: 'quote' }

const merge = (a, b) => { for (const [k, v] of Object.entries(b)) a[k] = v && typeof v === 'object' && !Array.isArray(v) && a[k] ? merge(a[k], v) : v; return a }
const partAt = () => { const name = U.at.split('/')[1]; return PREFS.includes(name) ? name : 'company' }
const nested = (path, value) => path.split('.').reverse().reduce((v, k) => ({ [k]: v }), value)
const valueAt = (path) => path.split('.').reduce((o, k) => o?.[k], S.settings)
/** Sends what was typed. One after the other, so that the last one typed is the last one kept. */
function sendPrefs() {
  clearTimeout(PREF.timer)
  const patch = PREF.waiting
  if (!Object.keys(patch).length) return PREF.sending
  PREF.waiting = {}
  PREF.sending = PREF.sending.then(async () => {
    try {
      const out = await call('settings.save', { patch })
      for (const el of document.querySelectorAll('[data-path]')) if (el.dataset.path.split('.').reduce((o, k) => o?.[k], patch) !== undefined) markPref(el, out.problems?.find((p) => `${p.field}.`.startsWith(`${el.dataset.path}.`) || el.dataset.path.startsWith(`${p.field}.`)))
      const wasMadeUp = S.settings.company.sample
      S.settings = out.settings
      CUR = S.settings.currency
      if (out.ok) savedNow()
      if (wasMadeUp && !S.settings.company.sample && U.at.split('/')[0] === 'settings' && byId('prefs-body')) drawPref(partAt())
      else PREF.preview?.()
    } catch (e) { sayError(e) }
  })
  return PREF.sending
}
function markPref(el, problem) {
  const under = el.closest('.field')?.querySelector('.pref-bad') ?? el.parentElement.querySelector('.pref-bad')
  if (problem) el.setAttribute('aria-invalid', 'true')
  else el.removeAttribute('aria-invalid')
  if (under) under.textContent = problem ? t(problem.key, problem.vars) : ''
}
function savedNow() {
  const el = byId('prefs-saved')
  if (!el) return
  el.textContent = t('saved')
  clearTimeout(PREF.saidTimer)
  PREF.saidTimer = setTimeout(() => { el.textContent = '' }, 2500)
}
const setPref = (path, value, now = false) => {
  merge(PREF.waiting, nested(path, value))
  clearTimeout(PREF.timer)
  if (now) return sendPrefs()
  PREF.timer = setTimeout(sendPrefs, 700)
}
/** A field of the settings by its path, such as 'company.name'. */
const prefText = (path, extra = {}) => h(extra.rows ? 'textarea' : 'input', { autocomplete: 'off', ...extra, 'data-path': path, value: valueAt(path) ?? '', oninput: (e) => setPref(path, e.target.value), onchange: () => sendPrefs() })
const prefPick = (path, options, extra = {}) => select(options, String(valueAt(path) ?? ''), (x) => setPref(path, extra.number ? Number(x) : x, true).then(() => extra.then?.()), { 'data-path': path, disabled: extra.disabled })
const prefLine = (label, control, o = {}) => field(label, h('div', {}, control, h('p', { class: 'bad pref-bad', role: 'alert' })), o)
const prefPart = (title, ...body) => h('section', { class: 'pref-part' }, title && h('h2', {}, title), body)

// ---------- lists ----------
/** Taxes, staff or ways of paying: each line saves by itself. What was used can only be hidden. */
function prefList(what, rows, { rate = false, suggest } = {}) {
  const box = h('div', { class: 'stack' })
  const bad = h('p', { class: 'bad', role: 'alert' })
  const keep = (args) => work(async () => {
    const out = await call('lists.save', { what, ...args })
    if (!out.ok) { bad.textContent = out.problems.map((p) => t(p.key, p.vars)).join(' '); return false }
    bad.textContent = ''
    await refresh()
    savedNow()
    return true
  })
  const line = (r) => {
    const now = { name: r.name, rate: r.rate }
    const save = () => { if (now.name !== r.name || now.rate !== r.rate) keep({ id: r.id, name: now.name, ...(rate && { rate: now.rate }), hidden: r.hidden }) }
    return h('div', { class: 'row pref-row', 'data-id': r.id },
      h('input', { value: r.name, 'aria-label': t(`prefs.${what}_name`), autocomplete: 'off', oninput: (e) => { now.name = e.target.value }, onchange: save, class: r.hidden ? 'sub' : '' }),
      rate && h('div', { class: 'with-unit rate-box' }, number(r.rate, (x) => { now.rate = x }, { 'aria-label': t('prefs.rate'), onchange: save }), h('span', { class: 'sub' }, '%')),
      btn(t(r.hidden ? 'people.show' : 'people.hide'), () => keep({ id: r.id, name: r.name, ...(rate && { rate: r.rate }), hidden: !r.hidden }), 'small quiet'),
      icoBtn('trash', t('prefs.remove', { name: r.name }), () => work(async () => {
        const out = await call('lists.delete', { what, id: r.id })
        if (out.used) return say(t('prefs.used', { name: r.name }), r.hidden ? {} : { act: [t('people.hide'), () => keep({ id: r.id, name: r.name, ...(rate && { rate: r.rate }), hidden: true })] })
        await refresh()
        say(t('prefs.removed', { name: r.name }))
      })))
  }
  const fresh = { name: '', rate: '' }
  const add = async () => {
    if (!fresh.name.trim()) return box.querySelector('.pref-new input').focus()
    if (await keep({ name: fresh.name.trim(), ...(rate && { rate: fresh.rate || '0' }) })) document.querySelector(`[data-list="${what}"] .pref-new input`)?.focus()
  }
  const enter = (e) => { if (e.key === 'Enter' && !e.isComposing && !e.defaultPrevented) { e.preventDefault(); add() } }
  const name = suggest
    ? combo({ label: t(`prefs.${what}_name`), placeholder: t(`prefs.${what}_new`), load: suggest, ontype: (x) => { fresh.name = x } })
    : h('input', { placeholder: t(`prefs.${what}_new`), 'aria-label': t(`prefs.${what}_new`), autocomplete: 'off', oninput: (e) => { fresh.name = e.target.value } })
  name.addEventListener('keydown', enter)
  box.dataset.list = what
  box.append(...rows.map(line), h('div', { class: 'row pref-row pref-new' }, name,
    rate && h('div', { class: 'with-unit rate-box' }, number('', (x) => { fresh.rate = x }, { 'aria-label': t('prefs.rate'), onkeydown: enter }), h('span', { class: 'sub' }, '%')), btn(t('prefs.add'), add, 'small')), bad)
  return box
}

// ---------- the parts ----------
const KINDS_PRINTED = ['quote', 'delivery', 'invoice']
function imageLine(which) {
  const box = h('div', { class: 'row' })
  const show = (src) => box.replaceChildren(...[src && h('img', { src, alt: t(`prefs.${which}`), class: 'pref-img' }), input, btn(t(src ? 'prefs.image_change' : 'prefs.image_pick'), () => input.click(), 'small'), src && btn(t('delete'), () => set(null), 'small quiet')].filter(Boolean))
  const read = () => call('image.get', { which }).then(({ src }) => show(src), (e) => { show(null); sayError(e) })
  const set = (id) => work(async () => { await call('image.set', { which, upload: id }); await read(); await refresh(); savedNow() })
  const input = filePicker('image/png,image/jpeg', ([f]) => { setTimeout(() => set(f.upload)) }, { max: 1e6, label: t(`prefs.${which}`) })
  show(null)
  if (S.settings.company[which]) read()
  return field(t(`prefs.${which}`), box, { hint: t('prefs.image_hint') })
}
/** The document as it prints with the settings of now. */
function paperPreview(kind) {
  const box = h('div', { class: 'pref-preview', 'aria-label': t('prefs.preview') })
  let turn = 0
  PREF.preview = async () => {
    const mine = ++turn
    try {
      const paper = await call('paper', { sample: kind() })
      if (mine === turn && box.isConnected) box.replaceChildren(typeof drawPaper === 'function' ? drawPaper(paper) : h('div', { class: 'empty' }))
    } catch (e) { if (mine === turn) box.replaceChildren(h('p', { class: 'bad', role: 'alert' }, errorText(e))) }
  }
  return box
}
const LANGS = ['ko', 'en', 'ja', 'zh-Hans', 'es', 'fr', 'pt-BR']
const langName = (code) => new Intl.DisplayNames([code], { type: 'language' }).of(code)
const MAIL_HOSTS = { 'gmail.com': 'smtp.gmail.com', 'naver.com': 'smtp.naver.com', 'daum.net': 'smtp.daum.net', 'hanmail.net': 'smtp.daum.net' }

const PREF_PARTS = {
  company() {
    const c = S.settings.company
    // The made-up company of the sample is never written into the fields: saving one of them would make it the person's own.
    const text = (key, extra = {}) => { const el = prefText(`company.${key}`, extra); if (c.sample) el.value = ''; return prefLine(t(`prefs.${key}`), el) }
    const own = c.color || ''
    const color = h('input', { type: 'color', value: own || '#444444', 'aria-label': t('prefs.color_own'), 'data-path': 'company.color', class: 'color', oninput: (e) => setPref('company.color', e.target.value), onchange: () => sendPrefs().then(() => drawPref('company')) })
    return [h('div', { class: 'pref-two' }, h('div', {},
      prefPart(t('prefs.company'), c.sample && h('p', { class: 'notice calm' }, t('prefs.company_sample')),
        text('name'), text('tax_no'), text('owner'), text('address', { rows: 2 }), text('phone', { inputmode: 'tel' }), text('email', { type: 'email' }), text('bank', { rows: 2, placeholder: t('prefs.bank_example') }), h('p', { class: 'sub pref-note' }, t('prefs.bank_hint'))),
      prefPart(t('prefs.look'), imageLine('logo'), imageLine('sign'),
        prefLine(t('prefs.color'), h('div', { class: 'row' }, color, own ? btn(t('prefs.color_none'), () => setPref('company.color', '', true).then(() => drawPref('company')), 'small quiet') : h('span', { class: 'sub' }, t('prefs.color_is_none')))),
        prefLine(t('prefs.paper'), prefPick('company.paper', [['A4', 'A4'], ['letter', t('prefs.letter')]])),
        prefLine(t('prefs.lang'), prefPick('company.lang', LANGS.map((x) => [x, langName(x)]))),
        text('closing', { rows: 2, placeholder: t('prefs.closing_example') }))),
    paperPreview(() => 'invoice'))]
  },
  numbers() {
    return prefPart(t('prefs.numbers'), h('table', { class: 'pref-table' }, h('thead', {}, h('tr', {}, ['doc', 'prefix', 'next', 'example'].map((x) => h('th', { scope: 'col' }, t(`prefs.${x}`))))),
      h('tbody', {}, [...KINDS_PRINTED, 'payment'].map((k) => {
        const n = S.settings.numbers[k]
        const now = { ...n }
        const example = h('span', { class: 'sub' })
        const show = () => { example.textContent = now.prefix + String(now.next).padStart(4, '0') }
        show()
        return h('tr', {}, h('th', { scope: 'row' }, t(`kind.${k}`)),
          h('td', {}, prefText(`numbers.${k}.prefix`, { 'aria-label': `${t(`kind.${k}`)} ${t('prefs.prefix')}`, onkeyup: (e) => { now.prefix = e.target.value; show() } }), h('p', { class: 'bad pref-bad', role: 'alert' })),
          h('td', {}, h('input', { type: 'number', min: 1, value: n.next, class: 'num', 'data-path': `numbers.${k}.next`, 'aria-label': `${t(`kind.${k}`)} ${t('prefs.next')}`, oninput: (e) => { now.next = Number(e.target.value) || 1; show() }, onchange: (e) => setPref(`numbers.${k}.next`, Number(e.target.value), true) }), h('p', { class: 'bad pref-bad', role: 'alert' })),
          h('td', {}, example))
      }))))
  },
  tax() {
    const { currency, discount } = S.settings
    const names = new Intl.DisplayNames([lang], { type: 'currency' })
    const again = () => drawPref('tax')
    // Kept in the smallest unit: 100 of it is one dollar.
    const one = 10 ** currency.digits
    const steps = [0, ...[1, 10, 100, 1000].map((n) => n * one)].filter((n) => n !== 1)
    const to = S.settings.round.to
    return [
      prefPart(t('prefs.taxes'), prefList('tax', S.taxes, { rate: true }),
        prefLine(t('prefs.tax_mode'), prefPick('tax.mode', [['exclusive', t('prefs.exclusive')], ['inclusive', t('prefs.inclusive')]])),
        prefLine(t('prefs.tax_rounding'), prefPick('tax.rounding', ['half', 'down', 'up'].map((x) => [x, t(`prefs.rounding_${x}`)])))),
      prefPart(t('prefs.currency'), prefLine(t('prefs.currency'), prefPick('currency.code', S.currencies.map((x) => [x, `${x} · ${names.of(x)}`]), { disabled: currency.locked, then: again }), { hint: currency.locked && t(currency.why ?? 'prefs.currency_used') })),
      prefPart(t('prefs.discount'), prefLine(t('prefs.discount_place'), prefPick('discount.place', ['none', 'line', 'doc'].map((x) => [x, t(`prefs.discount_${x}`)]), { then: again })),
        discount.place === 'doc' && prefLine(t('prefs.discount_when'), prefPick('discount.when', ['before', 'after'].map((x) => [x, t(`prefs.discount_${x}`)])))),
      prefPart(t('prefs.round'), prefLine(t('prefs.round_to'), h('div', { class: 'row' },
        select([...steps.map((x) => [x, x ? t('prefs.round_step', { n: x / one }) : t('prefs.round_none')]), ['own', t('prefs.round_own')]], steps.includes(to) && !PREF.ownRound ? to : 'own', (x) => { PREF.ownRound = x === 'own'; if (x === 'own') return again(); setPref('round.to', Number(x), true).then(again) }, { 'data-path': 'round.to' }),
        (PREF.ownRound || !steps.includes(to)) && h('input', { type: 'number', min: 1 / one, step: 'any', value: to ? to / one : '', class: 'num short', 'aria-label': t('prefs.round_own'), onchange: (e) => { const n = Math.round(Number(e.target.value) * one); if (n > 0) setPref('round.to', n, true) } })))),
    ]
  },
  columns() {
    const key = `columns_${PREF.columns}`
    const cols = S.settings[key].map((c) => ({ ...c }))
    const save = (now) => setPref(key, cols, now)
    return h('div', { class: 'pref-two' }, prefPart(t('prefs.columns'),
      h('div', {}, seg([['delivery', t('kind.delivery')], ['packing', t('prefs.packing')]], PREF.columns, async (x) => { await sendPrefs(); PREF.columns = x; drawPref('columns') }, t('prefs.columns'))),
      h('ul', { class: 'pref-cols', 'data-path': key }, cols.map((c) => { const name = t(`prefs.col.${c.key}`)
        return h('li', { class: 'row' }, h('label', { class: 'check gap' }, h('input', { type: 'checkbox', checked: c.on, disabled: c.fixed, onchange: (e) => { c.on = e.target.checked; save(true) } }), name, c.fixed && h('span', { class: 'sub' }, t('prefs.col_fixed'))),
          h('input', { value: c.name, placeholder: name, 'aria-label': t('prefs.col_name', { name }), autocomplete: 'off', oninput: (e) => { c.name = e.target.value; save() }, onchange: () => save(true) })) }))),
    paperPreview(() => PREF.columns))
  },
  mail() {
    const m = S.settings.mail
    const texts = ['quote', 'delivery', 'invoice', 'statement']
    return [prefPart(t('prefs.mail'), m.connected ? mailConnected(m) : mailForm()),
      prefPart(t('prefs.mail_texts'), h('div', {}, seg(texts.map((x) => [x, t(x === 'statement' ? 'prefs.statement' : `kind.${x}`)]), PREF.texts, async (x) => { await sendPrefs(); PREF.texts = x; drawPref('mail') }, t('prefs.mail_texts'))),
        prefLine(t('prefs.subject'), prefText(`mail_texts.${PREF.texts}.subject`), { long: true }), prefLine(t('prefs.body'), prefText(`mail_texts.${PREF.texts}.body`, { rows: 8 }), { long: true }),
        h('p', { class: 'sub pref-note' }, t('prefs.mail_words', { words: (PREF.texts === 'statement' ? ['customer', 'company', 'from', 'to', 'left'] : ['customer', 'company', 'number', 'total', 'left', 'date', 'due']).map((x) => `{${x}}`).join(' ') })))]
  },
  people() {
    return [prefPart(t('prefs.staff'), prefList('staff', S.staff, { suggest: (q) => suggestions('others.staff', q, 'prefs.from_hr', (r) => work(async () => { await call('others.take', { what: 'staff', id: r.id, name: r.name }); await refresh(); savedNow() })) })),
      prefPart(t('prefs.methods'), prefList('method', S.methods))]
  },
  fields() {
    return ['quote', 'delivery', 'invoice', 'customer', 'item'].map((kind) => {
      const rows = S.settings.fields[kind].map((x) => ({ ...x }))
      const printed = KINDS_PRINTED.includes(kind)
      const kept = rows.length
      if (PREF.blank === kind) rows.push({ name: '', need: false, print: printed })
      const save = async () => { if (PREF.blank === kind && rows.at(-1)?.name.trim()) PREF.blank = null; await setPref(`fields.${kind}`, rows.filter((x, n) => n < kept || x.name.trim()), true) }
      return prefPart(t(`prefs.fields_${kind}`), h('div', { class: 'stack', 'data-path': `fields.${kind}`, hidden: !rows.length }, rows.map((x, n) => h('div', { class: 'row wrap pref-row' },
        h('input', { value: x.name, 'aria-label': t('prefs.field_name'), placeholder: t('prefs.field_name'), autocomplete: 'off', oninput: (e) => { x.name = e.target.value }, onchange: save }),
        h('label', { class: 'check' }, h('input', { type: 'checkbox', checked: x.need, onchange: (e) => { x.need = e.target.checked; save() } }), t('prefs.field_need')),
        printed && h('label', { class: 'check' }, h('input', { type: 'checkbox', checked: x.print, onchange: (e) => { x.print = e.target.checked; save() } }), t('prefs.field_print')),
        icoBtn('trash', t('prefs.remove', { name: x.name }), async () => { const old = S.settings.fields[kind]; if (n >= kept) { PREF.blank = null; return drawPref('fields') } await setPref(`fields.${kind}`, old.filter((_, at) => at !== n), true); drawPref('fields'); say(t('prefs.removed', { name: x.name }), { act: [t('undo'), async () => { await setPref(`fields.${kind}`, old, true); drawPref('fields') }] }) })))),
      h('p', { class: 'bad pref-bad', role: 'alert' }),
      h('div', {}, btn([svg('plus'), t('prefs.field_add')], () => { PREF.blank = kind; drawPref('fields'); document.querySelector(`[data-path="fields.${kind}"] .pref-row:last-child input`).focus() }, 'small', { disabled: rows.length >= 3, title: rows.length >= 3 ? t('prefs.field_most') : null }), rows.length >= 3 && h('span', { class: 'sub' }, ' ' + t('prefs.field_most'))))
    })
  },
  defaults() {
    return KINDS_PRINTED.map((k) => prefPart(t(`kind.${k}`), ['notes', 'terms'].filter((x) => x in S.settings.defaults[k]).map((x) => prefLine(t(`prefs.${x}`), prefText(`defaults.${k}.${x}`, { rows: 3 }), { long: true }))))
  },
}
const mailConnected = (m) => [
  h('p', {}, h('b', {}, m.address), h('span', { class: 'sub' }, ` ${m.host}:${m.port}`)),
  prefLine(t('prefs.mail_name'), prefText('mail.name')),
  h('div', { class: 'row' }, btn(t('prefs.mail_test'), (e) => work(async () => { await call('mail.test'); say(t('prefs.mail_fine')) }, e.currentTarget), 'small'),
    btn(t('prefs.mail_off'), async () => { if (await confirmAsk(t('prefs.mail_off_title'), t('prefs.mail_off_body'), t('prefs.mail_off'), true)) await work(async () => { await call('mail.disconnect'); await refresh() }) }, 'small danger')),
]
function mailForm() {
  const v = (PREF.mail ??= { address: '', name: '', password: '', host: '', port: 465 })
  const why = h('p', { class: 'bad', role: 'alert' })
  const host = h('input', { value: v.host, autocomplete: 'off', placeholder: 'smtp.example.com', oninput: (e) => { v.host = e.target.value; v.own = true } })
  const known = () => { const h_ = MAIL_HOSTS[v.address.split('@')[1]?.trim().toLowerCase()]; if (h_ && !v.own) { v.host = h_; host.value = h_ } }
  return h('div', {},
    field(t('prefs.mail_address'), h('input', { type: 'email', value: v.address, autocomplete: 'off', oninput: (e) => { v.address = e.target.value; known() } }), { need: true, name: 'mail_address' }),
    field(t('prefs.password'), h('input', { type: 'password', value: v.password, autocomplete: 'new-password', 'data-tting-private': true, oninput: (e) => { v.password = e.target.value } }), { need: true, name: 'mail_password', hint: t('prefs.password_hint') }),
    field(t('prefs.host'), h('div', { class: 'row' }, host, h('input', { type: 'number', value: v.port, min: 1, max: 65535, class: 'num port', 'aria-label': t('prefs.port'), 'data-field': 'mail_port', oninput: (e) => { v.port = Number(e.target.value) } })), { need: true, name: 'mail_host' }),
    field(t('prefs.mail_name'), h('input', { value: v.name, autocomplete: 'off', oninput: (e) => { v.name = e.target.value } }), { name: 'mail_name' }),
    h('div', { class: 'field' }, h('span'), h('div', { class: 'stack' }, h('div', {}, btn(t('prefs.mail_connect'), (e) => {
      why.textContent = !v.address.trim() || !v.password || !v.host.trim() ? t('prefs.mail_missing') : ''
      if (why.textContent) return
      return work(async () => {
        try { await call('mail.connect', { address: v.address.trim(), name: v.name, password: v.password, host: v.host.trim(), port: v.port }) } catch (x) { why.textContent = errorText(x); return }
        PREF.mail = null
        await refresh()
        say(t('prefs.mail_on'))
      }, e.currentTarget)
    }, 'fill', { id: 'mail-connect' })), why, h('p', { class: 'sub' }, t('prefs.mail_note')))))
}

function drawPref(name) {
  PREF.preview = null
  const box = byId('prefs-body')
  if (!box) return
  drawAround(() => box.replaceChildren(...[PREF_PARTS[name]()].flat(Infinity).filter(Boolean)))
  PREF.preview?.()
}
SCREENS.settings = {
  draw(_, box) {
    const at = partAt()
    Object.assign(PREF, { ownRound: false, mail: null, blank: null })
    const small = innerWidth <= 760
    box.replaceChildren(h('div', { class: 'page-head under' }, h('h1', {}, t('nav.settings')), small && select(PREFS.map((x) => [x, t(`prefs.part.${x}`)]), at, (x) => go(`settings/${x}`), { class: 'short', 'aria-label': t('nav.settings') }), h('span', { class: 'sub gap', id: 'prefs-saved', role: 'status' }), !small && btn(t('keys.title'), () => openShortcuts(), 'small quiet')),
      h('div', { class: 'prefs' }, !small && h('nav', { class: 'pref-nav', 'aria-label': t('nav.settings') }, PREFS.map((x) => h('button', { class: 'side-item', type: 'button', 'aria-current': x === at ? 'page' : null, onclick: () => go(`settings/${x}`) }, h('span', {}, t(`prefs.part.${x}`))))),
        h('div', { class: 'scroll pad', id: 'prefs-body' })))
    drawPref(at)
  },
  holds() { sendPrefs(); return !!PREF.mail?.password },
  reload: () => { if (!Object.keys(PREF.waiting).length) return () => drawPref(partAt()) },
}

// ---------- files going out ----------
/** `list` is what the list shows now, or with `ids` what is picked in it, `params` what a report shows. */
function openExport({ what, list, params }) {
  const dated = ['quote', 'delivery', 'invoice', 'payment'].includes(what)
  const narrowed = list && (list.ids || list.q || (list.view ?? 'all') !== 'all' || Object.values(list.filter ?? {}).some((x) => (Array.isArray(x) ? x.length : x)))
  const v = { scope: narrowed ? 'view' : 'all', format: 'xlsx', ...inPeriod('month') }
  const body = h('div', { class: 'stack', style: 'gap:16px' })
  const scopes = [['all', t('exports.all')], dated && ['range', t('exports.range')], list && ['view', list.ids ? t('exports.picked', { n: list.ids.length }) : t('exports.view')]].filter(Boolean)
  const paint = () => body.replaceChildren(...[
    scopes.length > 1 && h('fieldset', { class: 'choices' }, h('legend', {}, t('exports.scope')), scopes.map(([x, text]) => h('label', { class: 'check' }, h('input', { type: 'radio', name: 'scope', checked: v.scope === x, onchange: () => { v.scope = x; paint() } }), text))),
    v.scope === 'range' && periodPicker(v, paint),
    h('div', { class: 'stack' }, h('span', {}, t('exports.format')), h('div', {}, seg([['xlsx', t('exports.xlsx')], ['csv', t('exports.csv')]], v.format, (x) => { v.format = x; paint() }, t('exports.format')))),
  ].filter(Boolean))
  paint()
  const me = openDialog(t('exports.title', { what: t(`exports.what.${what}`) }), body, [btn(t('exports.go'), (e) => work(async () => {
    const { files } = await call('export', { what, scope: v.scope, format: v.format, ...(v.scope === 'range' && { from: v.from, to: v.to }), ...(v.scope === 'view' && { list }), params })
    me.close()
    await saveFiles(files)
  }, e.currentTarget), 'fill', { id: 'dialog-save' })], { width: 460 })
}

// ---------- files coming in ----------
const TABLE_FILES = '.csv,.tsv,.xls,.xlsx'
/** A file, which column is what, what will come of it, and then the rows are added. */
function openImport(what) {
  const v = { step: 'file', map: {}, by: 'name' }
  const body = h('div', { class: 'stack', style: 'gap:14px' }), foot = h('div', { class: 'row', style: 'width:100%' })
  const open = async ([f]) => { Object.assign(v, { name: f.name, error: null }); try { const got = await call('import.open', { upload: f.upload, what }); Object.assign(v, { got, step: 'map', map: { ...got.map } }) } catch (e) { v.error = errorText(e) } paint() }
  const input = filePicker(TABLE_FILES, open, { label: t('imports.pick') })
  const title = (key) => t(`imports.f.${key}`)
  const missing = () => v.got.fields.filter((f) => f.need && !Object.values(v.map).includes(f.key))
  const steps = () => h('ol', { class: 'steps' }, ['file', 'map', 'check'].map((x) => h('li', { 'aria-current': v.step === x ? 'step' : null }, t(`imports.step_${x}`))))
  const wrong = () => v.error && h('p', { class: 'bad', role: 'alert' }, v.error)
  const templates = () => work(async () => { const { files } = await call('import.template', { what, format: 'xlsx' }); await saveFiles(files) })
  const guess = (e) => work(async () => {
    const { map } = await call('import.guess', { token: v.got.token })
    // Only the columns nobody has matched are asked about.
    const taken = new Set(Object.values(v.map))
    let n = 0
    for (const [col, key] of Object.entries(map)) if (!v.map[col] && key && !taken.has(key)) { v.map[col] = key; taken.add(key); v.guessed = [...(v.guessed ?? []), Number(col)]; n++ }
    v.said = n ? t('imports.guessed', { n }) : t('imports.guessed_none')
    paint()
  }, e.currentTarget)
  const check = (e) => work(async () => { v.checked = await call('import.check', { token: v.got.token, map: v.map }); v.step = 'check'; paint() }, e.currentTarget)
  const run = (e) => work(async () => {
    const out = await call('import.run', { token: v.got.token, map: v.map })
    me.close()
    await refresh()
    sayDone(t('imports.done', { n: out.added }), out.undo)
  }, e.currentTarget)
  const parts = {
    file: () => [[h('button', { class: 'dropzone', type: 'button', onclick: () => input.click() }, svg('up', 24), h('b', {}, t('imports.pick')), h('span', { class: 'sub' }, t('imports.kinds'))), input, wrong()],
      [btn([svg('pdf'), t('imports.template')], templates, 'quiet')]],
    map: () => {
      const left = v.got.headers.filter((_, n) => !v.map[n]).length
      return [[h('p', {}, h('b', {}, v.name), h('span', { class: 'sub' }, ' ' + t('imports.rows', { n: v.got.count }))),
        missing().length > 0 && h('p', { class: 'notice' }, t('imports.missing', { names: missing().map((f) => title(f.key)).join(', ') })),
        v.said && h('p', { class: 'sub', role: 'status' }, v.said), wrong(),
        h('div', { class: 'wide' }, h('table', { class: 'sheet plain map-table' }, h('thead', {}, h('tr', {}, h('th', { scope: 'col' }, t('imports.column')), h('th', { scope: 'col' }, t('imports.first_rows')), h('th', { scope: 'col' }, t('imports.becomes')))),
          h('tbody', {}, v.got.headers.map((head, n) => h('tr', { class: v.map[n] ? '' : 'unmatched' }, h('td', {}, h('b', { class: 'two' }, head || t('imports.no_name', { n: n + 1 }))), h('td', { class: 'sub' }, h('span', { class: 'two' }, v.got.sample.map((r) => r[n]).filter(Boolean).slice(0, 3).join(', '))),
            h('td', {}, select([['', t('imports.skip_column')], ...v.got.fields.map((f) => [f.key, title(f.key)])], v.map[n] ?? '', (x) => { for (const k in v.map) if (v.map[k] === x) delete v.map[k]; if (x) v.map[n] = x; else delete v.map[n]; paint() }, { class: v.guessed?.includes(n) && v.map[n] ? 'from-ai' : '', 'aria-label': t('imports.becomes_of', { name: head }) })))))))],
      [btn(t('imports.next'), check, 'fill', { id: 'dialog-save', disabled: missing().length > 0 }), left > 0 && btn([svg('text'), t('imports.guess')], guess), left > 0 && h('span', { class: 'sub gap' }, t('imports.ai_note')), !left && h('span', { class: 'gap' }), btn(t('imports.other_file'), () => { v.step = 'file'; v.said = null; paint() }, 'quiet')]]
    },
    check: () => {
      const { ready, skipped, unused, sample } = v.checked
      const cols = v.got.fields.filter((f) => Object.values(v.map).includes(f.key))
      return [[h('p', { class: 'row wrap', style: 'gap:16px' }, h('b', {}, t('imports.ready', { n: ready })), skipped.length > 0 && h('b', { class: 'late' }, t('imports.skipped', { n: skipped.length }))), wrong(),
        sample.length > 0 && h('div', { class: 'wide' }, h('table', { class: 'sheet plain', style: `--least:${cols.length * 110}px` }, h('thead', {}, h('tr', {}, cols.map((f) => h('th', { scope: 'col' }, title(f.key))))), h('tbody', {}, sample.map((r) => h('tr', {}, cols.map((f, n) => h('td', {}, h('span', { class: 'two' }, (Array.isArray(r) ? r[n] : r[f.key]) ?? '')))))))),
        skipped.length > 0 && fold(t('imports.why_skipped'), skipped.length, () => h('ul', { class: 'plain-rows' }, skipped.slice(0, 200).map((x) => h('li', {}, h('span', {}, t('imports.line', { n: x.line })), h('span', { class: 'sub' }, t(x.key, x.vars))))), true),
        unused.length > 0 && h('p', { class: 'sub' }, t('imports.unused', { names: unused.join(', ') }))],
      [btn(t('imports.go', { n: ready }), run, 'fill', { id: 'dialog-save', disabled: !ready }), btn(t('imports.back'), () => { v.step = 'map'; paint() })]]
    },
  }
  const paint = () => {
    const [content, buttons] = parts[v.step]()
    drawAround(() => { body.replaceChildren(steps(), ...content.filter(Boolean)); foot.replaceChildren(...buttons.filter(Boolean)) })
    U.ondrop = v.step === 'file' ? open : null
  }
  paint()
  const me = openDialog(t('imports.title', { what: t(`exports.what.${what}`) }), body, foot, { width: 720, onclose: () => { U.ondrop = null } })
}

// ---------- keys ----------
const KEY_GROUPS = [
  ['go', [['Shift 1', 'nav.home'], ['Shift E', 'nav.quotes'], ['Shift D', 'nav.deliveries'], ['Shift I', 'nav.invoices'], ['Shift R', 'nav.payments'], ['Shift 4', 'nav.customers'], ['Shift 2', 'nav.items'], ['Shift 6', 'nav.reports']]],
  ['make', [['N', 'keys.new_here'], ['C E', 'new.quotes'], ['C D', 'new.deliveries'], ['C I', 'new.invoices'], ['C 4', 'new.customers']]],
  ['work', [['/', 'find.label'], ['Alt /', 'keys.search'], ['Alt M', 'keys.mail'], ['Alt P', 'reports_ui.pdf'], ['Alt I', 'imports.open'], ['Alt E', 'exports.open'], ['Alt A', 'people.pick_all'], ['Mod S', 'save'], ['Shift /', 'keys.title']]],
]
function openShortcuts() {
  const mac = /mac/i.test(navigator.platform)
  const name = (k) => ({ Mod: mac ? '⌘' : 'Ctrl', Alt: mac ? '⌥' : 'Alt', Shift: mac ? '⇧' : 'Shift' })[k] ?? k
  openDialog(t('keys.title'), h('div', { class: 'key-groups' }, KEY_GROUPS.map(([g, rows]) => h('section', {}, h('h3', {}, t(`keys.${g}`)), h('dl', {}, rows.map(([keys, text]) => h('div', {}, h('dt', {}, t(text)), h('dd', {}, keys.split(' ').map((k) => h('kbd', {}, name(k)))))))))), null, { width: 680 })
}
