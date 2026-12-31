// The minutes as a paper. What the records give cannot be typed over; the rest is written, left out or added here.
const DOC = { id: null, public: false, edit: null, text: '', was: '', adding: false }
STEPS.minutes = {
  dirty: () => DOC.edit !== null && DOC.text !== DOC.was,
  left() { DOC.id = null },
  load(meeting) {
    if (DOC.id !== meeting) Object.assign(DOC, { id: meeting, public: false, edit: null, adding: false })
    return call('minutes.get', { meeting, public: DOC.public })
  },
  draw(d) {
    const can = !locked() && !DOC.public
    const me = job('minutes') ?? {}
    const show = async (v) => { if (DOC.public === v || !(await mayLeave())) return; Object.assign(DOC, { public: v, edit: null }); await refresh() }
    const tab = (v, id) => h('button', { type: 'button', id, 'aria-pressed': DOC.public === v, onclick: () => show(v) }, t(`minutes.${id}`))
    const write = () => askModel('minutes', () => call('ai.minutes', { meeting: DOC.id }), {
      done: async (o) => { say(o.by === 'rules' ? t('minutes.by_rules') : o.n ? t('minutes.written', { n: o.n }) : t(o.stale ? 'notes.stale' : 'minutes.nothing'), { undo: o.undo }); await refresh() },
      late: (o) => { if (o.undo) call('undo', { undo: o.undo }).then(refresh, console.error) },
    })
    const skipped = d.paras.filter((p) => p.skip)
    return [h('div', { class: 'tools' }, h('div', { class: 'tabs', role: 'group', 'aria-label': t('step.minutes') }, tab(false, 'original'), tab(true, 'public')), chip(t(d.draft ? 'minutes.draft' : 'minutes.final'), d.draft ? 'wait' : 'ok'),
      d.blanks > 0 && h('button', { type: 'button', class: 'link', id: 'next-blank', onclick: () => document.querySelector('.paper .blank')?.closest('.para').scrollIntoView({ block: 'center' }) }, t('minutes.blanks', { n: d.blanks })), d.ai > 0 && h('span', { class: 'dim small' }, t('minutes.ai_left', { n: d.ai })), h('span', { class: 'gap' }),
      can && !me.busy && btn([svg('spark', 14), t('minutes.write')], write, 's', { id: 'write-ai', title: t('minutes.write_sent') }), btn(t('act.copy'), () => copyText(`${d.title}\n\n${d.text}`), 's', { id: 'copy' }), btn(t('act.download'), () => download('export', { what: 'minutes', meeting: U.id, public: DOC.public }), 's main', { id: 'export-minutes' })),
    can && h('p', { class: 'dim small under' }, t('minutes.write_sent')), DOC.public && h('p', { class: 'dim small under' }, t('minutes.public_hint')),
    me.busy && busyNote(t('minutes.writing'), 'minutes'), me.error && note('stop', me.error), me.out?.dropped > 0 && note('calm', t('minutes.dropped', { n: me.out.dropped })),
    h('article', { class: 'paper', id: 'paper' }, h('h1', {}, d.title), d.paras.filter((p) => !p.skip).map((p) => paraBox(p, can))),
    can && skipped.length > 0 && h('section', { class: 'card below skipped' }, h('h3', {}, t('minutes.skipped')), h('ul', {}, skipped.map((p) => h('li', { class: 'line', 'data-id': `skip-${p.key}` }, h('span', { class: 'grow' }, p.head ?? p.text.slice(0, 60)), btn(t('minutes.unskip'), () => change(() => call('minutes.skip', { meeting: U.id, key: p.key, on: false })), 's')))))]
  },
}
/** The text with its blanks marked. */
const withBlanks = (text) => text.split(/(〔[^〕]*〕)/).map((x) => (x.startsWith('〔') ? h('span', { class: 'blank' }, x) : x))
function paraBox(p, can) {
  const editing = can && DOC.edit === p.key
  const begin = (adding) => async () => {
    if (!(await mayLeave())) return
    const text = adding || p.blank ? '' : p.text
    Object.assign(DOC, { edit: p.key, adding, text, was: text })
    redraw()
    byId('para-text')?.focus()
  }
  const over = () => { Object.assign(DOC, { edit: null, adding: false }); TYPED.field = null }
  const save = async () => {
    if (!DOC.text.trim()) return byId('para-text')?.focus()
    const body = DOC.adding ? ['minutes.add', { meeting: U.id, after: p.key, text: DOC.text }] : ['minutes.save', { meeting: U.id, key: p.key, text: DOC.text }]
    await change(async () => { const out = await call(...body); over(); return out }, { said: t('said.saved') })
  }
  const act = (method, more, said) => () => change(() => call(method, { meeting: U.id, key: p.key, ...more }), { said: t(said) })
  const stale = p.by === 'ai' && p.blank
  const box = editing && h('div', { class: 'writing' }, h('textarea', { id: 'para-text', rows: Math.max(4, Math.ceil(DOC.text.length / 45)), maxlength: 20000, 'aria-label': t('minutes.text'), value: DOC.text, oninput: (e) => { DOC.text = e.target.value } }), h('div', { class: 'line' }, h('span', { class: 'gap' }), btn(t('act.cancel'), () => { over(); redraw() }, 's'), btn(t('act.save'), save, 's main', { id: 'para-save' })))
  return h('section', { class: `para${p.auto ? ' auto' : ''}${editing ? ' on' : ''}`, 'data-id': `para-${p.key}` },
    can && !editing && h('div', { class: 'paraacts' }, p.auto ? p.go !== 'minutes' && btn(t('minutes.source'), () => openStep(p.go), 's') : icoBtn('pen', t('minutes.edit'), begin(false)), icoBtn('plus', t('minutes.add'), begin(true)),
      !p.auto && [p.by && !p.own && btn(t('minutes.reset'), act('minutes.reset', {}, 'said.saved'), 's'), icoBtn('x', t(p.own ? 'act.delete' : 'minutes.skip'), act('minutes.skip', { on: true }, 'said.removed'))]),
    p.head && h('h2', {}, p.head), (!editing || DOC.adding) && p.text.split('\n').map((line) => h('p', {}, withBlanks(line))),
    p.by === 'ai' && !editing && h('div', { class: 'line aiby' }, chip(t('minutes.ai'), 'going'), !stale && can && btn(t('minutes.approve'), act('minutes.approve', {}, 'said.saved'), 's', { 'data-approve': p.key })), box)
}
