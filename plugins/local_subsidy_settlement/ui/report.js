// The report on its white sheet: the four forms, the list of its tables, and the reasons written on the sheet itself.
const RP = { data: null, form: 'legal', project: null, turn: 0, more: false, making: false, at: null, drafts: new Map(), pages: 1, seen: 0, want: false }
const MAPPED = () => S.forms.map((f) => `own:${f.id}`)

SCREENS.report = {
  async load() {
    const mine = ++RP.turn, project = U.project
    if (RP.project !== project) Object.assign(RP, { project, at: null, pages: 1, seen: 0, data: null })
    // `own` alone is the place of the forms before one is there.
    if (RP.form.startsWith('own') && !MAPPED().includes(RP.form)) RP.form = MAPPED()[0] ?? 'own'
    if (RP.form === 'own') { RP.data = null; return }
    const { form } = RP
    let data = await call('report', { project, form })
    if (RP.want && !hasReasons(data)) { RP.form = 'legal'; data = await call('report', { project, form: 'legal' }) }
    // The rows that were read on before stay on the sheet.
    for (let n = 1; n < RP.pages && data.tables.some((x) => x.more); n++) data = joined(data, await call('report', { project, form: RP.form, offset: rowsRead(data) }))
    if (mine === RP.turn) RP.data = data
  },
  go(to) { RP.want = to.section === 'reasons' },
  draw() {
    const r = RP.data, n = S.checks.length
    if (RP.want) { RP.want = false; setTimeout(showReasons) }
    return [
      h('div', { class: 'tools report-tools' },
        segment(t('report.forms'), ['legal', 'funds', 'category', 'own'].map((f) => [f, t(`report.${f}`), `form-${f}`]), RP.form.startsWith('own') ? 'own' : RP.form, pickForm),
        h('span', { class: 'gap' }),
        r && n > 0 && h('button', { type: 'button', class: 'link sub', onclick: () => moveTo('review', { to: { section: 'checks' } }) }, t('report.checks_left', { n })),
        r && btn(RP.making ? working(t('report.making')) : [svg('download', 14), t('act.excel')], exportReport, 'main', { id: 'export-report', disabled: RP.making })),
      h('div', { class: 'screen', id: 'view-report', onscroll: markTable },
        RP.form.startsWith('own') && ownBar(),
        r ? h('div', { class: 'report' + (r.tables.length > 1 ? '' : ' one') }, r.tables.length > 1 && contents(r), h('div', { class: 'desk' },
          r.mismatch && alertBox(t('report.mismatch'), btn(t('report.mismatch_go'), () => moveTo('project', { to: { section: 'grant' } }), 'small')),
          r.empty && h('p', { class: 'alert calm' }, t('report.empty')),
          h('div', { class: 'sheetbox' }, h('article', { class: 'paper', id: 'paper', lang: 'ko' }, r.title && h('h2', {}, r.title), r.tables.map((x, i) => paperTable(x, i)))))) : null),
    ]
  },
}
function showReasons() {
  const all = [...document.querySelectorAll('#paper .reason textarea')], first = all.find((x) => x.classList.contains('need')) ?? all[0]
  first?.scrollIntoView({ block: 'center' })
  first?.focus({ preventScroll: true })
}
const hasReasons = (r) => r.tables.some((x) => x.rows.some((y) => y.reason))
const rowsRead = (r) => r.tables.find((x) => x.more).rows.length
const joined = (a, b) => ({ ...a, tables: a.tables.map((x) => { const y = x.more && b.tables.find((z) => z.no === x.no); return y ? { ...x, rows: [...x.rows, ...y.rows], more: y.more } : x }) })
async function pickForm(f) {
  if (f === 'own' && RP.form.startsWith('own')) return
  Object.assign(RP, { form: f, pages: 1, seen: 0, at: null })
  await reloadAll()
  byId('view-report')?.scrollTo(0, 0)
}
async function exportReport() {
  if (RP.making) return
  RP.making = true
  for (const p of PENS.values()) if (p.dirty && !p.clash) await penSave(p)
  await repaint()
  await download({ project: U.project, what: 'report', form: RP.form })
  RP.making = false
  repaint()
}

