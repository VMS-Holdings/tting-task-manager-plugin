// What a deck is made from: a topic, a pasted text or a document, and how many slides in which shape and language.
// The same form stands on the page for something new and over an outline, where it makes the outline again.
const MAKE = (() => {
const RATIO = { '16:9': 'wide', '4:3': 'classic', grow: 'grow' }
const letters = (s) => { let n = 0; for (const _ of s) n++; return n }
const deckLang = () => START.langs.includes(lang) ? lang : 'en'

/** One form: `texts` are what was written for each way, `sent` is what the plugin has. `host` draws it: { draw, done(id, answer), saved(draft) }. */
function fresh(way = 'topic', host = {}) {
  return { id: 0, rev: 0, way, texts: { topic: '', text: '' }, source: '', url: '', set: { count: 8, ratio: '16:9', lang: deckLang(), split: 'auto', handling: 'rewrite' }, sent: null, info: null, busy: null, error: '', read: null, taken: null, got: '', cut: null, ideas: pickIdeas([]), host, wait: Promise.resolve(), timer: 0 }
}
function from(d, host = {}) {
  const m = fresh(d.way === 'topic' ? 'topic' : 'text', host)
  Object.assign(m, { id: d.id, rev: d.rev, info: d, source: d.source })
  m.texts[m.way] = d.input
  m.set = { count: d.wanted, ratio: d.ratio, lang: d.lang, split: d.split, handling: d.handling }
  m.sent = values(m)
  return m
}
function pickIdeas(now) {
  const rest = START.ideas.filter((x) => !now.includes(x))
  for (let i = rest.length - 1; i > 0; i--) { const j = Math.floor(Math.random() * (i + 1)); [rest[i], rest[j]] = [rest[j], rest[i]] }
  return rest.slice(0, 6)
}
const kind = (m) => m.way === 'topic' ? 'topic' : 'text'
const text = (m) => m.texts[kind(m)]
/** What is kept. An empty field does not take the place of what is written in the other one. */
function values(m) {
  const other = m.way === 'topic' ? 'text' : 'topic'
  const from = !text(m).trim() && m.texts[other].trim() ? other : kind(m)
  return { way: from === 'topic' ? 'topic' : m.source ? 'file' : 'text', input: m.texts[from], source: from === 'topic' ? '' : m.source, ...m.set }
}

function later(m) {
  clearTimeout(m.timer)
  m.timer = setTimeout(() => save(m).catch(sayError), 800)
}
/** Keeps what is written. An empty form is not kept. */
function save(m) {
  clearTimeout(m.timer)
  const work = async () => {
    const now = values(m)
    const set = Object.fromEntries(Object.entries(now).filter(([k, v]) => m.sent?.[k] !== v))
    if (!Object.keys(set).length || (!m.id && !now.input.trim())) return
    if (m.made && !now.input.trim()) {
      await call('draft.delete', { id: m.id })
      return void Object.assign(m, { id: 0, rev: 0, made: false, sent: null, info: null })
    }
    let d
    try { d = await call('draft.save', { id: m.id, rev: m.rev, set }) } catch (e) {
      if (!m.id || !String(e?.message ?? e).includes('changed_elsewhere')) throw e
      d = await call('draft.save', { id: m.id, rev: (await call('draft.get', { id: m.id })).rev, set })
    }
    if (!d) return Object.assign(m, { id: 0, rev: 0, sent: null, info: null })
    Object.assign(m, { made: m.made || !m.id, id: d.id, rev: d.rev, sent: now, info: d })
    m.host.saved?.(d)
    under(m)
  }
  return (m.wait = m.wait.catch(() => {}).then(work))
}
const stopRead = (m) => { m.read?.stop?.(); m.read = null }
/** False when what is written could not be kept: then the person stays with it, or leaves it on purpose. */
async function leave(m, anyway = () => goTo('')) {
  try { if (!m.gone) await save(m) } catch (e) {
    say(`${t('make.not_kept')} ${errorText(e)}`, { error: true, act: [t('outline.leave_anyway'), () => { m.gone = true; anyway() }], ms: 8000 })
    return false
  }
  stopRead(m)
}

function why(m) {
  const n = letters(text(m)), most = START.limits[kind(m)]
  if (!text(m).trim()) return t(m.way === 'topic' ? 'make.no_topic' : 'make.no_text')
  return n > most ? t('make.over', { n: n - most }) : ''
}
async function outline(m, ai) {
  if (m.busy || why(m)) return
  Object.assign(m, { busy: ai ? 'ai' : 'plain', error: '' })
  under(m)
  try {
    if (await m.host.before?.() === false) { m.busy = null; return under(m) }
    await save(m)
    const answer = await call('draft.outline', { id: m.id, ai })
    m.gone = true
    await m.host.done(m.id, answer)
  } catch (e) { m.error = errorText(e) }
  m.busy = null
  under(m)
}
function go(m) {
  const no = why(m)
  const plain = m.way !== 'topic' && m.set.handling === 'keep'
  const ai = START.model && !plain
  const again = !!m.host.loses
  const mark = (which, icon) => m.busy === which ? spin() : icon && svg(icon)
  return [
    m.error && h('p', { class: 'trouble', role: 'alert' }, svg('warn'), h('span', {}, m.error)),
    h('div', { class: 'go' },
      again && h('span', { class: 'hint' }, t('make.loses')),
      ai && btn([mark('ai', 'spark'), t(m.error ? 'make.outline_retry' : again ? 'make.outline_again' : 'make.outline')], () => outline(m, true), 'accent big', { id: 'outline-ai', disabled: !!no || !!m.busy }),
      btn([mark('plain'), t(plain ? 'make.to_outline' : 'make.outline_plain')], () => outline(m, false), ai ? 'quiet big' : 'accent big', { id: 'outline-plain', disabled: !!no || !!m.busy }),
      no && h('span', { class: text(m).trim() ? 'bad' : 'hint' }, no)),
    !no && h('p', { class: 'hint sent' }, t(ai ? 'make.sent' : plain ? 'make.no_ai_needed' : 'make.no_model')),
  ]
}

const select = (m, name, label, choices) => {
  const el = h('select', { 'aria-label': label, onchange: (e) => { m.set[name] = e.target.value; later(m); m.host.draw() } }, choices.map(([v, words]) => h('option', { value: v }, words)))
  el.value = m.set[name]
  return h('span', { class: 'pill' }, el)
}
async function step(m, by, typed = null) {
  const input = byId('count')
  try {
    // One after the other, so that quick presses count each.
    await (m.counting = (m.counting ?? Promise.resolve()).then(async () => { m.set.count = (await call('count.step', { count: m.set.count, by, typed })).count }))
  } catch (e) { m.counting = null; sayError(e) }
  if (input?.isConnected) input.value = m.set.count
  later(m)
}
function pills(m) {
  const mine = m.way !== 'topic' && m.set.split === 'mine'
  return h('div', { class: 'settings' },
    !mine && h('span', { class: 'pill' },
      h('button', { type: 'button', 'aria-label': t('make.fewer'), title: t('make.fewer'), onclick: () => step(m, -1) }, svg('minus', 14)),
      h('input', { id: 'count', class: 'num', inputmode: 'numeric', maxlength: 4, value: m.set.count, 'aria-label': t('make.count'), onfocus: (e) => e.target.select(), onchange: (e) => step(m, 1, e.target.value), onkeydown: (e) => { if (entered(e)) e.target.blur() } }),
      h('span', { class: 'unit' }, t('make.unit')),
      h('button', { type: 'button', 'aria-label': t('make.more'), title: t('make.more'), onclick: () => step(m, 1) }, svg('plus', 14))),
    select(m, 'ratio', t('make.ratio'), START.ratios.map((r) => [r, t(`ratio.${RATIO[r]}`)])),
    select(m, 'lang', t('make.lang'), START.langs.map((l) => [l, t(`lang.${l}`)])))
}
/** What stands below the text changes with every letter, and the text field itself stays. */
function under(m) {
  if (!m.under || m.way === 'file') return
  const nodes = (m.way === 'topic' ? underTopic(m) : underText(m)).flat(Infinity).filter(Boolean)
  const draw = () => m.under.replaceChildren(...nodes)
  if (m.under.contains(document.activeElement)) drawAround(draw)
  else draw()
}
function underTopic(m) {
  if (!m.texts.topic.trim()) return m.host.empty ? [m.host.empty()] : [
    h('div', { class: 'ideas' }, m.ideas.map((x) => h('button', { type: 'button', class: 'idea', onclick: () => { write(m, x); m.area.focus() } }, svg('bulb'), h('span', {}, x)))),
    h('div', { class: 'go' }, btn([svg('shuffle'), t('make.other_ideas')], () => { m.ideas = pickIdeas(m.ideas); under(m) }, 'quiet'))]
  return [
    readingLine(m),
    letters(m.texts.topic) > START.limits.topic && h('div', { class: 'offer' }, h('span', {}, t('make.topic_long')), btn(t('make.move'), () => {
      m.texts.text = m.texts.topic
      m.texts.topic = ''
      m.source = ''
      m.host.way('text')
    })),
    go(m)]
}
function underText(m) {
  const n = letters(m.texts.text), most = START.limits.text
  const pair = (label, name, choices) => h('div', { class: 'pair' }, h('span', { class: 'label' }, label), segment(label, choices.map((v) => [v, t(`make.${name}_${v}`)]), m.set[name], (v) => { m.set[name] = v; m.info = null; later(m); m.host.draw() }))
  return [
    h('div', { class: 'under' },
      h('span', { class: (n > most ? 'bad' : 'hint') + ' num' }, t('make.letters', { n, most })),
      h('span', { class: 'hint' }, t('make.cut_hint')),
      m.source && h('span', { class: 'hint line1', title: m.source }, t('make.from', { name: m.source }))),
    m.cut && h('p', { class: 'offer' }, svg('info'), h('span', {}, t('make.cut', m.cut))),
    readingLine(m), takenOffer(m),
    m.info?.ask_split > 0 && m.set.split === 'mine' && h('div', { class: 'offer' }, h('span', {}, t('make.ask_split', { n: m.info.ask_split })), btn(t('make.do_split'), () => { m.set.split = 'auto'; m.info = null; later(m); m.host.draw() })),
    h('div', { class: 'pairs' }, pair(t('make.handling'), 'handling', ['rewrite', 'shorten', 'keep']), pair(t('make.split'), 'split', ['auto', 'mine'])),
    h('p', { class: 'hint' }, t(`make.handling_${m.set.handling}_desc`)),
    pills(m), go(m)]
}
function grow(area) {
  if (!area.classList.contains('topic') || !area.isConnected) return
  area.style.height = 'auto'
  area.style.height = `${area.scrollHeight + 2}px`
}
function write(m, words) {
  m.texts[kind(m)] = words
  m.error = ''
  if (m.area.value !== words) m.area.value = words
  grow(m.area)
  later(m)
  under(m)
}
function area(m) {
  const topic = m.way === 'topic'
  const el = h('textarea', {
    id: topic ? 'topic' : 'source', class: topic ? 'topic' : 'source', rows: topic ? 1 : null, value: text(m),
    'aria-label': t(topic ? 'make.topic_label' : 'make.source_label'), placeholder: t(topic ? (m.host.empty ? 'make.topic_first' : 'make.topic_hint') : 'make.source_hint'),
    oninput: () => { if (!topic) m.cut = null; write(m, el.value) },
    onkeydown: (e) => { if (topic && entered(e) && !e.shiftKey) { e.preventDefault(); outline(m, START.model) } },
  })
  return el
}
/** The form for the way that is chosen. */
function form(m) {
  if (m.way === 'file') return fileForm(m)
  if (m.areaOf !== kind(m) || m.areaLang !== lang) Object.assign(m, { area: area(m), areaOf: kind(m), areaLang: lang })
  m.under = h('div', { class: 'below' })
  queueMicrotask(() => grow(m.area))
  under(m)
  return [m.way === 'topic' && !m.host.empty && pills(m), m.area, m.under]
}

function fileForm(m) {
  const r = m.read
  if (r && !r.error) return h('div', { class: 'reading', role: 'status' }, h('p', { class: 'line1' }, r.name), h('div', { class: 'bar' }, h('i', { style: `width:${Math.round(r.at * 100)}%` })),
    h('p', { class: 'hint' }, t(r.job ? 'make.reading' : 'make.sending')), btn([svg('stop'), t('common.stop')], () => { stopRead(m); m.host.draw() }))
  const input = h('input', { type: 'file', id: 'file', hidden: true, tabindex: -1, accept: '.pptx,.docx,.pdf,.txt,.md,.ppt,.doc', 'aria-label': t('make.file_pick'), onchange: (e) => takeFiles(m, [...e.target.files]) })
  const zone = h('button', { type: 'button', class: 'drop', id: 'pick-file', onclick: () => input.click(),
    ondragover: (e) => { e.preventDefault(); zone.classList.add('over') }, ondragleave: () => zone.classList.remove('over'),
    ondrop: (e) => { e.preventDefault(); zone.classList.remove('over'); takeFiles(m, [...e.dataTransfer.files]) } },
  svg('in', 28), h('b', {}, t('make.file_drop')), h('span', { class: 'hint' }, t('make.file_kinds')))
  const url = h('input', { class: 'field', id: 'url', type: 'url', value: m.url, placeholder: 'https://', 'aria-label': t('make.url'), oninput: (e) => { m.url = e.target.value }, onkeydown: (e) => { if (entered(e)) takePage(m) } })
  return [
    r?.error && h('div', { class: 'trouble', role: 'alert' }, svg('warn'), h('span', {}, h('b', { class: 'line1' }, r.name), r.error), btn(t('make.paste_instead'), () => { m.read = null; m.host.way('text') })),
    zone, input,
    h('div', { class: 'web' }, h('label', { for: 'url' }, t('make.url')), h('div', { class: 'pair' }, url, btn([svg('web'), t('make.url_take')], () => takePage(m), '', { id: 'take-url' }))),
  ]
}
/** Reads a document; its words come into the text field, where the person sees them first. `files`: of the browser, or { path, name, size } of the app. */
function takeFiles(m, files) {
  const [file] = files
  if (!file) return
  if (files.length > 1) say(t('make.first_only', { name: file.name }))
  read(m, file.name, async (r) => {
    if (file.size > START.limits.file) throw new Error('make.file_big')
    if (file.path) return call('file.read', { path: file.path, name: file.name })
    const sent = await sendFile(file, (part) => { r.at = part / 2; if (m.read === r) m.host.draw(); return m.read === r })
    return sent && call('file.read', { ...sent, name: file.name })
  })
}
function takePage(m) {
  const url = m.url.trim()
  if (!url) return byId('url')?.focus()
  read(m, url, () => call('page.read', { url }))
}
/** Shows the words of a document in the text field. What the person has written there stays, and they say what becomes of the two. */
function took(m, taken) {
  const old = m.texts.text
  if (old.trim() && old !== m.got) m.taken = taken
  else putText(m, taken.words, taken)
  if (m.way === 'topic' && m.texts.topic.trim()) {
    m.host.draw()
    return say(t('make.taken_ready', { name: taken.name }), { act: [t('make.look'), () => m.host.way('text')], ms: 8000 })
  }
  showText(m)
}
function putText(m, words, { name, cut }) {
  Object.assign(m, { source: name, cut, got: words, taken: null, error: '' })
  m.texts.text = words
  if (m.areaOf === 'text') m.area.value = words
  later(m)
}
const showText = (m) => m.way === 'text' ? m.host.draw() : m.host.way('text')
function takenOffer(m) {
  const { taken } = m
  if (!taken) return null
  const was = { words: m.texts.text, name: m.source, cut: m.cut }
  const undo = (said) => say(said, { act: [t('common.undo'), () => { putText(m, was.words, was); Object.assign(m, { taken, got: '' }); showText(m) }], ms: 8000 })
  return h('div', { class: 'offer taken' }, svg('doc'), h('span', {}, h('b', {}, t('make.taken', { name: taken.name })), h('span', { class: 'hint line2' }, taken.words.slice(0, 300))),
    btn(t('make.taken_add'), () => { putText(m, `${was.words.trimEnd()}\n\n---\n\n${taken.words}`, taken); m.got = ''; showText(m); undo(t('make.taken_added')) }, 'slim', { id: 'taken-add' }),
    btn(t('make.taken_replace'), () => { putText(m, taken.words, taken); showText(m); undo(t('make.taken_replaced')) }, 'slim', { id: 'taken-replace' }),
    btn(t('make.taken_drop'), () => { m.taken = null; under(m) }, 'slim quiet', { id: 'taken-drop' }))
}
/** A document is still being read while the person writes in another field. */
const readingLine = (m) => m.read && !m.read.error && h('div', { class: 'offer', role: 'status' }, spin(), h('span', {}, t('make.reading_of', { name: m.read.name })), btn(t('common.stop'), () => { stopRead(m); m.host.draw() }, 'slim'))
async function read(m, name, begin) {
  if (m.read && !m.read.error) return say(t('make.still_reading', { name: m.read.name }), { error: true })
  const r = m.read = { name, at: 0, job: false, error: '', stop: null }
  const failed = (e) => {
    r.error = String(e?.message ?? e).includes('make.file_big') ? t('make.file_big') : errorText(e)
    if (m.read !== r) return
    m.host.draw()
    if (m.way !== 'file') say(`${name}: ${r.error}`, { error: true, ms: 7000 })
  }
  m.host.draw()
  try {
    const begun = await begin(r)
    if (!begun?.job) return
    const key = begun.job.key ?? begun.job
    if (m.read !== r) return void call('job.stop', { key }).catch(console.error)
    r.job = true
    const unwatch = watchJob(key, (job) => {
      if (m.read !== r) return
      if (job?.state === 'running') { r.at = job.total ? 0.5 + job.done / job.total / 2 : 0.6; return m.host.draw() }
      if (job?.state !== 'done') return job?.state === 'stopped' ? (stopRead(m), m.host.draw()) : failed(job?.error || 'error.failed')
      m.read = null
      const { text: words, cut_from: all } = job.result
      took(m, { name, words, cut: all ? { n: letters(words), all } : null })
    })
    r.stop = () => { unwatch(); call('job.stop', { key }).catch(console.error) }
  } catch (e) { failed(e) }
}

/** The whole page for something new, and for a draft that has no outline yet. */
function page(m) {
  const ways = segment(t('make.way'), [['topic', t('make.way_topic')], ['text', t('make.way_text')], ['file', t('make.way_file')]], m.way, (w) => m.host.way(w), { ids: { topic: 'way-topic', text: 'way-text', file: 'way-file' } })
  put('app', h('div', { class: 'screen wash' },
    h('div', { class: 'make-top' }, btn([svg('back'), t('common.back')], () => goTo(''), 'quiet', { id: 'back' })),
    h('div', { class: 'scroll', id: 'scroll' }, h('div', { class: 'make', id: 'make' }, h('div', { class: 'hero' }, h('h1', {}, t('make.title'))), h('div', { class: 'way' }, ways), form(m)))))
}
const focus = (m) => { if (m.way !== 'file') { m.area.focus({ preventScroll: true }); m.area.setSelectionRange(m.area.value.length, m.area.value.length) } }

/** A form begun on another screen, which goes on here. */
let carried = null
return { fresh, from, form, page, focus, leave, save, takeFiles, outline, RATIO, carry(m) { carried = m }, carried() { const m = carried; carried = null; return m } }
})()

SCREENS.new = (() => {
let m = null
const WAYS = ['topic', 'text', 'file']
const draw = () => MAKE.page(m)
return {
  open(way) {
    const host = { draw: () => drawAround(draw), way: (w) => goTo(`new/${w}`), done: (id, answer) => { SCREENS.drafts.arrived(id, answer); return goTo(`drafts/${id}`, true) } }
    m = MAKE.carried() ?? MAKE.fresh('topic')
    Object.assign(m, { way: WAYS.includes(way) ? way : 'topic', host, areaOf: '' })
    draw()
    MAKE.focus(m)
    if (SCREENS.new.waiting) { MAKE.takeFiles(m, SCREENS.new.waiting); SCREENS.new.waiting = null }
  },
  turn(way) {
    if (!m || !WAYS.includes(way) || m.gone) return
    m.way = way
    draw()
    MAKE.focus(m)
    return true
  },
  draw: () => draw(),
  leave: () => MAKE.leave(m),
  files(items) { m.way = 'file'; goTo('new/file'); draw(); MAKE.takeFiles(m, items) },
}
})()
