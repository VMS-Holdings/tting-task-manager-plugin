// All options to extend a charter or to buy its ship, by deadline. And the window with the first values of this plugin.
const OPT = { state: 'open', what: '', q: '', timer: null }

screen('options', {
  async load() {
    const data = await call('options', { state: OPT.state, what: OPT.what, q: OPT.q })
    return () => optDraw(data)
  },
})
const optLook = (change) => { Object.assign(OPT, change); return refresh() }

const optTerms = (r) => (r.what === 'ext'
  ? [r.n != null && t(`span.${r.unit === 'day' ? 'day' : 'month'}`, { n: num(r.n) }), r.rate == null ? t('turn.rate_open') : `${r.currency} ${rateText(r.rate, r.rate_unit)}`]
  : [t(`option.${r.buy ?? 'other'}`), r.price != null && `${r.currency} ${num(r.price)}`]).filter(Boolean).join(' · ')
function optState(r) {
  if (r.state === 'open') return r.left != null && r.left < 0 ? h('span', { class: 'badge late' }, t('option.late')) : h('span', { class: 'badge due' }, t('option.open'))
  return h('span', { class: `badge ${r.state === 'used' ? 'ok' : ''}` }, t(`option.${r.state}`))
}
const optLeft = (r) => (r.state === 'open' && r.left != null ? h('span', { class: r.left < 0 ? 'past' : r.left <= 7 ? 'soon' : '' }, leftText(r.left)) : '')

function optDraw(data) {
  const rows = data.rows ?? []
  const counts = data.counts ?? {}
  const asked = OPT.q || OPT.what
  const open = (r) => go(`contracts/${r.contract}/options`)
  const id = (r) => `${r.contract}-${r.row}`
  const search = h('input', { type: 'search', class: 'find', id: 'opt-find', value: OPT.q, 'aria-label': t('opt.find'), placeholder: t('opt.find'), oninput: (e) => { clearTimeout(OPT.timer); const q = e.target.value; OPT.timer = setTimeout(() => optLook({ q }), 200) } })
  const cols = ['no', 'vessel', 'what', 'terms', 'deadline', 'left', 'told', 'state']
  put('screen', h('div', { class: 'listpage' },
    h('div', { class: 'bar views' },
      h('div', { class: 'chips', role: 'group', 'aria-label': t('f.status') }, ['open', 'used', 'declined', 'all'].map((s) => h('button', { type: 'button', class: 'chip', id: `opt-${s}`, 'aria-pressed': s === OPT.state, onclick: () => optLook({ state: s }) }, t(s === 'all' ? 'act.all' : `option.${s}`), h('span', { class: 'n' }, comma(counts[s] ?? 0))))),
      h('span', { class: 'gap' }),
      select(OPT.what, [['', t('opt.both')], ['ext', t('f.extensions')], ['buy', t('f.purchases')]], (what) => optLook({ what }), { 'aria-label': t('opt.kind'), class: 'fit' }),
      search),
    !rows.length ? h('div', { class: 'blank' }, h('p', {}, t(asked ? 'opt.none' : counts.all ? 'opt.none_state' : 'opt.never')), asked ? btn(t('act.clear_filter'), () => optLook({ q: '', what: '' })) : counts.all > 0 && btn(t('opt.see_all'), () => optLook({ state: 'all' })))
      : innerWidth <= 640 ? h('div', { class: 'cardrows' }, rows.map((r) => h('div', { class: 'cardrow', 'data-id': id(r) }, h('button', { type: 'button', class: 'to', onclick: () => open(r) },
        h('span', { class: 'two' }, h('b', { class: 'cut' }, named(r.vessel) || r.no), optState(r)),
        h('span', { class: 'cut' }, `${t(`option.${r.what}`)} · ${optTerms(r)}`),
        h('span', { class: 'sub cut' }, [r.vessel && r.no, r.party].filter(Boolean).join(' · ')),
        h('span', { class: 'two sub' }, h('span', {}, r.deadline ? `${t('opt.deadline')} ${r.deadline}` : t('opt.no_deadline')), h('span', { class: 'gap' }), optLeft(r))))))
        : h('div', { class: 'box big', id: 'opt-box' }, h('table', { class: 'grid' },
          h('thead', {}, h('tr', {}, cols.map((c) => h('th', { scope: 'col', class: c === 'left' ? 'num' : '' }, t(`opt.${c}`))))),
          h('tbody', {}, rows.map((r) => h('tr', { 'data-id': id(r), onclick: (e) => { if (!e.target.closest('button')) open(r) } },
            h('td', {}, h('button', { type: 'button', class: 'to cut', title: r.no, onclick: () => open(r) }, r.no)),
            h('td', { class: 'cut', title: [r.vessel, r.party].filter(Boolean).join(' · ') }, r.vessel, r.party && h('span', { class: 'sub' }, ` · ${r.party}`)),
            h('td', {}, t(`option.${r.what}`)), h('td', { class: 'cut', title: r.note || null }, optTerms(r)),
            h('td', {}, r.deadline ?? h('span', { class: 'sub' }, t('opt.no_deadline'))), h('td', { class: 'num' }, optLeft(r)), h('td', {}, r.told ?? ''), h('td', {}, optState(r))))))))) 
}
matchMedia('(max-width: 640px)').addEventListener('change', () => { if (W.shown === 'options') refresh() })

