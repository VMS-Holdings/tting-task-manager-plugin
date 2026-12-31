// Mail templates: the list, the one being written, and beside it how it looks filled in.
const TPL = {
  /** The id of the open one, or 'new'. */
  at: null,
  /** What is written and not saved yet, by id: { name, subject, body, from, error, clash }. */
  drafts: new Map(),
  shown: null, turn: 0, field: 'body', saving: false,
}
const tplPick = (x) => ({ name: x.name, subject: x.subject, body: x.body })
const tplSaved = () => NOW.state.templates.find((x) => x.id === TPL.at)
const tplNow = () => TPL.drafts.get(TPL.at) ?? tplSaved()

SCREENS.templates = {
  async load() { await readFields() },
  draw() {
    const { templates } = NOW.state
    if (!templates.some((x) => x.id === TPL.at) && !(TPL.at === 'new' && TPL.drafts.has('new'))) TPL.at = templates[0]?.id ?? null
    const now = tplNow()
    queueMicrotask(tryTemplate)
    return h('div', { class: 'sub-screen' },
      h('header', { class: 'titlebar' }, icoBtn('back', t('c.back'), () => go(HOME.ship ? `ship/${HOME.ship}` : ''), { id: 'back' }), h('h1', {}, t('template.title')), h('span', { class: 'gap' }),
        now && h('span', { class: 'late', id: 'tpl-why' }), now && btn(t('c.save'), saveTemplate, { cls: 'main', id: 'tpl-save' })),
      now ? h('div', { class: 'tpl-scroll', style: 'min-height:0' }, h('div', { class: 'tpl' }, tplList(templates), tplEdit(now), h('section', { class: 'try', id: 'tpl-try' }, tplTried())))
        : h('div', { class: 'empty' }, h('p', {}, t('template.empty')), h('div', { class: 'acts' }, btn(t('template.new'), startNew, { icon: 'plus', cls: 'main', id: 'tpl-new' }), btn(t('template.from_mail'), openMake, { id: 'tpl-make', style: 'height:36px' }))))
  },
  keys(e) {
    if (e.key === 'Escape') go(HOME.ship ? `ship/${HOME.ship}` : '')
    if (e.key === 's' && (e.metaKey || e.ctrlKey)) { e.preventDefault(); saveTemplate() }
  },
}
const tplList = (templates) => {
  const row = (id, name, open) => h('button', { type: 'button', 'data-id': id, 'aria-current': id === TPL.at, title: name, onclick: () => { TPL.at = id; TPL.shown = null; refresh() } }, h('span', {}, name || t('template.new')), open && h('small', {}, t('status.draft')))
  return h('aside', { class: 'side', id: 'tpl-list' }, h('nav', { 'aria-label': t('template.title') }, templates.map((x) => row(x.id, (TPL.drafts.get(x.id) ?? x).name, TPL.drafts.has(x.id))), TPL.drafts.has('new') && row('new', TPL.drafts.get('new').name, true)),
    h('div', { class: 'foot' }, btn(t('template.new'), startNew, { icon: 'plus', cls: 'bare', id: 'tpl-new' }), btn(t('template.from_mail'), openMake, { icon: 'text', cls: 'bare', id: 'tpl-make' })))
}
function tplWrite(key, text) {
  const was = tplNow()
  const saved = tplSaved()
  const next = { ...tplPick(was), from: was.from ?? (saved ? tplPick(saved) : null), clash: was.clash, [key]: text }
  if (saved && !next.clash && ['name', 'subject', 'body'].every((k) => next[k] === saved[k])) TPL.drafts.delete(TPL.at)
  else TPL.drafts.set(TPL.at, next)
  tplButtons()
  if (key !== 'name') laterTry()
}
function tplEdit(now) {
  const field = (key, tag, props) => {
    const clash = now.clash?.[key]
    return [h(tag, { class: 'f', id: `tpl-${key}`, value: now[key], 'aria-invalid': key === 'name' && now.error ? true : null, oninput: (e) => tplWrite(key, e.target.value), onfocus: () => { if (key !== 'name') TPL.field = key }, spellcheck: 'false', ...props }),
      key === 'name' && now.error && h('p', { class: 'bad', role: 'alert' }, t(now.error)),
      clash != null && clashLine(`tpl-${key}-clash`, clash.length > 80 ? `${clash.slice(0, 80)}…` : clash, () => { delete now.clash[key]; now.from[key] = clash; refresh() }, () => { delete now.clash[key]; now.from[key] = clash; now[key] = clash; TYPED.field = null; refresh() })]
  }
  return h('section', { class: 'edit' },
    h('div', { class: 'fld' }, h('label', { for: 'tpl-name' }, t('template.name')), field('name', 'input', { maxlength: 60 })),
    h('div', { class: 'fld' }, h('label', { for: 'tpl-subject' }, t('template.subject')), field('subject', 'input', { maxlength: 400 })),
    h('div', { class: 'fld long' }, h('div', { class: 'lab-row' }, h('label', { for: 'tpl-body' }, t('template.body')), btn(t('template.insert'), (e) => openSlots(e.currentTarget), { id: 'tpl-insert', icon: 'plus', 'aria-haspopup': 'dialog' })), field('body', 'textarea', { maxlength: 20000 })),
    h('div', {}, btn(t('c.delete'), deleteTemplate, { icon: 'trash', cls: 'danger', id: 'tpl-delete' })))
}

