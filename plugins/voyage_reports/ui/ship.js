// The settings of a ship, saved as each field is left, and the window for a new one.
const SHIP = {
  LANGS: ['en', 'ko', 'ja', 'zh-Hans', 'es', 'fr', 'pt-BR'], FUELS: ['HFO', 'LFO', 'MGO', 'LNG'],
  id: null, page: null,
  /** What could not be saved, by field: { text, error, clash }. One for each ship in `lefts`. */
  left: {}, lefts: {},
  /** What stood in a field when the person began to type in it: { v, n }. `mine`: what they saved last there. `saved` counts the saves. */
  from: {}, mine: {}, saved: 0,
  /** Where the cursor was in the form of the numbers. */
  caret: null,
}
const USUAL_NUMBER = '{company}-{ship}-{YYYYMM}-{0000}'
const DECIMAL = new Set(['pitch'])

SCREENS.ship = {
  async load({ ship }) { return call('ship.page', { ship }) },
  draw(page, args) {
    if (SHIP.id !== args.ship) Object.assign(SHIP, { id: args.ship, left: SHIP.lefts[args.ship] ??= {}, from: {}, mine: {}, caret: null })
    SHIP.page = page
    const { ship } = page
    const field = (key, props) => shipField(ship, key, props)
    const choice = (key, options) => h('div', { class: 'fld' }, h('label', { for: `ship-${key}` }, t(key === 'mail_lang' ? 'ship.mail_lang' : 'ship.template')),
      h('select', { class: 'f', id: `ship-${key}`, 'data-key': key, onchange: (e) => saveShip(key, key === 'template_id' ? (e.target.value ? Number(e.target.value) : null) : e.target.value) }, options.map(([value, text]) => h('option', { value, selected: value === (ship[key] ?? '') }, text))), shipTrouble(key))
    return h('div', { class: 'sub-screen' },
      h('header', { class: 'titlebar' }, icoBtn('back', t('c.back'), () => go(`ship/${ship.id}`), { id: 'back' }), h('h1', { title: ship.name }, t('ship.title', { ship: ship.name })), h('span', { class: 'gap' }), h('span', { class: 'note-text', id: 'ship-saved', role: 'status' })),
      h('div', { class: 'scroll' }, h('div', { class: 'column', id: 'ship-form' },
        h('section', { class: 'part' }, h('h2', {}, t('ship.group_ship')), h('div', { class: 'grid2' },
          field('name', { maxlength: 60, wide: true }), field('short', { maxlength: 8, hint: t('ship.short_hint') }), field('company', { maxlength: 8 }),
          field('imo', { maxlength: 7, inputmode: 'numeric' }), field('pitch', { inputmode: 'decimal', unit: t('unit.m'), hint: t('ship.pitch_hint') }),
          h('div', { class: 'wide' }, fuelChoice(ship)),
          ship.own && numberForm(ship),
          h('div', { class: 'wide' }, ownBox(ship.own, (on) => saveShip('own', on)), shipTrouble('own')))),
        h('section', { class: 'part' }, h('h2', {}, t('ship.group_mail')), h('div', { class: 'grid2' },
          field('mail_to', { maxlength: 400, wide: true, inputmode: 'email' }),
          choice('mail_lang', SHIP.LANGS.map((code) => [code, language(code)])),
          choice('template_id', [['', t('send.basic')], ...NOW.state.templates.map((x) => [x.id, x.name])]))),
        h('section', { class: 'part' }, h('h2', {}, t('ship.group_people')), h('div', { class: 'grid2' }, field('master', { maxlength: 60 }), field('chief', { maxlength: 60 }), field('author', { maxlength: 60 }))),
        btn(t('ship.delete'), deleteShip, { icon: 'trash', cls: 'danger', id: 'ship-delete' }))))
  },
  keys(e) { if (e.key === 'Escape') { document.activeElement?.blur?.(); go(`ship/${SHIP.id}`) } },
}
const ownBox = (on, onchange) => h('label', { class: 'tick-line' }, h('input', { type: 'checkbox', id: 'ship-own', checked: on, onchange: (e) => onchange?.(e.target.checked) }), h('span', {}, t('ship.own'), h('small', {}, t('ship.own_hint'))))
const shipFrom = (key) => { SHIP.from[key] ??= { v: SHIP.page.ship[key], n: SHIP.saved } }
/** The text a field shows for what is stored. */
const shipText = (key, v) => v == null || v === '' ? '' : DECIMAL.has(key) ? num(v) : String(v)
function shipField(ship, key, { hint, unit, wide, ...props }) {
  const kept = SHIP.left[key]
  const id = `ship-${key}`
  const input = h('input', { class: 'f', id, 'data-key': key, value: kept?.text ?? shipText(key, ship[key]), autocomplete: 'off', 'aria-invalid': kept?.error ? true : null, 'aria-describedby': kept ? `${id}-bad` : null,
    oninput: () => shipFrom(key), onblur: (e) => { if (e.target.isConnected) delete SHIP.from[key] },
    onchange: (e) => saveShip(key, DECIMAL.has(key) ? plainNum(e.target.value) : e.target.value.trim(), e.target.value), onkeydown: (e) => { if (e.key === 'Enter' && !e.isComposing) e.target.blur() }, ...props })
  return h('div', { class: 'fld' + (wide ? ' wide' : '') }, h('label', { for: id }, t(`ship.${key}`)), unit ? h('div', { class: 'unit' }, input, h('span', { 'aria-hidden': 'true' }, unit)) : input, hint && !kept && h('small', {}, hint), shipTrouble(key))
}
function shipTrouble(key) {
  const kept = SHIP.left[key]
  if (!kept) return null
  if (!('clash' in kept)) return h('p', { class: 'bad', id: `ship-${key}-bad`, role: 'alert' }, t(kept.error))
  const drop = () => { delete SHIP.left[key]; refresh() }
  return clashLine(`ship-${key}-bad`, Array.isArray(kept.clash) ? kept.clash.join(', ') : typeof kept.clash === 'boolean' ? t(kept.clash ? 'home.own' : 'home.others') : shipText(key, kept.clash),
    () => { SHIP.page.ship[key] = kept.clash; saveShip(key, kept.to) }, drop)
}
/** Changed elsewhere meanwhile: the person says which of the two stays. */
const clashLine = (id, value, mine, theirs) => h('div', { class: 'clash', id, role: 'alert' }, h('span', {}, t('report.clash', { value: value || t('c.none') })), btn(t('report.mine'), mine), btn(t('report.theirs'), theirs))
const SHIP_NAMES = { template_id: 'ship.template' }
/** One at a time: what the first answers is what the next one starts from. */
let shipSaving = Promise.resolve()
function saveShip(key, to, text) {
  const { id, left, mine, page } = SHIP
  const held = SHIP.from[key]
  delete SHIP.from[key]
  return shipSaving = shipSaving.then(async () => {
    // Typed while the one before was on its way: that one is what it starts from.
    const from = !held ? (SHIP.id === id ? SHIP.page : page).ship[key] : mine[key]?.n > held.n ? mine[key].v : held.v
    if (JSON.stringify(from ?? '') === JSON.stringify(to ?? '')) { delete left[key]; return refresh() }
    try {
      const { ship, errors, conflicts } = await call('ship.save', { id, changes: [{ key, from, to }] })
      delete left[key]
      if (errors[key]) left[key] = { text, error: errors[key] }
      else if (key in conflicts) left[key] = { text, to, clash: conflicts[key] }
      else if (ship) mine[key] = { v: ship[key], n: ++SHIP.saved }
      if (ship && SHIP.id === id) SHIP.page.ship = ship
      if (left[key] && (NOW.name !== 'ship' || NOW.args.ship !== id)) say(t('report.left', { fields: t(SHIP_NAMES[key] ?? `ship.${key}`) }), { error: true, ms: 15000, act: [t('report.left_go'), () => go(`ship/${id}/settings`)] })
      await refresh()
      if (!left[key] && byId('ship-saved')) { put('ship-saved', t('ship.saved')); byId('ship-saved').classList.add('flash') }
    } catch (e) {
      left[key] = { text, error: 'error.storage' }
      sayError(e)
      await refresh()
    }
  })
}
function fuelChoice(ship) {
  const all = [...SHIP.FUELS, ...ship.fuels.filter((f) => !SHIP.FUELS.includes(f))]
  const add = (e) => {
    e.preventDefault()
    const name = byId('fuel-other').value.trim()
    if (name && !ship.fuels.some((f) => f.toLowerCase() === name.toLowerCase())) { byId('fuel-other').value = ''; TYPED.field = null; saveShip('fuels', [...ship.fuels, name]) }
  }
  return h('div', { class: 'fld' }, h('span', { class: 'name', id: 'fuels-name' }, t('ship.fuels')),
    h('div', { class: 'chips', role: 'group', 'aria-labelledby': 'fuels-name', id: 'ship-fuels' }, all.map((f) => {
      const on = ship.fuels.includes(f)
      const why = on && ship.fuels_used.includes(f) ? t('bad.fuel_used') : on && ship.fuels.length === 1 || !on && ship.fuels.length === 6 ? t('bad.fuels') : null
      return h('button', { class: 'chip', type: 'button', 'aria-pressed': on, 'aria-disabled': !!why, title: why ?? f, onclick: () => why ? say(why) : saveShip('fuels', on ? ship.fuels.filter((x) => x !== f) : [...ship.fuels, f]) }, on && svg('ok', 14), h('span', {}, f))
    }), ship.fuels.length < 6 && h('form', { onsubmit: add }, h('input', { class: 'f', id: 'fuel-other', maxlength: 20, placeholder: t('ship.fuel_other'), 'aria-label': t('ship.fuel_other') }), btn(t('c.add'), null, { type: 'submit' }))), shipTrouble('fuels'))
}
/** How the numbers of new reports are put together, with the next one as it would be. */
function numberForm(ship) {
  const kept = SHIP.left.numbering
  const text = kept?.text ?? ship.numbering
  const today = NOW.state.today.replaceAll('-', '')
  // A press on a part must not leave the field: that would save half a form.
  const part = (key, act, props) => btn(t(`ship.number_${key}`), act, { cls: 'small', id: `number-${key}`, onmousedown: (e) => e.preventDefault(), ...props })
  const menu = (rows) => (e) => openMenu(e.currentTarget, rows)
  const dates = { YYYYMM: today.slice(0, 6), YYMM: today.slice(2, 6), YYYY: today.slice(0, 4), YYYYMMDD: today }
  return h('div', { class: 'fld wide' }, h('label', { for: 'ship-numbering' }, t('ship.numbering')),
    h('input', { class: 'f', id: 'ship-numbering', 'data-key': 'numbering', value: text, maxlength: 80, autocomplete: 'off', spellcheck: 'false', 'aria-invalid': kept?.error ? true : null, 'aria-describedby': kept ? 'ship-numbering-bad' : 'ship-next',
      oninput: (e) => { shipFrom('numbering'); nextNumber(e.target.value) }, onblur: (e) => { SHIP.caret = e.target.selectionStart; if (e.target.isConnected) delete SHIP.from.numbering }, onchange: (e) => saveShip('numbering', e.target.value.trim(), e.target.value), onkeydown: (e) => { if (e.key === 'Enter' && !e.isComposing) e.target.blur() } }),
    h('div', { class: 'number-parts' },
      part('company', () => putPart('{company}')), part('ship', () => putPart('{ship}')),
      part('date', menu(Object.entries(dates).map(([form, like]) => [like, () => putPart(`{${form}}`, /\{Y[YMD]*\}/)])), { icon: 'down', 'aria-haspopup': 'menu' }),
      part('count', menu([3, 4, 5, 6].map((n) => ['1'.padStart(n, '0'), () => putPart(`{${'0'.repeat(n)}}`, /\{0+\}/)])), { icon: 'down', 'aria-haspopup': 'menu' }),
      text !== USUAL_NUMBER && part('usual', () => { TYPED.field = null; saveShip('numbering', USUAL_NUMBER, USUAL_NUMBER) }, { cls: 'small bare' })),
    kept ? shipTrouble('numbering') : h('small', { id: 'ship-next', role: 'status' }, t('ship.number_next', { number: SHIP.page.next_number })))
}
/** Puts a part where the cursor is. A form has one date and one count: another one takes its place. */
function putPart(part, instead) {
  const field = byId('ship-numbering')
  const old = field.value
  const at = document.activeElement === field ? field.selectionStart : Math.min(SHIP.caret ?? old.length, old.length)
  const [before, after] = [old.slice(0, at), old.slice(at)]
  const next = instead?.test(old) ? old.replace(instead, part) : `${before}${before.endsWith('}') ? '-' : ''}${part}${after.startsWith('{') ? '-' : ''}${after}`
  TYPED.field = null
  field.value = next
  SHIP.caret = next.length - (instead?.test(old) ? 0 : after.length)
  saveShip('numbering', next, next)
}
let nextAsked = 0
async function nextNumber(numbering) {
  const mine = ++nextAsked
  const { next, bad } = await call('ship.number', { ship: SHIP.id, numbering: numbering.trim() }).catch(() => ({}))
  if (mine === nextAsked && byId('ship-next') && (next || bad)) put('ship-next', next ? t('ship.number_next', { number: next }) : t(bad))
}
async function deleteShip() {
  const { ship, reports } = SHIP.page
  if (!await confirmAsk(t('ship.delete_ask', { ship: ship.name }), t('ship.delete_body', { n: reports }), t('ship.delete'), true)) return
  try { await call('ship.delete', { id: ship.id }); HOME.root = null; go('') } catch (e) { sayError(e) }
}

