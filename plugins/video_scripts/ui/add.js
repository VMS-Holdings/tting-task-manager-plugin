// Where ideas come from: typed, borrowed from a video or a channel, planned in the calendar, or made. And an idea turned into a script.

/** The one request that runs: { method, args, count, quiet, done }. It goes on when the person leaves the page. */
let MAKING = null
/** { job, text } of the last one that failed, until it is closed or runs again. */
let FAILED = null
/** What is typed stays until it has worked. */
const newAdd = {
  hand: () => ({ title: '', topic: '', angle: '', emoji: '' }),
  video: () => ({ url: '', transcript: '', count: 3, seen: null }),
  channel: () => ({ url: '', titles: '', paste: false, count: 10, seen: null }),
  make: () => ({ count: 10, wish: '', about: '' }),
}
/** The calendar has a list to show. One that never answered has none. */
const planned = () => ADD.calendar.state === 'ok' || (ADD.calendar.state === 'late' && !!ADD.calendar.read_on)
const ADD = { tab: 'by_hand', busy: false, error: null, hand: newAdd.hand(), video: newAdd.video(), channel: newAdd.channel(), make: newAdd.make(), calendar: { state: 'none', rows: [] }, picked: new Set() }

/** Answers whether it worked. */
async function startMaking(job) {
  if (MAKING) return false
  FAILED = null
  MAKING = job
  refresh()
  let ok = false
  try {
    const { ids, asked } = await call(job.method, job.args)
    ok = true
    job.done?.()
    if (!job.quiet) say(ids.length < asked ? t('ideas.added_some', { asked, n: ids.length }) : t('ideas.added', { n: ids.length }))
  } catch (e) {
    FAILED = { job, text: /error\.no_ai/.test(e.message) ? t('ideas.failed') : errorText(e) }
  }
  MAKING = null
  await refresh()
  return ok
}
async function addTitles(ideas) {
  try {
    const { ids } = await call('idea.add', { channel: S.channel?.id ?? null, ideas })
    ADD.hand = newAdd.hand()
    TYPED.field = null
    say(t('ideas.added', { n: ids.length }))
    await refresh()
    return true
  } catch (e) { sayError(e); return false }
}

const MOST_TITLES = 50, TITLE = 255
const tooMany = (text) => lines(text).length > MOST_TITLES
const lines = (text) => text.split('\n').map((x) => x.trim()).filter(Boolean)
const isAddress = (text) => /^(https?:\/\/|www\.|m\.|youtu\.be\/|youtube\.com\/|@)\S+$/i.test(text.trim())
const countPick = (value, options, onpick, id) => h('div', { class: 'field' }, h('span', { class: 'fieldname' }, t('add.how_many')), h('div', { class: 'seg counts', role: 'group', id, 'aria-label': t('add.how_many') }, options.map((n) => h('button', { type: 'button', 'aria-pressed': n === value, onclick: () => onpick(n) }, comma(n)))))
const errorNote = (text) => text && h('div', { class: 'note err', role: 'alert' }, svg('triangle-alert'), h('span', {}, text))

// ---------- the dialog that adds ----------
let addLayer = null
async function drawAdd() {
  await TYPED.composing
  if (LAYERS.includes(addLayer)) addLayer.draw()
}
const setLabel = (button, text) => { button.querySelector('span:not(.ico, .spin)').textContent = text }

function openAdd(tab = 'by_hand') {
  Object.assign(ADD, { tab, error: null })
  addLayer = open((l) => {
    const tabs = ['by_hand', 'by_video', 'by_channel', planned() && 'by_calendar'].filter(Boolean)
    return [
      dialogTop(l, t('add.title')),
      h('div', { class: 'seg tabs', role: 'tablist' }, tabs.map((x) => h('button', { type: 'button', role: 'tab', id: `add-${x}`, 'aria-selected': ADD.tab === x, 'aria-controls': 'add-body', onclick: () => { Object.assign(ADD, { tab: x, error: null }); l.draw() } }, t(`add.${x}`)))),
      h('div', { class: 'form', id: 'add-body', role: 'tabpanel', 'aria-labelledby': `add-${ADD.tab}` }, ADD_TABS[ADD.tab](l)),
    ]
  }, { label: t('add.title') })
  const box = addLayer.box
  box.querySelector('#add-body textarea, #add-body input')?.focus()
  call('calendar.planned').then((got) => { ADD.calendar = got; if (planned()) drawAdd() }, console.error)
}

