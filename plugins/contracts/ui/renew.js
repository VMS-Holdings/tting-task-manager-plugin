// Contracts to renew or end, and the rules that bring them here.
const Renew = { tab: 'wait', folder: null, sort: 'due', picked: new Set() }
const WAYS = ['renew', 'end', 'other']
const whenBox = (w) => h('div', { class: 'when' + (w.dleft == null ? '' : w.dleft < 0 ? ' past' : w.dleft <= 7 ? ' near' : '') }, h('b', {}, dtext(w.dleft)), w.due && h('small', {}, w.due.slice(5)))

SCREENS.renew = {
  load: () => call('works.list', { tab: Renew.tab, folder: Renew.folder, sort: Renew.sort }),
  draw(d) {
    Renew.picked = new Set([...Renew.picked].filter((id) => d.rows.some((w) => w.id === id)))
    const tab = (id, text) => h('button', { class: 'tab', type: 'button', role: 'tab', id: 'renew-' + id, 'aria-selected': String(Renew.tab === id), onclick: () => { Renew.tab = id; Renew.picked.clear(); reread() } }, text)
    return [topBar(t('menu.renew'), t('common.count', { n: Renew.tab === 'done' ? d.done : d.wait })),
      h('div', { class: 'body' },
        h('div', { class: 'tabs', role: 'tablist' }, tab('wait', t('renew.wait_n', { n: d.wait })), tab('done', t('renew.done_n', { n: d.done })), h('span', { class: 'gap' }),
          h('div', { class: 'row tabtools' },
            tool('box', S.folders.find((f) => f.id === Renew.folder)?.name ?? t('cal.all_folders'), (e) => menu(e.currentTarget, [{ text: t('cal.all_folders'), on: !Renew.folder, run: () => { Renew.folder = null; reread() } }, null, ...S.folders.map((f) => ({ icon: 'box', text: f.name, on: Renew.folder === f.id, run: () => { Renew.folder = f.id; reread() } }))]), { on: !!Renew.folder }),
            Renew.tab === 'wait' && tool('sort', t('renew.sort_' + Renew.sort), (e) => menu(e.currentTarget, ['due', 'new'].map((k) => ({ text: t('renew.sort_' + k), on: Renew.sort === k, run: () => { Renew.sort = k; reread() } })))),
            btn(t('renew.rules'), () => go('rules'), 's', { id: 'rules', icon: 'gear' }))),
        h('div', { class: 'jobs' }, d.rows.length ? d.rows.map(Renew.tab === 'wait' ? workRow : doneRow)
          : Renew.tab === 'done' ? empty(t('renew.done_none'), t('renew.done_none_text'))
            : empty(t('renew.none'), d.next ? t('renew.next', { name: d.next.name, date: d.next.date }) : t('renew.none_text'), btn(t('renew.rules'), () => go('rules'))))),
      Renew.picked.size > 0 && h('div', { class: 'pick' }, h('b', {}, t('renew.picked', { n: Renew.picked.size })), btn(t('renew.many_renew'), () => settleMany(d.rows, 'renew'), 's'), btn(t('renew.many_end'), () => settleMany(d.rows, 'end'), 's'), icoBtn('x', t('common.close'), () => { Renew.picked.clear(); reread() }, 's'))]
  },
}
const workRow = (w) => h('div', { class: 'card job', 'data-id': w.id }, h('input', { type: 'checkbox', checked: Renew.picked.has(w.id), 'aria-label': t('renew.pick', { name: w.name }), onchange: (e) => { Renew.picked[e.target.checked ? 'add' : 'delete'](w.id); reread() } }),
  whenBox(w), h('div', { class: 'jobtext' }, h('button', { class: 'link', type: 'button', onclick: () => go('detail', { id: w.contract }) }, clip(w.name)), h('p', { class: 'sub clip2' }, w.about), h('p', { class: 'tiny' }, [S.folders.find((f) => f.id === w.folder)?.name, w.rule_name].filter(Boolean).join(' · '))),
  btn(t('renew.settle'), () => openWork(w.id), '', { 'data-work': w.id }))
const doneRow = (w) => h('div', { class: 'card job', 'data-id': w.id }, h('div', { class: 'when' }, h('b', {}, w.way === 'renew' ? svg('renew', 20) : svg(w.way === 'end' ? 'minus' : 'tick', 20))),
  h('div', { class: 'jobtext' }, h('button', { class: 'link', type: 'button', onclick: () => go('detail', { id: w.contract }) }, clip(w.name)), h('p', { class: 'sub' }, t('renew.did_' + w.way), ' · ', t('common.by.' + w.by), ' · ', when(w.at)), w.title && h('p', { class: 'tiny clip2' }, w.title)),
  w.way === 'renew' ? h('span', { class: 'num strong' }, t('renew.until', { date: w.new_end })) : w.way === 'end' ? pill(t('common.status.ended')) : null)

