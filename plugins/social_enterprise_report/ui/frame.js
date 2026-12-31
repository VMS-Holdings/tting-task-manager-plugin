// What stands around a report: the strip of ten parts, the tabs, what is saved, the way to what is still open, and where a number
// comes from.
const TABLIST = ['company', 'report', 'finance', 'staff', 'documents']
/** The tab each part is on. */
const TAB_OF = { company: 'company', support: 'company', partners: 'company', meetings: 'report', reinvest: 'report', services: 'report', local: 'report', other: 'report', finance: 'finance', staff: 'staff', documents: 'documents', plan: 'plan' }

// ---------- saved or not ----------
const clock = (ms) => new Intl.DateTimeFormat(lang, { hour: 'numeric', minute: '2-digit' }).format(ms)
function savedNode() {
  if (U.saving) return [spin(), t('saved.now')]
  if (failures().length) return [t('saved.failed'), linkBtn(t('saved.again'), retry)]
  return [icon('check', 13), t('saved.at', { time: clock(U.savedAt || R.head.at) })]
}
function drawSaved() {
  const el = byId('saved')
  if (!el || !R) return
  el.className = `saved${failures().length ? ' bad' : ''}`
  el.replaceChildren(...savedNode().map((n) => (n instanceof Node ? n : document.createTextNode(n))))
}

// ---------- the frame ----------
function strip() {
  return h('nav', { class: 'strip', 'aria-label': t('strip') }, Object.keys(NUMBER).map((key) => {
    const st = R.uses[key] === 'off' ? 'off' : R.states[key]
    return h('button', { type: 'button', id: `s-${key}`, class: st, 'aria-label': `${NUMBER[key]} ${t(`sections.${key}`)}, ${t(`state.${st}`)}`, title: `${t(`sections.${key}`)} · ${t(`state.${st}`)}`, onclick: () => goTo(TAB_OF[key], { section: key }) },
      h('span', { class: 'dot' }, h('b', {}, String(NUMBER[key])), st !== 'off' && h('span', { class: 'mark' }, icon(MARKS[st], 10, 3.6))), h('span', { class: 'name' }, st === 'off' ? t('state.off') : t(`short.${key}`)))
  }))
}
const title = () => t('report.title', { year: String(R.head.year) })
function bands() {
  const { head } = R
  return [
    head.submitted && U.at !== 'preview' && h('div', { class: 'note' }, h('span', {}, t('report.submitted', { date: dateText(head.submitted) }))),
    failures().length > 0 && h('div', { class: 'note bad', role: 'alert' }, h('span', {}, t('saved.failed_note', { n: failures().length }))),
  ].filter(Boolean)
}
function frame() {
  const { head } = R
  const open = head.blank + head.fix + head.look
  const tab = (k) => h('button', { type: 'button', role: 'tab', id: `t-${k}`, 'aria-selected': U.at === k, tabindex: U.at === k || (k === 'company' && !TABLIST.includes(U.at)) ? '0' : '-1', onclick: () => goTo(k),
    onkeydown: (e) => { const by = { ArrowRight: 1, ArrowLeft: -1 }[e.key]; if (by) { const next = TABLIST.at((TABLIST.indexOf(k) + by) % TABLIST.length); goTo(next).then(() => byId(`t-${next}`).focus()) } } }, t(`tabs.${k}`))
  return h('div', { class: 'book' },
    h('div', { class: 'top' }, icoBtn('left', t('report.back'), goHome, { id: 'back' }), h('h1', {}, title()), h('span', { class: 'who' }, head.name),
      head.days != null && h('span', { class: 'pill brand num', title: t('due.until', { date: dateText(head.due) }) }, daysText(head.days)),
      head.sample && [pill(t('sample.mark')), linkBtn(t('sample.clear'), clearSample, { id: 'clear-sample' })],
      h('span', { class: 'gap' }), h('span', { id: 'saved', class: `saved${failures().length ? ' bad' : ''}` }, savedNode()), btn([icon('up'), t('materials.open')], () => openMaterials(), 'edge', { id: 'materials' })),
    strip(),
    h('div', { class: 'tabs', role: 'tablist', 'aria-label': t('tabs.all') }, TABLIST.map(tab)),
    h('main', { class: 'main', id: 'main', tabindex: '-1' }, bands(), TABS[U.at]()),
    h('div', { class: 'foot' }, linkBtn(t('foot.plan'), () => goTo('plan'), { id: 'open-plan', 'aria-current': U.at === 'plan' ? 'page' : null }), h('span', { class: 'gap' }),
      btn([t('foot.checks'), h('span', { class: `pill num ${head.fix ? 'fix' : head.blank ? 'blank' : open ? 'look' : 'full'}` }, comma(open))], () => goTo('check'), '', { id: 'open-check', 'aria-pressed': U.at === 'check' }),
      btn(t('foot.paper'), () => goTo('preview'), '', { id: 'open-paper', 'aria-pressed': U.at === 'preview' }),
      head.blank > 0 && linkBtn(t('foot.blanks', { n: head.blank }), firstBlank, { id: 'first-blank' }),
      head.done && !head.blank ? [state('full', t('status.done')), btn(t('foot.reopen'), act((id) => call('report.set', { id, set: { done: false } })), 'quiet', { id: 'reopen' })]
        : btn(t('foot.finish'), finish, 'go', { id: 'finish', disabled: head.blank > 0 })))
}
async function finish() {
  const { fix } = R.head
  if (fix && !(await confirmAsk(t('finish.title'), t('finish.body', { n: fix }), t('foot.finish')))) return
  change(async (id) => { await call('report.set', { id, set: { done: true } }); say(t('finish.done')) }).catch(() => {})
}
function firstBlank() {
  const k = R.checks.find((x) => x.level === 'blank')
  if (k) fixIt(k)
}

