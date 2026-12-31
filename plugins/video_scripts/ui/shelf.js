// The list of scripts, voices, who watches, templates and the channel, and the choices other screens share.

// ---------- choices ----------
const NONE = ''
/** `extra.none`: the empty choice is offered too, and stands for null. It always is while the value is null. */
const withNone = (value, none, options) => (none || value == null ? [[NONE, t('common.none')], ...options] : options)
function templatePick(value, onchange, { none = false, ...extra } = {}) {
  const text = (x) => [x.id, x.short && !x.own ? `${t('desk.short')}: ${x.name}` : x.name]
  const own = S.templates.filter((x) => x.own)
  return pick(t('desk.template'), value ?? NONE, [
    ...withNone(value, none, []),
    { label: t('templates.built_in'), options: S.templates.filter((x) => !x.own).map(text) },
    ...(own.length ? [{ label: t('templates.own'), options: own.map(text) }] : []),
  ], (v) => onchange(v === NONE ? null : v), extra)
}
const languagePick = (value, onchange, { none = false, ...extra } = {}) =>
  pick(t('desk.language'), value ?? NONE, withNone(value, none, S.languages.map((l) => [l, t(`language.${l}`)])), (v) => onchange(v === NONE ? null : v), extra)
const isShort = (template) => !!S.templates.find((x) => x.id === template)?.short
const LENGTH = { min: 15, max: 7200, open: '' }
/** The lengths of the server and one's own in minutes and seconds. `onchange` gets seconds, or null for none. */
function lengthPick(value, short, onchange, { none = false, ...extra } = {}) {
  const list = S.lengths[short ? 'short' : 'long']
  const listed = list.some((l) => l.seconds === value)
  const key = `${placeOf(R)} ${extra.id ?? ''}`
  const own = !short && ((value != null && !listed) || LENGTH.open === key)
  const box = h('div', { class: 'length', 'data-id': extra.id ?? 'length' })
  const draw = (open, focus) => {
    const options = [...withNone(value, none, []), ...list.map((l) => [l.seconds, l.time])]
    if (short && value != null && !listed) options.push([value, clockWords(value)])
    if (!short) options.push(['own', t('desk.custom_length')])
    const select = pick(t('desk.length'), open ? 'own' : value ?? NONE, options, (v) => {
      LENGTH.open = v === 'own' ? key : ''
      if (v === 'own') return draw(true, true)
      draw(false)
      onchange(v === NONE ? null : Number(v))
    }, extra)
    box.replaceChildren(select)
    if (!open) return
    const wrong = h('p', { class: 'bad', role: 'alert', hidden: true }, t('error.length'))
    const part = (name, n, max) => h('input', { type: 'number', inputmode: 'numeric', min: 0, max, value: n, 'aria-label': t(`desk.${name}`), onchange: taken })
    const m = part('minutes', Math.floor((value ?? 480) / 60), 120), s = part('seconds', (value ?? 480) % 60, 59)
    function taken() {
      const all = Math.round(Number(m.value) * 60 + Number(s.value))
      wrong.hidden = all >= LENGTH.min && all <= LENGTH.max && Number(m.value) >= 0 && Number(s.value) >= 0
      if (wrong.hidden && all !== value) onchange(all)
    }
    box.append(h('div', { class: 'hms' }, m, h('span', {}, t('desk.minutes')), s, h('span', {}, t('desk.seconds'))), wrong)
    if (focus) m.select()
  }
  draw(own)
  return box
}
const clockWords = (n) => (n >= 60 ? t(n % 60 ? 'time.ms' : 'time.m', { m: Math.floor(n / 60), s: n % 60 }) : t('time.s', { s: n }))

// ---------- new ones ----------
const mayLeave = async () => !PAGES[R.page]?.leave || (await PAGES[R.page].leave())
/** A dialog with fields and one button. `work` gives the place to go to afterwards. */
function askFor(title, fields, submit, work, { id, ready = () => true, cls = 'dialog' } = {}) {
  let busy = false
  const press = async () => {
    if (busy || !ready()) return
    busy = true
    layer.draw()
    try {
      if (!(await mayLeave())) return
      const at = await work()
      S = await call('state')
      await layer.close(true)
      if (at) await go(at)
      else await show()
    } catch (e) { sayError(e) } finally { busy = false; if (LAYERS.includes(layer)) layer.draw() }
  }
  const layer = open((l) => [
    dialogTop(l, title),
    h('form', { class: 'askform', onsubmit: (e) => { e.preventDefault(); press() } }, fields(paint),
      h('div', { class: 'go' }, h('span', { class: 'gap' }), h('button', { class: 'btn main big', type: 'submit', id, disabled: busy || !ready() }, busy && spin(), h('span', {}, submit)))),
  ], { label: title, cls })
  function paint() { layer.box.querySelector('[type=submit]').disabled = busy || !ready() }
  return layer
}
async function addScript(title) {
  const { id } = await call('script.add', { channel: S.channel?.id ?? null, idea: null, title: title.trim(), template: null, length: null, language: null })
  return `scripts/${id}`
}
function newScript() {
  let title = ''
  askFor(t('scripts.new_title'), (paint) => field(t('scripts.title_field'), h('input', { id: 'new-title', autofocus: true, maxlength: 255, value: title, oninput: (e) => { title = e.target.value; paint() } })),
    t('scripts.write'), () => addScript(title), { id: 'new-go', ready: () => title.trim() !== '' })
}
function newChannel() {
  const c = { name: '', about: '', url: '', face: false }
  askFor(t('channel.new_title'), (paint) => [
    field(t('channel.name'), h('input', { id: 'channel-new-name', autofocus: true, maxlength: 100, value: c.name, oninput: (e) => { c.name = e.target.value; paint() } })),
    field(t('channel.about'), h('textarea', { rows: 3, maxlength: 2000, value: c.about, placeholder: t('channel.about_hint'), oninput: (e) => { c.about = e.target.value } })),
    field(t('channel.url'), h('input', { value: c.url, inputmode: 'url', oninput: (e) => { c.url = e.target.value } })),
    onOff(t('channel.face'), c.face, (e) => { c.face = !c.face; e.currentTarget.setAttribute('aria-checked', c.face) }),
  ], t('common.add'), async () => {
    await call('channel.add', { ...c, name: c.name.trim() })
    say(t('channel.added'))
    return 'ideas'
  }, { id: 'channel-new-go', ready: () => c.name.trim() !== '' })
}

// ---------- what the pages share ----------
const topLine = (title, ...right) => h('div', { class: 'top' }, menuButton(), h('h1', { class: 'gap' }, title), right)
const painted = (name, ...body) => drawAround(() => {
  put('place', h('div', { class: `page ${name}` }, body))
  for (const x of byId('place').querySelectorAll('textarea.grow')) grow(x)
})
function grow(x) {
  x.style.height = 'auto'
  x.style.height = `${x.scrollHeight + 2}px`
}
addEventListener('resize', () => { for (const x of document.querySelectorAll('textarea.grow')) grow(x) })
const onPage = (name) => R.page === name && !byId('app').hidden

