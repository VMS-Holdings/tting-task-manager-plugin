// The window of settings: who I am, how dates are moved, the notice, ranks and departments, the sample.
const CURRENCIES = ['KRW', 'USD', 'EUR', 'JPY', 'CNY', 'GBP', 'SGD', 'NOK', 'DKK', 'HKD', 'BRL', 'INR', 'PHP', 'AUD', 'CAD', 'CHF']
WINDOWS.settings = (w) => {
  if (!w.dirty && w.rev !== S.rev) w.draft = null
  // The lists are saved whole: what somebody else added, removed or changed meanwhile is not undone by that.
  if (w.draft) for (const k of ['ranks', 'depts']) if (w.was[k] !== S[k]) {
    const at = (list, x) => list.find((y) => y.id === x.id), was = w.was[k], mine = w.draft[k]
    const both = (now, old, my) => Object.fromEntries(Object.keys(now).map((f) => [f, same(old[f], my[f]) ? now[f] : my[f]]))
    w.draft[k] = [...S[k].filter((x) => at(mine, x) || !at(was, x)).map((x) => (at(mine, x) ? both(x, at(was, x), at(mine, x)) : { ...x })), ...mine.filter((x) => !(x.id > 0))]
    w.was[k] = S[k]
  }
  if (!w.draft) openDraft(w, { ...S.settings, rev: S.rev, limit: S.settings.max_moves != null, max_moves: String(S.settings.max_moves ?? 3), ranks: S.ranks, depts: S.depts })
  const d = w.draft, busy = U.busy.has('settings')
  const touch = () => { w.dirty = true; w.bad = null; draw() }
  const set = (k) => (v) => { d[k] = v; touch() }, tick = (k, label) => el('label', { class: 'tick' }, el('input', { type: 'checkbox', id: `set-${k}`, checked: !!d[k], onchange: (e) => set(k)(e.target.checked) }), label)
  const row = (list, x, k) => (e) => { x[k] = e.target.value; touch() }
  const max = toNumber(d.max_moves), badMax = d.limit && !(Number.isInteger(max) && max >= 1)
  const blank = (x) => w.tried && !x.name.trim()
  const money1 = new Intl.DisplayNames(lang, { type: 'currency' })
  const list = (key, label, add, rows) => el('section', { class: 'part-of', key }, el('h3', {}, el('span', {}, label), link([svg('plus', 13), add], () => { d[key].push(key === 'ranks' ? { abbr: '', name: '', dept: d.depts[0]?.id ?? null } : { id: `new${Date.now()}`, name: '' }); touch(); requestAnimationFrame(() => document.querySelector(`#rows-${key} > :last-child input`)?.focus()) }, { id: `add-${key}` })), el('div', { class: 'edit-rows', id: `rows-${key}` }, rows))
  const drop = (key, i, used) => icoBtn('trash', used ? t('settings.in_use') : t('act.delete'), () => { d[key].splice(i, 1); touch() }, { size: 14, disabled: used })
  return dialog({ id: 'settings', title: t('settings.title'), width: 520, foot: [el('span', { class: 'gap' }), btn(t('act.cancel'), closeTop), btn([busy && spin(), t('act.save')], () => saveSettings(w, max, badMax), 'accent', { id: 'settings-save', disabled: !w.dirty || busy })] },
    w.bad?.length > 0 && el('ul', { class: 'trouble', role: 'alert' }, w.bad.map((b) => el('li', {}, badText(b)))),
    el('div', { class: 'grid2' }, field(t('settings.me'), el('input', { id: 'set-me', maxlength: 60, value: d.me, oninput: (e) => set('me')(e.target.value) }), { hint: t('settings.me_hint') }),
      field(t('settings.currency'), select(d.currency, [...new Set([d.currency, ...CURRENCIES])].map((c) => [c, `${c} · ${money1.of(c)}`]), set('currency'), { id: 'set-currency' }))),
    el('section', { class: 'part-of' }, tick('approve_moves', t('settings.approve_moves')),
      el('div', { class: 'line-of' }, el('span', { id: 'max-label' }, t('settings.max_moves')), el('span', { class: 'gap' }), d.limit && el('input', { id: 'set-max', class: 'tiny', inputmode: 'numeric', maxlength: 3, 'aria-labelledby': 'max-label', 'aria-invalid': badMax ? 'true' : null, value: d.max_moves, oninput: (e) => set('max_moves')(e.target.value) }), el('label', { class: 'tick' }, el('input', { type: 'checkbox', id: 'set-no-limit', checked: !d.limit, onchange: (e) => set('limit')(!e.target.checked) }), t('settings.no_limit')))),
    el('section', { class: 'part-of' }, el('div', { class: 'line-of' }, tick('notify', t('settings.notify')), el('span', { class: 'gap' }), el('input', { type: 'time', id: 'set-notify-at', class: 'tiny', disabled: !d.notify, 'aria-label': t('settings.notify_at'), value: d.notify_at, oninput: (e) => set('notify_at')(e.target.value) }))),
    list('depts', t('settings.depts'), t('settings.add_dept'), d.depts.map((x, i) => el('div', { key: x.id }, el('input', { 'aria-invalid': blank(x) ? 'true' : null, maxlength: 40, value: x.name, 'aria-label': t('settings.depts'), oninput: row('depts', x, 'name') }), drop('depts', i, d.ranks.some((r) => r.dept === x.id))))),
    list('ranks', t('settings.ranks'), t('settings.add_rank'), d.ranks.map((x, i) => el('div', { key: x.id ?? `n${i}` }, el('input', { class: 'tiny', 'aria-invalid': w.tried && !x.abbr.trim() ? 'true' : null, maxlength: 5, value: x.abbr, placeholder: t('settings.rank_abbr'), 'aria-label': t('settings.rank_abbr'), oninput: row('ranks', x, 'abbr') }), el('input', { 'aria-invalid': blank(x) ? 'true' : null, maxlength: 60, value: x.name, placeholder: t('settings.rank_name'), 'aria-label': t('settings.rank_name'), oninput: row('ranks', x, 'name') }), select(x.dept, d.depts.map((y) => [y.id, y.name || '-']), (v) => { x.dept = d.depts.find((y) => String(y.id) === v).id; touch() }, { 'aria-label': t('settings.depts') }), drop('ranks', i, x.used)))),
    el('section', { class: 'part-of' }, el('div', { class: 'line-of' }, el('span', {}, t('settings.sample')), el('span', { class: 'gap' }), S.sample ? btn(t('sample.clear'), clearSample, 'small', { disabled: U.busy.has('sample') }) : btn([U.busy.has('sample') && spin(), t('sample.load')], loadSample, 'small', { disabled: U.busy.has('sample') }))))
}
async function saveSettings(w, max, badMax) {
  const d = w.draft
  w.tried = true
  if (badMax || d.depts.some((x) => !x.name.trim()) || d.ranks.some((x) => !x.name.trim() || !x.abbr.trim())) return showBad(w)
  const { ranks, depts, limit, max_moves, ...rest } = changesOf(w)
  const plain = { ...rest, ...((limit !== undefined || max_moves !== undefined) && { max_moves: d.limit ? max : null }) }
  const clean = (x) => ({ ...(x.id > 0 && { id: x.id }), name: x.name.trim() })
  const step = async (method, args) => { const out = await call(method, args); if (out?.bad) throw Object.assign(new Error('bad'), { bad: out.bad }) }
  // New rows get their ids at once: when a later step fails, the next save does not add them again.
  const saveList = async (k, rows, clean) => {
    await step(`${k}.save`, { rows: rows.map(clean) })
    const now = (await call('state'))[k], ids = new Map(rows.map((x, i) => [x.id, now[i].id]))
    rows.forEach((x, i) => { x.id = now[i].id })
    S[k] = w.was[k] = now
    return ids
  }
  const done = await run(async () => {
    try {
      const gone = w.was.depts.filter((x) => !d.depts.some((y) => y.id === x.id))
      if (depts) {
        // A new rank may belong to a new department, and a department goes only after its ranks: added first, removed last.
        const ids = await saveList('depts', [...d.depts, ...gone], clean)
        for (const x of d.ranks) x.dept = ids.get(x.dept) ?? x.dept
      }
      if (ranks) await saveList('ranks', d.ranks, (x) => ({ ...clean(x), abbr: x.abbr.trim(), dept: x.dept }))
      if (gone.length) await saveList('depts', d.depts, clean)
      if (Object.keys(plain).length) await step('settings.save', { set: plain })
      return true
    } catch (e) { if (!e.bad) throw e; w.bad = e.bad; showBad(w) }
  }, 'settings')
  if (!done) return draw()
  w.dirty = false
  closeWindow(w)
  say(t('settings.saved'))
}
