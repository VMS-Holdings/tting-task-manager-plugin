// The decks, and the cards of one deck.
const DECKS = { draw: drawDecks }
const openDeck = (id) => { U.deck = id; return go('deck') }
const count = (n) => t('common.cards', { n })
function drawDecks() {
  const add = (cls) => btn([svg('plus'), t('decks.add')], () => openDeckForm(), cls, { id: 'add-deck' })
  if (!S.decks.length) return show(h('section', { class: 'welcome' }, heading(t('decks.empty')), h('p', { class: 'lead' }, t('decks.empty_body')),
    h('div', { class: 'acts' }, add('accent big'), btn(t('tabs.make'), openMake, 'big'))))
  show(h('div', { class: 'title' }, heading(t('decks.title')), h('span', { class: 'gap' }), add('')),
    h('section', { class: 'card' },
      h('div', { class: 'lines decks' }, S.decks.map((d) => h('button', { class: 'line', type: 'button', 'data-deck': d.id, 'data-key': 'deck-' + d.id, onclick: () => openDeck(d.id) },
        h('span', { class: 'what' }, h('b', {}, d.name), h('span', { class: 'sub' }, `${t('kind.' + d.kind)} · ${count(d.cards)}`)),
        h('span', { class: 'fact' }, h('span', { class: 'sub' }, t('decks.due')), h('b', { class: 'num' }, comma(d.due))),
        h('span', { class: 'fact' }, h('span', { class: 'sub' }, t('decks.learned')), h('b', { class: 'num' }, percent(d.learned))),
        svg('right')))),
      h('p', { class: 'hint' }, `${t('decks.learned')}: ${t('decks.learned_note')}`)))
}

// ---------- one deck ----------
const PAGE = 200
/** What the server gave, and how it is looked at. */
const D = { deck: null, found: 0, cards: [], sort: 'made', most: PAGE, chosen: new Set() }
const DECK = {
  open: () => { Object.assign(D, { sort: 'made', most: PAGE, chosen: new Set() }); findBox.value = '' },
  read: () => call('deck', { id: U.deck, find: findBox.value.trim(), sort: D.sort, most: D.most }),
  take: (r) => {
    Object.assign(D, r)
    const here = new Set(D.cards.map((c) => c.id))
    D.chosen = new Set([...D.chosen].filter((id) => here.has(id)))
  },
  lost: () => { closeDialog(); say(t('error.no_deck')); go('decks') },
  draw: drawDeck,
}
let findTimer
/** Another way to look: what was chosen may be out of sight, so it is let go. */
function look(what) { Object.assign(D, { most: PAGE, chosen: new Set() }, what); return load() }
const findBox = h('input', { id: 'find', type: 'search', autocomplete: 'off', oninput: () => { clearTimeout(findTimer); findTimer = setTimeout(() => { if (U.view === 'deck') look() }, 200) } })
const findField = h('div', { class: 'find' }, svg('search'), findBox)
const deckHead = h('div', {}), deckTools = h('div', { class: 'tools' }), deckTable = h('div', {}), deckPicked = h('div', {})
const deckRoot = h('div', { class: 'deck' }, deckHead, deckTools, deckTable, deckPicked)