/** A keeper that writes only when the person presses the button: `k.save()`. */
function holder(method, row, options = {}) {
  const k = keeper(method, row, options)
  const flush = k.flush, settle = k.settle
  k.save = async () => { k.flush = flush; try { return await flush() } finally { k.flush = async () => true } }
  k.flush = async () => true
  k.settle = async (name, whose) => { await settle(name, whose); return whose === 'mine' ? k.save() : true }
  k.marks = new Set()
  return k
}
/** Puts what a model wrote into the fields and marks what became different. */
function fillIn(k, values) {
  for (const [name, value] of Object.entries(values)) {
    if (!value || value === (k.value(name) ?? '')) continue
    k.set(name, value)
    k.marks.add(name)
  }
}
/** A labelled text of a keeper, with the mark of the model and the question about a change from elsewhere. */
function kept(k, name, label, { rows = 1, max = 1000, one = false, redraw, typed = () => {}, ...extra } = {}) {
  const oninput = (e) => { k.set(name, e.target.value); if (!one) grow(e.target); typed(e) }
  const input = one ? h('input', { maxlength: max, value: k.value(name) ?? '', oninput, 'data-id': name, ...extra })
    : h('textarea', { class: 'grow', rows, maxlength: max, value: k.value(name) ?? '', oninput, 'data-id': name, ...extra })
  return h('div', { class: 'kept' }, h('label', { class: 'field' }, h('span', {}, label, k.marks?.has(name) && [' ', h('em', { class: 'fresh-mark' }, t('voices.new_value'))]), input), clashOf(k, name, redraw))
}
const askLeave = (body) => confirmAsk(t('voices.leave_title'), body, t('voices.leave'), true)
const goneNote = (at) => h('div', { class: 'note err', role: 'alert' }, svg('triangle-alert'), h('span', {}, t('clash.deleted')), btn(t('idea.to_list'), at, 'small'))

// ---------- the scripts ----------
const SL = { q: '', rows: null, total: 0, more: false, turn: 0, timer: null, channel: null, busy: false }
const SCRIPTS_PART = 60
/** As many rows as were on the screen, a part at a time. */
async function readScripts(want) {
  const got = { rows: [], total: 0, more: true }
  while (got.more && got.rows.length < want) {
    const r = await call('scripts.list', { channel: S.channel?.id ?? null, q: SL.q, limit: SCRIPTS_PART, offset: got.rows.length })
    got.rows.push(...r.rows)
    Object.assign(got, { total: r.total, more: r.more && r.rows.length > 0 })
  }
  return got
}
async function findScripts(want = SCRIPTS_PART) {
  const mine = ++SL.turn
  SL.busy = true
  try {
    const got = await readScripts(want)
    if (mine !== SL.turn) return
    Object.assign(SL, got, { busy: false })
  } catch (e) { if (mine === SL.turn) { SL.busy = false; sayError(e) } }
  if (onPage('scripts')) drawAround(drawScriptRows)
}
PAGES.scripts = {
  async load() {
    if (SL.channel !== S.channel?.id) Object.assign(SL, { channel: S.channel?.id, q: '', rows: null })
    const mine = ++SL.turn
    const got = await readScripts(Math.max(SCRIPTS_PART, SL.rows?.length ?? 0))
    if (mine === SL.turn) Object.assign(SL, got, { busy: false })
    return drawScripts
  },
}
function drawScripts() {
  if (!SL.rows.length && !SL.q) return painted('scripts', sampleBand(), topLine(t('scripts.title')), noScripts())
  painted('scripts', sampleBand(), topLine(t('scripts.title')),
    h('div', { class: 'tools' }, h('div', { class: 'find' }, svg('search'), h('input', { type: 'search', id: 'find-script', 'aria-label': t('scripts.find'), placeholder: t('scripts.find'), value: SL.q, oninput: (e) => { SL.q = e.target.value; clearTimeout(SL.timer); SL.timer = setTimeout(findScripts, 200) } }))),
    h('div', { id: 'script-rows' }))
  drawScriptRows()
}
function drawScriptRows() {
  if (!byId('script-rows')) return
  if (!SL.rows.length) return put('script-rows', h('p', { class: 'soft nothing', role: 'status' }, t('scripts.no_match')))
  put('script-rows',
    byDay(SL.rows).map(([title, rows]) => h('section', { class: 'days' }, h('h2', {}, title), h('ul', {}, rows.map(scriptRow)))),
    SL.more && btn(t('common.show_more', { n: SL.total - SL.rows.length }), () => findScripts(SL.rows.length + SCRIPTS_PART), 'more', { busy: SL.busy, id: 'scripts-more' }))
}
const STAGES = ['plan', 'outline', 'script']
function stageOf(s) {
  const j = s.job
  if (j?.state === 'waiting') return h('span', { class: 'stage runs' }, svg('clock', 14), t('scripts.stage_waiting'))
  if (j && ['stopped', 'failed'].includes(j.state)) return h('span', { class: 'stage halted' }, svg('triangle-alert', 14), t('scripts.stage_stopped'))
  if (j && j.state !== 'done') return h('span', { class: 'stage runs' }, spin(), t('scripts.stage_writing', { n: j.percent }))
  const n = STAGES.indexOf(s.stage)
  return h('span', { class: 'stage' }, h('span', { class: 'pips', 'aria-hidden': 'true' }, STAGES.map((_, i) => h('i', { class: i <= n ? 'on' : '' }))), t(`scripts.stage_${s.stage}`))
}
const thinBar = (part) => h('span', { class: 'meter', 'aria-hidden': 'true' }, h('i', { style: `width:${Math.round(Math.min(1, Math.max(0, part)) * 100)}%` }))
const whenOf = (ms) => (dayGroup(ms) === t('day.today') || dayGroup(ms) === t('day.yesterday') ? new Intl.DateTimeFormat(lang, { hour: 'numeric', minute: '2-digit' }).format(ms) : day(ms))
function scriptRow(s) {
  const written = s.stage === 'script', stage = stageOf(s)
  const length = written ? t('scripts.length', { now: s.measure.time, target: s.target.time }) : t('count.target', { time: s.target.time })
  return h('li', { class: 'script', 'data-id': s.id },
    h('button', { class: 'open', type: 'button', 'aria-label': [s.title, stage.textContent, length, whenOf(s.updated)].join(', '), onclick: () => go(`scripts/${s.id}`) },
      h('b', { class: 'cut2' }, s.title),
      stage,
      h('span', { class: 'lasts' }, h('span', {}, length), written && thinBar(s.measure.seconds / s.target.seconds)),
      h('time', { class: 'hint' }, whenOf(s.updated))),
    icoBtn('ellipsis', t('scripts.menu', { title: s.title }), (e) => menuAt(e.currentTarget, [
      [t('scripts.rename'), () => renameScript(s), { icon: 'pencil' }],
      [t('common.delete'), () => dropScript(s), { icon: 'trash-2', danger: true }],
    ])))
}
function renameScript(s) {
  const k = holder('script.save', { id: s.id, rev: s.rev, title: s.title })
  let busy = false
  const ready = () => !!k.value('title').trim() && !busy
  const save = async () => {
    if (!ready()) return
    busy = true
    layer.draw()
    k.set('title', k.value('title').trim())
    const done = await k.save()
    busy = false
    if (done && !k.dirty()) { await layer.close(true); return reread().catch(sayError) }
    layer.draw()
  }
  const layer = open((l) => [dialogTop(l, t('scripts.rename')), h('form', { class: 'askform', onsubmit: (e) => { e.preventDefault(); save() } },
    kept(k, 'title', t('scripts.title_field'), { one: true, max: 255, id: 'rename-title', autofocus: true, redraw: () => (k.dirty() ? l.draw() : l.close(true).then(reread).catch(sayError)), typed: () => { l.box.querySelector('[type=submit]').disabled = !ready() } }),
    h('div', { class: 'go' }, h('button', { class: 'btn main big', type: 'submit', id: 'rename-go', disabled: !ready() }, busy && spin(), h('span', {}, t('common.save')))))], { label: t('scripts.rename') })
  layer.box.querySelector('input').select()
}
async function dropScript(s) {
  if (await confirmAsk(t('scripts.delete_title'), t('scripts.delete_body', { title: s.title, n: s.versions }), t('common.delete'), true)) run(async () => { await call('script.delete', { id: s.id }); say(t('scripts.deleted')) })
}
const PAPERS = '<svg width="150" height="112" viewBox="0 0 150 112" fill="none"><rect x="24" y="20" width="70" height="84" rx="8" fill="var(--tertiary)" stroke="var(--line)" stroke-width="2" transform="rotate(-7 59 62)"/><rect x="48" y="12" width="74" height="92" rx="8" fill="var(--panel)" stroke="var(--line)" stroke-width="2"/><path d="M60 30h28" stroke="var(--made-bar)" stroke-width="5" stroke-linecap="round"/><path d="M60 44h50M60 56h44M60 68h50M60 80h26" stroke="var(--away-bar)" stroke-width="4" stroke-linecap="round"/><path d="m104 96 4-13 20-20a5 5 0 0 1 8 8l-20 20Z" fill="var(--keep-soft)" stroke="var(--keep-bar)" stroke-width="3" stroke-linejoin="round"/></svg>'
function noScripts() {
  const title = h('input', { id: 'first-title', 'aria-label': t('scripts.title_field'), placeholder: t('scripts.title_field'), maxlength: 255, oninput: () => { start.disabled = !title.value.trim() } })
  const start = h('button', { class: 'btn main big', type: 'submit', id: 'first-add', disabled: true }, t('scripts.write'))
  return h('form', { class: 'start', onsubmit: async (e) => {
    e.preventDefault()
    if (!title.value.trim() || start.disabled) return
    start.disabled = true
    try {
      const at = await addScript(title.value)
      S = await call('state')
      await go(at)
    } catch (x) { sayError(x); start.disabled = false }
  } }, art(PAPERS), h('h2', {}, t('scripts.empty_title')), h('p', { class: 'soft' }, t('scripts.empty_hint')), h('div', { class: 'row' }, title, start))
}

