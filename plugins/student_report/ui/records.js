// What reports are made of: attendance, exams and the classes.

/** Runs `work`, which draws `box` again, and puts the focus, the words being typed and the scroll back where they were. */
function keeping(box, work) {
  const keyOf = (el) => el.id || el.dataset.at
  const el = box.contains(document.activeElement) ? document.activeElement : null
  const held = el && keyOf(el) && { key: keyOf(el), typed: el.typed && el.value, from: el.selectionStart, to: el.selectionEnd }
  const tops = [...box.querySelectorAll('[data-scroll]')].map((s) => [s.dataset.scroll, s.scrollTop, s.scrollLeft])
  work()
  for (const [name, top, left] of tops) box.querySelector(`[data-scroll="${name}"]`)?.scrollTo({ top, left, behavior: 'instant' })
  const back = held && [...box.querySelectorAll('[id], [data-at]')].find((e) => keyOf(e) === held.key)
  if (!back) return
  if (typeof held.typed === 'string') { back.value = held.typed; back.typed = true }
  back.focus({ preventScroll: true })
  if (held.from != null) try { back.setSelectionRange(held.from, held.to) } catch { /* a field without a caret */ }
}
/** `put` for an element that has no id. */
const fill = (box, ...children) => box.replaceChildren(...children.flat(Infinity).filter((c) => c != null && c !== false))
const classSelect = (value, onchange, { all = false, ...extra } = {}) =>
  select(String(value ?? ''), [...(all ? [['', t('common.all_classes')]] : []), ...S.classes.map((c) => [String(c.id), c.name])], (v) => onchange(v ? Number(v) : null), { 'aria-label': t('common.class'), ...extra })
/** Digits only, up to `most` of them. Null when the text may not stand there. */
const wholeText = (text, most) => { const v = text.normalize('NFKC').trim(); return /^\d*$/.test(v) ? v.slice(0, most) : null }
/** A score as it is typed: one place behind the point, five characters, never above the full marks. Null when it may not stand there. */
function scoreText(text, full) {
  const v = text.normalize('NFKC').replace(',', '.').trim()
  if (!/^\d*\.?\d*$/.test(v)) return null
  const cut = v.replace(/(\.\d).+/, '$1').slice(0, 5)
  return full > 0 && Number(cut) > full ? String(full) : cut
}
/** A field that takes only what `clean` lets through. Text, so that the wheel does not change it. */
function strictField(value, clean, oninput, extra = {}) {
  let was = value
  const fix = ({ target }) => {
    const v = clean(target.value)
    if (v !== target.value) target.value = v ?? was
    was = target.value
    oninput?.(was)
  }
  return h('input', { class: 'field low num', inputmode: 'decimal', autocomplete: 'off', value, oninput: fix, oncompositionend: fix, ...extra })
}

/** A month to pick a day from, under `anchor`. Days after `last` are closed. */
function pickDay(anchor, day, last, onpick) {
  document.querySelector('.menu')?.remove()
  const week = new Intl.Locale(lang)
  const firstDay = ((week.getWeekInfo?.() ?? week.weekInfo)?.firstDay ?? 7) % 7
  let at = day
  const box = h('div', { class: 'menu cal', role: 'dialog', 'aria-label': t('attendance.pick_day') })
  const close = () => { box.remove(); anchor.focus() }
  const move = (n) => { const to = addDays(at, n); at = to > last ? last : to; paint(true) }
  const turnMonth = (n) => {
    const d = dateOf(at), end = new Date(d.getFullYear(), d.getMonth() + n + 1, 0)
    const to = dayOf(new Date(end.getFullYear(), end.getMonth(), Math.min(d.getDate(), end.getDate())))
    at = to > last ? last : to
  }
  box.addEventListener('keydown', (e) => {
    if (e.key === 'Escape') { e.stopPropagation(); return close() }
    const step = { ArrowLeft: -1, ArrowRight: 1, ArrowUp: -7, ArrowDown: 7 }[e.key]
    if (step && e.target.dataset.day) { e.preventDefault(); move(step) }
    if (e.key === 'PageUp' || e.key === 'PageDown') { e.preventDefault(); turnMonth(e.key === 'PageUp' ? -1 : 1); paint(true) }
  })
  function paint(focus) {
    const month = at.slice(0, 8), start = dateOf(`${month}01`)
    const blanks = (start.getDay() - firstDay + 7) % 7
    const count = new Date(start.getFullYear(), start.getMonth() + 1, 0).getDate()
    const names = Array.from({ length: 7 }, (_, i) => new Intl.DateTimeFormat(lang, { weekday: 'narrow' }).format(new Date(2023, 0, 1 + firstDay + i)))
    const page = (n) => () => { turnMonth(n); paint(); box.querySelector(n < 0 ? '.icon' : '.icon:last-of-type:not(:disabled)')?.focus() }
    fill(box,
      h('div', { class: 'row' }, icoBtn('left', t('common.prev_month'), page(-1)), h('b', { class: 'gap num', 'aria-live': 'polite' }, new Intl.DateTimeFormat(lang, { year: 'numeric', month: 'long' }).format(start)),
        icoBtn('right', t('common.next_month'), page(1), { disabled: month >= last.slice(0, 8) })),
      h('div', { class: 'cal-days num' }, names.map((n) => h('span', { class: 'hint', 'aria-hidden': 'true' }, n)), Array.from({ length: blanks }, () => h('span')),
        Array.from({ length: count }, (_, i) => {
          const d = month + pad(i + 1)
          return h('button', { type: 'button', 'data-day': d, 'aria-label': longDay(d), 'aria-pressed': String(d === day), 'aria-current': d === last && 'date', disabled: d > last, tabindex: d === at ? 0 : -1, onclick: () => { close(); if (d !== day) onpick(d) } }, String(i + 1))
        })))
    if (focus) box.querySelector(`[data-day="${at}"]`)?.focus()
  }
  paint()
  place(box, anchor.getBoundingClientRect())
  box.querySelector(`[data-day="${at}"]`)?.focus()
}

