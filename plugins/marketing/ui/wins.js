// Own reels: the ones that won with the reason, and all of them with their numbers.
const thinking = (id) => S.busy.includes('why:' + id)
async function askWhy(id) {
  if (thinking(id)) return
  S.busy.push('why:' + id)
  redraw(drawWins)
  try { await call('reel.why', { id }) } catch (e) { sayError(e) }
  await load()
}
const SORTS = { score: (a, b) => (b.score ?? -1) - (a.score ?? -1), date: (a, b) => b.posted_at - a.posted_at, rate: (a, b) => (b.rate ?? -1) - (a.rate ?? -1) }

function drawWins() {
  const won = S.winners.map((id) => S.reels.find((r) => r.id === id)), u = S.usual
  put('at-wins',
    h('section', { class: 'part' }, h('h2', {}, t('wins.title')), h('p', { class: 'sub2' }, t('wins.hint')),
      u.n < u.enough ? h('p', { class: 'empty' }, t('wins.need', { n: u.enough, have: u.n })) : won.length ? won.map(winCard) : h('p', { class: 'empty' }, t('wins.none'))),
    h('section', { class: 'part' },
      h('header', {}, h('h2', {}, t('reels.title', { n: S.reels.length })),
        S.reels.length > 1 && select(U.sort, ['score', 'rate', 'date'].map((k) => [k, t('reels.by_' + k)]), (v) => { TYPED.field = null; U.sort = v; redraw(drawWins) }, { id: 'sort', 'aria-label': t('reels.sort') }),
        btn(t('reel.new'), () => openReel(null, { at: 'title' }), 'small', { id: 'new-reel' })),
      S.reels.length ? h('div', { class: 'table reels', role: 'table', 'aria-label': t('reels.title', { n: S.reels.length }) },
        h('div', { class: 'tr heads', role: 'row' }, ['field.title', 'field.views', 'num.score', 'num.rate', 'reels.than'].map((k) => h('span', { role: 'columnheader' }, t(k)))),
        [...S.reels].sort(SORTS[U.sort]).map(reelRow)) : h('p', { class: 'empty' }, t(S.insta ? 'reels.empty_insta' : 'reels.empty'))))
}
function winCard(r) {
  const busy = thinking(r.id)
  const tried = S.trials.some((x) => x.base_id === r.id)
  return h('article', { class: 'card', 'data-id': r.id },
    h('header', {}, r.times != null && h('span', { class: 'tag hit' }, timesText(r.times)), link(r.name, () => openReel(r), { class: 'link who', id: 'open-reel-' + r.id }),
      h('span', { class: 'sub2' }, [t('refs.views', { n: count(r.views) }), t('wins.score', { n: count(r.score) }), r.follows != null && t('wins.follows', { n: count(r.follows) })].filter(Boolean).join(' · '))),
    partLine(t('field.hook'), r.hook), partLine(t('field.topic'), r.topic), partLine(t('field.format'), r.format),
    r.why ? partLine(t('field.why'), h('span', {}, r.why, r.why_by === 'model' && h('small', { class: 'by' }, t('wins.by_ai')))) : h('p', { class: 'sub2' }, t('wins.no_why')),
    h('footer', {},
      !r.why && btn([busy && spin(), t(busy ? 'wins.asking' : 'wins.ask')], () => askWhy(r.id), 'small accent', { id: 'why-' + r.id, disabled: busy }),
      !r.why && btn(t('wins.write'), () => openReel(r, { at: 'why' }), 'small quiet', { id: 'write-' + r.id }),
      r.why && draftBtn('reel', r.id, 'wins.repeat', 'small accent'),
      r.why && !tried && btn(t('wins.trial'), () => openVersion(r), 'small', { id: 'try-' + r.id })))
}
function reelRow(r) {
  const fig = (label, v) => h('span', { role: 'cell', class: 'fig', 'data-label': t(label) }, v)
  const late = !r.settled && !r.hours_left
  return h('div', { class: 'tr', role: 'row', 'data-id': r.id },
    h('span', { role: 'cell', class: 'who' }, link(r.name || t('reels.no_name'), () => openReel(r, { at: late ? 'views' : 'title' }), { class: 'link who', id: 'open-row-' + r.id }), r.won && tag(t('reels.won'), 'hit'), r.trial && tag(t('reels.trial')),
      h('small', {}, [dayText(r.posted_at), r.format].filter(Boolean).join(' · '))),
    r.views == null && r.score == null ? h('span', { role: 'cell', class: 'span sub2' }, r.hours_left ? t('trials.waiting', { n: r.hours_left }) : t('trials.no_numbers'))
      : [fig('field.views', count(r.views)), fig('num.score', count(r.score)), fig('num.rate', r.rate == null ? t('num.none') : one(r.rate)), fig('reels.than', !r.settled ? h('small', {}, t('reels.soon')) : r.times == null ? t('num.none') : timesText(r.times))])
}
