// New contracts: from files, from words, or only a name. Below, what was registered before.
const Intake = { tab: 'file', files: [], folder: 'ai', naming: 'ai', check: true, name: '', body: '', open: new Set(), more: false, sending: false }
const INTAKE_MAX = 100
/** One file to the plugin, whether it came from this window or the app put it in the plugin's folder already. */
const intakeUp = (f) => (f instanceof File ? upload(f) : call('up.path', { path: f.path, name: f.name }))

SCREENS.intake = {
  full: true,
  load(args) {
    if (args.tab) Intake.tab = args.tab
    if (args.folder) Intake.folder = args.folder
    if (args.files) intakeTake(args.files)
    for (const k of ['tab', 'folder', 'files']) delete args[k]
    if (Intake.folder !== 'ai' && !S.folders.some((f) => f.id === Intake.folder)) Intake.folder = 'ai'
    return call('imports.list')
  },
  draw(d) {
    Object.assign(Intake, { past: h('section', { class: 'intakepast' }), form: h('div', { class: 'intakeform' }), data: d })
    intakeForm()
    intakePast()
    return [h('header', { class: 'top centered' }, btn(t('common.exit'), () => back('list'), 's', { icon: 'left' }), h('h1', {}, t('intake.title')), h('span')), h('div', { class: 'body intake' }, h('section', { class: 'intaketop' }, Intake.form), Intake.past)]
  },
  shown: () => intakeWatch(),
  // Its own part is read again below; the forms stay as they are written.
  quiet: () => { takeIn(async () => { const d = await call('imports.list'); return () => { Intake.data = d; intakePast(); intakeWatch() } }).catch(console.warn); return true },
  leave: async () => { if (!Intake.body.trim() || await confirmAsk(t('common.leave'), t('common.leave_text'), t('common.leave_ok'), true)) { Intake.body = Intake.name = ''; return true } return false },
  drop: (files) => { Intake.tab = 'file'; intakeTake(files); intakeForm() },
}

function intakeForm() {
  const tab = (id) => h('button', { type: 'button', role: 'tab', 'aria-selected': String(Intake.tab === id), id: 'intake-' + id, onclick: () => { Intake.tab = id; intakeForm(); byId('intake-' + id).focus() } }, t('intake.tab_' + id))
  putIn(Intake.form, h('div', { class: 'seg wideseg', role: 'tablist' }, tab('file'), tab('write'), tab('none')), { file: intakeFiles, write: intakeWrite, none: intakeNone }[Intake.tab]())
  markPlace(placeOf())
}
const intakeSet = (name, ...inside) => h('div', { class: 'setrow' }, h('span', { class: 'strong' }, name), h('div', { class: 'setval' }, inside))
const intakeFolder = (ai) => select(ai ? Intake.folder : Intake.folder === 'ai' ? S.folders.find((f) => f.basic)?.id ?? S.folders[0]?.id : Intake.folder, [...(ai ? [['ai', t('intake.by_ai')]] : []), ...S.folders.map((f) => [f.id, f.name])], (v) => { Intake.folder = v === 'ai' ? v : Number(v) }, { id: 'intake-folder', 'aria-label': t('menu.folders') })
const intakePlace = () => (Intake.folder === 'ai' ? S.folders.find((f) => f.basic)?.id ?? S.folders[0]?.id : Intake.folder)
const intakeCheck = () => intakeSet(t('intake.check'), toggle(Intake.check, t('intake.check'), (v) => { Intake.check = v }, { id: 'intake-check' }), h('span', { class: 'tiny' }, t('intake.check_text')))

