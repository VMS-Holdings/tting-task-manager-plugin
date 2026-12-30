// Files coming in: pick, check what was read, save.
const Importer = (() => {
  const TYPES = ['xlsx', 'xls', 'csv', 'tsv', 'txt'], MOST = 5, WAIT = 60000, HEAD = 40, LINE = 34
  /** What a column of a turned table can be, next to the names. */
  const TURNED = { attendance: 'day', scores: 'score' }
  const ROLES = { attendance: ['name', 'class', 'day', 'state', 'none'], scores: ['name', 'class', 'exam', 'day', 'full', 'score', 'comment', 'none'] }
  const MEANINGS = ['present', 'late', 'makeup', 'early', 'absent', 'none']
  const CELL = { present: 'c-here', late: 'c-late', makeup: 'c-makeup', early: 'c-early', absent: 'c-absent', ask: 'c-ask', bad: 'c-bad', over: 'c-bad', off: 'off' }
  /** The open window: its step, the files still to come, and the book being checked with its sheets. */
  let w = null
  const now = () => w.sheets[w.at]
  const waitingSheets = () => w.sheets.filter((s) => !s.saved && s.plan.kind !== 'none')
  const nameOf = (file) => file.name ?? String(file.path ?? file).split(/[\\/]/).pop()

  // ---------- the window ----------
  function open({ files, items } = {}) {
    const given = [...(files ?? items ?? [])]
    if (!w) {
      const box = h('div', { id: 'import', role: 'dialog', 'aria-modal': 'true', 'aria-labelledby': 'i-title', class: 'dialog narrow' })
      w = { box, step: 'pick', queue: [], nth: 0, sheets: [], at: 0, key: null, name: '', replace: true, saving: false, pasting: false, text: '', recent: null, problem: null, result: null }
      const over = (on) => (e) => { if (!on && box.contains(e.relatedTarget)) return; box.querySelector('.landing')?.classList.toggle('over', on) }
      box.addEventListener('dragover', over(true))
      box.addEventListener('dragleave', over(false))
      box.addEventListener('drop', over(false))
      trackComposing(box)
      if (!given.length) land()
      w.shut = cover(box, () => close())
    }
    if (!given.length) return
    const room = MOST - w.queue.length - (w.step === 'check' || w.step === 'opening' ? 1 : 0)
    if (given.length > room) say(t('import.too_many'))
    w.queue.push(...given.slice(0, Math.max(0, room)))
    if (w.step === 'pick' || (w.step === 'done' && !waitingSheets().length)) return next()
    if (w.step === 'check') paintHeader()
  }
  const close = once(async () => {
    if (!w || w.saving) return
    const unsaved = w.step === 'check' || (w.step === 'done' && (waitingSheets().length || w.queue.length))
    if (unsaved && !(await discard())) return
    leave()
  })
  const discard = () => confirmAsk(t('common.discard_title'), t('common.discard_body'), t('common.discard'), true)
  function closeBook() {
    if (w.key) call('import.close', { key: w.key }).catch(() => {})
    Object.assign(w, { key: null, sheets: [], at: 0, result: null })
  }
  function leave() {
    closeBook()
    w.shut()
    w = null
  }

  /** Drawing over a field in which letters are being put together would break them, so it waits. */
  let composing = false, owed = false
  function trackComposing(box) {
    composing = owed = false
    box.addEventListener('compositionstart', () => { composing = true })
    box.addEventListener('compositionend', () => { composing = false; setTimeout(() => { if (owed && !composing && w) { owed = false; paintCheck() } }, 50) })
    box.addEventListener('input', (e) => { e.target.typed = true })
    box.addEventListener('change', (e) => { e.target.typed = false }, true)
  }
  const header = (title, ...chips) => h('header', {}, h('h2', { id: 'i-title', class: 'cut', title }, title), chips, h('span', { class: 'gap' }), icoBtn('x', t('common.close'), () => close(), { id: 'i-close' }))
  function show(step, ...children) {
    w.step = step
    w.box.className = `dialog ${step === 'check' ? 'wide' : 'narrow'}`
    fill(w.box, ...children)
  }

  // ---------- 1. a place for the file ----------
  function land() {
    closeBook()
    if (!w.queue.length) w.nth = 0
    paintLanding()
    readRecent()
  }
  async function readRecent() {
    const mine = w
    try { mine.recent = (await call('import.list')).rows } catch { mine.recent = [] }
    if (w === mine && w.step === 'pick') paintRecent()
  }
  const chosen = (e) => { const files = [...e.target.files]; e.target.value = ''; if (files.length && w) open({ files }) }
  const template = once(async (kind) => { await saveFile((await call('template', { kind })).file) })
  function paintLanding() {
    const paste = () => { w.pasting = !w.pasting; paintLanding(); byId(w.pasting ? 'i-text' : 'i-paste').focus() }
    const p = w.problem
    show('pick', header(t('import.open')), h('div', { class: 'landing-page', 'data-scroll': 'landing' },
      p && h('div', { class: 'notice', role: 'alert' }, h('span', { class: 'gap' }, h('b', {}, p.name), h('br'), p.text), w.queue.length > 0 && btn(t('import.next'), next, 'small')),
      h('div', { class: 'landing' }, svg('file', 28), h('b', {}, t('import.drop')), h('span', { class: 'hint' }, t('import.types')),
        h('div', { class: 'row wraps' }, h('input', { id: 'i-file', type: 'file', class: 'unseen', multiple: true, accept: TYPES.map((x) => `.${x}`).join(), tabindex: -1, 'aria-hidden': 'true', onchange: chosen }), btn(t('import.pick'), () => byId('i-file').click(), 'main', { id: 'i-pick' }), btn(t('import.paste'), paste, '', { id: 'i-paste', 'aria-expanded': String(w.pasting) })),
        h('span', { class: 'hint' }, t('import.sent_to_ai'))),
      w.pasting && h('div', { class: 'part' }, h('textarea', { id: 'i-text', class: 'field num', rows: 6, value: w.text, placeholder: t('import.paste_place'), 'aria-label': t('import.paste'), oninput: (e) => { w.text = e.target.value } }),
        h('div', { class: 'row' }, h('span', { class: 'gap' }), btn(t('import.read'), readText, 'main', { id: 'i-read' }))),
      h('div', { class: 'row wraps' }, btn(t('import.sample'), () => read(t('import.sample'), () => ({ sample: true })), 'small ai', { id: 'i-sample' }), h('span', { class: 'gap' }),
        btn(t('import.template_attendance'), () => template('attendance'), 'small', { icon: 'down' }), btn(t('import.template_scores'), () => template('scores'), 'small', { icon: 'down' })),
      h('div', { id: 'i-recent' })))
    paintRecent()
  }
  function paintRecent() {
    const when = (at) => { const d = new Date(at), day = dayOf(d); return day === S.today ? `${t('common.today')} ${new Intl.DateTimeFormat(lang, { hour: 'numeric', minute: '2-digit' }).format(d)}` : monthDay(day) }
    fill(w.box.querySelector('#i-recent'), ...(w.recent?.length ? [h('b', {}, t('import.recent')), ...w.recent.map((r) => h('div', { class: 'past' }, svg('report'), h('span', { class: 'gap cut', title: r.name }, r.name || t('import.pasted')),
      h('span', { class: 'hint num' }, whatOf(r)), h('span', { class: 'hint num' }, when(r.at)),
      btn(t('common.undo'), () => undoPast(r), 'small', { 'data-undo': r.id, 'aria-label': t('import.undo_of', { name: r.name || t('import.pasted') }) })))] : []))
  }
  const whatOf = (r) => ['students', 'marks', 'exams', 'scores'].filter((k) => r[k] > 0).map((k) => t(`import.done_${k}`, { n: r[k] })).join(t('common.comma'))
  const undoPast = once(async (r) => {
    if (!(await confirmAsk(t('import.undo_title', { name: r.name || t('import.pasted') }), t('import.undo_body'), t('common.undo'), true))) return
    await undo(r.id)
    if (w?.step === 'pick') await readRecent()
  })
  async function undo(id) {
    const { kept } = await call('import.undo', { id })
    say([t('import.undone'), kept > 0 && t('import.undo_kept', { n: kept })].filter(Boolean).join('. '), { ms: 6000 })
    reload()
  }
  function readText() {
    if (!w.text.trim()) return byId('i-text').focus()
    if (w.text.length > 200000) return say(t('error.text_big'), { error: true, ms: 6000 })
    const { text } = w
    read(t('import.pasted'), () => ({ text }))
  }

  // ---------- 2. opening ----------
  function next() {
    const file = w.queue.shift()
    if (!file) { w.problem = null; return land() }
    w.nth++
    read(nameOf(file), async () => {
      if (!TYPES.includes(nameOf(file).split('.').pop().toLowerCase())) throw new Error('error.file_kind')
      if (file.size > 10 * 1024 * 1024) throw new Error('error.file_big')
      const made = file instanceof Blob ? await upload(file, file.name) : await call('file.take', { path: file.path ?? file, name: nameOf(file) })
      return { file: made.id }
    })
  }
  async function read(name, source) {
    const mine = w
    closeBook()
    Object.assign(w, { name, problem: null })
    show('opening', header(name), h('div', { class: 'finished' }, spin(), t('import.opening')))
    w.box.focus()
    try {
      const book = await call('import.open', await source())
      if (w !== mine) return call('import.close', { key: book.key }).catch(() => {})
      Object.assign(w, { key: book.key, name: book.name || name, pasting: false, text: '', at: Math.max(0, book.sheets.findIndex((s) => s.plan.kind !== 'none')) })
      // `turn` drops the answers that come late, `kept` holds the columns of the other kind, `order` keeps the signs from jumping.
      w.sheets = book.sheets.map((s) => ({ ...s, view: null, ai: 'none', saved: false, turn: 0, busy: false, work: null, kept: {}, order: [] }))
      frame()
      openSheet(w.at)
    } catch (e) {
      if (w !== mine) return
      w.problem = { name, text: errorText(e) }
      land()
    }
  }

  // ---------- 3. checking ----------
  function openSheet(at) {
    w.at = at
    const s = now()
    paintCheck()
    if (!s.view) reread(s)
    if (s.ai === 'none') askAi(s)
  }
  function reread(s) {
    const mine = w, turn = ++s.turn
    s.busy = true
    s.work = (async () => {
      try {
        const view = await call('import.read', { key: mine.key, sheet: s.n, plan: s.plan, replace: mine.replace })
        if (w !== mine || s.turn !== turn) return
        Object.assign(s, { view, plan: view.plan })
      } catch (e) {
        if (w !== mine || s.turn !== turn) return
        if (!s.view) { w.problem = { name: w.name, text: errorText(e) }; return land() }
        sayError(e)
      }
      s.busy = false
      if (w.step === 'check' && s === now()) paintCheck()
    })()
  }
  /** What the person changes counts from now on: the AI's answer no longer comes in over it. */
  function edit(change) {
    const s = now()
    if (s.ai === 'wait') { s.ai = 'rules'; paintNote() }
    change(s.plan)
    reread(s)
  }
  async function askAi(s) {
    const mine = w
    s.ai = 'wait'
    paintNote()
    let plan = null
    try {
      const late = new Promise((_, no) => { setTimeout(no, WAIT, new Error('late')) })
      plan = (await Promise.race([call('import.ai', { key: w.key, sheet: s.n, plan: s.plan }), late])).plan
    } catch { /* read by rules, and the screen says so */ }
    if (w !== mine || s.ai !== 'wait') return
    s.ai = { ai: 'ai', unfit: 'unfit' }[plan?.by] ?? 'failed'
    if (s.ai === 'ai') { Object.assign(s, { plan, order: [] }); reread(s) }
    if (w.step === 'check' && s === now()) { paintNote(); paintHeader() }
  }

  function frame() {
    const P = w.parts = { head: h('div', { style: 'display:contents' }), note: h('div'), sheets: h('div'), bar: h('div', { class: 'choices' }), aside: h('aside', { 'data-scroll': 'aside' }), foot: h('div', { class: 'foot wraps' }) }
    P.wrap = h('div', { class: 'gridwrap', tabindex: 0, role: 'region', 'aria-label': w.name })
    P.reading = h('div', { class: 'reading' }, P.wrap, P.aside)
    P.counts = h('span', { class: 'num', role: 'status' })
    P.replace = h('input', { class: 'check', type: 'checkbox', checked: w.replace, onchange: (e) => { w.replace = e.target.checked; for (const s of w.sheets) if (s !== now()) s.view = null; edit(() => {}) } })
    P.problem = h('button', { class: 'problem', type: 'button', onclick: goProblem })
    P.save = btn('', save, 'main', { id: 'i-save' })
    P.foot.append(P.counts, h('label', { class: 'row hint' }, P.replace, t('import.replace')), h('span', { class: 'gap' }), h('span', { class: 'row' }, P.problem, btn(t('common.cancel'), () => close()), P.save))
    P.grid = null
    show('check', h('header', {}, P.head), P.note, P.sheets, P.bar, P.reading, P.foot)
    w.box.focus()
  }
  function paintCheck() {
    if (composing) { owed = true; return }
    paintHeader()
    paintNote()
    paintBar()
    paintGrid()
    paintAside()
    paintFoot()
  }
  function paintHeader() {
    const s = now(), total = w.nth + w.queue.length
    const inner = header(w.name, s.ai === 'ai' && h('span', { class: 'chip draft' }, svg('spark', 12), t('import.by_ai')), total > 1 && h('span', { class: 'chip num' }, t('import.file_of', { n: w.nth, total })))
    keeping(w.parts.head, () => fill(w.parts.head, ...inner.childNodes))
    keeping(w.parts.sheets, () => {
      w.parts.sheets.className = w.sheets.length > 1 ? 'sheets' : ''
      w.parts.sheets.setAttribute('role', 'tablist')
      fill(w.parts.sheets, ...(w.sheets.length > 1 ? w.sheets.map((x, i) => h('button', { type: 'button', role: 'tab', 'data-at': `sheet-${i}`, 'aria-selected': String(i === w.at), onclick: () => openSheet(i) }, x.name,
        x.saved ? h('span', { class: 'chip draft' }, t('import.sheet_saved')) : x.plan.kind === 'none' && h('span', { class: 'hint' }, t('import.sheet_off')))) : []))
    })
  }
  function paintNote() {
    if (w.step !== 'check') return
    const { ai, view } = now()
    const doubled = view?.plan.shape === 'wide' && view.rows.some((r) => r.why === 'double')
    keeping(w.parts.note, () => fill(w.parts.note,
      ai === 'wait' && h('div', { class: 'notice calm edge', role: 'status' }, spin(), t('import.matching'), h('span', { class: 'gap' }), btn(t('import.rules_now'), () => { now().ai = 'rules'; paintNote(); w.box.focus() }, 'small', { id: 'i-rules' })),
      (ai === 'failed' || ai === 'unfit') && h('div', { class: 'notice edge', role: 'status' }, t(ai === 'unfit' ? 'import.by_unfit' : 'import.by_rules')),
      view?.plan.turned && h('div', { class: 'notice calm edge' }, t('import.turned_hint')),
      doubled && h('div', { class: 'notice edge' }, t('import.double_name'))))
  }

  // the kind, the side, the class and the month
  function turn(turned) {
    const s = now()
    Object.assign(s, { kept: {}, order: [], renaming: null })
    edit((plan) => { s.plan = { kind: plan.kind, class: plan.class, turned, fresh: true, cols: [], signs: {}, exams: [], people: {}, names: {}, cells: {} } })
  }
  function setKind(kind) {
    const s = now()
    edit((plan) => {
      if (plan.kind !== 'none') s.kept[plan.kind] = structuredClone(plan)
      if (kind === 'none') { plan.kind = 'none'; return }
      const { class: group, year, month, people, names } = plan
      Object.assign(plan, s.kept[kind] ?? { kind, exams: [], cells: {}, cols: plan.cols.map(({ role }) => {
        const to = kind === 'scores' ? { day: plan.shape === 'wide' ? 'score' : 'day', state: 'score' }[role] ?? role : { score: plan.shape === 'wide' ? 'day' : 'state', full: 'none', exam: 'none', comment: 'none' }[role] ?? role
        return { role: to, on: to !== 'none' }
      }) }, { kind, class: group, year, month, people, names })
      matchExams(plan)
      s.order = []
    })
  }
  function setRole(at, role) {
    edit((plan) => {
      const was = plan.cols[at].role
      const single = role !== 'none' && !(role === 'day' && plan.kind === 'attendance') && role !== 'score' && role !== 'comment'
      if (single) for (const c of plan.cols) if (c.role === role) Object.assign(c, { role: 'none', on: false })
      plan.cols[at] = { role, on: role !== 'none' }
      if (role === 'class' || was === 'class') plan.class = null
      const has = (...roles) => plan.cols.some((c) => roles.includes(c.role))
      plan.shape = (plan.kind === 'attendance' ? has('state') : has('exam', 'day', 'full')) ? 'long' : 'wide'
      matchExams(plan)
    })
  }
  /** In a wide score table every score column is an exam of its own. */
  function matchExams(plan) {
    if (plan.kind !== 'scores') { plan.exams = []; return }
    if (plan.shape === 'long') { plan.exams = plan.exams.filter((e) => e.col == null); return }
    const heads = now().view?.heads.at(-1) ?? []
    plan.exams = plan.cols.flatMap((c, col) => c.role !== 'score' ? [] : [plan.exams.find((e) => e.col === col) ?? { key: `c${col}`, col, name: heads[col] ?? '', day: null, full: 100, unit: 'point', kind: 'other', graded: true, on: true, ask: true }])
  }
  function paintBar() {
    const s = now(), { plan } = s, column = plan.cols.some((c) => c.role === 'class')
    const newName = plan.class && 'name' in plan.class ? plan.class.name : null
    const setClass = (v) => {
      if (v === 'other') { s.naming = true; paintBar(); byId('i-class-name').select(); return }
      s.naming = false
      if (v !== 'new') edit((p) => { p.class = v === 'column' ? null : { id: Number(v) } })
      else paintBar()
    }
    const value = s.naming ? 'other' : newName ? 'new' : plan.class ? String(plan.class.id) : column ? 'column' : ''
    const [thisYear] = S.today.split('-').map(Number)
    const years = [...new Set([plan.year, ...Array.from({ length: 7 }, (_, i) => thisYear + 1 - i)])].filter(Boolean).sort((a, b) => b - a)
    const month = (m) => new Intl.DateTimeFormat(lang, { month: 'long' }).format(new Date(2024, m - 1, 1))
    const setMonth = (m) => edit((p) => { p.month = Number(m) || null; p.year ??= `${thisYear}-${pad(m)}` > S.today.slice(0, 7) ? thisYear - 1 : thisYear })
    keeping(w.parts.bar, () => fill(w.parts.bar, ...[
      select(plan.kind, ['attendance', 'scores', 'none'].map((k) => [k, t(`import.kind.${k}`)]), setKind, { id: 'i-kind', 'aria-label': t('import.kind.label') }),
      plan.kind !== 'none' && select(value, [...(value === '' ? [['', t('bad.class')]] : []), ...(column ? [['column', t('import.class_column')]] : []), ...(newName ? [['new', t('import.class_new', { name: newName })]] : []), ...S.classes.map((c) => [String(c.id), c.name]), ['other', t('import.class_other')]],
        setClass, { id: 'i-class', 'aria-label': t('common.class'), class: `field low${value === '' ? ' wrong' : ''}` }),
      plan.kind !== 'none' && s.naming && h('input', { id: 'i-class-name', class: 'field low', type: 'text', maxlength: 60, value: newName ?? '', placeholder: t('import.class_name'), 'aria-label': t('import.class_name'), onkeydown: enterKeeps,
        oninput: (e) => { e.target.typed = true; const name = e.target.value.trim().replace(/\s+/g, ' '); edit((p) => { p.class = name ? { name } : null }) },
        // Painted again at once, the bar would take the button away that is being pressed.
        onblur: () => setTimeout(() => { if (document.activeElement?.id !== 'i-class-name' && s.plan.class) s.naming = false }) }),
      plan.kind !== 'none' && s.view?.needs_month && [
        select(String(plan.year ?? ''), [...(plan.year ? [] : [['', t('import.year_label')]]), ...years.map((y) => [String(y), t('import.year', { n: String(y) })])], (v) => edit((p) => { p.year = Number(v) || null }), { id: 'i-year', 'aria-label': t('import.year_label') }),
        select(String(plan.month ?? ''), [...(plan.month ? [] : [['', t('import.month_pick')]]), ...Array.from({ length: 12 }, (_, i) => [String(i + 1), month(i + 1)])], setMonth, { id: 'i-month', 'aria-label': t('import.month_label'), class: `field low${plan.month ? '' : ' wrong'}` }),
        plan.month && h('span', { class: 'hint' }, t('import.month_hint'))],
      h('label', { class: 'row hint' }, h('input', { id: 'i-turned', class: 'check', type: 'checkbox', checked: !!plan.turned, onchange: (e) => turn(e.target.checked) }), t('import.turned'))].flat().filter(Boolean)))
  }
  const enterKeeps = (e) => { if (e.key === 'Enter' && !e.isComposing) e.target.blur() }

  // the table as it stands in the file
  function paintGrid() {
    const s = now(), { view } = s, { wrap } = w.parts
    if (!view) { w.parts.grid = null; return fill(wrap, h('div', { class: 'blank' }, spin())) }
    const nameAt = Math.max(0, view.plan.cols.findIndex((c) => c.role === 'name'))
    const shape = JSON.stringify([s.n, nameAt, view.plan.cols.length, view.rows.map((r) => r.r)])
    let g = w.parts.grid
    if (g?.shape !== shape) {
      g = w.parts.grid = { shape, head: h('thead'), rows: view.rows.map((r) => ({ was: [], cells: r.cells.map((_, c) => h('td', { class: c === nameAt ? 'stick' : '' })) })), below: h('p', { class: 'hint below' }) }
      const body = h('tbody', { onclick: fixAt, onkeydown: (e) => { if ((e.key === 'Enter' || e.key === ' ') && e.target.dataset.fix) { e.preventDefault(); fixAt(e) } } })
      for (const row of g.rows) { const tr = document.createElement('tr'); tr.append(...row.cells); body.append(tr) }
      fill(wrap, h('table', { class: 'grid' }, g.head, body), g.below)
      wrap.scrollTo(0, 0)
    }
    keeping(g.head, () => fill(g.head, ...headRows(view, nameAt)))
    keeping(wrap, () => view.rows.forEach((r, i) => paintRow(s, r, g.rows[i], nameAt)))
    const hidden = view.total_rows - view.rows.length
    g.below.textContent = hidden > 0 ? t('import.more_rows', { n: hidden }) : ''
    g.below.hidden = hidden <= 0
  }
  function headRows(view, nameAt) {
    const { plan, heads, cols } = view, title = heads.at(-1) ?? []
    const stick = (i) => i === nameAt ? 'stick' : ''
    const day = (d) => new Intl.DateTimeFormat(lang, { month: 'numeric', day: 'numeric', weekday: 'short' }).format(dateOf(d))
    const roles = plan.turned ? ROLES[plan.kind]?.filter((r) => ['name', 'none', TURNED[plan.kind]].includes(r)) : ROLES[plan.kind]
    const lines = [plan.cols.map((c, i) => h('th', { class: stick(i) }, roles
      ? select(c.role, roles.map((r) => [r, t(`import.role.${r}`)]), (v) => setRole(i, v), { class: 'field role', 'data-at': `role-${i}`, 'aria-label': `${t('import.role.label')} ${title[i] ?? i + 1}` }) : null))]
    for (const line of heads) lines.push(plan.cols.map((c, i) => h('th', { class: `num ${stick(i)}${c.on || c.role === 'name' ? '' : ' off'}`, title: line[i] || null }, line[i] ?? '')))
    if (plan.kind === 'attendance' && plan.shape === 'wide' && cols.some((c) => c.day || c.why)) lines.push(cols.map(({ day: d, why }, i) => {
      const words = why && t(`import.why.${why}`)
      const choice = why === 'future' || why === 'double'
      return h('th', { class: `why num ${stick(i)}`, title: words || null }, choice ? h('label', {}, h('input', { class: 'check', type: 'checkbox', 'data-at': `use-${i}`, checked: plan.cols[i].on, onchange: (e) => edit((p) => { p.cols[i].on = e.target.checked }) }), words)
        : words ? h('span', { class: 't-ask' }, words) : d ? day(d) : '')
    }))
    return lines.map((cells, k) => { if (k) for (const c of cells) c.style.top = `${HEAD + LINE * (k - 1)}px`; return h('tr', {}, cells) })
  }
  function paintRow(s, r, row, nameAt) {
    const { plan } = s
    const seen = JSON.stringify([r.cells[nameAt], r.name, r.person, r.student_id, r.fresh, r.on, r.why, s.renaming === r.r, plan.kind, plan.shape, plan.people[r.r]])
    if (row.was[nameAt] !== seen) { row.was[nameAt] = seen; row.cells[nameAt].className = r.person ? 'stick' : 'stick off'; fill(row.cells[nameAt], nameCell(s, r, r.cells[nameAt])) }
    for (let c = 0; c < r.cells.length; c++) {
      if (c === nameAt) continue
      const key = `${r.r}:${c}`, look = plan.kind === 'none' ? '' : r.looks[c]
      const fixable = look === 'bad' || look === 'over' || key in plan.cells
      const mark = `${look}|${fixable}|${r.cells[c]}`
      if (row.was[c] === mark) continue
      row.was[c] = mark
      const td = row.cells[c]
      if (td.classList.contains('fixing')) continue
      td.className = CELL[look] ?? ''
      td.dataset.look = look
      td.textContent = r.cells[c]
      td.title = r.cells[c].length > 14 ? r.cells[c] : ''
      if (fixable) Object.assign(td, { tabIndex: 0, title: t(plan.kind === 'scores' ? 'import.cell_fix' : 'import.cell_fix_any') })
      else td.removeAttribute('tabindex')
      for (const [name, value] of [['data-fix', key], ['data-at', `cell-${key}`], ['role', 'button'], ['aria-label', `${r.name} ${r.cells[c]}, ${td.title}`]]) fixable ? td.setAttribute(name, value) : td.removeAttribute(name)
    }
  }
  function nameCell(s, r, text) {
    const { plan } = s
    if (!r.person || plan.kind === 'none') return h('span', {}, text)
    const typing = s.renaming === r.r || (r.why === 'double' && plan.shape === 'wide')
    const field = typing && h('input', { class: 'field wrong', type: 'text', maxlength: 40, value: r.name, 'data-at': `rename-${r.r}`, 'aria-label': t('import.row_name'), onkeydown: enterKeeps,
      onchange: (e) => { const v = e.target.value.trim().replace(/\s+/g, ' '); s.renaming = null; if (v) edit((p) => { p.names[r.r] = v }) },
      onblur: () => { if (s.renaming === r.r) { s.renaming = null; paintGrid() } } })
    const match = (e) => openMenu(e.currentTarget, matches(s, r))
    const at = { type: 'button', 'data-at': `match-${r.r}`, 'aria-haspopup': 'menu', title: t('import.match', { name: r.name }), onclick: match }
    const label = (state) => ({ ...at, 'aria-label': `${t('import.match', { name: r.name })}, ${state}` })
    const known = s.view.roster.find((x) => x.id === r.student_id)
    return h('span', {}, field || h('b', { class: 'cut' }, r.name),
      !r.on ? h('button', { ...label(t('import.row_off')), class: 'chip' }, t('import.row_off'))
        : r.fresh ? h('button', { ...label(t('import.fresh')), class: 'chip draft' }, t('import.fresh'))
        : known && known.name !== r.name ? h('button', { ...label(known.name), class: 'chip group' }, known.name)
        : h('button', { ...label(known?.name ?? ''), class: 'icon' }, svg('people', 14)))
  }
  /** Whom a line can belong to. In a long table the same person stands on many lines, so all of them follow. */
  function matches(s, r) {
    const set = (to) => () => edit((p) => { for (const x of p.shape === 'long' ? s.view.rows.filter((x) => x.name === r.name && x.class === r.class) : [r]) p.people[x.r] = to })
    return [[t('import.fresh'), set('new'), { disabled: r.on && r.fresh }], ...s.view.roster.map((x) => [x.name, set(x.id), { disabled: r.on && x.id === r.student_id }]),
      [t('import.row_name'), () => { s.renaming = r.r; paintGrid(); const el = w.box.querySelector(`[data-at="rename-${r.r}"]`); el?.focus(); el?.select() }], [t('import.row_off'), set('off'), { disabled: !r.on }]]
  }
  function fixAt(e) {
    const td = e.target.closest('[data-fix]')
    if (!td || td.classList.contains('fixing')) return
    const key = td.dataset.fix, was = td.textContent
    let over = false
    const end = (keep, back) => {
      if (over) return
      over = true
      const v = el.value.trim()
      td.classList.remove('fixing')
      td.textContent = keep ? v : was
      if (back) td.focus()
      if (!keep || v === was) return
      for (const row of w.parts.grid.rows) { const c = row.cells.indexOf(td); if (c >= 0) row.was[c] = null }
      edit((p) => { p.cells[key] = v })
    }
    const el = h('input', { class: 'field num', type: 'text', maxlength: 60, value: was, 'aria-label': td.title, onblur: () => el.isConnected && end(true),
      onkeydown: (k) => {
        k.stopPropagation()
        if (k.isComposing) return
        if (k.key === 'Enter') { k.preventDefault(); end(true, true) }
        if (k.key === 'Escape') end(false, true)
      } })
    td.classList.add('fixing')
    fill(td, el)
    el.focus()
    el.select()
  }

  // what the signs mean, and the exams
  function paintAside() {
    const { view, plan } = now(), { aside, reading } = w.parts
    const signs = plan.kind === 'attendance', shown = !!view && plan.kind !== 'none'
    aside.hidden = !shown
    reading.classList.toggle('whole', !shown)
    if (!shown) return
    keeping(w.parts.reading, () => fill(aside, h('b', {}, t(signs ? 'import.signs' : 'import.exams')), ...(signs ? signRows(now()) : view.exams.map(examCard))))
  }
  function signRows(s) {
    const { signs } = s.view
    if (!signs.length) return [h('span', { class: 'hint' }, t('import.no_signs'))]
    // What is still to be settled comes first, and a line stays where it is once it is settled.
    const open = (x) => x.ask || !x.to
    s.order.push(...[...signs.filter(open), ...signs.filter((x) => !open(x))].map((x) => x.sign).filter((x) => !s.order.includes(x)))
    const set = (sign, to) => edit((p) => { p.signs[sign] = { to: to || null, ask: false } })
    return s.order.map((sign) => signs.find((x) => x.sign === sign)).filter(Boolean).map(({ sign, n, to, ask }) => h('div', { class: `sign-row${ask || !to ? ' ask' : ''}` }, h('span', { class: 'glyph', title: sign }, sign), h('span', { class: 'hint num' }, t('import.sign_times', { n })),
      select(to ?? '', [...(to ? [] : [['', t('import.sign_pick')]]), ...MEANINGS.map((m) => [m, t(`mark.${m}`)])], (v) => set(sign, v), { 'data-at': `sign-${sign}`, 'aria-label': `${sign} ${t('import.signs')}` }),
      to && ask && h('button', { class: 'chip ask', type: 'button', 'aria-label': `${sign} ${t(`mark.${to}`)} ${t('import.check')}`, onclick: () => set(sign, to) }, t('import.check'))))
  }
  function examCard(e) {
    const set = (change) => edit((p) => { let mine = p.exams.find((x) => x.key === e.key); if (!mine) { const { n, over, needs, ...rest } = e; p.exams.push(mine = rest) } Object.assign(mine, change) })
    const at = (what) => ({ 'data-at': `${what}-${e.key}`, disabled: !e.on })
    const noDay = e.on && !e.day, words = (key, look, vars) => h('span', { class: `hint ${look}` }, t(key, vars))
    return h('div', { class: `examcard${e.on ? '' : ' off'}`, role: 'group', 'aria-label': e.name },
      h('label', { class: 'row' }, h('input', { class: 'check', type: 'checkbox', checked: e.on, 'data-at': `take-${e.key}`, 'aria-label': `${e.name} ${t('import.exam_take')}`, onchange: (x) => set({ on: x.target.checked }) }), h('span', { class: 'gap hint num' }, t('import.exam_n', { n: e.n }))),
      h('input', { class: 'field low', type: 'text', maxlength: 80, value: e.name, placeholder: t('exam.name'), 'aria-label': t('exam.name'), onkeydown: enterKeeps, onchange: (x) => { if (x.target.value.trim()) set({ name: x.target.value.trim() }); else x.target.value = e.name }, ...at('name') }),
      h('div', { class: 'row' }, h('input', { type: 'date', class: `field low${noDay ? ' wrong' : ''}`, value: e.day ?? '', 'aria-label': t('exam.day'), onchange: (x) => { const v = x.target.value; if (v === '' || (isDay(v) && v >= '1990')) set({ day: v || null }) }, ...at('day') }),
        h('div', { style: 'flex:0 0 96px' }, select(e.kind, KINDS.map((k) => [k, t(`kind.${k}`)]), (v) => set({ kind: v }), { 'aria-label': t('exam.kind'), ...at('kind') }))),
      noDay && words('import.exam_no_day', 't-ask'),
      e.graded && h('div', { class: 'row' }, h('span', { class: 'hint' }, t('exam.full')), strictField(String(e.full ?? ''), (v) => wholeText(v, 4), null, { class: `field low num${e.on && (e.over || !e.full) ? ' wrong' : ''}`, inputmode: 'numeric', 'aria-label': t('exam.full'), onkeydown: enterKeeps, onchange: (x) => { const n = Number(x.target.value); if (n >= 1) set({ full: n, ask: false }); else x.target.value = e.full ?? '' }, ...at('full') }),
        h('div', { style: 'flex:0 0 84px' }, select(e.unit, ['point', 'count'].map((u) => [u, t(`unit.${u}`)]), (v) => set({ unit: v }), { 'aria-label': t('exam.unit'), ...at('unit') }))),
      e.graded && e.on && e.over > 0 ? words('import.exam_over', 't-absent', { n: e.over, full: e.full })
        : e.graded && e.on && (e.ask || e.needs.includes('full')) && h('div', { class: 'row' }, h('span', { class: 'hint t-ask gap' }, t('import.exam_full_guess')), h('button', { class: 'btn small', type: 'button', 'data-at': `sure-${e.key}`, onclick: () => set({ ask: false }) }, t('import.check'))))
  }

  // the numbers, and saving
  function paintFoot() {
    const s = now(), { view } = s, { counts, problem, save: main } = w.parts
    const stop = view?.stop ?? (view && !view.total ? { key: 'import.stop.nothing' } : null)
    const unnamed = s.naming && stop?.key === 'import.stop.class'
    counts.textContent = view ? t('import.counts', { new: view.counts.new, changed: view.counts.changed, same: view.counts.same }) : ''
    problem.textContent = stop && !s.saved ? t(unnamed ? 'bad.class_name' : stop.key, { n: stop.n }) : ''
    problem.disabled = !stop || stop.key.endsWith('nothing')
    problem.hidden = !problem.textContent
    main.textContent = w.saving ? t('import.saving') : s.saved ? t('import.sheet_saved') : t('import.save', { n: view?.total ?? 0 })
    main.disabled = w.saving || !view || !!stop || s.saved
  }
  function goProblem() {
    const where = { month: '#i-month', class: now().naming ? '#i-class-name' : '#i-class', signs: '.sign-row.ask select', over: '.grid [data-look="over"], .examcard .wrong', exam_day: '.examcard input[type="date"].wrong' }
    const el = w.box.querySelector(where[now().view.stop.key.split('.').pop()])
    el?.scrollIntoView({ block: 'center', inline: 'center' })
    el?.focus({ preventScroll: true })
  }
  const save = once(async () => {
    const mine = w, s = now(), seen = s.view.total
    while (s.busy) await s.work
    // The number on the button changed under the press: show the new one first.
    if (w !== mine || !s.view.total || s.view.stop || s.view.total !== seen) return
    if (s.ai === 'wait') { s.ai = 'rules'; paintNote() }
    w.saving = true
    paintFoot()
    try {
      const r = await call('import.save', { key: w.key, sheet: s.n, plan: s.plan, replace: w.replace, counts: s.view.counts })
      w.saving = false
      if (r.recount) {
        Object.assign(s, { view: r.recount, plan: r.recount.plan })
        say(t('import.recount'), { ms: 8000 })
        return paintCheck()
      }
      s.saved = true
      w.result = r
      w.following = reload()
      paintDone()
    } catch (e) { w.saving = false; paintFoot(); throw e }
  })

  // ---------- 4. done ----------
  function paintDone() {
    const r = w.result, more = waitingSheets()[0], file = w.queue.length > 0
    const go = more ? () => { frame(); openSheet(w.sheets.indexOf(more)) } : file ? next : land
    const onward = btn(t(more ? 'import.next_sheet' : file ? 'import.next' : 'import.more'), go, more || file || !r.class_id ? 'main' : '', { id: 'i-more' })
    const write = r.class_id && btn(t('import.write_report'), writeReport, more || file ? '' : 'main', { id: 'i-write-report', icon: 'report' })
    show('done', header(w.name), h('div', { class: 'finished' }, svg('done', 28), h('h2', { role: 'status' }, t('import.done_title')), h('p', { class: 'num' }, whatOf(r)),
      h('div', { class: 'row wraps', style: 'justify-content:center' }, more || file ? [onward, write] : [write, onward], btn(t('common.undo'), undoThis, 'bare', { id: 'i-undo' }))))
    w.box.querySelector('.finished .btn.main').focus()
  }
  const undoThis = once(async () => {
    await undo(w.result.id)
    const s = now()
    Object.assign(s, { saved: false, view: null })
    frame()
    openSheet(w.at)
  })
  /** The month of the latest day that came in, up to today when that is this month. */
  function monthOf(day) {
    const d = dateOf(day), end = dayOf(new Date(d.getFullYear(), d.getMonth() + 1, 0))
    return { start: `${day.slice(0, 8)}01`, end: day.slice(0, 7) === S.today.slice(0, 7) ? S.today : end }
  }
  const writeReport = once(async () => {
    const { result, following } = w
    if ((waitingSheets().length || w.queue.length) && !(await discard())) return
    await following
    leave()
    await Reports.create({ class_id: result.class_id, ...monthOf(result.end ?? S.today), on: true })
    goTab('reports')
  })
  return { open }
})()
ICONS.done = '<path d="M20 6 9 17l-5-5"/>'