const Attendance = (() => {
  const LOOKS = [['all', ''], ['blank', ''], ['present', 't-here'], ['early', 't-early'], ['absent', 't-absent']]
  const MARKS = { present: ['present', ''], late: ['present', 'late'], makeup: ['present', 'makeup'], early: ['early', ''], absent: ['absent', ''], '': [null, ''] }
  /** `read` is the class and the day the rows belong to, `order` the students shown since the filter was last pressed. */
  const my = { class_id: null, day: null, filter: 'all', find: '', sort: 'name', rows: [], read: null, failed: null, order: [] }
  let filters, tiles, list, drawn = '', turn = 0, sending = 0, owed = false

  const word = (r) => r.tag || r.state || ''
  const fits = (r, filter = my.filter) => filter === 'all' || (r.state ?? 'blank') === filter
  function pick() {
    const rows = my.rows.filter((r) => fits(r))
    if (my.sort === 'blank') rows.sort((a, b) => !!a.state - !!b.state)
    my.order = rows.map((r) => r.student_id)
  }

  async function load(fresh) {
    const mine = ++turn, want = { class_id: my.class_id, day: my.day }
    const same = my.read?.class_id === want.class_id && my.read?.day === want.day
    if (!same) list.inert = true
    let rows = [], failed = null
    try { rows = (await call('day', want)).rows } catch (e) { failed = e }
    if (mine !== turn) return
    if (sending && same) { owed = true; return }
    const people = (all) => all.map((r) => r.student_id).join()
    const changed = people(rows) !== people(my.rows)
    Object.assign(my, { rows, failed, read: want })
    if (fresh || changed) pick()
    if (U.tab === 'attendance') paint()
  }

  async function press(id, to) {
    const now = () => my.rows.find((r) => r.student_id === id)
    await now()?.sent?.catch(() => {})
    const from = now() && word(now())
    if (from == null || from === to) return
    const { name } = now()
    if (from) {
      const say_ = { name, from: t(`mark.${from}`), to: t(`mark.${to || 'blank'}`) }
      const sure = to ? await confirmAsk(t('attendance.change_title', say_), t('attendance.change_body', say_), t('attendance.change'))
        : await confirmAsk(t('attendance.clear_title', say_), t('attendance.clear_body', say_), t('attendance.clear'), true)
      if (!sure) return
      if (!now() || word(now()) !== from) return say(t('attendance.conflict'))
    }
    const r = now(), was = { state: r.state, tag: r.tag }
    const [state, tag] = MARKS[to]
    Object.assign(r, { state, tag })
    sending++
    paint()
    try {
      r.sent = call('mark', { student_id: id, day: my.read.day, state, tag, was })
      const a = await r.sent
      if (a.conflict) { Object.assign(r, { state: a.state ?? null, tag: a.tag ?? '' }); say(t('attendance.conflict')) }
    } catch (e) { Object.assign(r, was); sayError(e) }
    sending--
    if (U.tab !== 'attendance') return
    paint()
    if (!sending && owed) { owed = false; load() }
  }

  const everyone = once(async () => {
    const { class_id, day } = my.read, over = my.rows.filter((r) => r.state && word(r) !== 'present').length
    const body = [t('attendance.all_body', { n: my.rows.length }), over > 0 && t('attendance.all_over', { n: over })].filter(Boolean).join(' ')
    if (!(await confirmAsk(t('attendance.all_title'), body, t('attendance.everyone')))) return
    const { n, undo } = await call('mark.all', { class_id, day })
    say(t('attendance.all_done', { n }), { ms: 10000, act: [t('common.undo'), once(async () => { await call('mark.restore', { day, undo }); await follow() })] })
    await follow()
  })
  const follow = async () => { if (U.tab === 'attendance') await load() }

  function go(day) {
    my.day = day
    drawFilters()
    load(true)
  }
  function drawFilters() {
    const today = S.today
    let open = false
    keeping(filters, () => fill(filters,
      classSelect(my.class_id, (id) => { my.class_id = id; load(true) }, { id: 'a-class', style: 'flex:0 1 190px' }),
      h('div', { class: 'stepper' }, icoBtn('left', t('attendance.prev'), () => go(addDays(my.day, -1)), { id: 'a-prev' }),
        h('button', { id: 'a-day', class: 'num', type: 'button', 'aria-haspopup': 'dialog', title: t('attendance.pick_day'), onpointerdown: () => { open = !!document.querySelector('.cal') },
          onclick: (e) => { if (open) { open = false; return } pickDay(e.currentTarget, my.day, today, go) } }, longDay(my.day)),
        icoBtn('right', t('attendance.next'), () => { go(addDays(my.day, 1)); if (my.day >= today) byId('a-day').focus() }, { id: 'a-next', disabled: my.day >= today })),
      btn(t('common.today'), () => { go(today); byId('a-day').focus() }, 'small', { id: 'a-today', disabled: my.day === today }),
      h('span', { class: 'gap' }),
      h('div', { class: 'find', style: 'flex:0 1 160px' }, svg('search'), h('input', { id: 'a-find', class: 'field low', type: 'text', value: my.find, placeholder: t('common.find_student'), 'aria-label': t('common.find_student'), oninput: (e) => { my.find = e.target.value; paint() } }))))
  }

  const nobody = () => h('div', { class: 'blank' }, h('b', {}, t('attendance.no_students')),
    h('div', { class: 'row wraps' }, btn(t('attendance.to_roster'), () => Roster.show(my.class_id)), btn(t('import.open'), () => Importer.open(), 'main', { icon: 'file' })))
  function person(r) {
    const id = r.student_id, now = word(r)
    const more = (e) => openMenu(e.currentTarget, [
      [t('mark.early'), () => press(id, 'early'), { disabled: now === 'early' }],
      [t('attendance.clear'), () => press(id, ''), { disabled: !now, danger: true }]])
    return h('div', { class: 'person', 'data-mark': id }, h('span', { class: 'face', 'aria-hidden': 'true' }, first(r.name)), h('span', { class: 'name cut', title: r.name }, r.name), h('span', { class: 'gap' }),
      now === 'early' && h('span', { class: 'chip early' }, t('mark.early')),
      h('div', { class: 'seg', role: 'group', 'aria-label': r.name }, ['present', 'absent', 'late', 'makeup'].map((to) =>
        h('button', { type: 'button', class: LOOK[to], 'data-at': `${to}-${id}`, 'aria-pressed': String(now === to), onclick: () => press(id, to) }, t(`mark.${to}`)))),
      icoBtn('more', t('attendance.more', { name: r.name }), more, { 'data-at': `more-${id}`, 'aria-haspopup': 'menu' }))
  }
  function paint() {
    const count = (f) => my.rows.filter((r) => fits(r, f)).length
    keeping(tiles, () => fill(tiles, ...LOOKS.map(([f, look]) =>
      h('button', { class: 'tile', type: 'button', 'data-at': f, 'aria-pressed': String(my.filter === f), onclick: () => { my.filter = f; pick(); paint() } }, h('b', { class: `num ${look}` }, comma(count(f))), t(f === 'all' ? 'attendance.all' : `mark.${f}`))),
    btn(t('attendance.everyone'), everyone, 'ai', { id: 'a-all', disabled: !my.rows.length })))
    const find = my.find.trim().toLocaleLowerCase()
    const rows = my.order.map((id) => my.rows.find((r) => r.student_id === id)).filter((r) => r && r.name.toLocaleLowerCase().includes(find))
    list.inert = !!my.read && !(my.read.class_id === my.class_id && my.read.day === my.day)
    keeping(list, () => fill(list, ...(my.failed
      ? [h('div', { class: 'blank' }, h('p', {}, errorText(my.failed)), btn(t('common.retry'), () => load(true)))]
      : !my.read ? [h('div', { class: 'blank' }, spin())]
      : !my.rows.length ? [nobody()]
      : [h('div', { class: 'bar' }, h('span', { class: 'hint num' }, [t('attendance.line', { n: my.rows.length }), t('attendance.blank_line', { n: count('blank') })].join(t('common.comma'))), h('span', { class: 'gap' }),
        select(my.sort, [['name', t('attendance.sort_name')], ['blank', t('attendance.sort_blank')]], (v) => { my.sort = v; pick(); paint() }, { style: 'width:auto', 'aria-label': t('attendance.sort'), 'data-at': 'sort' })),
      h('div', { class: 'scroll', 'data-scroll': 'people' }, rows.length ? rows.map(person)
        : h('div', { class: 'blank' }, t('attendance.no_match'), btn(t('common.clear_filter'), () => { my.filter = 'all'; my.find = ''; byId('a-find').value = ''; pick(); paint() }, 'small')))])))
  }

  function draw() {
    drawn = JSON.stringify([S.classes, S.today])
    if (!S.classes.length) return put('screen', h('div', { class: 'card pane', style: 'flex:1' }, nobody()))
    if (!S.classes.some((c) => c.id === my.class_id)) my.class_id = S.classes[0].id
    if (!my.day || my.day > S.today) my.day = S.today
    filters = h('div', { class: 'card filters' })
    tiles = h('div', { class: 'tiles', role: 'group', 'aria-label': t('tab.attendance') })
    list = h('div', { class: 'card pane', style: 'flex:1' })
    drawFilters()
    put('screen', filters, h('div', { class: 'day' }, tiles, list))
    paint()
    return load(true)
  }
  async function refresh() {
    if (drawn !== JSON.stringify([S.classes, S.today])) await keeping(byId('screen'), draw)
    else if (S.classes.length) await load()
  }
  return { draw, refresh }
})()

