// The dialog that begins a charter: empty, from a template, or from a text.
const NEW_ART = {
  tc: '<path d="M6 25h28l-3.500 7H10z"/><path d="M13 25v-6h11v6M17 19v-5h4v5"/><path d="M4 36c3 0 3-1.500 6-1.500S13 36 16 36s3-1.500 6-1.500S25 36 28 36s3-1.500 6-1.500 3 1.500 6 1.500"/><circle cx="37" cy="12" r="7"/><path d="M37 8v4.200l2.800 1.700"/>',
  voyage: '<path d="M14 25h22l-3 7H17z"/><path d="M18 25v-5h5v5M26 25v-5h5v5"/><path d="M4 36c3 0 3-1.500 6-1.500S13 36 16 36s3-1.500 6-1.500S25 36 28 36s3-1.500 6-1.500 3 1.500 6 1.500"/><circle cx="8" cy="12" r="3"/><circle cx="40" cy="12" r="3"/><path d="M13 12h20M29 8.500l4 3.500-4 3.500" stroke-dasharray="0"/>',
  coa: '<path d="M3 31h12l-2 4.500H5zM17.500 31h12l-2 4.500h-8zM32 31h12l-2 4.500h-8z"/><path d="M6.500 31v-4h5v4M21 31v-4h5v4M35.500 31v-4h5v4"/><rect x="11" y="6" width="25" height="14" rx="2"/><path d="M11 11h25M17 4v4M30 4v4M16.500 15.500h2M22.500 15.500h2M28.500 15.500h2"/>',
}
function newArt(kind) {
  const span = h('span', { class: 'art', 'aria-hidden': 'true' })
  span.innerHTML = `<svg width="48" height="40" viewBox="0 0 48 40" fill="none" stroke="currentColor" stroke-width="1.600" stroke-linecap="round" stroke-linejoin="round">${NEW_ART[kind]}</svg>`
  return span
}
/** The sides of a kind as [value, name, what it means]. The one that is made most often comes first. */
const newSides = (kind) => (kind === 'tc' ? [['in', 'pays_hire'], ['out', 'gets_hire']] : [['out', 'gets'], ['in', 'pays']])
  .map(([side, about]) => [side, t(`side.${kind}_${side}`), t(kind === 'tc' ? `make.${about}` : `side.${about}`)])

