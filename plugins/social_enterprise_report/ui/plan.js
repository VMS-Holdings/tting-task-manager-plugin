// Drafts of every text and a second look at it, and the plan of the year.

// ---------- drafts ----------
/** Drafts by report and text: `wait` while one is written, then `ready` with what came. They live on when the box is closed. */
const DRAFTS = {}
/** Texts that are being looked at again. */
const LOOKING = new Set()
const draftKey = (key) => `${U.id}:${key}`
/** A reinvestment is told in a line of the list, not in a field. */
const OF_LINE = 'reinvest.what'
const draftName = (key) => (key === OF_LINE ? t('draft.reinvest') : label(key))
/** The line a draft of `reinvest.what` was begun for. Null when it is gone. */
const lineOf = (D) => bookOf(D).lines.reinvest.find((l) => l.id === D.line) ?? null
const saidNow = (D) => bookOf(D).fields[D.key]?.v ?? null
const textNow = (D) => (D.key === OF_LINE ? lineOf(D)?.data.what : saidNow(D)) ?? ''

/** The buttons for a draft and a second look at the text of `key`. */
function draftActs(key) {
  const D = DRAFTS[draftKey(key)]
  const looking = LOOKING.has(draftKey(key))
  if (key === OF_LINE && !R.lines.reinvest.length) return []
  return [
    btn(D?.phase === 'wait' ? [spin(), t('draft.writing')] : [icon('spark'), t(D ? 'draft.see' : 'draft.write')], () => openDraft(key), 'draft', { 'data-key': key, 'aria-label': `${draftName(key)}: ${t(D?.phase === 'wait' ? 'draft.writing' : D ? 'draft.see' : 'draft.write')}` }),
    key !== OF_LINE && val(key) && btn(looking ? [spin(), t('draft.looking')] : t('draft.look'), () => lookAgain(key), 'quiet review', { 'data-key': key, disabled: looking, 'aria-label': `${draftName(key)}: ${t(looking ? 'draft.looking' : 'draft.look')}` }),
  ].filter(Boolean)
}
/** Writes apart from the press: the screen goes on, and a draft that was stopped is dropped when it comes. */
async function writeDraft(D, ai) {
  const run = (D.run = (D.run ?? 0) + 1)
  Object.assign(D, { phase: 'wait', ai, err: '', clashed: false })
  if (BOX?.draft === D) redrawBox()
  draw()
  try {
    // What was typed a moment ago goes in too.
    await queue
    const out = await call('draft', { id: D.id, key: D.key, line: D.line, ai })
    if (D.run !== run) return
    Object.assign(D, { phase: 'ready', ...out })
  } catch (e) {
    if (D.run !== run) return
    Object.assign(D, { phase: D.text ? 'ready' : 'failed', err: errorText(e) })
  }
  if (BOX?.draft === D) { redrawBox(); byId('draft-text')?.focus() }
  if (U.id !== D.id || !R) return
  draw()
  if (BOX?.draft !== D) say(D.phase === 'failed' ? D.err : t('draft.came', { name: draftName(D.key) }), { act: [t('draft.see'), () => openDraft(D.key)] })
}
function stopDraft(D) {
  D.run++
  if (D.text) D.phase = 'ready'
  else delete DRAFTS[`${D.id}:${D.key}`]
  if (BOX?.draft === D && !D.text) closeBox(true)
  else redrawBox()
  draw()
}
async function useDraft(D) {
  if (D.busy || !D.text.trim()) return
  const text = D.text.trim()
  if (D.key === OF_LINE && !lineOf(D)) { D.err = t('clash.gone'); return redrawBox() }
  Object.assign(D, { busy: true, err: '', clashed: false })
  redrawBox()
  try {
    const line = D.key === OF_LINE ? lineOf(D) : null
    const was = D.was
    const out = await change(() => (D.key === OF_LINE
      ? call('line.set', { line: line.id, rev: line.rev, data: { ...line.data, what: text.replace(/\s+/g, ' ') } })
      : call('draft.accept', { id: D.id, key: D.key, was, text, unknown: D.unknown.filter((s) => text.includes(s)) })), { quiet: true, id: D.id })
    if ('clash' in out || out.gone) D.clashed = true
    else {
      delete DRAFTS[`${D.id}:${D.key}`]
      if (BOX?.draft === D) await closeBox(true)
      await queue
      const field = document.querySelector(line ? `#main [data-id="${line.id}"] input` : `[data-key="${CSS.escape(D.key)}"]:is(textarea, input)`)
      field?.focus()
      return
    }
  } catch (e) { D.err = errorText(e) } finally { D.busy = false }
  await queue
  D.was = saidNow(D)
  if (BOX?.draft === D) redrawBox()
}
function openDraft(key) {
  const at = draftKey(key)
  let D = DRAFTS[at]
  const isNew = !D || (key === OF_LINE && !lineOf(D))
  // The first line that says nothing yet. It is the same one when the draft comes, whatever was written meanwhile.
  const first = key === OF_LINE ? R.lines.reinvest.find((l) => !l.data.what) ?? R.lines.reinvest[0] : null
  if (isNew && D) D.run++
  if (isNew) D = DRAFTS[at] = { id: U.id, book: R, key, line: first?.id ?? null, phase: 'wait', text: '', unknown: [] }
  D.was = saidNow(D)
  const unsaid = () => {
    const left = D.unknown.filter((s) => D.text.includes(s))
    return left.length ? [h('h3', {}, state('look', t('draft.unknown', { n: left.length }))), h('ul', {}, left.map((s) => h('li', {}, s)))] : []
  }
  const wait = () => h('div', { class: 'wait' }, h('span', { class: 'spin', style: 'width:22px;height:22px' }), h('p', { role: 'status' }, t('draft.wait')), h('p', { class: 'hint' }, t('draft.sent')),
    h('div', { class: 'row wrap' }, btn(t('draft.stop'), () => stopDraft(D), '', { id: 'draft-stop' }), D.ai && btn(t('draft.frame'), () => writeDraft(D, false), 'quiet', { id: 'draft-frame' })))
  const ready = () => [
    D.by === 'rules' && h('p', { class: 'note' }, t(D.why === 'late' ? 'draft.late' : D.why ? 'draft.no_ai' : 'draft.by_rules')),
    h('textarea', { id: 'draft-text', 'aria-label': t('draft.new'), value: D.text, maxlength: key === OF_LINE ? 300 : 4000, oninput: (e) => { D.text = e.target.value; byId('draft-unknown').replaceChildren(...unsaid()); byId('draft-use').disabled = !D.text.trim() } }),
    h('div', { class: 'unsaid', id: 'draft-unknown' }, unsaid()),
  ]
  openBox({
    title: t('draft.title', { name: draftName(key) }), big: true, draft: D, live: true,
    body: () => {
      const text = textNow(D)
      const line = key === OF_LINE && lineOf(D)
      const lines = key === OF_LINE ? bookOf(D).lines.reinvest : []
      return h('div', { class: 'draft-pair' },
        h('div', {}, h('h3', {}, t('draft.now')),
          key === OF_LINE && !line && h('p', { class: 'wrong', role: 'alert' }, t('clash.gone')),
          lines.length > 0 && h('select', { 'aria-label': t('draft.which'), onchange: (e) => { D.line = Number(e.target.value); writeDraft(D, D.ai) } }, !line && h('option', { value: '', disabled: true, selected: true }, t('pick')), lines.map((l) => h('option', { value: String(l.id), selected: l.id === line?.id }, [code('reinvest', l.data.kind), l.data.amount != null && t('unit.won', { n: won(l.data.amount) })].filter(Boolean).join(' · ')))),
          h('div', { class: 'source', tabindex: '0' }, text || h('span', { class: 'hint' }, t('draft.nothing')))),
        h('div', {}, h('div', { class: 'row' }, h('h3', {}, t('draft.new')), h('span', { class: 'gap' }), D.phase === 'ready' && h('span', { class: 'hint' }, t(D.by === 'model' ? 'draft.by_ai' : 'draft.frame_name'))),
          D.clashed && h('p', { class: 'clash', role: 'alert' }, t('draft.clashed')), D.err && h('p', { class: 'wrong', role: 'alert' }, D.err),
          D.phase === 'wait' ? wait() : D.phase === 'ready' ? ready() : h('div', { class: 'wait' }, btn(t('error.retry'), () => writeDraft(D, true)))))
    },
    foot: () => [D.phase !== 'wait' && [btn([icon('spark'), t('draft.again')], () => writeDraft(D, true), 'quiet', { id: 'draft-again' }), D.by !== 'rules' && btn(t('draft.frame'), () => writeDraft(D, false), 'quiet', { id: 'draft-frame' })],
      h('span', { class: 'gap' }), btn(D.busy ? [spin(), t('saved.now')] : t('draft.use'), () => useDraft(D), 'go', { id: 'draft-use', disabled: D.phase !== 'ready' || D.busy || !D.text.trim() || (key === OF_LINE && !lineOf(D)) })],
  })
  if (isNew) writeDraft(D, true)
}
/** What a second look finds goes to what is still to be looked at. */
async function lookAgain(key) {
  const at = draftKey(key)
  if (LOOKING.has(at)) return
  const id = U.id
  LOOKING.add(at)
  draw()
  try {
    await queue
    const { by, n } = await call('review', { id, key })
    if (U.id !== id) return
    const found = n ? t('draft.found', { n }) : t('draft.found_none')
    say(by === 'rules' ? `${t('draft.numbers_only')} ${found}` : found, n ? { act: [t('foot.checks'), () => goTo('check')] } : {})
  } catch (e) { if (U.id === id) sayError(e) } finally {
    LOOKING.delete(at)
    await refresh()
    if (R) draw()
  }
}