// ---------- the forms of one's own city ----------
function ownBar() {
  const now = S.forms.find((f) => `own:${f.id}` === RP.form)
  if (!now) return h('div', { class: 'drop' }, svg('file', 36), h('h2', {}, t('report.own')), h('p', { class: 'sub' }, t('report.own_empty')), btn(t('report.upload'), () => openForm(), 'main', { id: 'upload-form' }))
  return h('div', { class: 'own-bar' },
    select(S.forms.map((f) => [`own:${f.id}`, f.name]), RP.form, pickForm, { id: 'own-form', 'aria-label': t('form.name') }),
    btn(t('report.edit_form'), () => openForm(now.id), '', { id: 'edit-form' }),
    btn(t('report.delete_form'), async () => {
      const { rev } = await call('form.get', { id: now.id })
      const r = await change('form.delete', { id: now.id, rev })
      if (r) sayUndo(t('report.form_deleted'), r.undo)
    }, 'quiet', { id: 'delete-form' }),
    h('span', { class: 'gap' }), btn([svg('plus', 14), t('report.upload')], () => openForm(), '', { id: 'upload-form' }))
}

// ---------- the list of the tables ----------
const contents = (r) => h('nav', { class: 'toc', 'aria-label': t('report.contents') }, r.tables.map((x, i) => h('button', { type: 'button', lang: 'ko', 'aria-current': i === RP.seen ? 'true' : 'false', onclick: () => { byId(`table-${i}`).scrollIntoView({ block: 'start' }); setSeen(i) } }, [x.no, x.title].filter((y) => y != null && y !== '').join(' ') || String(i + 1))))
function setSeen(i) {
  if (RP.seen === i) return
  RP.seen = i
  document.querySelectorAll('.toc button').forEach((b, n) => b.setAttribute('aria-current', String(n === i)))
}
let markSoon
function markTable(e) {
  const view = e.target
  clearTimeout(markSoon)
  markSoon = setTimeout(() => {
    const top = view.getBoundingClientRect().top, all = [...view.querySelectorAll('.paper section')]
    if (!all.length || !view.isConnected) return
    // At the very end the last tables cannot come to the top any more.
    const end = view.scrollTop + view.clientHeight >= view.scrollHeight - 4
    const at = end ? Math.max(RP.seen, all.findLastIndex((x) => x.getBoundingClientRect().top < top + view.clientHeight / 2)) : all.findLastIndex((x) => x.getBoundingClientRect().top <= top + 80)
    setSeen(Math.max(0, at))
  }, 60)
}

// ---------- a table on the sheet ----------
const DAY = /^\d{4}-\d\d-\d\d$/
const paperCell = (c, a) => h('td', { class: DAY.test(c) ? 'day' : typeof c === 'number' ? (a === 'c' ? 'mid' : 'num') : a === 'l' ? 'l' : a === 'r' ? 'num' : null }, typeof c === 'number' ? won(c) : c ?? '')
function paperTable(x, i, shown = false) {
  const last = x.align.length - 1
  return h('section', { id: shown ? null : `table-${i}`, 'aria-label': x.title },
    h('h3', {}, [x.no != null && x.no !== '' && `${x.no}.`, x.title].filter(Boolean).join(' '), x.blank && h('em', { lang }, t('report.manual')), x.unit && h('span', {}, x.unit.startsWith('(') ? x.unit : t('word.unit'))),
    h('div', { class: 'over' }, h('table', { class: x.align.length > 9 ? 'dense' : null },
      x.widths?.length > 0 && h('colgroup', {}, x.widths.map((w) => h('col', { style: `width:${w}%` }))),
      h('thead', {}, x.head.map((line) => h('tr', {}, line.map((c) => h('th', { scope: c.cols > 1 ? 'colgroup' : 'col', colspan: c.cols > 1 ? c.cols : null, rowspan: c.rows > 1 ? c.rows : null }, c.t))))),
      h('tbody', {}, x.rows.map((r) => h('tr', { class: r.kind === 'row' ? null : 'b' }, r.cells.map((c, n) => (n === last && r.reason && !shown ? h('td', { class: 'l why-cell' }, reasonField(r.reason, r.cells)) : paperCell(c, x.align[n])))))))),
    x.more && !shown && h('div', { class: 'read-on' }, btn(RP.more ? working(t('act.more')) : t('act.more'), readOn, 'small', { id: 'read-on', disabled: RP.more })))
}
async function readOn() {
  if (RP.more) return
  RP.more = true
  const mine = RP.turn, was = RP.data
  await repaint()
  try {
    const next = await call('report', { project: U.project, form: RP.form, offset: rowsRead(was) })
    if (mine === RP.turn) { RP.data = joined(was, next); RP.pages++ }
  } catch (e) { sayError(e) }
  RP.more = false
  repaint()
}