/** What came back from settling: some may have changed meanwhile. */
function settled(out) {
  if (out.failed?.length) say(t('renew.failed', { name: out.failed[0].name, why: t(out.failed[0].why), n: out.failed.length }), { error: true, ms: 8000 })
  else if (out.done_already?.length) say(t('renew.already'), { error: true })
  else if (out.n) say(t('renew.settled', { n: out.n }))
}
async function settleMany(rows, way) {
  const mine = rows.filter((w) => Renew.picked.has(w.id))
  if (!(await confirmAsk(t('renew.ask_' + way, { n: mine.length }), [t(way === 'end' ? 'renew.ask_end_text' : 'renew.ask_renew_text'), t('renew.no_undo')].join(' '), t('renew.go_' + way)))) return
  const out = await act(async () => {
    const all = await Promise.all(mine.map((w) => call('works.get', { id: w.id })))
    return call('works.settle', { items: all.map((w) => ({ id: w.id, way, new_end: way === 'renew' ? w.suggest : '', title: way === 'renew' ? w.suggest_title : t('renew.end_title'), body: way === 'renew' ? w.suggest_body : t('renew.end_body', { date: w.ends || S.today }), was_end: w.ends })) })
  })
  if (!out) return
  Renew.picked.clear()
  if (out.changed.length) say(t('renew.changed_many', { n: out.changed.length }), { error: true, ms: 8000 }); else settled(out)
  reread()
}

/** The panel where one is settled. Works from the list and from a contract. */
async function openWork(id) {
  let w = await act(() => call('works.get', { id }))
  if (!w) return reread()
  const form = { way: 'renew', new_end: w.suggest ?? '', title: w.suggest_title, body: w.suggest_body }
  let touched = false, busy = false, bad = '', told = '', thinking = w.job
  const write = (k, v) => { form[k] = v; touched = true }
  const choose = (way) => {
    const mine = { renew: [w.opinion?.title || w.suggest_title, w.opinion?.body || w.suggest_body], end: [t('renew.end_title'), t('renew.end_body', { date: w.ends || S.today })], other: ['', ''] }
    if (!touched || !form.body) [form.title, form.body] = mine[way]
    form.way = way
    bad = ''
    panel.redraw()
  }
  const think = async () => {
    try {
      thinking = (await call('works.opinion', { id })).job
      panel.redraw()
      await job(thinking)
      const now = await call('works.get', { id })
      if (!touched && form.way === 'renew' && now.opinion?.body) { form.title = now.opinion.title || form.title; form.body = now.opinion.body }
      w = now
      thinking = null
    } catch (e) { thinking = null; told = errorText(e) }
    if (panel.box.isConnected) panel.redraw()
  }
  const settle = async () => {
    if (busy) return
    bad = ''
    if (form.way === 'renew' && (!form.new_end || (w.ends && form.new_end <= w.ends))) { bad = t('error.new_end'); panel.redraw(); return byId('new-end')?.focus() }
    if (!(await confirmAsk(t('renew.ask_one_' + form.way, { name: w.name }), [form.way === 'renew' ? t('renew.ask_one_renew_text', { from: w.ends || t('common.no_end'), to: form.new_end }) : t(form.way === 'end' ? 'renew.ask_end_text' : 'renew.ask_other_text'), t('renew.no_undo')].join(' '), t('renew.go_' + form.way)))) return
    busy = true; panel.redraw()
    const out = await act(() => call('works.settle', { items: [{ id, way: form.way, new_end: form.way === 'renew' ? form.new_end : '', title: form.title.trim(), body: form.body.trim(), was_end: w.ends }] }))
    busy = false
    if (!out) return panel.redraw()
    if (out.changed.length) { w = await call('works.get', { id }); form.new_end = out.changed[0].new_end ?? ''; told = t('renew.changed'); return panel.redraw() }
    touched = false
    await panel.close()
    settled(out)
    reread()
  }
  const way = (k) => h('label', { class: 'opt' + (form.way === k ? ' on' : '') }, h('input', { type: 'radio', name: 'way', checked: form.way === k, value: k, onchange: () => choose(k) }), h('span', {}, k === 'end' && w.ends ? t('renew.way_end_at', { date: w.ends }) : t('renew.way_' + k), h('small', {}, t(`renew.way_${k}_text`))))
  const panel = drawer(w.name, () => [
    told && h('p', { class: 'confirm' }, svg('warn'), told),
    h('div', { class: 'row' }, dday(w.dleft ?? null), h('span', { class: 'sub' }, w.due ? t('renew.due', { date: w.due }) : t('renew.no_due'))),
    h('div', { class: 'sum' }, thinking ? h('div', { class: 'row' }, spin(), t('renew.thinking'), h('span', { class: 'gap' }), link(t('common.stop'), () => act(() => call('jobs.stop', { id: thinking }))))
      : w.opinion ? [h('p', {}, svg('spark', 14), ' ', w.opinion.text), h('div', { class: 'row', style: 'margin-top:6px' }, (w.opinion.places ?? []).map((p) => link(t('renew.see', { place: p.place || t('renew.text') }), () => go('detail', { id: w.contract, quote: p.quote, file: p.file }))), h('span', { class: 'gap' }), link(t('renew.think_again'), think)), h('p', { class: 'tiny', style: 'margin-top:6px' }, t('common.ai_note'))]
        : h('div', { class: 'row' }, h('span', { class: 'gap' }, t('renew.no_opinion')), btn(t('renew.think'), think, 's', { icon: 'spark', id: 'think' }))),
    h('div', { class: 'field', role: 'radiogroup', 'aria-label': t('renew.way') }, h('span', { class: 'lab' }, t('renew.way')), WAYS.map(way)),
    form.way === 'renew' && h('div', { class: 'ends' }, field(t('renew.now_end'), h('input', { value: w.ends || t('common.no_end'), disabled: true })), svg('arrow'), field(t('renew.new_end'), h('input', { type: 'date', id: 'new-end', value: form.new_end, 'aria-invalid': bad ? 'true' : null, oninput: (e) => { write('new_end', e.target.value); if (bad) { bad = ''; e.target.removeAttribute('aria-invalid'); panel.box.querySelector('.bad[role=alert]')?.remove() } } }))),
    bad && h('p', { class: 'bad', role: 'alert' }, bad),
    form.way === 'renew' && w.notice_lost && h('p', { class: 'tiny' }, t('renew.notice_lost')),
    field(t('renew.title'), h('input', { value: form.title, maxlength: 120, oninput: (e) => write('title', e.target.value) })),
    field(t('renew.body'), h('textarea', { rows: 4, value: form.body, maxlength: 12000, oninput: (e) => write('body', e.target.value) })),
  ], { footer: (close) => [btn(t('common.close'), () => close(false)), btn([busy && spin(), t('renew.go_' + form.way)], settle, 'main', { id: 'settle', disabled: busy })], before: async () => !touched || confirmAsk(t('common.leave'), t('common.leave_text'), t('common.leave_ok'), true) })
}