// ---------- voices ----------
const TRAITS = {
  who: [['about', 'wide'], ['age'], ['job'], ['temper'], ['expert']],
  sound: [['rhythm'], ['energy'], ['stress']],
  shape: [['opening'], ['bridges'], ['call'], ['figures'], ['humor']],
  words: [['level'], ['sentences'], ['avoid'], ['phrases']],
  rules: [['dos'], ['donts'], ['example', 'wide']],
}
const TRAIT_KEYS = Object.values(TRAITS).flat().map(([k]) => k)
const TABS = [['preview', 'play'], ['simple', 'wand-sparkles'], ['detail', 'settings-2']]
/** `held`: what is typed for each voice, so that it outlives a look at another place. `new` is the one that has no id yet. */
const VO = { rows: [], starters: [], fresh: false, tab: 'preview', held: new Map(), said: new Map(), sample: new Map(), busy: new Map(), channel: null }
const flat = ({ traits, ...row }) => ({ ...Object.fromEntries(TRAIT_KEYS.map((n) => [`traits.${n}`, traits?.[n] ?? ''])), ...row })
const traitsOf = (k) => Object.fromEntries(TRAIT_KEYS.map((n) => [n, k.value(`traits.${n}`)]).filter(([, v]) => v))
function voiceHeld(row) {
  const id = row.id ?? 'new'
  if (!VO.held.has(id)) {
    const k = holder('voice.save', flat(row), { saved: () => { k.row = flat(k.row) } })
    VO.held.set(id, k)
  }
  return VO.held.get(id)
}
const voiceNow = () => (VO.fresh || !VO.rows.length ? null : VO.rows.find((v) => v.id === R.id) ?? (R.id == null ? VO.rows.find((v) => v.is_default) ?? VO.rows[0] : VO.gone?.id === R.id ? VO.gone : null))
const voiceKeeper = () => { const row = voiceNow(); return voiceHeld(row ?? { id: null, rev: 0, name: '', writings: [], traits: {} }) }
const voiceSay = (k) => VO.said.get(k) ?? ''
const voiceDirty = (k) => k.dirty() || (k.row.id == null && !!voiceSay(k))
PAGES.voices = {
  async load(r) {
    if (VO.channel !== S.channel?.id) Object.assign(VO, { channel: S.channel?.id, fresh: false, held: new Map(), said: new Map(), sample: new Map(), busy: new Map(), rows: [], gone: null })
    if (r.id != null) VO.fresh = false
    const got = await call('voices.list', { channel: S.channel?.id ?? null })
    return () => {
      const had = VO.rows.find((v) => v.id === R.id) ?? VO.gone
      Object.assign(VO, { rows: got.rows, starters: got.starters })
      VO.gone = had && R.id === had.id && !got.rows.some((v) => v.id === had.id) ? had : null
      for (const row of got.rows) if (VO.held.has(row.id)) VO.held.get(row.id).take(flat(row))
      if (R.id != null && !voiceNow()) R = { ...R, id: null }
      drawVoices()
    }
  },
  leave: leaveVoice,
}
async function leaveVoice() {
  const k = voiceKeeper()
  if (!voiceDirty(k)) { VO.fresh = false; return true }
  if (!(await askLeave(t('voices.leave_body')))) return false
  dropVoice(k)
  VO.fresh = false
  return true
}
function dropVoice(k) {
  for (const [id, x] of VO.held) if (x === k) VO.held.delete(id)
  VO.said.delete(k)
}
async function toVoice(id) {
  if (!(await leaveVoice())) return
  if (id === 'new') { VO.fresh = true; VO.tab = 'simple'; await go({ page: 'voices', id: null, side: null }); byId('voice-say')?.focus() } else await go(id == null ? 'voices' : `voices/${id}`)
}
async function voiceWork(k, name, work) {
  if (VO.busy.get(k)) return
  VO.busy.set(k, name)
  if (onPage('voices')) drawVoices()
  try { await work() } catch (e) { sayError(e) } finally {
    VO.busy.delete(k)
    if (onPage('voices')) drawVoices()
  }
}
const learnVoice = (k) => voiceWork(k, 'draft', async () => {
  const got = await call('voice.draft', { channel: S.channel?.id ?? null, say: voiceSay(k), writings: k.value('writings').filter((x) => x.trim()), traits: k.row.id == null && !Object.keys(traitsOf(k)).length ? null : traitsOf(k) })
  fillIn(k, Object.fromEntries(Object.entries(got.traits).map(([n, v]) => [`traits.${n}`, v])))
  VO.said.delete(k)
  if (k.row.id == null && !k.value('name').trim()) k.set('name', t('voices.new'))
  if (voiceKeeper() === k) VO.tab = 'detail'
})
const tryVoice = (k) => voiceWork(k, 'preview', async () => { VO.sample.set(k, (await call('voice.preview', { channel: S.channel?.id ?? null, traits: traitsOf(k), writings: k.value('writings').filter((x) => x.trim()) })).text) })
const saveVoice = (k) => {
  if (!k.value('name').trim()) { sayError('error.nothing'); return byId('voice-name')?.focus() }
  return voiceWork(k, 'save', async () => {
    const writings = k.value('writings').filter((x) => x.trim())
    if (k.row.id == null) {
      const { id } = await call('voice.add', { channel: S.channel?.id ?? null, name: k.value('name').trim(), traits: traitsOf(k), writings })
      dropVoice(k)
      VO.fresh = false
      R = { page: 'voices', id, side: null }
      VO.tab = 'preview'
    } else {
      k.set('writings', writings)
      if (!(await k.save()) || Object.keys(k.clashes).length) return
      k.marks.clear()
    }
    say(t('common.saved'))
    await reread()
  })
}
const useStarter = (s) => run(async () => {
  const { id } = await call('voice.add', { channel: S.channel?.id ?? null, name: s.name, traits: s.traits, writings: [] })
  dropVoice(voiceKeeper())
  VO.fresh = false
  VO.tab = 'preview'
  R = { page: 'voices', id, side: null }
})
async function deleteVoice(row) {
  if (!(await confirmAsk(t('voices.delete_title'), t('voices.delete_body', { name: row.name, n: row.used }), t('common.delete'), true))) return
  run(async () => {
    await call('voice.delete', { id: row.id })
    dropVoice(voiceHeld(row))
    R = { page: 'voices', id: null, side: null }
    say(t('voices.deleted'))
  })
}
function drawVoices() {
  const row = voiceNow(), k = voiceKeeper()
  const opened = VO.fresh || R.id != null || !VO.rows.length
  painted('voices', sampleBand(), topLine(t('voices.title'), VO.rows.length > 0 && btn(t('voices.new'), () => toVoice('new'), '', { icon: 'plus', id: 'voice-new', disabled: VO.fresh })),
    h('div', { class: 'beside' + (opened ? ' opened' : '') + (VO.rows.length ? '' : ' alone') },
      VO.rows.length > 0 && h('ul', { class: 'shelflist', 'aria-label': t('voices.title') }, VO.rows.map((v) => h('li', {}, h('button', { type: 'button', 'data-id': v.id, 'aria-current': row === v ? 'true' : null, title: v.name, onclick: () => toVoice(v.id) }, h('span', { class: 'cut2' }, v.name), v.is_default && h('span', { class: 'isdefault', role: 'img', 'aria-label': t('voices.default'), title: t('voices.default') }, svg('star', 14)))))),
      h('div', { class: 'detail' }, row && row === VO.gone && goneNote(() => { dropVoice(k); VO.gone = null; go('voices') }), voiceView(row, k))))
}
function voiceView(row, k) {
  const busy = VO.busy.get(k)
  if (!row && !VO.fresh && !k.dirty()) return [h('div', { class: 'hello' }, h('h2', {}, t('voices.empty_title')), h('p', { class: 'soft' }, t('voices.empty_hint'))), starterCards(), h('div', { class: 'go center' }, btn(t('voices.new'), () => toVoice('new'), 'quiet', { icon: 'plus', id: 'voice-new' }))]
  const tabs = TABS.filter(([id]) => row || id !== 'preview')
  const tab = tabs.some(([id]) => id === VO.tab) ? VO.tab : 'simple'
  const paint = () => byId('voice-state') && put('voice-state', voiceState(row, k))
  const show = (id) => { VO.tab = id; drawVoices() }
  return [
    h('header', { class: 'onehead' },
      VO.rows.length > 0 && icoBtn('arrow-left', t('common.back'), () => toVoice(null), { class: 'icon toback' }),
      h('input', { class: 'name', id: 'voice-name', 'aria-label': t('common.name'), placeholder: t('common.name'), maxlength: 100, value: k.value('name'), oninput: (e) => { k.set('name', e.target.value); paint() } }),
      row && (row.is_default ? h('span', { class: 'tag considering' }, svg('star', 13), t('voices.default')) : btn(t('voices.make_default'), () => run(() => call('voice.default', { id: row.id })), 'small', { icon: 'star' })),
      row && row !== VO.gone && icoBtn('trash-2', t('common.delete'), () => deleteVoice(row), { id: 'voice-delete' })),
    clashOf(k, 'name', drawVoices),
    h('div', { class: 'onebar' },
      h('div', { class: 'seg', role: 'tablist', 'aria-label': t('voices.title') }, tabs.map(([id, icon]) => h('button', { type: 'button', role: 'tab', 'data-id': id, 'aria-selected': tab === id, onclick: () => show(id) }, svg(icon, 15), t(`voices.${id}`)))),
      h('div', { class: 'savebar', id: 'voice-state', role: 'status' }, voiceState(row, k))),
    k.marks.size > 0 && h('div', { class: 'note' }, svg('sparkles'), h('span', {}, t('voices.filled'))),
    { preview: voicePreview, simple: voiceSimple, detail: voiceDetail }[tab](row, k, busy, paint),
  ]
}
const voiceState = (row, k) => [
  k.dirty() && h('span', { class: 'hint' }, t('voices.unsaved')),
  btn(t('common.save'), () => saveVoice(k), k.dirty() ? 'main' : '', { id: 'voice-save', busy: VO.busy.get(k) === 'save', disabled: !k.dirty() || !!VO.busy.get(k) || row && row === VO.gone }),
]
const starterCards = () => h('div', { class: 'starters' }, VO.starters.map((s) => h('button', { type: 'button', class: 'starter', 'data-id': s.id, onclick: () => useStarter(s) }, h('b', {}, s.name), h('span', {}, s.traits.about), h('small', {}, s.traits.temper))))
function voicePreview(row, k, busy) {
  const text = VO.sample.get(k)
  return h('section', { class: 'slab' },
    busy === 'preview' ? h('div', { class: 'bones', role: 'status', 'aria-label': t('common.working') }, [92, 100, 84, 60].map((w) => h('div', { class: 'bone', style: `width:${w}%` })))
      : text ? h('p', { class: 'spoken' }, text)
        : k.value('traits.example') ? h('div', { class: 'spokenof' }, h('h3', { class: 'lab' }, t('voices.example')), h('p', { class: 'spoken' }, k.value('traits.example')))
          : h('p', { class: 'spoken quiet' }, k.value('traits.about')),
    h('div', { class: 'line' }, btn(t(text ? 'common.retry' : 'voices.make_preview'), () => tryVoice(k), k.dirty() ? '' : 'main', { icon: 'sparkles', id: 'voice-preview', busy: busy === 'preview', disabled: !!busy }), h('span', { class: 'hint' }, t('voices.preview_empty'), ' ', t('common.sent'))))
}
function voiceSimple(row, k, busy, paint) {
  const has = Object.keys(traitsOf(k)).length > 0
  const list = k.value('writings')
  const rows = list.length ? list : ['']
  const ready = () => !!(voiceSay(k).trim() || k.value('writings').some((x) => x.trim()))
  const set = (i, text) => { const next = [...rows]; next[i] = text; k.set('writings', next.every((x) => !x) ? [] : next) }
  const check = () => { byId('voice-draft').disabled = !ready() || !!busy; paint() }
  return h('section', { class: 'slab' },
    !row && !k.dirty() && !voiceSay(k) && starterCards(),
    field(t(has ? 'voices.change' : 'voices.say'), h('textarea', { class: 'grow', id: 'voice-say', rows: 3, maxlength: 2000, value: voiceSay(k), placeholder: t('voices.say_example'), oninput: (e) => { VO.said.set(k, e.target.value); grow(e.target); check() } })),
    h('div', { class: 'pieces' }, h('div', { class: 'lab' }, t('voices.writings')), h('p', { class: 'hint' }, t('voices.writings_hint')),
      rows.map((text, i) => h('div', { class: 'piece' }, h('textarea', { rows: 3, maxlength: 50000, 'data-id': `w${i}`, 'aria-label': t('voices.writing', { n: i + 1 }), placeholder: t('voices.writing', { n: i + 1 }), value: text, oninput: (e) => { set(i, e.target.value); rows[i] = e.target.value; check() } }),
        rows.length > 1 && icoBtn('x', t('voices.remove_writing', { n: i + 1 }), () => { k.set('writings', rows.filter((_, j) => j !== i)); drawVoices() }))),
      clashOf(k, 'writings', drawVoices, (v) => v.join(' / ')),
      rows.length < 5 && btn(t('voices.add_writing'), () => { k.set('writings', [...rows, '']); drawVoices(); byId('place').querySelector(`[data-id="w${rows.length}"]`)?.focus() }, 'small quiet', { icon: 'plus' })),
    h('div', { class: 'line' }, btn(t(has ? 'voices.remake' : 'voices.make'), () => learnVoice(k), k.dirty() && has ? '' : 'main', { icon: 'sparkles', id: 'voice-draft', busy: busy === 'draft', disabled: !ready() || !!busy }), h('span', { class: 'hint' }, busy === 'draft' ? t('common.working') : t('common.sent'))))
}
function voiceDetail(row, k, busy, paint) {
  const one = ([n, wide]) => {
    const name = `traits.${n}`
    if (n !== 'level') return h('div', { class: wide ?? '' }, kept(k, name, t(`voices.${n}`), { rows: wide ? 3 : 1, max: n === 'example' ? 2000 : 1000, redraw: drawVoices, typed: paint }))
    return h('div', { class: 'kept' }, h('div', { class: 'field' }, h('span', { class: 'lab' }, t('voices.level'), k.marks.has(name) && h('em', { class: 'fresh-mark' }, t('voices.new_value'))),
      h('div', { class: 'seg', role: 'group', 'aria-label': t('voices.level') }, ['simple', 'talk', 'refined'].map((v) => h('button', { type: 'button', 'data-id': v, 'aria-pressed': k.value(name) === v, onclick: () => { k.set(name, k.value(name) === v ? '' : v); drawVoices() } }, t(`voices.level_${v}`))))),
    clashOf(k, name, drawVoices, (v) => (v ? t(`voices.level_${v}`) : '')))
  }
  return Object.entries(TRAITS).map(([g, list]) => h('section', { class: 'slab by2' }, h('h2', {}, t(`voices.group_${g}`)), list.map(one)))
}

