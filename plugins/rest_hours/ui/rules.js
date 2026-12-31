// The ship, the rule it follows, and the rules there are.

// ---------- one rule, read ----------
/** The limits of a rule as [name, words]. */
function ruleLimits(r) {
  const rest = r.basis === 'rest'
  const say = (q, key) => q == null ? t('rules.no_limit') : t(key, { time: long(q) })
  return [[t('rule.cont'), say(r.cont, 'rule.at_least')], [t(rest ? 'rule.day_rest' : 'rule.day_work'), say(r.day, rest ? 'rule.at_least' : 'rule.at_most')],
    [t(rest ? 'rule.week_rest' : 'rule.week_work'), say(r.week, rest ? 'rule.at_least' : 'rule.at_most')], [t('rule.split'), say(r.split, 'rule.split_value')]]
}
/** What a rule asks, in a window. The timesheet opens it too. */
function openRule(rule) {
  if (!rule) return
  const id = rule.id
  let at = BOOT.rev
  const about = () => rule.key ? t(`rule.about.${rule.key}`) : rule.about
  const line = (name, words) => h('div', {}, h('dt', {}, name), h('dd', { class: 'num' }, words))
  const onOff = (on) => t(on ? 'card.on' : 'card.off')
  const layer = openModal({ id: 'rule-detail', title: () => ruleName(rule), gone: () => !ruleOf(id) && 'gone.rule', live: () => { if (at !== BOOT.rev) { at = BOOT.rev; rule = ruleOf(id); layer.again() } }, body: () => [about() && h('p', {}, about()), h('p', {}, h('span', { class: 'pill plain' }, t(`rule.basis_${rule.basis}`))),
    h('dl', { class: 'rule-lines' }, ruleLimits(rule).map(([n, w]) => line(n, w)), line('OPA 90', rule.opa ? t('rule.opa_desc', { day: long(rule.opa_day), three: long(rule.opa_three) }) : onOff(false)),
      rule.key === 'stcw' && [line(t('rule.ex_day'), onOff(rule.ex_day)), line(t('rule.ex_week'), onOff(rule.ex_week))]),
    h('ul', { class: 'rule-tips' }, ['tip_any', 'tip_drill', 'tip_ex'].map((k) => h('li', {}, t(`rule.${k}`))))] })
}