const ADD_TABS = {
  by_hand(l) {
    const a = ADD.hand
    const many = () => Math.min(50, lines(a.title).length)
    const send = async () => {
      if (!many() || ADD.busy) return
      const all = lines(a.title)
      const ideas = all.length > 1 ? all.slice(0, 50).map((title) => ({ title })) : [{ ...a, title: all[0] }]
      ADD.busy = true
      go.disabled = true
      const ok = await addTitles(ideas)
      ADD.busy = false
      if (ok && all.length > 50) ADD.hand.title = all.slice(50).join('\n')
      if (ok && all.length <= 50) l.close(true)
      else drawAdd()
    }
    const changed = () => { setLabel(go, t('add.submit', { n: many() })); go.disabled = !many(); rest.hidden = many() > 1 }
    const go = btn(t('add.submit', { n: many() }), send, 'main', { id: 'add-go', disabled: !many() })
    const rest = h('div', { class: 'form', hidden: many() > 1 },
      field(t('add.topic'), h('textarea', { rows: 2, maxlength: 5000, value: a.topic, oninput: (e) => { a.topic = e.target.value } })),
      h('div', { class: 'pair' },
        field(t('add.angle'), h('input', { maxlength: 1000, value: a.angle, placeholder: t('add.angle_hint'), oninput: (e) => { a.angle = e.target.value } })),
        field(t('add.emoji'), h('input', { value: a.emoji, onchange: (e) => { a.emoji = e.target.value = oneEmoji(e.target.value) } }))))
    return [
      field(t('add.idea_title'), h('textarea', { id: 'add-title', rows: 2, value: a.title, placeholder: t('ideas.empty_example'), oninput: (e) => { a.title = e.target.value; changed() }, onkeydown: (e) => { if (e.key === 'Enter' && !e.shiftKey && !inLetter(e)) { e.preventDefault(); send() } } }), t('add.title_hint')),
      rest,
      h('div', { class: 'go' }, h('span', { class: 'gap' }), go),
    ]
  },
  by_video() {
    const a = ADD.video
    return [
      h('p', { class: 'hint' }, t('common.sent')),
      field(t('add.video'), addressInput(a, 'video-url'), t('add.video_hint')),
      a.seen && h('div', { class: 'found' }, a.seen.videos.map(foundVideo)),
      field(t('add.transcript'), h('textarea', { rows: 3, maxlength: 100000, value: a.transcript, oninput: (e) => { a.transcript = e.target.value } })),
      countPick(a.count, [1, 3, 5], (n) => { a.count = n; drawAdd() }, 'video-count'),
      errorNote(ADD.error),
      borrowButtons(a, () => isAddress(a.url), () => ({ kind: 'video', videos: a.seen?.videos ?? [], titles: a.seen ? [] : [a.url.trim().slice(0, TITLE)].filter(Boolean), transcript: a.transcript.trim(), name: a.seen?.name ?? '' })),
    ]
  },
  by_channel() {
    const a = ADD.channel
    const s = a.seen
    return [
      h('p', { class: 'hint' }, t('common.sent')),
      field(t('add.channel'), addressInput(a, 'channel-url'), t('add.channel_hint')),
      s && h('div', { class: 'found' }, h('div', { class: 'line' }, face(s.name), h('b', { class: 'cut1' }, s.name), h('span', { class: 'hint' }, t('add.channel_found', { n: s.count }))),
        h('h3', { class: 'hint' }, t('add.best')), s.videos.slice(0, 3).map(foundVideo), s.few && h('p', { class: 'hint' }, t('add.few'))),
      !s && (a.paste
        ? field(t('add.titles'), h('textarea', { id: 'channel-titles', rows: 4, value: a.titles, oninput: (e) => { const had = !!lines(a.titles).length, many = tooMany(a.titles); a.titles = e.target.value; if (many || tooMany(a.titles) || had !== !!lines(a.titles).length) drawAdd() } }), t('add.titles_hint'))
        : h('div', {}, btn(t('add.paste_instead'), () => { a.paste = true; drawAdd().then(() => byId('channel-titles')?.focus()) }, 'small quiet', { icon: 'list' }))),
      countPick(a.count, [3, 10, 20], (n) => { a.count = n; drawAdd() }, 'channel-count'),
      errorNote(ADD.error ?? (!s && tooMany(a.titles) ? t('add.too_many_titles', { n: lines(a.titles).length }) : null)),
      borrowButtons(a, () => !lines(a.titles).length, () => ({ kind: 'channel', videos: s?.videos ?? [], titles: s ? [] : lines(a.titles).map((x) => x.slice(0, TITLE)), transcript: '', name: s?.name ?? (isAddress(a.url) ? a.url.trim() : '') })),
    ]
  },
  by_calendar(l) {
    const { state, rows, read_on } = ADD.calendar
    const ids = rows.filter((x) => ADD.picked.has(x.id)).map((x) => x.id)
    const send = async () => {
      if (ADD.busy) return
      ADD.busy = true
      go.disabled = true
      try {
        const got = await call('calendar.take', { channel: S.channel?.id ?? null, ids })
        ADD.picked.clear()
        l.close(true)
        say(t('ideas.added', { n: got.ids.length }))
        refresh()
      } catch (e) { ADD.error = errorText(e) } finally { ADD.busy = false }
      drawAdd()
    }
    const go = btn(t('add.submit', { n: ids.length }), send, 'main', { id: 'add-go', disabled: !ids.length || ADD.busy })
    return [
      h('p', { class: 'hint' }, t('add.calendar_hint'), state === 'late' && read_on && ` ${t('add.calendar_old', { date: day(new Date(read_on)) })}`),
      rows.length ? h('ul', { class: 'plans', id: 'plans' }, rows.map((x) => h('li', { 'data-id': x.id }, h('label', {},
        h('input', { type: 'checkbox', 'aria-label': t('add.calendar_pick', { title: x.title }), checked: ADD.picked.has(x.id), onchange: (e) => { ADD.picked[e.target.checked ? 'add' : 'delete'](x.id); drawAdd() } }),
        h('span', { class: 'gap' }, h('b', { class: 'cut2' }, x.title), h('span', { class: 'hint' }, [day(new Date(x.at)), ...x.channels].join(' · '))))))) : h('p', { class: 'soft' }, t('add.calendar_empty')),
      errorNote(ADD.error),
      h('div', { class: 'go' }, h('span', { class: 'gap' }), go),
    ]
  },
}
const foundVideo = (v, n) => h('div', { class: 'line one' }, videoThumb(v, n), h('span', { class: 'gap' }, h('b', { class: 'cut2' }, v.title), h('span', { class: 'hint cut1' }, [v.channel, v.views != null ? t('idea.views', { n: v.views }) : t('idea.no_views')].filter(Boolean).join(' · '))), v.times != null && h('strong', { class: 'times num', title: t(`strength.${v.strength}`) }, timesText(v.times)))
/** The buttons below follow what is in the field, so they are drawn again when its kind changes. */
function addressInput(a, id) {
  const kind = () => `${!a.url.trim()}${isAddress(a.url)}`
  return h('input', { id, value: a.url, autocomplete: 'off', spellcheck: 'false', oninput: (e) => {
    const was = kind(), had = a.seen
    if (a.url === e.target.value) return
    a.url = e.target.value
    a.seen = null
    if (had || ADD.error || was !== kind()) { ADD.error = null; drawAdd() }
  }, onkeydown: (e) => { if (e.key === 'Enter' && !inLetter(e)) { e.preventDefault(); (byId('look') ?? byId('model-go'))?.click() } } })
}
/** First what was found, and only then a request to the AI. */
function borrowButtons(a, mustLook, what) {
  if (!a.seen && mustLook()) {
    return h('div', { class: 'go' }, h('span', { class: 'gap' }), btn(t(ADD.busy ? 'add.reading' : 'add.read'), () => lookAt(a), 'main', { icon: 'search', id: 'look', busy: ADD.busy, disabled: !a.url.trim() }))
  }
  const { kind, ...rest } = what()
  const reset = () => { ADD[kind] = newAdd[kind]() }
  const ready = rest.videos.length || (rest.titles.length && rest.titles.length <= MOST_TITLES)
  return [
    h('div', { class: 'go' }, h('span', { class: 'gap' }), btn(kind === 'channel' && a.seen ? t('add.use_channel') : t('add.make', { n: a.count }), () => {
      if (MAKING) return
      addLayer.close(true)
      startMaking({ method: 'ideas.model', args: { channel: S.channel?.id ?? null, count: a.count, kind, ...rest }, count: a.count, done: reset })
    }, 'main', { icon: 'sparkles', id: 'model-go', busy: !!MAKING, disabled: !ready })),
  ]
}
async function lookAt(a) {
  if (ADD.busy || !a.url.trim()) return
  const asked = a.url
  Object.assign(ADD, { busy: true, error: null })
  drawAdd()
  try {
    const got = await call('ideas.look', { channel: S.channel?.id ?? null, what: asked.trim() })
    if (a.url === asked) {
      const to = ADD[got.kind]
      if (to !== a) { to.url = a.url; a.url = '' }
      to.seen = got.videos.length ? got : null
      if (ADD.tab === (a === ADD.video ? 'by_video' : 'by_channel')) ADD.tab = `by_${got.kind}`
      if (!got.videos.length) { ADD.error = t('error.no_videos'); to.paste = true }
    }
  } catch (e) {
    ADD.error = errorText(e)
    if (a === ADD.channel) a.paste = true
  } finally { ADD.busy = false }
  await drawAdd()
  if (ADD.error) byId('channel-titles')?.focus()
}

