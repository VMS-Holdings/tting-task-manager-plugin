// The panel at the side, and the forms in it: a video of someone else, an idea, an own reel, a version, what was posted.
let P = null
/**
 * `state`: what is typed. `make`: the form. `submit`: saves it. `from`: what is kept now of the record it is about, as `state` has
 * it. `alive`: whether that record is still there.
 */
function openPanel(p) {
  P = { bad: {}, back: spot(document.activeElement), base: p.from?.() ?? { ...p.state }, ...p }
  byId('app').inert = true
  drawPanel()
  const first = byId('panel').querySelector(P.first) ?? byId('close')
  first.focus()
}
/** What was read again reaches the open panel. What the person changed in it stays. */
function followPanel() {
  if (!P || P.busy) return
  if (P.alive && !P.alive()) { shutPanel(); return say(t('error.gone'), { error: true, ms: 6000 }) }
  const now = P.from?.() ?? P.base
  for (const k of Object.keys(now)) if (P.state[k] === P.base[k]) P.state[k] = now[k]
  P.base = now
  paintPanel()
}
/** The fields the person changed: the others may have been changed by an assistant since. */
const changed = (p = P) => Object.fromEntries(Object.entries(p.state).filter(([k, v]) => v !== p.base[k]))
const drawPanel = () => drawAround(paintPanel)
function paintPanel() {
  if (!P) return put('panel')
  const at = spot(document.activeElement), top = byId('panel').querySelector('form')?.scrollTop ?? 0
  put('panel', h('div', { class: 'scrim', onclick: closePanel }), h('div', { class: 'sheet', role: 'dialog', 'aria-modal': 'true', 'aria-label': P.title },
    h('header', {}, h('h2', {}, P.title), icoBtn('x', t('panel.close'), closePanel, { id: 'close' })),
    h('form', { novalidate: true, onsubmit: (e) => { e.preventDefault(); P?.submit() } }, P.make(P.state), h('footer', {}, P.foot?.(), h('span', { class: 'gap' }), h('button', { class: 'btn accent', type: 'submit', id: 'keep', disabled: P.busy }, P.busy && spin(), P.keep ?? t('panel.save'))))))
  byId('panel').querySelector('form').scrollTop = top
  if (at && document.activeElement === document.body) byId('panel').querySelector(at)?.focus({ preventScroll: true })
}
async function closePanel() {
  if (!P || P.asking) return
  if (Object.keys(changed()).length) {
    P.asking = true
    const go = await confirmAsk(t('panel.leave_title'), t('panel.leave_body'), t('panel.leave'), true)
    if (!P) return
    P.asking = false
    if (!go) return
  }
  shutPanel()
}
function shutPanel() {
  const back = P?.back
  P = null
  byId('app').inert = false
  drawPanel()
  ;(back && document.querySelector(back) || byId('tab-' + U.tab))?.focus({ preventScroll: true })
}
function showBad(wrong) {
  P.bad = Object.fromEntries(wrong.map((b) => [b.field, b.key]))
  drawPanel()
  byId('panel').querySelector('[aria-invalid]')?.focus()
}
/** One save at a time. A field that is wrong is shown, and otherwise the panel closes. */
function submitWith(work, said) {
  return async () => {
    if (P.busy) return
    const mine = P
    mine.busy = true
    drawPanel()
    try {
      const r = await work()
      if (P !== mine) return
      mine.busy = false
      if (r?.wrong?.length) return showBad(r.wrong)
      shutPanel()
      await load()
      say(t(said ?? 'panel.saved'))
      mine.after?.(r)
    } catch (e) {
      sayError(e)
      if (P === mine) { mine.busy = false; redraw(followPanel) }
    }
  }
}
/** Takes the error off a box as soon as it is changed. */
function mended(name) {
  if (!P.bad[name]) return
  delete P.bad[name]
  byId('bad-' + name)?.remove()
  for (const el of byId('panel').querySelectorAll(`[aria-describedby="bad-${name}"]`)) { el.removeAttribute('aria-invalid'); el.removeAttribute('aria-describedby') }
}
function wrong(name, control) {
  const bad = P?.bad[name]
  if (bad) { control.setAttribute('aria-invalid', 'true'); control.setAttribute('aria-describedby', 'bad-' + name) }
  return bad && h('span', { class: 'bad', role: 'alert', id: 'bad-' + name }, t(bad))
}
const field = (name, label, control, ...more) => h('div', { class: 'field' }, h('label', { class: 'name', for: control.id }, label), control, wrong(name, control), more)
const hint = (text) => h('span', { class: 'hint' }, text)

