// The agenda: each item opens under its line, with its votes, who takes no part, what is attached and the notes.
const AG = { id: null, open: null, mine: null, was: null, v: null, added: null, notes: false, people: null }
const itemOf = (x) => JSON.parse(JSON.stringify({ title: x.title, kind: x.kind, rule: x.rule, detail: x.detail, memo: x.memo, yes: x.yes, no_: x.no_, abstain: x.abstain, excluded: x.excluded, excluded_why: x.excluded_why, attach: x.attach }))
const itemDirty = () => !!AG.mine && JSON.stringify(AG.mine) !== AG.was
const ruleOf = (r) => (r.as === 'own' ? ruleText(r) : `${t(`item.${r.as}`)} (${ruleText(r)})`)

STEPS.agenda = {
  dirty: () => itemDirty() || !!AG.added?.trim(),
  left() { Object.assign(AG, { id: null }) },
  async load(meeting) {
    if (AG.id !== meeting) Object.assign(AG, { id: meeting, open: null, mine: null, added: null, notes: false })
    const [d, c] = await Promise.all([call('agenda.list', { meeting }), AG.open ? call('check', { meeting }) : null])
    if (c) AG.people = c.people
    return d
  },
  draw(d) {
    const x = d.items.find((i) => i.id === AG.open)
    if (!x) AG.open = AG.mine = null
    else if (!itemDirty()) { const mine = itemOf(x); Object.assign(AG, { mine, was: JSON.stringify(mine), v: x.v }) }
    const can = !locked()
    const adding = AG.added !== null
    return [h('section', { class: 'card' },
      h('header', {}, h('h2', {}, t('item.title')), can && [d.items.length > 0 && btn([svg('spark', 14), t('item.notes')], () => { AG.notes = !AG.notes; redraw() }, 's', { id: 'notes', 'aria-expanded': AG.notes }), btn(t('item.defaults'), () => change(() => call('items.defaults', { meeting: U.id }), { said: (o) => (o.n ? t('said.added', { n: o.n }) : t('said.nothing_new')) }), 's', { id: 'defaults' }), btn([svg('plus', 14), t('item.add')], () => { AG.added = ''; redraw(); byId('new-item')?.focus() }, 's main', { id: 'add-item' })]),
      can && AG.notes && d.items.length > 0 && notesPanel(d.items),
      d.items.length ? h('ol', { class: 'agenda' }, d.items.map((i) => itemRow(i, d.items.length, d))) : !adding && empty(t('item.empty')),
      adding && h('form', { class: 'adder one', onsubmit: (e) => { e.preventDefault(); addItem() } }, field(t('item.name'), input(AG.added, { id: 'new-item', maxlength: 100, oninput: (e) => { AG.added = e.target.value } })), btn(t('act.cancel'), () => { AG.added = null; redraw() }, 's'), h('button', { type: 'submit', class: 'btn s main', id: 'new-item-save' }, t('act.add')))),
    d.items.length > 0 && h('section', { class: 'card below' }, h('header', {}, h('h2', {}, t('item.results')), btn([svg('download', 14), t('act.download')], () => download('export', { what: 'results', meeting: U.id }), 's', { id: 'export-results' })),
      table([[t('item.no_col'), 'r'], t('item.name'), t('item.rule'), [t('item.yes'), 'r'], [t('item.no'), 'r'], [t('item.abstain'), 'r'], t('item.result')], d.items.map((i) => h('tr', {}, h('td', { class: 'num r' }, i.no), h('td', {}, i.title), h('td', { class: 'small' }, i.kind === 'vote' ? ruleOf(i.rule) : t(`item.${i.kind}`)), ['yes', 'no_', 'abstain'].map((k) => h('td', { class: 'num r' }, i[k] === null ? '–' : comma(i[k]))), h('td', {}, resultChip(i.result))))))]
  },
}
async function addItem() {
  const title = AG.added.trim()
  if (!title) return byId('new-item')?.focus()
  if (itemDirty() && !(await confirmAsk(t('leave.title'), t('leave.body'), t('leave.yes'), true))) return
  await change(async () => {
    const out = await call('row.save', { what: 'item', meeting: U.id, row: { title, kind: 'vote', rule: { as: 'ordinary' } } })
    Object.assign(AG, { added: null, open: out.id, mine: null })
    TYPED.field = null
    return out
  }, { said: t('said.saved') })
}
async function openItem(id) {
  if (itemDirty() && !(await confirmAsk(t('leave.title'), t('leave.body'), t('leave.yes'), true))) return
  Object.assign(AG, { open: AG.open === id ? null : id, mine: null })
  await refresh()
}
function itemRow(i, n, d) {
  const move = (by) => change(() => call('items.move', { id: i.id, by }))
  const on = AG.open === i.id
  return h('li', { 'data-id': `item-${i.id}` }, h('div', { class: 'item' }, h('span', { class: 'no num' }, i.no), h('button', { type: 'button', class: 'name', 'aria-expanded': on, onclick: () => openItem(i.id) }, i.title),
    i.kind === 'vote' && i.yes !== null && h('span', { class: 'dim small num tallyed' }, `${i.yes}/${i.no_ ?? '–'}/${i.abstain ?? '–'}`), i.kind === 'vote' ? resultChip(i.result) : chip(t(`item.${i.kind}`)),
    !locked() && h('span', { class: 'moves' }, icoBtn('up', t('item.up', { name: i.title }), () => move(-1), { disabled: i.no === 1 }), icoBtn('down', t('item.down', { name: i.title }), () => move(1), { disabled: i.no === n }), icoBtn('x', t('item.remove', { name: i.title }), () => change(() => call('rows.remove', { what: 'item', meeting: U.id, ids: [i.id] }), { said: t('said.removed') })))), on && itemPanel(i, d))
}
function itemPanel(i, d) {
  const mine = AG.mine
  const off = locked()
  const touch = () => byId('item-foot')?.replaceChildren(...foot())
  const set = (key, v, again) => { mine[key] = v; again ? redraw() : touch() }
  const foot = () => [btn(t('act.cancel'), () => { AG.mine = null; TYPED.field = null; redraw() }, 's', { disabled: !itemDirty() }), btn(t('act.save'), () => saveItem(i), 's main', { id: 'item-save', disabled: !itemDirty() })]
  const kind = async (v) => {
    if (mine.kind === 'vote' && v !== 'vote' && [mine.yes, mine.no_, mine.abstain].some((x) => x !== null)) {
      if (!(await confirmAsk(t('item.drop_votes'), t('item.drop_votes_body'), t('item.drop_votes_yes'), true))) return redraw()
      Object.assign(mine, { yes: null, no_: null, abstain: null })
    }
    set('kind', v, true)
  }
  const number = (key, label) => field(label, input(mine[key], { id: `v-${key}`, type: 'number', min: 0, step: 1, disabled: off, oninput: (e) => set(key, e.target.value === '' ? null : Number(e.target.value)) }))
  const rules = M.meeting.rules
  const asRule = (as) => ({ as, ...(as === 'own' ? { t: 'majority', of: 'present' } : isBoard() ? rules.board_vote : rules[as]) })
  const rest = i.present - (mine.yes ?? 0) - (mine.no_ ?? 0)
  const counted = M.tally.state === 'met' && !M.tally.open
  const attach = (a) => set('attach', [...mine.attach, a], true)
  return h('div', { class: 'open' },
    h('div', { class: 'grid' }, field(t('item.name'), input(mine.title, { id: 'i-title', maxlength: 100, disabled: off, oninput: (e) => set('title', e.target.value) }), { cls: 'wide' }),
      field(t('item.kind'), select(mine.kind, ['report', 'vote', 'discuss', 'other'].map((k) => [k, t(`item.${k}`)]), { id: 'i-kind', disabled: off, onchange: (e) => kind(e.target.value) })),
      mine.kind === 'vote' && field(t('item.rule'), select(mine.rule.as, ['ordinary', 'special', 'own'].map((k) => [k, k === 'own' ? t('item.own') : `${t(`item.${k}`)} (${ruleText(asRule(k))})`]), { id: 'i-rule', disabled: off, onchange: (e) => set('rule', asRule(e.target.value), true) }), { hint: i.hint && mine.rule.as === 'ordinary' ? t('item.hint') : null }),
      mine.kind === 'vote' && mine.rule.as === 'own' && h('div', { class: 'rule wide' }, select(mine.rule.of, ['present', 'all'].map((x) => [x, t(`rules.of_${x}`)]), { id: 'i-of', disabled: off, 'aria-label': t('item.rule'), onchange: (e) => set('rule', { ...mine.rule, of: e.target.value }) }),
        select(mine.rule.t, [['majority', t('rules.majority')], ['fraction', t('rules.fraction')]], { id: 'i-t', disabled: off, 'aria-label': t('item.own'), onchange: (e) => set('rule', { as: 'own', t: e.target.value, of: mine.rule.of, ...(e.target.value === 'fraction' ? { a: 2, b: 3 } : {}) }, true) }),
        mine.rule.t === 'fraction' && h('span', { class: 'frac' }, ['a', 'b'].map((k, at) => [at ? '/' : null, input(mine.rule[k], { id: `i-${k}`, type: 'number', min: 1, max: 100, disabled: off, 'aria-label': t(`rules.${k}`), oninput: (e) => { if (e.target.value) set('rule', { ...mine.rule, [k]: Number(e.target.value) }) } })])))),
    mine.kind === 'vote' && [h('div', { class: 'votes' }, number('yes', t('item.yes')), number('no_', t('item.no')), number('abstain', t('item.abstain')),
      !off && [btn(t('item.all_yes'), () => { Object.assign(mine, { yes: i.present, no_: 0, abstain: 0 }); redraw() }, 's', { id: 'all-yes', disabled: !counted }), btn(t('item.rest_abstain'), () => { Object.assign(mine, { yes: mine.yes ?? 0, no_: mine.no_ ?? 0, abstain: rest }); redraw() }, 's', { id: 'rest-abstain', disabled: !counted || rest < 0 })]),
      h('p', { class: 'dim small num' }, [counted ? t('item.present', { n: i.present }) : t('result.open'), i.need !== null && t('item.need', { n: i.need }), i.missing > 0 && t('item.missing', { n: i.missing })].filter(Boolean).join(' · ')),
      h('div', { class: 'f' }, h('h4', {}, t('item.excluded')), mine.excluded.length > 0 && h('div', { class: 'line' }, mine.excluded.map((p) => h('span', { class: 'chip' }, nameNo(p), !off && h('button', { type: 'button', class: 'chipx', 'aria-label': `${t('act.remove')}: ${p.name}`, onclick: () => set('excluded', mine.excluded.filter((e) => e.id !== p.id), true) }, svg('x', 12))))),
        !off && picker(t('item.excluded_add'), (AG.people ?? []).filter((p) => !mine.excluded.some((e) => e.id === p.id)), (p) => set('excluded', [...mine.excluded, { id: p.id, no: p.no, name: p.name }], true), { id: 'i-exclude' }),
        mine.excluded.length > 0 && field(t('item.excluded_why'), input(mine.excluded_why, { id: 'i-why', maxlength: 500, disabled: off, oninput: (e) => set('excluded_why', e.target.value) })))],
    field(t('item.detail'), h('textarea', { id: 'i-detail', rows: 2, maxlength: 5000, disabled: off, value: mine.detail, oninput: (e) => set('detail', e.target.value) })),
    field(t('item.memo'), h('textarea', { id: 'i-memo', rows: 4, maxlength: 20000, disabled: off, value: mine.memo, oninput: (e) => set('memo', e.target.value) })),
    h('div', { class: 'f' }, h('h4', {}, t('item.attach')), h('div', { class: 'line' }, mine.attach.map((a, at) => h('span', { class: 'chip' }, a.name || t('doc.accounts_name'), !off && h('button', { type: 'button', class: 'chipx', 'aria-label': `${t('act.remove')}: ${a.name}`, onclick: () => set('attach', mine.attach.filter((_, k) => k !== at), true) }, svg('x', 12)))),
      !off && select('', [['', t('item.attach_add')], ...d.previous.map((p) => [`p${p.id}`, `${t('item.attach_previous')}: ${p.name}`]), ...(mine.attach.some((a) => a.kind === 'accounts') ? [] : [['accounts', t('item.attach_accounts')]]), ['named', t('item.attach_named')]], { id: 'i-attach', 'aria-label': t('item.attach_add'), class: 'fit', onchange: (e) => {
        const v = e.target.value
        if (v === 'accounts') attach({ kind: 'accounts', name: t('doc.accounts_name'), meeting: null })
        else if (v === 'named') askName((name) => attach({ kind: 'named', name, meeting: null }))
        else if (v) { const p = d.previous.find((y) => `p${y.id}` === v); attach({ kind: 'previous', name: t('doc.title', { name: p.name }), meeting: p.id }) }
      } }))),
    !off && h('div', { class: 'foot', id: 'item-foot' }, foot()))
}
/** The name of a paper that is only mentioned. */
function askName(done) {
  let name = ''
  const ok = () => { if (!name.trim()) return byId('attach-name').focus(); box.close(true); done(name.trim()) }
  const box = dialog({ title: t('item.attach_named'), body: h('form', { onsubmit: (e) => { e.preventDefault(); ok() } }, field(t('item.attach_name'), input('', { id: 'attach-name', maxlength: 100, oninput: (e) => { name = e.target.value } }))), foot: [btn(t('act.cancel'), () => box.close(true)), btn(t('act.add'), ok, 'main')], onclose: redraw })
}
async function saveItem(i) {
  const mine = AG.mine
  const word = (list) => (list ?? []).map((x) => x.name).join(', ')
  const labels = { title: [t('item.name')], kind: [t('item.kind'), (v) => t(`item.${v}`)], rule: [t('item.rule'), ruleOf], detail: [t('item.detail')], memo: [t('item.memo')], yes: [t('item.yes')], no_: [t('item.no')], abstain: [t('item.abstain')], excluded: [t('item.excluded'), word], excluded_why: [t('item.excluded_why')], attach: [t('item.attach'), word] }
  await change(async () => {
    const out = await saveOver({ was: { v: AG.v }, mine, labels, send: (v, fresh) => call('row.save', { what: 'item', meeting: U.id, id: fresh ? undefined : i.id, v, row: { ...mine, excluded: mine.excluded.map((e) => e.id) } }) })
    AG.mine = null
    TYPED.field = null
    return out ?? { conflict: true }
  }, { said: t('said.saved') })
}

