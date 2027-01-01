// Deleted reports: for 30 days they can come back.
const TRASH = { chosen: new Set() }

SCREENS.trash = {
  load: () => call('trash'),
  draw({ rows }) {
    const now = new Set(rows.map((r) => r.id))
    for (const id of TRASH.chosen) if (!now.has(id)) TRASH.chosen.delete(id)
    const { chosen } = TRASH
    const all = rows.length > 0 && rows.every((r) => chosen.has(r.id))
    const pick = (id, on) => { if (on) chosen.add(id); else chosen.delete(id); refresh() }
    const row = (r) => h('tr', { 'data-id': r.id, 'aria-selected': chosen.has(r.id) },
      h('td', { class: 'pick' }, h('input', { type: 'checkbox', checked: chosen.has(r.id), 'aria-label': t('home.pick', { number: shortNo(r.number) }), onchange: (e) => pick(r.id, e.target.checked) })),
      h('td', {}, h('span', { class: 'kind' }, svg(r.kind), t(`kind.${r.kind}`))),
      h('td', { title: r.ship_name }, r.ship_name, h('small', { class: 'only' }, `${whenShort(r.when)} · ${shortNo(r.number)}`)),
      h('td', { class: 'hide' }, whenShort(r.when)), h('td', { class: 'dim hide', title: r.number }, shortNo(r.number)),
      h('td', { class: 'dim hide' }, t('trash.when', { when: dayOf(r.deleted_at) })),
      h('td', { class: 'act' }, h('div', { class: 'acts' }, btn(t('c.restore'), () => bringBack([r.id])), icoBtn('trash', `${shortNo(r.number)} ${t('trash.erase')}`, () => eraseReports([r.id])))))
    const col = (w, cls) => h('col', { class: cls, style: w ? `width:${w}px` : null })
    return h('div', { class: 'sub-screen' },
      h('header', { class: 'titlebar' }, icoBtn('back', t('c.back'), () => go(HOME.ship ? `ship/${HOME.ship}` : ''), { id: 'back' }), h('h1', {}, t('trash.title'))),
      rows.length ? h('div', { class: 'scroll' }, h('div', { class: 'gone' }, h('p', {}, t('trash.hint')),
        h('table', { class: 'list plain' }, h('colgroup', {}, col(32), col(104), col(0), col(130, 'hide'), col(110, 'hide'), col(210, 'hide'), col(150)),
          h('thead', {}, h('tr', {}, h('th', { class: 'pick' }, h('input', { type: 'checkbox', checked: all, 'aria-label': t('c.all'), onchange: () => { if (all) chosen.clear(); else rows.forEach((r) => chosen.add(r.id)); refresh() } })),
            h('th', {}, t('home.col_kind')), h('th', {}, t('home.ship')), h('th', { class: 'hide' }, t('home.col_time')), h('th', { class: 'hide' }, t('home.col_number')), h('th', { class: 'hide' }), h('th', {}))),
          h('tbody', { id: 'trash-list' }, rows.map(row))),
        h('div', { id: 'bulk' }, chosen.size > 0 && h('div', { class: 'bulk', role: 'group' }, h('b', {}, t('home.chosen', { n: chosen.size })), btn(t('c.restore'), () => bringBack([...chosen]), { icon: 'redo' }), btn(t('trash.erase'), () => eraseReports([...chosen]), { icon: 'trash', cls: 'danger' }), icoBtn('x', t('c.cancel'), () => { chosen.clear(); refresh() })))))
        : h('div', { class: 'empty' }, h('p', {}, t('trash.empty')), h('span', { class: 'note-text' }, t('trash.hint'))))
  },
  keys(e) { if (e.key === 'Escape') { if (TRASH.chosen.size) { TRASH.chosen.clear(); refresh() } else go(HOME.ship ? `ship/${HOME.ship}` : '') } },
}
async function bringBack(ids) {
  try {
    const { n } = await call('report.restore', { ids })
    TRASH.chosen.clear()
    await refresh()
    say(t('home.restored', { n }))
  } catch (e) { sayError(e) }
}
async function eraseReports(ids) {
  if (!await confirmAsk(t('trash.erase_ask', { n: ids.length }), t('trash.erase_body'), t('trash.erase'), true)) return
  try { await call('report.erase', { ids }); TRASH.chosen.clear(); await refresh() } catch (e) { sayError(e) }
}
