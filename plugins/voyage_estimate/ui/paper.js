// The paper that leaves the plugin: chosen at the right, shown at the left as the server lays it out.
const PAPER = { at: null, ids: null, lang: 'en', landscape: false, note: true, reason: true, guess: true, milestones: [], more: [] }
const PAPER_LANGS = ['en', 'ko', 'ja', 'zh-Hans', 'es', 'fr', 'pt-BR']
const MOST_APPROVERS = 4
const langName = (code) => { const n = new Intl.DisplayNames([code], { type: 'language' }).of(code); return n.charAt(0).toLocaleUpperCase(code) + n.slice(1) }
/** Opens the paper of several options at once; `rows` names those of other estimates. */
const openPaper = (ids, rows, at) => { Object.assign(PAPER, { at, ids: ids.map((id) => `option:${id}`), more: rows }); return go(at) }

screen('paper', {
  async load([id, option]) {
    const voyage = S.at.startsWith('voyages')
    if (PAPER.at !== S.at) Object.assign(PAPER, { at: S.at, ids: null, more: [] })
    const v = await call(voyage ? 'voyages.get' : 'options.get', { id: Number(voyage ? id : option) })
    if (!PAPER.ids) Object.assign(PAPER, { ids: [v.doc], milestones: voyage ? v.voyage.milestones.slice(-MOST_MARKS).map((m) => m.id) : [] })
    const s = S.meta.settings
    const ask = { ids: PAPER.ids, lang: PAPER.lang, landscape: PAPER.landscape, note: PAPER.note, reason: PAPER.reason, guess: PAPER.guess, approvals: s.approvers, company: s.company, logo: s.logo, milestones: PAPER.milestones }
    return { view: v, ask, paper: await call('paper', ask) }
  },
  draw({ view: v, ask, paper }) {
    const voyage = !!v.voyage, s = S.meta.settings, back = S.at.replace(/\/paper$/, voyage ? '/legs' : '')
    const set = (next) => { Object.assign(PAPER, next); search() }
    const keep = (key, value) => run(async () => { await call('settings.set', { key, value }); await meta(); await search() })
    const save = (as) => run(async () => { const got = await call('paper.save', { ...ask, as }); await saveFile(got.file) })
    const tick = (label, on, change_) => h('label', {}, h('input', { type: 'checkbox', checked: on, onchange: (e) => change_(e.target.checked) }), h('span', {}, label))
    const several = (all, on, key) => all.map((x) => tick(x.name, on.includes(x.id), (yes) => { const next = all.map((y) => y.id).filter((y) => y === x.id ? yes : on.includes(y)); if (!next.length && key === 'ids') return redraw(), say(t('paper.one_at_least'), { error: true }); if (key === 'milestones' && next.length > MOST_MARKS) return redraw(), say(t('mark.most', { n: MOST_MARKS }), { error: true }); set({ [key]: next }) }))
    const options = voyage ? [] : [...v.estimate.options.map((o) => ({ id: `option:${o.id}`, name: o.name })), ...PAPER.more.filter((m) => !v.estimate.options.some((o) => o.id === m.id)).map((m) => ({ id: `option:${m.id}`, name: `${m.estimate} · ${m.name}` }))]
    const block = (title, ...inside) => h('section', {}, h('h2', {}, title), inside)
    const approver = (n) => cell({ path: `approver-${n}`, kind: 'text', most: 40, value: s.approvers[n] ?? '', label: t('paper.approver', { n: n + 1 }), ph: t('paper.approver', { n: n + 1 }), cls: 'boxed', save: (x) => { const all = Array.from({ length: MOST_APPROVERS }, (_, k) => k === n ? x : s.approvers[k] ?? ''); while (all.length && !all.at(-1)) all.pop(); return keep('approvers', all) } })
    const pick = h('input', { type: 'file', accept: 'image/png,image/jpeg', hidden: true, onchange: (e) => { const f = e.target.files[0]; if (f) run(async () => { const src = await smallPicture(f); await call('settings.set', { key: 'logo', value: src }); await meta(); await search() }) } })
    return [h('div', { class: 'top' }, icoBtn('back', t('paper.back'), () => go(back)), h('h1', {}, t('paper.title')), h('span', { class: 'dim paperof' }, voyage ? v.name : v.estimate.name), h('span', { class: 'gap' }), btn(t('paper.xlsx'), () => save('xlsx'), '', { id: 'save-xlsx' }), btn(t('paper.pdf'), () => save('pdf'), 'main', { id: 'save-pdf' })),
      h('div', { class: 'paper' }, h('div', { class: 'pages', tabindex: 0, role: 'group', 'aria-label': t('paper.preview') }, paper.pages.map((p, n) => pageOf(p, t('paper.page', { n: n + 1, all: paper.pages.length })))),
        h('div', { class: 'choices' },
          options.length > 0 && block(t('paper.options'), h('div', { class: 'checks one' }, several(options, PAPER.ids, 'ids'))),
          voyage && v.voyage.milestones.length > 0 && block(t('trip.history'), h('div', { class: 'checks one' }, several(v.voyage.milestones, PAPER.milestones, 'milestones'))),
          block(t('paper.shape'), tabbar([['up', t('paper.portrait')], ['side', t('paper.landscape')]], PAPER.landscape ? 'side' : 'up', (x) => set({ landscape: x === 'side' }))),
          block(t('paper.lang'), h('select', { class: 'field', id: 'paper-lang', 'aria-label': t('paper.lang'), onchange: (e) => set({ lang: e.target.value }) }, PAPER_LANGS.map((c) => h('option', { value: c, selected: c === PAPER.lang }, langName(c))))),
          block(t('paper.inside'), h('div', { class: 'checks one' }, tick(t('paper.note'), PAPER.note, (note) => set({ note })), voyage && tick(t('why.title'), PAPER.reason, (reason) => set({ reason })), tick(t('paper.guess'), PAPER.guess, (guess) => set({ guess })))),
          block(t('paper.company'), cell({ path: 'company', kind: 'text', value: s.company, label: t('paper.company'), ph: t('paper.company_name'), cls: 'boxed', save: (x) => keep('company', x) }),
            h('div', { class: 'logo' }, s.logo && h('img', { src: s.logo, alt: t('paper.logo') }), btn(t(s.logo ? 'paper.logo_change' : 'paper.logo_add'), () => pick.click(), 'small', { id: 'pick-logo' }), s.logo && icoBtn('trash', t('paper.logo_drop'), () => keep('logo', null)), pick)),
          block(t('paper.approvers'), h('div', { class: 'flds two-up' }, Array.from({ length: MOST_APPROVERS }, (_, n) => approver(n))))))]
  },
})
/** One page as the server laid it out. Paper stays white in a dark window. */
function pageOf({ w, h: high, ops }, label) {
  const one = (o) => o.t === 'text' ? draw('text', { x: o.x, y: o.y, 'font-size': o.size, 'font-weight': o.bold ? 700 : 400, fill: o.color, 'text-anchor': { r: 'end', c: 'middle' }[o.align] }, o.s)
    : o.t === 'line' ? draw('line', { x1: o.x1, y1: o.y1, x2: o.x2, y2: o.y2, 'stroke-width': o.w, stroke: o.color })
      : o.t === 'rect' ? draw('rect', { x: o.x, y: o.y, width: o.w, height: o.h, fill: o.fill ?? 'none', stroke: o.stroke })
        : o.t === 'pic' ? draw('image', { x: o.x, y: o.y, width: o.w, height: o.h, href: o.src }) : null
  return draw('svg', { class: 'page', viewBox: `0 0 ${w} ${high}`, role: 'img', 'aria-label': label, style: `aspect-ratio:${w}/${high}` }, ops.map(one))
}
/** A picture of the company, made small enough to keep with the settings. */
async function smallPicture(file) {
  let bmp
  try { bmp = await createImageBitmap(file) } catch { throw new Error('error.file_kind') }
  const by = Math.min(1, 480 / Math.max(bmp.width, bmp.height)), c = h('canvas', { width: Math.round(bmp.width * by), height: Math.round(bmp.height * by) })
  c.getContext('2d').drawImage(bmp, 0, 0, c.width, c.height)
  return c.toDataURL('image/png')
}