// ---------- from files ----------
function intakeFiles() {
  const ready = Intake.files.filter((f) => f.state === 'ok' && !f.skip).length, busy = Intake.files.some((f) => f.state === 'wait'), n = Intake.files.length
  const pick = async () => { const files = await pickFiles(); if (files.length) { intakeTake(files); intakeForm() } }
  const drop = h('button', { type: 'button', class: 'dropbox', id: 'intake-drop', onclick: pick, ondragenter: () => drop.classList.add('over'), ondragover: () => drop.classList.add('over'), ondragleave: () => drop.classList.remove('over') }, svg('in', 20), h('span', { class: 'strong' }, t(n ? 'intake.drop_more' : 'intake.drop')), h('span', { class: 'tiny' }, t('intake.kinds')))
  return [drop, n > 0 && h('div', { class: 'card ups' }, h('header', { class: 'row' }, h('b', { class: 'gap' }, t('intake.chosen', { n })), busy && h('span', { class: 'row1 tiny' }, spin(), t('intake.sending')), link(t('intake.clear'), () => { Intake.files = []; intakeForm() })), h('div', { class: 'uplist' }, Intake.files.map(intakeFile))),
    h('div', { class: 'card setrows' }, intakeSet(t('base.field.folder'), intakeFolder(true)), intakeSet(t('base.field.name'), select(Intake.naming, [['ai', t('intake.name_ai')], ['file', t('intake.name_file')]], (v) => { Intake.naming = v }, { id: 'intake-naming', 'aria-label': t('base.field.name') })), intakeCheck()),
    h('div', { class: 'intakego' }, btn(ready ? t('intake.go_n', { n: ready }) : t('intake.go'), intakeGo, 'main', { id: 'intake-go', disabled: !ready || busy || Intake.sending }), n > 0 && !ready && !busy && h('p', { class: 'tiny' }, t('intake.none_ready')), h('p', { class: 'tiny' }, t('common.ai_goes')))]
}
function intakeFile(f) {
  const drop = icoBtn('x', t('intake.drop_file', { name: f.name }), () => { Intake.files.splice(Intake.files.indexOf(f), 1); intakeForm() }, 's')
  return h('div', { class: 'uprow' }, f.state === 'wait' ? spin() : svg(f.state === 'bad' ? 'warn' : f.skip ? 'minus' : 'tick', 14), h('div', { class: 'gap' }, clip(f.name), f.state === 'bad' && h('p', { class: 'bad' }, errorText(f.why)), f.same && h('p', { class: 'tiny' }, t('intake.same', { name: f.same.name }))),
    f.size > 0 && h('span', { class: 'tiny num' }, size(f.size)), f.same && h('span', { class: 'seg small' }, [[true, 'skip'], [false, 'still']].map(([skip, k]) => h('button', { type: 'button', 'aria-pressed': String(f.skip === skip), onclick: () => { f.skip = skip; intakeForm() } }, t('intake.' + k)))),
    f.state === 'bad' && f.from && btn(t('common.again'), () => { f.state = 'wait'; intakeForm(); intakeSend() }, 's'), drop)
}
function intakeTake(files) {
  const room = INTAKE_MAX - Intake.files.length
  if (files.length > room) say(t('intake.too_many', { n: INTAKE_MAX }), { error: true, ms: 7000 })
  Intake.files.push(...files.slice(0, Math.max(0, room)).map((f) => ({ from: f, name: f.name, size: f.size ?? 0, state: 'wait', skip: false })))
  intakeSend()
}
/** Files go to the plugin one after another, so a bad one is known before anything is registered. */
async function intakeSend() {
  if (Intake.busy) return
  Intake.busy = true
  for (let f; (f = Intake.files.find((x) => x.state === 'wait'));) {
    try {
      const up = await intakeUp(f.from)
      Object.assign(f, { up: up.up, size: up.size ?? f.size, state: up.why ? 'bad' : 'ok', why: up.why, same: up.same, skip: !!up.same })
    } catch (e) { Object.assign(f, { state: 'bad', why: e }) }
    if (R.name === 'intake' && Intake.tab === 'file') intakeForm()
  }
  Intake.busy = false
}
async function intakeGo() {
  Intake.sending = true
  const files = Intake.files.filter((f) => f.state === 'ok').map((f) => ({ up: f.up, name: f.name, skip: f.skip }))
  const out = await act(() => call('imports.start', { files, folder: Intake.folder, naming: Intake.naming, check: Intake.check }))
  Intake.sending = false
  if (out) { Intake.files = []; Intake.open.add(out.id); say(t('intake.started')) }
  intakeForm()
  await intakeRead()
  Intake.past.scrollIntoView({ block: 'start', behavior: calm() ? 'auto' : 'smooth' })
}

