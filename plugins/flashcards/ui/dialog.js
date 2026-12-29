// The window over the screen: a card, a deck, or where to move cards.
let G = null
/** `submit` gets the values, and `more` when the window is to stay for another one. What it throws as `bad.<field>` shows under that field. */
function openDialog(title, fields, submit, { save = t('common.save'), more = null } = {}) {
  G = { fields, submit, back: focusKey(), busy: false }
  G.note = h('div', { class: 'note', role: 'alert', hidden: true })
  const form = h('form', {
    onsubmit: (e) => { e.preventDefault(); sendDialog('save') },
    // Some systems send the form with the Enter that ends a composed letter.
    onkeydown: (e) => { if (e.key === 'Enter' && composing(e) && e.target.tagName === 'INPUT') e.preventDefault() },
  }, fields.map((f) => {
    f.bad = h('span', { class: 'bad', role: 'alert', hidden: true })
    f.el.addEventListener('input', () => showBad(f, null))
    return field(f.name, f.el, f.hint, f.bad)
  }), G.note, h('footer', {},
    btn(t('common.cancel'), closeDialog, 'quiet'), h('span', { class: 'gap' }),
    more && btn(more, () => sendDialog('more'), '', { id: 'dialog-next' }),
    h('button', { class: 'btn accent', type: 'submit', id: 'dialog-save' }, save)))
  // A click beside the window would throw away what was written, so it closes only an untouched one.
  const was = JSON.stringify(dialogValues())
  put('over', h('div', { class: 'scrim', onclick: (e) => { if (e.target === e.currentTarget && JSON.stringify(dialogValues()) === was) closeDialog() } },
    h('div', { id: 'dialog', role: 'dialog', 'aria-modal': 'true', 'aria-label': title },
      h('header', {}, h('h2', {}, title), icoBtn('x', t('common.close'), closeDialog)), form)))
  byId('app').inert = true
  fields[0].el.focus()
}
const dialogValues = () => Object.fromEntries(G.fields.map((f) => [f.key, f.el.value]))
function closeDialog() {
  const back = G?.back
  G = null
  byId('app').inert = false
  put('over')
  refocus(back)
}
function showBad(f, text) {
  f.bad.textContent = text ?? ''
  f.bad.hidden = !text
  text ? f.el.setAttribute('aria-invalid', 'true') : f.el.removeAttribute('aria-invalid')
}
async function sendDialog(by) {
  const mine = G
  if (mine.busy) return
  mine.busy = true
  mine.note.hidden = true
  try { await mine.submit(dialogValues(), by) } catch (e) {
    const f = G === mine && mine.fields.find((x) => x.key === badField(e))
    if (f) { showBad(f, errorText(e)); f.el.focus() } else sayError(e)
  }
  mine.busy = false
}
const badField = (e) => /bad\.([a-z]+)/.exec(String(e?.message ?? e))?.[1]

const area = (id, value, rows) => h('textarea', { id, rows, value: value ?? '' })
const aiNote = (on) => on && h('span', { class: 'hint' }, `${t('common.by_ai')}: ${t('common.by_ai_note')}`)
/** `card` to correct one, `deck` to add to it. */
function openCard({ card = null, deck = null }) {
  const front = h('input', { id: 'f-front', autocomplete: 'off', value: card?.front ?? '' })
  const back = area('f-back', card?.back, 2), example = area('f-example', card?.example, 2)
  const added = async (by) => {
    say(t('deck.added'))
    if (by === 'more') {
      for (const el of [front, back, example]) el.value = ''
      front.focus()
    } else closeDialog()
    await load()
  }
  openDialog(t(card ? 'deck.edit_card' : 'deck.add_card'), [
    { key: 'front', name: t('field.front'), el: front },
    { key: 'back', name: t('field.back'), el: back, hint: aiNote(card?.back_ai) },
    { key: 'example', name: t('field.example_optional'), el: example, hint: aiNote(card?.example_ai) },
  ], async (row, by) => {
    if (card) {
      await call('cards.update', { id: card.id, ...row })
      closeDialog()
      return load()
    }
    const r = await call('cards.add', { deck, rows: [row] })
    if (!r.duplicates.length) return added(by)
    fill(G.note, h('span', {}, t('deck.duplicate')), btn(t('deck.add_anyway'), async () => {
      try { await call('cards.add', { deck, rows: [dialogValues()], allow_duplicates: true }) } catch (e) { return sayError(e) }
      G.note.hidden = true
      await added(by)
    }, 'small', { id: 'dialog-anyway' }))
    G.note.hidden = false
  }, { more: !card && t('deck.add_next') })
}
async function editCard(id) {
  try { openCard({ card: await call('cards.get', { id }) }) } catch (e) { sayError(e); load() }
}

const kindOptions = () => ['word', 'term'].map((v) => [v, t('kind.' + v)])
function openDeckForm(deck = null) {
  openDialog(t(deck ? 'decks.edit' : 'decks.add'), [
    { key: 'name', name: t('field.name'), el: h('input', { id: 'f-name', autocomplete: 'off', value: deck?.name ?? '' }) },
    { key: 'kind', name: t('kind.label'), el: select(deck?.kind ?? 'word', kindOptions(), () => {}, { id: 'f-kind' }) },
  ], async (v) => {
    const { id } = await call(deck ? 'decks.update' : 'decks.add', deck ? { id: deck.id, ...v } : v)
    closeDialog()
    deck ? await load() : await openDeck(id)
  })
}

function openMove(ids) {
  const decks = S.decks.filter((d) => d.id !== U.deck)
  if (!decks.length) return say(t('deck.move_none'), { ms: 6000 })
  const el = select(decks[0].id, decks.map((d) => [d.id, d.name]), () => {}, { id: 'f-deck' })
  openDialog(t('deck.move_title'), [{ key: 'deck', name: t('field.deck'), el, hint: h('span', { class: 'hint' }, t('deck.move_note')) }], async () => {
    // The value of an option is a text; the id goes back as the server gave it.
    const deck = decks[el.selectedIndex].id
    let { n, duplicates } = await call('cards.move', { ids, deck })
    closeDialog()
    if (duplicates.length && await confirmAsk(t('deck.move'), t('deck.move_duplicates', { n: duplicates.length }), t('deck.move_anyway')))
      n += (await call('cards.move', { ids: duplicates, deck, allow_duplicates: true })).n
    if (n) say(t('deck.moved', { n }))
    await load()
  }, { save: t('deck.move') })
}
