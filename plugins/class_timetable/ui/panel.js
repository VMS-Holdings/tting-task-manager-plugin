// The panel at the side: a course, one thing on the list, a semester, or the text that was read.
let P = null
let panels = 0
/** Null and '' are the same nothing, and the key `k` of a row is no value of it. */
const plain = (v) => JSON.stringify(v ?? '', (k, x) => (k === 'k' ? undefined : x ?? ''))
const same = (a, b) => plain(a) === plain(b)

/**
 * { title, body, foot, state?, submit?, dirty?, wide?, form? }. `state` is what the person types; `bad` is what the server found wrong with it.
 * `form`: { of, id, find(state of the app), stateOf(what is saved), argsOf(state), merge? }. `free` stands by itself, whichever semester is open.
 */
async function openPanel(made) {
  if (P && !(await mayLeave())) return
  // `data` is the semester it was opened in: it still counts with that one after an assistant opened another.
  P = { bad: {}, both: [], force: [], more: false, semester: S.semester?.id ?? null, data: S, ...made, k: 'panel' + ++panels, back: P ? P.back : document.activeElement }
  P.base = structuredClone(P.state)
  byId('app').inert = true
  drawPanel()
  ;(byId('panel').querySelector('[data-first]') ?? byId('close')).focus()
}
/** What happened meanwhile to what is open. */
function noteOf() {
  if (P.adrift) return t('gone.no_semester')
  if (P.gone) return t('gone.kept')
  const label = (k) => t(`${P.form.of}.${{ time: 'due_time', end_time: 'end' }[k] ?? k}`)
  return [P.other && t('semester.other', { name: brief(P.other) }), P.both.length > 0 && t('moved.form', { fields: P.both.map(label).join(', ') })].filter(Boolean).join(' ')
}
function drawPanel() {
  marked()
  if (!P) return paint('panel')
  const note = noteOf()
  paint('panel', el('div', { class: 'scrim', onclick: closePanel }), el('div', { class: 'sheet' + (P.wide ? ' wide' : ''), 'data-k': P.k, role: 'dialog', 'aria-modal': 'true', 'aria-label': P.title() },
    el('header', {}, el('h2', {}, P.title()), icoBtn('x', t('common.close'), closePanel, { id: 'close' })),
    el('form', { onsubmit: (e) => { e.preventDefault(); if (P?.submit && !P.adrift) mine('panel', P.submit) } },
      el('div', { class: 'body' }, note && el('p', { class: 'note', role: 'alert', id: 'panel-note', 'data-k': 'note' }, svg('warn'), el('span', {}, note)), P.body()), P.foot && el('footer', {}, P.foot()))))
}
const isDirty = (p) => plain(p.state) !== plain(p.base) || !!p.dirty?.()
async function mayLeave() {
  const p = P
  if (p.asking) return false
  if (!isDirty(p)) return true
  p.asking = true
  const go = await confirmAsk(t('common.leave_title'), t('common.leave_body'), t('common.leave'), true)
  p.asking = false
  return go && P === p
}
async function closePanel() { if (P && await mayLeave()) shutPanel() }
function shutPanel() {
  const back = P?.back
  P = null
  byId('app').inert = false
  drawPanel()
  ;(back?.isConnected && back !== document.body ? back : byId('tab-' + U.tab))?.focus({ preventScroll: true })
}
/** Takes one typed value, and with it what was wrong with the last one. */
function typed(name, value, redraw = false) {
  // A date still being typed is told once more as its panel goes.
  if (!P) return
  P.state[name] = value
  if (P.bad[name]) { delete P.bad[name]; redraw = true }
  if (redraw) drawPanel()
}
function showWrong(wrong) {
  P.bad = Object.fromEntries(wrong.map((w) => [w.row == null ? w.field : `${w.field}.${w.row}`, w]))
  if (wrong.some((w) => P.folded?.includes(w.field))) P.more = true
  drawPanel()
  byId('panel').querySelector('[aria-invalid]')?.focus()
}
const saveBtn = (label = t('common.save')) => el('button', { class: 'btn accent', type: 'submit', id: 'save', disabled: P.adrift }, label)
const deleteBtn = (label, onclick) => !P.gone && !P.adrift && btn(label, onclick, 'danger', { id: 'delete' })
const moreBtn = (id) => el('button', { class: 'link more', type: 'button', id, 'aria-expanded': String(P.more), onclick: () => { P.more = !P.more; drawPanel() } }, svg(P.more ? 'down' : 'right', 14), t('common.more'))
addEventListener('keydown', (e) => { if (e.key === 'Escape' && P && !composing(e)) closePanel() })

