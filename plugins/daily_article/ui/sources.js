// Where the articles come from: the first question, looking for blogs, adding one by its address, and the ones followed.
const STEPS = ['ask', 'check', 'rank', 'read', 'judge', 'make']
const EXAMPLES = ['a', 'b', 'c', 'd']
/** Which of the found blogs are ticked, for the search of `at`. */
const P = { at: '', picks: new Map(), typed: null, failed: '', from: 'ask' }
/** What each source gave in the last 30 days. */
let sourceUse = null, useFresh = false, useAsked = false

const jobText = (job) => t(`job.${job.step}`)
const jobCount = (job) => (job.total > 0 ? `${comma(job.done)} / ${comma(job.total)}` : '')
const meter = (job) => h('div', { class: 'meter', role: 'progressbar', 'aria-label': jobText(job), 'aria-valuemin': 0, 'aria-valuemax': job.total || 1, 'aria-valuenow': job.done }, h('i', { style: `width:${job.total ? (job.done / job.total) * 100 : 0}%` }))

// ---------- the first question ----------
const wish = h('textarea', { id: 'wish', rows: 2, maxlength: 500, oninput: () => { P.typed = wish.value }, onkeydown: (e) => { if (e.key === 'Enter' && !e.shiftKey && !e.isComposing) { e.preventDefault(); find(true) } } })
const address = h('input', { type: 'url', id: 'address', autocomplete: 'off', spellcheck: 'false' })
const find = patient(async (auto) => {
  const field = auto ? wish : interest
  const text = field.value
  const interests = text.trim()
  let saved = false
  P.failed = interests ? '' : t('error.no_interests')
  if (!interests) { draw(); return field.focus() }
  P.from = 'ask'
  try { await call('find_sources', { interests, auto }); saved = true } catch (e) { P.failed = errorText(e) }
  if (saved) TYPED.saved(field, text)
  await renew(true)
  if (saved && field.value === text) P.typed = null
})
/** A button to stop looking for blogs, while that can be stopped. */
const stopFinding = (job) => job.stopped != null && btn(t(job.stopped ? 'job.stopping' : 'job.stop'), async () => {
  try { if ((await call('stop_finding')).stopped) say(t('job.stopped')) } catch (e) { sayError(e) }
  await renew(true)
}, 'small', { id: 'stop-finding', disabled: job.stopped })
async function addAddress(e, input = address) {
  e.preventDefault()
  if (!input.value.trim() || U.adding) return
  U.adding = true
  P.from = 'read'
  drawAround(draw)
  try {
    const got = await call('add_source', { url: input.value.trim() })
    input.value = ''
    if (got.kind === 'blog') say(t('source.added', { title: got.title }))
    else say(t('source.added_article', { title: got.title }), { act: [t('source.look'), () => openArticle(got.id)], ms: 10_000 })
  } catch (e) { sayError(e) }
  U.adding = false
  await renew(true)
}
const addForm = (input, cls = '') => h('form', { class: `ask ${cls}`, onsubmit: (e) => addAddress(e, input) }, input, h('button', { class: 'btn', id: `${input.id}-add`, disabled: U.adding }, U.adding ? spin() : svg('plus'), t('source.add')))
/** What the person wants to read; the blogs that match are followed and their articles go on the list. */
function askPanel(title, about) {
  const { research } = S
  if (P.typed === null) wish.value = S.interests || ''
  wish.placeholder = t('start.placeholder')
  wish.setAttribute('aria-label', t('start.title'))
  return h('div', { class: 'panel wide-ask' },
    h('h2', { class: 'big' }, title),
    h('p', { class: 'sub' }, about),
    h('form', { class: 'wish', onsubmit: (e) => { e.preventDefault(); find(true) } }, wish,
      h('div', { class: 'chips' }, EXAMPLES.map((x) => h('button', { type: 'button', class: 'chip', id: `example-${x}`, onclick: () => { const text = t(`start.example_${x}`); wish.value = wish.value.trim() && !wish.value.includes(text) ? `${wish.value.trim()}, ${text}` : text; P.typed = wish.value; wish.focus() } }, t(`start.example_${x}`)))),
      h('button', { class: 'btn accent', id: 'find-first' }, svg('search'), t('start.find'))),
    P.failed && h('p', { class: 'bad' }, P.failed),
    research?.status === 'failed' && h('p', { class: 'bad' }, errorText(research.error)),
    h('p', { class: 'sub' }, t('note.sent_to_ai')),
    foundList(research))
}
function drawStart() {
  const { job } = S
  const head = h('div', { class: 'hello' }, h('h1', {}, t('name')), h('p', { class: 'lead' }, t('start.lead')))
  if (job) {
    const now = STEPS.indexOf(job.step)
    const first = STEPS.indexOf(P.from)
    return fill('start', head, h('div', { class: 'panel steps' }, h('h2', {}, t('start.working')), h('p', { class: 'sub' }, S.interests),
      h('ol', {}, STEPS.map((x, i) => i >= first && h('li', { class: i < now ? 'past' : i === now ? 'now' : '', 'aria-current': i === now ? 'step' : null }, h('span', { class: 'mark' }, i < now ? svg('check', 14) : i === now ? spin() : ''), h('span', {}, t(`job.${x}`)), i === now && h('span', { class: 'sub num' }, jobCount(job))))),
      meter(job), h('div', { class: 'ends' }, h('p', { class: 'sub' }, t('start.wait')), h('span', { class: 'gap' }), stopFinding(job))))
  }
  address.placeholder = t('source.placeholder')
  address.setAttribute('aria-label', t('source.placeholder'))
  fill('start', head, askPanel(t('start.title'), t('start.about')),
    h('div', { class: 'panel' }, h('h2', {}, t('source.by_address')), h('p', { class: 'sub' }, t('source.by_address_note')), addForm(address)))
}