/** Boxes that write into `state`. */
function boxes(state) {
  const set = (key) => (e) => { state[key] = e.target.value; mended(key) }
  const line = (key, label, props = {}, ...more) => field(key, label, h('input', { type: 'text', autocomplete: 'off', id: 'f-' + key, value: state[key], oninput: set(key), ...props }), ...more)
  const text = (key, label, rows, props = {}, ...more) => field(key, label, h('textarea', { rows, id: 'f-' + key, value: state[key], oninput: set(key), ...props }), ...more)
  const num = (key, label, ...more) => line(key, label, { inputmode: 'numeric', class: 'num' }, ...more)
  const check = (key, label) => h('label', { class: 'check' }, h('input', { type: 'checkbox', id: 'f-' + key, checked: state[key], onchange: (e) => { state[key] = e.target.checked } }), label)
  const format = () => [line('format', t('field.format'), { maxlength: '40', list: 'formats' }), h('datalist', { id: 'formats' }, S.formats.map((f) => h('option', { value: f.name })))]
  return { line, text, num, check, format }
}
const pick = (from, keys) => Object.fromEntries(keys.map((k) => [k, from?.[k] ?? '']))
const remover = (method, id, title, body, after) => btn(t('panel.delete'), async () => {
  const mine = P
  if (!await confirmAsk(t(title), t(body), t('panel.delete'), true) || P !== mine) return
  // What is read meanwhile must not say that it is gone.
  mine.busy = true
  try { await call(method, { ids: [id] }); if (P === mine) shutPanel(); await load(); say(t('panel.deleted')); after?.() } catch (e) { mine.busy = false; sayError(e) }
}, 'quiet danger', { id: 'delete' })

/** `read`: what was read from a pasted note, to check before it is kept. */
function openRef(ref, read, after) {
  const of = (x) => ({ ...pick(x, ['url', 'creator', 'hook', 'place', 'flow', 'format', 'note']), views: typed(x?.views), usual: typed(x?.usual) })
  const now = () => S.refs.find((r) => r.id === ref.id)
  const state = of(ref ?? read)
  const b = boxes(state)
  const guess = read?.guess?.includes('hook')
  openPanel({
    title: t(ref ? 'ref.edit' : 'ref.new'), state, ...(ref && { from: () => of(now()), alive: () => !!now() }), first: '#f-' + (read && !read.views ? 'views' : 'hook'), after,
    make: () => [
      read && h('div', { class: 'note' }, h('span', {}, t(read.by === 'model' ? 'ref.check' : 'ref.check_rules'))),
      b.text('hook', t('field.hook'), 2, { maxlength: '200', class: guess ? 'guess' : null }, hint(t(guess ? 'ref.guess' : 'field.hook_hint'))),
      h('div', { class: 'two' }, b.num('views', t('field.views')), b.num('usual', t('field.usual'))),
      hint(t('field.usual_hint')),
      b.text('place', t('field.place'), 2, { maxlength: '200' }, hint(t('field.place_hint'))),
      b.text('flow', t('field.flow'), 4, { maxlength: '1000' }, hint(t('field.flow_hint'))),
      h('div', { class: 'two' }, b.line('creator', t('field.creator'), { maxlength: '60' }), h('div', {}, b.format())),
      b.line('url', t('field.url'), { type: 'url', inputmode: 'url' }),
      b.text('note', t('field.note'), 2, { maxlength: '500' })],
    foot: () => ref && remover('ref.delete', ref.id, 'ref.delete_title', 'ref.delete_body'),
    submit: submitWith(() => call('ref.save', { id: ref?.id, item: ref ? changed() : state })),
  })
}

function openIdea(idea) {
  const of = (x) => pick(x, ['title', 'hook', 'place', 'flow', 'format'])
  const now = () => S.ideas.find((i) => i.id === idea.id)
  const state = of(idea)
  const b = boxes(state), part = idea?.changed
  openPanel({
    title: t(part ? 'version.edit' : idea ? 'idea.edit' : 'idea.new'), state, ...(idea && { from: () => of(now()), alive: () => !!now() }), first: part ? '#f-' + part : '#f-title',
    make: () => part ? [h('p', {}, t('version.of', { name: idea.from })), partBox(b, part)] : [
      b.line('title', t('field.title'), { maxlength: '120' }),
      b.text('hook', t('field.hook'), 2, { maxlength: '200' }),
      b.text('place', t('field.place'), 2, { maxlength: '200' }),
      b.text('flow', t('field.my_flow'), 5, { maxlength: '1000' }, hint(t('field.my_flow_hint'))),
      b.format()],
    foot: () => idea && remover('idea.delete', idea.id, part ? 'version.delete_title' : 'idea.delete_title', 'idea.delete_body'),
    submit: submitWith(() => call('idea.save', { id: idea?.id, item: idea ? changed() : state })),
  })
}
const partBox = (b, part) => part === 'format' ? b.format() : b.text(part, t('version.new_' + part), part === 'flow' ? 5 : 3, { maxlength: part === 'flow' ? '1000' : '200' })