// ---------- from words, or only a name ----------
function intakeWrite() {
  const ok = btn(t('common.save'), async () => { ok.disabled = true; const out = await act(() => call('contracts.write', { name: Intake.name.trim(), title: Intake.name.trim(), folder: intakePlace(), body: Intake.body, check: Intake.check })); if (out) { Intake.name = Intake.body = ''; go('detail', { id: out.id }, { swap: true }) } else check() }, 'main', { id: 'write-ok' })
  const check = () => { ok.disabled = !Intake.name.trim() || !Intake.body.trim() || Intake.body.length > 12000 }
  const out = [field(t('intake.write_title'), h('input', { id: 'write-title', value: Intake.name, maxlength: 120, oninput: (e) => { Intake.name = e.target.value; check() } })), field(t('intake.write_body'), longText(12000, { id: 'write-body', label: t('intake.write_body'), value: Intake.body, rows: 9, oninput: (v) => { Intake.body = v; check() } })),
    h('div', { class: 'card setrows' }, intakeSet(t('base.field.folder'), intakeFolder(false)), intakeCheck()), h('div', { class: 'intakego' }, ok, h('p', { class: 'tiny' }, t('common.ai_goes')))]
  check()
  return out
}
function intakeNone() {
  const add = async () => { if (!Intake.name.trim()) { say(t('error.name_empty'), { error: true, ms: 3000 }); return byId('none-name').focus() } const out = await act(() => call('contracts.add', { name: Intake.name.trim(), folder: intakePlace() })); if (out) { Intake.name = ''; go('detail', { id: out.id }, { swap: true }) } }
  return [h('p', { class: 'sub' }, t('intake.none_text')), field(t('base.field.name'), h('input', { id: 'none-name', value: Intake.name, maxlength: 120, oninput: (e) => { Intake.name = e.target.value }, onkeydown: (e) => { if (entered(e)) add() } })), h('div', { class: 'card setrows' }, intakeSet(t('base.field.folder'), intakeFolder(false))), h('div', { class: 'intakego' }, btn(t('intake.none_go'), add, 'main', { id: 'none-ok' }))]
}

// ---------- what was registered ----------
async function intakeRead() {
  const d = await act(() => call('imports.list'))
  if (!d || R.name !== 'intake') return
  Intake.data = d
  intakePast()
  intakeWatch()
}
function intakeWatch() {
  clearTimeout(Intake.timer)
  if (Intake.data.rows.some((r) => r.state === 'run')) Intake.timer = setTimeout(() => R.name === 'intake' && intakeRead(), 1500)
}
function intakePast() {
  const { rows } = Intake.data, retry = (args) => async () => { await act(() => call('imports.retry', args)); intakeRead() }
  const focus = document.activeElement?.id
  putIn(Intake.past, h('div', { class: 'pastin' }, h('header', { class: 'row' }, h('h3', { class: 'gap' }, t('intake.past')), rows.some((r) => r.fail > 0 && r.state !== 'run') && btn(t('intake.retry_all'), retry({}), 's quiet', { icon: 'refresh', id: 'retry-all' })),
    rows.length ? (Intake.more ? rows : rows.slice(0, 5)).map((r) => {
      const past = r.ok + r.fail + r.skip, open = Intake.open.has(r.id), all = r.files.length > 0
      return h('section', { class: 'card import', 'data-id': r.id }, h('button', { type: 'button', class: 'importhead', id: 'import-' + r.id, 'aria-expanded': String(open), onclick: () => { Intake.open[open ? 'delete' : 'add'](r.id); intakePast() } }, h('span', { class: 'gap' }, h('span', { class: 'tiny' }, when(r.at)), clip(r.total > 1 ? t('intake.first', { name: r.first, n: r.total }) : r.first, { class: 'strong' }), h('span', { class: 'tiny num' }, t('intake.counts', { pct: r.total ? Math.round(past / r.total * 100) : 100, ok: r.ok, fail: r.fail, skip: r.skip, total: r.total }))),
        r.state === 'run' ? h('span', { class: 'pill navy' }, spin(), t('intake.state_run')) : pill(t(r.state === 'lost' ? 'intake.state_lost' : r.fail ? 'intake.state_fail' : 'intake.state_done'), r.state === 'lost' || r.fail ? 'mid' : 'good'), h('span', { class: 'chev ico' }, svg('down', 14))),
      r.state === 'run' && h('div', { class: 'meter' }, h('i', { style: `width:${past / Math.max(1, r.total) * 100}%` })),
      open && all && h('div', { class: 'uplist' }, r.files.map((f) => h('div', { class: 'uprow', 'data-id': f.id }, f.state === 'run' ? spin() : svg(f.state === 'ok' ? 'tick' : f.state === 'fail' ? 'warn' : 'minus', 14), h('div', { class: 'gap' }, f.contract ? h('button', { type: 'button', class: 'link clip', title: f.name, onclick: () => go('detail', { id: f.contract }) }, f.name) : clip(f.name), f.why && h('p', { class: f.state === 'fail' ? 'bad' : 'tiny' }, errorText(f.why)), f.state === 'skip' && !f.why && h('p', { class: 'tiny' }, t('intake.skipped'))),
        f.state === 'fail' && btn(t('common.again'), retry({ id: r.id, file: f.id }), 's'), f.state === 'fail' && f.contract && btn(t('list.by_hand'), () => go('detail', { id: f.contract }), 's')))))
    }) : h('p', { class: 'sub' }, t('intake.past_none')), !Intake.more && rows.length > 5 && link(t('common.more'), () => { Intake.more = true; intakePast() })))
  if (focus?.startsWith('import-')) byId(focus)?.focus({ preventScroll: true })
}