// ---------- the dialog that makes ----------
function openMake() {
  const a = ADD.make
  const asksAbout = !S.channel?.about?.trim()
  const ready = () => !asksAbout || a.wish.trim() || a.about.trim()
  open((l) => {
    const send = () => {
      if (!ready() || MAKING) return
      l.close(true)
      startMaking({ method: 'ideas.make', args: { channel: S.channel?.id ?? null, count: a.count, wish: a.wish.trim(), ...(asksAbout && a.about.trim() ? { about: a.about.trim() } : {}) }, count: a.count, done: () => { ADD.make = newAdd.make() } })
    }
    const go = btn(t('add.make', { n: a.count }), send, 'main', { icon: 'sparkles', id: 'make-go', busy: !!MAKING, disabled: !ready() })
    const why = h('p', { class: 'hint', hidden: ready() }, t('make.needs'))
    const typed = (name) => (e) => { a[name] = e.target.value; go.disabled = !ready() || !!MAKING; why.hidden = !!ready() }
    return [
      dialogTop(l, t('make.title')),
      h('p', { class: 'hint' }, t('common.sent')),
      asksAbout && field(t('make.about'), h('textarea', { id: 'make-about', rows: 3, maxlength: 2000, autofocus: true, value: a.about, oninput: typed('about') }), t('make.about_hint')),
      countPick(a.count, [5, 10, 20], (n) => { a.count = n; l.draw() }, 'make-count'),
      field(t('make.wish'), h('textarea', { id: 'make-wish', rows: 2, maxlength: 2000, autofocus: !asksAbout, value: a.wish, placeholder: t('make.wish_example'), oninput: typed('wish') })),
      why,
      h('div', { class: 'go' }, h('span', { class: 'gap' }), go),
    ]
  }, { label: t('make.title') })
}

