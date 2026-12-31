// When to be told: before a date, every week or month, and dates that belong to no contract.
const Alerts = { tab: 'set', folder: null, form: null, open: new Set() }
/** A small number with its unit behind it. Only whole numbers come out. */
function unitBox(value, unit, oninput, { max = 180, label, done, ...extra } = {}) {
  return h('span', { class: 'unit' }, h('input', { inputmode: 'numeric', value: value === '' ? '' : String(value), maxlength: String(max).length, 'aria-label': label, ...extra, oninput: (e) => { const v = e.target.value.normalize('NFKC').replace(/\D/g, ''); e.target.value = v; oninput(v === '' ? 0 : Math.min(max, Number(v))) }, onchange: (e) => { e.target.value = String(Math.min(max, Number(e.target.value) || 0)); done?.() } }), h('span', {}, unit))
}
const weekday = (n) => new Intl.DateTimeFormat(lang, { weekday: 'long' }).format(new Date(2026, 1, 1 + n))
const POINT = () => ({ n: 7, side: 'before', time: '09:00' })
const newAlert = (event) => (event ? { kind: 'event', plan: { name: '', date: '', points: [POINT()] } } : { kind: 'before', plan: { folder: Alerts.folder, type: null, filter: null, key: 'ends', points: [POINT()] } })
const everyWords = (p) => (p.every === 'week' ? t('alerts.every_week', { day: weekday(p.day) }) : t('alerts.every_month', { n: Number(p.day) }))

