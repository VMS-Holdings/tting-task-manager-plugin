// Videos of other people that took off: a note is pasted, sorted into fields, and checked before it is kept.
const C = {}
/** Made once, so that a redraw does not break what is being typed. */
function makeComposer() {
  C.box = h('textarea', { id: 'text', rows: 3, maxlength: '4000', oninput: () => { grow(); drawSend() }, onkeydown: (e) => { if (e.key === 'Enter' && (e.metaKey || e.ctrlKey) && !e.isComposing) { e.preventDefault(); readNote() } } })
  C.acts = h('div', { class: 'acts' })
  put('composer', C.box, C.acts)
}
function grow() { C.box.style.height = 'auto'; C.box.style.height = Math.min(C.box.scrollHeight + 2, 320) + 'px' }
function drawSend() {
  const old = C.acts.querySelector('#read')
  if (old && !U.reading) old.disabled = !C.box.value.trim()
}
function drawComposer() {
  C.box.placeholder = t('refs.write')
  C.box.setAttribute('aria-label', t('refs.write_label'))
  C.box.readOnly = !!U.reading
  C.acts.replaceChildren(
    btn([U.reading && spin(), t(U.reading ? 'refs.reading' : 'refs.read')], readNote, 'accent', { id: 'read', disabled: U.reading || !C.box.value.trim() }),
    btn(t('refs.by_hand'), () => openRef(), 'quiet', { id: 'by-hand', disabled: U.reading }))
}
async function readNote() {
  const text = C.box.value
  if (U.reading || !text.trim()) return
  U.reading = true
  redraw(drawComposer)
  try {
    const read = await call('ref.read', { text })
    setTab('refs')
    openRef(null, read, () => { C.box.value = ''; grow(); drawSend() })
  } catch (e) { sayError(e) } finally { U.reading = false; redraw(drawComposer) }
}

const drafting = (kind, id) => S.busy.includes(`ideas:${kind}:${id}`)
/** Ideas from a video or an own reel. They wait at the top of the ideas. */
async function draftIdeas(kind, id) {
  if (drafting(kind, id)) return
  S.busy.push(`ideas:${kind}:${id}`)
  redraw(drawTab)
  try {
    const { ids } = await call('ideas.draft', { [kind + '_id']: id })
    await load()
    say(t('ideas.made', { n: ids.length }), U.tab === 'ideas' ? {} : { ms: 10000, act: [t('ideas.look'), () => { setTab('ideas'); byId('tab-ideas').focus() }] })
  } catch (e) { sayError(e); await load() }
}
const draftBtn = (kind, id, text, cls = 'small') => btn([drafting(kind, id) && spin(), t(drafting(kind, id) ? 'ideas.making' : text)], () => draftIdeas(kind, id), cls, { 'data-draft': `${kind}-${id}`, disabled: drafting(kind, id) })

const partLine = (label, text) => text && h('div', { class: 'fact' }, h('span', { class: 'name' }, label), h('span', { class: 'val' }, text))
function drawRefs() {
  const list = [...S.refs].sort((a, b) => b.hit - a.hit || b.id - a.id)
  put('refs', !list.length ? h('p', { class: 'empty' }, t('refs.empty')) : list.map((r) => h('article', { class: 'card', 'data-ref': r.id },
    h('header', {},
      h('span', { class: 'tag ' + (r.hit ? 'hit' : '') }, r.times != null ? timesText(r.times) : r.views != null ? count(r.views) : t('refs.no_views')),
      link(r.creator || r.hook || r.url, () => openRef(r), { class: 'link who', 'data-open-ref': r.id }),
      h('span', { class: 'sub2' }, [r.views != null && t('refs.views', { n: count(r.views) }), r.usual != null && t('refs.usual', { n: count(r.usual) }), r.format].filter(Boolean).join(' · ')),
      r.url && icoBtn('out', t('refs.open'), () => openUrl(r.url), { 'data-url': r.id })),
    r.hook && h('p', { class: 'hook' }, r.hook),
    partLine(t('field.place'), r.place), partLine(t('field.flow'), r.flow),
    h('footer', {}, r.hit || r.times == null ? draftBtn('ref', r.id, 'refs.idea') : h('span', { class: 'sub2' }, t('refs.not_hit', { n: 5 })), r.ideas > 0 && h('span', { class: 'sub2' }, t('refs.ideas', { n: r.ideas }))))))
}