// ---------- an idea becomes a script ----------
let STARTING = false
async function makeScript(idea, choice, oneGo) {
  if (STARTING) return false
  STARTING = true
  drawPanel()
  try {
    const { id } = await call('script.add', { channel: idea.channel, idea: idea.id, ...choice })
    if (oneGo) await call('write.start', { script: id, kind: 'all', research: true, fresh: false, extra: '' })
    STARTING = false
    while (LAYERS.length && LAYERS.at(-1) !== PANEL?.layer) await LAYERS.at(-1).close(true)
    S = await call('state')
    await go(`scripts/${id}/${oneGo ? 'script' : 'plan'}`)
    return true
  } catch (e) { sayError(e); return false } finally { STARTING = false; drawPanel() }
}
/** `ask`: a small window with the template and the length first. Without it the idea's own are taken. */
function startScript(idea, { ask = false } = {}) {
  if (!ask) return makeScript(idea, {}, false)
  const c = { template: idea.template ?? S.channel.template ?? 'free', length: idea.length ?? S.channel.length }
  let moved = null
  open((l) => {
    const send = async (oneGo) => { const work = makeScript(idea, c, oneGo); l.draw(); if (!(await work) && LAYERS.includes(l)) l.draw() }
    const template = (id) => {
      const was = shortTemplate(c.template), now = shortTemplate(id)
      c.template = id
      const length = now && c.length > 60 ? 45 : was && !now ? S.channel.length : c.length
      moved = length === c.length ? null : lengthText(length)
      c.length = length
      l.draw()
    }
    return [
      dialogTop(l, t('ideas.to_script_title')),
      h('p', { class: 'hint' }, t('common.sent')),
      h('p', { class: 'cut3' }, h('b', {}, ideaName(idea))),
      h('div', { class: 'even' },
        field(t('desk.template'), templatePick(c.template, template, { id: 'start-template' })),
        h('div', { class: 'field' }, h('span', { class: 'fieldname' }, t('desk.length')), lengthPick(c.length, shortTemplate(c.template), (seconds) => { c.length = seconds; moved = null }, { id: 'start-length' }))),
      moved && h('p', { class: 'hint', role: 'status' }, t('desk.length_moved', { time: moved })),
      h('div', { class: 'go' }, h('span', { class: 'gap' }), btn(t('ideas.in_one_go'), () => send(true), '', { icon: 'wand-sparkles', id: 'start-one-go', disabled: STARTING }), btn(t('ideas.questions_first'), () => send(false), 'main', { icon: 'arrow-right', id: 'start-questions', busy: STARTING })),
    ]
  }, { label: t('ideas.to_script_title') })
}
