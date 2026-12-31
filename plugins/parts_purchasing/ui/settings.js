// The ships and their shelves, money and approval, the company on the papers, and the sample.

const shipFields = (s) => ({ name: s?.name ?? '', imo: s?.imo ?? '', memo: s?.memo ?? '', hidden: s?.hidden ?? false })
/** Adds a ship, or changes `ship`. */
function shipWin({ ship = null, done }) {
  const f = shipFields(ship), was = shipFields(ship)
  let bad = {}
  const send = async () => {
    bad = { name: !f.name.trim() && t('common.required'), imo: f.imo.trim() && !/^\d{7}$/.test(f.imo.trim()) && t('prefs.imo_bad') }
    if (bad.name || bad.imo) { win.draw(); return win.box.querySelector('[aria-invalid=true]').focus() }
    await keep('ships.save', { id: ship?.id ?? null, ver: ship?.ver ?? null, fields: f }, (r) => { win.close(true); say(t('common.saved')); done?.(r) }, () => win.close(true))
  }
  const win = openWin({
    title: () => (ship ? t('prefs.edit_ship') : t('home.add_ship')), w: 480, dirty: () => differs(f, was),
    body: () => h('div', { class: 'form' }, field(t('prefs.ship_name'), input(f.name, (v) => { f.name = v }, { id: 'ship-name', maxlength: 40, 'data-first': true, required: true }), { wide: true, bad: bad.name }),
      field(t('prefs.imo'), input(f.imo, (v) => { f.imo = v }, { inputmode: 'numeric', maxlength: 7, placeholder: t('prefs.imo_hint') }), { bad: bad.imo }), field(t('prefs.memo'), input(f.memo, (v) => { f.memo = v }, { maxlength: 500 }))),
    foot: () => [h('span', { class: 'gap' }), btn(t('common.cancel'), () => win.close(), 'quiet'), btn(ship ? t('common.save') : t('prefs.add_it'), send, 'main', { id: 'ship-save' })],
  })
}
function placeWin(ship, place = null) {
  let name = place?.name ?? ''
  const send = async () => {
    if (!name.trim()) return win.box.querySelector('input').focus()
    if (await act(() => call('places.save', { id: place?.id ?? null, ship_id: ship.id, name }))) win.close(true)
  }
  const win = openWin({
    title: () => (place ? t('prefs.edit_place') : t('prefs.add_place')), w: 420, dirty: () => name !== (place?.name ?? ''),
    body: () => field(t('prefs.place_on', { ship: ship.name }), input(name, (v) => { name = v }, { maxlength: 60, 'data-first': true, onkeydown: (e) => { if (e.key === 'Enter' && !e.isComposing) send() } })),
    foot: () => [h('span', { class: 'gap' }), btn(t('common.cancel'), () => win.close(), 'quiet'), btn(t('common.save'), send, 'main')],
  })
}
async function dropPlace(place) {
  let r = await act(() => call('places.delete', { id: place.id }))
  if (r?.used) r = (await confirmAsk(t('prefs.drop_place', { name: place.name }), t('prefs.place_used', { n: r.used }), t('common.delete'), true)) && await act(() => call('places.delete', { id: place.id, sure: true }))
  if (r?.undo) sayUndo(t('common.deleted'), r)
}
function shipBox(s) {
  return h('li', { class: 'ship-row', 'data-id': s.id }, svg('ship', 18), h('div', { class: 'duo' }, h('span', { class: 'tags' }, h('b', { class: 'clip' }, s.name), s.hidden && state(t('prefs.hidden')), s.sample && sampleTag()), h('span', { class: 'sub clip' }, [s.imo && `IMO ${s.imo}`, s.memo].filter(Boolean).join(', '))),
    moreBtn(() => [[t('common.edit'), () => shipWin({ ship: s }), { icon: 'pen' }], [s.hidden ? t('prefs.show_ship') : t('prefs.hide_ship'), () => keep('ships.save', { id: s.id, ver: s.ver, fields: { ...shipFields(s), hidden: !s.hidden } }, () => {}, () => {})],
      [t('common.delete'), async () => { const r = await act(() => call('ships.delete', { id: s.id })); if (r?.undo) sayUndo(t('common.deleted'), r) }, { danger: true, icon: 'trash' }]], { 'aria-label': t('prefs.more_of', { name: s.name }) }),
    h('div', { class: 'chips' }, s.places.map((p) => { const b = h('button', { class: 'chip', type: 'button', 'data-id': `place-${p.id}`, 'aria-expanded': false, onclick: () => menu(b, [[t('common.edit'), () => placeWin(s, p), { icon: 'pen' }], [t('common.delete'), () => dropPlace(p), { danger: true, icon: 'trash' }]]) }, h('span', { class: 'clip' }, p.name)); return b }),
      btn([svg('plus', 14), t('prefs.place')], () => placeWin(s), 'quiet')))
}