SCREENS.alerts = {
  load: async (args) => {
    const d = await call('alerts.list')
    const id = args.edit ?? null
    if ((id || args.add) && !(Alerts.form && Alerts.form.of === (id ?? args.add))) {
      const old = id && d.rows.find((r) => r.id === id)
      const a = structuredClone(old || newAlert(args.add === 'event'))
      Alerts.form = { of: id ?? args.add, id: old ? id : null, kind: a.kind, plan: a.plan, was: old ? JSON.stringify(old.plan) : null, start: JSON.stringify([a.kind, a.plan]) }
    }
    if (!id && !args.add) Alerts.form = null
    return d
  },
  quiet: () => !!Alerts.form,
  leave: async () => { if (!Alerts.form || JSON.stringify([Alerts.form.kind, Alerts.form.plan]) === Alerts.form.start) return true; const ok = await confirmAsk(t('common.leave'), t('common.leave_text'), t('common.leave_ok'), true); if (ok) Alerts.form = null; return ok },
  draw(d) {
    if (Alerts.form) { const box = h('div', { class: 'body', id: 'alert-form' }); drawAlertForm(box); return [topBar(t('menu.alerts')), box] }
    const tab = (id, text) => h('button', { class: 'tab', type: 'button', role: 'tab', id: 'alerts-' + id, 'aria-selected': String(Alerts.tab === id), onclick: () => { Alerts.tab = id; reread() } }, text)
    return [topBar(t('menu.alerts')), h('div', { class: 'body' }, h('div', { class: 'tabs', role: 'tablist', style: 'margin-bottom:14px' }, tab('set', t('alerts.set')), tab('sent', t('alerts.sent'))), Alerts.tab === 'set' ? alertCards(d.rows) : sentList(d.sent))]
  },
}
function alertCards(rows) {
  const mine = rows.filter((r) => !Alerts.folder || r.plan.folder === Alerts.folder)
  const live = mine.filter((r) => !r.over), over = mine.filter((r) => r.over)
  const add = (e) => menu(e.currentTarget, [{ icon: 'doc', text: t('alerts.add_contract'), id: 'alert-add-contract', run: () => go('alerts', { add: 'contract' }) }, { icon: 'cal', text: t('alerts.add_event'), id: 'alert-add-event', run: () => go('alerts', { add: 'event' }) }])
  return [h('div', { class: 'row', style: 'margin-bottom:12px' }, h('div', { style: 'width:220px' }, select(Alerts.folder, [['', t('cal.all_folders')], ...S.folders.map((f) => [f.id, f.name])], (v) => { Alerts.folder = Number(v) || null; reread() }, { 'aria-label': t('alerts.folder') })), btn(t('common.add'), add, 'main', { id: 'alert-add', icon: 'plus' }), h('span', { class: 'gap' }), h('span', { class: 'tiny' }, t('alerts.while_open'))),
    !mine.length ? empty(t('alerts.none'), t('alerts.none_text')) : h('div', { class: 'cards' }, live.map(alertCard), over.length > 0 && [h('h3', { style: 'margin-top:14px' }, t('alerts.over')), over.map(alertCard)])]
}
function alertCard(a) {
  const p = a.plan, event = a.kind === 'event'
  return h('div', { class: 'card alert' + (a.active && !a.over ? '' : ' offed'), 'data-id': a.id },
    h('div', { class: 'gap' }, h('div', { class: 'row' }, event ? pill(t('cal.event'), 'k5') : pill(p.type ? S.types.find((x) => x.id === p.type)?.name ?? t('common.none') : t('alerts.all_types')), a.sample && pill(t('common.sample'), 'ask')),
      h('p', { class: 'aline' }, h('b', {}, event ? p.name : fieldName(p.key)), h('span', {}, event ? p.date : a.kind === 'regular' ? t('alerts.within', { n: Number(p.within) }) : p.points.map(pointWords).join(', ')), a.kind === 'regular' && h('span', {}, everyWords(p)), event && h('span', {}, p.points.map(pointWords).join(', '))),
      !event && h('p', { class: 'tiny' }, p.folder ? S.folders.find((f) => f.id === p.folder)?.name : t('cal.all_folders'), filterCount(p.filter) > 0 && ' · ' + t('cal.filter_n', { n: filterCount(p.filter) })),
      a.why && h('p', { class: 'bad' }, t(a.why))),
    !a.over && toggle(a.active, t('alerts.turn', { name: event ? p.name : fieldName(p.key) }), async (v) => { if (await run(() => call('alerts.toggle', { id: a.id, active: v }))) say(t(v ? 'alerts.is_on' : 'alerts.is_off')) }),
    btn(t('common.edit'), () => go('alerts', { edit: a.id }), 's', { 'data-alert': a.id }),
    icoBtn('more', t('common.more'), (e) => menu(e.currentTarget, [{ icon: 'bell', text: t('alerts.test'), run: () => testAlert({ id: a.id }) }, { icon: 'trash', text: t('common.delete'), danger: true, run: () => dropAlert(a.id) }], { right: true })))
}
const testAlert = async (what) => { const out = await act(() => call('alerts.test', what)); if (out) { say(out.n ? t('alerts.tested', { n: out.n }) : t('alerts.tested_none')); if (!Alerts.form) reread() } }
async function dropAlert(id) {
  if (!(await confirmAsk(t('alerts.delete'), t('common.no_undo'), t('common.delete'), true))) return
  if ((await act(() => call('alerts.delete', { id }))) === undefined) return
  const inForm = !!Alerts.form
  Alerts.form = null
  say(t('common.deleted'))
  inForm ? back('alerts') : reread()
}
function sentList(sent) {
  if (!sent.length) return empty(t('alerts.sent_none'), t('alerts.while_open'))
  return h('div', { class: 'cards' }, sent.map((s) => h('section', { class: 'card sent', 'data-id': s.id },
    h('header', {}, svg('bell'), h('b', { class: 'gap' }, s.title), s.test && pill(t('alerts.test_mark'), 'ask'), s.late && pill(t('alerts.late'), 'ask'), h('span', { class: 'tiny num' }, when(s.at))),
    !s.groups.some((g) => g.rows.length) ? h('p', { class: 'sub' }, t('alerts.nobody')) : s.groups.map((g) => {
      const key = s.id + ':' + g.key, all = Alerts.open.has(key)
      return h('div', { class: 'sgroup' }, g.to != null && h('h4', {}, groupName(g), ' ', h('span', { class: 'sub' }, '- ', t('common.count', { n: g.rows.length }))),
        (all ? g.rows : g.rows.slice(0, 5)).map((r) => h('button', { type: 'button', class: 'srow', onclick: () => r.contract && go('detail', { id: r.contract }) }, svg(r.contract ? 'doc' : 'cal', 14), clip(r.name), h('span', { class: 'tiny num' }, r.date))),
        g.rows.length > 5 && !all && link(t('alerts.see_all', { n: g.rows.length }), () => { Alerts.open.add(key); reread() }))
    }))))
}
const groupName = (g) => (g.from === g.to ? t('alerts.group_day', { n: g.to }) : g.from === 0 ? t('alerts.group_within', { n: g.to }) : t('alerts.group_between', { a: g.from, b: g.to }))

