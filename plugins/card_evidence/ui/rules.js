// What each purpose needs: kinds of proof, by the kind of card, and the fields to fill in. Everything is saved as it is chosen.

const CARD_KINDS = ['corp', 'personal', 'other']
/** One of a few. `options`: [value, text]. */
const segment = (options, value, on, label) => h('div', { class: 'seg', role: 'group', 'aria-label': label }, options.map(([v, text]) => h('button', { type: 'button', 'aria-pressed': v === value, onclick: () => v !== value && on(v) }, text)))
const purposeNow = () => S.purposes.find((p) => p.id === U.purpose) ?? S.purposes[0]
/** A checkbox cannot be left empty by mistake, so not deductible is never required. */
const showsOf = (key) => [['off', t('rules.off')], ['shown', t('rules.shown')], ...(key === 'nondeduct' ? [] : [['required', t('rules.required')]])]
function ruleText(name, v) {
  if (name === 'proofs') return Object.keys(v).map((k) => t('proof.' + k)).join(', ') || t('field.none')
  if (name === 'fields') return v.map((f) => `${t('field.' + f.key)} ${t('rules.' + f.show)}`).join(', ')
  return name === 'star' ? t(v ? 'cards.with' : 'cards.without') : v
}
async function savePurpose(p, set, force = false, base = Object.fromEntries(Object.keys(set).map((k) => [k, p[k]]))) {
  const out = await run(async () => {
    const got = await call('purpose.save', { id: p.id, base, set, force })
    U.ruleConflict = got.conflict ? { id: p.id, conflict: got.conflict, set } : null
    return got
  })
  if (out && !out.conflict) say(t('rules.changed', { n: out.changed }), { act: undoAct(out.undo) })
}

// ---------- the list ----------
function purposeRow(p, now) {
  U.purposes ??= new Set()
  return h('li', { 'data-id': p.id, class: p === now ? 'on' : null },
    h('input', { type: 'checkbox', checked: U.purposes.has(p.id), 'aria-label': t('rules.check', { name: p.name }), onchange: (e) => { e.target.checked ? U.purposes.add(p.id) : U.purposes.delete(p.id); redraw() } }),
    h('button', { type: 'button', class: 'name', 'aria-current': p === now ? 'true' : null, onclick: () => { Object.assign(U, { purpose: p.id, ruleConflict: null }); redraw() } }, h('span', { class: 'cut' }, p.name), p.used > 0 && h('span', { class: 'dim num' }, comma(p.used))),
    iconBtn('star', t('rules.star', { name: p.name }), () => savePurpose(p, { star: !p.star }), { class: 'btn bare icon star', 'aria-pressed': p.star }))
}

// ---------- what one purpose needs ----------
function proofRow(p, kind) {
  const cards = p.proofs[kind] ?? [], on = cards.length > 0, name = t('proof.' + kind), all = cards.length === CARD_KINDS.length
  const save = (list) => { const proofs = { ...p.proofs }; if (list.length) proofs[kind] = list; else delete proofs[kind]; savePurpose(p, { proofs }) }
  // From all cards a press takes that one alone; after that each press adds or takes away one, and one always stays.
  const press = (k) => { const next = all ? [k] : CARD_KINDS.filter((x) => cards.includes(x) !== (x === k)); if (next.length) save(next) }
  return h('div', { class: 'rule ' + (on ? 'on' : 'off'), 'data-id': kind },
    h('label', { class: 'name tick' }, h('input', { type: 'checkbox', checked: on, onchange: (e) => save(e.target.checked ? CARD_KINDS : []) }), icon(kind), name),
    on ? h('div', { class: 'seg', role: 'group', 'aria-label': `${name}, ${t('field.card')}` }, h('button', { type: 'button', 'aria-pressed': all, onclick: () => all || save(CARD_KINDS) }, t('rules.all_cards')),
      CARD_KINDS.map((k) => h('button', { type: 'button', 'aria-pressed': !all && cards.includes(k), onclick: () => press(k) }, t('kind.' + k))))
      : h('span', { class: 'now' }, t('rules.off')))
}
function fieldRow(p, f, i) {
  const name = t('field.' + f.key)
  const move = (by) => { const fields = [...p.fields]; [fields[i], fields[i + by]] = [fields[i + by], fields[i]]; savePurpose(p, { fields }) }
  return h('div', { class: 'rule ' + (f.show === 'off' ? 'off' : 'on'), 'data-id': f.key }, h('span', { class: 'name' }, name),
    segment(showsOf(f.key), f.show, (show) => savePurpose(p, { fields: p.fields.map((x) => (x === f ? { ...f, show } : x)) }), name),
    h('span', { class: 'moves' }, iconBtn('up', t('rules.up', { name }), () => move(-1), { disabled: !i }), iconBtn('down', t('rules.down', { name }), () => move(1), { disabled: i === p.fields.length - 1 })))
}
function purposePanel(p) {
  const c = U.ruleConflict?.id === p.id && U.ruleConflict
  return h('div', { id: 'purpose' },
    h('div', { class: 'top' }, h('h2', { class: 'cut' }, p.name), iconBtn('edit', t('rules.name'), () => openPurpose(p), { id: 'purpose-edit' }), h('span', { class: 'dim' }, t('rules.used', { n: p.used })), h('span', { class: 'grow' }),
      iconBtn('trash', t('act.delete'), () => deletePurpose(p), { id: 'purpose-delete' })),
    c && conflictBox(c.conflict, ruleText, { keep: () => savePurpose(p, c.set, true), take: () => { U.ruleConflict = null; redraw() } }),
    h('h3', { class: 'section' }, t('rules.proofs')), h('div', { id: 'proofs' }, PROOFS.map((k) => proofRow(p, k))),
    h('h3', { class: 'section' }, t('rules.fields')), h('div', { id: 'fields' }, p.fields.map((f, i) => fieldRow(p, f, i))))
}
async function deletePurpose(p) {
  if (p.used) return say(`${t('rules.used', { n: p.used })}. ${t('error.in_use')}`, { ms: 9000 })
  if (await askDelete(t('rules.delete_title', { name: p.name }), t('rules.delete_body'))) run(() => call('purposes.delete', { ids: [p.id] }))
}
function openPurpose(p) {
  formWindow('purpose-name', {
    title: t(p ? 'rules.name' : 'rules.add'), width: 380, was: { name: p?.name ?? '' }, at: { 'bad.name_taken': 'name' }, check: (form) => !form.name.trim() && 'bad.name',
    rows: (form, bad, set) => field(t('rules.name'), textInput(form.name, (v) => set('name', v), { maxlength: 60 }), { bad: bad('name') }),
    save: (changes, form) => p ? call('purpose.save', { id: p.id, ...changes }) : call('purpose.add', form),
    done: async (out) => { if (!p) U.purpose = out.id; say(t('act.saved'), { act: undoAct(out.undo) }); await load() },
  })
}