// ---------- saving a form ----------
/**
 * Of what is there already only what the person changed goes out, with the value they saw, so that what an assistant wrote meanwhile
 * is not written over. Null when it was not saved: the reason is on the screen then.
 */
async function sendForm({ create, update, wrap = (x) => x }) {
  const panel = P, { id, argsOf } = P.form
  for (let tries = 0; tries < 3; tries++) {
    const sent = structuredClone(P.state), args = argsOf(sent), was = argsOf(P.base)
    const changed = Object.keys(args).filter((k) => !same(args[k], was[k]))
    const some = (from, keys) => Object.fromEntries(keys.map((k) => [k, from[k]]))
    const fresh = !id || P.gone
    if (!fresh && !changed.length) return {}
    let r
    try {
      r = fresh ? await call(create, wrap({ ...args, semester: P.semester })) : await call(update, { id, ...some(args, changed), was: some(was, changed.filter((k) => !P.force.includes(k))) })
    } catch (e) {
      if (!String(e.message).includes('error.gone')) throw e
      await load()
      if (P === panel) { if (!P.adrift) P.gone = !!id; if (!noteOf()) throw e; tellNote() }
      return null
    }
    if (P !== panel) return r.wrong || r.moved ? null : r
    if (r.wrong) return showWrong(r.wrong), null
    if (!r.moved) {
      Object.assign(P, { base: sent, both: [], force: [] })
      return r
    }
    await load()
    if (P !== panel) return null
    // What another semester holds is not read here, so the next press is taken as knowing.
    if (P.data !== S) P.force = P.both = [...new Set([...P.force, ...r.moved])]
    if (P.gone || P.both.length) return tellNote(), null
    if (behind) return null
  }
  throw new Error('error.failed')
}
function tellNote() {
  drawPanel()
  byId('panel-note')?.scrollIntoView({ block: 'nearest' })
}

// ---------- after a reading ----------
/** What the person did not touch follows the new values, what they typed stays. */
function rebase(now) {
  const { state, base, form } = P, next = form.stateOf(now, base), both = new Set(P.both)
  for (const k of Object.keys(next)) {
    if (same(state[k], base[k])) { state[k] = structuredClone(next[k]); continue }
    if (same(next[k], base[k])) continue
    const [value, clash] = form.merge?.[k]?.(base[k], state[k], next[k]) ?? [state[k], !same(next[k], state[k])]
    state[k] = structuredClone(value)
    if (clash) both.add(k)
  }
  P.base = next
  P.both = [...both].filter((k) => !same(state[k], next[k]))
}
/** Closes a panel whose thing was taken away elsewhere, unless there is something typed in it. */
function keepPanel(told) {
  if (!P) return
  let dirty = isDirty(P)
  const f = P.form, home = S.semesters.find((s) => s.id === P.semester)
  if (!P.free && (!home || S.semester?.id !== P.semester || U.lost)) {
    if (!dirty) return shutPanel()
    if (home) P.other = home.name
    else P.adrift = true
    return
  }
  const find = (s) => f?.id ? f.find(s) : P.course ? courseIn(s, P.course) : P.draft ? [...s.drafts, ...s.past].find((d) => d.id === P.draft) : s
  const was = find(P.data), now = find(S)
  Object.assign(P, { data: S, other: null })
  // There is nothing left to prepare for.
  if (!now && P.plan) { P.plan = null; dirty = isDirty(P) }
  if (!now && !dirty) {
    if (!told.length) told.push(t('gone.closed', { name: brief(was?.name ?? was?.title ?? was?.head ?? '') }))
    return shutPanel()
  }
  if (!now) P.gone = true
  else if (f?.id) rebase(now)
  // Its course stays chosen until the person takes another one or none: emptied, it would be saved without one.
  if (P.state?.course && !courseIn(S, Number(P.state.course))) P.bad.course = { key: 'bad.course', vars: {} }
}