function drawDeck() {
  const d = D.deck, empty = !d.cards
  const add = (cls) => btn([svg('plus'), t('deck.add_card')], () => openCard({ deck: d.id }), cls, { id: 'add-card' })
  fill(deckHead,
    h('div', { class: 'title' }, icoBtn('left', t('common.back'), () => go('decks'), { id: 'back' }),
      h('div', {}, heading(d.name), h('p', { class: 'sub' }, `${t('kind.' + d.kind)} · ${count(d.cards)} · ${t('decks.learned')} ${percent(d.learned)}`)),
      h('span', { class: 'gap' }),
      btn(t('decks.edit'), () => openDeckForm(d), 'small quiet', { id: 'edit-deck' }), btn(t('decks.delete'), deleteDeck, 'small quiet danger', { id: 'delete-deck' })),
    !empty && h('div', { class: 'acts' },
      d.due > 0 && btn(t('deck.study_due', { n: d.due }), () => startStudy({ source: 'due', deck: d.id }), 'accent', { id: 'study-due' }),
      btn(t('deck.study_all'), () => startStudy({ source: 'deck', deck: d.id }), '', { id: 'study-all' }), add('')))
  findBox.placeholder = t('deck.find')
  findBox.setAttribute('aria-label', t('deck.find'))
  deckTools.hidden = empty
  fill(deckTools, findField, h('span', { class: 'gap' }),
    h('label', { class: 'inline' }, h('span', { class: 'sub' }, t('deck.sort')), select(D.sort, ['made', 'due', 'wrong'].map((v) => [v, t('deck.sort_' + v)]), (sort) => look({ sort }), { id: 'sort' })))
  fill(deckTable, empty
    ? h('section', { class: 'card empty' }, h('p', {}, t('deck.empty')), h('div', { class: 'acts' }, add('accent'), btn(t('tabs.make'), openMake)))
    : D.cards.length ? cardTable()
      : h('section', { class: 'card empty' }, h('p', {}, t('deck.not_found')), h('div', { class: 'acts' }, btn(t('deck.clear_find'), () => { findBox.value = ''; look(); findBox.focus() }))))
  drawPicked()
  show(deckRoot)
}
function cardTable() {
  const all = h('input', { type: 'checkbox', id: 'choose-cards', 'aria-label': t('deck.choose_all'), onchange: () => {
    D.chosen = new Set(all.checked ? D.cards.map((c) => c.id) : [])
    for (const el of deckTable.querySelectorAll('[data-card] input')) el.checked = all.checked
    drawPicked()
  } })
  const head = (key, cls) => h('th', { scope: 'col', class: cls }, t('field.' + key))
  return h('section', { class: 'card table' }, h('table', {},
    h('thead', {}, h('tr', {}, h('th', { class: 'c-pick' }, all), head('front'), head('back'), head('example'), head('box', 'c-num'), head('due', 'c-day'), head('wrong', 'c-num'), h('th', { class: 'c-pick' }, h('span', { class: 'unseen' }, t('common.edit'))))),
    h('tbody', {}, D.cards.map(cardRow))),
    D.found > D.cards.length && h('div', { class: 'acts more' }, btn(t('common.more'), () => { D.most += PAGE; load() }, '', { id: 'more' }), h('span', { class: 'sub num' }, `${comma(D.cards.length)}/${comma(D.found)}`)))
}
function cardRow(c) {
  const on = h('input', { type: 'checkbox', checked: D.chosen.has(c.id), 'data-key': 'card-' + c.id, 'aria-label': t('deck.choose', { front: c.front }), onchange: () => { D.chosen[on.checked ? 'add' : 'delete'](c.id); drawPicked() } })
  return h('tr', { 'data-card': c.id, onclick: (e) => { if (!e.target.closest('.c-pick') && !String(getSelection())) editCard(c.id) } },
    h('td', { class: 'c-pick' }, on), h('td', { class: 'front' }, c.front), h('td', {}, c.back, ' ', aiTag(c.back_ai)), h('td', { class: 'sub' }, c.example, ' ', aiTag(c.example && c.example_ai)),
    h('td', { class: 'c-num num' }, comma(c.box)), h('td', { class: 'c-day num' }, c.due_now ? h('b', {}, t('deck.due_today')) : dayText(c.due, { month: 'short', day: 'numeric' })), h('td', { class: 'c-num num' }, comma(c.wrong)),
    h('td', { class: 'c-pick' }, icoBtn('edit', `${t('deck.edit_card')}: ${c.front}`, () => editCard(c.id), { 'data-key': 'edit-' + c.id })))
}
/** Drawn apart from the table, which may have thousands of rows. */
function drawPicked() {
  const n = D.chosen.size, all = deckTable.querySelector('#choose-cards')
  if (all) { all.checked = n > 0 && n === D.cards.length; all.indeterminate = n > 0 && n < D.cards.length }
  fill(deckPicked, n > 0 && h('div', { class: 'picked' }, h('span', { class: 'num' }, t('deck.chosen', { n })), h('span', { class: 'gap' }),
    btn(t('deck.move'), () => openMove([...D.chosen]), 'small', { id: 'move' }), btn(t('common.delete'), deleteCards, 'small danger', { id: 'delete-cards' })))
}
async function deleteCards() {
  const ids = [...D.chosen]
  if (!await confirmAsk(t('deck.delete_title'), t('deck.delete_ask', { n: ids.length }), t('common.delete'), true)) return
  await run(async () => { const { n } = await call('cards.delete', { ids }); say(t('deck.deleted', { n })) })
}
let deleting = false
async function deleteDeck() {
  if (deleting) return
  deleting = true
  try { await removeDeck() } finally { deleting = false }
}
async function removeDeck() {
  const { id, name, cards } = D.deck
  if (!await confirmAsk(t('decks.delete'), t('decks.delete_ask', { n: cards, name }), t('decks.delete'), true)) return
  try { await call('decks.delete', { id }) } catch (e) { sayError(e); return load() }
  say(t('decks.deleted'))
  await go('decks')
}
