// What to film: suggestions to pick from, ideas to film, and those that are posted.
function drawIdeas() {
  const all = S.ideas.filter((i) => !i.version)
  const waiting = all.filter((i) => i.suggested), todo = all.filter((i) => !i.suggested && !i.reel_id), posted = all.filter((i) => i.reel_id)
  put('at-ideas',
    waiting.length > 0 && h('section', { class: 'part' }, h('h2', { id: 'waiting', tabindex: '-1' }, t('ideas.waiting')), h('p', { class: 'sub2' }, t('ideas.waiting_hint')),
      waiting.map((i) => ideaCard(i, [
        btn(t('ideas.keep'), () => run(() => call('idea.keep', { ids: [i.id] })), 'small accent', { id: 'keep-' + i.id }),
        btn(t('ideas.drop'), () => run(() => call('idea.delete', { ids: [i.id] })), 'small quiet', { id: 'drop-' + i.id })]))),
    h('section', { class: 'part' }, h('header', {}, h('h2', {}, t('ideas.todo')), btn(t('idea.new'), () => openIdea(), 'small', { id: 'new-idea' })),
      todo.length ? todo.map((i) => ideaCard(i, [btn(t('posted.keep'), () => openPosted(i), 'small', { id: 'posted-' + i.id }), btn(t('panel.edit'), () => openIdea(i), 'small quiet', { id: 'idea-' + i.id })]))
        : h('p', { class: 'empty' }, t(S.refs.length ? 'ideas.empty' : 'ideas.empty_refs'))),
    posted.length > 0 && h('section', { class: 'part' }, folder('posted', t('ideas.posted', { n: posted.length }), !!U.posted, () => { U.posted = !U.posted; drawIdeas(); byId('posted').focus() }),
      U.posted && posted.map((i) => h('div', { class: 'item' }, h('div', { class: 'what' }, i.title), h('div', { class: 'choose' },
        btn(t('ideas.see'), () => { const r = S.reels.find((x) => x.id === i.reel_id); if (r) openReel(r) }, 'small', { id: 'see-' + i.id }),
        btn(t('ideas.unlink'), () => run(() => call('idea.link', { id: i.id, reel_id: null })), 'small quiet', { id: 'unlink-' + i.id }))))))
}
/** What is borrowed stands apart from what is one's own. */
function ideaCard(i, acts) {
  const borrowed = i.ref_id || i.credit || i.from_id
  return h('article', { class: 'card', 'data-id': i.id }, h('header', {}, h('h3', {}, i.title), i.format && tag(i.format)),
    h('div', { class: 'split' },
      h('div', {}, borrowed && h('span', { class: 'name' }, i.credit ? t('ideas.borrowed', { name: i.credit }) : i.from ? t('ideas.repeated', { name: i.from }) : t('ideas.borrowed_plain')), i.hook && h('p', { class: 'hook' }, i.hook), partLine(t('field.place'), i.place)),
      i.flow && h('div', {}, h('span', { class: 'name' }, t('ideas.own')), h('ol', { class: 'steps' }, i.flow.split('\n').filter(Boolean).map((x) => h('li', {}, x))))),
    h('footer', {}, acts))
}