// ---------- found blogs ----------
const interest = h('input', { type: 'text', id: 'interest', autocomplete: 'off', maxlength: 500, oninput: () => { P.typed = interest.value } })
function often(c) {
  if (c.per_day == null) return c.latest_at ? t('found.one_post') : ''
  if (c.per_day >= 1) return t('found.per_day', { count: Math.round(c.per_day) })
  const month = Math.round(c.per_day * 30)
  return month >= 1 ? t('found.per_month', { count: month }) : t('found.under_month')
}
function foundRow(c) {
  const why = c.reason || (c.recent.length ? t('found.recent', { titles: c.recent.slice(0, 2).join(' · ') }) : '')
  const off = [c.flags.includes('busy') && t('found.off_busy', { max: S.busy_per_day }), c.flags.includes('stale') && t('found.off_stale', { days: S.stale_days }), c.flags.includes('undated') && t('found.off_undated')].filter(Boolean).join(' ')
  return h('li', {}, h('label', { class: 'blog' },
    h('input', { type: 'checkbox', id: `pick-${c.id}`, checked: P.picks.get(c.id), onchange: (e) => { P.picks.set(c.id, e.target.checked); draw() } }),
    logo(c.title, c.url, 'big'),
    h('span', { class: 'who' },
      h('span', { class: 'name' }, c.title, c.beside && h('span', { class: 'tag' }, t('found.beside')), c.flags.map((f) => h('span', { class: 'tag warn' }, t(`flag.${f}`)))),
      h('span', { class: 'sub' }, [c.latest_at && t('found.latest', { date: date(c.latest_at) }), often(c)].filter(Boolean).join(' · ')),
      why && h('span', {}, why), off && h('span', { class: 'sub' }, off))),
  icoBtn('out', t('source.open'), () => openOut(c.url)))
}
function foundList(r) {
  if (r?.status !== 'done') return null
  if (P.at !== r.at) { P.at = r.at; P.picks = new Map(r.candidates.map((c) => [c.id, c.checked])) }
  if (!r.candidates.length) return h('p', { class: 'empty' }, t('found.none'))
  const ids = r.candidates.filter((c) => P.picks.get(c.id)).map((c) => c.id)
  return h('div', { class: 'found' },
    h('ul', {}, r.candidates.map(foundRow)),
    h('div', { class: 'ends' }, h('span', { class: 'sub' }, r.dropped > 0 && t('found.dropped', { count: r.dropped })), h('span', { class: 'gap' }),
      S.sources.length > 0 && btn(t('found.close'), async () => { await call('close_research').catch(sayError); renew(true) }, 'quiet', { id: 'found-close' }),
      btn(t('found.add', { count: ids.length }), async () => {
        P.from = 'read'
        try { await call('add_sources', { ids }) } catch (e) { sayError(e) }
        await renew(true)
      }, 'accent', { id: 'found-add', disabled: !ids.length || !!S.job })))
}

