// The window for the stages of a deal: their names, chances, colors, order and what each asks for.
const ASKABLE = ['amount', 'close', 'priority', 'dtype', 'next_step', 'descr', 'won_reason', 'lost_reason', 'contact', 'company']
const MOST_STAGES = 12
function openStages() {
  let made = 0
  const rows = S.stages.map((s) => ({ key: `s${s.id}`, id: s.id, name: s.name, prob: s.prob, color: s.color, kind: s.kind, required: [...s.required], deals: s.deals }))
  const open = () => rows.filter((r) => r.kind === 'open')
  const ends = () => ['won', 'lost'].map((kind) => rows.find((r) => r.kind === kind))
  const body = () => [...open(), ...ends()].map(({ id, name, prob, color, required }) => ({ ...(id && { id }), name: String(name).trim(), prob, color, required }))
  const opened = body(), before = JSON.stringify(opened)
  const wrong = {}
  let leaving = null
  const inOrder = (keys) => { rows.sort((a, b) => (a.kind !== 'open') - (b.kind !== 'open') || keys.indexOf(a.key) - keys.indexOf(b.key)); win.redraw() }
  const move = (r, way) => { const keys = open().map((x) => x.key); const at = keys.indexOf(r.key); keys.splice(at + way, 0, ...keys.splice(at, 1)); inOrder(keys) }
  const edit = (r, more) => { Object.assign(r, more); delete wrong[r.key]; win.redraw() }

  const save = async (over = false) => {
    for (const r of rows) {
      const error = !String(r.name).trim() ? 'bad.empty' : r.kind === 'open' && !(Number.isInteger(r.prob) && r.prob >= 0 && r.prob <= 100) ? 'bad.percent' : null
      if (error) wrong[r.key] = error
      else delete wrong[r.key]
    }
    win.redraw()
    const first = rows.find((r) => wrong[r.key])
    if (first) return byId(`${first.key}-${wrong[first.key] === 'bad.percent' ? 'prob' : 'name'}`).focus()
    const answer = await run(() => call('stages.save', { stages: body(), ...(!over && { was: opened }) }))
    if (!answer) return
    if (answer.changed) return say(t('stages.changed'), { error: true, ms: 30_000, acts: [[t('clash.mine'), () => save(true)], [t('clash.theirs'), () => { win.done(); openStages() }]] })
    if (answer.blocked) return say(t('stages.blocked', { name: answer.blocked.name, n: answer.blocked.n }), { error: true })
    if (answer.bad) return say(answer.bad.map((b) => t(b.error)).join(' '), { error: true })
    win.done()
    say(t('say.saved'))
  }
  const remove = (r) => {
    if (r.deals) { leaving = { r, to: rows.find((x) => x !== r && x.id && x.kind === 'open')?.id ?? rows.find((x) => x !== r && x.id).id }; return win.redraw() }
    rows.splice(rows.indexOf(r), 1)
    if (leaving?.r === r) leaving = null
    win.redraw()
  }
  /** Deals leave the stage at once, not with the save. Those in the trash cannot be moved and keep the stage. */
  const empty = async () => {
    const { r, to } = leaving
    const found = await call('list', { kind: 'deal', q: '', filter: { quick: [{ key: 'stage', op: 'in', value: [r.id] }], any: [] }, sort: [], page: 0, size: 1 }).catch(sayError)
    if (!found || (found.ids.length && !await moveDeals(found.ids, to))) return
    r.deals = stageOf(r.id)?.deals ?? 0
    leaving = null
    if (r.deals) say(t('stages.in_trash', { name: r.name, n: r.deals }), { error: true })
    else rows.splice(rows.indexOf(r), 1)
    win.redraw()
  }
  const add = () => {
    const used = open().map((r) => r.color)
    const key = `n${++made}`
    rows.splice(open().length, 0, { key, name: '', prob: 50, color: [1, 2, 3, 4, 5, 6, 7, 8].find((c) => !used.includes(c)) ?? 1, kind: 'open', required: [], deals: 0 })
    win.redraw()
    byId(`${key}-name`).focus()
  }

  const mend = (node, r) => { delete wrong[r.key]; node.setAttribute('aria-invalid', 'false'); byId(`wrong-${r.key}`)?.remove() }
  const row = (r) => {
    const free = r.kind === 'open'
    const name = r.name || t('stages.unnamed')
    const at = open().indexOf(r)
    const nameField = h('input', { class: 'compact', id: `${r.key}-name`, value: r.name, maxlength: 60, autocomplete: 'off', 'aria-label': t('stages.name'), placeholder: t('stages.name'), 'aria-invalid': !!wrong[r.key] && wrong[r.key] !== 'bad.percent', oninput: () => { r.name = nameField.value; mend(nameField, r); preview() } })
    const probField = free ? h('input', { class: 'compact num', id: `${r.key}-prob`, value: r.prob ?? '', inputmode: 'numeric', maxlength: 3, autocomplete: 'off', 'aria-label': t('stages.prob', { name }), 'aria-invalid': wrong[r.key] === 'bad.percent', oninput: () => { r.prob = /^\d+$/.test(probField.value.trim()) ? Number(probField.value) : null; mend(probField, r) } }) : h('span', { class: 'num' }, comma(r.prob))
    return h('div', { class: 'stage-row', id: `row-${r.key}`, 'data-key': r.key },
      h('div', { class: 'stage-line' }, h('span', { class: 'grip' + (free ? '' : ' off'), 'aria-hidden': 'true' }, free && svg('grip', 14)),
        free ? h('button', { class: `swatch pill c${r.color}`, type: 'button', 'aria-label': t('stages.color', { name }), title: t('stages.color', { name }), onclick: (e) => colors(e.currentTarget, r) }) : h('span', { class: `swatch pill ${r.kind}` }, svg(r.kind === 'won' ? 'check' : 'x', 13)),
        nameField, h('label', { class: 'prob' }, probField, h('span', {}, '%')),
        free ? [icoBtn('up', t('stages.up', { name }), () => move(r, -1), { class: 'small', disabled: at === 0 }), icoBtn('down', t('stages.down', { name }), () => move(r, 1), { class: 'small', disabled: at === open().length - 1 }), icoBtn('trash', t('stages.remove', { name }), () => remove(r), { class: 'small', disabled: open().length === 1, 'aria-expanded': r.deals ? leaving?.r === r : null })] : h('span', { class: 'fixed-end' })),
      h('button', { class: 'link asks', type: 'button', id: `${r.key}-asks`, onclick: (e) => asks(e.currentTarget, r) }, r.required.length ? t('stages.asks', { what: r.required.map((k) => t(`field.${k}`)).join(', ') }) : t('stages.asks_none')),
      wrong[r.key] && h('span', { class: 'bad', role: 'alert', id: `wrong-${r.key}` }, t(wrong[r.key])),
      leaving?.r === r && leave(r))
  }
  const leave = (r) => {
    const to = h('select', { class: 'compact', 'aria-label': t('stages.move_to'), id: 'leave-to', onchange: () => { leaving.to = Number(to.value) } }, rows.filter((x) => x !== r && x.id).map((x) => h('option', { value: x.id }, x.name)))
    to.value = leaving.to
    return h('div', { class: 'leave', role: 'alert' }, h('p', {}, t('stages.has_deals', { n: r.deals })), h('div', { class: 'leave-line' }, field(t('stages.move_to'), to), btn(t('stages.move_now'), empty, 'small'), btn(t('do.cancel'), () => { leaving = null; win.redraw() }, 'quiet small')))
  }
  const colors = (anchor, r) => {
    const own = popover(anchor, h('div', { class: 'swatches' }, [1, 2, 3, 4, 5, 6, 7, 8].map((c) => h('button', { class: `swatch pill c${c}`, type: 'button', 'aria-label': t(`stages.color_${c}`), title: t(`stages.color_${c}`), 'aria-pressed': c === r.color, onclick: () => { own.remove(); edit(r, { color: c }) } }, c === r.color && svg('check', 14)))), { cls: 'colors', label: t('stages.color', { name: r.name }) })
  }
  const asks = (anchor, r) => popover(anchor, [h('div', { class: 'label' }, t('stages.asks_title')), ASKABLE.map((key) => {
    const box = h('input', { type: 'checkbox', checked: r.required.includes(key), onchange: () => edit(r, { required: ASKABLE.filter((k) => (k === key ? box.checked : r.required.includes(k))) }) })
    return h('label', { class: 'item' }, box, h('span', { class: 'gap' }, t(`field.${key}`)))
  })], { label: t('stages.asks_title') })
  /** A small picture of the board that follows the names as they are typed. */
  const picture = () => [...open(), ...ends()].map((r) => h('div', { class: 'mini-lane' }, h('span', { class: `pill ${r.kind === 'open' ? `c${r.color}` : r.kind}` }, h('span', { class: 'cut' }, r.name || t('stages.unnamed'))), Array.from({ length: Math.min(r.deals, 3) }, () => h('i')), r.deals > 3 && h('span', { class: 'hint num' }, `+${comma(r.deals - 3)}`)))
  const preview = () => byId('stage-picture')?.replaceChildren(...picture())

  const win = openWindow(() => {
    const list = h('div', { id: 'stage-rows' }, open().map(row))
    dragSort(list, { item: '.stage-row', grip: '.grip', axis: 'y', done: (nodes) => inOrder(nodes.map((n) => n.dataset.key)) })
    return {
      title: t('stages.title'),
      body: h('div', { class: 'stage-editor' },
        h('div', {}, list, btn([svg('plus', 14), t('stages.add')], add, 'quiet small', { id: 'stage-add', disabled: open().length >= MOST_STAGES }), open().length >= MOST_STAGES && h('span', { class: 'hint' }, t('stages.full')), h('h3', { class: 'ends' }, t('stages.ends')), ends().map(row)),
        h('div', { class: 'mini', 'aria-hidden': 'true' }, h('p', { class: 'label' }, t('stages.preview')), h('div', { class: 'mini-board', id: 'stage-picture' }, picture()))),
      foot: [btn(t('do.save'), () => save(), 'accent', { id: 'stages-save' }), btn(t('do.cancel'), () => win.close(), 'quiet')],
    }
  }, { size: 'stages', dirty: () => JSON.stringify(body()) !== before })
}
