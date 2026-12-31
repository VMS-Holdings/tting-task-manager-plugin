// Settings, and the two windows the form shares with them: how documents are numbered and a tax.
const SETUP_TABS = ['me', 'look', 'tax', 'number', 'defaults', 'notify', 'sample']
const COLORS = { black: '#2b303c', orange: '#c9571a', blue: '#2a5fc7', green: '#1f7a52', red: '#b3282d' }
let setupTab = 'me'

/** The fields of `now` that are not as they were. */
const differs = (now, was) => Object.fromEntries(Object.entries(now).filter(([k, v]) => JSON.stringify(v) !== JSON.stringify(was[k])))
/** Saves only the part that changed. `rev`: of the settings the person was looking at. Gives what is kept now, or null when it was not saved. */
async function saveSettings(part, { set = null, force = false, rev = S.settings.rev } = {}) {
  let out
  try { out = await call('settings.save', { settings: { ...part, rev }, ...(force ? { force } : {}) }) } catch (e) { sayError(e); return null }
  if (out.ok) { S.settings = out.settings; return out.settings }
  if (out.problems) {
    if (set) set.show(out.problems); else say(problemTexts(out.problems).map((p) => p.text).join(' '), { error: true, ms: 6000 })
    return null
  }
  const what = await askConflict(out.conflict)
  if (what === 'mine') return saveSettings(part, { set, force: true })
  if (what === 'load') { leaveGuard = null; await changed() }
  return null
}

// ---------- shared windows ----------
/** How the next document is numbered. Gives the settings when they were saved. */
function numberDialog(kind) {
  const { rev } = S.settings, n = { ...S.settings.numbers[kind] }, set = fieldSet('number'), { field, el } = set
  const sample = h('p', { class: 'next-number' })
  const paint = () => { parts.hidden = !n.auto; sample.replaceChildren(t('setup.next_is'), ' ', h('b', { class: 'num' }, n.prefix + n.next)) }
  const way = (auto, text, help) => h('label', { class: 'check tall' }, h('input', { type: 'radio', name: 'number-way', checked: n.auto === auto, onchange: () => { n.auto = auto; paint() } }), h('span', {}, h('b', {}, text), h('small', { class: 'dim' }, help)))
  const parts = h('div', { class: 'number-parts' },
    field('prefix', t('setup.prefix'), h('input', { type: 'text', value: n.prefix, maxlength: 10, autocomplete: 'off', oninput: (e) => { n.prefix = e.target.value; paint() } })),
    field('next', t('setup.next'), h('input', { type: 'text', inputmode: 'numeric', value: n.next, maxlength: 18, autocomplete: 'off', oninput: (e) => { n.next = e.target.value.trim(); paint() } })), sample)
  paint()
  return dialog({
    title: t(`setup.number_${kind}`), width: 480,
    body: h('div', { class: 'stack' }, way(true, t('setup.auto'), t('setup.auto_help')), parts, way(false, t('setup.by_hand'), t('setup.by_hand_help'))),
    buttons: [{
      label: t('act.save'),
      run: async () => {
        if (n.auto && !/^\d+$/.test(n.next)) { set.mark('next', t('setup.next_digits')); el.next.focus(); return false }
        return (await saveSettings({ numbers: { [kind]: n.auto ? n : { auto: false } } }, { set, rev })) ?? false
      },
    }, { label: t('act.cancel') }],
  })
}