// ---------- followed blogs ----------
async function change(method, args, done, act = null) {
  try { await call(method, args); if (done) say(done, act ? { act, ms: 10_000 } : {}) } catch (e) { sayError(e) }
  useFresh = false
  // The numbers that are there stay until the new ones come: an empty page would jump to its top.
  if (U.tab === 'monitor') await loadMonitor()
  await renew(true)
}
const keepToggle = (id, keep, name) => h('label', { class: 'keep', title: t('source.keep_note') }, h('input', { type: 'checkbox', id: `keep-${id}`, checked: keep, 'aria-label': `${t('source.keep')}: ${name}`, onchange: (e) => change('keep_source', { id, keep: e.target.checked }) }), t('source.keep'))
function removeSource(s) {
  const undo = () => change('restore_source', { id: s.id }, t('monitor.restored', { title: s.title }))
  return change('remove_source', { id: s.id }, t('source.removed', { title: s.title }), [t('source.undo'), undo])
}
function sourceCard(s) {
  const use = sourceUse?.get(s.id)
  // The line at the top says it for all of them.
  const offline = S.trouble === 'error.offline'
  return h('article', { class: 'source', id: `source-${s.id}` }, logo(s.title || s.host, s.url, 'big'),
    h('div', { class: 'who' },
      h('h3', {}, s.title || s.url, h('button', { type: 'button', class: 'icon tiny', 'aria-label': t('source.open'), title: t('source.open'), onclick: () => openOut(s.url) }, svg('out', 14))),
      h('p', { class: 'facts num' }, sourceUse && [h('span', { title: t('source.shown_note') }, svg('file', 14), t('source.shown', { count: use?.shown ?? 0 })), h('span', { title: t('source.opened_note') }, svg('eye', 14), comma(use?.opened ?? 0))], h('span', {}, s.host)),
      s.about && h('p', { class: 'sub two' }, s.about),
      (s.error ? !offline : s.stale) && h('p', { class: 'bad' }, s.error ? t('source.failed') : t('found.off_stale', { days: S.stale_days })),
      h('div', { class: 'ends' }, s.origin === 'found' ? keepToggle(s.id, s.keep, s.title) : h('span', { class: 'sub' }, t('source.own')), h('span', { class: 'gap' }), btn(t('source.remove'), () => removeSource(s), 'quiet small', { id: `remove-${s.id}` }))))
}
const readUse = async () => new Map((await call('monitor', { days: 30 })).sources.map((s) => [s.id, s]))
async function loadUse() {
  if (useFresh || useAsked) return
  useAsked = true
  let got = null
  try { got = await readUse() } catch (e) { sayError(e) }
  useAsked = false
  if (!got) return
  await released()
  sourceUse = got
  useFresh = true
  if (U.tab === 'sources' && !D) drawSources()
}
function drawSources() {
  const searching = S.job && STEPS.indexOf(S.job.step) < 3
  if (P.typed === null) interest.value = S.interests || ''
  interest.placeholder = t('start.placeholder')
  interest.setAttribute('aria-label', t('source.find_title'))
  address2.placeholder = t('source.placeholder')
  address2.setAttribute('aria-label', t('source.by_address'))
  fill('add', h('div', { class: 'panel two-up' },
    h('div', {}, h('h2', {}, t('source.find_title')), h('p', { class: 'sub' }, t('source.find_note')), h('form', { class: 'ask', onsubmit: (e) => { e.preventDefault(); find(false) } }, interest, h('button', { class: 'btn accent', id: 'find', disabled: !!S.job }, searching ? spin() : svg('search'), t('source.find'))),
      P.failed && h('p', { class: 'bad' }, P.failed), h('p', { class: 'sub' }, t('note.sent_to_ai'))),
    h('div', {}, h('h2', {}, t('source.by_address')), h('p', { class: 'sub' }, t('source.by_address_note')), addForm(address2))))
  fill('found', S.research && h('div', { class: 'panel' }, h('h2', {}, t('found.title')), S.research.status === 'failed' ? h('p', { class: 'bad' }, errorText(S.research.error)) : foundList(S.research)))
  fill('blogs', h('h2', { class: 'part-title' }, t('source.followed'), h('span', { class: 'sub num' }, comma(S.sources.length))),
    S.sources.length ? h('div', { class: 'sources' }, [...S.sources].sort((a, b) => (sourceUse?.get(b.id)?.opened ?? 0) - (sourceUse?.get(a.id)?.opened ?? 0) || (a.title || '').localeCompare(b.title || '', lang)).map(sourceCard)) : h('p', { class: 'empty' }, t('source.none')))
  loadUse()
}
const address2 = h('input', { type: 'url', id: 'address2', autocomplete: 'off', spellcheck: 'false' })
