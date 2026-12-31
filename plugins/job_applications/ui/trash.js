// The cards that were thrown away.
function drawTrash() {
  const rows = U.trash ?? []
  const purge = (args, title, body, confirm) => once('purge', async () => {
    if (!await confirmAsk(title, body, confirm, true)) return
    await call('trash.purge', args)
    await load()
    byId('trash-back')?.focus()
  })
  paint('trash', rows, () => [
    h('header', {}, btn([svg('left', 15), t('write.back')], () => show('board'), 'quiet', { id: 'trash-back' }), h('h2', {}, t('trash.open')), h('span', { class: 'hint' }, t('trash.hint')), h('span', { class: 'gap' }),
      rows.length > 0 && btn(t('trash.clear'), () => purge({ all: true }, t('trash.clear_title'), t('trash.clear_body', { n: rows.length }), t('trash.clear')), 'small danger', { id: 'trash-clear' })),
    rows.length ? h('ul', {}, rows.map((r) => h('li', { 'data-id': r.id, 'data-trashed': r.id },
      h('div', { class: 'what' }, h('b', {}, r.company), h('span', { class: 'hint' }, [r.role, t('stage.' + r.stage)].filter(Boolean).join(' · '))),
      h('div', { class: 'hint num' }, h('div', {}, t('trash.trashed_on', { date: dayText(r.trashed_on.slice(0, 10)) })), h('div', {}, t('trash.days_left', { n: r.days_left }))),
      h('div', { class: 'acts' }, btn(t('trash.restore'), () => once('restore', async () => { await call('card.restore', { ids: [r.id] }); markFresh([r.id]); await load(); say(t('trash.restored')); byId('trash-back')?.focus() }), 'small', { 'data-k': 'restore' + r.id }),
        btn(t('trash.purge'), () => purge({ ids: [r.id] }, t('trash.purge_title'), t('trash.purge_body', { company: r.company }), t('trash.purge')), 'small quiet', { 'data-k': 'purge' + r.id }))))) : h('div', { class: 'none' }, h('p', {}, t('trash.empty')))])
}
