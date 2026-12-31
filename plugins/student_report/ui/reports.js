// Reports: the list on the left, the one being written on the right.
const Reports = (() => {
  const LONGEST = 2000, MOST_FILES = 30, BIGGEST_FILE = 50 * 1024 * 1024
  const wide = matchMedia('(min-width: 900px)')
  const list = { rows: [], more: false, read: false, class_id: '', status: 'all', student: '', turn: 0, busy: false }
  /** The form on the right as contract.md has it, and what goes with it. */
  let form = null
  let saved = ''
  let material = null
  let missing = []
  let opened = ''
  /** The last reading of the numbers. Saving and previews wait for it, because it also picks the exams. */
  let numbers = Promise.resolve()
  let numbersOf = ''
  let notice = null
  /** The AI writing opinions: { id, done, total, put, ai, plain, skipped, hands }. `hands` are the students the person touched meanwhile. */
  let job = null
  let summary = { wish: '', busy: false, draft: '' }
  let saving = false
  /** Every picture of a finished report being saved: { id, n, total }. */
  let packing = null
  let started = false
  /** What the app asked for before anything was read. */
  let wanted = null
  /** Which opening of a form this is. Late answers for another one are dropped. */
  let showing = 0
  let seen = null
  let root = null
  let rootOf = null
  let ui = null
  const cards = new Map()

  const today = () => dayOf(new Date())
  const done = () => !!form?.done_at
  const kidKey = (k) => String(k.student_id ?? `r${k.row}`)
  const newKid = (s) => ({ row: null, student_id: s.student_id, name: s.name, on: true, phrase: 1, touched: false, opinion: '', draft: '', doubt: false, files: [] })
  const chosen = () => form.students.filter((k) => k.on)
  /** What the person can lose. Reading a draft is not a change. */
  const content = (f) => JSON.stringify([f.class_id, f.name, f.start, f.end, f.with_marks, f.with_scores, f.with_average, f.with_scores ? [...f.exams].sort() : [], f.opinion, f.writer,
    f.students.map((k) => [kidKey(k), k.on, k.phrase, k.opinion, k.files.map((a) => a.id)])])
  const dirty = () => !!form && !done() && content(form) !== saved
  const hold = (what) => call('form.keep', { form: what }).catch(console.error)
  const keep = () => hold(dirty() ? form : null)
  const keepSoon = later(keep, 1000)
  document.addEventListener('visibilitychange', () => { if (document.hidden && dirty()) { keepSoon.stop(); keep() } })

  // ---------- the list ----------
  async function readRows(offset = 0) {
    const { rows, more } = await call('reports', { status: list.status, ...(list.class_id && { class_id: Number(list.class_id) }), ...(list.student.trim() && { student: list.student.trim() }), offset })
    return { rows, more }
  }
  /** Reads the list again, as far as it was read. */
  async function readList() {
    const turn = ++list.turn, had = list.rows.length
    let { rows, more } = await readRows()
    while (more && rows.length < had) {
      const next = await readRows(rows.length)
      rows = rows.concat(next.rows)
      more = next.more && next.rows.length > 0
    }
    if (turn !== list.turn) return
    Object.assign(list, { rows, more, read: true })
    drawList()
  }
  async function readMore() {
    if (!list.more || list.busy) return
    list.busy = true
    const turn = list.turn
    try {
      const next = await readRows(list.rows.length)
      if (turn !== list.turn) return
      const have = new Set(list.rows.map((r) => r.id))
      list.rows.push(...next.rows.filter((r) => !have.has(r.id)))
      list.more = next.more && next.rows.length > 0
      drawList()
    } catch (e) { sayError(e) } finally { list.busy = false }
  }
  const filter = (part) => {
    Object.assign(list, part, { rows: [] })
    ui.list.scrollTop = 0
    readList().catch(sayError)
  }
  const findSoon = later(() => filter({ student: ui.find.value }), 250)
  const filtered = () => !!list.class_id || list.status !== 'all' || !!list.student.trim()
  function clearFilter() {
    findSoon.stop()
    ui.find.value = ''
    ui.byStatus.value = 'all'
    ui.byClass.value = ''
    filter({ class_id: '', status: 'all', student: '' })
  }
  function drawList() {
    if (!ui) return
    zone(ui.list, [list.rows, list.read, filtered(), form?.id], () => list.rows.length ? list.rows.map((r) =>
      h('button', { class: 'item', type: 'button', id: `report-${r.id}`, 'data-report': r.id, 'aria-current': String(r.id === form?.id), onclick: () => open(r.id) },
        h('span', {}, h('b', { class: 'cut' }, r.name), h('span', { class: 'chip num' }, t('common.people', { n: r.count })), h('span', { class: 'gap' }), h('span', { class: `chip ${r.done ? '' : 'plain'}` }, t(r.done ? 'report.done' : 'report.draft'))),
        h('span', {}, h('span', { class: 'chip group' }, h('span', { class: 'cut' }, r.class)), h('span', { class: 'hint cut' }, r.writer), h('span', { class: 'gap' }), h('span', { class: 'hint num' }, dots(r.day)))))
      : h('div', { class: 'blank' }, !list.read ? spin() : filtered() ? [t('report.empty_match'), btn(t('common.clear_filter'), clearFilter, 'small')] : t('report.empty')))
  }

  // ---------- opening and leaving ----------
  function forget() {
    if (job) call('drafts.stop', { job: job.id }).catch(console.error)
    job = null
    notice = null
    summary = { wish: '', busy: false, draft: '' }
  }
  /** Asks before what was written is thrown away. */
  async function leave() {
    if (dirty() && !(await confirmAsk(t('report.leave_title'), t('report.leave_body'), t('common.discard'), true))) return false
    keepSoon.stop()
    hold(null)
    return true
  }
  /** Puts another form on the right. */
  function show(next, { keepNotice = null } = {}) {
    forget()
    showing++
    form = next
    material = null
    missing = []
    numbersOf = ''
    notice = keepNotice
    opened = today()
    saved = form ? content(form) : ''
    cards.clear()
    drawForm()
    drawList()
  }
  function take({ form: next, material: numbersNow, missing: gone }) {
    material = numbersNow
    missing = next.done_at ? [] : gone
    numbersOf = [next.class_id, next.start, next.end].join()
    saved = content(next)
  }
  const open = once(async (id) => {
    if (form?.id === id) return showPane('body')
    if (!(await leave())) return
    await load(id)
    showPane('body')
  })
  async function load(id, options) { shows(await call('report', { id }), options) }
  function shows(got, options) {
    show(got.form, options)
    take(got)
    sync()
  }
  /** The report the person opened, `new` for one not saved yet, null for the list and what is open beside it by itself. */
  const inside = () => (form && ui?.cols.dataset.show === 'body' ? form.id ?? 'new' : null)
  /** The way of the app to what `inside` told. False when the person stays with what is not saved. */
  async function go(id) {
    if (!started) { wanted = id; return true }
    if (id == null) {
      const newest = list.rows[0]?.id
      if (wide.matches && inside() != null && newest !== form.id) {
        if (!(await leave())) return false
        if (newest) await load(newest)
        else show(null)
      }
      showPane('list')
      return true
    }
    if (form && (form.id ?? 'new') === id) { showPane('body'); return true }
    if (id === 'new') { await start(); return inside() === 'new' }
    let got
    try { got = await call('report', { id }) } catch (e) {
      if (!String(e?.message).includes('error.gone')) throw e
      return go(null)
    }
    if (!(await leave())) return false
    shows(got)
    showPane('body')
    return true
  }
  const start = once(async (part = {}) => {
    if (!(await leave())) return
    const [first] = thisMonth(today()), klass = part.class_id ?? (list.class_id || (S.classes.length === 1 ? S.classes[0].id : null))
    show({ id: null, rev: 0, class_id: null, class: '', name: '', start: part.start ?? first, end: part.end ?? today(), with_marks: !!part.on, with_scores: !!part.on, with_average: true, exams: [], opinion: '', writer: S.writer ?? '', done_at: null, students: [] })
    if (klass) await setClass(Number(klass))
    saved = content(form)
    showPane('body')
  })
  async function setClass(id) {
    form.class_id = id
    form.class = S.classes.find((c) => c.id === id)?.name ?? ''
    form.students = []
    await readNumbers({ kids: true })
  }
  /** Reads what the class has in the period. A new period picks all of its exams again. */
  function readNumbers({ kids = false } = {}) {
    const mine = form, key = [mine.class_id, mine.start, mine.end].join()
    const other = key !== numbersOf || kids
    if (!mine.class_id || !isDay(mine.start) || !isDay(mine.end) || mine.start > mine.end) {
      if (other) { material = null; mine.exams = []; numbersOf = '' }
      sync()
      return Promise.resolve()
    }
    numbersOf = key
    numbers = (async () => {
      try {
        const got = await call('material', { class_id: mine.class_id, start: mine.start, end: mine.end })
        if (form !== mine || numbersOf !== key) return
        material = got
        const inside = got.exams.map((e) => e.id), clean = !dirty()
        mine.exams = other ? inside : inside.filter((id) => mine.exams.includes(id))
        if (kids || (!mine.id && !mine.students.length)) mine.students = got.students.map(newKid)
        if (clean && !other) saved = content(mine)
        const have = new Set(mine.students.map((k) => k.student_id))
        missing = got.students.filter((s) => !have.has(s.student_id)).map(({ student_id, name }) => ({ student_id, name }))
      } catch (e) {
        if (form === mine && numbersOf === key) { numbersOf = ''; sayError(e) }
      }
      if (form === mine) sync()
    })()
    sync()
    return numbers
  }

  // ---------- saving ----------
  /** The first thing that is missing, in the order the form asks for it. */
  function lack() {
    if (!form.class_id) return 'class'
    if (!isDay(form.start)) return 'start'
    if (!isDay(form.end)) return 'end'
    if (form.end < form.start) return 'order'
    if (!form.name.trim()) return 'name'
    return chosen().length ? null : 'nobody'
  }
  function point(what) {
    const el = byId({ class: 'r-class', start: 'r-start', end: 'r-end', order: 'r-end', name: 'r-name', nobody: 'r-all' }[what])
    if (!el) return
    el.classList.add('wrong')
    el.setAttribute('aria-invalid', 'true')
    el.scrollIntoView({ block: 'center' })
    el.focus({ preventScroll: true })
  }
  const save = once(async ({ finish = false, force = false } = {}) => {
    const what = lack()
    if (what) { say(t(`bad.${what}`), { error: true }); return point(what) }
    const unread = chosen().filter((k) => k.draft).length
    if (finish && unread && !(await confirmAsk(t('report.unread_title'), t('report.unread_body', { n: unread }), t('report.finish')))) return
    saving = true
    drawFoot()
    const mine = form
    try {
      await numbers
      const sent = content(mine)
      const r = await call(finish ? 'report.finish' : 'report.save', { form: mine, force })
      if (form !== mine) return
      if (r.conflict) return await meet(r.conflict)
      const got = await call('report', { id: r.id })
      if (form !== mine) return
      notice = null
      settleSaved(got, content(mine) !== sent)
      keepSoon.stop()
      keep()
      if (finish) forget()
      const words = [t(finish ? 'report.finished' : 'report.saved'), r.dropped?.length && t('report.dropped', { names: r.dropped.join(t('common.comma')) })].filter(Boolean).join('\n')
      say(words, finish ? { act: [t('common.undo'), () => reopen(r.id)], ms: 10_000 } : {})
      reload()
    } catch (e) {
      const key = /bad\.([a-z_]+)/.exec(String(e?.message ?? e))?.[1]
      if (!key) throw e
      say(errorText(e), { error: true })
      point(key)
    } finally {
      saving = false
      sync()
      if (document.activeElement === document.body) byId(done() ? 'r-save-all' : finish ? 'r-finish' : 'r-save')?.focus({ preventScroll: true })
    }
  })
  /** Follows what was saved in the same boxes. `typed`: something was written meanwhile, so only the numbers of the rows are taken. */
  function settleSaved(got, typed) {
    if (typed && !got.form.done_at) {
      const rows = new Map(got.form.students.map((k) => [k.student_id, k.row]))
      Object.assign(form, { id: got.form.id, rev: got.form.rev })
      for (const k of form.students) k.row = rows.get(k.student_id) ?? null
    } else {
      const turned = got.form.done_at !== form.done_at, top = ui.body.scrollTop
      form = got.form
      if (turned) { cards.clear(); take(got); drawForm(); ui.body.scrollTop = top }
    }
    take(got)
    sync()
  }
  /** Somebody else was faster. */
  async function meet(conflict) {
    if (conflict === 'done') {
      const mine = [form.opinion, ...form.students.filter((k) => k.opinion.trim()).map((k) => `${k.name}\n${k.opinion}`)].filter((x) => x.trim()).join('\n\n')
      await load(form.id, { keepNotice: { kind: 'done', mine } })
      keep()
      reload()
    } else {
      if (conflict === 'gone') { Object.assign(form, { id: null, rev: 0 }); for (const k of form.students) k.row = null; saved = '' }
      notice = { kind: conflict }
      sync()
      if (conflict === 'gone') reload()
    }
    ui.body.scrollTop = 0
  }
  const loadTheirs = once(async () => { await load(form.id); keep() })
  const reopen = once(async (id) => {
    await call('report.reopen', { id })
    if (form?.id === id) await load(id)
    await reload()
  })
  const remove = once(async () => {
    const { id, name } = form
    if (!(await confirmAsk(t('report.delete_title'), t('report.delete_body', { name }), t('report.delete'), true))) return
    await call('report.delete', { id })
    show(null)
    keepSoon.stop()
    keep()
    showPane('list')
    say(t('report.deleted'))
    await reload()
  })

  // ---------- the AI ----------
  /** Tells what went wrong. What may run once at a time checks that by itself, since a closed report must not hold up the next one. */
  const guarded = (work) => async (...args) => { try { await work(...args) } catch (e) { sayError(e) } }
  const wait = (ms) => new Promise((r) => setTimeout(r, ms))
  const hasParts = () => form.with_marks || form.with_scores || (say(t('report.drafts_no_parts'), { error: true }), byId('r-marks').focus(), false)
  const touch = (k) => job?.hands.add(k.student_id)
  function putDraft(k, item) {
    k.opinion = item.opinion
    if (item.phrase && !k.touched) k.phrase = item.phrase
    k.draft = item.draft || 'ai'
    k.doubt = !!item.doubt
  }
  /** Asks how far it came until it ends, and gives every answer to `each` once. */
  async function follow(mine, each) {
    const got = new Set()
    for (let lost = 0; ; await wait(600)) {
      const last = mine.stopped
      let p
      try { p = await call('drafts.poll', { job: mine.id }); lost = 0 } catch (e) { if (++lost > 4) throw e; continue }
      if (job !== mine) return false
      for (const item of p.items) if (!got.has(item.student_id)) { got.add(item.student_id); each(item) }
      Object.assign(mine, { done: p.done, total: p.total })
      sync()
      if (mine.put) keepSoon()
      if (p.finished || last) return true
    }
  }
  const draftAll = guarded(async () => {
    if (job || lackPeriod() || !hasParts()) return
    const blank = chosen().filter((k) => !k.opinion.trim())
    if (!blank.length) return say(t('report.drafts_nobody'))
    await runDrafts({}, new Set(blank.map((k) => k.student_id)))
  })
  /** The class and the period have to be there before the AI can be asked. */
  function lackPeriod() {
    const what = lack()
    if (!['class', 'start', 'end', 'order'].includes(what)) return false
    say(t(`bad.${what}`), { error: true })
    point(what)
    return true
  }
  async function runDrafts(args, wanted) {
    const mine = { id: null, done: 0, total: wanted.size, put: 0, plain: 0, hands: new Set(), stopped: false }
    const f = form
    job = mine
    sync()
    try {
      await numbers
      const begun = await call('drafts.start', { form: f, ...args })
      mine.id = begun.job
      if (job !== mine) return void call('drafts.stop', { job: mine.id }).catch(console.error)
      mine.total = begun.total
      const whole = begun.total === 0 || await follow(mine, (item) => {
        const k = form.students.find((x) => x.student_id === item.student_id)
        if (!k?.on || mine.hands.has(k.student_id) || k.opinion.trim() || !item.opinion) return
        putDraft(k, item)
        mine.put++
        if (item.draft === 'numbers') mine.plain++
      })
      if (!whole) return
      const written = mine.put - mine.plain
      const words = [mine.stopped ? t('report.drafts_stopped', { n: mine.put }) : written > 0 && t('report.drafts_done', { n: written }), mine.plain > 0 && t('report.drafts_numbers', { n: mine.plain }), begun.skipped.length > 0 && t('report.drafts_skipped', { n: begun.skipped.length })].filter(Boolean)
      if (words.length) say(words.join('\n'), { error: !mine.stopped && !written && mine.plain > 0, ms: 6000 })
    } finally {
      if (job === mine) { job = null; sync() }
    }
  }
  const stopDrafts = once(async () => {
    if (!job?.id || job.stopped) return
    job.stopped = true
    sync()
    await call('drafts.stop', { job: job.id })
  })
  const draftAgain = guarded(async (k) => {
    if (job || lackPeriod() || !hasParts()) return
    const f = form, turn = showing, mine = { id: null, done: 0, total: 1, put: 0, hands: new Set(), only: k.student_id }
    const before = { opinion: k.opinion, phrase: k.phrase, draft: k.draft, doubt: k.doubt }
    job = mine
    sync()
    try {
      await numbers
      const begun = await call('drafts.start', { form: f, only: k.student_id })
      mine.id = begun.job
      if (job !== mine) return
      if (!begun.total) return say(t('report.drafts_skipped', { n: 1 }))
      await follow(mine, (item) => {
        const now = form.students.find((x) => x.student_id === item.student_id)
        if (item.student_id !== k.student_id || !now?.on || mine.hands.has(k.student_id) || !item.opinion) return
        putDraft(now, item)
        mine.put++
        say(t(item.draft === 'numbers' ? 'report.drafts_numbers' : 'report.again_done', { name: k.name, n: 1 }), { ms: 8000, act: [t('common.undo'), () => {
          const it = turn === showing && form.students.find((x) => x.student_id === k.student_id)
          if (!it) return
          Object.assign(it, before)
          changed()
        }] })
      })
    } finally {
      if (job === mine) { job = null; sync() }
    }
  })
  const writeSummary = guarded(async () => {
    if (summary.busy || lackPeriod()) return
    const f = form, mine = summary
    mine.busy = true
    sync()
    try {
      await numbers
      const { text, by } = await call('summary.write', { form: f, wish: mine.wish.trim() })
      if (summary !== mine) return
      if (by === 'none' || !text) return say(t('report.summary_none'), { error: true, ms: 6000 })
      if (form.opinion.trim()) mine.draft = text
      else { form.opinion = text.slice(0, LONGEST); keepSoon() }
      if (by === 'wish') say(t('report.summary_wish'), { error: true, ms: 6000 })
    } finally {
      mine.busy = false
      sync()
      if (mine.draft && summary === mine) ui.draft.scrollIntoView({ block: 'nearest', behavior: 'smooth' })
    }
  })
  function useDraft(how) {
    if (how === 'replace') form.opinion = summary.draft.slice(0, LONGEST)
    if (how === 'append') form.opinion = `${form.opinion.trimEnd()}\n${summary.draft}`.slice(0, LONGEST)
    summary.draft = ''
    changed()
    byId('r-summary').focus()
  }

  // ---------- pictures and files ----------
  const preview = (k) => {
    if (!done() && lackPeriod()) return
    const f = form
    if (k.draft) { k.draft = ''; changed() }
    openPaper(async () => {
      await numbers
      return call('paper', f.done_at ? { id: f.id, row: k.row } : { form: f, student_id: k.student_id })
    }, { save: true })
  }
  const saveAll = once(async () => {
    const f = form, kids = chosen()
    packing = { id: f.id, n: 0, total: kids.length }
    drawFoot()
    let name = ''
    try {
      const items = []
      for (const k of kids) {
        name = k.name
        const images = []
        for (const blob of await paperImages(await call('paper', { id: f.id, row: k.row }))) images.push((await upload(blob, `${k.name}.png`)).id)
        items.push({ row: k.row, images })
        packing.n++
        drawFoot()
      }
      name = ''
      await saveFile((await call('out.zip', { report_id: f.id, items })).file)
    } catch (e) {
      if (!name) throw e
      console.error(e)
      say(t('report.save_all_failed', { name }), { error: true, ms: 8000 })
    } finally {
      packing = null
      drawFoot()
    }
  })
  async function attach(k) {
    const mine = showing, files = await pickFiles(null, true)
    if (!files.length || mine !== showing) return
    k.adding = (k.adding ?? 0) + 1
    sync()
    try {
      for (const file of files) {
        if (k.files.length >= MOST_FILES) throw new Error('error.attach_many')
        if (file.size > BIGGEST_FILE) throw new Error('error.attach_big')
        const made = await upload(file, file.name)
        const now = mine === showing && form.students.find((x) => kidKey(x) === kidKey(k))
        if (!now) return
        now.files.push({ id: made.id, name: made.name, size: made.size })
        changed()
      }
    } catch (e) { sayError(e) } finally {
      k.adding--
      sync()
    }
  }
  function detach(k, file) {
    const mine = showing, at = k.files.indexOf(file)
    k.files.splice(at, 1)
    changed()
    say(t('report.detached'), { act: [t('common.undo'), () => {
      const now = mine === showing && form.students.find((x) => kidKey(x) === kidKey(k))
      if (!now || now.files.some((x) => x.id === file.id)) return
      now.files.splice(at, 0, file)
      changed()
    }] })
  }

  // ---------- drawing ----------
  const drawnAs = new WeakMap()
  /** Draws `el` again only when what it shows is another, and gives the focus back to the same control. */
  function zone(el, shows, draw) {
    const key = JSON.stringify(shows)
    if (drawnAs.get(el) === key) return
    drawnAs.set(el, key)
    const at = el.contains(document.activeElement) ? document.activeElement.id : null, top = el.scrollTop
    el.replaceChildren(...[draw()].flat(Infinity).filter((x) => x != null && x !== false))
    el.scrollTop = top
    if (at != null) (el.querySelector(`[id="${at}"]`) ?? el.querySelector('button:not(:disabled), input:not(:disabled)'))?.focus({ preventScroll: true })
  }
  const same = (el, value) => { if (el.value !== value) el.value = value }
  function changed() {
    sync()
    keepSoon()
  }
  const part = (title, side, ...body) => h('section', { class: 'part' }, h('header', {}, h('h2', {}, title), side), body)
  const check = (id, label, onchange, cls = 'check') => h('input', { type: 'checkbox', class: cls, id, role: cls === 'switch' ? 'switch' : null, 'aria-label': label, onchange: (e) => onchange(e.target.checked) })
  const meter = (m) => h('span', { class: 'meter', 'aria-hidden': 'true' }, [['present', 'here'], ['early', 'early'], ['absent', 'absent']].map(([state, color]) => m[state] > 0 && h('i', { style: `flex:${m[state]};background:var(--${color})` })))
  const tally = (m) => t('report.tally', m)

  function showPane(which) {
    if (!ui) return
    ui.cols.dataset.show = which
    marked()
    if (!wide.matches && which === 'list') byId(`report-${form?.id}`)?.focus({ preventScroll: true })
  }
  /** The scroll of a box goes with its place on the page, so it is kept here while another tab is open. */
  const scrolls = new Map()
  const scroller = (el) => { el.addEventListener('scroll', () => { if (el.isConnected) scrolls.set(el, el.scrollTop) }); return el }

  function build() {
    scrolls.clear()
    cards.clear()
    const byClass = select(list.class_id, [], (v) => filter({ class_id: v }), { id: 'filter-class', 'aria-label': t('common.class'), style: 'flex:0 1 190px' })
    const byStatus = select(list.status, [['all', t('report.all_status')], ['done', t('report.done')], ['draft', t('report.draft')]], (v) => filter({ status: v }), { id: 'filter-status', 'aria-label': t('report.all_status'), style: 'flex:0 1 160px' })
    const find = h('input', { class: 'field low', id: 'filter-student', type: 'search', placeholder: t('common.find_student'), 'aria-label': t('common.find_student'), value: list.student, oninput: findSoon })
    const rows = scroller(h('div', { class: 'scroll' }))
    rows.addEventListener('scroll', () => { if (rows.scrollTop + rows.clientHeight > rows.scrollHeight - 300) readMore() })
    const pane = h('div', { class: 'card pane' })
    // Built again in another language, it shows what it showed.
    const cols = h('div', { class: 'cols', 'data-show': ui?.cols.dataset.show ?? (form ? 'body' : 'list') }, h('div', { class: 'card pane' }, rows), pane)
    ui = { byClass, byStatus, find, list: rows, cols, pane }
    root = h('div', { class: 'screen reports' }, h('div', { class: 'card filters' }, byClass, byStatus, h('div', { class: 'find' }, svg('search'), find), h('span', { class: 'gap' }), btn(t('report.new'), () => start(), 'main', { id: 'new-report', icon: 'plus' })), cols)
    rootOf = messages
    drawForm()
  }
  function drawForm() {
    if (!ui) return
    const back = btn(t('common.back'), () => showPane('list'), 'small bare back', { icon: 'left' })
    if (!form) return ui.pane.replaceChildren(h('div', { class: 'blank' }, svg('report', 28), t('report.pick')))
    const locked = done(), [prev] = lastMonth(opened)
    const f = {
      notice: h('div', { role: 'alert' }),
      klass: h('select', { class: 'field', id: 'r-class', 'aria-label': t('report.class'), onchange: pickClass }),
      name: h('input', { class: 'field', id: 'r-name', maxlength: 100, disabled: locked, 'aria-label': t('report.name'), oninput: (e) => { form.name = e.target.value; keepSoon() } }),
      start: h('input', { type: 'date', class: 'field', id: 'r-start', max: '9999-12-31', disabled: locked, 'aria-label': t('report.start'), onchange: (e) => setPeriod(e.target.value, form.end) }),
      end: h('input', { type: 'date', class: 'field', id: 'r-end', max: '9999-12-31', disabled: locked, 'aria-label': t('report.end'), onchange: (e) => setPeriod(form.start, e.target.value) }),
      marks: check('r-marks', t('report.marks'), (on) => { form.with_marks = on; changed() }, 'switch'), marksNow: h('span', {}),
      scores: check('r-scores', t('report.scores'), (on) => { form.with_scores = on; if (on) form.exams = material?.exams.map((e) => e.id) ?? []; changed() }, 'switch'), scoresNow: h('span', {}),
      average: check('r-average', t('report.average'), (on) => { form.with_average = on; changed() }, 'switch'),
      allExams: check('r-all-exams', t('common.select_all'), (on) => { form.exams = on ? material.exams.map((e) => e.id) : []; changed() }), examCount: h('span', { class: 'hint num' }), examLines: h('div'),
      inner: h('div', { class: 'inner' }),
      ai: h('div'), draft: h('div', { 'aria-live': 'polite' }),
      opinion: h('textarea', { class: 'field summary', id: 'r-summary', maxlength: LONGEST, disabled: locked, placeholder: locked ? '' : t('report.summary_place'), 'aria-label': t('report.summary'), oninput: (e) => { form.opinion = e.target.value; count(); keepSoon() } }),
      count: h('span', { class: 'hint num' }),
      all: check('r-all', t('common.select_all'), (on) => { for (const k of form.students) if (k.on !== on) { k.on = on; touch(k) } changed() }), allCount: h('span', { class: 'hint num' }),
      tools: h('div', { class: 'row tools' }), missing: h('div'), kids: h('div', { class: 'kids' }),
      writer: h('input', { class: 'field', id: 'r-writer', maxlength: 40, disabled: locked, placeholder: locked ? '' : t('report.writer_place'), 'aria-label': t('report.writer'), oninput: (e) => { form.writer = e.target.value; keepSoon() } }),
      foot: h('div', { class: `foot ${locked ? 'closed' : ''}` }),
    }
    for (const box of [f.marks, f.scores, f.average, f.allExams, f.all]) box.disabled = locked
    const line = (name, now, control) => h('label', { class: 'line' }, h('span', { class: 'what' }, h('b', {}, name), now), control)
    f.inner.append(line(t('report.average'), null, f.average), h('label', { class: 'line' }, f.allExams, h('span', { class: 'what' }, h('b', {}, t('common.select_all')), f.examCount)), f.examLines)
    f.period = locked ? [] : [btn(t('report.last_month', { month: shortMonth(prev) }), () => setPeriod(...lastMonth(opened)), 'small', { id: 'r-last-month' }), btn(t('report.this_month', { month: shortMonth(opened) }), () => setPeriod(...thisMonth(opened)), 'small', { id: 'r-this-month' })]
    f.body = scroller(h('div', { class: 'scroll' }, h('div', { class: 'form', oninput: (e) => { e.target.classList.remove('wrong'); e.target.removeAttribute('aria-invalid') } }, back, f.notice,
      h('div', { class: 'pair' }, part(t('report.class'), null, f.klass), part(t('report.name'), null, f.name)),
      part(t('report.period'), null, h('div', { class: 'dates' }, f.start, h('span', {}, '~'), f.end, f.period.length > 0 && h('span', { class: 'quick' }, f.period))),
      part(t('report.parts'), [h('span', { class: 'gap' }), link(t('report.example'), (e) => { e.currentTarget.focus(); openPaper(() => call('paper', { example: true })) }, { id: 'r-example' })],
        h('div', { class: 'box' }, line(t('report.marks'), f.marksNow, f.marks), line(t('report.scores'), f.scoresNow, f.scores), f.inner)),
      part(t('report.summary'), h('span', { class: 'hint' }, t('report.summary_hint')), f.ai, f.draft, f.opinion, h('div', { class: 'row' }, h('span', { class: 'hint gap' }, !locked && t('report.sent_class')), f.count)),
      part(t('report.opinions'), null, h('div', { class: 'row tools' }, h('label', { class: 'row' }, f.all, t('common.select_all'), f.allCount), h('span', { class: 'gap' }), f.tools), f.missing, f.kids),
      part(t('report.writer'), null, f.writer))))
    Object.assign(ui, f)
    ui.pane.replaceChildren(f.body, f.foot)
    scrolls.delete(f.body)
    sync()
  }
  const count = () => { ui.count.textContent = `${ui.opinion.value.length} / ${LONGEST}` }

  /** Brings every box in line with the form. Boxes that show the same already are left alone. */
  function sync() {
    if (!ui || !form) return
    marked()
    const locked = done(), exams = material?.exams ?? [], kids = locked ? chosen() : form.students
    zone(ui.notice, notice && [notice.kind], drawNotice)
    const classes = S.classes.map((c) => [String(c.id), c.name])
    if (form.class_id && !classes.some(([id]) => id === String(form.class_id))) classes.unshift([String(form.class_id), form.class])
    if (locked) classes.splice(0, classes.length, [String(form.class_id), form.class])
    if (!form.class_id) classes.unshift(['', t('report.choose_class')])
    zone(ui.klass, classes, () => classes.map(([v, name]) => h('option', { value: v }, name)))
    ui.klass.value = String(form.class_id ?? '')
    ui.klass.disabled = locked || !!form.id
    same(ui.name, form.name)
    if (!locked) ui.name.placeholder = t('report.name_hint', { month: monthName(isDay(form.end) ? form.end : opened) })
    if (document.activeElement !== ui.start || isDay(form.start)) same(ui.start, form.start)
    if (document.activeElement !== ui.end || isDay(form.end)) same(ui.end, form.end)

    ui.marks.checked = form.with_marks
    ui.scores.checked = form.with_scores
    ui.average.checked = form.with_average
    const sum = { present: 0, early: 0, absent: 0 }
    for (const k of kids) if (k.on) { const m = numbersFor(k)?.marks; if (m) for (const state in sum) sum[state] += m[state] }
    const waiting = !material && numbersOf ? t('common.loading') : null
    const hint = (text) => h('span', { class: 'hint' }, text)
    zone(ui.marksNow, [form.with_marks, waiting, sum], () => !form.with_marks ? hint(t('report.marks_hint')) : waiting ? hint(waiting)
      : sum.present + sum.early + sum.absent ? h('span', { class: 'now num' }, meter(sum), tally(sum)) : hint(t('report.marks_none')))
    const picked = exams.filter((e) => form.exams.includes(e.id)).length
    zone(ui.scoresNow, [form.with_scores, waiting, exams.length, picked], () => !form.with_scores ? hint(t('report.scores_hint')) : waiting ? hint(waiting)
      : exams.length ? h('span', { class: 'now num' }, t('report.scores_on', { n: picked })) : hint(t('report.no_exams')))
    ui.inner.hidden = !form.with_scores || !exams.length
    ui.allExams.checked = picked > 0 && picked === exams.length
    ui.allExams.indeterminate = picked > 0 && picked < exams.length
    ui.examCount.textContent = t('common.of_things', { total: exams.length, n: picked })
    zone(ui.examLines, exams, () => exams.map((e) => h('label', { class: 'line' },
      Object.assign(check(`r-exam-${e.id}`, e.name, (on) => { form.exams = exams.map((x) => x.id).filter((id) => (id === e.id ? on : form.exams.includes(id))); changed() }), { disabled: locked }),
      h('span', { class: `kind k-${e.kind}` }, t(`kind.short.${e.kind}`)), h('span', { class: 'cut gap' }, e.name), h('span', { class: 'hint num' }, t('report.took', { n: e.took })), h('span', { class: 'hint num' }, shortDots(e.day)))))
    for (const e of exams) ui.examLines.querySelector(`#r-exam-${e.id}`).checked = form.exams.includes(e.id)

    zone(ui.ai, [locked, summary.busy], () => !locked && h('div', { class: 'row' },
      h('input', { class: 'field low', id: 'r-wish', maxlength: 200, placeholder: t('report.wish'), 'aria-label': t('report.wish'), value: summary.wish, oninput: (e) => { summary.wish = e.target.value }, onkeydown: (e) => { if (e.key === 'Enter' && !e.isComposing) writeSummary() } }),
      summary.busy ? h('button', { class: 'btn ai', type: 'button', id: 'r-summary-ai', 'aria-disabled': 'true' }, spin(), t('report.summary_writing')) : btn(t('report.summary_ai'), writeSummary, 'ai', { id: 'r-summary-ai', icon: 'spark' })))
    same(ui.opinion, form.opinion)
    count()
    zone(ui.draft, summary.draft, () => summary.draft && h('div', { class: 'draftbox' }, h('b', {}, t('report.summary_draft')), h('span', {}, summary.draft),
      h('div', { class: 'row' }, btn(t('report.summary_replace'), () => useDraft('replace'), 'small main'), btn(t('report.summary_append'), () => useDraft('append'), 'small'), btn(t('report.summary_drop'), () => useDraft('drop'), 'small bare'))))

    const on = kids.filter((k) => k.on).length
    ui.all.checked = on > 0 && on === kids.length
    ui.all.indeterminate = on > 0 && on < kids.length
    ui.allCount.textContent = t('common.of_people', { total: kids.length, n: on })
    drawTools(locked)
    zone(ui.missing, [locked, missing], () => !locked && missing.length > 0 && h('div', { class: 'notice calm' }, h('span', { class: 'cut' }, `${t('report.missing', { n: missing.length })}: ${missing.map((m) => m.name).join(t('common.comma'))}`), h('span', { class: 'gap' }), btn(t('report.missing_add'), addMissing, 'small', { id: 'r-add-missing' })))
    drawKids(kids, waiting)
    same(ui.writer, form.writer)
    drawFoot()
  }
  const numbersFor = (k) => material?.students.find((m) => (done() ? m.row === k.row : m.student_id === k.student_id))

  function drawNotice() {
    if (!notice) return null
    const { kind, mine } = notice
    return h('div', { class: 'notice' }, h('span', {}, t({ changed: 'report.conflict', gone: 'report.gone', done: 'report.done_elsewhere' }[kind])), h('span', { class: 'gap' }),
      kind === 'changed' && [btn(t('report.conflict_load'), loadTheirs, 'small'), btn(t('report.conflict_mine'), () => save({ force: true }), 'small')],
      kind === 'done' && mine && btn(t('report.copy_mine'), () => copyText(mine), 'small'))
  }
  function drawTools(locked) {
    zone(ui.tools, [locked, !!job, job?.done, job?.total, job?.stopped, job?.only], () => {
      if (locked) return null
      if (!job || job.only) return [h('span', { class: 'hint' }, t('report.sent_to_ai')), btn(t('report.drafts'), draftAll, 'ai', { id: 'r-drafts', icon: 'spark', disabled: !!job })]
      const share = job.total ? Math.round((job.done / job.total) * 100) : 0
      return [spin(), h('span', { class: 'hint num', role: 'status' }, t('report.drafts_progress', { total: job.total, n: job.done })),
        h('span', { class: 'progress', role: 'progressbar', 'aria-valuenow': share, 'aria-valuemin': 0, 'aria-valuemax': 100, 'aria-label': t('report.drafts') }, h('i', { style: `width:${share}%` })), btn(t('report.drafts_stop'), stopDrafts, 'small', { id: 'r-stop', disabled: job.stopped })]
    })
  }
  function addMissing() {
    form.students.push(...missing.map(newKid))
    missing = []
    changed()
  }
  function drawKids(kids, waiting) {
    if (!kids.length) {
      cards.clear()
      return zone(ui.kids, [form.class_id, !!waiting], () => h('div', { class: 'blank' }, waiting ? spin() : form.class_id ? [t('attendance.no_students'), btn(t('attendance.to_roster'), () => goTab('roster'), 'small')] : t('report.choose_class')))
    }
    const now = kids.map((k) => {
      const key = kidKey(k)
      if (!cards.has(key)) cards.set(key, kidCard(key))
      return cards.get(key)
    })
    zone(ui.kids, kids.map(kidKey), () => now.map((c) => c.node))
    now.forEach((c, i) => c.sync(kids[i], waiting))
  }
  /** One student. The card finds its student by `key`, because saving brings new objects. */
  function kidCard(key) {
    const it = () => form.students.find((k) => kidKey(k) === key)
    const locked = done(), mine = showing, { name, student_id } = it()
    const edit = (work) => () => { const k = it(); touch(k); work(k); changed() }
    const box = check(`r-on-${key}`, t('report.include', { name }), (on) => edit((k) => { k.on = on })())
    const line = h('div', { class: 'tally hint' })
    const look = btn(t('report.preview'), (e) => { e.currentTarget.focus(); preview(it()) }, 'preview', { icon: 'eye', 'aria-label': t('report.preview_of', { name }) })
    const phrases = Array.from({ length: 10 }, (_, i) => {
      const b = h('button', { class: 'phrase', type: 'button', onclick: () => { const k = it(); Object.assign(k, { phrase: i + 1, touched: true }); changed() } })
      b.innerHTML = faceSvg(i + 1)
      b.firstChild.setAttribute('aria-hidden', 'true')
      b.append(t(`phrase.${i + 1}`))
      return b
    })
    const marks = h('div', { class: 'marks' })
    const text = h('textarea', { class: 'field', id: `r-said-${key}`, rows: 3, maxlength: LONGEST, placeholder: locked ? '' : t('report.opinion_place'), 'aria-label': `${name} ${t('report.opinions')}`,
      onfocus: () => { const k = it(); if (k.draft) { k.draft = ''; changed() } },
      onblur: () => { if (mine === showing && it()) { it().doubt = false; sync() } },
      oninput: (e) => { const k = it(); touch(k); k.opinion = e.target.value; k.doubt = false; changed() } })
    const opinion = h('div', { class: 'opinion' }, marks, text)
    const under = h('div', { class: 'under' })
    const node = h('div', { class: 'kid', 'data-kid': student_id ?? key }, h('header', {}, box, h('span', { class: 'face', 'aria-hidden': 'true' }, first(name)), h('div', { class: 'who' }, h('b', { class: 'cut' }, name), line), look),
      h('div', { class: 'phrases', role: 'group', 'aria-label': t('report.phrase') }, phrases), opinion, under)
    return { node, sync(k, waiting) {
      const own = numbersFor(k), off = locked || !k.on
      node.classList.toggle('off', !k.on)
      box.checked = k.on
      box.disabled = locked
      look.disabled = !k.on
      const took = own ? (form.with_scores ? own.took.filter((id) => form.exams.includes(id)) : own.took).length : 0
      const all = own ? own.marks.present + own.marks.early + own.marks.absent : 0
      zone(line, [waiting, all && own.marks, took], () => waiting ? waiting : !all && !took ? t('report.tally_none')
        : [all > 0 && meter(own.marks), h('span', { class: 'cut num' }, [all > 0 && tally(own.marks), took > 0 && t('report.tally_exams', { n: took })].filter(Boolean).join(t('common.comma')))])
      phrases.forEach((b, i) => {
        b.setAttribute('aria-pressed', String(k.phrase === i + 1))
        b.disabled = off
        b.hidden = off && k.phrase !== i + 1
      })
      const writing = job && !locked && (job.only ? job.only === k.student_id : k.on && !k.opinion.trim() && !job.stopped && !job.hands.has(k.student_id))
      // The room of the mark stays while the caret is in, so that the text does not jump under a click.
      opinion.classList.toggle('is-draft', !!(k.draft || k.doubt) || (document.activeElement === text && opinion.classList.contains('is-draft')))
      zone(marks, [k.draft, k.doubt], () => [k.draft && h('span', { class: 'chip draft' }, t(k.draft === 'numbers' ? 'report.numbers_draft' : 'report.ai_draft')), k.doubt && h('span', { class: 'chip ask' }, t('report.doubt'))])
      same(text, k.opinion)
      text.disabled = off
      text.hidden = locked && !k.opinion
      opinion.hidden = text.hidden
      zone(under, [off, k.files, k.adding, !!k.opinion.trim(), writing, !!job], () => [
        !off && btn(t('report.attach'), () => attach(it()), 'small bare', { id: `r-attach-${key}`, icon: 'clip' }),
        k.files.map((f) => h('span', { class: 'file' }, h('span', { class: 'cut', title: f.name }, f.name), h('span', { class: 'hint num' }, size(f.size)), !off && icoBtn('x', t('report.detach', { name: f.name }), () => detach(it(), it().files.find((x) => x.id === f.id)), { id: `r-detach-${key}-${f.id}` }))),
        k.adding > 0 && h('span', { class: 'hint row' }, spin(), t('report.attaching')), h('span', { class: 'gap' }),
        writing ? h('span', { class: 'hint row' }, spin(), t('report.summary_writing')) : !off && k.opinion.trim() && btn(t('report.again'), () => draftAgain(it()), 'small bare', { id: `r-again-${key}`, icon: 'spark', disabled: !!job })])
      under.hidden = !under.querySelector('button, .file, .spin')
    } }
  }
  function drawFoot() {
    if (!ui || !form) return
    const mine = packing?.id === form.id ? packing : null
    zone(ui.foot, [form.id, form.done_at, saving, !!packing, mine?.n], () => done()
      ? [svg('lock'), h('span', { class: 'gap said-done' }, t('report.done_band', { day: monthDay(form.done_at) })), mine && h('span', { class: 'now num', role: 'status' }, spin(), t('report.save_all_progress', { total: mine.total, n: mine.n })), btn(t('report.save_all'), saveAll, 'main', { id: 'r-save-all', icon: 'down', disabled: !!packing })]
      : [form.id && btn(t('report.delete'), remove, 'bare danger', { id: 'r-delete', disabled: saving }), h('span', { class: 'gap' }), saving && h('span', { class: 'now', role: 'status' }, spin(), t('report.saving')),
        btn(t('report.save'), () => save(), '', { id: 'r-save', disabled: saving }), btn(t('report.finish'), () => save({ finish: true }), 'main', { id: 'r-finish', disabled: saving })])
  }

  // ---------- what the person picks ----------
  async function pickClass(e) {
    const id = Number(e.target.value)
    if (!id || id === form.class_id) return
    const f = form, written = f.students.some((k) => k.opinion.trim() || k.files.length || k.touched)
    if (written && !(await confirmAsk(t('report.class_title'), t('report.class_body'), t('report.class_change'), true))) return sync()
    if (form !== f) return
    if (job) { call('drafts.stop', { job: job.id }).catch(console.error); job = null }
    await setClass(id)
    keepSoon()
  }
  function setPeriod(from, to) {
    if (from === form.start && to === form.end) return
    Object.assign(form, { start: from, end: to })
    for (const el of [ui.start, ui.end]) { el.classList.remove('wrong'); el.removeAttribute('aria-invalid') }
    readNumbers()
    keepSoon()
  }

  // ---------- what the frame asks ----------
  /** A class that is gone takes its report with it. */
  function prune() {
    if (list.class_id && !S.classes.some((c) => String(c.id) === String(list.class_id))) Object.assign(list, { class_id: '', rows: [] })
    if (form?.class_id && !S.classes.some((c) => c.id === form.class_id)) { show(null); keepSoon.stop(); keep(); showPane('list') }
  }
  /** Reads again what is saved. What is being written stays, only its numbers follow. */
  async function refresh() {
    seen = S.rev
    prune()
    drawClasses()
    await Promise.all([readList(), followForm()]).catch(sayError)
  }
  async function followForm() {
    const mine = form
    if (!mine || saving) return
    const klass = S.classes.find((c) => c.id === mine.class_id)
    if (klass && !done()) mine.class = klass.name
    if (!mine.id || dirty() || job) return done() ? undefined : readNumbers()
    let got
    try { got = await call('report', { id: mine.id }) } catch (e) {
      if (form !== mine) return
      if (!String(e?.message).includes('error.gone')) throw e
      show(null)
      return showPane('list')
    }
    if (form === mine && !dirty() && !saving && !job) settleSaved(got, false)
  }
  function drawClasses() {
    const options = [['', t('common.all_classes')], ...S.classes.map((c) => [String(c.id), c.name])]
    zone(ui.byClass, options, () => options.map(([v, name]) => h('option', { value: v }, name)))
    ui.byClass.value = String(list.class_id)
  }
  /** The first time: what was being written, or the newest report. */
  async function begin() {
    started = true
    if (S.form) {
      const kept = S.form
      let got = null, gone = false
      if (kept.id) try { got = await call('report', { id: kept.id }) } catch { gone = true }
      show(kept)
      if (got?.form.done_at) await meet('done')
      else if (got) { take(got); if (got.form.rev !== kept.rev) notice = { kind: 'changed' }; sync() }
      else {
        if (gone) await meet('gone')
        saved = ''
        const picked = kept.exams
        await readNumbers()
        kept.exams = (material?.exams ?? []).map((e) => e.id).filter((id) => picked.includes(id))
        sync()
      }
      showPane('body')
      say(t('report.resumed'))
      return readList()
    }
    await readList()
    if (!form && wanted) await go(wanted)
    if (!form && wide.matches && list.rows.length) await load(list.rows[0].id)
  }
  function draw() {
    if (rootOf !== messages) build()
    prune()
    put('screen', root)
    for (const [el, top] of scrolls) if (el.isConnected) el.scrollTop = top
    drawClasses()
    drawList()
    sync()
    if (!started) { seen = S.rev; return begin().catch(sayError) }
    if (seen !== S.rev) return refresh()
  }
  async function create(part) {
    started = true
    if (!S.classes.some((c) => c.id === part.class_id)) await reload()
    await start(part)
    goTab('reports')
  }
  return { draw, refresh, create, inside, go, busy: dirty }
})()