/** The window for a new ship. Its name is enough. */
function openShipNew() {
  const made = { name: '', short: '', own: true, touched: false, errors: {}, busy: false }
  let asked = 0
  let later
  const suggest = async () => {
    const mine = ++asked
    if (!made.name.trim()) return
    const { short } = await call('ship.suggest', { name: made.name.trim() }).catch((e) => { console.error(e); return {} })
    if (mine !== asked || made.touched || DLG !== win || short == null) return
    made.short = short
    byId('new-short').value = short
  }
  const create = async (e) => {
    e.preventDefault()
    if (made.busy) return
    Object.assign(made, { busy: true, errors: {} })
    win.again()
    try {
      const changes = [['name', made.name.trim()], ...(made.short.trim() ? [['short', made.short.trim()]] : []), ['own', made.own]].map(([key, to]) => ({ key, from: '', to }))
      const { ship, errors } = await call('ship.save', { id: null, changes })
      if (ship && !Object.keys(errors).length) { if (DLG === win) return go(`ship/${ship.id}`); return refresh() }
      made.errors = errors
    } catch (err) { sayError(err) }
    made.busy = false
    if (DLG !== win) return
    win.again()
    byId(made.errors.name || !made.errors.short ? 'new-name' : 'new-short').focus()
  }
  const field = (key, props) => h('div', { class: 'fld' }, h('label', { for: `new-${key}` }, t(`ship.${key}`)),
    h('input', { class: 'f', id: `new-${key}`, value: made[key], autocomplete: 'off', 'aria-invalid': made.errors[key] ? true : null, ...props }),
    made.errors[key] ? h('p', { class: 'bad', role: 'alert' }, t(made.errors[key])) : key === 'short' && h('small', {}, t('ship.short_hint')))
  const win = openDialog(() => ({
    title: t('ship.new'),
    body: h('form', { id: 'ship-new', class: 'grid2', onsubmit: create },
      h('div', { class: 'wide' }, field('name', { maxlength: 60, autofocus: true, oninput: (e) => { made.name = e.target.value; clearTimeout(later); if (!made.touched) later = setTimeout(suggest, 250) } })),
      field('short', { maxlength: 8, oninput: (e) => { made.short = e.target.value; made.touched = !!e.target.value } }),
      h('div', { class: 'wide' }, ownBox(made.own, (on) => { made.own = on }))),
    foot: [btn(t('c.cancel'), () => win.close()), btn(t('ship.new'), null, { type: 'submit', form: 'ship-new', cls: 'main', id: 'ship-create', disabled: made.busy })],
  }), { cls: 'small' })
}