/** What was typed and not taken by the server, with its reason. */
const REFUSED = {}
async function setPref(key, value, control) {
  if (value === F.prefs[key]) { if (REFUSED[key]) { delete REFUSED[key]; redraw() } return }
  const text = control.value
  try {
    await call('prefs.save', { fields: { [key]: value } })
    delete REFUSED[key]
    F.prefs[key] = value
    TYPED.saved(control, text)
    say(t('common.saved'), { ms: 1500 })
  } catch (e) { REFUSED[key] = { text, why: errText(e) } }
  await refresh()
  if (REFUSED[key]) redraw()
}
SCREENS.settings = {
  load: async () => ({}),
  draw() {
    const p = F.prefs
    const line = (key, label, extra = {}, to = (v) => v.trim()) => {
      const no = REFUSED[key]
      return field(label, h('input', { id: `pref-${key}`, value: no ? no.text : p[key] == null ? '' : extra.inputmode ? written(p[key]) : p[key], onchange: (e) => setPref(key, to(e.target.value), e.target), ...extra }), { bad: no?.why })
    }
    return [topBar(t('nav.settings')), h('div', { class: 'scroll' }, h('div', { class: 'prefs' },
      h('section', {}, h('header', {}, h('h2', {}, t('prefs.ships')), h('span', { class: 'gap' }), btn([svg('plus'), t('prefs.ship')], () => shipWin({}), '', { id: 'add-ship' })), F.ships.length ? h('ul', { class: 'lines', id: 'ships' }, F.ships.map(shipBox)) : h('p', { class: 'nothing' }, t('stock.no_ship'))),
      h('section', {}, h('header', {}, h('h2', {}, t('prefs.money'))), h('div', { class: 'form' },
        field(t('prefs.base'), pick(p.base, F.currencies.map((c) => [c.code, c.code]), (v) => setPref('base', v, byId('pref-base')), { id: 'pref-base', title: t('prefs.base_says') })),
        line('limit', t('prefs.limit', { currency: p.base }), { inputmode: 'decimal', class: 'num', placeholder: t('prefs.no_limit') }, typed), line('approver', t('prefs.approver'), { maxlength: 60 }), line('late_days', t('prefs.late_days'), { inputmode: 'numeric', class: 'num', maxlength: 2 }, (v) => asNumber(typed(v)))),
      ),
      h('section', {}, h('header', {}, h('h2', {}, t('prefs.papers'))), h('div', { class: 'form' }, line('company', t('prefs.company'), { maxlength: 120 }), line('address', t('prefs.address'), { maxlength: 300 }))),
      h('section', {}, h('header', {}, h('h2', {}, t('prefs.sample')), h('span', { class: 'sub' }, F.sample > 0 && t('prefs.sample_n', { n: F.sample })), h('span', { class: 'gap' }), F.sample > 0 ? btn(t('home.clear_sample'), clearSample, 'danger', { id: 'clear-sample' }) : btn(t('home.load_sample'), async () => { if (await loadSample()) go('home') }, '', { id: 'load-sample' }))))),
    ]
  },
}