// ---------- filled in ----------
let tplLater
const laterTry = () => { clearTimeout(tplLater); tplLater = setTimeout(tryTemplate, 300) }
async function tryTemplate() {
  const now = tplNow()
  if (!now || NOW.name !== 'templates') return
  const of = `${TPL.at}\n${now.subject}\n${now.body}`
  tplButtons()
  if (TPL.shown?.of === of) return
  const mine = ++TPL.turn
  try {
    const got = await call('template.try', { subject: now.subject, body: now.body, report: null })
    if (mine !== TPL.turn) return
    TPL.shown = { of, ...got }
  } catch (e) {
    if (mine !== TPL.turn) return
    TPL.shown = { of, subject: '', body: '', unknown: [], error: errorText(e) }
  }
  if (byId('tpl-try')) { put('tpl-try', tplTried()); tplButtons() }
}
/** Names nobody knows stay in braces: they are shown in red. */
const tplMarked = (text, unknown) => unknown.length ? text.split(/(\{[^{}\n]*\})/).map((x) => /^\{/.test(x) && unknown.includes(x.slice(1, -1).trim()) ? h('mark', {}, x) : x) : text
function tplTried() {
  const { shown } = TPL
  if (!shown) return [h('h2', {}, t('template.filled')), wait('')]
  if (shown.error) return [h('h2', {}, t('template.filled')), h('p', { class: 'bad' }, shown.error)]
  return [h('h2', {}, t('template.filled')), shown.unknown.length > 0 && h('p', { class: 'bad', role: 'alert' }, t('template.unknown', { names: shown.unknown.map((x) => `{${x}}`).join(', ') })),
    h('p', { class: 'subject' }, tplMarked(shown.subject, shown.unknown)), h('pre', {}, tplMarked(shown.body, shown.unknown))].filter(Boolean)
}
function tplButtons() {
  if (!byId('tpl-save')) return
  const unknown = TPL.shown?.unknown ?? []
  byId('tpl-save').disabled = TPL.saving || unknown.length > 0 || !TPL.drafts.has(TPL.at)
  put('tpl-why', unknown.length ? t('bad.template_field') : '')
  byId('tpl-why').hidden = !unknown.length
}

// ---------- writing ----------
const SLOT_NAMES = { ship: 'mail.ship', short: 'ship.short', company: 'ship.company', imo: 'ship.imo', number: 'mail.number', kind: 'home.col_kind', when: 'home.col_time', date: 'report.date', time: 'report.time', zone: 'f.offset', position: 'mail.position', speed: 'calc.speed', rpm: 'calc.rpm', slip: 'calc.slip', engine_speed: 'calc.engine_speed', files: 'mail.files', port: 'f.port_noon', dist: 'f.dist_noon', revs: 'f.revs_noon' }
/** What a slot is called on the screen. `HFO.sea_me` is a fuel and a part of its table. */
function slotName(slot) {
  const [, fuel, part] = /^(.+)\.(\w+)$/.exec(slot) ?? []
  if (fuel) return t('fuel.named', { fuel, part: part.split('_').map((p) => t(`fuel.${p}`)).join(' ') })
  const key = SLOT_NAMES[slot] ?? `f.${slot}`
  return typeof raw(key) === 'string' ? t(key) : ''
}
async function openSlots(anchor) {
  const { slots } = await readFields()
  const insert = (slot) => {
    close()
    const box = byId(`tpl-${TPL.field}`)
    box.focus()
    box.setRangeText(`{${slot}}`, box.selectionStart, box.selectionEnd, 'end')
    tplWrite(TPL.field, box.value)
  }
  const rows = (q) => slots.filter((s) => `${s} ${slotName(s)}`.toLowerCase().includes(q.trim().toLowerCase())).map((s) => h('button', { type: 'button', onclick: () => insert(s) }, h('span', {}, slotName(s)), h('code', {}, `{${s}}`)))
  const all = h('div', { class: 'all' }, rows(''))
  const find = h('input', { class: 'f', type: 'search', 'aria-label': t('template.insert'), placeholder: t('template.insert'), oninput: (e) => all.replaceChildren(...rows(e.target.value)), onkeydown: (e) => { if (e.key === 'Enter' && !e.isComposing) { e.preventDefault(); all.firstChild?.click() } } })
  const close = openPop(anchor, [find, all], { cls: 'slots', role: 'dialog', 'aria-label': t('template.insert'), onkeydown: (e) => {
    const step = { ArrowDown: 1, ArrowUp: -1 }[e.key]
    if (!step) return
    e.preventDefault()
    const buttons = [find, ...all.children]
    buttons[Math.max(0, Math.min(buttons.length - 1, buttons.indexOf(document.activeElement) + step))].focus()
  } })
  find.focus()
}
/** There is room for one new template: what is written in it and not saved goes only when the person says so. */
async function newIsFree() {
  const now = TPL.drafts.get('new')
  return !now || !['name', 'subject', 'body'].some((k) => now[k].trim()) || confirmAsk(t('template.drop_ask'), '', t('template.drop'), true)
}
const startNew = async () => { if (await newIsFree()) await newTemplate() }
function newTemplate(_, start = { name: '', subject: '', body: '' }) {
  TPL.drafts.set('new', { ...start, from: null })
  Object.assign(TPL, { at: 'new', shown: null })
  return refresh().then(() => byId('tpl-name')?.focus())
}
async function saveTemplate() {
  const { at } = TPL
  const draft = TPL.drafts.get(at)
  if (!draft || TPL.saving) return
  if (!draft.name.trim()) { draft.error = 'bad.template_name'; await refresh(); return byId('tpl-name').focus() }
  TPL.saving = true
  tplButtons()
  try {
    const { template, conflicts } = await call('template.save', { id: at === 'new' ? null : at, ...tplPick(draft), from: draft.from })
    // What was written while it was being saved stays a draft.
    const now = TPL.drafts.get(at)
    if (Object.keys(conflicts).length) now.clash = conflicts
    else {
      TPL.drafts.delete(at)
      if (now && now !== draft) TPL.drafts.set(template.id, { ...now, from: tplPick(template) })
      if (TPL.at === at) TPL.at = template.id
      say(t('ship.saved'))
    }
  } catch (e) {
    const key = /bad\.\w+/.exec(e.message)?.[0]
    if (key === 'bad.template_name') draft.error = key
    else sayError(e)
  } finally { TPL.saving = false }
  await refresh()
}
async function deleteTemplate() {
  const { at } = TPL
  const saved = tplSaved()
  if (saved) {
    if (!await confirmAsk(t('template.delete_ask', { name: saved.name }), t('template.delete_body'), t('c.delete'), true)) return
    try { await call('template.delete', { id: at }) } catch (e) { return sayError(e) }
  }
  const draft = TPL.drafts.get(at)
  TPL.drafts.delete(at)
  Object.assign(TPL, { at: null, shown: null })
  await refresh()
  if (!saved && draft && (draft.subject || draft.body)) say(t('c.delete'), { act: [t('c.undo'), async () => { if (await newIsFree()) await newTemplate(null, draft) }] })
}
/** An old mail of the company becomes a template: the server says what it read, and nothing is kept until it is saved. */
async function openMake() {
  if (!await newIsFree()) return
  const make = { text: '', job: null, error: '' }
  const stop = () => { if (make.job) call('job.cancel', { job: make.job }).catch(console.error); make.job = null }
  const run = async () => {
    if (!make.text.trim() || make.job) return
    const job = make.job = newJob()
    make.error = ''
    win.again()
    try {
      const { subject, body, by } = await call('template.make', { text: make.text, job })
      if (make.job !== job) return
      make.job = null
      win.close()
      await newTemplate(null, { name: '', subject, body })
      if (by !== 'model') say(t('template.no_model'), { ms: 8000 })
    } catch (e) {
      if (make.job !== job) return
      Object.assign(make, { job: null, error: errorText(e) })
      win.again()
    }
  }
  const win = openDialog(() => ({
    title: t('template.from_mail'),
    body: [h('p', { style: 'margin:0' }, t('template.from_hint')),
      h('textarea', { class: 'f', id: 'tpl-mail', rows: 12, 'aria-label': t('template.from_mail'), value: make.text, readOnly: !!make.job, spellcheck: 'false', oninput: (e) => { make.text = e.target.value; byId('tpl-go').disabled = !make.text.trim() } }),
      make.error && h('div', { class: 'lookline', role: 'alert' }, make.error)].filter(Boolean),
    foot: make.job ? wait(t('template.making'), () => { stop(); win.again() }) : [h('span', { style: 'flex:1;font-size:12px;color:var(--ink2)' }, t('template.sent_to_ai')), btn(t('c.cancel'), () => win.close()), btn(t('template.make'), run, { cls: 'main', id: 'tpl-go', disabled: !make.text.trim() })],
  }), { onclose: stop })
}
