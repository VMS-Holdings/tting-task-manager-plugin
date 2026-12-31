// Who is on board, as what and until when. A press on a row opens the person at the right.

// ---------- what the crew, violations and rules screens share ----------
const Form = (() => {
  const running = new Set()
  const keyOf = (e) => /error\.[a-z_]+/.exec(String(e?.message ?? e))?.[0] ?? 'error.failed'
  /** A label, its control and a place for what is wrong with it: `el.wrong(text)`, '' takes it away. */
  function field(label, control, { hint, cls = '' } = {}) {
    const bad = h('span', { class: 'bad', role: 'alert' })
    const el = h('label', { class: `field ${cls}` }, h('span', {}, label), control, hint && h('span', { class: 'hint' }, hint), bad)
    el.control = control
    if (control.matches('input, select') && !control.hasAttribute('aria-label')) control.setAttribute('aria-label', label)
    el.wrong = (text) => {
      bad.textContent = text || ''
      const target = control.matches('input, select, textarea') ? control : control.querySelector('input, select')
      text ? target.setAttribute('aria-invalid', 'true') : target.removeAttribute('aria-invalid')
      return !text
    }
    return el
  }
  const tick = (label, checked, onchange, extra = {}) => h('label', { class: 'tick' }, h('input', { type: 'checkbox', checked, onchange: (e) => onchange(e.target.checked, e.target), ...extra }), h('span', {}, label))
  /** Pressing twice does it once. */
  async function once(key, work) {
    if (running.has(key)) return
    running.add(key)
    try { return await doing(work) } catch (e) { sayError(e) } finally { running.delete(key) }
  }
  /** Somebody else saved it first: nothing is written over without a word. */
  const clash = (see, mine) => h('div', { class: 'banner stop', role: 'alert' }, svg('warn', 16), h('span', {}, t('save.changed')), h('span', { class: 'gap' }), btn(t('save.changed_see'), see, 'small'), btn(t('save.changed_mine'), mine, 'small'))
  const mayDrop = () => confirmAsk(t('common.leave_title'), t('common.leave_body'), t('common.leave_yes'), true)
  /** A layer closed: the page under it was drawn again, so the focus goes to what `find` gives. */
  function returnTo(layer, find) {
    const drop = layer.drop
    layer.drop = () => { drop(); if (!layers.length && document.activeElement === document.body) find()?.focus() }
    return layer
  }
  const yearOn = (d) => { const next = `${Number(d.slice(0, 4)) + 1}${d.slice(4)}`; return next.endsWith('02-29') ? next.replace('02-29', '02-28') : next }
  return { busy: (key) => running.has(key), keyOf, field, tick, once, clash, mayDrop, returnTo, yearOn }
})()

