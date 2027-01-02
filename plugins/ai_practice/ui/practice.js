// The practice space: the four kinds, the question before each, the talk, its result, the endless questions and the story.
const { goalPicker, verdicts, halfGauge, startPractice, picks, questionBones, grow, plainEnter, forgetTopic } = (() => {
const KINDS = ['role', 'learn', 'drill', 'story']
const PER_PAGE = 20
const failure = (d) => (d.cut ? t('ai.cut') : t('ai.down'))
const gone = (e) => /error\.gone/.test(String(e?.message ?? e))
/** Words typed and not sent, by where they were typed. They outlive the page. */
const typed = new Map()
/** The topics that were offered last for each kind: each reading picks others. */
const offered = new Map()

/** `person` is the job or interest the topic was found for. */
async function startPractice(kind, topic, person = '') {
  try {
    const { id } = await call('practice.start', { kind, topic, person })
    await go({ page: 'session', id })
    return true
  } catch (e) { sayError(e); return false }
}

// ---------- the four kinds and what was done before ----------
PAGES.space = {
  bar: true,
  async load() {
    const parts = await Promise.all(Array.from({ length: U.pages ?? 1 }, (_, i) => call('sessions', { offset: i * PER_PAGE })))
    return { ...parts[0], rows: parts.flatMap((p) => p.rows) }
  },
  draw: (d) => h('div', { class: 'page', 'data-scroll': 'page' }, h('div', { class: 'space' },
    sampleStrip(),
    h('div', { class: 'lead-in' }, h('h1', {}, t('space.title')), h('p', {}, t('space.lead'), h('br'), t('space.note'))),
    h('div', { class: 'kinds' }, KINDS.map((kind) => {
      const open = () => go({ page: 'ask', kind })
      return h('article', { class: 'kindcard', style: `--k:var(--k-${kind})`, onclick: open },
        drawn(lineArt(kind, 48)),
        h('div', {}, h('h2', {}, t(`space.${kind}`)), h('p', {}, t(`space.${kind}_sub`))),
        btn(t(`space.${kind}_go`), (e) => { e.stopPropagation(); open() }, 'main wide', { id: `kind-${kind}` }))
    })),
    h('section', { class: 'past' }, h('h2', {}, t('space.past')),
      d.rows.length
        ? h('div', { class: 'box' }, h('ul', {}, d.rows.map(pastRow)))
        : h('div', { class: 'box nothing' }, h('p', { class: 'dim' }, t('space.past_empty')), !S.sample && btn(t('sample.load'), loadSample, 'plain s', { id: 'sample-load' })),
      d.rows.length < d.total && h('div', { class: 'center' }, btn(t('space.more'), () => { U.pages = (U.pages ?? 1) + 1; load() }, 'plain', { id: 'past-more' }))))),
}

function pastRow(row) {
  const open = () => go(row.course ? { page: 'learn', course: row.course, unit: course(row.course)?.last ?? 'ch1' } : { page: 'session', id: row.id })
  const remove = async () => {
    const [title, body] = row.course ? ['drawer.delete_ask', 'drawer.delete_body'] : ['space.delete_ask', 'space.delete_body']
    if (!await confirmAsk(t(title, { title: row.title }), t(body), t('act.delete'), true)) return
    if (await act(...(row.course ? ['made.delete', { course: row.course }] : ['session.delete', { ids: [row.id] }]))) say(t(row.course ? 'drawer.deleted' : 'space.deleted'))
  }
  return h('li', { 'data-id': row.course ?? row.id },
    h('button', { type: 'button', id: `past-${row.course ?? row.id}`, onclick: open }, h('span', { class: 'kindmark' }, drawn(lineArt(row.kind === 'try' ? 'role' : row.kind, 24))), h('span', {}, h('span', { class: 'sr' }, `${t(`space.${row.kind}`)}: `), row.title)),
    rowState(row),
    h('span', { class: 'small dim day' }, day(row.at)),
    icoBtn('trash', `${t('act.delete')}: ${row.title}`, remove, { small: true, id: `past-off-${row.course ?? row.id}` }))
}

function rowState(row) {
  if (row.state === 'failed') return chip(t('made.failed'), 'bad')
  if (row.cut) return chip(t('space.cut'), 'mid')
  if (row.state === 'making') return chip(t('space.making'))
  if (row.mastery != null) return chip(t('space.mastery', { n: row.mastery }), 'main')
  if (row.progress != null) return chip(t('space.progress', { n: row.progress }), 'main')
  if (row.score != null) return chip(t('space.score', { n: row.score }), tone(row.score))
  if (row.state === 'scoring') return chip(t('status.wait'), 'mid')
  return row.state === 'done' ? chip(t('task.no_score')) : chip(t('space.live'))
}

// ---------- the question before a practice ----------
const LEARN_FILES = '.txt,.md,.docx,.pptx,.pdf'
const LEARN_MAX = 10 * 1024 * 1024
const WAYS = ['brief', 'deep', 'custom']

PAGES.ask = {
  load: ({ kind }) => call('topics', { kind }),
  draw: (d) => askView(d, R.kind, R.topic ? { text: R.topic, person: R.person } : typed.get(`ask-${R.kind}`) ?? { text: '' }),
  after: (d, fresh) => { grow('topic'); if (fresh) byId('topic')?.focus() },
}

/** Asks for a topic. `failed` is a practice that could not be made: its topic stays here, with what can be done now. */
function askView(d, kind, first, failed = null) {
  U.topic ??= first.text
  U.file ??= first.file ?? null
  U.person ??= first.person ?? ''
  U.chips ??= (R.led && offered.get(kind)) || (d.chips ?? [])
  offered.set(kind, U.chips)
  const learn = kind === 'learn'
  const ready = () => !U.starting && !U.taking && !!(U.topic.trim() || (learn && U.file))
  const keep = () => typed.set(`ask-${kind}`, { text: U.topic, file: U.file, person: U.person })
  const start = async (topic = U.topic.trim(), person = U.person) => {
    if (U.starting || (!topic && !(learn && U.file))) return
    Object.assign(U, { topic, person })
    U.starting = true
    keep()
    draw()
    const mine = U
    const ok = learn ? await makeCourse(topic) : failed && topic === failed.topic ? await act('session.retry', { id: failed.id }) : await startPractice(kind, topic, person)
    if (ok && !learn) typed.delete(`ask-${kind}`)
    if (ok && failed && topic !== failed.topic) call('session.delete', { ids: [failed.id] }).catch(console.error)
    mine.starting = false
    if (U === mine) draw()
  }
  const take = async (file) => {
    if (!file) return
    U.fileError = file.size > LEARN_MAX ? t('error.file_big') : null
    if (U.fileError) return draw()
    const mine = U
    mine.taking = file.name
    draw()
    try { mine.file = await takeFile(file, 'learn') } catch (e) { mine.fileError = errorText(e) }
    mine.taking = null
    if (U !== mine) return
    keep()
    draw()
  }
  const lucky = async () => { try { const { topic } = await call('topics.lucky', { kind }); await start(topic, '') } catch (e) { sayError(e) } }
  const drop = learn ? { ondragover: (e) => e.preventDefault(), ondrop: (e) => { e.preventDefault(); take(e.dataTransfer.files[0]) } } : {}

  return h('div', { class: 'ask', style: `--k:var(--k-${kind})`, ...drop }, h('div', { class: 'in', 'data-scroll': 'ask' },
    link(t('space.title'), () => go({ page: 'space' }), { class: 'crumb', id: 'crumb' }),
    drawn(lineArt(kind, 72)),
    h('h1', {}, t(`ask.${kind}`)),
    h('form', { class: 'askbox', onsubmit: (e) => { e.preventDefault(); start() } },
      h('textarea', { id: 'topic', rows: 1, maxlength: 2000, placeholder: t(`ask.ph_${kind}`), 'aria-label': t(`ask.${kind}`), value: U.topic, readonly: U.starting,
        oninput: (e) => { U.topic = e.target.value; if (!U.topic.trim()) U.person = ''; keep(); grow('topic'); byId('topic-go').disabled = !ready() },
        onkeydown: (e) => { if (plainEnter(e)) { e.preventDefault(); start() } } }),
      learn && learnTools(take, keep),
      h('button', { class: 'btn main', type: 'submit', id: 'topic-go', disabled: !ready() }, t(`space.${kind}_go`))),
    U.fileError && h('p', { class: 'why-not', role: 'alert' }, svg('alert', 16), U.fileError),
    failed && strip(failure(failed), t('ai.topic'), [
      btn(t('ai.ready_task'), openReadyTask, 'plain s'),
      btn(t('act.retry'), () => start(), 'main s', { id: 'retry', disabled: !ready() })]),
    topicChips(d, kind, start, lucky)))
}

function learnTools(take, keep) {
  const way = U.way ??= S.ui.learn_way ?? 'brief'
  const name = U.taking ?? U.file?.name
  const setWay = (e) => { U.way = e.target.value; remember('learn_way', U.way); draw(); if (U.way === 'custom' && !S.ui.prefs) openPrefs() }
  return [
    h('input', { type: 'file', id: 'learn-file', class: 'sr', tabindex: -1, accept: LEARN_FILES, 'aria-label': t('ask.file'), onchange: (e) => take(e.target.files[0]) }),
    name
      ? h('span', { class: 'filechip', title: name }, svg('read', 15), h('span', {}, shortName(name)), U.taking ? h('span', { class: 'spin', role: 'status', 'aria-label': t('task.file_taking') }) : icoBtn('x', t('ask.file_off'), () => { U.file = null; keep(); draw() }, { small: true }))
      : icoBtn('clip', t('ask.file'), () => byId('learn-file').click(), { id: 'file-pick' }),
    h('span', { class: 'way-pick' }, h('select', { id: 'way', 'aria-label': t('ask.way'), onchange: setWay }, WAYS.map((w) => h('option', { value: w, selected: w === way }, t(`ask.way_${w}`)))), svg('down', 14)),
    way === 'custom' && icoBtn('gear', t('ask.custom'), () => openPrefs(), { id: 'prefs' }),
  ]
}
const shortName = (name) => (name.length > 26 ? `${name.slice(0, 15)}…${name.slice(-9)}` : name)

/** The key comes back at once and the chapters are written behind it. */
async function makeCourse(topic) {
  const way = U.way ?? 'brief'
  try {
    const { key } = await call('made.start', { topic, person: U.person, way, prefs: way === 'custom' ? prefsNow() : null, file: U.file?.id ?? null })
    await go({ page: 'learn', course: key, unit: 'ch1' })
    return true
  } catch (e) { sayError(e); return false }
}

function topicChips(d, kind, start, lucky) {
  const finding = U.searched && d.busy
  const found = U.searched && !d.busy ? d.found : null
  const off = !!U.starting
  const find = async (e) => {
    e.preventDefault()
    if (!U.interest?.trim()) return
    U.searched = true
    app.busy = true
    await act('topics.find', { kind, text: U.interest.trim() })
  }
  return [
    finding
      ? h('div', { class: 'chips' }, h('span', { class: 'finding' }, dots(), t('ask.finding')))
      : h('div', { class: 'chips' },
        h('button', { type: 'button', class: 'pill lead', id: 'lucky', disabled: off, onclick: lucky }, svg('dice', 15), t('ask.lucky')),
        (found?.topics ?? U.chips).map((topic, i) => h('button', { type: 'button', class: 'pill', id: `topic-${i}`, disabled: off, onclick: () => start(topic, found?.about ?? '') }, topic)),
        h('button', { type: 'button', class: 'pill lead', id: 'interest-open', 'aria-expanded': String(!!U.looking), onclick: () => { U.looking = !U.looking; draw(); byId('interest')?.focus() } }, svg('search', 15), t('ask.interest'))),
    found && found.by !== 'ai' && h('p', { class: 'small dim' }, t('ask.found_ready')),
    U.looking && h('form', { class: 'interest', onsubmit: find },
      h('input', { type: 'text', class: 'field', id: 'interest', maxlength: 200, placeholder: t('ask.interest_ph'), 'aria-label': t('ask.interest_ph'), value: U.interest ?? '', oninput: (e) => { U.interest = e.target.value; byId('interest-go').disabled = finding || !U.interest.trim() } }),
      h('button', { class: 'btn main', type: 'submit', id: 'interest-go', disabled: finding || !U.interest?.trim() }, t('ask.find'))),
  ]
}

/** The prepared tasks where the other side speaks first need no scene from the model. */
function openReadyTask() {
  const keys = ['c02', 'c06', 'c08']
  const fresh = keys.find((k) => course(k)?.units.find((u) => u.key === 'task')?.status !== 'done')
  go({ page: 'learn', course: fresh ?? keys[0], unit: 'task' })
}

/** Enter alone, not the one that ends a Korean or Japanese syllable. */
const plainEnter = (e) => e.key === 'Enter' && !e.shiftKey && !e.isComposing && e.keyCode !== 229
function grow(id) {
  const box = byId(id)
  if (!box) return
  box.style.height = 'auto'
  box.style.height = `${box.scrollHeight + box.offsetHeight - box.clientHeight}px`
}

// ---------- one practice ----------
const TALKS = ['try', 'role', 'story']
PAGES.session = {
  async load({ id }) {
    try {
      const d = await call('session', { id })
      return d.state === 'failed' ? { ...d, topics: await call('topics', { kind: d.kind }) } : d
    } catch (e) {
      if (gone(e)) return { gone: true }
      throw e
    }
  },
  draw(d) {
    if (d.gone) return h('div', { class: 'none' }, h('h2', {}, t('space.gone')), btn(t('act.go_list'), () => go({ page: 'space' })))
    watch(d)
    if (d.state === 'failed') return askView(d.topics, d.kind, { text: d.topic, person: d.person }, d)
    const shut = U.shut ?? (narrow() || !!S.ui.brief_shut)
    return h('div', { class: `play${shut ? ' shut' : ''}` }, briefSide(d, shut), h('main', { class: 'stage' }, stageOf(d)))
  },
  after(d, fresh) {
    if (d.gone) return
    app.busy = !!d.busy
    grow(d.state === 'failed' ? 'topic' : 'say')
    if (d.state === 'live' && d.kind === 'story') return followStory(d, fresh)
    if (d.state === 'live' && d.kind !== 'drill') followTalk(d, fresh)
  },
  leave: () => sendTime(),
  key(e) {
    if (D?.state !== 'live') return
    const n = Number(e.key)
    if (D.kind === 'drill') {
      if (n >= 1 && n <= 4) byId(`pick-${n}`)?.click()
      if (e.key === 'Enter' && e.target.tagName !== 'BUTTON') byId('drill-next')?.click()
    }
    if (D.kind === 'story' && n >= 1 && n <= 3) byId(`choice-${n}`)?.click()
  },
}
matchMedia('(max-width: 860px)').addEventListener('change', () => { if (R?.page === 'session' && D) draw() })

function stageOf(d) {
  if (d.state === 'making') return makingStage(d)
  if (d.state === 'ready') return readyStage(d)
  if (d.state !== 'live') return resultStage(d)
  if (d.kind === 'drill') return drillStage(d)
  return d.kind === 'story' ? storyStage(d) : talkStage(d)
}

const backFrom = (d) => go(d.from ? { page: 'learn', course: d.from.course, unit: d.from.unit } : { page: 'space' })

function briefSide(d, shut) {
  const back = t(d.from ? 'play.to_task' : 'play.to_space')
  const toggle = () => {
    U.shut = !shut
    if (!narrow()) remember('brief_shut', U.shut)
    draw()
  }
  const part = (name, body) => body && h('div', {}, h('dt', {}, name), h('dd', {}, body))
  const list = (items) => h('ul', {}, items.map((x) => h('li', {}, h('span', {}, x))))
  const talk = d.kind === 'try' || d.kind === 'role'
  return h('aside', { class: 'brief', 'aria-label': d.title || d.topic },
    h('div', { class: 'cap' },
      h('div', { class: 'crumbs' },
        link(back, () => backFrom(d), { class: 'small', id: 'crumb' }),
        icoBtn('panel', t(shut ? 'play.open' : 'play.shut'), toggle, { small: true, id: 'brief-toggle', 'aria-expanded': String(!shut) }),
        icoBtn('left', back, () => backFrom(d), { small: true, class: 'rail' })),
      h('h2', {}, d.title || d.topic)),
    d.state === 'making'
      ? h('dl', { 'aria-hidden': 'true' }, [90, 100, 70, 94, 60].map((w) => bone(`width:${w}%;height:12px`)))
      : h('dl', {},
        talk && d.goals.length > 0 && part(t(d.from ? 'play.aims' : 'play.goals'), list(d.goals)),
        talk && part(t('play.scene'), d.scene),
        talk && (d.me || d.ai) && part(t('play.roles'), list([d.me && t('play.me_role', { who: d.me }), d.ai && t('play.ai_role', { who: d.ai })].filter(Boolean))),
        !talk && part(t('play.intro'), d.intro),
        d.state === 'ready' && h('div', {}, btn(t('play.edit'), () => openEdit(d), 'plain s', { icon: 'task', id: 'edit' }))))
}

const stagebar = (...children) => h('div', { class: 'stagebar' }, children)
const timer = (d) => h('span', { class: 'num dim', id: 'clock', role: 'timer', 'aria-label': t('result.time') }, clock(secsOf(d)))
/** Shown when the model takes long: it can be given up. */
const slowLine = (d) => d.slow && h('p', { class: 'slow', role: 'status' }, h('span', {}, t('play.slow')), btn(t('act.stop'), () => act('session.stop', { id: d.id }), 'plain s', { id: 'stop' }))

function makingStage(d) {
  const words = t(d.kind === 'drill' ? 'drill.making' : d.kind === 'story' ? 'story.making' : 'play.making')
  const note = h('div', { class: 'preparing' }, h('p', { class: 'dim', role: 'status' }, words), slowLine(d))
  const bar = stagebar(h('span', {}, t(`space.${d.kind}`)))
  if (d.kind === 'drill') return [bar, h('div', { class: 'gauge-top' }, masteryBox(null)), h('div', { class: 'talk' }, h('div', { class: 'drill' }, questionBones(), note))]
  if (d.kind === 'story') return [bar, h('div', { class: 'talk' }, h('div', { class: 'story' }, sceneBones(true), note)), choiceBones()]
  return [bar, h('div', { class: 'starts' }, bone('width:170px;height:130px;border-radius:12px'), note)]
}

function readyStage(d) {
  const begin = async () => { if (!U.beginning) { U.beginning = true; await act('session.begin', { id: d.id }); U.beginning = false } }
  return [
    stagebar(h('span', {}, t(`space.${d.kind}`))),
    h('div', { class: 'starts', 'data-scroll': 'starts' },
      h('button', { type: 'button', class: 'bigway', id: 'begin', onclick: begin }, svg('chat', 30), h('span', {}, t('play.start'))),
      h('p', { class: 'dim' }, d.first === 'me' ? t('task.me_first') : d.ai ? t('task.ai_first', { who: d.ai }) : t('play.start_sub')),
      d.prompt && h('section', { class: 'prompt' }, h('header', {}, h('h3', {}, t('play.prompt')), copyBtn(d.prompt)), h('p', {}, holes(d.prompt)))),
  ]
}

/** What the talk is about can be changed until it starts. What was typed stays when the drawer is shut. */
function openEdit(d) {
  const was = { title: d.title, goals: d.goals.join('\n'), scene: d.scene, me: d.me, ai: d.ai, prompt: d.prompt }
  const { v, from } = U.edit ??= { v: { ...was }, from: was }
  const goals = () => v.goals.split('\n').map((g) => g.trim()).filter(Boolean)
  const args = () => ({ id: d.id, ...v, goals: goals() })
  /** Only what the person changed, so that what the assistant changed meanwhile stays. */
  const changed = () => ({ id: d.id, ...Object.fromEntries(Object.entries(args()).filter(([key]) => key !== 'id' && v[key] !== from[key])) })
  const fits = () => goals().length >= 1 && goals().length <= 5 && !!v.title.trim()
  const field = (key, name, max, rows = null) => h('label', { class: 'labeled' }, h('span', {}, t(`edit.${name}`)),
    h(rows ? 'textarea' : 'input', { class: 'field', id: `edit-${key}`, rows, type: rows ? null : 'text', maxlength: max, value: v[key], oninput: (e) => { v[key] = e.target.value; byId('edit-save').disabled = !fits() } }))
  const save = async () => {
    try {
      const { started } = await call('session.edit', changed())
      if (started) return put('edit-note', strip(t('edit.started'), '', [btn(t('edit.as_new'), copyAsNew, 'main s', { id: 'edit-copy' })]))
      U.edit = null
      over()
      await load()
    } catch (e) { sayError(e) }
  }
  const copyAsNew = async () => { try { go({ page: 'session', id: (await call('session.copy', args())).id }) } catch (e) { sayError(e) } }
  over(h('aside', { class: 'drawer edit', role: 'dialog', 'aria-modal': 'true', 'aria-label': t('edit.title') },
    h('header', {}, h('h2', {}, t('edit.title')), d.from && h('p', { class: 'small dim' }, t('edit.note'))),
    h('div', { class: 'mid' }, h('div', { id: 'edit-note' }),
      field('title', 'name', 120), field('goals', 'goals', 1000, 5), field('scene', 'scene', 2000, 4), field('me', 'me', 200), field('ai', 'ai', 200), field('prompt', 'prompt', 4000, 7)),
    h('div', { class: 'foot' }, btn(t('act.save'), save, 'main', { id: 'edit-save', disabled: !fits() }), btn(t('act.cancel'), () => { U.edit = null; over() }, 'plain'))))
}

// ---------- the time spent looking at it ----------
const time = { id: null, saved: 0, extra: 0, at: Date.now(), on: false }
const secsOf = (d) => (time.id === d.id ? Math.max(time.saved + time.extra, d.secs) : d.secs)
function watch(d) {
  if (time.id !== d.id) Object.assign(time, { id: d.id, saved: d.secs, extra: 0 })
  time.saved = Math.max(time.saved, d.secs)
}
async function sendTime() {
  const secs = Math.floor(time.extra)
  if (!secs) return
  time.extra -= secs
  time.saved += secs
  try { await call('session.tick', { id: time.id, secs }) } catch (e) { console.error(e) }
}
setInterval(() => {
  const now = Date.now()
  const gap = (now - time.at) / 1000
  const on = R?.page === 'session' && D?.state === 'live' && TALKS.includes(D.kind) && app.active && !document.hidden
  // A long gap is the computer having slept.
  if (on && time.on && gap <= 60) time.extra += gap
  time.at = now
  time.on = on
  if (on && byId('clock')) byId('clock').textContent = clock(secsOf(D))
  if (time.extra >= 10) sendTime()
}, 1000)
document.addEventListener('visibilitychange', () => { if (document.hidden) sendTime() })

// ---------- the talk ----------
const pending = (d) => (U.sent && d.msgs.length === U.sentAt ? U.sent : null)
const mySaid = (d) => d.msgs.filter((m) => m.who === 'me').length
const answering = (d) => d.busy === 'say' || !!pending(d)

function talkStage(d) {
  const draft = `say-${d.id}`
  U.text ??= typed.get(draft) ?? (d.first === 'me' && !d.msgs.length ? startWith(d.prompt) : '')
  const waiting = answering(d)
  const failed = (d.error || d.cut) && !waiting
  const sendable = () => !answering(D) && !!U.text.trim()
  const send = async () => {
    if (!sendable()) return
    const text = U.text.trim()
    const mine = U
    Object.assign(U, { sent: text, sentAt: d.msgs.length, text: '', low: true })
    typed.delete(draft)
    draw()
    byId('say')?.focus()
    try { await call('session.say', { id: d.id, text }) } catch (e) {
      mine.text = mine.text ? `${text}\n${mine.text}` : text
      typed.set(draft, mine.text)
      sayError(e)
    }
    mine.sent = null
    if (U === mine) await load()
  }
  const type = (e) => {
    U.text = e.target.value
    U.text ? typed.set(draft, U.text) : typed.delete(draft)
    grow('say')
    byId('say-send').disabled = !sendable()
    byId('say-left').textContent = U.text.length > 1900 ? t('task.left', { n: 2000 - U.text.length }) : ''
  }
  return [
    stagebar(h('span', {}, t(`space.${d.kind}`)), d.left <= 5 && h('span', { class: 'small dim' }, t('play.left', { n: d.left })), h('span', { class: 'gap' }), timer(d), btn(t('play.end'), () => endPractice(d, mySaid(d) || pending(d)), 'stop s', { id: 'end' })),
    h('div', { class: 'talk', id: 'talk', tabindex: 0, 'data-scroll': 'talk', role: 'log', 'aria-label': t('result.log'), onscroll: (e) => { U.low = isLow(e.target); if (U.low) byId('new-words').hidden = true } },
      h('div', { class: 'in' },
        !d.msgs.length && !waiting && !failed && h('p', { class: 'hint' }, svg('chat', 30), t(d.first === 'me' ? 'task.me_first' : 'play.start_sub')),
        d.msgs.map((m) => saying(d, m)),
        pending(d) && saying(d, { who: 'me', text: pending(d) }),
        waiting && h('div', { class: 'said-by' }, face('ai'), h('b', {}, whoIs(d)), h('div', {}, dots(), slowLine(d))))),
    h('div', { class: 'typing' },
      h('div', { class: 'jump' }, btn(t('play.new'), () => { U.low = true; toEnd() }, 'main s', { id: 'new-words', hidden: true, after: 'down' })),
      h('div', { class: 'in' },
        d.off && !failed && !waiting && strip(t('play.off'), '', [btn(t('play.end'), () => endPractice(d, true), 'stop s'), btn(t('play.go_on'), () => act('session.on', { id: d.id }), 'plain s', { id: 'go-on' })], '', 'target'),
        failed && strip(failure(d), t('ai.chat'), [
          d.prompt && btn(t('ai.copy_prompt'), () => copyText(d.prompt), 'plain s'),
          d.from && btn(t('ai.paste'), () => go({ page: 'learn', course: d.from.course, unit: d.from.unit, paste: true }), 'plain s', { id: 'paste' }),
          btn(t('act.retry'), () => act('session.retry', { id: d.id }), 'main s', { id: 'retry' })]),
        h('div', { class: 'row' },
          h('textarea', { class: 'field', id: 'say', rows: 1, maxlength: 2000, placeholder: t('play.input'), 'aria-label': t('play.input'), value: U.text, oninput: type, onkeydown: (e) => { if (plainEnter(e)) { e.preventDefault(); send() } } }),
          btn(t('act.send'), send, 'main', { icon: 'send', id: 'say-send', disabled: !sendable() })),
        h('p', { class: 'under' }, h('span', {}, t('play.by_ai')), h('span', { id: 'say-left' })))),
  ]
}
/** The prompt goes into the box to be changed: the first place to change is picked out by `followTalk`. */
function startWith(prompt) { U.pickHole = true; return prompt }

const whoIs = (d) => d.ai || 'AI'
const face = (who) => h('span', { class: 'face' }, svg(who === 'me' ? 'user' : 'spark', 18))
/** One turn of the talk. In a `record` there is nothing to send again. */
function saying(d, m, record = false) {
  const me = m.who === 'me'
  return h('div', { class: `said-by${me ? ' me' : ''}`, 'data-id': m.id }, face(m.who),
    h('b', {}, me ? t('play.me') : whoIs(d),
      m.failed && !record && !d.busy && [chip(t('play.unsent'), 'bad'), link(t('play.resend'), () => act('session.retry', { id: d.id }), { class: 'small', id: 'resend' })],
      !me && icoBtn('copy', t('act.copy'), () => copyText(m.text), { small: true, class: 'copyit', id: m.id && `copy-${m.id}` })),
    h('div', { class: 'words' }, m.blocks?.length ? blocks(m.blocks) : m.text))
}

const isLow = (box) => box.scrollHeight - box.scrollTop - box.clientHeight < 60
const toEnd = () => { const box = byId('talk'); if (box) box.scrollTop = box.scrollHeight }
function followTalk(d, fresh) {
  const last = d.msgs.at(-1)?.id ?? 0
  const box = byId('say')
  if (fresh || !U.met) { U.met = true; U.low = true; box.focus() }
  if (U.low !== false) toEnd()
  else if (U.last < last) U.unread = true
  if (U.low !== false) U.unread = false
  byId('new-words').hidden = !U.unread
  U.last = last
  if (!U.pickHole) return
  U.pickHole = false
  const hole = /\[[^\]\n]{1,80}\]/.exec(U.text)
  box.focus()
  if (hole) box.setSelectionRange(hole.index, hole.index + hole[0].length)
  box.scrollTop = 0
}

/** Ends a talk or a story. With nothing said or chosen it asks first and leaves no result. */
async function endPractice(d, any) {
  if (!any && !await confirmAsk(t(d.kind === 'story' ? 'story.end_ask' : 'play.end_ask'), t('play.end_body'), t('play.end_yes'))) return
  await sendTime()
  if (any) { Object.assign(D, { state: 'scoring', busy: 'score', error: null, cut: false }); draw() }
  const r = await act('session.end', { id: d.id })
  if (r?.state !== 'closed') return
  if (d.kind === 'story') go({ page: 'ask', kind: 'story' })
  else backFrom(d)
}

// ---------- the result ----------
function halfGauge(score, label) {
  const len = Math.PI * 78
  // The arc runs from zero only the first time: a page is drawn many times.
  const seen = document.querySelector('.half')?.dataset.score === String(score)
  const arc = (stroke, more = '') => `<path class="arc${more ? ` run${seen ? ' still' : ''}` : ''}" d="M12 92A78 78 0 0 1 168 92" stroke="var(--${stroke})" stroke-width="13" ${more}/>`
  return h('div', { class: 'half', 'data-score': score, role: 'img', 'aria-label': `${label} ${pct(score)}` },
    drawn(`<svg width="180" height="104" viewBox="0 0 180 104">${arc('track')}${score > 0 ? arc(tone(score), `stroke-dasharray="${len}" stroke-dashoffset="${len * (1 - score / 100)}" style="--len:${len}"`) : ''}</svg>`),
    h('div', { class: 'in' }, h('b', { class: 'num' }, pct(score)), h('span', {}, label)))
}

const VERDICT = { yes: ['good', 'M20 6 9 17l-5-5'], some: ['mid', 'M5 12h14'], no: ['bad', 'M18 6 6 18M6 6l12 12'] }
const verdictMark = (v) => h('span', { class: `mark ${VERDICT[v][0]}` }, drawn(`<svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="3" stroke-linecap="round" stroke-linejoin="round"><path d="${VERDICT[v][1]}"/></svg>`, 'ico'))
/** Each goal with how it went and my own words that show it. */
const verdicts = (goals) => h('ul', { class: 'verdicts' }, goals.map((g) => h('li', { class: 'verdict' }, verdictMark(g.v),
  h('div', {}, h('span', {}, g.goal), g.quote && h('q', {}, g.quote)),
  h('span', { class: `small said-${g.v}` }, t(`goal.${g.v}`)))))

/** Grading by oneself: one of three for each goal. `value` is as long as `goals`, null where nothing is picked yet. */
const goalPicker = (goals, value, onchange) => h('ul', { class: 'verdicts picking' }, goals.map((goal, i) => h('li', { class: 'verdict' }, h('div', {}, goal),
  seg(value[i] ?? null, ['yes', 'some', 'no'].map((v) => [v, t(`goal.${v}`)]), (v) => onchange(goals.map((_, j) => (j === i ? v : value[j] ?? null))), goal, `goal-${i}`))))

const doneWords = (d) => t(`result.${d.kind === 'story' ? 'story' : d.kind === 'try' ? 'try' : 'role'}_done`)

function resultStage(d) {
  const waiting = d.state === 'scoring'
  const failed = waiting && !d.busy && (d.error || d.cut)
  const story = d.kind === 'story'
  const again = async () => { try { go({ page: 'session', id: (await call('session.again', { id: d.id })).id }) } catch (e) { sayError(e) } }
  const r = d.result
  const tab = U.tab ?? 'result'
  return [
    stagebar(!waiting && mark('done'), h('span', {}, waiting && !failed ? t(`space.${d.kind}`) : doneWords(d)), h('span', { class: 'gap' }), d.secs > 0 && h('span', { class: 'num dim', title: t('result.time') }, clock(secsOf(d))), !waiting && btn(t('result.again'), again, 'line s', { icon: 'again', id: 'again' })),
    h('div', { class: 'talk', 'data-scroll': `result-${tab}` }, h('div', { class: 'result' },
      failed ? selfGrade(d) : waiting ? resultBones(d) : [
        r?.score != null ? h('div', { class: 'scored' }, halfGauge(r.score, t(story ? 'result.story_score' : 'result.score')), r.by === 'me' && chip(t('task.by_me'), 'main')) : h('p', { class: 'dim middle' }, t('result.no_words')),
        h('div', { class: 'middle' }, seg(tab, [['result', t('result.tab')], ['log', t('result.log')]], (v) => { U.tab = v; draw() }, t('result.tab'), 'tab-result')),
        tab === 'log' ? logBox(d) : r && outcome(d, r),
      ])),
  ]
}

function outcome(d, r) {
  const story = d.kind === 'story'
  const submit = async () => {
    if (U.submitting) return
    U.submitting = true
    try {
      await call('task.send', { course: d.from.course, unit: d.from.unit, kind: 'chat', session: d.id })
      await go({ page: 'learn', course: d.from.course, unit: d.from.unit, sent: true })
      say(t('task.sent'))
    } catch (e) { sayError(e) }
    U.submitting = false
  }
  return [
    d.from && (d.submitted
      ? strip(t('result.submitted'), '', [btn(t('result.to_task'), () => backFrom(d), 'main s', { id: 'submit' })], '', 'check')
      : strip(t(r.score >= 70 ? 'result.submit_pass' : 'result.submit_low'), t('result.submit_sub'), [btn(t('result.submit'), submit, 'main s', { id: 'submit' })], '', 'task')),
    r.analysis && h('section', { class: 'box analysis' }, h('h3', {}, t('result.analysis')), h('p', {}, r.analysis)),
    (r.analysis || r.good.length > 0 || r.better.length > 0) && h('div', { class: 'pads' },
      h('section', { class: 'pad good' }, h('h3', {}, svg('check', 16), t('result.good')), r.good.length ? h('ul', {}, r.good.map((x) => h('li', {}, x))) : h('p', { class: 'dim' }, t('result.good_none'))),
      r.better.length > 0 && h('section', { class: 'pad better' }, h('h3', {}, svg('bulb', 16), t('result.better')), h('ul', {}, r.better.map((b) => h('li', {}, b.do, b.say && h('em', {}, h('q', {}, b.say))))))),
    r.goals.length > 0 && h('section', { class: 'box analysis' }, h('h3', {}, t('result.goals')), verdicts(r.goals)),
    story && h('section', { class: 'box analysis' }, h('h3', {}, t('result.picks')), h('ol', { class: 'picks' }, d.story.scenes.filter((s) => s.picked != null).map((s) => h('li', {}, h('span', { class: 'n' }, comma(s.n)), h('div', {}, h('b', {}, s.options[s.picked].title), s.remark && h('p', { class: 'dim' }, s.remark)))))),
  ]
}

/** The talk is kept, only its score is missing: ask again or grade it oneself. */
function selfGrade(d) {
  const can = d.goals.length > 0
  const value = U.self ?? []
  const all = can && d.goals.every((_, i) => value[i])
  return [
    strip(failure(d), t(can ? 'ai.score' : 'ai.story'), [
      can && !U.self && btn(t('task.self'), () => { U.self = []; draw() }, 'plain s', { id: 'self' }),
      btn(t('result.retry'), () => act('session.retry', { id: d.id }), 'main s', { id: 'retry' })]),
    U.self && h('section', { class: 'box analysis' }, h('h3', {}, t('task.self')), h('p', { class: 'small dim' }, t('task.self_sub')),
      goalPicker(d.goals, value, (v) => { U.self = v; draw() }),
      h('div', { class: 'center' }, btn(t('act.save'), () => act('session.self', { id: d.id, goals: value }), 'main', { id: 'self-save', disabled: !all }))),
    logBox(d),
  ]
}

const resultBones = (d) => [
  bone('width:180px;height:90px;margin:0 auto;border-radius:90px 90px 0 0'),
  h('div', { class: 'preparing' }, h('p', { class: 'dim', role: 'status' }, t('result.waiting')), slowLine(d)),
  h('div', { class: 'box analysis', 'aria-hidden': 'true' }, bone('width:80px;height:16px;margin-bottom:14px'), [100, 96, 60].map((w) => bone(`width:${w}%;height:12px;margin-top:10px`))),
  h('div', { class: 'pads', 'aria-hidden': 'true' }, h('div', { class: 'pad good', style: 'height:130px' }), h('div', { class: 'pad better', style: 'height:130px' })),
]

function logBox(d) {
  const save = () => keepFile(() => call('session.save', { id: d.id }))
  const fact = (name, value) => value && h('div', {}, h('dt', {}, name), h('dd', {}, value))
  const story = d.kind === 'story'
  return h('section', { class: 'box log' },
    h('header', {}, h('h3', {}, t('result.log')), h('span', { class: 'gap' }), btn(t('result.save'), save, 'plain s', { icon: 'download', id: 'log-save' })),
    h('dl', {}, fact(t('result.topic'), d.title || d.topic), fact(t('result.date'), when(d.at)), d.secs > 0 && fact(t('result.time'), clock(secsOf(d))), fact(t(story ? 'play.intro' : 'play.scene'), story ? d.intro : d.scene)),
    story
      ? h('div', { class: 'story' }, d.story?.scenes.map((s) => [h('p', {}, s.text), chosen(s)]))
      : h('div', { class: 'in' }, d.msgs.length ? d.msgs.map((m) => saying(d, m, true)) : h('p', { class: 'dim' }, t('result.no_words'))))
}

// ---------- endless questions ----------
let masterySeen = {}
/** `box` null draws the shape of it. The bar moves from what was seen last to what it is now. */
function masteryBox(box, id) {
  const n = box?.mastery ?? 0
  const from = masterySeen.id === id ? masterySeen.n : n
  masterySeen = { id, n }
  const fill = (value) => (start) => `${Math.max(0, Math.min(100, (value - start) * 5))}%`
  const bars = [0, 20, 40, 60, 80].map((start) => h('i', { style: `--w:${fill(from)(start)}` }))
  if (from !== n) requestAnimationFrame(() => requestAnimationFrame(() => bars.forEach((e, i) => e.style.setProperty('--w', fill(n)(i * 20)))))
  return h('section', { class: 'box mastery', role: 'status' },
    h('div', { class: 'bar' }, h('span', { class: 'small dim' }, t('drill.mastery')), h('button', { type: 'button', class: 'tip', 'aria-label': t('drill.how') }, svg('info', 14), h('span', { 'aria-hidden': 'true' }, t('drill.how'))),
      h('div', { class: 'five', 'aria-hidden': 'true' }, bars), h('strong', { class: `num${from < n ? ' rise' : from > n ? ' fall' : ''}` }, box ? pct(n) : '-')),
    h('div', { class: 'bar small dim' }, svg('check', 14), h('span', {}, t('drill.hits', { hits: box?.hits ?? 0, total: box?.total ?? 0 })), svg('bolt', 14), h('span', {}, t('drill.streak', { n: box?.streak ?? 0 }))))
}

/** Answers that are marked the moment one is pressed. `badge` puts a word on the right one. */
const picks = (q, onpick, { ids = null, badge = false } = {}) => q.options.map((o, i) => {
  const right = q.picked != null && o.id === q.answer
  const mine = q.picked === o.id
  const why = o.why ?? q.why
  return h('button', { type: 'button', class: `pick ${q.picked == null ? '' : right ? 'good' : mine ? 'bad' : 'off'}`, id: ids && `${ids}-${i + 1}`, disabled: q.picked != null, onclick: () => onpick(o.id) },
    h('span', { class: 'n' }, q.picked == null || !(right || mine) ? comma(i + 1) : svg(right ? 'check' : 'x', 13)),
    h('span', {}, o.text, right && (badge || !mine) && [' ', chip(t('drill.right'), 'good')]),
    mine && why && h('span', { class: 'why' }, why))
})

const questionBones = () => h('section', { class: 'box q', 'aria-hidden': 'true' }, bone('width:92%;height:14px'), bone('width:60%;height:14px;margin:10px 0 18px'), [1, 2, 3, 4].map(() => h('div', { class: 'pick' }, bone('width:24px;height:24px;border-radius:50%'), bone('width:80%;height:12px;align-self:center'))))

function drillStage(d) {
  const { question: q } = d.drill ?? {}
  const waiting = !q || U.passed === q.id
  const failed = waiting && !d.busy && (d.error || d.cut)
  const pick = async (option) => {
    if (U.picking === q.id) return
    U.picking = q.id
    await act('drill.pick', { id: d.id, question: q.id, option })
    U.picking = null
    byId('drill-next')?.focus()
  }
  const next = async () => {
    U.passed = q.id
    app.busy = true
    draw()
    if (!await act('drill.next', { id: d.id })) { U.passed = null; draw() }
    const box = document.querySelector('.play .talk')
    if (box) box.scrollTop = 0
  }
  const quit = async () => { try { await call('session.end', { id: d.id }) } catch (e) { console.error(e) } go({ page: 'space' }) }
  return [
    stagebar(h('span', {}, t('space.drill')), h('span', { class: 'gap' }), btn(t('drill.quit'), quit, 'plain s', { id: 'end' })),
    h('div', { class: 'gauge-top' }, masteryBox(d.drill, d.id)),
    h('div', { class: 'talk', 'data-scroll': 'drill' }, h('div', { class: 'drill' },
      failed && strip(failure(d), '', [btn(t('act.retry'), () => act('session.retry', { id: d.id }), 'main s', { id: 'retry' })]),
      waiting
        ? [questionBones(), !failed && h('div', { class: 'preparing' }, h('p', { class: 'dim', role: 'status' }, t('drill.making')), slowLine(d))]
        : [
          q.ready && h('p', { class: 'small dim fallback', role: 'status' }, svg('info', 14), h('span', {}, h('b', {}, t('ai.down')), ' ', t('ai.drill'))),
          h('section', { class: 'box q' }, h('header', {}, h('span', {}, q.ask), q.ready && chip(t('drill.ready'), 'main')), picks(q, pick, { ids: 'pick' })),
          q.picked != null && h('div', { class: 'center' }, btn(t('drill.go_on'), next, 'main', { id: 'drill-next' })),
        ])),
  ]
}

// ---------- a story to choose through ----------
const sceneBones = (art) => h('div', { class: 'scene', id: 'scene-next', 'aria-hidden': 'true' }, art && bone('width:100%;height:260px;border-radius:12px'), [100, 94, 98, 56].map((w) => bone(`width:${w}%;height:13px;margin-top:12px`)))
const choiceBones = () => h('div', { class: 'choices', 'aria-hidden': 'true' }, h('ol', {}, [1, 2, 3].map(() => h('li', {}, bone('height:64px;border-radius:8px')))), h('div', { class: 'center' }, bone('width:60px;height:18px')))
/** What was chosen and what is said about it. */
const chosen = (s) => s.picked != null && [
  h('p', { class: 'mychoice' }, h('span', { class: 'sr' }, `${t('play.me')}: `), s.options[s.picked].title),
  s.remark && h('p', { class: 'remark' }, svg('bulb', 18), h('span', {}, s.remark))]

function storyStage(d) {
  const { scenes } = d.story
  const now = scenes.at(-1)
  const open = now && now.picked == null
  const any = scenes.some((s) => s.picked != null)
  const failed = !open && !d.busy && (d.error || d.cut)
  const end = () => endPractice(d, any)
  const pick = async (option) => {
    if (U.choosing === now.n) return
    U.choosing = now.n
    app.busy = true
    if (!await act('story.pick', { id: d.id, n: now.n, option })) U.choosing = null
  }
  return [
    stagebar(h('span', {}, t('space.story')), h('span', { class: 'small dim num' }, t('story.step', { n: Math.max(1, Math.min(6, scenes.length)) }))),
    h('div', { class: 'talk', id: 'story', tabindex: 0, 'data-scroll': 'story', 'aria-label': d.title }, h('div', { class: 'story' },
      scenes.map((s) => [
        h('section', { class: 'scene', id: `scene-${s.n}` }, s.show_art && drawn(picture(s.art, s.n, true)), h('p', {}, s.text)),
        s.picked != null && h('div', { class: 'chose', id: `chose-${s.n}` }, chosen(s))]),
      !open && !failed && [sceneBones(!scenes.length), h('div', { class: 'preparing' }, h('p', { class: 'dim', role: 'status' }, t('story.making')), slowLine(d))])),
    failed
      ? h('div', { class: 'choices' }, strip(failure(d), t('ai.story'), [any && btn(t('story.finish_here'), end, 'plain s', { id: 'end' }), btn(t('act.retry'), () => act('session.retry', { id: d.id }), 'main s', { id: 'retry' })]))
      : open
        ? h('div', { class: 'choices' },
          h('ol', {}, now.options.map((o, i) => h('li', {}, h('button', { type: 'button', id: `choice-${i + 1}`, onclick: () => pick(i) }, h('b', {}, h('i', {}, comma(i + 1)), h('span', {}, o.title)), h('span', {}, o.line))))),
          h('div', { class: 'center' }, link(t('story.end'), end, { class: 'small', id: 'end' })))
        : choiceBones(),
  ]
}

/** The new scene comes to the top, or my choice above it when both fit. */
function followStory(d, fresh) {
  const { scenes } = d.story
  const last = scenes.at(-1)
  const step = `${scenes.length}-${last?.picked ?? ''}`
  if (U.step === step) return
  U.step = step
  const open = last?.picked == null
  const turn = byId(`chose-${(open ? scenes.at(-2) : last)?.n}`)
  if (!turn) return
  const box = byId('story')
  const scene = byId(`scene-${last.n}`)
  const fits = scene.getBoundingClientRect().bottom - turn.getBoundingClientRect().top <= box.clientHeight - 40
  const to = open && !fits ? scene : turn
  const calm = fresh || matchMedia('(prefers-reduced-motion: reduce)').matches
  box.scrollTo({ top: box.scrollTop + to.getBoundingClientRect().top - box.getBoundingClientRect().top - 20, behavior: calm ? 'instant' : 'smooth' })
}

function forgetTopic(kind) { typed.delete(`ask-${kind}`) }

return { goalPicker, verdicts, halfGauge, startPractice, picks, questionBones, grow, plainEnter, forgetTopic }
})()