// ---------- settings ----------
async function openSettings() {
  let own
  try { own = (await call('state')).settings } catch (e) { return sayError(e) }
  const now = { ...own }
  const rows = {}
  let touched = false
  const set = (key, v) => { now[key] = v; touched = true; rows[key]?.querySelector('.wrong')?.remove(); rows[key]?.querySelector('input')?.removeAttribute('aria-invalid') }
  const row = (key, control, unit) => (rows[key] = h('div', { class: 'setrow' }, h('label', { for: `set-${key}` }, t(`set.${key}`)), h('span', { class: 'gap' }), control, unit && h('span', { class: 'sub' }, unit)))
  const number = (key, unit = t('set.days')) => row(key, h('input', { type: 'text', inputmode: 'numeric', class: 'num short', id: `set-${key}`, maxlength: 4, value: now[key], oninput: (e) => set(key, e.target.value.trim()) }), unit)
  const tick = (key) => row(key, h('input', { type: 'checkbox', id: `set-${key}`, checked: now[key], onchange: (e) => set(key, e.target.checked) }))
  const cycle = h('span', { class: 'withunit' })
  const drawCycle = () => cycle.replaceChildren(...[
    now.cycle !== 'month' && h('input', { type: 'text', inputmode: 'numeric', class: 'num short', 'aria-label': t('set.cycle'), maxlength: 3, value: now.cycle, oninput: (e) => set('cycle', e.target.value.trim()) }),
    select(now.cycle === 'month' ? 'month' : 'days', [['days', t('set.each_days')], ['month', t('set.each_month')]], (v) => { set('cycle', v === 'month' ? 'month' : '15'); drawCycle(); cycle.querySelector('select').focus() }, { id: 'set-cycle', class: 'fit' })].filter(Boolean))
  drawCycle()
  const save = btn(t('act.save'), () => working(save, async () => {
    const change = Object.fromEntries(Object.entries(now).filter(([k, v]) => String(v) !== String(own[k])))
    const { refused = [], settings } = await call('settings.save', { set: change })
    Object.assign(own, settings)
    if (refused.length) {
      for (const k of refused) { rows[k]?.querySelector('input')?.setAttribute('aria-invalid', 'true'); rows[k]?.append(h('span', { class: 'wrong', role: 'alert' }, t(k === 'currency' ? 'bad.currency' : 'bad.range'))) }
      return dlg.box.querySelector('[aria-invalid="true"]')?.focus()
    }
    dlg.close(true)
    await refresh()
    say(t('set.saved'))
  }), 'main', { id: 'set-save' })
  const part = (key, ...inner) => h('section', { class: 'setpart' }, h('h3', {}, t(`set.${key}`)), inner)
  const dlg = dialog({ title: t('act.settings'), width: 520, leave: () => !touched || askDrop(), body: [
    part('about_notify', tick('notify'), number('hire_days'), number('notice_days'), number('option_days'), number('end_days')),
    part('about_new', row('currency', h('input', { type: 'text', class: 'short', id: 'set-currency', maxlength: 3, value: now.currency, oninput: (e) => set('currency', e.target.value.trim().toUpperCase()) })), row('cycle', cycle), number('laycan_days', null)),
    part('about_look', tick('whole_month'), row('clock', select(now.clock, [['gmt', t('clock.gmt')], ['local', t('set.port_time')]], (v) => set('clock', v), { id: 'set-clock', class: 'fit' }))),
  ], foot: [h('span', { class: 'gap' }), btn(t('act.cancel'), () => dlg.close()), save] })
}