const Exams = (() => {
  const my = { class_id: null, kind: '', rows: null, failed: null, id: null, exam: null, show: 'list' }
  let left, right, cols, drawn = '', turn = 0
  const kindChip = (kind) => h('span', { class: `chip kindchip k-${kind}` }, t(`kind.${kind}`))
  const draws = () => { if (U.tab === 'exams') paint() }

  async function readList() {
    const mine = ++turn
    let rows = my.rows, failed = null
    try { rows = (await call('exams', { class_id: my.class_id ?? undefined, kind: my.kind || undefined })).rows } catch (e) { failed = e }
    if (mine !== turn) return
    Object.assign(my, { rows, failed })
    // With room for both sides, the newest exam is open from the start.
    if (my.id == null && rows?.length && innerWidth >= 900) {
      my.id = rows[0].id
      readExam()
    }
    draws()
  }
  async function readExam() {
    const { id } = my
    if (!id) return
    try {
      const exam = await call('exam', { id })
      if (my.id === id) my.exam = exam
    } catch (e) {
      if (my.id !== id) return
      Object.assign(my, { id: null, exam: null, show: 'list' })
      if (!String(e.message).includes('error.gone')) sayError(e)
    }
    draws()
  }
  const load = () => Promise.all([readList(), readExam()])
  async function open(id) {
    Object.assign(my, { id, show: 'body' })
    paint()
    await readExam()
    if (U.tab === 'exams' && my.id === id && left.offsetParent == null) right.querySelector('.back button')?.focus({ preventScroll: true })
  }
  const remove = once(async () => {
    const { id, name, students } = my.exam
    if (!(await confirmAsk(t('exam.delete_title'), t('exam.delete_body', { name, n: students.filter((s) => s.on).length }), t('common.delete'), true))) return
    await call('exam.delete', { id })
    Object.assign(my, { id: null, exam: null, show: 'list' })
    say(t('exam.deleted'))
    await reload()
  })
  const create = once(async () => {
    if (!S.classes.length) { goTab('roster'); return say(t('roster.empty')) }
    openForm(await call('exam', { class_id: my.class_id ?? S.classes[0].id }))
  })

  const row = (e) => h('button', { class: 'item low', type: 'button', 'data-exam': e.id, 'data-at': `exam-${e.id}`, 'aria-current': String(e.id === my.id), onclick: () => open(e.id) },
    h('span', {}, h('b', { class: 'cut', style: 'font-size:14px' }, e.name), kindChip(e.kind), e.hidden && h('span', { class: 'hint', title: t('exam.hidden') }, svg('lock', 13), h('span', { class: 'unseen' }, t('exam.hidden')))),
    h('span', {}, h('span', { class: 'chip group cut' }, e.class), h('span', { class: 'gap' }), h('span', { class: 'hint num' }, shortDots(e.day))))
  const figure = (name, value, lead) => h('div', { class: `figure${lead ? ' lead' : ''}` }, name, h('b', { class: 'num' }, value))
  function detail(e) {
    const took = e.students.filter((s) => s.on), away = e.students.filter((s) => !s.on).map((s) => s.name)
    return [h('div', { class: 'back' }, btn(t('common.back'), () => { my.show = 'list'; paint(); left.querySelector('[aria-current="true"]')?.focus() }, 'small bare', { icon: 'left' })),
      h('div', { class: 'scroll', 'data-scroll': 'exam' }, h('div', { class: 'detail' },
        h('header', {}, h('h2', {}, e.name), kindChip(e.kind), e.hidden && h('span', { class: 'chip' }, svg('lock', 12), t('exam.hidden')), h('span', { class: 'gap' }),
          btn(t('common.delete'), remove, 'small danger', { id: 'exam-delete' }), btn(t('common.edit'), once(async () => openForm(await call('exam', { id: e.id }))), 'small', { id: 'exam-edit' })),
        h('div', { class: 'facts' }, h('span', { class: 'chip group' }, e.class), h('span', { class: 'num' }, dots(e.day)), e.scope.map((s) => h('span', { class: 'chip' }, s))),
        e.note && h('p', { class: 'said-text' }, e.note),
        e.graded && h('div', { class: 'figures' }, figure(t('exam.full'), inUnit(e.full, e.unit)), e.items && figure(t('exam.items'), inUnit(e.items, 'count')), figure(t('exam.average'), e.average == null ? '-' : inUnit(e.average, e.unit), true)),
        h('div', {}, took.length ? took.map((s) => h('div', { class: 'score' }, h('span', { class: 'face', 'aria-hidden': 'true' }, first(s.name)),
          h('div', { style: 'flex:1;min-width:0' }, h('b', {}, s.name), s.comment && h('div', { class: 'hint wrap' }, s.comment)),
          e.graded && s.score != null && h('span', { class: 'pill num' }, h('b', {}, score(s.score)), t('exam.out_of', { full: e.full })))) : h('p', { class: 'hint' }, t('exam.nobody')),
        away.length > 0 && h('p', { class: 'hint', style: 'padding-top:12px' }, t('exam.not_taken', { names: away.join(t('common.comma')) })))))]
  }
  const drawList = () => my.failed ? [h('div', { class: 'blank' }, h('p', {}, errorText(my.failed)), btn(t('common.retry'), readList))]
    : !my.rows ? [h('div', { class: 'blank' }, spin())]
    : my.rows.length ? [h('div', { class: 'scroll', 'data-scroll': 'exams' }, my.rows.map(row))]
    : [h('div', { class: 'blank' }, my.class_id || my.kind ? [t('exam.empty_match'), btn(t('common.clear_filter'), () => { my.class_id = null; my.kind = ''; draw() }, 'small')] : t('exam.empty'))]
  const inside = () => (my.show === 'body' ? my.id : null)
  /** The way of the app to an exam. With none the newest opens by itself again. */
  function go(id) {
    if (id || inside()) Object.assign(my, { id, exam: my.id === id ? my.exam : null, show: id ? 'body' : 'list' })
  }
  function paint() {
    cols.dataset.show = my.show
    marked()
    keeping(left, () => fill(left, ...drawList()))
    const e = my.exam?.id === my.id && my.exam
    if (right.dataset.shown !== String(my.id)) fill(right)
    right.dataset.shown = my.id
    keeping(right, () => fill(right, ...(e ? detail(e) : [h('div', { class: 'blank' }, my.id ? spin() : t('exam.pick'))])))
  }
  function draw() {
    drawn = JSON.stringify(S.classes)
    if (!S.classes.some((c) => c.id === my.class_id)) my.class_id = null
    left = h('div', { class: 'card pane' })
    right = h('div', { class: 'card pane' })
    cols = h('div', { class: 'cols' }, left, right)
    put('screen', h('div', { class: 'card filters' },
      classSelect(my.class_id, (id) => { my.class_id = id; readList() }, { all: true, id: 'e-class', style: 'flex:0 1 190px' }),
      select(my.kind, [['', t('exam.all_kinds')], ...KINDS.map((k) => [k, t(`kind.${k}`)])], (v) => { my.kind = v; readList() }, { id: 'e-kind', style: 'flex:0 1 140px', 'aria-label': t('exam.kind') }),
      h('span', { class: 'gap' }), btn(t('exam.new'), create, 'main', { id: 'new-exam', icon: 'plus' })), cols)
    paint()
    return load()
  }
  async function refresh() {
    if (drawn !== JSON.stringify(S.classes)) await keeping(byId('screen'), draw)
    else await load()
  }

  // ---------- putting an exam in, and changing it ----------
  function openForm(exam) {
    const typed = (e) => ({ ...e, full: String(e.full ?? ''), items: String(e.items ?? ''), students: e.students.map((s) => ({ ...s, score: s.score == null ? '' : score(s.score) })) })
    let d = typed(exam), clean = JSON.stringify(d), conflict = null, saving = false, tag = ''
    const over = (s) => d.graded && s.on && Number(d.full) > 0 && Number(s.score) > Number(d.full)
    const band = h('div'), info = h('div', { 'data-scroll': 'info' }), people = h('div', { 'data-scroll': 'people' }), foot = h('div', { class: 'foot' })
    const title = h('h2', { id: 'x-title' }, t(d.id ? 'exam.edit_title' : 'exam.new'))
    const box = h('div', { id: 'exam-form', class: 'dialog', role: 'dialog', 'aria-modal': 'true', 'aria-labelledby': 'x-title' },
      h('header', {}, title, h('span', { class: 'gap' }), icoBtn('x', t('common.close'), () => close(), { id: 'x-close' })), band, h('div', { class: 'halves' }, info, people), foot)
    const label = (text, ...field) => {
      field.find((f) => /^(SELECT|INPUT|TEXTAREA)$/.test(f?.tagName))?.setAttribute('aria-label', text)
      return h('label', { class: 'label' }, text, ...field)
    }

    const dirty = () => JSON.stringify(d) !== clean || tag.trim() !== ''
    const discard = () => confirmAsk(t('common.discard_title'), t('common.discard_body'), t('common.discard'), true)
    const close = once(async () => { if (!saving && (!dirty() || await discard())) shut() })

    function addTag() {
      const v = tag.trim().replace(/\s+/g, ' ').slice(0, 40)
      tag = ''
      if (v && d.scope.length < 5 && !d.scope.includes(v)) d.scope = [...d.scope, v]
    }
    const tagKeys = (e) => {
      if (e.isComposing || e.keyCode === 229) return
      if (e.key === 'Enter') { e.preventDefault(); addTag(); paintInfo() }
      if (e.key === 'Backspace' && !tag && d.scope.length) { d.scope = d.scope.slice(0, -1); paintInfo() }
    }
    const moveOn = (e) => {
      const step = { Enter: 1, ArrowDown: 1, ArrowUp: -1 }[e.key]
      if (!step || e.isComposing) return
      e.preventDefault()
      const all = [...people.querySelectorAll('.pointed input:not(:disabled)')], next = all[all.indexOf(e.target) + step]
      next?.focus()
      next?.select()
    }
    const changeClass = once(async (id) => {
      const wrote = d.students.some((s) => s.score !== '' || s.comment)
      try {
        if (wrote && !(await discard())) return
        const fresh = await call('exam', { class_id: id })
        d = { ...d, class_id: id, class: fresh.class, students: typed(fresh).students }
      } finally { paintPeople() }
    })

    function paintInfo() {
      const full = d.scope.length >= 5
      keeping(info, () => fill(info,
        h('div', { class: 'row' }, h('div', { style: 'flex:0 0 116px' }, label(t('exam.kind'), select(d.kind, [...(d.kind ? [] : [['', '-']]), ...KINDS.map((k) => [k, t(`kind.${k}`)])], (v) => { d.kind = v }, { id: 'x-kind' }))),
          label(t('exam.name'), h('input', { id: 'x-name', class: 'field low', type: 'text', maxlength: 80, value: d.name, oninput: (e) => { d.name = e.target.value } }))),
        label(t('exam.day'), h('input', { id: 'x-day', class: 'field low', type: 'date', value: d.day, oninput: (e) => { d.day = e.target.value } })),
        h('label', { class: 'row' }, h('input', { id: 'x-graded', class: 'switch', type: 'checkbox', role: 'switch', checked: d.graded, onchange: (e) => { d.graded = e.target.checked; paintInfo(); paintPeople() } }), h('span', {}, h('b', {}, t('exam.graded')), h('span', { class: 'hint', style: 'display:block' }, t('exam.graded_hint')))),
        d.graded && h('div', { class: 'row' }, label(t('exam.unit'), select(d.unit, ['point', 'count'].map((u) => [u, t(`unit.${u}`)]), (v) => { d.unit = v; paintInfo(); paintPeople() }, { id: 'x-unit' })),
          label(t('exam.full'), strictField(d.full, (v) => wholeText(v, 4), (v) => { d.full = v; paintPeople() }, { id: 'x-full', inputmode: 'numeric' })),
          d.unit === 'point' && label(t('exam.items'), strictField(d.items, (v) => wholeText(v, 3), (v) => { d.items = v }, { id: 'x-items', inputmode: 'numeric' }))),
        h('div', { class: 'label', role: 'group', 'aria-label': t('exam.scope') }, t('exam.scope'), h('span', { class: 'tags' },
          d.scope.map((s) => h('span', { class: 'chip' }, h('span', { class: 'cut' }, s), h('button', { class: 'drop', type: 'button', 'aria-label': t('exam.scope_remove', { name: s }), onclick: () => { d.scope = d.scope.filter((x) => x !== s); paintInfo(); byId('x-scope').focus() } }, svg('x', 12)))),
          h('input', { id: 'x-scope', type: 'text', maxlength: 40, value: tag, disabled: full, placeholder: full ? '' : t('exam.scope_place'), 'aria-label': t('exam.scope'), oninput: (e) => { tag = e.target.value }, onkeydown: tagKeys }))),
        label(t('exam.note'), h('textarea', { id: 'x-note', class: 'field', rows: 2, maxlength: 500, value: d.note, oninput: (e) => { d.note = e.target.value } })),
        h('label', { class: 'row' }, h('input', { id: 'x-hidden', class: 'switch', type: 'checkbox', role: 'switch', checked: d.hidden, onchange: (e) => { d.hidden = e.target.checked } }), h('span', {}, h('b', {}, t('exam.hidden')), h('span', { class: 'hint', style: 'display:block' }, t('exam.hidden_hint'))))))
    }
    function taker(s) {
      const id = s.student_id, limit = () => Number(d.full)
      return h('div', { class: `taker${s.on ? '' : ' off'}${d.graded ? '' : ' worded'}` },
        h('input', { class: 'check', type: 'checkbox', checked: s.on, 'data-at': `on-${id}`, 'aria-label': t('exam.take', { name: s.name }), onchange: (e) => { s.on = e.target.checked; paintPeople() } }),
        h('span', { class: 'face', 'aria-hidden': 'true' }, first(s.name)), h('b', { class: 'cut', title: s.name }, s.name),
        d.graded && h('span', { class: 'pointed' }, strictField(s.score, (v) => scoreText(v, limit()), (v) => { s.score = v }, { 'data-at': `score-${id}`, class: `field low num${over(s) ? ' wrong' : ''}`, disabled: !s.on, 'aria-label': t('exam.score_of', { name: s.name }), onkeydown: moveOn,
          onblur: (e) => { if (s.score !== '') { s.score = Number.isFinite(Number(s.score)) ? score(Number(s.score)) : ''; e.target.value = s.score } e.target.classList.toggle('wrong', over(s)) } }),
        h('span', { class: 'hint num' }, t('exam.out_of', { full: limit() ? inUnit(limit(), d.unit) : '-' }))),
        h('input', { class: 'field low remark', type: 'text', maxlength: 500, value: s.comment, disabled: !s.on, 'data-at': `said-${id}`, placeholder: t('exam.comment'), 'aria-label': t('exam.comment_of', { name: s.name }), oninput: (e) => { s.comment = e.target.value } }))
    }
    function paintPeople() {
      const on = d.students.filter((s) => s.on).length, all = d.students.length
      const every = h('input', { class: 'check', type: 'checkbox', checked: all > 0 && on === all, disabled: !all, 'data-at': 'every', onchange: (e) => { for (const s of d.students) s.on = e.target.checked; paintPeople() } })
      every.indeterminate = on > 0 && on < all
      keeping(people, () => fill(people,
        h('div', { class: 'row wraps' }, classSelect(d.class_id, changeClass, { id: 'x-class', style: 'flex:0 1 190px', disabled: !!d.id }), h('label', { class: 'row' }, every, t('common.select_all'), h('span', { class: 'hint num' }, t('common.of_people', { n: on, total: all })))),
        all ? h('div', {}, d.students.map(taker)) : h('div', { class: 'blank' }, t('bad.exam_empty_class'))))
    }
    function paintRest() {
      const act = (text, work) => btn(text, work, 'small')
      fill(band, ...(conflict ? [h('div', { class: 'notice', role: 'alert' }, t(conflict === 'gone' ? 'exam.gone' : 'exam.conflict'), h('span', { class: 'gap' }),
        conflict === 'changed' && [act(t('report.conflict_load'), once(async () => { d = typed(await call('exam', { id: d.id })); clean = JSON.stringify(d); tag = ''; conflict = null; paintAll() })), act(t('report.conflict_mine'), () => save(true))])] : []))
      const busy = saving && t('report.saving')
      keeping(foot, () => fill(foot, h('span', { class: 'gap' }), btn(t('common.cancel'), () => close(), '', { 'data-at': 'cancel', disabled: saving }), btn(busy || t('common.save'), () => save(), 'main', { id: 'x-save', disabled: saving })))
    }
    const paintAll = () => { paintInfo(); paintPeople(); paintRest() }

    /** The first thing that is missing: [words, field]. */
    function missing() {
      const on = d.students.filter((s) => s.on), full = Number(d.full), at = (s) => `[data-at="score-${s.student_id}"]`
      if (!d.class_id) return [t('bad.exam_class'), '#x-class']
      if (!d.students.length) return [t('bad.exam_empty_class'), '#x-class']
      if (!isDay(d.day)) return [t('bad.exam_day'), '#x-day']
      if (d.graded && !(full >= 1)) return [t('bad.exam_full'), '#x-full']
      const above = on.filter(over)
      if (above.length) return [t('exam.over', { n: above.length }), at(above[0])]
      if (d.graded && d.unit === 'point' && d.items !== '' && !(Number(d.items) >= 1)) return [t('bad.exam_items'), '#x-items']
      if (!d.kind) return [t('bad.exam_kind'), '#x-kind']
      if (!d.name.trim()) return [t('bad.exam_name'), '#x-name']
      const blank = d.graded && on.find((s) => s.score === '' || !Number.isFinite(Number(s.score)))
      if (blank) return [t('bad.exam_score'), at(blank)]
    }
    async function save(force = false) {
      if (saving) return
      if (tag.trim()) { addTag(); paintInfo() }
      const bad = missing()
      if (bad) { say(bad[0], { error: true }); return box.querySelector(bad[1])?.focus() }
      saving = true
      paintRest()
      try {
        const students = d.students.map((s) => ({ ...s, score: s.on && d.graded ? Number(s.score) : null }))
        const a = await call('exam.save', { exam: { ...d, name: d.name.trim(), full: Number(d.full) || 100, items: d.graded && d.unit === 'point' && d.items ? Number(d.items) : null, students }, force })
        saving = false
        if (a.conflict) {
          conflict = a.conflict
          if (conflict === 'gone') Object.assign(d, { id: null, rev: 0 })
          return paintRest()
        }
        shut()
        Object.assign(my, { id: a.id, show: 'body' })
        say(a.dropped?.length ? t('report.dropped', { names: a.dropped.join(t('common.comma')) }) : t('common.saved'))
        await reload()
      } catch (e) { sayError(e) } finally { saving = false; if (box.isConnected) paintRest() }
    }
    paintAll()
    const shut = cover(box, () => close())
    if (!d.id) byId('x-name').focus()
  }
  return { draw, refresh, inside, go }
})()