function openNew() {
  const N = { kind: 'tc', side: 'in', sided: false, from: 'blank', rows: null, template: null, busy: false }
  const kinds = h('div', { class: 'kinds', role: 'group', 'aria-label': t('make.kind') })
  const sides = h('div', { class: 'choices', role: 'group', 'aria-label': t('make.side') })
  const from = h('div', { class: 'from' })
  const wrong = h('p', { class: 'wrong', role: 'alert' })
  const go = btn('', () => run(), 'main', { id: 'new-go' })

  const drawKinds = () => kinds.replaceChildren(...['tc', 'voyage', 'coa'].map((kind) => h('button', { type: 'button', class: 'kindcard', id: `new-${kind}`, 'aria-pressed': N.kind === kind, onclick: () => pickKind(kind) },
    newArt(kind), h('b', {}, t(`kind.${kind}`)), h('span', {}, t(`kind_about.${kind}`)))))
  const drawSides = () => sides.replaceChildren(...newSides(N.kind).map(([side, name, about]) => h('button', { type: 'button', class: 'choice', id: `new-${side}`, 'aria-pressed': N.side === side, onclick: () => { N.side = side; N.sided = true; again(drawSides, `new-${side}`) } },
    h('b', {}, name), h('span', {}, about))))
  /** Draws a part anew and keeps the focus on the button that was pressed. */
  const again = (draw, id) => { draw(); byId(id)?.focus() }

  function pickKind(kind) {
    if (kind !== N.kind) Object.assign(N, { kind, side: newSides(kind)[0][0], sided: false, template: null, rows: null })
    drawSides()
    again(drawKinds, `new-${kind}`)
    drawFrom()
    if (N.from === 'template') look()
  }
  function pickFrom(way) {
    N.from = way
    drawFrom()
    if (way === 'template' && !N.rows) look()
  }
  async function look() {
    const { kind } = N
    try {
      const { rows } = await call('templates', { kind })
      if (kind !== N.kind) return
      N.rows = rows
      if (!rows.some((r) => r.id === N.template)) N.template = null
    } catch (e) {
      if (kind !== N.kind) return
      N.rows = []
      wrong.textContent = errorText(e)
    }
    drawFrom()
  }
  function drawFrom() {
    wrong.textContent = ''
    go.replaceChildren(t(N.from === 'text' ? 'make.go_text' : 'make.go'))
    from.replaceChildren(
      segment(N.from, ['blank', 'template', 'text'].map((way) => [way, t(`make.${way}`), { id: `new-from-${way}` }]), (way) => { pickFrom(way); byId(`new-from-${way}`)?.focus() }, t('make.from')),
      N.from === 'template' ? templates() : h('p', { class: 'sub' }, t(`make.${N.from}_about`)))
  }
  function templates() {
    if (!N.rows) return h('p', { class: 'sub waitline' }, spin(), t('make.template'))
    if (!N.rows.length) return h('p', { class: 'sub' }, t('make.no_template'))
    return h('ul', { class: 'templates' }, N.rows.map((r) => h('li', { 'data-id': r.id },
      h('button', { type: 'button', class: 'pickrow', 'aria-pressed': N.template === r.id, onclick: () => choose(r) }, h('b', { class: 'cut' }, r.name), h('span', { class: 'sub cut' }, [t(`side.${r.kind}_${r.side}`), r.sub].filter(Boolean).join(' · '))),
      h('button', { type: 'button', class: 'icon', 'aria-label': `${r.name} ${t('act.more')}`, title: t('act.more'), onclick: (e) => menu(e.currentTarget, [
        { text: t('act.rename'), run: () => rename(r) },
        { text: t('act.delete'), danger: true, run: () => remove(r) },
      ], { right: true }) }, svg('more')))))
  }
  function choose(r) {
    N.template = r.id
    if (!N.sided) N.side = r.side
    drawSides()
    drawFrom()
    from.querySelector(`[data-id="${r.id}"] button`)?.focus()
  }
  function rename(r) {
    const row = from.querySelector(`[data-id="${r.id}"]`)
    if (!row) return
    let over = false
    const input = h('input', { value: r.name, maxlength: 120, 'aria-label': t('make.template_name') })
    const end = async (keep) => {
      if (over) return
      const name = input.value.trim()
      if (keep && !name) { input.setAttribute('aria-invalid', 'true'); wrong.textContent = t('error.name'); return }
      over = true
      if (keep && name !== r.name) {
        try { r.name = (await call('template.save', { template: r.id, name })).name } catch (e) { over = false; wrong.textContent = errorText(e); return }
      }
      drawFrom()
      from.querySelector(`[data-id="${r.id}"] button`)?.focus()
    }
    input.addEventListener('keydown', (e) => {
      if (e.isComposing) return
      if (e.key === 'Enter') { e.preventDefault(); end(true) }
      if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); end(false) }
    })
    row.replaceChildren(input, btn(t('act.save'), () => end(true), 'small'), btn(t('act.cancel'), () => end(false), 'small quiet'))
    input.focus()
    input.select()
  }
  async function remove(r) {
    if (!(await confirmAsk(t('card.template'), t('make.delete_ask', { name: r.name }), t('act.delete'), true))) return
    try { await call('template.delete', { template: r.id }) } catch (e) { wrong.textContent = errorText(e); return }
    N.rows = N.rows?.filter((x) => x !== r) ?? null
    if (N.template === r.id) N.template = null
    drawFrom()
    byId('new-from-template')?.focus()
  }

  async function run() {
    if (N.busy) return
    if (N.from === 'text') {
      await d.close(true)
      return openRead({ side: N.sided ? N.side : undefined })
    }
    if (N.from === 'template' && !N.template) { wrong.textContent = t(N.rows?.length === 0 ? 'make.no_template' : 'make.pick_template'); return }
    N.busy = true
    go.disabled = true
    go.replaceChildren(spin(), t('make.go'))
    try {
      const view = await call('new', { kind: N.kind, side: N.side, ...(N.from === 'template' ? { template: N.template } : {}) })
      if (!d.box.isConnected) return
      await d.close(true)
      await openDraft(view)
    } catch (e) {
      drawFrom()
      wrong.textContent = errorText(e)
    } finally { N.busy = false; go.disabled = false }
  }

  drawKinds()
  drawSides()
  drawFrom()
  const d = dialog({ title: t('make.title'), width: 560, body: [kinds, h('h3', {}, t('make.side')), sides, h('h3', {}, t('make.from')), from, wrong], foot: [h('span', { class: 'gap' }), btn(t('act.cancel'), () => d.close()), go] })
}
