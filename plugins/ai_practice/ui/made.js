// A short course the model wrote: its contents, a chapter, the six questions, and how the person likes it written.
const { madeSide, chapterView, quizView, openPrefs, prefsNow } = (() => {
const EXTRAS = [['drill', 'drill_sub'], ['story', 'story_sub']]
const toUnit = (key, unit) => go({ page: 'learn', course: key, unit })
const remake = (key, what) => act('made.retry', { course: key, what: String(what) })

/** The contents of a made course. `key` is the course (or its key), `unit` the one in view. */
function madeSide(key, unit) {
  const c = key.key ? key : course(key)
  const chapters = c.units.filter((u) => u.kind === 'chapter')
  const quiz = c.units.find((u) => u.kind === 'quiz')
  const task = c.units.find((u) => u.kind === 'task')
  const current = (u) => (u.key === unit ? 'true' : null)
  return [
    h('h3', {}, t('made.chapters')),
    chapters.map((u, i) => h('button', { type: 'button', class: `unit tall ${u.state}`, id: `unit-${u.key}`, 'aria-current': current(u), onclick: () => toUnit(c.key, u.key) },
      u.status === 'done' ? mark('done') : u.state === 'making' ? h('span', { class: 'spin' }) : h('span', { class: 'n' }, u.state === 'failed' ? svg('alert', 13) : comma(i + 1)),
      h('span', { class: 'words' }, u.title && h('span', {}, u.title), unitNote(u)))),
    h('button', { type: 'button', class: `unit tall ${quiz.state}`, id: 'unit-quiz', 'aria-current': current(quiz), onclick: () => toUnit(c.key, 'quiz') },
      quiz.status === 'done' ? mark('done') : quiz.state === 'making' ? h('span', { class: 'spin' }) : quiz.state === 'failed' ? h('span', { class: 'n' }, svg('alert', 13)) : svg('test', 20),
      h('span', { class: 'words' }, h('span', {}, t('made.quiz')), unitNote(quiz) || h('span', { class: 'small dim' }, t('made.quiz_sub'))),
      quiz.score != null && chip(pct(quiz.score), tone(quiz.score))),
    h('h3', {}, t('made.extras')),
    h('div', { class: 'extras' }, extraCards(c, task, unit)),
  ]
}
const unitNote = (u) => (u.state === 'making' || u.state === 'failed') && h('span', { class: `small ${u.state === 'failed' ? 'red' : 'dim'}` }, t(`made.${u.state}`))

/** What else can be done with the subject: a task written for it, questions and a story. */
const extraCards = (c, task, unit, at = '') => [
  task && h('button', { type: 'button', class: 'extra', id: `${at}unit-task`, 'aria-current': unit === 'task' ? 'true' : null, onclick: () => toUnit(c.key, 'task') },
    svg('task', 26), h('span', { class: 'words' }, h('b', {}, t('made.task')), unitNote(task) || h('span', { class: 'small dim' }, t('made.task_sub'))),
    task.status === 'done' || task.status === 'failed' || task.status === 'wait' ? mark(task.status) : task.state === 'making' && h('span', { class: 'spin' })),
  EXTRAS.map(([kind, sub]) => h('button', { type: 'button', class: 'extra', id: `${at}extra-${kind}`, onclick: () => startPractice(kind, c.title, c.person) },
    drawn(lineArt(kind, 28)), h('span', { class: 'words' }, h('b', {}, t(`space.${kind}`)), h('span', { class: 'small dim' }, t(`finish.${sub}`))))),
]

/** Nothing could be written: what is there can still be read, and the topic stays in the box it was typed in. */
function madeFailed(c, what) {
  const any = c.units.some((u) => u.state === 'ready')
  return strip(t('ai.down'), t(any ? 'ai.chapter' : 'ai.topic'), [
    !any && btn(t('ai.ready_course'), () => go({ page: 'courses' }), 'plain s', { id: 'ready-course' }),
    btn(t('act.retry'), () => remake(c.key, any ? what : 'all'), 'main s', { id: 'retry' })])
}

function chapterView(d) {
  const c = course(d.course.key ?? d.course)
  if (d.state !== 'ready') {
    return h('article', { class: 'in read chapter' },
      d.title && h('h1', {}, d.title),
      d.state === 'failed' ? madeFailed(c, d.n) : [
        h('p', { class: 'dim', role: 'status' }, t('made.making')),
        h('div', { 'aria-hidden': 'true' }, bone('width:100%;height:230px;border-radius:12px'), [40, 100, 96, 100, 64].map((w, i) => bone(`width:${w}%;height:${i ? 13 : 20}px;margin-top:${i === 1 ? 20 : 14}px`)))])
  }
  forgetTopic('learn')
  const unit = c.units.find((u) => u.key === `ch${d.n}`)
  const read = () => call('made.read', { course: c.key, n: d.n })
  const next = async () => {
    try {
      const { next } = await read()
      next ? await toUnit(c.key, next) : await load()
    } catch (e) { sayError(e) }
  }
  const again = async () => { if (await confirmAsk(t('made.remake_ask'), t('made.remake_body'), t('made.remake'))) remake(c.key, d.n) }
  const end = h('div', { class: 'chapter-end' },
    btn(t(d.n < 4 ? 'made.next' : 'made.to_quiz'), next, 'main', { id: 'chapter-next', after: 'right' }),
    btn(t('made.remake'), again, 'plain s', { icon: 'again', id: 'chapter-again' }))
  if (unit?.status !== 'done') readAtEnd(end, () => act('made.read', { course: c.key, n: d.n }))
  return h('article', { class: 'in read chapter' }, drawn(picture(d.art, d.n, true)), h('h1', {}, d.title), blocks(d.blocks), end)
}

/** Scrolling down to the end counts as having read it. One that needs no scrolling is read with the button. */
let scrolled = false
addEventListener('scroll', () => { scrolled = true }, true)
function readAtEnd(node, done) {
  scrolled = false
  const eye = new IntersectionObserver(([seen]) => {
    if (!seen.isIntersecting || !scrolled) return
    eye.disconnect()
    done()
  })
  eye.observe(node)
}

function quizView(d) {
  const c = course(d.course.key ?? d.course)
  if (d.state !== 'ready') {
    const chapters = c.units.filter((u) => u.kind === 'chapter')
    return h('div', { class: 'in quiz' }, h('h1', {}, t('made.quiz_title')),
      d.state === 'failed' && chapters.every((u) => u.state !== 'making')
        ? madeFailed(c, chapters.find((u) => u.state === 'failed')?.key.slice(2) ?? 'quiz')
        : [h('p', { class: 'dim middle', role: 'status' }, t('made.quiz_lock')), questionBones()])
  }
  const pick = async (n, option) => {
    const last = d.items.filter((q) => q.picked == null).length === 1
    if (await act('quiz.pick', { course: c.key, n, option }) && last) byId('quiz-result')?.scrollIntoView({ block: 'nearest' })
  }
  const again = async () => { if (await act('quiz.again', { course: c.key })) byId('quiz-top')?.scrollIntoView({ block: 'start' }) }
  return h('div', { class: 'in quiz' },
    h('h1', { id: 'quiz-top' }, t('made.quiz_title')),
    h('p', { class: 'dim middle' }, c.title, d.done && [' · ', t('mine.score', { n: d.score }), ' · ', link(t('made.again'), again, { id: 'quiz-again-top' })]),
    d.items.map((q) => h('section', { class: 'box q' }, h('header', {}, h('span', { class: 'n' }, comma(q.n + 1)), h('span', {}, q.ask)), picks(q, (option) => pick(q.n, option), { ids: `quiz-${q.n}`, badge: true }))),
    d.done && h('section', { class: 'box quiz-result', id: 'quiz-result' },
      halfGauge(d.score, t('made.score')),
      h('h2', {}, t(`made.done_${d.score >= 80 ? 'high' : d.score >= 50 ? 'mid' : 'low'}`)),
      btn(t('made.again'), again, 'line s', { icon: 'again', id: 'quiz-again' }),
      h('div', { class: 'extras' }, extraCards(c, c.units.find((u) => u.kind === 'task'), 'quiz', 'end-'))))
}

// ---------- how a course should be written ----------
const PREFS = { aim: 'core', level: 'easy', start: 'example', shape: 'text', tone: 'easy', job: '', extra: '' }
const CHOICES = { aim: ['core', 'deep'], level: ['easy', 'mid', 'high'], start: ['example', 'idea'], shape: ['text', 'picture'], tone: ['easy', 'formal'] }
const prefsNow = () => ({ ...PREFS, ...S.ui.prefs })

/** The window where it is chosen. It is kept for the next course too. */
function openPrefs(done) {
  const was = prefsNow()
  const v = { ...was }
  const choice = (key) => {
    const box = h('div', { class: 'choice' })
    const show = () => box.replaceChildren(h('span', {}, t(`prefs.${key}`)), h('div', { class: 'chips', role: 'group', 'aria-label': t(`prefs.${key}`) },
      CHOICES[key].map((x) => h('button', { type: 'button', class: 'pill', id: `prefs-${key}-${x}`, 'aria-pressed': String(v[key] === x), onclick: () => { v[key] = x; show(); byId(`prefs-${key}-${x}`).focus() } }, t(`prefs.${key}_${x}`)))))
    show()
    return box
  }
  const words = (key, max) => h('label', { class: 'labeled' }, h('span', {}, t(`prefs.${key}`)),
    h('textarea', { class: 'field', id: `prefs-${key}`, rows: key === 'job' ? 1 : 2, maxlength: max, placeholder: t(`prefs.${key}_ph`), value: v[key], oninput: (e) => { v[key] = e.target.value } }))
  const group = (n, name, ...rows) => h('section', {}, h('h3', {}, h('span', { class: 'n' }, comma(n)), t(`prefs.${name}`)), rows)
  const save = () => {
    // What the assistant changed meanwhile stays, unless the person changed the same.
    for (const key of Object.keys(v)) if (v[key] === was[key]) v[key] = prefsNow()[key]
    remember('prefs', v)
    over()
    say(t('prefs.saved'))
    done?.()
  }
  over(h('div', { class: 'window prefs', role: 'dialog', 'aria-modal': 'true', 'aria-label': t('prefs.title') },
    h('header', {}, h('h2', {}, t('prefs.title')), h('span', { class: 'gap' }), icoBtn('x', t('act.close'), () => over(), { small: true })),
    h('div', { class: 'mid' }, group(1, 'goal', choice('aim'), choice('level')), group(2, 'style', choice('start'), choice('shape'), choice('tone')), group(3, 'me', words('job', 100), words('extra', 500))),
    h('div', { class: 'foot' }, btn(t('act.save'), save, 'main', { id: 'prefs-save' }), btn(t('act.cancel'), () => over(), 'plain'))))
}

return { madeSide, chapterView, quizView, openPrefs, prefsNow }
})()