// ---------- rules ----------
SCREENS.rules = {
  nav: 'renew',
  load: () => call('rules.list'),
  draw: (d) => [h('header', { class: 'top' }, icoBtn('left', t('common.back'), () => back('renew')), h('h1', {}, t('renew.rules')), h('span', { class: 'gap' }), btn(t('renew.rule_add'), () => openRule(null), 'main', { id: 'rule-add', icon: 'plus', disabled: d.rows.length >= 50 })),
    h('div', { class: 'body' }, h('p', { class: 'sub', style: 'margin-bottom:12px' }, t('renew.rules_text')),
      d.rows.length ? h('div', { class: 'cards' }, d.rows.map((r) => h('div', { class: 'card alert' + (r.active ? '' : ' offed'), 'data-id': r.id },
        h('div', { class: 'gap' }, h('button', { class: 'link', type: 'button', 'data-rule': r.id, onclick: () => openRule(r) }, clip(r.name)), h('p', { class: 'sub' }, ruleWords(r)), r.auto && h('p', { class: 'tiny' }, t('renew.auto_on')), r.why && h('p', { class: 'bad' }, t(r.why)),
          r.late > 0 && h('p', { class: 'row tiny late' }, t('renew.rule_late', { n: r.late }), btn(t('renew.rule_bring'), async () => { const out = await run(() => call('rules.bring', { id: r.id })); if (out) say(t('detail.raised')) }, 's', { 'data-bring': r.id }))),
        toggle(r.active, t('renew.rule_on', { name: r.name }), async (v) => { if (v && r.auto && !(await confirmAsk(t('renew.auto_ask'), t('renew.auto_text'), t('renew.auto_ok')))) return reread(); const out = await run(() => call('rules.toggle', { id: r.id, active: v })); if (out) say(v && out.passed ? t('renew.rule_passed', { n: out.passed }) : t(v ? 'renew.rule_is_on' : 'renew.rule_is_off')) }),
        icoBtn('trash', t('common.delete'), async () => { if (await confirmAsk(t('renew.rule_delete', { name: r.name }), t('common.no_undo'), t('common.delete'), true)) run(() => call('rules.delete', { id: r.id })) }))))
        : empty(t('renew.rules_none'), t('renew.rules_none_text'), btn(t('renew.rule_add'), () => openRule(null), 'main')))],
}
const scopeWords = (p) => [p.folder ? S.folders.find((f) => f.id === p.folder)?.name : t('cal.all_folders'), p.type ? S.types.find((f) => f.id === p.type)?.name : t('alerts.all_types')].filter(Boolean).join(' · ')
const pointWords = (p) => (p.side === 'on' || !Number(p.n) ? t('alerts.on_day') : t('alerts.n_' + p.side, { n: Number(p.n) }))
const ruleWords = (r) => `${scopeWords(r)} · ${r.key === 'due' ? t('renew.due_key') : fieldName(r.key)} ${pointWords(r)}`
function openRule(old) {
  const r = structuredClone(old ?? { name: '', kind: 'renew', folder: null, type: null, filter: null, key: 'due', n: 30, side: 'before', about: '', auto: false, active: true })
  const was = JSON.stringify(r)
  let look = null, asking = 0
  const ahead = async () => { const mine = ++asking; try { const d = await call('rules.preview', r); if (mine === asking && look) putIn(look, t('renew.ahead', { n: d.count }), d.passed > 0 && ' ' + t('renew.passed', { n: d.passed })) } catch { if (look) putIn(look, '') } }
  const save = async () => {
    r.name = r.name.trim()
    if (!r.name) { say(t('error.name_empty'), { error: true }); return byId('rule-name').focus() }
    if (r.auto && !old?.auto && !(await confirmAsk(t('renew.auto_ask'), t('renew.auto_text'), t('renew.auto_ok')))) return
    const out = await act(async () => {
      const d = await call('rules.save', { ...r, was: old ?? undefined })
      return d.conflict ? ((await clash(ruleWords(d.conflict.now), ruleWords(r))) ? call('rules.save', { ...r, was: d.conflict.now }) : { kept: true }) : d
    })
    if (!out) return
    await panel.close()
    if (!out.kept) say(out.passed ? t('renew.rule_passed', { n: out.passed }) : t('common.saved'))
    reread()
  }
  const set = (k, v, again) => { r[k] = v; if (again) panel.redraw(); ahead() }
  const panel = drawer(old ? old.name : t('renew.rule_add'), () => {
    look = h('p', { class: 'sum', role: 'status' })
    setTimeout(ahead)
    return [
      field(t('common.name'), h('input', { id: 'rule-name', value: r.name, maxlength: 80, oninput: (e) => { r.name = e.target.value } })),
      h('div', { class: 'field' }, h('span', { class: 'lab' }, t('renew.kind')), h('div', { class: 'row' }, ['renew', 'do'].map((k) => h('label', { class: 'row' }, h('input', { type: 'radio', name: 'kind', checked: r.kind === k, onchange: () => { r.kind = k; if (k === 'do') { r.auto = false; if (r.key === 'due') r.key = 'ends' } panel.redraw() } }), t('renew.kind_' + k))))),
      h('div', { class: 'pair' }, field(t('alerts.folder'), select(r.folder, [['', t('cal.all_folders')], ...S.folders.map((f) => [f.id, f.name])], (v) => set('folder', Number(v) || null))), field(t('alerts.type'), select(r.type, [['', t('alerts.all_types')], ...S.types.map((f) => [f.id, f.name])], (v) => set('type', Number(v) || null)))),
      h('div', { class: 'field' }, h('span', { class: 'lab' }, t('renew.more')), filterEditor(r.filter, (f) => set('filter', f))),
      field(t('renew.when'), select(r.key, [...(r.kind === 'renew' ? [['due', t('renew.due_key')]] : []), ...dateFields().map((f) => [f.key, f.name])], (v) => set('key', v))),
      h('div', { class: 'point' }, unitBox(r.side === 'on' ? 0 : r.n, t('alerts.days'), (n) => { r.n = Math.min(180, n); r.side = !r.n ? 'on' : r.side === 'on' ? 'before' : r.side; ahead() }, { max: 180, label: t('alerts.days_label'), done: () => panel.redraw() }), select(r.side, ['before', 'on', 'after'].map((k) => [k, t('alerts.' + k)]), (v) => { r.side = v; if (v !== 'on' && !r.n) r.n = 1; set('side', v, true) }, { 'aria-label': t('alerts.side') })),
      field(t('renew.about'), h('textarea', { rows: 2, value: r.about, maxlength: 1000, oninput: (e) => { r.about = e.target.value } }), { hint: t('renew.about_hint') }),
      r.kind === 'renew' && h('label', { class: 'opt' }, h('input', { type: 'checkbox', checked: r.auto, onchange: (e) => { r.auto = e.target.checked } }), h('span', {}, t('renew.auto'), h('small', {}, t('renew.auto_text')))),
      look]
  }, { footer: (close) => [btn(t('common.cancel'), () => close(false)), btn(t('common.save'), save, 'main', { id: 'rule-save' })], before: async () => JSON.stringify(r) === was || confirmAsk(t('common.leave'), t('common.leave_text'), t('common.leave_ok'), true) })
}