// ---------- the notes of the meeting ----------
function notesPanel(items) {
  const me = job('notes') ?? {}
  const box = (JOBS[`notes-text:${U.id}`] ??= { text: '' })
  const go = () => {
    if (!box.text.trim()) return byId('notes-text')?.focus()
    box.used = {}
    askModel('notes', () => call('ai.notes', { meeting: AG.id, text: box.text }))
  }
  const votes = (x) => [x.yes, x.no_, x.abstain]
  const three = (key, x) => { const [yes, no, abstain] = votes(x).map((n) => (n === null ? '–' : String(n))); return t(key, { yes, no, abstain }) }
  const fill = (list) => change(async () => {
    const out = await call('items.fill', { meeting: U.id, stamp: me.out.stamp, rows: list.map(({ id, memo, yes, no_, abstain }) => ({ id, memo, yes, no_, abstain })) })
    if (!out.changed) for (const x of list) box.used[x.id] = true
    return out
  }, { said: t('said.saved') }).then((out) => { if (out?.changed) say(t('notes.stale')); redraw() })
  const out = me.out
  const left = out?.items.filter((x) => !box.used?.[x.id]) ?? []
  return h('div', { class: 'open notes', id: 'notes-panel' }, h('h3', {}, t('notes.title')), h('p', { class: 'dim small' }, t('notes.hint')),
    me.busy ? busyNote(t('notes.busy'), 'notes') : [h('textarea', { id: 'notes-text', rows: 5, 'aria-label': t('notes.paste'), value: box.text, oninput: (e) => { box.text = e.target.value } }), h('div', { class: 'line' }, h('span', { class: 'dim small grow' }, t('notes.sent')), btn([svg('spark', 14), t('notes.go')], go, 's main', { id: 'notes-go' }))],
    me.error && note('stop', me.error),
    out && [out.by === 'rules' && note('stop', t('notes.rules'), h('span', { class: 'gap' }), btn(t('act.retry'), go, 's', { id: 'notes-retry' })), out.by !== 'rules' && out.failed_parts > 0 && note('wait', t('notes.part', { n: out.failed_parts })),
      out.stale ? note('wait', t('notes.stale')) : !out.items.length ? h('p', {}, t('notes.none')) : [
        h('ul', { class: 'quotes', id: 'notes-found' }, out.items.map((x) => {
          const i = items.find((y) => y.id === x.id)
          if (!i) return null
          const has = votes(x).some((n) => n !== null)
          return h('li', { 'data-id': `note-${x.id}` }, h('div', { class: 'line' }, h('b', { class: 'grow' }, `${i.no}. ${i.title}`), has && [h('span', { class: 'dim small num' }, three('notes.now', i)), chip(three('notes.found', x), 'going num')], btn(t(box.used?.[x.id] ? 'act.used' : 'notes.put'), () => fill([x]), 's', { disabled: !!box.used?.[x.id], 'aria-label': `${t('notes.put')}: ${i.title}` })),
            x.memo && h('p', { class: 'pre' }, x.memo), has && h('p', { class: 'dim small' }, `${t('notes.from')}: ${x.quote}`))
        })), left.length > 1 && h('div', { class: 'line' }, h('span', { class: 'gap' }), btn(t('notes.put_all'), () => fill(left), 's main', { id: 'notes-all' }))],
      out.rest && [h('h4', {}, t('notes.rest')), h('p', { class: 'dim small pre' }, out.rest)]])
}