// ---------- the plan ----------
const PLAN = ['mission', 'problem', 'work', 'strategy', 'reinvest', 'etc']
const PL = { at: 'mission' }
function openPlan(key = `plan.${PL.at}`) {
  const part = key.split('.')[1]
  if (PLAN.includes(part)) PL.at = part
  return goTo('plan', { field: key })
}
TABS.plan = () => {
  const key = `plan.${PL.at}`
  const money = (k) => calcBtn(k, R.calc[k] == null ? NONE : t('unit.won', { n: won(R.calc[k]) }))
  return h('div', { class: 'plan', id: 'sec-plan', tabindex: '-1' },
    h('nav', { class: 'plan-list', 'aria-label': t('sections.plan') }, PLAN.map((p) => {
      const full = !!val(`plan.${p}`)
      return h('button', { type: 'button', id: `plan-${p}`, 'aria-current': PL.at === p ? 'true' : null, onclick: () => { PL.at = p; draw(); byId(`plan-${p}`).focus() } },
        h('span', { class: 't' }, label(`plan.${p}`)), full ? h('span', { class: 'state full', title: t('state.full') }, icon('check', 14, 2.6), h('span', { class: 'sr' }, t('state.full'))) : h('span', { class: 'hint' }, t('empty')))
    })),
    h('div', { class: 'plan-text' }, h('header', {}, h('h2', {}, label(key)), h('span', { class: 'gap' }), draftActs(key)),
      PL.at === 'reinvest' && h('div', { class: 'profit-sums' }, h('div', {}, h('span', {}, t('work.profit_of', { year: String(R.head.year) })), money('plan.profit')), h('div', {}, h('span', {}, t('work.two_thirds')), money('plan.base'))),
      fieldBox(key, { type: 'long', name: t(`pl.about.${PL.at}`) })),
    h('div', { class: 'plan-memo' }, fieldBox('plan.memo', { type: 'long', placeholder: t('pl.memo_like'), after: h('div', { class: 'row wrap' }, h('span', { class: 'hint' }, t('pl.memo_use')), linkBtn(t('materials.open'), () => openMaterials({ type: 'plan' }))) })))
}
FIX.plan = (k) => openPlan(k.field)
FIX.texts = (k) => {
  if (k.field.startsWith('plan.')) return openPlan(k.field)
  const part = k.field.split('.')[0]
  return goTo(TAB_OF[part], { section: part, field: k.field })
}