const NUMBERS = ['views', 'reach', 'likes', 'comments', 'shares', 'saves', 'follows']
function openReel(reel, { idea, at = 'title', trial = false } = {}) {
  const of = (r) => ({
    ...pick(r ?? idea, ['url', 'title', 'hook', 'topic', 'format', 'place', 'flow', 'why']), posted_at: boxTime(r?.posted_at ?? S.now), trial: r?.trial ?? trial,
    ...Object.fromEntries(NUMBERS.map((k) => [k, typed(r?.[k])])),
  })
  const now = () => S.reels.find((r) => r.id === reel.id)
  const state = of(reel)
  const b = boxes(state), insta = !!reel?.insta
  openPanel({
    title: t(reel ? 'reel.edit' : 'reel.new'), state, ...(reel ? { from: () => of(now()), alive: () => !!now() } : idea && { alive: () => S.ideas.some((i) => i.id === idea.id) }), first: '#f-' + at,
    make: () => [
      b.line('title', t('field.title'), { maxlength: '120' }),
      !insta && h('div', { class: 'two' }, b.line('posted_at', t('field.posted_at'), { type: 'datetime-local', max: boxTime(S.now) }), b.line('url', t('field.url'), { type: 'url', inputmode: 'url' })),
      b.check('trial', t('field.trial')),
      h('h3', {}, t('reel.numbers')),
      insta ? h('p', { class: 'hint' }, t('reel.from_insta')) : [
        h('div', { class: 'three' }, b.num('views', t('field.views')), b.num('shares', t('field.shares')), b.num('saves', t('field.saves')), b.num('reach', t('field.reach')), b.num('likes', t('field.likes')), b.num('comments', t('field.comments'))),
        hint(t('reel.numbers_hint'))],
      b.num('follows', t('field.follows'), hint(t('field.follows_hint'))),
      h('h3', {}, t('reel.what')),
      b.text('hook', t('field.hook'), 2, { maxlength: '200' }),
      h('div', { class: 'two' }, b.line('topic', t('field.topic'), { maxlength: '60' }), h('div', {}, b.format())),
      b.text('place', t('field.place'), 2, { maxlength: '200' }),
      b.text('flow', t('field.flow'), 3, { maxlength: '1000' }),
      b.text('why', t('field.why'), 3, { maxlength: '600' })],
    foot: () => reel && remover('reel.delete', reel.id, 'reel.delete_title', 'reel.delete_body'),
    submit: submitWith(() => call('reel.save', { id: reel?.id, item: reel ? changed() : state, idea_id: idea?.id })),
  })
}

/** The reel is picked among those that are there, or written down new. */
function openPosted(idea) {
  const open = () => {
    const taken = new Set(S.ideas.map((i) => i.reel_id))
    return S.reels.filter((r) => !taken.has(r.id) && r.id !== idea.from_id && S.now - r.posted_at < 60 * 864e5)
  }
  const free = open()
  if (!free.length) return openReel(null, { idea: madeOf(idea), at: 'url', trial: idea.version })
  const state = { reel: String(free[0].id), trial: idea.version || free[0].trial }
  const b = boxes(state)
  openPanel({
    title: t('posted.title'), state, first: '#f-reel', alive: () => S.ideas.some((i) => i.id === idea.id) && open().some((r) => String(r.id) === state.reel), keep: t('posted.keep'),
    make: () => [
      h('p', {}, t('posted.which')),
      field('reel', t('posted.reel'), select(state.reel, open().map((r) => [String(r.id), `${dayText(r.posted_at)} · ${r.name}`]), (v) => { state.reel = v }, { id: 'f-reel' })),
      b.check('trial', t('field.trial')),
      h('div', {}, link(t('posted.other'), () => { shutPanel(); openReel(null, { idea: madeOf(idea), at: 'url', trial: idea.version }) }, { id: 'other-reel' }))],
    submit: submitWith(() => call('idea.link', { id: idea.id, reel_id: Number(state.reel), trial: state.trial }), 'posted.done'),
  })
}
/** A version is its original with one part made anew. */
function madeOf(idea) {
  if (!idea.version) return idea
  const base = S.reels.find((r) => r.id === idea.from_id)
  return { ...pick(base, ['title', 'hook', 'topic', 'format', 'place', 'flow']), [idea.changed]: idea[idea.changed], id: idea.id }
}