// ---------- moving ----------
/** Goes to a tab, and to a part, a field or a line on it. */
async function goTo(at, { section: part, field, line } = {}) {
  const moved = at !== U.at
  if (moved && innerWidth <= 720) closeEvidence()
  U.at = at
  if (moved && AFTER[at]) { draw(); await AFTER[at]().catch(sayError) }
  draw()
  if (moved) byId('main')?.scrollTo(0, 0)
  const el = (field && document.querySelector(`[data-key="${CSS.escape(field)}"]`)) || (line && document.querySelector(`#main [data-id="${line}"]`)) || (part && byId(`sec-${part}`))
  if (!el) return
  el.scrollIntoView({ block: field || line ? 'center' : 'start' })
  const focus = el.matches('input, select, textarea, button, section') ? el : el.querySelector('input:not([type=checkbox]), select, button') ?? el
  focus.focus({ preventScroll: true })
}
async function goHome() {
  closeEvidence()
  Object.assign(U, { at: 'home', id: null })
  R = null
  await refresh()
  draw()
}
async function openReport(id, at = 'report') {
  try { await loadReport(id, at) } catch (e) { sayError(e); return goHome() }
  draw()
  byId('main')?.scrollTo(0, 0)
}
async function loadReport(id, at) {
  const r = await call('report', { id })
  Object.assign(U, { id, at, picked: {}, savedAt: 0, thousand: false, evidence: null, level: '' })
  R = r
  if (AFTER[at]) await AFTER[at]()
}
/** Somebody removed the report that is open. */
async function lost() {
  await goHome()
  say(t('error.no_report'))
}
/** Where a check is put right. The screens of a line open it: FIX[kind](line, check). */
const FIX = {}
function fixIt(k) {
  const go = FIX[k.id] ?? FIX[k.section] ?? FIX[(k.field ?? '').split('.')[0]]
  if (go) return go(k)
  const part = k.section === 'texts' ? (k.field.startsWith('plan.') ? 'plan' : k.field.split('.')[0]) : k.section
  return goTo(k.field?.startsWith('plan.') ? 'plan' : TAB_OF[part] ?? 'company', { section: part, field: k.field?.includes('.') ? k.field : null, line: k.line })
}