// ---------- several purposes at once ----------
function openApply() {
  const ids = S.purposes.filter((p) => U.purposes.has(p.id)).map((p) => p.id), set = { fields: {}, proofs: {} }
  let n = 0, asked = 0
  const same = ['', t('rules.apply_same')]
  async function count() {
    const mine = ++asked
    try {
      const some = Object.keys(set.fields).length + Object.keys(set.proofs).length
      const got = some ? (await call('purposes.apply', { ids, ...set, dry: true })).n : 0
      if (mine === asked && !win.closed) { n = got; win.draw() }
    } catch (e) { sayError(e) }
  }
  const put = (part, key, value) => { if (value === null) delete set[part][key]; else set[part][key] = value; count() }
  const kinds = [same, ['off', t('rules.off')], ['all', t('rules.all_cards')], ...CARD_KINDS.map((k) => [k, t('kind.' + k)])]
  const takes = { '': null, off: [], all: CARD_KINDS, ...Object.fromEntries(CARD_KINDS.map((k) => [k, [k]])) }
  const proofValue = (v) => !v ? '' : !v.length ? 'off' : v.length > 1 ? 'all' : v[0]
  const save = async () => {
    await win.close()
    const out = await run(async () => { const got = await call('purposes.apply', { ids, ...set }); U.purposes.clear(); return got })
    if (out) say(t('rules.changed', { n: out.changed }), { act: undoAct(out.undo) })
  }
  const row = (name, control) => h('label', { class: 'rule' }, h('span', { class: 'name' }, name), control)
  const win = dialog('apply', {
    title: t('rules.apply_title'), width: 480,
    body: () => [h('p', { class: 'dim' }, `${S.purposes.filter((p) => ids.includes(p.id)).map((p) => p.name).join(', ')}. ${t('rules.apply_hint')}`),
      h('h3', { class: 'section' }, t('rules.proofs')), PROOFS.map((k) => row(t('proof.' + k), select(proofValue(set.proofs[k]), kinds, (v) => put('proofs', k, takes[v])))),
      h('h3', { class: 'section' }, t('rules.fields')), S.purposes[0].fields.map(({ key }) => row(t('field.' + key), select(set.fields[key], [same, ...showsOf(key)], (v) => put('fields', key, v || null))))],
    foot: () => [h('span', { class: 'grow' }), btn(t('act.cancel'), () => win.close()), btn(t('rules.apply_yes', { n }), save, 'main', { id: 'apply-save', disabled: !n })],
  })
}

SCREENS.rules = {
  // The purposes come with `state`, which every reading takes along.
  read: async () => ({}),
  draw() {
    const now = purposeNow()
    for (const id of U.purposes ?? []) if (!S.purposes.some((p) => p.id === id)) U.purposes.delete(id)
    return [
      h('div', { class: 'top' }, h('h1', {}, t('nav.rules')), h('span', { class: 'grow' }),
        S.purposes.length > 1 && btn(t('rules.apply'), openApply, '', { id: 'purpose-apply', disabled: !U.purposes?.size, title: U.purposes?.size ? null : t('rules.apply_title') }),
        btn([icon('plus'), t('rules.add')], () => openPurpose(), 'main', { id: 'purpose-add' })),
      now ? h('div', { class: 'rules' }, h('ul', { id: 'purposes' }, S.purposes.map((p) => purposeRow(p, now))), purposePanel(now)) : nothing(t('rules.empty')),
    ]
  },
}