/** One tax, or several under one name. Gives what was saved, null when it was deleted, or undefined. */
async function taxDialog(tax = null, group = !!tax?.parts.length) {
  const x = { id: null, rev: 0, name: '', rate: '', parts: [], ...tax }, set = fieldSet('tax'), { field, el } = set
  const single = S.taxes.filter((y) => !y.parts.length && y.id !== x.id), chosen = new Set(x.parts)
  let bad = false
  const sum = h('p', { class: 'dim' })
  const paint = () => {
    one.hidden = group
    many.hidden = !group
    sum.textContent = chosen.size ? t('setup.group_sum', { rate: plain(addUp(single.filter((y) => chosen.has(y.id)).map((y) => y.rate))) }) : ''
  }
  const way = (v, text) => h('label', { class: 'check' }, h('input', { type: 'radio', name: 'tax-way', checked: group === v, onchange: () => { group = v; paint() } }), text)
  const one = field('rate', t('setup.tax_rate'), numInput(t('setup.tax_rate'), x.rate, (v) => { x.rate = v }, { empty: !tax, placeholder: '10', wrong: (on) => { bad = on; on ? set.mark('rate', t('bad.number')) : set.clear('rate') } }))
  const picks = h('div', { class: 'tax-picks' }, single.map((y) => h('label', { class: 'check', 'data-id': y.id }, h('input', { type: 'checkbox', checked: chosen.has(y.id), onchange: (e) => { if (e.target.checked) chosen.add(y.id); else chosen.delete(y.id); set.clear('parts'); paint() } }), taxLabel(y))))
  const many = field('parts', t('setup.tax_parts'), picks)
  many.append(sum)
  paint()
  const remove = async () => {
    if (!(await confirmAsk(t('setup.tax_delete', { name: x.name }), t('setup.tax_delete_body'), t('act.clear'), true))) return false
    const ok = await attempt(async () => { await call('tax.delete', { id: x.id }); return true })
    return ok ? { gone: true } : false
  }
  const out = await dialog({
    title: tax ? t('setup.tax_edit') : t('new.tax'), width: 440,
    body: h('div', { class: 'stack' }, !tax && single.length > 1 && h('div', { class: 'radios', role: 'radiogroup' }, way(false, t('setup.tax_one')), way(true, t('setup.tax_many'))),
      field('name', t('setup.tax_name'), h('input', { type: 'text', value: x.name, maxlength: 60, autocomplete: 'off', autofocus: true, placeholder: t('setup.tax_name_hint') }), { req: true }), one, many),
    buttons: [{
      label: t('act.save'),
      run: () => (bad && !group ? (el.rate.focus(), false) : saveWindow('tax.save', 'tax', { ...x, name: el.name.value.trim(), rate: group ? addUp(single.filter((y) => chosen.has(y.id)).map((y) => y.rate)) : x.rate || '0', parts: group ? [...chosen] : [] }, set)),
    }, { label: t('act.cancel') }, tax && { label: t('act.clear'), cls: 'bare push neg', id: 'tax-delete', run: remove }].filter(Boolean),
  })
  if (!out || (!out.id && !out.gone && !out.reload)) return undefined
  await changed()
  if (out.reload) return taxDialog(out.reload)
  return out.gone ? null : S.taxes.find((y) => y.id === out.id)
}

// ---------- the screen ----------
screens.setup = (route, root) => {
  if (SETUP_TABS.includes(route.tab)) setupTab = route.tab
  const box = h('div', { class: 'setup-body' })
  const tabs = h('div', { class: 'tabs', role: 'tablist' }, SETUP_TABS.map((k) => h('button', { type: 'button', role: 'tab', 'data-tab': k, onclick: () => open(k) }, t(`setup.tab_${k}`))))
  const fill = () => {
    for (const b of tabs.children) b.setAttribute('aria-selected', String(b.dataset.tab === setupTab))
    tabs.querySelector('[aria-selected=true]').scrollIntoView({ block: 'nearest', inline: 'nearest' })
    leaveGuard = null
    box.replaceChildren(SETUP[setupTab](fill))
    mark()
  }
  const open = async (k) => {
    if (leaveGuard && !(await leaveGuard())) return
    setupTab = k
    fill()
    box.scrollTop = 0
  }
  // Words being written stay when something else changed.
  root.refresh = () => () => { if (leaveGuard?.dirty?.()) return; TYPED.field = null; fill() }
  root.move = (r) => { if (r.at !== 'setup') return false; if (SETUP_TABS.includes(r.tab)) open(r.tab); return true }
  root.replaceChildren(h('div', { class: 'head' }, h('h1', {}, t('nav.setup'))), tabs, box)
  fill()
}

