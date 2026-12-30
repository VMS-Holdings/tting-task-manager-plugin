// The window of settings: who I am, how dates are moved, the notice, ranks and departments, the sample.
const CURRENCIES = ['KRW', 'USD', 'EUR', 'JPY', 'CNY', 'GBP', 'SGD', 'NOK', 'DKK', 'HKD', 'BRL', 'INR', 'PHP', 'AUD', 'CAD', 'CHF']
WINDOWS.settings = (w) => {
  if (!w.draft) openDraft(w, { ...S.settings, limit: S.settings.max_moves != null, max_moves: String(S.settings.max_moves ?? 3), ranks: S.ranks, depts: S.depts })
  const d = w.draft, busy = U.busy.has('settings')
  const touch = () => { w.dirty = true; w.bad = null; draw() }
  const set = (k) => (v) => { d[k] = v; touch() }, tick = (k, label) => h('label', { class: 'tick' }, h('input', { type: 'checkbox', id: `set-${k}`, checked: !!d[k], onchange: (e) => set(k)(e.target.checked) }), label)
  const row = (list, x, k) => (e) => { x[k] = e.target.value; touch() }
  const max = toNumber(d.max_moves), badMax = d.limit && !(Number.isInteger(max) && max >= 1)
  const blank = (x) => w.tried && !x.name.trim()
  const money1 = new Intl.DisplayNames(lang, { type: 'currency' })
  const list = (key, label, add, rows) => h('section', { class: 'part-of', key }, h('h3', {}, h('span', {}, label), link([svg('plus', 13), add], () => { d[key].push(key === 'ranks' ? { abbr: '', name: '', dept: d.depts[0]?.id ?? null } : { id: `new${Date.now()}`, name: '' }); touch(); requestAnimationFrame(() => document.querySelector(`#rows-${key} > :last-child input`)?.focus()) }, { id: `add-${key}` })), h('div', { class: 'edit-rows', id: `rows-${key}` }, rows))
  const drop = (key, i, used) => icoBtn('trash', used ? t('settings.in_use') : t('act.delete'), () => { d[key].splice(i, 1); touch() }, { size: 14, disabled: used })
  return dialog({ id: 'settings', title: t('settings.title'), width: 520, foot: [h('span', { class: 'gap' }), btn(t('act.cancel'), closeTop), btn([busy && spin(), t('act.save')], () => saveSettings(w, max, badMax), 'accent', { id: 'settings-save', disabled: !w.dirty || busy })] },
    w.bad?.length > 0 && h('ul', { class: 'trouble', role: 'alert' }, w.bad.map((b) => h('li', {}, badText(b)))),
    h('div', { class: 'grid2' }, field(t('settings.me'), h('input', { id: 'set-me', maxlength: 60, value: d.me, oninput: (e) => set('me')(e.target.value) }), { hint: t('settings.me_hint') }),
      field(t('settings.currency'), select(d.currency, [...new Set([d.currency, ...CURRENCIES])].map((c) => [c, `${c} · ${money1.of(c)}`]), set('currency'), { id: 'set-currency' }))),
    h('section', { class: 'part-of' }, tick('approve_moves', t('settings.approve_moves')),
      h('div', { class: 'line-of' }, h('span', { id: 'max-label' }, t('settings.max_moves')), h('span', { class: 'gap' }), d.limit && h('input', { id: 'set-max', class: 'tiny', inputmode: 'numeric', maxlength: 3, 'aria-labelledby': 'max-label', 'aria-invalid': badMax ? 'true' : null, value: d.max_moves, oninput: (e) => set('max_moves')(e.target.value) }), h('label', { class: 'tick' }, h('input', { type: 'checkbox', id: 'set-no-limit', checked: !d.limit, onchange: (e) => set('limit')(!e.target.checked) }), t('settings.no_limit')))),
    h('section', { class: 'part-of' }, h('div', { class: 'line-of' }, tick('notify', t('settings.notify')), h('span', { class: 'gap' }), h('input', { type: 'time', id: 'set-notify-at', class: 'tiny', disabled: !d.notify, 'aria-label': t('settings.notify_at'), value: d.notify_at, oninput: (e) => set('notify_at')(e.target.value) }))),
    list('depts', t('settings.depts'), t('settings.add_dept'), d.depts.map((x, i) => h('div', { key: x.id }, h('input', { 'aria-invalid': blank(x) ? 'true' : null, maxlength: 40, value: x.name, 'aria-label': t('settings.depts'), oninput: row('depts', x, 'name') }), drop('depts', i, d.ranks.some((r) => r.dept === x.id))))),
    list('ranks', t('settings.ranks'), t('settings.add_rank'), d.ranks.map((x, i) => h('div', { key: x.id ?? `n${i}` }, h('input', { class: 'tiny', 'aria-invalid': w.tried && !x.abbr.trim() ? 'true' : null, maxlength: 5, value: x.abbr, placeholder: t('settings.rank_abbr'), 'aria-label': t('settings.rank_abbr'), oninput: row('ranks', x, 'abbr') }), h('input', { 'aria-invalid': blank(x) ? 'true' : null, maxlength: 60, value: x.name, placeholder: t('settings.rank_name'), 'aria-label': t('settings.rank_name'), oninput: row('ranks', x, 'name') }), select(x.dept, d.depts.map((y) => [y.id, y.name || '-']), (v) => { x.dept = d.depts.find((y) => String(y.id) === v).id; touch() }, { 'aria-label': t('settings.depts') }), drop('ranks', i, x.used)))),
    h('section', { class: 'part-of' }, h('div', { class: 'line-of' }, h('span', {}, t('settings.sample')), h('span', { class: 'gap' }), S.sample ? btn(t('sample.clear'), clearSample, 'small', { disabled: U.busy.has('sample') }) : btn([U.busy.has('sample') && spin(), t('sample.load')], loadSample, 'small', { disabled: U.busy.has('sample') }))))
}
async function saveSettings(w, max, badMax) {
  const d = w.draft
  w.tried = true
  if (badMax || d.depts.some((x) => !x.name.trim()) || d.ranks.some((x) => !x.name.trim() || !x.abbr.trim())) return showBad(w)
  const { ranks, depts, limit, max_moves, ...rest } = changesOf(w)
  const plain = { ...rest, ...((limit !== undefined || max_moves !== undefined) && { max_moves: d.limit ? max : null }) }
  const fresh = (x) => typeof x.id === 'string', clean = (x) => ({ ...(!fresh(x) && { id: x.id }), name: x.name.trim() })
  const step = async (method, args) => { const out = await call(method, args); if (out?.bad) throw Object.assign(new Error('bad'), { bad: out.bad }) }
  const done = await run(async () => {
    try {
      const gone = w.was.depts.filter((x) => !d.depts.some((y) => y.id === x.id))
      let idOf = (id) => id
      if (depts) {
        // A new rank may belong to a new department, and a department goes only after its ranks: added first, removed last.
        await step('depts.save', { rows: [...d.depts, ...gone].map(clean) })
        const now = (await call('state')).depts
        idOf = (id) => (typeof id === 'string' ? now[d.depts.findIndex((x) => x.id === id)]?.id : id)
      }
      if (ranks || d.ranks.some((x) => typeof x.dept === 'string')) await step('ranks.save', { rows: d.ranks.map((x) => ({ ...(x.id && { id: x.id }), abbr: x.abbr.trim(), name: x.name.trim(), dept: idOf(x.dept) })) })
      if (gone.length) await step('depts.save', { rows: d.depts.map((x) => ({ id: idOf(x.id), name: x.name.trim() })) })
      if (Object.keys(plain).length) await step('settings.save', { set: plain })
      return true
    } catch (e) { if (!e.bad) throw e; w.bad = e.bad; showBad(w) }
  }, 'settings')
  if (!done) return draw()
  w.dirty = false
  closeWindow(w)
  say(t('settings.saved'))
}