SCREENS.crew = (() => {
  const OWN = '*'
  const FIRST_DAY = '1990-01-01'
  const view = { find: '', past: false }
  const plain = (s) => s.toLocaleLowerCase(lang).replace(/\s+/g, '')
  const period = (a) => t('common.range', { from: dayFull(a.start), to: a.end ? dayFull(a.end) : t('common.open_end') })

  // ---------- the list ----------
  function row(c) {
    return h('tr', { 'data-crew': c.id, class: c.past ? 'calm' : '', onclick: () => openPerson(c.id) },
      h('td', {}, h('span', { class: 'row' }, h('button', { class: 'link who-link', type: 'button' }, c.name), c.next && h('span', { class: 'pill plain' }, t('crew.future', { date: dayShort(c.start) })))),
      h('td', {}, c.rank ? rankName(c.rank) : h('span', { class: 'hint' }, t('sheet.no_assignment'))), h('td', {}, t(`dept.${c.dept}`)),
      h('td', { class: 'num' }, c.start && period(c)), h('td', {}, c.watch && h('span', { class: 'crew-watch' }, h('i', { class: 'key k-watch' }), t('common.watch'))), h('td', {}, ruleName(ruleOf(c.rule_id))),
      h('td', { class: 'r num' }, c.month_bad ? h('b', { class: 't-bad' }, t('crew.days_n', { n: c.month_bad })) : c.on && h('span', { class: 't-good', title: t('issue.none_month') }, svg('check', 15), h('span', { class: 'unseen' }, t('common.none')))))
  }
  function list() {
    const find = plain(view.find)
    const hit = BOOT.crew.filter((c) => !find || plain(c.name).includes(find) || plain(rankName(c.rank)).includes(find))
    const here = hit.filter((c) => !c.past), past = hit.filter((c) => c.past)
    // Looking for a name also looks among those who left.
    const open = view.past || (!!find && past.length > 0)
    const fold = h('button', { class: 'crew-fold', type: 'button', 'aria-expanded': String(open), disabled: !!find, onclick: () => { view.past = !view.past; fill(); document.querySelector('.crew-fold')?.focus() } }, svg(open ? 'up' : 'down', 14), t('crew.off', { n: past.length }))
    return !hit.length ? h('p', { class: 'nothing hint' }, t('common.nothing_found'))
      : h('table', { class: 'table crew-table' }, h('thead', {}, h('tr', {}, ['name', 'rank', 'dept', 'period', 'watch', 'rule'].map((k) => h('th', {}, t(`crew.${k}`))), h('th', { class: 'r' }, t('crew.month_bad')))),
        h('tbody', {}, here.map(row), past.length > 0 && h('tr', { class: 'fold-row' }, h('td', { colspan: 7 }, fold)), open && past.map(row)))
  }
  const fill = () => redraw('crew-list', list())
  function draw() {
    const add = (cls) => btn([svg('plus', 14), t('crew.add')], () => openNew(), cls, { id: 'crew-add' })
    if (!BOOT.crew.length) {
      return redraw('page', h('section', { class: 'panel nothing' }, svg('people', 40), h('h1', {}, t('crew.empty')), h('p', {}, t('crew.empty_body')),
        h('div', { class: 'row' }, add('accent'), btn(t('sample.load'), () => Form.once('sample', loadSample), '', { id: 'sample-load' }))))
    }
    redraw('page', h('div', { class: 'row' }, h('span', { class: 'crew-find' }, svg('find', 16), h('input', { id: 'crew-find', type: 'search', value: view.find, maxlength: 100, placeholder: t('crew.find'), 'aria-label': t('crew.find'), oninput: (e) => { view.find = e.target.value; fill() } })),
      h('span', { class: 'gap' }), add('accent')), h('section', { class: 'panel', id: 'crew-list' }, list()))
  }

  // ---------- fields ----------
  const DEPTS = ['deck', 'engine', 'catering', 'other']
  const deptField = (value, onchange) => Form.field(t('crew.dept'), select(value, DEPTS.map((d) => [d, t(`dept.${d}`)]), onchange))
  function nameField(draft, id) {
    const same = h('span', { class: 'hint t-ex', role: 'status' })
    const tell = () => { same.textContent = BOOT.crew.some((c) => c.id !== id && plain(c.name) === plain(draft.name) && draft.name.trim()) ? t('crew.same_name') : '' }
    const el = Form.field(t('crew.name'), h('input', { id: 'crew-name', value: draft.name, maxlength: 100, autocomplete: 'off', oninput: (e) => { draft.name = e.target.value; el.wrong(''); tell() } }))
    el.append(same)
    tell()
    return el
  }
  /** Rank and dates of one assignment. `ondept` hears the department of a chosen rank. */
  function assignmentFields(a, { ondept, whole }) {
    const known = BOOT.ranks.some((r) => r.rank === a.rank)
    const own = h('input', { value: known ? '' : a.rank ?? '', maxlength: 50, placeholder: t('crew.rank_new'), 'aria-label': t('crew.rank_new'), hidden: known || !a.rank, oninput: (e) => { a.rank = e.target.value; rank.wrong('') } })
    const pick = h('select', { id: 'crew-rank', 'aria-label': t('crew.rank'), onchange: (e) => {
      const v = e.target.value
      own.hidden = v !== OWN
      a.rank = v === OWN ? own.value : v
      rank.wrong('')
      const dept = BOOT.ranks.find((r) => r.rank === v)?.dept
      if (dept) ondept?.(dept)
      if (v === OWN) own.focus()
    } }, h('option', { value: '' }, t('sheet.choose_one')), DEPTS.map((d) => { const mine = BOOT.ranks.filter((r) => r.dept === d); return mine.length > 0 && h('optgroup', { label: t(`dept.${d}`) }, mine.map((r) => h('option', { value: r.rank }, rankName(r.rank)))) }), h('option', { value: OWN }, t('crew.rank_own')))
    pick.value = known ? a.rank : a.rank ? OWN : ''
    const rank = Form.field(t('crew.rank'), h('div', { class: 'crew-rank' }, pick, own))
    const day = (key, name, hint) => Form.field(name, h('input', { type: 'date', id: `crew-${key}`, value: a[key] ?? '', min: FIRST_DAY, max: key === 'start' ? Form.yearOn(BOOT.today) : null, oninput: (e) => { a[key] = e.target.value || null; start.wrong(''); end.wrong('') } }), { hint })
    const start = day('start', t('crew.start')), end = day('end', t('crew.end'), t('crew.end_hint'))
    return {
      nodes: [rank, h('div', { class: 'crew-two' }, start, end), Form.tick(t('schedule.watch'), a.watch, (on) => { a.watch = on }),
        whole && [Form.tick(t('schedule.may_vary'), a.may_vary, (on) => { a.may_vary = on }), Form.field(t('crew.note'), h('input', { value: a.note, maxlength: 200, oninput: (e) => { a.note = e.target.value } }))]],
      /** False and a word under the field when it cannot be saved. */
      check(others) {
        const okRank = rank.wrong(a.rank?.trim() ? '' : t('error.rank'))
        const okStart = start.wrong(a.start && a.start >= FIRST_DAY && a.start <= Form.yearOn(BOOT.today) ? '' : t('error.dates'))
        const okEnd = end.wrong(!end.control.validity.badInput && (!a.end || !a.start || a.end >= a.start) ? '' : t('error.dates'))
        const clear = !okStart || !okEnd || start.wrong(others.some((o) => o.start <= (a.end || '9999') && a.start <= (o.end || '9999')) ? t('error.overlap') : '')
        return okRank && okStart && okEnd && clear
      },
      wrong(key) {
        if (key === 'error.rank') return rank.wrong(t(key)) || true
        if (key === 'error.dates' || key === 'error.overlap') return start.wrong(t(key)) || true
        return false
      },
    }
  }
  const clean = (a) => ({ ...a, rank: a.rank.trim(), end: a.end || null, note: a.note.trim() })

  // ---------- a new person ----------
  function openNew() {
    const draft = { name: '', dept: 'deck' }, a = { rank: '', start: BOOT.today, end: null, watch: false, may_vary: false, note: '' }
    const first = JSON.stringify([draft, a])
    let name, dept, fields
    function form() {
      name = nameField(draft, null)
      dept = deptField(draft.dept, (v) => { draft.dept = v })
      fields = assignmentFields(a, { ondept: (d) => { draft.dept = dept.control.value = d } })
      const [rank, dates, watch] = fields.nodes
      return h('form', { class: 'crew-form', onsubmit: (e) => { e.preventDefault(); save() } }, name, rank, dept, dates, watch, h('button', { hidden: true }))
    }
    const save = () => Form.once('crew-save', async () => {
      const okName = name.wrong(draft.name.trim() ? '' : t('error.name'))
      if (!fields.check([]) || !okName) return layer.box.querySelector('[aria-invalid]')?.focus()
      let out
      try { out = await call('crew.save', { name: draft.name.trim(), dept: draft.dept, assignment: clean(a) }) } catch (e) {
        const key = Form.keyOf(e)
        if (key === 'error.name') name.wrong(t(key))
        else if (!fields.wrong(key)) sayError(e)
        return
      }
      layer.drop()
      await boot()
      await go('sheet', { crew_id: out.id, tab: 'schedule' })
      if (out.same_name) say(t('crew.same_name'))
    })
    const layer = openDrawer({ id: 'crew-panel', title: () => t('crew.new'), leave: () => JSON.stringify([draft, a]) === first || Form.mayDrop(), body: form,
      foot: () => [btn(t('common.cancel'), () => layer.close()), btn(t('common.save'), save, 'accent', { id: 'crew-save' })] })
    Form.returnTo(layer, () => byId('crew-add'))
    name.control.focus()
  }

  // ---------- one person ----------
  async function openPerson(id, { add = false } = {}) {
    let p
    try { p = await call('crew', { id }) } catch (e) { sayError(e); return reload() }
    let draft, form = null, clash = null
    const layer = openDrawer({ id: 'crew-panel', title: p.name, body: [], again: () => { if (form) form.fields = fieldsOf(); paint() }, leave: () => !dirty() || Form.mayDrop(), gone: () => !crewOf(id) })
    Form.returnTo(layer, () => document.querySelector(`#crew-list [data-crew="${id}"] .who-link`) ?? byId('crew-add'))
    let read = BOOT.rev
    /** What changed elsewhere, while nothing is being changed here. */
    layer.live = async () => {
      if (read === BOOT.rev || dirty() || Form.busy('crew-save')) return
      const at = BOOT.rev
      let got
      try { got = await call('crew', { id }) } catch (e) { if (Form.keyOf(e) === 'error.gone') return; throw e }
      if (!layer.open || dirty()) return
      if (form) return
      read = at
      p = got
      fresh()
      // What was typed and taken back is no typing to keep.
      parts.name.control.typing = false
      paint()
    }
    const dirty = () => draft.name !== p.name || draft.dept !== p.dept || (!!form && JSON.stringify(form.a) !== form.first)
    const fresh = () => { draft = { name: p.name, dept: p.dept } }

    const fieldsOf = () => assignmentFields(form.a, { whole: true, ondept: (d) => { if (form.latest) draft.dept = parts.dept.control.value = d } })
    function edit(a) {
      const latest = !p.assignments.some((o) => o.id !== a.id && o.start > (a.start ?? BOOT.today))
      form = { a: { ...a }, first: JSON.stringify(a), latest }
      form.fields = fieldsOf()
      paint()
      layer.box.querySelector('.crew-edit select')?.focus()
    }
    const start = () => edit({ crew_id: id, rank: '', start: BOOT.today, end: null, watch: false, may_vary: false, note: '' })
    const parts = {}
    function card(a) {
      if (form?.a.id === a.id) return editor()
      const now = a.start <= BOOT.today && (!a.end || a.end >= BOOT.today)
      return h('li', { class: `crew-job${now ? ' on' : ''}` }, h('div', {}, h('b', {}, rankName(a.rank)), h('div', { class: 'num' }, period(a)),
        (a.watch || a.may_vary || a.note) && h('div', { class: 'hint' }, [a.watch && t('sheet.watch_yes'), a.may_vary && t('sheet.may_vary'), a.note].filter(Boolean).join(', '))),
      !form && [icoBtn('pen', t('common.edit'), () => edit(Object.fromEntries(['id', 'crew_id', 'rank', 'start', 'end', 'watch', 'may_vary', 'note', 'rev'].map((k) => [k, a[k]])))), icoBtn('trash', t('crew.delete_assignment'), () => dropJob(a))])
    }
    const editor = () => h('li', { class: 'crew-edit' }, form.fields.nodes, h('div', { class: 'row' }, h('span', { class: 'gap' }), btn(t('crew.keep_as_was'), () => { form = null; paint() }, 'small quiet')))
    function paint() {
      layer.title(p.name)
      parts.name = nameField(draft, id)
      parts.dept = deptField(draft.dept, (v) => { draft.dept = v })
      const jobs = [...p.assignments].sort((a, b) => b.start.localeCompare(a.start))
      layer.body(clash?.(), h('form', { class: 'crew-form', onsubmit: (e) => { e.preventDefault(); save() } }, h('div', { class: 'crew-who' }, parts.name, parts.dept),
        h('div', { class: 'row' }, btn([svg('clock', 14), t('crew.to_sheet')], () => leaveTo('day'), 'small'), btn([svg('book', 14), t('crew.to_schedule')], () => leaveTo('schedule'), 'small', { disabled: !p.assignments.length })),
        h('div', { class: 'row crew-head' }, h('h3', {}, t('crew.assignments')), h('span', { class: 'gap' }), !form && btn([svg('plus', 14), t('crew.add_assignment')], start, 'small quiet', { id: 'assignment-add' })),
        form && !form.a.id && h('ul', {}, editor()), jobs.length ? h('ul', { class: 'crew-jobs' }, jobs.map(card)) : !form && h('p', { class: 'hint' }, t('sheet.no_assignment_body')), h('button', { hidden: true })))
      layer.foot(btn([svg('trash', 14), t('crew.delete')], remove, 'quiet danger', { id: 'crew-delete' }), h('span', { class: 'gap' }), btn(t('common.save'), save, 'accent', { id: 'crew-save' }))
    }
    async function leaveTo(tab) {
      if (dirty() && !await Form.mayDrop()) return
      layer.drop()
      go('sheet', { crew_id: id, tab })
    }
    async function again() { p = await call('crew', { id }); clash = null }
    /** What the person did not touch takes the values of now. */
    function takeRest(was) {
      for (const k of ['name', 'dept']) if (draft[k] === was[k]) draft[k] = p[k]
      const now = form?.a.id && p.assignments.find((a) => a.id === form.a.id)
      if (form?.a.id && !now) form = null
      if (!now) return
      const before = JSON.parse(form.first)
      for (const k of Object.keys(before)) if (form.a[k] === before[k]) form.a[k] = now[k]
      form.a.rev = now.rev
      form.fields = fieldsOf()
    }
    /** What was pressed goes on with the numbers of now, and what the person wrote. */
    const conflict = () => {
      clash = () => Form.clash(() => Form.once('crew-save', async () => { await again(); form = null; fresh(); paint() }),
        () => Form.once('crew-mine', async () => {
          const was = p
          await again()
          takeRest(was)
          paint()
          await save()
        }))
      paint()
    }
    const save = () => Form.once('crew-save', async () => {
      const okName = parts.name.wrong(draft.name.trim() ? '' : t('error.name'))
      const okForm = !form || form.fields.check(p.assignments.filter((a) => a.id !== form.a.id))
      if (!okName || !okForm) return layer.box.querySelector('[aria-invalid]')?.focus()
      if (!dirty() && !(form && !form.a.id)) {
        try { await call('crew', { id }) } catch (e) { layer.drop(); sayError(e); return reload() }
        return layer.drop()
      }
      let same = false
      try {
        if (draft.name.trim() !== p.name || draft.dept !== p.dept) {
          same = (await call('crew.save', { id, name: draft.name.trim(), dept: draft.dept, rev: p.rev })).same_name
          p = await call('crew', { id })
          draft.name = p.name
        }
        if (form && !await sendJob('assignment.save', clean(form.a))) return reload()
      } catch (e) {
        const key = Form.keyOf(e)
        if (key === 'error.changed') return conflict()
        if (key === 'error.gone') { layer.drop(); sayError(e); return reload() }
        if (key === 'error.name') return parts.name.wrong(t(key))
        if (form?.fields.wrong(key)) return
        return sayError(e)
      }
      form = clash = null
      layer.drop()
      say(t(same ? 'crew.same_name' : 'crew.saved'))
      await reload()
    })
    /** Asks first when written days would go. False: the person said no. */
    async function sendJob(method, args) {
      const out = await call(method, args)
      if (!out.lost) return true
      if (!await confirmAsk(t('crew.lost_title'), t('crew.lost_body', out.lost), t(method === 'assignment.delete' ? 'crew.delete_yes' : 'crew.lost_yes'), true)) return false
      await call(method, { ...args, confirm: true })
      return true
    }
    const dropJob = (a) => Form.once('crew-save', async () => {
      if (!await sendJob('assignment.delete', { id: a.id })) return
      p = await call('crew', { id })
      paint()
      await reload()
    })
    const remove = () => Form.once('crew-save', async () => {
      if (!await confirmAsk(t('crew.delete_title', { name: p.name }), t('crew.delete_body'), t('crew.delete_yes'), true)) return
      if (p.records > 0 && !await confirmAsk(t('crew.delete_again'), t('crew.delete_records', { n: p.records }), t('crew.delete_yes'), true)) return
      Saver.drop(id)
      await call('crew.delete', { id })
      layer.drop()
      say(t('crew.deleted'))
      await reload()
    })
    fresh()
    paint()
    if (add) start()
  }

  /** args: { add } a new person, { crew_id, assign } that person's column, ready for a new assignment. */
  async function open(args = {}) {
    // Days painted on another screen have changed this month's count.
    await boot()
    draw()
    if (args.add) openNew()
    else if (args.crew_id) openPerson(args.crew_id, { add: args.assign })
  }
  return { open, draw, refresh: async () => draw(), leave: async () => true }
})()