// ---------- the reasons ----------
/** What goes onto the paper stays Korean, like the rest of it. */
const PRESETS = { plan: '사업계획 변경', cancel: '사업 취소', unused: '지급 사유 미발생', interest: '이자' }
function reasonField({ category, fund: n, rev, text, asks }, cells) {
  const key = `reason-${category}-${n}`, project = U.project
  const p = pen(key, { text, rev }, (now, at) => call('reason.save', { category, fund: n, text: now, rev: at }), (now) => ({ text: now.text ?? '', rev: now.rev ?? 0 }))
  const name = P().categories.find((c) => c.id === category)?.name ?? cells.find((c) => typeof c === 'string' && c) ?? ''
  const label = t('report.reason_label', { category: name, fund: raw(`fund.${n}`) ? t(`fund.${n}`) : '' })
  // The buttons belong to the row the person is in. The first row that has no reason yet shows that there are some.
  if (!RP.at && !p.text.trim()) RP.at = key
  const on = RP.at === key, draft = RP.drafts.get(key)
  const insert = (more) => {
    const field = byId(key), had = field.value.trim()
    field.value = [had, more].filter(Boolean).join(' ').slice(0, 1000)
    field.dispatchEvent(new Event('input', { bubbles: true }))
    field.focus()
  }
  const ask = async () => {
    const mine = { state: 'busy' }
    RP.drafts.set(key, mine)
    repaint()
    try {
      const r = await call('reason.draft', { project, category, fund: n })
      Object.assign(mine, r.failed || !r.text ? { state: 'failed' } : { state: 'ready', text: r.text })
    } catch (e) { console.error(e); mine.state = 'failed' }
    if (RP.drafts.get(key) === mine) repaint()
  }
  const forget = () => { RP.drafts.delete(key); repaint() }
  return h('div', { class: 'reason' + (on ? ' on' : ''), lang, onfocusin: (e) => {
    if (RP.at === key) return
    RP.at = key
    document.querySelectorAll('.reason.on').forEach((x) => x.classList.remove('on'))
    e.currentTarget.classList.add('on')
  } },
    penField(key, p, label, { lang: 'ko', class: asks || !p.text.trim() ? 'need' : null, oninput: (e) => e.target.classList.toggle('need', !e.target.value.trim()) }),
    h('div', { class: 'said-here', id: `${key}-said`, role: 'status' }, p.state),
    penClash(p, label),
    draft?.state === 'ready' && h('div', { class: 'draft' }, h('p', { lang: 'ko' }, draft.text), h('div', {}, btn(t('report.draft_put'), () => { insert(draft.text); forget() }, 'small main'), btn(t('report.draft_drop'), forget, 'small'))),
    draft?.state === 'failed' && h('p', { class: 'bad', role: 'alert' }, t('report.draft_failed')),
    h('div', { class: 'help' },
      draft?.state === 'busy' ? [h('span', { class: 'sub' }, working(t('report.drafting'))), btn(t('act.stop'), forget, 'tiny')] : btn([svg('sparkle', 12), t('report.draft')], ask, 'tiny', { title: t('report.draft_note') }),
      Object.entries(PRESETS).map(([x, text]) => btn(t(`report.preset.${x}`), () => insert(text), 'tiny')),
      h('span', { class: 'sub' }, t('report.draft_note'))))
}