SCREENS.rules = (() => {
  let d = null, clash = null
  const nameOf = (id) => ruleName(d.rules.find((r) => r.id === id))
  const bare = ({ people, used, ...rule }) => rule
  async function open() { d = await call('rules'); clash = null; draw() }

  // ---------- the ship ----------
  let form = {}
  const SHIP = ['name', 'imo', 'flag']
  function shipBox() {
    const f = form = { name: d.ship.name, imo: d.ship.imo, flag: d.ship.flag }
    const box = (key, label, extra) => Form.field(label, h('input', { id: `ship-${key}`, value: f[key], maxlength: 100, autocomplete: 'off', onchange: (e) => { f[key] = e.target.value.trim(); doing(() => saveShip(f)) }, onkeydown: (e) => { if (e.key === 'Enter' && !e.isComposing) e.target.blur() }, ...extra }))
    const imo = box('imo', t('rules.imo'), { maxlength: 20, inputmode: 'numeric', placeholder: t('rules.imo_hint') })
    f.imoField = imo
    return h('section', { class: 'panel ship-box' }, box('name', t('rules.ship_name')), imo, box('flag', t('rules.flag')), h('div', { id: 'ship-clash' }, clash))
  }
  /** Saved when a field is left. A wrong number stays in its field, and the rest is saved without it. */
  async function saveShip(f = form) {
    const imo = f.imo.replace(/^imo\s*/i, '')
    const fine = f.imoField.wrong(/^(\d{7})?$/.test(imo) ? '' : t('error.imo'))
    const next = { name: f.name, imo: fine ? imo : d.ship.imo, flag: f.flag }
    const mine = SHIP.filter((k) => next[k] !== d.ship[k])
    if (!mine.length) return
    // One after another: the second field left quickly needs the number the first one got.
    if (f.saving) { f.again = true; return }
    f.saving = true
    const send = async (ship) => { const { rev } = await call('ship.save', ship); d.ship = { ...ship, rev } }
    try {
      try { await send({ ...next, rev: d.ship.rev }) } catch (e) {
        if (Form.keyOf(e) !== 'error.changed') throw e
        // Changed elsewhere since: only what was written here goes over it, and nothing without a word where both wrote.
        const now = (await call('rules')).ship
        if (mine.some((k) => now[k] !== d.ship[k])) throw e
        await send({ ...now, ...Object.fromEntries(mine.map((k) => [k, next[k]])) })
        Object.assign(f, { name: d.ship.name, imo: d.ship.imo, flag: d.ship.flag })
      }
      await boot()
      say(t('rules.ship_saved'))
    } catch (e) {
      const key = Form.keyOf(e)
      if (key === 'error.imo') f.imoField.wrong(t(key))
      else if (key === 'error.changed') {
        redraw('ship-clash', Form.clash(() => reload(), () => Form.once('ship', async () => {
          d.ship = (await call('rules')).ship
          for (const k of SHIP) f[k] = mine.includes(k) ? next[k] : d.ship[k]
          redraw('ship-clash')
          await saveShip(f)
        })))
      } else sayError(e)
    } finally {
      f.saving = false
      if (f.again) { f.again = false; saveShip(f) }
    }
  }

  // ---------- which rule is used ----------
  /** A rank whose rule ends goes back to the rule of the ship. */
  const willChange = (next) => next && h('span', { class: 'pill amber num' }, t('rules.will_change', { date: dayFull(next.from), name: next.rule_id ? nameOf(next.rule_id) : t('rules.ship_rule') }))
  function useBox() {
    const next = d.use.next
    return h('section', { class: 'panel use-box' },
      h('div', { class: 'use-ship' }, h('h2', {}, t('rules.ship_rule')), h('b', { class: 'use-name' }, nameOf(d.use.rule_id)), d.use.from && h('span', { class: 'hint num' }, t('rules.since', { date: dayFull(d.use.from) })),
        willChange(next), h('span', { class: 'gap' }), btn(t('rules.change_use'), () => openApply({ rank: null, rule_id: d.use.rule_id }), 'small', { id: 'ship-rule' })),
      h('div', { class: 'use-ranks' }, h('div', { class: 'row' }, h('h3', {}, t('rules.rank_rules')), !d.ranks.length && h('span', { class: 'hint' }, t('rules.rank_none')), h('span', { class: 'gap' }), btn([svg('plus', 14), t('rules.rank_add')], () => openApply({ rank: '' }), 'small quiet', { id: 'rank-rule' })),
        d.ranks.length > 0 && h('ul', {}, d.ranks.map((r) => h('li', { class: 'row' }, h('b', {}, rankName(r.rank)), h('span', {}, nameOf(r.rule_id)), h('span', { class: 'hint num' }, t('rules.since', { date: dayFull(r.from) })), h('span', { class: 'pill plain' }, t('rules.rank_badge')), willChange(r.next), h('span', { class: 'gap' }),
          btn(t('common.edit'), () => openApply(r), 'small quiet', { 'aria-label': `${rankName(r.rank)}, ${t('common.edit')}` }), btn(t('rules.remove'), () => openApply({ rank: r.rank, remove: true }), 'small quiet', { 'aria-label': `${rankName(r.rank)}, ${t('rules.remove')}` }))))))
  }
  /** Which rule from when: { rank: null for the ship, '' to choose one, rule_id, remove }. What it changes is shown before it is pressed. */
  function openApply({ rank, rule_id = null, remove = false }) {
    const a = { rank, rule_id: remove ? null : rule_id, from: BOOT.today }
    let turn = 0
    const ready = () => a.rank !== '' && (remove || a.rule_id) && a.from
    const what = h('div', { class: 'use-what', role: 'status' })
    const taken = new Set(d.ranks.map((r) => r.rank))
    const who = () => rank === '' && Form.field(t('crew.rank'), select(a.rank, [['', t('sheet.choose_one')], ...BOOT.ranks.filter((r) => !taken.has(r.rank)).map((r) => [r.rank, rankName(r.rank)])], (v) => { a.rank = v; look() }))
    const which = () => !remove && Form.field(t('crew.rule'), select(a.rule_id, [...(a.rule_id ? [] : [['', t('sheet.choose_one')]]), ...d.rules.map((r) => [r.id, ruleName(r)])], (v) => { a.rule_id = Number(v) || null; look() }))
    const when = () => from = Form.field(t('rules.from'), h('input', { type: 'date', id: 'apply-from', value: a.from ?? '', min: '1990-01-01', max: Form.yearOn(BOOT.today), onchange: (e) => { a.from = e.target.value || null; look() } }))
    const title = () => remove ? t('rules.remove_title', { rank: rankName(rank) }) : rank ? t('rules.rank_title', { rank: rankName(rank) }) : t(rank === null ? 'rules.ship_rule' : 'rules.rank_add')
    let from
    const layer = Form.returnTo(openModal({ id: 'rule-apply', title, body: () => [who(), which(), when(), what], again: () => look(),
      gone: async () => {
        const now = await call('rules')
        return ((rank && !now.ranks.some((r) => r.rank === rank)) || (a.rule_id && !now.rules.some((r) => r.id === a.rule_id))) && 'gone.rule'
      } }), () => byId(rank === null ? 'ship-rule' : 'rank-rule'))
    const foot = (ok) => layer.foot(btn(t('common.cancel'), () => layer.close()), btn(t(remove ? 'rules.remove' : 'rules.apply_yes'), save, 'accent', { id: 'apply-save', disabled: !ok }))
    async function look() {
      const mine = ++turn
      from.wrong(a.from ? '' : t('error.dates'))
      foot(false)
      if (!ready()) return what.replaceChildren()
      what.replaceChildren(spin())
      try {
        const p = await call('rule.apply', { ...a, preview: true })
        if (mine !== turn) return
        what.replaceChildren(h('p', {}, t(remove ? 'rules.remove_body' : 'rules.apply_body', { date: dayFull(a.from) })), h('p', { class: 'use-change' }, h('span', { class: 'hint' }, t('issues.col_bad')), h('b', { class: `num ${p.after > p.before ? 't-bad' : ''}` }, t('card.change', { before: p.before, after: p.after }))),
          ...(p.bad_schedules > 0 ? [h('div', { class: 'banner stop' }, svg('warn', 16), t('rules.apply_schedules', { n: p.bad_schedules }))] : []))
        foot(true)
      } catch (e) {
        if (mine !== turn) return
        what.replaceChildren()
        Form.keyOf(e) === 'error.dates' ? from.wrong(t('error.dates')) : sayError(e)
      }
    }
    const save = () => Form.once('apply', async () => {
      await call('rule.apply', a)
      layer.drop()
      say(t('rules.applied'))
      await reload()
    })
    look()
    layer.box.querySelector('.layer-body').querySelector('select, input').focus()
  }

  // ---------- the rules ----------
  const where = (r) => r.used.map((u) => u === 'ship' ? t('rules.used_ship') : rankName(u)).join(', ')
  function card(r) {
    const flip = (key, label, hint) => h('label', { class: 'tick', title: hint }, h('input', { type: 'checkbox', checked: r[key], onchange: (e) => Form.once('flip', () => change({ ...bare(r), [key]: e.target.checked })).then((ok) => { if (!ok) reload() }) }), h('span', {}, label))
    const name = ruleName(r)
    return h('li', { class: `panel rule-card${r.used.length ? ' on' : ''}`, 'data-rule': r.id },
      h('div', { class: 'row' }, h('h3', {}, name), h('span', { class: 'gap' }), h('span', { class: 'pill plain' }, t(r.key ? 'rules.fixed' : 'rules.own'))),
      h('dl', { class: 'rule-lines' }, ruleLimits(r).map(([n, w]) => h('div', {}, h('dt', {}, n), h('dd', { class: `num${w === t('rules.no_limit') ? ' hint' : ''}` }, w)))),
      h('div', { class: 'rule-flips' }, flip('opa', 'OPA 90', t('rule.opa_desc', { day: long(r.opa_day), three: long(r.opa_three) })), r.key === 'stcw' && [flip('ex_day', t('rule.ex_day'), t('rule.ex_day_desc')), flip('ex_week', t('rule.ex_week'), t('rule.ex_week_desc'))],
        r.opa && h('span', { class: 'hint' }, t('rule.opa_desc', { day: long(r.opa_day), three: long(r.opa_three) }))),
      h('div', { class: 'row rule-foot' }, h('span', { class: 'hint', title: where(r) }, r.people ? t('rules.people', { n: r.people }) : t('rules.nobody')), h('span', { class: 'gap' }),
        btn(t('rules.detail'), () => openRule(r), 'small quiet', { 'aria-label': `${name}, ${t('rules.detail')}` }),
        !r.key && [icoBtn('pen', `${name}, ${t('common.edit')}`, () => openForm(r)), icoBtn('trash', `${name}, ${t('common.delete')}`, () => remove(r))]))
  }
  /** Saves a rule that is there already. What it does to the counted days is asked first. */
  async function change(rule) {
    const was = d.rules.find((r) => r.id === rule.id)
    // Another name counts nothing again.
    const c = ['basis', 'cont', 'day', 'week', 'split', 'opa', 'opa_day', 'opa_three', 'ex_day', 'ex_week'].every((k) => was?.[k] === rule[k]) ? {} : await call('rule.check', { rule })
    if ((c.people || c.before || c.after) && !await confirmAsk(t('rules.change_title'), t('rules.change_body', { before: c.before, after: c.after }), t('rules.change_yes'))) return false
    await call('rule.save', { rule })
    say(t('rules.saved'))
    await reload()
    return true
  }
  const remove = (r) => Form.once('rule-delete', async () => {
    if (r.used.length) return say(t('rules.used_by', { where: where(r) }), { error: true, ms: 6000 })
    if (!await confirmAsk(t('rules.delete_title', { name: ruleName(r) }), t('rules.delete_body'), t('common.delete'), true)) return
    try { await call('rule.delete', { id: r.id }) } finally { await reload() }
  })

  // ---------- making and changing one ----------
  const RANGE = { rest: { cont: [0.25, 23.75], day: [0.25, 23.75], week: [0.25, 167.75] }, work: { cont: [0.25, 23.75], day: [0.25, 24], week: [0.25, 168], split: [0.25, 23.75] }, opa: { opa_day: [1, 24], opa_three: [1, 72] } }
  const START = { rest: { cont: 24, day: 40, week: 308 }, work: { cont: 24, day: 56, week: 288 } }
  function openForm(old) {
    const text = (q) => q == null ? '' : String(q / 4)
    const from = (r, over = {}) => ({ name: r.name, about: r.about, basis: r.basis, cont: text(r.cont), day: text(r.day), week: text(r.week), split: text(r.split ?? 40), split_on: r.split != null, free: { cont: r.cont == null, week: r.week == null }, opa: r.opa, opa_day: text(r.opa_day), opa_three: text(r.opa_three), ...over })
    const stcw = d.rules.find((r) => r.key === 'stcw') ?? d.rules[0]
    const copy = (r) => from(r, { name: '', about: '' })
    let f = old ? from(old) : copy(stcw)
    let first = JSON.stringify(f), clash = null, rev = old?.rev, fields = {}
    const layer = Form.returnTo(openModal({ id: 'rule-form', title: () => t(old ? 'rules.form_edit' : 'rules.form_new'), body: [], again: () => { paint(); buttons() }, leave: () => JSON.stringify(f) === first || Form.mayDrop(), gone: () => !!old && !ruleOf(old.id) && 'gone.rule' }), () => byId('rule-new'))
    /** Hours in quarters, as they are typed. */
    function hours(key, label, [a, b]) {
      const input = h('input', { class: 'num', inputmode: 'decimal', value: f[key], maxlength: 8, autocomplete: 'off', disabled: f.free[key], oninput: (e) => { f[key] = e.target.value; el.wrong('') }, onchange: () => check(key) })
      const el = Form.field(label, h('div', { class: 'hours' }, input, h('span', { class: 'hint' }, t('rules.hours'))), { hint: t('rules.range', { from: a, to: b }) })
      el.range = [a, b]
      fields[key] = el
      if (!(key in f.free)) return el
      return h('div', { class: 'rule-number' }, el, Form.tick(t('rules.no_limit'), f.free[key], (on) => { f.free[key] = on; if (on) f[key] = ''; paint() }, { id: `free-${key}`, 'aria-label': `${label}, ${t('rules.no_limit')}` }))
    }
    const quarters = (key) => {
      const raw = f[key].trim().replace(',', '.'), n = Number(raw), [a, b] = fields[key].range
      return /^\d+(\.\d+)?$/.test(raw) && Number.isInteger(n * 4) && n >= a && n <= b ? n * 4 : null
    }
    function check(key) {
      if (f.free[key]) return fields[key].wrong('')
      const [from, to] = fields[key].range
      if (!fields[key].wrong(quarters(key) == null ? t('rules.bad_number', { from, to }) : '')) return false
      if (f.basis !== 'rest' || !['cont', 'day'].includes(key)) return true
      const cont = quarters('cont'), day = quarters('day')
      return cont == null || day == null || fields.cont.wrong(cont > day ? t('rules.bad_cont') : '')
    }
    function paint() {
      const at = document.activeElement?.id
      const limit = RANGE[f.basis]
      const basis = (id) => h('button', { type: 'button', id: `basis-${id}`, 'aria-pressed': String(f.basis === id), onclick: () => {
        if (f.basis === id) return
        // Numbers nobody changed are of the other basis: 10 hours of rest is not 10 hours of work.
        const was = START[f.basis]
        f.basis = id
        for (const k of ['cont', 'day', 'week']) if (!f.free[k] && (f[k] === text(was[k]) || !f[k])) f[k] = text(START[id][k])
        paint()
      } }, t(`rule.basis_${id}`))
      fields = {}
      const name = Form.field(t('rules.name'), h('input', { id: 'rule-name', value: f.name, maxlength: 100, autocomplete: 'off', oninput: (e) => { f.name = e.target.value; name.wrong('') } }))
      const rest = f.basis === 'rest'
      const nodes = [clash?.(), !old && Form.field(t('rules.copy_from'), select(f.copied ?? stcw.id, [...d.rules.map((r) => [r.id, ruleName(r)]), ['none', t('rules.copy_none')]], (v) => {
        const r = d.rules.find((x) => x.id === Number(v))
        const kept = { name: f.name, about: f.about, copied: v }
        f = r ? { ...from(r), ...kept } : { ...from(stcw), cont: '', day: '', week: '', opa: false, ...kept }
        paint()
      }, { id: 'rule-copy' })), name,
      Form.field(t('rules.about'), h('input', { value: f.about, maxlength: 100, autocomplete: 'off', oninput: (e) => { f.about = e.target.value } })),
      h('div', { class: 'row' }, h('span', { class: 'hint' }, t('rules.basis')), h('div', { class: 'seg', role: 'group', 'aria-label': t('rules.basis') }, basis('rest'), basis('work'))),
      h('div', { class: 'rule-numbers' }, hours('cont', t('rule.cont'), limit.cont), hours('day', t(rest ? 'rule.day_rest' : 'rule.day_work'), limit.day), hours('week', t(rest ? 'rule.week_rest' : 'rule.week_work'), limit.week),
        !rest && f.split_on && hours('split', t('rule.split'), limit.split)),
      rest ? h('p', { class: 'hint' }, t('rules.split_same')) : Form.tick(t('rules.split_on'), f.split_on, (on) => { f.split_on = on; if (on && !f.split) f.split = '10'; paint() }, { id: 'rule-split' }),
      Form.tick(t('rule.opa'), f.opa, (on) => { f.opa = on; paint() }, { id: 'rule-opa' }),
      f.opa && h('div', { class: 'rule-numbers' }, hours('opa_day', t('rule.opa_day'), RANGE.opa.opa_day), hours('opa_three', t('rule.opa_three'), RANGE.opa.opa_three))]
      fields.name = name
      layer.body(h('form', { class: 'rule-form', onsubmit: (e) => { e.preventDefault(); save() } }, nodes, h('button', { hidden: true })))
      if (at) byId(at)?.focus()
    }
    const save = () => Form.once('rule-save', async () => {
      const keys = Object.keys(fields).filter((k) => k !== 'name')
      const fine = [fields.name.wrong(f.name.trim() ? '' : t('error.name')), ...keys.map(check)]
      if (fine.includes(false)) return layer.box.querySelector('[aria-invalid]')?.focus()
      const q = (key) => fields[key] && !f.free[key] ? quarters(key) : null
      const rule = { ...(old && { id: old.id, rev }), key: null, name: f.name.trim(), about: f.about.trim(), basis: f.basis, cont: q('cont'), day: q('day'), week: q('week'), split: f.basis === 'rest' ? q('day') : q('split'),
        opa: f.opa, opa_day: q('opa_day') ?? old?.opa_day ?? 60, opa_three: q('opa_three') ?? old?.opa_three ?? 144, ex_day: false, ex_week: false }
      try {
        if (old) {
          if (!await change(rule)) return
        } else {
          await call('rule.save', { rule })
          say(t('rules.saved'))
          await reload()
        }
        layer.drop()
      } catch (e) {
        const key = Form.keyOf(e)
        if (key === 'error.name') return fields.name.wrong(t(key))
        if (key !== 'error.changed') return sayError(e)
        clash = () => Form.clash(() => Form.once('rule-see', async () => { layer.drop(); await reload(); const now = d.rules.find((r) => r.id === old.id); if (now) openForm(now) }),
          () => Form.once('rule-mine', async () => { rev = (await call('rules')).rules.find((r) => r.id === old.id)?.rev; clash = null; paint(); await save() }))
        paint()
      }
    })
    const buttons = () => layer.foot(btn(t('common.cancel'), () => layer.close()), btn(t('common.save'), save, 'accent', { id: 'rule-save' }))
    paint()
    buttons()
    byId('rule-name').focus()
  }

  // ---------- the page ----------
  function draw() {
    if (!d) return
    redraw('page', shipBox(), useBox(), h('div', { class: 'row rule-head' }, h('h2', {}, t('rules.list')), h('span', { class: 'gap' }), btn([svg('plus', 14), t('rules.new')], () => openForm(null), '', { id: 'rule-new' })), h('ul', { class: 'rule-cards' }, d.rules.map(card)))
  }
  return { open, draw, refresh: open, leave: async () => true }
})()
