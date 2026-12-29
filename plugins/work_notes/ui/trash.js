// The notes that were thrown away.
async function openTrash() {
  U.place = 'trash'
  U.menu = null
  await load()
  byId('trash-back')?.focus()
}
function trashView() {
  const rows = U.trash ?? []
  const back = btn([svg('left', 15), t('trash.back')], () => { U.place = 'list'; drawMain(); byId('open-trash')?.focus() }, 'quiet', { id: 'trash-back' })
  const purge = (ids, title, body, confirm) => once('purge', async () => {
    if (!await confirmAsk(title, body, confirm, true)) return
    if (N && (ids.length ? ids.includes(N.id) : N.note.trashed_on)) shutPanel()
    await (ids.length ? call('note.purge', { ids }) : call('trash.empty'))
    await load()
    say(t('trash.purged'))
  })
  return h('section', { id: 'trash' },
    h('div', { class: 'tabs' }, back, h('h2', {}, t('trash.title')), h('span', { class: 'hint' }, t('trash.hint')), h('span', { class: 'gap' }),
      rows.length > 0 && btn(t('trash.clear'), () => purge([], t('trash.clear_title'), t('trash.clear_body', { n: rows.length }), t('trash.clear')), 'small danger', { id: 'trash-clear' })),
    !rows.length ? h('div', { class: 'empty' }, h('p', {}, t('trash.empty')))
      : h('table', { class: 'list bin' }, h('thead', {}, h('tr', {}, [['field.title', 'first'], ['field.kind', 'wide'], ['trash.on', 'wide'], ['trash.left', 'date']].map(([key, cls]) => h('th', { class: cls, scope: 'col' }, t(key))), h('th', { class: 'acts' }))),
        h('tbody', {}, rows.map((r) => h('tr', { class: 'opens' + (N?.id === r.id ? ' now' : ''), 'data-trashed': r.id, onclick: rowOpens(r.id) },
          h('td', { class: 'first' }, h('button', { type: 'button', class: 'open', 'data-k': 'b' + r.id }, titleOf(r)), h('p', { class: 'under' }, badge('kind', r.kind), h('span', { class: 'num' }, day(r.trashed_on)))),
          h('td', { class: 'wide' }, badge('kind', r.kind)), h('td', { class: 'wide num' }, day(r.trashed_on)), h('td', { class: 'date num' }, t('trash.days', { n: r.left })),
          h('td', { class: 'acts' }, h('div', {}, btn(t('trash.restore'), () => restoreNotes([r.id]), 'small'), btn(t('trash.purge'), () => purge([r.id], t('trash.purge_title'), t('trash.purge_body'), t('trash.purge')), 'small quiet'))))))))
}
const restoreNotes = (ids) => once('restore', async () => {
  await call('note.restore', { ids })
  freshen({ notes: ids })
  await load()
  say(t('trash.restored'))
})