// ---------- who watches ----------
const WHO_FIELDS = ['basics', 'mind', 'online', 'life', 'questions']
const AU = { k: null, busy: '' }
const NO_CHANNEL = () => ({ id: null, rev: 0, name: t('channel.first'), about: '', face: false, url: '', title_rules: '', min_views: 3000, ...Object.fromEntries(WHO_FIELDS.map((n) => [`who_${n}`, ''])) })
PAGES.audience = {
  load: async () => () => {
    const row = S.channel ?? NO_CHANNEL()
    if (AU.k?.row.id !== row.id) AU.k = holder('channel.save', row)
    else AU.k.take(row)
    drawAudience()
  },
  async leave() {
    if (!AU.k?.dirty()) return true
    if (!(await askLeave(t('voices.unsaved')))) return false
    AU.k = null
    return true
  },
}
async function whoWork(name, work) {
  if (AU.busy) return
  AU.busy = name
  drawAudience()
  try { await work() } catch (e) { sayError(e) } finally {
    AU.busy = ''
    if (onPage('audience') && AU.k) drawAudience()
  }
}
const draftAudience = () => whoWork('draft', async () => {
  const k = AU.k
  const got = await call('audience.draft', { channel: S.channel?.id ?? null })
  fillIn(k, Object.fromEntries(WHO_FIELDS.filter((n) => !(k.value(`who_${n}`) ?? '').trim()).map((n) => [`who_${n}`, got[n]])))
})
const saveAudience = () => whoWork('save', async () => {
  const k = AU.k
  if (k.row.id == null) {
    const { id } = await call('channel.add', { name: k.row.name, about: '', face: false, url: '' })
    S = await call('state')
    k.row = { ...NO_CHANNEL(), id, rev: S.channel.rev }
  }
  if (!(await k.save()) || Object.keys(k.clashes).length) return
  k.marks.clear()
  say(t('common.saved'))
  await reread()
})
function drawAudience() {
  const k = AU.k
  const blank = WHO_FIELDS.some((n) => !(k.value(`who_${n}`) ?? '').trim())
  const state = () => [
    btn(t('common.save'), saveAudience, k.dirty() ? 'main' : '', { id: 'audience-save', busy: AU.busy === 'save', disabled: !k.dirty() || !!AU.busy }),
  ]
  const paint = () => {
    put('audience-state', state())
    const full = WHO_FIELDS.every((n) => (k.value(`who_${n}`) ?? '').trim())
    byId('audience-draft').disabled = full || !!AU.busy
    byId('audience-why').textContent = t(full ? 'audience.full' : 'common.sent')
  }
  painted('audience', sampleBand(), topLine(t('audience.title'), btn(t('audience.draft'), draftAudience, blank && !k.dirty() ? 'main' : '', { icon: 'sparkles', id: 'audience-draft', busy: AU.busy === 'draft', disabled: !blank || !!AU.busy, 'aria-describedby': 'audience-why' }), h('div', { class: 'savebar', id: 'audience-state' }, state())),
    h('p', { class: 'soft' }, t('audience.hint'), ' ', h('span', { id: 'audience-why' }, t(blank ? 'common.sent' : 'audience.full'))),
    k.marks.size > 0 && h('div', { class: 'note' }, svg('sparkles'), h('span', {}, t('audience.drafted'))),
    WHO_FIELDS.map((n) => kept(k, `who_${n}`, t(`audience.${n}`), { rows: 2, placeholder: t(`audience.${n}_hint`), redraw: drawAudience, typed: paint })))
}