/** A page of settings kept by one button, which wakes up when something is different. */
function kept(read, save, content) {
  const start = JSON.stringify(read()), bar = h('div', { class: 'foot' }), dirty = () => JSON.stringify(read()) !== start
  const store = btn(t('act.save'), async () => { store.disabled = true; if (await save()) { leaveGuard = null; await changed(); say(t('say.saved')) } else store.disabled = false }, 'pri', { id: 'setup-save', disabled: true })
  const back = btn(t('act.undo'), () => { leaveGuard = null; changed() }, 'bare', { disabled: true })
  bar.append(store, back)
  const page = h('div', { class: 'setup-page' }, h('div', { class: 'setup-in' }, content), bar)
  const look = () => { store.disabled = back.disabled = !dirty() }
  for (const type of ['input', 'change']) page.addEventListener(type, look)
  page.look = look
  leaveGuard = async () => !dirty() || confirmAsk(t('ask.leave'), t('ask.leave_body'), t('act.leave'), true)
  leaveGuard.dirty = dirty
  return page
}

/** The paper beside the settings, drawn again a moment after each change; a late older one is dropped. */
function preview() {
  const box = h('aside', { class: 'preview', 'aria-label': t('setup.preview') }, grayLines(5))
  let timer, turn = 0
  box.show = (look, me, wait = 250) => {
    clearTimeout(timer)
    timer = setTimeout(async () => {
      const mine = ++turn
      try {
        const { pages, logo } = await call('doc.paper', { look, me, sample: true })
        if (mine === turn) box.replaceChildren(paperView(pages.map((p) => ({ ...p, me_box: null })), logo))
      } catch (e) { if (mine === turn) box.replaceChildren(h('p', { class: 'dim' }, errorText(e))) }
    }, wait)
  }
  return box
}

