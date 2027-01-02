// The findings: the worry box that chooses a check, and one card for each finding.
const STATES = ['open', 'gone', 'ignored']
const worry = h('textarea', { id: 'worry', rows: 2, maxlength: 500, oninput: () => { U.pick = null } })

function drawWorry() {
  worry.placeholder = t('worry.placeholder')
  worry.readOnly = U.choosing
  const target = U.pick && S.targets.find((x) => x.id === U.pick.target_id)
  return h('section', { class: 'card' },
    h('label', { class: 'field', for: 'worry' }, t('worry.label')), worry,
    h('div', { class: 'bar' }, h('span', { class: 'hint' }, t('worry.sent')), h('span', { class: 'gap' }),
      btn([U.choosing && spin(), t(U.choosing ? 'worry.asking' : 'worry.ask')], choose, 'accent', { id: 'choose', disabled: U.choosing })),
    target && h('div', { class: 'part', id: 'pick' },
      h('b', {}, `${target.value} · ${t('level.' + U.pick.level)}`),
      h('p', { class: 'sub' }, U.pick.by === 'rules' ? t('worry.by_rules') : U.pick.why), h('p', { class: 'sub' }, t(`level.${U.pick.level}_desc`)),
      h('div', { class: 'bar' }, btn(t('worry.start'), () => { const p = U.pick; U.pick = null; worry.value = ''; startScan(p.target_id, p.level) }, 'accent', { id: 'start-pick', disabled: scanning() }))))
}
async function choose() {
  if (U.choosing) return
  if (!S.targets.length) { say(t('worry.no_target')); U.tab = 'targets'; return draw() }
  U.choosing = true
  draw()
  try {
    U.pick = await call('route', { text: worry.value })
    if (U.pick.target_id == null) { U.pick = null; say(t('worry.no_target')); U.tab = 'targets' }
  } catch (e) { sayError(e) }
  U.choosing = false
  draw()
}

function drawFindings() {
  const of = (state) => S.findings.filter((f) => f.state === state)
  const rows = of(U.state)
  const checked = S.targets.some((x) => x.scans.some((s) => s.status === 'done'))
  return [
    drawWorry(),
    h('div', { class: 'chips' }, STATES.map((s) => btn(`${t('state.' + s)} ${comma(of(s).length)}`, () => { U.state = s; draw() }, 'small', { 'aria-pressed': String(U.state === s), 'data-state': s }))),
    rows.length ? h('div', { id: 'findings' }, rows.map(card))
      : h('section', { class: 'card' }, h('p', { class: 'empty' }, t(checked ? 'finding.none' : 'finding.never')),
        !checked && btn(t('sample.load'), () => run(() => call('sample.load')), '', { id: 'load-sample' })),
  ]
}

function card(f) {
  const open = U.open === f.id
  return h('section', { class: 'card finding', 'data-id': f.id },
    h('button', { type: 'button', 'aria-expanded': String(open), onclick: () => { U.open = open ? null : f.id; U.note = null; draw() } },
      h('span', { class: 'sev ' + f.severity }, t('severity.' + f.severity)),
      h('span', { class: 'what' }, h('b', {}, f.name), h('span', { class: 'sub' }, f.url)), svg(open ? 'up' : 'down')),
    open && opened(f))
}

function opened(f) {
  const busy = U.explaining === f.id
  const target = S.targets.find((x) => x.id === f.target_id)
  const note = h('textarea', { id: 'note', rows: 2, maxlength: 1000, 'aria-label': t('finding.note'), oninput: (e) => { U.note = e.target.value } })
  note.value = U.note ?? f.note ?? ''
  return h('div', { class: 'open' },
    h('h3', {}, t('finding.evidence')), h('p', {}, f.detail),
    h('p', { class: 'sub' }, `${t(['confirmed', 'high'].includes(f.confidence) ? 'finding.sure' : 'finding.unsure')} · BBOT ${f.module} · ${when(f.last_at)}`),
    f.advice ? [
      h('h3', {}, t('finding.meaning')), h('p', {}, f.advice.meaning),
      h('h3', {}, t('finding.steps')), h('ol', {}, f.advice.steps.map((s) => h('li', {}, s))),
      h('h3', {}, t('finding.check')), h('p', {}, f.advice.check),
    ] : h('div', { class: 'bar' }, btn([busy && spin(), t(busy ? 'finding.explaining' : 'finding.explain')], () => explain(f), 'accent', { id: 'explain', disabled: !!U.explaining }), h('span', { class: 'hint' }, t('finding.sent'))),
    h('h3', {}, t('finding.note')), note,
    h('div', { class: 'bar' }, h('span', { class: 'hint' }, t('finding.note_hint')), h('span', { class: 'gap' }),
      btn(t('finding.note_save'), () => run(async () => { await call('finding.note', { id: f.id, text: note.value }); U.note = null; say(t('finding.note_saved')) }), 'small', { id: 'save-note' })),
    h('div', { class: 'bar' },
      f.task ? h('span', { class: 'hint' }, t('finding.task_made')) : btn(t('finding.task'), () => run(async () => { await call('finding.task', { id: f.id }); say(t('finding.task_made')) }), '', { id: 'make-task' }),
      !target?.sample && btn(t('finding.rescan'), () => startScan(f.target_id, f.level), '', { disabled: scanning() }),
      h('span', { class: 'gap' }),
      f.state === 'ignored' ? btn(t('finding.reopen'), () => run(() => call('finding.state', { id: f.id, state: 'open' })), 'quiet')
        : f.state === 'open' && btn(t('finding.ignore'), () => run(() => call('finding.state', { id: f.id, state: 'ignored' })), 'quiet', { id: 'ignore' })))
}
async function explain(f) {
  U.explaining = f.id
  draw()
  try { await call('finding.explain', { id: f.id }) } catch (e) { sayError(e) }
  U.explaining = null
  await load()
}