/** Why it cannot be saved, or ''. */
function alertBad(f, look) {
  const p = f.plan
  if (f.kind === 'event') {
    if (!p.name.trim()) return t('alerts.bad_name')
    if (!p.date) return t('alerts.bad_date')
  }
  if (f.kind !== 'regular') {
    const same = new Set(p.points.map((x) => [x.side === 'on' ? 0 : x.n, x.side === 'on' || !x.n ? 'on' : x.side, x.time].join()))
    if (same.size < p.points.length) return t('alerts.bad_same')
    if (p.points.some((x) => !x.time)) return t('alerts.bad_time')
  } else if (!p.time) return t('alerts.bad_time')
  else if (!(p.within >= 1)) return t('alerts.bad_within')
  if (f.kind === 'event' && look && look.past.length === p.points.length) return t('alerts.bad_past')
  return ''
}
function drawAlertForm(box) {
  const f = Alerts.form, p = f.plan, event = f.kind === 'event'
  let look = null, asking = 0
  const told = h('div', { class: 'sum', role: 'status' }), why = h('p', { class: 'bad', id: 'alert-bad' })
  const saveBtn = btn(t('common.save'), () => save(), 'main', { id: 'alert-save' }), testBtn = btn(t('alerts.test'), () => testAlert({ kind: f.kind, plan: p }))
  const tell = () => {
    const bad = alertBad(f, look)
    putIn(why, bad); saveBtn.disabled = testBtn.disabled = !!bad
    putIn(told, sumWords(f, look))
  }
  const ahead = async () => { tell(); const mine = ++asking; try { const d = await call('alerts.preview', { kind: f.kind, plan: p }); if (mine === asking) { look = d; tell() } } catch { /* the form says what is missing */ } }
  const redraw = () => { const at = document.activeElement?.id; drawAlertForm(box); if (at) byId(at)?.focus() }
  const save = async () => {
    if (alertBad(f, look)) return
    const send = (was) => call('alerts.save', { id: f.id, kind: f.kind, plan: p, was })
    const out = await act(async () => { const r = await send(f.was ? JSON.parse(f.was) : undefined); return r.conflict ? ((await clash(sumText({ kind: f.kind, plan: r.conflict.now }), sumText(f))) ? send(r.conflict.now) : { kept: true }) : r })
    if (!out) return
    Alerts.form = null
    if (!out.kept) say(t(f.id ? 'common.saved' : 'alerts.added'))
    back('alerts')
  }
  const point = (x, i) => h('div', { class: 'point' }, unitBox(x.side === 'on' ? 0 : x.n, t('alerts.days'), (n) => { x.n = n; x.side = !n ? 'on' : x.side === 'on' ? 'before' : x.side; ahead() }, { label: t('alerts.days_label'), id: 'point-' + i, done: redraw }),
    select(x.side, ['before', 'on', 'after'].map((k) => [k, t('alerts.' + k)]), (v) => { x.side = v; if (v !== 'on' && !x.n) x.n = 1; redraw() }, { 'aria-label': t('alerts.side'), id: 'side-' + i }),
    h('input', { type: 'time', value: x.time, 'aria-label': t('alerts.time'), oninput: (e) => { x.time = e.target.value; ahead() } }),
    icoBtn('x', t('alerts.point_drop'), () => { p.points.splice(i, 1); redraw() }, 's', { disabled: p.points.length < 2 }))
  const points = () => h('div', { class: 'field' }, h('span', { class: 'lab' }, t('alerts.points')), p.points.map(point), p.points.length < 5 && link('+ ' + t('alerts.point_add'), () => { p.points.push({ ...POINT(), n: [30, 14, 3, 1, 60].find((n) => !p.points.some((x) => x.n === n)) }); redraw() }, { id: 'point-add' }))
  const kind = (k) => h('label', { class: 'row' }, h('input', { type: 'radio', name: 'akind', id: 'kind-' + k, checked: f.kind === k, onchange: () => { f.kind = k; if (k === 'regular') Object.assign(p, { every: p.every ?? 'week', day: p.day ?? 1, time: p.time ?? '09:00', within: p.within ?? 90, empty: p.empty ?? true }); p.points ??= [POINT()]; redraw() } }), t('alerts.kind_' + k))
  putIn(box, link('‹ ' + t('alerts.to_list'), () => back('alerts'), { id: 'alert-back' }),
    h('section', { class: 'card aform' }, h('h2', {}, t(event ? (f.id ? 'alerts.edit_event' : 'alerts.new_event') : f.id ? 'alerts.edit_contract' : 'alerts.new_contract')),
      event ? [h('div', { class: 'pair' }, field(t('alerts.event_name'), h('input', { id: 'event-name', value: p.name, maxlength: 80, oninput: (e) => { p.name = e.target.value; tell() } })), field(t('alerts.event_date'), h('input', { type: 'date', id: 'event-date', value: p.date, oninput: (e) => { p.date = e.target.value; ahead() } }))), points()]
        : [h('div', { class: 'three' }, field(t('alerts.folder'), select(p.folder, [['', t('cal.all_folders')], ...S.folders.map((x) => [x.id, x.name])], (v) => { p.folder = Number(v) || null; ahead() }, { id: 'alert-folder' })), field(t('alerts.type'), select(p.type, [['', t('alerts.all_types')], ...S.types.map((x) => [x.id, x.name])], (v) => { p.type = Number(v) || null; ahead() }, { id: 'alert-type' })), field(t('alerts.key'), select(p.key, dateFields().map((x) => [x.key, x.name]), (v) => { p.key = v; ahead() }, { id: 'alert-key' }))),
          filterEditor(p.filter, (x) => { p.filter = x; ahead() }),
          h('div', { class: 'field' }, h('span', { class: 'lab' }, t('alerts.how')), h('div', { class: 'row', style: 'gap:18px' }, kind('before'), kind('regular')), h('p', { class: 'tiny' }, t(`alerts.kind_${f.kind}_text`))),
          f.kind === 'before' ? points() : h('div', { class: 'regular' },
            field(t('alerts.every'), select(p.every, [['week', t('alerts.week')], ['month', t('alerts.month')]], (v) => { p.every = v; p.day = 1; redraw() }, { id: 'every' })),
            field(t(p.every === 'week' ? 'alerts.weekday' : 'alerts.monthday'), select(p.day, p.every === 'week' ? [0, 1, 2, 3, 4, 5, 6].map((n) => [n, weekday(n)]) : Array.from({ length: 31 }, (_, i) => [i + 1, t('alerts.nth', { n: i + 1 })]), (v) => { p.day = Number(v); ahead() }, { id: 'every-day' })),
            field(t('alerts.time'), h('input', { type: 'time', value: p.time, oninput: (e) => { p.time = e.target.value; ahead() } })),
            field(t('alerts.within_label'), unitBox(p.within, t('alerts.days'), (n) => { p.within = n; ahead() }, { id: 'within' })),
            h('label', { class: 'row wideline' }, h('input', { type: 'checkbox', checked: p.empty, onchange: (e) => { p.empty = e.target.checked } }), t('alerts.empty_too')))],
      told, h('p', { class: 'tiny' }, svg('bell', 13), ' ', t('alerts.to_here'), ' ', t('alerts.while_open')),
      h('div', { class: 'row' }, saveBtn, testBtn, why, h('span', { class: 'gap' }), f.id && btn(t('common.delete'), () => dropAlert(f.id), 'quiet danger', { icon: 'trash' }))))
  ahead()
}
/** The sentence under the form. What changes is in the accent color. */
function sumWords(f, look) {
  const p = f.plan, mark = '\u0001'
  const em = (key, vars) => t(key, Object.fromEntries(Object.entries(vars).map(([k, v]) => [k, mark + v + mark]))).split(mark).map((x, i) => (i % 2 ? h('em', {}, x) : x))
  if (f.kind === 'event') return !p.date ? t('alerts.sum_event_first') : [look?.dates.length ? em('alerts.sum_event', { dates: look.dates.map(longDay).join(', ') }) : t('alerts.sum_event_none'), look?.past.length > 0 && look.past.length < p.points.length && ' ' + t('alerts.sum_past', { n: look.past.length })]
  const what = { folder: p.folder ? S.folders.find((x) => x.id === p.folder)?.name ?? '' : t('cal.all_folders'), type: p.type ? S.types.find((x) => x.id === p.type)?.name ?? '' : t('alerts.all_types') }
  if (f.kind === 'regular') return em('alerts.sum_regular', { ...what, key: fieldName(p.key), within: t('alerts.within', { n: Number(p.within) }), every: everyWords(p), time: p.time ? clock(p.time) : '' })
  return em('alerts.sum_before', { ...what, points: p.points.map((x) => `${fieldName(p.key)} ${pointWords(x)}${x.time ? ' ' + clock(x.time) : ''}`).join(', ') })
}
const sumText = (f) => h('div', {}, sumWords(f, null)).textContent