const SETUP = {
  me() {
    const { rev, me: was, currency: used } = S.settings, me = { ...was }, set = fieldSet('me'), { field } = set, paper = preview()
    let currency = S.settings.currency
    const show = (wait) => paper.show(S.settings.look, me, wait)
    const text = (k, max) => h('input', { type: 'text', value: me[k], maxlength: max, autocomplete: 'off', oninput: (e) => { me[k] = e.target.value; show() } })
    const area = (k, max) => h('textarea', { rows: 2, value: me[k], maxlength: max, oninput: (e) => { me[k] = e.target.value; show() } })
    const logo = h('div', { class: 'logo-box' }), pick = h('input', { type: 'file', accept: 'image/png,image/jpeg', hidden: true, onchange: (e) => { take(e.target.files[0]); e.target.value = '' } })
    const take = async (file) => {
      if (!file) return
      if (!/^image\/(png|jpeg)$/.test(file.type) || file.size > 1024 * 1024) return say(t('error.logo_big'), { error: true })
      const { b64 } = await readFile(file)
      me.logo = `data:${file.type};base64,${b64}`
      drawLogo()
    }
    const drawLogo = () => {
      logo.replaceChildren(...[me.logo ? h('img', { src: me.logo, alt: t('setup.logo') }) : h('span', { class: 'dim' }, t('setup.logo_help')),
        h('div', { class: 'bar' }, btn(t(me.logo ? 'setup.logo_change' : 'setup.logo_pick'), () => pick.click(), 'sm', { id: 'logo-pick' }), me.logo && btn(t('act.clear'), () => { me.logo = ''; drawLogo() }, 'sm bare')), pick].filter(Boolean))
      page?.look()
      show()
    }
    const over = (on) => (e) => { e.preventDefault(); logo.classList.toggle('over', on) }
    logo.addEventListener('dragover', over(true))
    logo.addEventListener('dragleave', over(false))
    logo.addEventListener('drop', (e) => { over(false)(e); take(e.dataTransfer.files[0]) })
    let page = null
    page = kept(() => [me, currency], () => saveSettings({ me: differs(me, was), ...(currency !== used && { currency }) }, { set, rev }), h('div', { class: 'with-preview' },
      h('div', { class: 'fields' },
        h('div', { class: 'field wide' }, h('span', { class: 'name' }, t('setup.logo')), logo),
        field('company', t('contact.company'), text('company', 100)), field('name', t('setup.my_name'), text('name', 100)),
        field('address', t('setup.address'), area('address', 300), { wide: true }),
        field('email', t('col.email'), text('email', 200)), field('phone', t('col.phone'), text('phone', 60)),
        field('biz_no', t('setup.biz_no'), text('biz_no', 60)), field('currency', t('setup.currency'), select(currency, currencies().map((c) => [c, currencyName(c)]), (v) => { currency = v }), { help: t('setup.currency_help') }),
        field('bank', t('setup.bank'), area('bank', 300), { wide: true, help: t('setup.bank_help') })), paper))
    drawLogo()
    show(0)
    return page
  },

  look(redraw) {
    const look = { ...S.settings.look }, paper = preview()
    const put = async (part, id) => { Object.assign(look, part); paper.show(look, S.settings.me, 0); if (await saveSettings({ look: part })) { redraw(); byId(id)?.focus() } }
    const art = (style) => { const s = h('span', { class: `art ${style}`, 'aria-hidden': 'true', style: `--c:${COLORS[look.color]}` }, h('i'), h('i'), h('i'), h('i')); return s }
    paper.show(look, S.settings.me, 0)
    return h('div', { class: 'setup-page' }, h('div', { class: 'setup-in' }, h('div', { class: 'with-preview' },
      h('div', { class: 'stack looks' },
        h('h2', {}, t('setup.style')),
        h('div', { class: 'styles', role: 'radiogroup', 'aria-label': t('setup.style') }, ['basic', 'table', 'compact'].map((v) => h('button', { type: 'button', role: 'radio', 'aria-checked': String(look.style === v), id: `style-${v}`, onclick: () => put({ style: v }, `style-${v}`) }, art(v), h('b', {}, t(`setup.style_${v}`)), h('small', {}, t(`setup.style_${v}_help`))))),
        h('h2', {}, t('setup.color')),
        h('div', { class: 'colors', role: 'radiogroup', 'aria-label': t('setup.color') }, Object.keys(COLORS).map((v) => h('button', { type: 'button', role: 'radio', 'aria-checked': String(look.color === v), id: `color-${v}`, onclick: () => put({ color: v }, `color-${v}`) }, h('i', { style: `background:${COLORS[v]}` }, look.color === v && svg('check', 14)), h('span', {}, t(`setup.color_${v}`))))),
        h('p', { class: 'dim' }, t('setup.look_note'))), paper)))
  },

  tax() {
    const one = S.taxes.filter((x) => !x.parts.length), many = S.taxes.filter((x) => x.parts.length)
    const line = (x) => h('tr', { class: 'press', 'data-tax': x.id, 'data-id': x.id, onclick: () => taxDialog(x) }, h('td', {}, h('button', { class: 'link', type: 'button' }, h('span', { class: 'cut' }, x.name)), x.parts.length > 0 && h('small', { class: 'dim cut' }, x.parts.map((id) => S.taxes.find((y) => y.id === id)).filter(Boolean).map(taxLabel).join(' + '))), h('td', { class: 'r num' }, `${plain(x.rate)}%`))
    return h('div', { class: 'setup-page' }, h('div', { class: 'setup-in narrow' },
      h('div', { class: 'bar' }, h('p', { class: 'dim gap' }, t('setup.tax_note')), one.length > 1 && btn(t('setup.tax_group'), () => taxDialog(null, true), '', { id: 'new-group' }), btn([svg('plus', 14), t('new.tax')], () => taxDialog(), 'pri', { id: 'new-tax' })),
      S.taxes.length ? h('div', { class: 'box' }, h('table', { class: 'grid' }, h('thead', {}, h('tr', {}, h('th', {}, t('setup.tax_name')), h('th', { class: 'r' }, t('setup.tax_rate')))), h('tbody', {}, [...one, ...many].map(line)))) : h('div', { class: 'empty' }, h('p', {}, t('setup.tax_empty')))))
  },

  number(redraw) {
    const line = (kind) => { const n = S.settings.numbers[kind]; return h('div', { class: 'set-row' }, svg(kind, 18), h('div', { class: 'gap' }, h('b', {}, t(`nav.${kind}`)), h('p', { class: 'dim num' }, n.auto ? `${t('setup.next_is')} ${n.prefix}${n.next}` : t('setup.by_hand'))), btn(t('setup.change'), async () => { if (await numberDialog(kind)) { redraw(); say(t('say.saved')) } }, '', { id: `number-${kind}` })) }
    return h('div', { class: 'setup-page' }, h('div', { class: 'setup-in narrow' }, h('p', { class: 'dim' }, t('setup.number_note')), h('div', { class: 'box set-rows' }, line('quote'), line('invoice'))))
  },

  defaults() {
    const { rev, defaults: was, ...set_ } = S.settings, d = { ...was }, rest = { mail: S.settings.mail, ask_draft_payment: S.settings.ask_draft_payment }, set = fieldSet('defaults'), { field } = set
    const area = (k) => h('textarea', { rows: 3, value: d[k], maxlength: 2000, oninput: (e) => { d[k] = e.target.value } })
    const when_ = (v, text, help) => h('label', { class: 'check tall' }, h('input', { type: 'radio', name: 'disc-when', checked: d.disc_after_tax === v, onchange: () => { d.disc_after_tax = v } }), h('span', {}, text, h('small', { class: 'dim' }, help)))
    return kept(() => [d, rest], () => saveSettings({ defaults: differs(d, was), ...differs(rest, set_) }, { set, rev }), h('div', { class: 'fields narrow' },
      field('terms', t('terms.label'), select(d.terms, TERMS.filter((x) => x !== 'custom').map((x) => [x, t(`terms.${x}`)]), (v) => { d.terms = v }), { help: t('setup.terms_help') }),
      field('round_to', t('setup.round'), select(String(d.round_to), [0, 1, 10, 100, 1000].map((n) => [String(n), n ? t('setup.round_to', { n }) : t('setup.round_off')]), (v) => { d.round_to = Number(v) }), { help: t('setup.round_help') }),
      field('note_quote', t('setup.note_quote'), area('note_quote')), field('note_invoice', t('setup.note_invoice'), area('note_invoice')),
      field('conditions_quote', t('setup.conditions_quote'), area('conditions_quote')), field('conditions_invoice', t('setup.conditions_invoice'), area('conditions_invoice')),
      h('div', { class: 'field wide', role: 'radiogroup', 'aria-label': t('setup.disc_when') }, h('span', { class: 'name' }, t('setup.disc_when')), when_(false, t('setup.disc_before'), t('setup.disc_before_help')), when_(true, t('setup.disc_after'), t('setup.disc_after_help'))),
      field('mail', t('setup.mail'), select(rest.mail, [['gmail', 'Gmail'], ['outlook', 'Outlook']], (v) => { rest.mail = v }), { help: t('setup.mail_help') }),
      h('div', { class: 'field' }, h('span', { class: 'name' }, t('new.payment')), h('label', { class: 'check tall' }, h('input', { type: 'checkbox', checked: rest.ask_draft_payment, onchange: (e) => { rest.ask_draft_payment = e.target.checked } }), h('span', {}, t('setup.ask_draft')))),
      h('p', { class: 'dim wide' }, t('setup.defaults_note'))))
  },

  notify(redraw) {
    return h('div', { class: 'setup-page' }, h('div', { class: 'setup-in narrow' }, h('div', { class: 'box set-rows' }, h('label', { class: 'set-row' }, svg('bell', 18), h('div', { class: 'gap' }, h('b', {}, t('setup.notify')), h('p', { class: 'dim' }, t('setup.notify_help'))),
      h('span', { class: 'sw' }, h('input', { type: 'checkbox', role: 'switch', id: 'notify', 'aria-label': t('setup.notify'), checked: S.settings.notify, onchange: async (e) => { await saveSettings({ notify: e.target.checked }); redraw(); byId('notify')?.focus() } })))))) },

  sample() {
    return h('div', { class: 'setup-page' }, h('div', { class: 'setup-in narrow' }, h('div', { class: 'box set-rows' }, h('div', { class: 'set-row' }, svg('box', 18), h('div', { class: 'gap' }, h('b', {}, t(S.sample ? 'sample.on' : 'setup.sample')), h('p', { class: 'dim' }, t(S.sample ? 'ask.sample_clear_body' : 'setup.sample_help'))),
      S.sample ? btn(t('sample.clear'), clearSample, '', { id: 'sample-clear' }) : btn(t('sample.load'), loadSample, 'pri', { id: 'sample-load' }))))) },
}