// ---------- templates ----------
const BODY_SIZE = { min: 100, max: 20000 }
const TP = { got: null, k: null, by: 'by_hand', texts: [''], learned: false, busy: '', gone: false }
const lettersOf = (x) => [...(x ?? '').trim()].length
const templateId = () => R.id ?? (S.templates.some((x) => x.id === S.channel?.template) ? S.channel.template : 'free')
PAGES.templates = {
  async load(r) {
    const id = r.id ?? templateId()
    if (id === 'new') {
      return () => {
        if (TP.k?.row.id !== 'new') Object.assign(TP, { k: holder('template.save', { id: 'new', rev: 0, name: '', about: '', body: '', short: false }), by: 'by_hand', texts: [''], learned: false })
        Object.assign(TP, { got: TP.k.row, gone: false })
        drawTemplates()
      }
    }
    const got = await call('template.get', { id }).catch((e) => { if (/error\.gone/.test(String(e?.message))) return null; throw e })
    return () => {
      TP.gone = !got
      if (got) {
        TP.got = got
        if (!got.own) TP.k = null
        else if (TP.k?.row.id === got.id) TP.k.take(got)
        else TP.k = holder('template.save', got)
      } else if (TP.got?.id !== id) { R = { ...R, id: null }; return show({ instead: true }) }
      drawTemplates()
    }
  },
  leave: leaveTemplate,
}
const templateDirty = () => !!TP.k && (TP.k.dirty() || (TP.k.row.id === 'new' && TP.texts.some((x) => x.trim())))
async function leaveTemplate() {
  if (templateDirty() && !(await askLeave(t('voices.unsaved')))) return false
  TP.k = null
  return true
}
async function toTemplate(id) { if (await leaveTemplate()) await go(id ? `templates/${id}` : 'templates') }
async function templateWork(name, work) {
  if (TP.busy) return
  TP.busy = name
  drawTemplates()
  try { await work() } catch (e) { sayError(e) } finally {
    TP.busy = ''
    if (onPage('templates') && TP.got) drawTemplates()
  }
}
const learnTemplate = () => templateWork('learn', async () => {
  const k = TP.k
  const got = await call('template.draft', { texts: TP.texts.map((x) => x.trim()).filter(Boolean) })
  for (const n of ['name', 'about', 'body']) k.set(n, got[n])
  if (TP.k === k) Object.assign(TP, { by: 'by_hand', learned: true, texts: [''] })
})
const saveTemplate = () => templateWork('save', async () => {
  const k = TP.k
  if (k.row.id === 'new') {
    const { id } = await call('template.add', { name: k.value('name').trim(), about: k.value('about'), body: k.value('body'), short: k.value('short') })
    TP.k = null
    S = await call('state')
    await go(`templates/${id}`)
  } else {
    if (!(await k.save()) || Object.keys(k.clashes).length) return
    await reread()
  }
  say(t('common.saved'))
})
const copyTemplate = () => templateWork('copy', async () => {
  if (!(await leaveTemplate())) return
  const { id } = await call('template.copy', { id: TP.got.id }).catch(async (e) => { await show(); throw e })
  S = await call('state')
  await go(`templates/${id}`)
  say(t('templates.copied'))
})
async function deleteTemplate(row) {
  if (!(await confirmAsk(t('templates.delete_title'), t('templates.delete_body', { name: row.name, n: row.used }), t('common.delete'), true))) return
  run(async () => {
    await call('template.delete', { id: row.id })
    TP.k = null
    R = { page: 'templates', id: null, side: null }
    say(t('templates.deleted'))
  })
}
const shortTag = () => h('span', { class: 'tag' }, t('desk.short'))
function drawTemplates() {
  const now = TP.got.id
  const line = (x) => h('li', {}, h('button', { type: 'button', 'data-id': x.id, 'aria-current': x.id === now ? 'true' : null, onclick: () => toTemplate(x.id) }, h('span', { class: 'both' }, h('b', {}, h('span', { class: 'cut1' }, x.name), x.short && shortTag()), h('small', { class: 'cut2' }, x.about))))
  const own = S.templates.filter((x) => x.own)
  painted('templates', sampleBand(), topLine(t('templates.title'), btn(t('templates.new'), () => toTemplate('new'), '', { icon: 'plus', id: 'template-new', disabled: now === 'new' })),
    h('div', { class: 'beside' + (R.id != null ? ' opened' : '') },
      h('div', { class: 'shelflist', id: 'template-pile' },
        h('h3', {}, t('templates.own')), own.length ? h('ul', {}, own.map(line)) : h('p', { class: 'hint' }, t('templates.empty_own')),
        h('h3', {}, t('templates.built_in')), h('ul', {}, S.templates.filter((x) => !x.own).map(line))),
      h('div', { class: 'detail' }, TP.gone && goneNote(() => { TP.k = null; go('templates') }), TP.k ? ownTemplate(TP.got, TP.k) : builtIn(TP.got))))
}
const toPile = () => icoBtn('arrow-left', t('common.back'), () => toTemplate(null), { class: 'icon toback' })
const builtIn = (x) => [
  h('header', { class: 'onehead' }, toPile(), h('h2', { class: 'gap' }, x.name), x.short && shortTag(), btn(t('templates.copy'), copyTemplate, 'main', { icon: 'copy', id: 'template-copy', busy: TP.busy === 'copy' })),
  h('p', { class: 'soft' }, x.about),
  h('section', { class: 'slab' }, h('h3', { class: 'lab' }, t('templates.body')), h('ul', { class: 'bones-of' }, x.body.split('\n').filter((l) => l.trim()).map(boneLine))),
  h('p', { class: 'hint' }, t('templates.fixed')),
]
/** "- Name: what it does" with its name in bold. */
function boneLine(line) {
  const m = /^\s*(?:[-*]|\d+\.)?\s*([^:：]{1,40})[:：]\s*(.+)$/.exec(line)
  return h('li', {}, m ? [h('b', {}, m[1]), h('span', {}, m[2])] : h('span', { class: 'whole' }, line.replace(/^\s*(?:[-*]|#{1,6})\s+/, '')))
}
function ownTemplate(row, k) {
  const fresh = row.id === 'new'
  const ready = () => k.dirty() && !!k.value('name').trim() && lettersOf(k.value('body')) >= BODY_SIZE.min && lettersOf(k.value('body')) <= BODY_SIZE.max && !TP.busy && !TP.gone
  const learning = fresh && TP.by === 'from_scripts'
  const count = () => { const n = lettersOf(k.value('body')); return n > BODY_SIZE.max ? h('span', { class: 'bad' }, t('error.too_long')) : n < BODY_SIZE.min ? h('span', { class: n ? 'bad' : 'hint' }, t('templates.more_letters', { n: BODY_SIZE.min - n })) : h('span', { class: 'hint' }, t('count.chars', { n })) }
  const save = () => btn(t('common.save'), saveTemplate, k.dirty() ? 'main' : '', { id: 'template-save', busy: TP.busy === 'save', disabled: !ready(), 'aria-describedby': 'template-count' })
  const paint = () => { put('template-state', save()); put('template-count', count()) }
  return [
    h('header', { class: 'onehead' }, toPile(),
      learning ? h('h2', { class: 'gap' }, t('templates.new')) : h('input', { class: 'name', id: 'template-name', 'aria-label': t('templates.name'), placeholder: t('templates.name'), maxlength: 255, value: k.value('name'), oninput: (e) => { k.set('name', e.target.value); paint() } }),
      !fresh && !TP.gone && [icoBtn('copy', t('templates.copy'), copyTemplate, { id: 'template-copy' }), icoBtn('trash-2', t('common.delete'), () => deleteTemplate(row), { id: 'template-delete' })],
      !learning && h('div', { class: 'savebar', id: 'template-state' }, save())),
    clashOf(k, 'name', drawTemplates),
    fresh && h('div', { class: 'seg self', role: 'tablist', 'aria-label': t('templates.new') }, ['by_hand', 'from_scripts'].map((by) => h('button', { type: 'button', role: 'tab', 'data-id': by, 'aria-selected': TP.by === by, onclick: () => { TP.by = by; drawTemplates() } }, t(`templates.${by}`)))),
    learning ? learnView() : [
      TP.learned && h('div', { class: 'note' }, svg('sparkles'), h('span', {}, t('templates.learned'))),
      kept(k, 'about', t('templates.about'), { one: true, max: 500, redraw: drawTemplates, typed: paint }),
      h('div', { class: 'kept' }, h('label', { class: 'field' }, h('span', {}, t('templates.body')), h('textarea', { class: 'grow bodytext', id: 'template-body', rows: 12, value: k.value('body'), 'aria-describedby': 'template-count', oninput: (e) => { k.set('body', e.target.value); grow(e.target); paint() } })), h('div', { id: 'template-count', role: 'status' }, count()), clashOf(k, 'body', drawTemplates)),
      onOff(t('templates.is_short'), k.value('short'), () => { k.set('short', !k.value('short')); drawTemplates() }, { id: 'template-short' }),
    ],
  ]
}
function learnView() {
  const check = () => { byId('template-learn').disabled = !!TP.busy || !TP.texts.some((x) => x.trim()) }
  return h('section', { class: 'slab' }, h('p', { class: 'soft' }, t('templates.texts_hint')),
    TP.texts.map((text, i) => h('div', { class: 'piece' }, h('textarea', { rows: 4, maxlength: 50000, 'data-id': `t${i}`, value: text, 'aria-label': t('templates.text_n', { n: i + 1 }), placeholder: t('templates.text_n', { n: i + 1 }), oninput: (e) => { TP.texts[i] = e.target.value; check() } }),
      TP.texts.length > 1 && icoBtn('x', `${t('common.delete')}: ${t('templates.text_n', { n: i + 1 })}`, () => { TP.texts.splice(i, 1); drawTemplates() }))),
    TP.texts.length < 5 && h('div', {}, btn(t('templates.add_text'), () => { TP.texts.push(''); drawTemplates(); byId('place').querySelector(`[data-id="t${TP.texts.length - 1}"]`)?.focus() }, 'small quiet', { icon: 'plus' })),
    h('div', { class: 'line' }, btn(t('templates.learn'), learnTemplate, 'main', { icon: 'sparkles', id: 'template-learn', busy: TP.busy === 'learn', disabled: !!TP.busy || !TP.texts.some((x) => x.trim()) }), h('span', { class: 'hint' }, t(TP.busy === 'learn' ? 'common.working' : 'templates.sent'))))
}

// ---------- the channel ----------
const CH = { k: null, word: null, moved: '' }
PAGES.channel = {
  load: async () => () => {
    const row = S.channel
    if (!row) { CH.k = null; return drawChannel() }
    if (CH.k?.row.id !== row.id) {
      CH.moved = ''
      CH.word = saveWord(() => CH.k.flush())
      const k = CH.k = keeper('channel.save', row, { told: (state) => { if (CH.k === k) CH.word.show(state); if (state === 'clash' && onPage('channel')) drawChannel() }, saved: () => refresh() })
    } else CH.k.take(row)
    drawChannel()
  },
  async leave() {
    const k = CH.k
    if (!k) return true
    if (!(await k.flush()) || k.dirty()) { if (!(await askLeave(t('voices.unsaved')))) return false }
    CH.k = null
    return true
  },
}
function channelTemplate(k, id) {
  const short = isShort(id), was = k.value('length')
  k.set('template', id)
  CH.moved = ''
  if (short !== isShort(k.row.template) || (short && was > 60)) {
    const next = short ? (was > 60 ? 45 : was) : S.lengths.long.some((l) => l.seconds === was) ? was : 480
    if (next !== was) { k.set('length', next); CH.moved = clockWords(next) }
  }
  k.flush()
  drawChannel()
}
function drawChannel() {
  const k = CH.k
  if (!k) return painted('channel', topLine(t('channel.title')), h('div', { class: 'start' }, h('h2', {}, t('channel.new_title')), h('p', { class: 'soft' }, t('channel.about_hint')), btn(t('nav.new_channel'), newChannel, 'main big', { icon: 'plus' })))
  const now = (name) => (v) => { k.set(name, v, { now: true }); if (name === 'length') { CH.moved = ''; byId('length-moved').textContent = '' } }
  const text = (name, label, extra) => kept(k, name, label, { redraw: drawChannel, onblur: () => k.flush(), ...extra })
  const nameless = h('p', { class: 'bad', role: 'alert', hidden: true }, t('error.nothing'))
  const cell = (label, control, name, shown) => h('div', { class: 'kept' }, h('div', { class: 'field' }, h('span', { class: 'lab', 'aria-hidden': 'true' }, label), control), clashOf(k, name, drawChannel, shown))
  painted('channel', sampleBand(), topLine(t('channel.title'), CH.word.box),
    h('section', { class: 'group' }, h('h2', {}, t('channel.basics')),
      h('div', { class: 'kept' }, field(t('channel.name'), h('input', { id: 'channel-name', maxlength: 100, value: k.value('name'), oninput: (e) => { const v = e.target.value.trim(); nameless.hidden = !!v; if (v) k.set('name', v) }, onblur: (e) => { if (!e.target.value.trim()) { e.target.value = k.value('name'); nameless.hidden = true } k.flush() } })), nameless, clashOf(k, 'name', drawChannel)),
      text('about', t('channel.about'), { rows: 3, max: 2000, placeholder: t('channel.about_hint'), id: 'channel-about' }),
      text('url', t('channel.url'), { one: true, max: 500, inputmode: 'url' }),
      h('div', {}, onOff(t('channel.face'), k.value('face'), (e) => { const on = !k.value('face'); e.currentTarget.setAttribute('aria-checked', on); k.set('face', on, { now: true }) }, { id: 'channel-face' }), clashOf(k, 'face', drawChannel, () => t('channel.face')))),
    h('section', { class: 'group' }, h('h2', {}, t('channel.defaults')),
      h('div', { class: 'four' },
        cell(t('desk.template'), templatePick(k.value('template'), (v) => channelTemplate(k, v), { id: 'channel-template' }), 'template', (v) => S.templates.find((x) => x.id === v)?.name ?? v),
        cell(t('desk.language'), languagePick(k.value('language'), now('language'), { id: 'channel-language' }), 'language', (v) => t(`language.${v}`)),
        cell(t('desk.length'), lengthPick(k.value('length'), isShort(k.value('template')), now('length'), { id: 'channel-length' }), 'length', clockWords),
        S.voices.length > 0 && cell(t('desk.voice'), pick(t('desk.voice'), S.voices.find((v) => v.is_default)?.id, S.voices.map((v) => [v.id, v.name]), (v) => run(() => call('voice.default', { id: Number(v) })), { id: 'channel-voice' }), 'voice')),
      h('p', { class: 'hint', id: 'length-moved', role: 'status' }, CH.moved && t('desk.length_moved', { time: CH.moved }))),
    h('section', { class: 'group' },
      h('div', { class: 'line' }, h('h2', { class: 'gap' }, t('channel.titles')), btn(t('channel.from_channel'), () => rulesFrom(k), 'small', { icon: 'sparkles', id: 'rules-from' })),
      h('div', { class: 'kept' }, h('textarea', { class: 'grow', rows: 3, maxlength: 1000, 'aria-label': t('channel.titles'), id: 'channel-rules', placeholder: t('channel.titles_hint'), value: k.value('title_rules'), oninput: (e) => { k.set('title_rules', e.target.value); grow(e.target) }, onblur: () => k.flush() }), clashOf(k, 'title_rules', drawChannel)),
      h('div', { class: 'kept' }, field(t('channel.min_views'), h('input', { class: 'number', type: 'number', inputmode: 'numeric', min: 0, step: 100, id: 'channel-views', value: k.value('min_views'), oninput: (e) => { const n = Number(e.target.value); if (e.target.value !== '' && Number.isInteger(n) && n >= 0) k.set('min_views', n) }, onblur: (e) => { e.target.value = k.value('min_views'); k.flush() } })), clashOf(k, 'min_views', drawChannel, comma))),
    h('div', { class: 'endline' }, btn(t('channel.delete'), deleteChannel, 'danger', { icon: 'trash-2', id: 'channel-delete' })))
}
async function deleteChannel() {
  const { id, name } = S.channel
  try {
    await CH.k?.flush()
    const n = await call('channel.counts', { id })
    if (!(await confirmAsk(t('channel.delete_title', { name }), t('channel.delete_body', n), t('common.delete'), true))) return
  } catch (e) { return sayError(e) }
  run(async () => {
    await call('channel.delete', { id })
    CH.k = null
    R = first()
    say(t('channel.deleted'))
  })
}
/** The rules a model finds in the titles of a channel. They stand in the dialog until the person saves them. */
function rulesFrom(k) {
  const d = { url: k.value('url') ?? '', titles: '', paste: false, busy: false, text: null, failed: '' }
  const ready = () => !d.busy && !!(d.paste ? d.titles.trim() : d.url.trim())
  const make = async () => {
    if (!ready()) return
    Object.assign(d, { busy: true, failed: '' })
    layer.draw()
    try {
      d.text = (await call('title_rules.draft', { channel: k.row.id, url: d.paste ? '' : d.url.trim(), titles: d.paste ? d.titles.split('\n').map((x) => x.trim()).filter(Boolean) : [] })).text
    } catch (e) {
      d.failed = errorText(e)
      if (/error\.(channel_read|no_videos|network)/.test(String(e?.message))) d.paste = true
    }
    d.busy = false
    layer.draw()
  }
  const paint = () => { layer.box.querySelector('#rules-go').disabled = !ready() }
  const layer = open((l) => [dialogTop(l, t('channel.from_channel')),
    d.failed && h('div', { class: 'note err', role: 'alert' }, svg('triangle-alert'), h('span', {}, d.failed)),
    h('form', { class: 'askform', onsubmit: (e) => { e.preventDefault(); if (d.text === null) make(); else { k.set('title_rules', d.text.trim()); k.flush(); l.close(true).then(drawChannel) } } }, d.text === null ? [
      d.paste ? field(t('add.titles'), h('textarea', { id: 'rules-titles', autofocus: true, rows: 6, value: d.titles, placeholder: t('add.titles_hint'), oninput: (e) => { d.titles = e.target.value; paint() } }))
        : [field(t('add.channel'), h('input', { id: 'rules-url', autofocus: true, value: d.url, oninput: (e) => { d.url = e.target.value; paint() } })), btn(t('add.paste_instead'), () => { d.paste = true; l.draw(); l.box.querySelector('textarea').focus() }, 'small quiet self')],
      h('p', { class: 'hint' }, t('common.sent')),
      h('div', { class: 'go' }, h('button', { class: 'btn main big', type: 'submit', id: 'rules-go', disabled: !ready() }, d.busy ? spin() : svg('sparkles'), h('span', {}, t(d.busy ? 'add.reading' : 'add.read')))),
    ] : [
      h('p', { class: 'soft' }, t('channel.drafted')),
      h('textarea', { id: 'rules-text', rows: 6, maxlength: 1000, 'aria-label': t('channel.titles'), value: d.text, oninput: (e) => { d.text = e.target.value } }),
      h('div', { class: 'go' }, h('button', { class: 'btn main big', type: 'submit', id: 'rules-save' }, t('common.save'))),
    ])], { label: t('channel.from_channel') })
}