const Roster = (() => {
  /** `adding`, `naming` and `editing` hold what is being typed in place: a new class, the class's name, a student's name. */
  const my = { class_id: null, rows: null, read: null, failed: null, adding: null, naming: null, editing: null, names: '', show: 'list' }
  let left, right, people, head, cols, turn = 0
  const picked = () => S.classes.find((c) => c.id === my.class_id)
  const typing = (box) => box.contains(document.activeElement) && document.activeElement.matches('input')

  async function load() {
    const id = my.class_id, mine = ++turn
    if (id == null) return
    let rows = null, failed = null
    try { rows = (await call('students', { class_id: id })).rows } catch (e) { failed = e }
    if (mine !== turn) return
    Object.assign(my, { rows, failed, read: id })
    if (U.tab === 'roster' && people && !typing(people)) paintPeople()
  }
  function choose(id) {
    Object.assign(my, { class_id: id, naming: null, editing: null, names: my.class_id === id ? my.names : '', show: 'body' })
    paint()
    return load()
  }

  /** A name typed in place: Enter keeps it, Escape leaves it, going elsewhere keeps it when it was changed. */
  function nameField(was, most, label, id, onkeep, onleave) {
    let over = false
    const end = async (keep, stay) => {
      if (over) return
      const name = el.value.trim().replace(/\s+/g, ' ')
      over = true
      if (!keep || (name === was && (was || !stay))) return onleave()
      try { await onkeep(name) } catch (e) {
        over = false
        sayError(e)
        if (stay && el.isConnected) el.focus()
      }
    }
    const el = h('input', { id, class: 'field low', type: 'text', maxlength: most, value: was, placeholder: label, 'aria-label': label, onblur: () => el.isConnected && end(true),
      onkeydown: (e) => {
        if (e.isComposing || e.keyCode === 229) return
        if (e.key === 'Enter') { e.preventDefault(); end(true, true) }
        if (e.key === 'Escape') { e.stopPropagation(); end(false) }
      } })
    el.keep = () => end(true, true)
    return el
  }
  const addClass = async (name) => {
    if (!name) throw new Error('bad.class_name')
    const { id } = await call('class.add', { name })
    await reload()
    Object.assign(my, { adding: null, class_id: id, naming: null, editing: null, names: '', show: 'body' })
    draw()
    byId('add-names')?.focus()
  }
  const removeClass = once(async () => {
    const { id, name } = picked()
    const n = await call('class.count', { id })
    if (!(await confirmAsk(t('roster.delete_class_title', { name }), t('roster.delete_class_body', n), t('roster.delete_class'), true))) return
    await call('class.delete', { id })
    Object.assign(my, { class_id: null, rows: null, show: 'list' })
    say(t('roster.deleted'))
    await reload()
  })
  const removeStudent = once(async ({ id, name }) => {
    if (!(await confirmAsk(t('roster.delete_student_title', { name }), t('roster.delete_student_body'), t('common.delete'), true))) return
    await call('student.delete', { id })
    say(t('roster.deleted'))
    await reload()
  })
  const addStudents = once(async () => {
    const names = my.names.split(/\r?\n/).map((n) => n.trim().replace(/\s+/g, ' ')).filter(Boolean)
    if (!names.length) { byId('add-names').focus(); return say(t('bad.student_name'), { error: true }) }
    const { added, skipped } = await call('students.add', { class_id: my.class_id, names })
    my.names = ''
    byId('add-names').value = ''
    byId('add-names').focus()
    say([added > 0 && t('roster.added', { n: added }), skipped.length > 0 && t('roster.skipped', { n: skipped.length })].filter(Boolean).join('. '))
    await reload()
  })

  function paintClasses() {
    const adding = my.adding != null || !S.classes.length
    const field = adding && nameField('', 60, t('roster.class_name'), 'class-name', addClass, () => { my.adding = null; paintClasses(); byId('new-class')?.focus() })
    keeping(left, () => fill(left, h('div', { class: 'bar' }, h('b', { class: 'gap' }, t('roster.classes')), btn(t('roster.new_class'), () => { my.adding = ''; paintClasses(); byId('class-name').focus() }, 'small', { id: 'new-class', icon: 'plus', disabled: adding })),
      adding && h('div', { class: 'bar' }, field, btn(t('roster.add'), () => field.keep(), 'main', { id: 'add-class', onmousedown: (e) => e.preventDefault() })),
      S.classes.length ? h('div', { class: 'scroll', 'data-scroll': 'classes' }, S.classes.map((c) => h('button', { class: 'item low', type: 'button', 'data-class': c.id, 'data-at': `class-${c.id}`, 'aria-current': String(c.id === my.class_id), onclick: () => choose(c.id) },
        h('span', {}, h('b', { class: 'cut' }, c.name), h('span', { class: 'gap' }), h('span', { class: 'chip num' }, t('common.people', { n: c.students }))))))
        : h('span')))
  }
  function paintHead() {
    const c = picked()
    fill(head, h('div', { class: 'back' }, icoBtn('left', t('common.back'), () => { my.show = 'list'; paint(); left.querySelector('[aria-current="true"]')?.focus() })),
      ...(my.naming != null
        ? [nameField(c.name, 60, t('roster.class_name'), 'class-rename', async (name) => { if (!name) throw new Error('bad.class_name'); await call('class.rename', { id: c.id, name }); my.naming = null; await reload(); paintHead() }, () => { my.naming = null; paintHead(); byId('rename-class')?.focus() })]
        : [h('h2', { class: 'cut' }, c.name), h('span', { class: 'gap' }), btn(t('roster.rename'), () => { my.naming = c.name; paintHead(); byId('class-rename').select() }, 'small', { id: 'rename-class' }), btn(t('roster.delete_class'), removeClass, 'small danger', { id: 'delete-class' })]))
  }
  function student(s) {
    const stop = () => { my.editing = null; paintPeople(); people.querySelector(`[data-at="name-${s.id}"]`)?.focus() }
    return h('div', { class: 'person short' }, h('span', { class: 'face', 'aria-hidden': 'true' }, first(s.name)),
      my.editing === s.id
        ? nameField(s.name, 40, t('roster.rename_student', { name: s.name }), 'student-rename', async (name) => { if (!name) throw new Error('bad.student_name'); await call('student.rename', { id: s.id, name }); s.name = name; stop(); await reload() }, stop)
        : h('button', { class: 'link cut', type: 'button', 'data-at': `name-${s.id}`, 'aria-label': t('roster.rename_student', { name: s.name }), title: s.name, onclick: () => { my.editing = s.id; paintPeople(); byId('student-rename').select() } }, s.name),
      h('span', { class: 'gap' }), icoBtn('trash', t('roster.delete_student', { name: s.name }), () => removeStudent(s), { 'data-at': `drop-${s.id}` }))
  }
  function paintPeople() {
    const ready = my.read === my.class_id
    keeping(people, () => fill(people, ...(ready && my.failed ? [h('div', { class: 'blank' }, errorText(my.failed), btn(t('common.retry'), load))]
      : !ready || !my.rows ? [h('div', { class: 'blank' }, spin())]
      : my.rows.length ? [h('div', { class: 'scroll', 'data-scroll': 'students' }, my.rows.map(student))]
      : [h('div', { class: 'blank' }, t('roster.no_students'))])))
  }
  const inside = () => (my.show === 'body' ? my.class_id : null)
  /** The way of the app to a class. With none the first one is shown again. */
  function go(id) {
    if (id || inside()) Object.assign(my, { class_id: id, naming: null, editing: null, names: my.class_id === id ? my.names : '', show: id ? 'body' : 'list' })
  }
  function paint() {
    cols.dataset.show = my.show
    marked()
    paintClasses()
    if (!picked()) return fill(right, h('div', { class: 'blank' }, t('roster.empty')))
    head = h('div', { class: 'bar' })
    people = h('div', { class: 'pane', style: 'flex:1' })
    paintHead()
    paintPeople()
    fill(right, head, people, h('div', { class: 'foot adding' },
      h('textarea', { id: 'add-names', class: 'field', rows: 2, value: my.names, placeholder: t('roster.names_place'), 'aria-label': t('roster.names_place'), oninput: (e) => { my.names = e.target.value }, onkeydown: (e) => { if (e.key === 'Enter' && (e.metaKey || e.ctrlKey)) addStudents() } }),
      btn(t('roster.add_students'), addStudents, 'main', { id: 'add-students' })))
  }
  function draw() {
    if (!picked()) Object.assign(my, { class_id: S.classes[0]?.id ?? null, naming: null, editing: null, names: '', show: 'list' })
    left = h('div', { class: 'card pane' })
    right = h('div', { class: 'card pane' })
    cols = h('div', { class: 'cols' }, left, right)
    put('screen', cols)
    paint()
    if (!S.classes.length) byId('class-name').focus()
    return load()
  }
  async function refresh() {
    if (!picked() || !right.contains(people)) return typing(left) ? undefined : draw()
    if (!typing(left)) paintClasses()
    if (!typing(head)) paintHead()
    await load()
  }
  const show = (id) => {
    if (S.classes.some((c) => c.id === id)) Object.assign(my, { class_id: id, names: my.class_id === id ? my.names : '', editing: null, naming: null, show: 'body' })
    goTab('roster')
  }
  return { draw, refresh, show, inside, go }
})()
