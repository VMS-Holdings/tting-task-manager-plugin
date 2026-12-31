// The drawer of sources: what the script may take its facts from.

const KINDS = { text: 'file-text', web: 'globe', video: 'video', file: 'file-up', wiki: 'book-open' }
/** A long source is read for its facts before the script is planned or written from it. Each answer of the model has a call of its own. */
async function siftSources(script) {
  const { attached } = await call('sources.list', { channel: script.channel, script: script.id })
  for (const s of attached) if (s.count > 4000 && !s.sifted) await call('source.sift', { id: s.id })
}
function openSources(script, tab = 'attached') {
  const Q = { tab, way: 'text', list: null, one: null, busy: '', wrong: null, needs: null, found: null, words: '', told: null }
  const F = { title: '', text: '', url: '' }
  const where = { channel: script.channel, script: script.id }
  const area = (name, label, rows, extra = {}) => field(label, h('textarea', { rows, value: F[name], id: `source-${name}`, oninput: (e) => { F[name] = e.target.value }, ...extra }))
  const line = (name, label, extra = {}) => field(label, h('input', { value: F[name], id: `source-${name}`, oninput: (e) => { F[name] = e.target.value }, ...extra }))
  const read = async () => { Q.list = await call('sources.list', where) }
  async function work(name, what) {
    if (Q.busy) return
    Object.assign(Q, { busy: name, wrong: null })
    layer.draw()
    try { await what() } catch (e) { Q.wrong = errorText(e) }
    Q.busy = ''
    try { await read() } catch (e) { Q.wrong ??= errorText(e) }
    if (LAYERS.includes(layer)) layer.draw()
    refresh()
  }
  function added(source) {
    Object.assign(Q, { tab: 'attached', needs: null })
    Object.assign(F, { title: '', text: '', url: '' })
    Q.told = source?.cut ? t('sources.cut') : null
    say(t('sources.attached_done'))
  }
  /** `needs`: the page or the video gave no text, so the person pastes it. */
  const took = (got) => { if (got.source) return added(got.source); Q.needs = got.needs; Object.assign(F, { title: got.needs.title ?? '', url: got.needs.url ?? F.url, text: '' }) }
  const addFiles = (files) => {
    Object.assign(Q, { tab: 'add', way: 'file', one: null, needs: null })
    return work('file', async () => { for (const f of files) took(await call('source.read', { ...where, ...(await fileFor(f)) })) })
  }
  const add = (kind) => work('add', async () => { if (!F.text.trim()) throw new Error('error.nothing'); added((await call('source.add', { ...where, kind, title: F.title.trim(), url: F.url.trim(), text: F.text })).source) })
  const detach = (s) => work(`d${s.id}`, async () => {
    await call('source.detach', { script: script.id, ids: [s.id] })
    Q.one = null
    say(t('sources.detached'), { act: [t('common.undo'), async () => { try { await call('source.attach', { script: script.id, ids: [s.id] }); await layer.changed(); refresh() } catch (e) { sayError(e) } }] })
  })
  const star = (s) => work(`s${s.id}`, async () => { await call('source.star', { id: s.id, on: !s.star }); if (Q.one?.id === s.id) Q.one = { ...Q.one, star: !s.star } })
  const show = (s) => work(`o${s.id}`, async () => { Q.one = await call('source.get', { id: s.id }) })
  async function erase(s) {
    if (await confirmAsk(t('sources.delete_title'), t('sources.delete_body', { title: s.title, n: s.used }), t('common.delete'), true)) work('delete', async () => { await call('source.delete', { id: s.id }); Q.one = null })
  }
  const starBtn = (s) => icoBtn('star', t('sources.star', { title: s.title }), () => star(s), { 'aria-pressed': !!s.star, class: `icon star${s.star ? ' on' : ''}` })
  const about = (s) => [t(`sources.kind_${s.kind}`), t('count.more_chars', { n: s.count }), s.found && t('sources.found')].filter(Boolean).join(' · ')
  const isOn = (s) => Q.list.attached.some((x) => x.id === s.id)
  const rowOf = (s) => h('li', { 'data-id': s.id },
    h('button', { class: 'item gap', type: 'button', onclick: () => show(s) }, svg(KINDS[s.kind]), h('span', {}, h('b', { class: 'cut2' }, s.title), h('span', { class: 'hint' }, about(s)))), starBtn(s),
    isOn(s) ? icoBtn('x', t('sources.detach', { title: s.title }), () => detach(s)) : btn(t('sources.attach'), () => work(`a${s.id}`, async () => { await call('source.attach', { script: script.id, ids: [s.id] }); say(t('sources.attached_done')) }), 'small'))
  const wayText = () => h('form', { class: 'form', onsubmit: (e) => { e.preventDefault(); add('text') } }, line('title', t('sources.name'), { maxlength: 255 }), area('text', t('sources.body'), 9, { maxlength: 400000 }), h('div', { class: 'go' }, h('button', { class: 'btn main', type: 'submit', id: 'source-add', disabled: !!Q.busy }, Q.busy && spin(), h('span', {}, t('common.add')))))
  const wayAddress = () => (Q.needs ? h('form', { class: 'form', onsubmit: (e) => { e.preventDefault(); add(Q.needs.kind) } },
    h('div', { class: 'note', role: 'status' }, h('span', {}, t(Q.needs.kind === 'video' ? 'sources.paste_transcript' : 'sources.paste_text'))),
    line('title', t('sources.name'), { maxlength: 255 }), Q.needs.channel && h('p', { class: 'hint' }, Q.needs.channel), area('text', t(Q.needs.kind === 'video' ? 'sources.transcript' : 'sources.body'), 9, { maxlength: 400000 }),
    h('div', { class: 'go' }, h('span', { class: 'gap' }), btn(t('common.cancel'), () => { Q.needs = null; layer.draw() }, 'quiet'), h('button', { class: 'btn main', type: 'submit', id: 'source-add', disabled: !!Q.busy }, Q.busy && spin(), h('span', {}, t('common.add')))))
    : h('form', { class: 'form', onsubmit: (e) => { e.preventDefault(); work('read', async () => { if (!F.url.trim()) throw new Error('error.nothing'); took(await call('source.read', { ...where, url: F.url.trim() })) }) } },
      line('url', t('sources.url'), { inputmode: 'url', placeholder: 'https://', maxlength: 2000 }), h('div', { class: 'go' }, h('button', { class: 'btn main', type: 'submit', id: 'source-read', disabled: !!Q.busy }, Q.busy && spin(), h('span', {}, t(Q.busy ? 'sources.reading' : 'sources.read'))))))
  const wayFile = () => {
    const input = h('input', { type: 'file', multiple: true, hidden: true, accept: '.pdf,.docx,.txt,.md,.csv,.json', 'aria-label': t('sources.choose_file'), onchange: () => { if (input.files.length) addFiles([...input.files]) } })
    const box = h('div', { class: 'drop' }, svg('file-up', 24), h('p', { class: 'hint' }, t('sources.file_hint')), btn(t(Q.busy ? 'sources.reading' : 'sources.choose_file'), () => input.click(), '', { busy: !!Q.busy, id: 'source-file' }), input)
    return box
  }
  const waySearch = () => h('form', { class: 'form', onsubmit: (e) => { e.preventDefault(); find() } },
    field(t('sources.words'), h('textarea', { rows: 3, id: 'source-words', value: Q.words, maxlength: 600, oninput: (e) => { Q.words = e.target.value } })),
    h('div', { class: 'go' }, btn(t('sources.words_ai'), () => work('words', async () => { Q.words = (await call('source.words', { script: script.id })).words.join('\n') }), '', { icon: 'sparkles', busy: Q.busy === 'words', id: 'source-words-ai' }), h('button', { class: 'btn main', type: 'submit', id: 'source-find', disabled: !!Q.busy }, Q.busy === 'find' && spin(), h('span', {}, t(Q.busy === 'find' ? 'sources.finding' : 'sources.find')))),
    h('p', { class: 'hint' }, t('job.research_hint')),
    Q.found && (Q.found.length ? h('ul', { class: 'rows wiki' }, Q.found.map((w, n) => h('li', { 'data-id': `w${n}` },
      h('div', { class: 'gap' }, h('b', {}, w.title), h('p', { class: 'cut3 soft' }, w.summary), h('button', { class: 'link', type: 'button', onclick: () => openUrl(w.url) }, t('sources.open'))),
      w.taken ? h('span', { class: 'tag' }, svg('check', 14), t('sources.attached')) : btn(t('sources.attach'), () => work(`w${n}`, async () => { await call('source.add', { ...where, kind: 'wiki', title: w.title, url: w.url, text: w.summary }); w.taken = true; say(t('sources.attached_done')) }), 'small', { busy: Q.busy === `w${n}` })))) : h('p', { class: 'hint', role: 'status' }, t('sources.found_none'))))
  const find = () => work('find', async () => {
    const words = Q.words.split(/[\n,]+/).map((w) => w.trim()).filter(Boolean)
    if (!words.length) throw new Error('error.nothing')
    Q.found = (await call('source.search', { script: script.id, words })).rows
  })
  const ways = { text: wayText, address: wayAddress, file: wayFile, search: waySearch }
  const one = (s) => [h('div', { class: 'line' }, btn(t('common.back'), () => { Q.one = null; layer.draw() }, 'small quiet', { icon: 'arrow-left' }), h('span', { class: 'gap' }), starBtn(s), isOn(s) && icoBtn('paperclip', t('sources.detach', { title: s.title }), () => detach(s), { 'aria-pressed': true }), icoBtn('trash-2', t('sources.delete'), () => erase(s))),
    h('div', {}, h('h3', { class: 'broken' }, s.title), h('p', { class: 'hint' }, about(s)), s.url && h('button', { class: 'link', type: 'button', onclick: () => openUrl(s.url) }, t('sources.open'))),
    s.cut && h('p', { class: 'hint' }, t('sources.cut')),
    s.facts ? h('div', { class: 'read' }, h('h3', {}, t('sources.facts')), s.sifted === 'start' && h('p', { class: 'hint' }, t('sources.by_start')), h('p', {}, s.facts)) : s.count > 4000 && h('p', { class: 'hint' }, t('sources.not_sifted')),
    h('div', { class: 'read' }, h('h3', {}, t('sources.original')), h('p', {}, s.text))]
  function inside() {
    if (!Q.list) return h('div', { class: 'wait', role: 'status' }, [80, 60, 72].map((w) => h('div', { class: 'bone', style: `width:${w}%` })))
    if (Q.one) return one(Q.one)
    if (Q.tab === 'add') return [h('div', { class: 'seg', role: 'tablist', 'aria-label': t('sources.add') }, Object.keys(ways).map((w) => h('button', { type: 'button', role: 'tab', id: `source-by-${w}`, 'aria-selected': Q.way === w, onclick: () => { Object.assign(Q, { way: w, wrong: null, needs: null }); layer.draw() } }, t(`sources.${w}`)))), ways[Q.way]()]
    const rows = Q.list[Q.tab]
    if (rows.length) return h('ul', { class: 'rows' }, rows.map(rowOf))
    return h('div', { class: 'start' }, h('p', { class: 'soft' }, t(Q.tab === 'attached' ? 'sources.empty' : 'sources.no_star')), Q.tab === 'attached' && btn(t('desk.add_source'), () => { Q.tab = 'add'; layer.draw() }, 'main', { icon: 'plus' }))
  }
  const layer = open((l) => [
    h('header', {}, h('div', { class: 'line' }, h('h2', { class: 'gap' }, t('sources.title')), icoBtn('x', t('common.close'), () => l.close())),
      h('div', { class: 'seg', role: 'tablist' }, ['attached', 'starred', 'add'].map((x) => h('button', { type: 'button', role: 'tab', id: `sources-${x}`, 'aria-selected': Q.tab === x, onclick: () => { Object.assign(Q, { tab: x, one: null, wrong: null, told: null }); l.draw() } }, t(`sources.${x}`), x !== 'add' && Q.list?.[x].length > 0 && h('span', { class: 'num' }, Q.list[x].length))))),
    h('div', { class: 'body' }, Q.wrong && h('div', { class: 'note err', role: 'alert' }, svg('triangle-alert'), h('span', {}, Q.wrong)), Q.told && h('div', { class: 'note', role: 'status' }, h('span', {}, Q.told)), inside()),
    Q.list && h('footer', { class: 'hint num' }, t('sources.total', { n: Q.list.total, top: Q.list.top }))], { cls: 'panel sources', label: t('sources.title') })
  layer.files = (items) => { addFiles(items) }
  layer.changed = async () => { if (Q.busy) return; try { await read(); if (LAYERS.includes(layer)) layer.draw() } catch (e) { sayError(e) } }
  layer.changed()
  return layer
}