// ---------- where a number comes from ----------
const calcName = (key) => {
  const [a, b, c] = key.split('.')
  if (a === 'served') return `${code('group', b)} · ${t('calc.served')}`
  if (a === 'meet') return t(`calc.meet.${c}`)
  return t(`calc.${key}`)
}
const unitText = (unit, n) => ({ won: () => t('unit.won', { n: won(n) }), people: () => t('unit.people', { n: won(n) }), times: () => t('unit.times', { n: won(n) }), percent: () => pct(n), share: () => share(n), hours: () => t('unit.hours', { n: hours(n) }) })[unit]?.() ?? won(n)
let evidenceFrom = null
async function openEvidence(key) {
  if (!U.evidence) evidenceFrom = document.activeElement?.id || null
  try {
    const e = await call('evidence', { id: U.id, key })
    U.evidence = e
    drawEvidence()
    byId('side').querySelector('button').focus()
    document.querySelectorAll('.calc').forEach((b) => b.setAttribute('aria-expanded', String(b.dataset.calc === key)))
  } catch (e) { sayError(e) }
}
function closeEvidence() {
  if (!U.evidence) return
  const { key } = U.evidence
  U.evidence = null
  drawEvidence()
  const from = document.querySelector(`.calc[data-calc="${CSS.escape(key)}"]`)
  from?.setAttribute('aria-expanded', 'false')
  ;(from ?? (evidenceFrom && byId(evidenceFrom)))?.focus({ preventScroll: true })
}
function drawEvidence() {
  const side = byId('side')
  side.hidden = !U.evidence
  if (!U.evidence) return put('side')
  const e = U.evidence
  side.setAttribute('aria-label', t('evidence.title'))
  const go = (x) => {
    if (innerWidth <= 720) closeEvidence()
    if (x.calc) return openEvidence(x.calc)
    if (x.field) return goTo(TAB_OF[x.field.split('.')[0] === 'profit' ? 'reinvest' : x.field.split('.')[0]] ?? 'company', { field: x.field })
    const part = { owner: 'company', article: 'company', partner: 'partners', meeting: 'meetings', service: 'services' }[x.kind] ?? x.kind
    return FIX[`open_${x.kind}`] ? FIX[`open_${x.kind}`](x.line) : goTo(TAB_OF[part], { section: part, line: x.line })
  }
  const name = (x) => (x.field ? label(x.field) : x.calc ? calcName(x.calc) : [x.date && dateText(x.date, true), x.code && code(x.kind, x.code), x.name || null].filter(Boolean).join(' · ') || t('empty'))
  const row = (x, left) => h('li', {}, h('div', { class: 'row' }, linkBtn(name(x), () => go(x)), h('span', { class: 'gap' }), !left && x.n != null && h('span', { class: 'num' }, unitText(e.unit === 'percent' && !x.field && !x.calc ? 'people' : e.unit === 'percent' ? 'won' : e.unit, x.n))),
    x.who && h('div', { class: 'hint' }, code('group', x.who)), x.text && h('div', { class: 'hint num' }, x.text), x.why && h('div', { class: 'hint' }, t(`evidence.why.${x.why}`)))
  const list = (head, rows, left) => rows.length > 0 && [h('h3', {}, t(head, { n: rows.length })), h('ul', {}, rows.slice(0, 200).map((x) => row(x, left)))]
  put('side', h('div', { class: 'row' }, h('h2', {}, calcName(e.key)), h('span', { class: 'gap' }), icoBtn('x', t('close'), closeEvidence, { id: 'side-close' })),
    h('p', { class: 'big' }, unitText(e.unit, e.value)), h('p', { class: 'sum' }, e.formula),
    list('evidence.used', e.used), list('evidence.left', e.left, true),
    e.sources.length > 0 && [h('h3', {}, t('evidence.sources')), e.sources.map((s) => h('div', { class: 'from' }, h('div', { class: 'hint' }, s.name ?? t('evidence.no_material')), s.quote && h('p', { class: 'quote' }, s.quote)))])
}
