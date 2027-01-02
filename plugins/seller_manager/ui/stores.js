// The free tab: connected stores. connect.js has the screens that lead to one.
/** `real`: the marketplace's own guide, with pictures of its pages. */
const MARKETS = {
  naver: { letter: 'N', site: 'https://apicenter.commerce.naver.com/', fields: [['id'], ['secret', true]], account: 'id' },
  coupang: { letter: 'C', site: 'https://wing.coupang.com/', real: 'https://developers.coupang.com/ko/getting-started/issue-open-api-keynew?market=KR', fields: [['vendor'], ['access'], ['secret', true]], account: 'vendor' },
}
/** The keys themselves are fine: only this computer's address has to be registered again. */
const KEEPS_KEYS = ['ip']
const tile = (market) => h('span', { class: 'tile ' + market, 'aria-hidden': 'true' }, MARKETS[market].letter)
/** The reader's own date, as `2026-12-30`. */
const today = () => { const d = new Date(); return new Date(d - d.getTimezoneOffset() * 60000).toISOString().slice(0, 10) }

function stateOf(s) {
  if (s.state === 'wait') return [mark('wait', t('state.wait')), h('button', { class: 'btn', type: 'button', 'data-k': 'now-' + s.id, disabled: UI.checking === s.id, onclick: () => checkNow(s) }, UI.checking === s.id && spin(), t('wait.now'))]
  if (s.state !== 'ok') return [mark('bad', t(`state.${s.state}`)), btn(t(KEEPS_KEYS.includes(s.state) ? 'stores.fix_ip' : 'stores.fix_keys'), () => openForm(s.market, s))]
  if (s.ending) return [mark('warn', s.days_left < 0 ? t('state.ended') : t('state.ending', { n: s.days_left })), btn(t('stores.fix_keys'), () => openForm(s.market, s))]
  return [mark('ok', t('state.ok'))]
}
function placeText(list) {
  if (!list) return t('stores.places_unread')
  if (!list.length) return t('stores.places_none')
  const first = [list[0].name, list[0].address].filter(Boolean).join(', ')
  return list.length > 1 ? t('stores.places_more', { first, n: list.length - 1 }) : first
}
const dayText = (day) => new Intl.DateTimeFormat(lang, { dateStyle: 'long' }).format(new Date(day + 'T00:00'))

async function rename(s, name) {
  UI.naming = null
  if (name.trim() && name.trim() !== s.name) try { await call('stores.rename', { id: s.id, name: name.trim() }) } catch (e) { toast(errorText(e), 'error') }
  await load()
  draw()
}
function nameForm(s) {
  const box = h('input', { class: 't', id: 'k-name', maxlength: 40, value: UI.naming.text, 'aria-label': t('field.name'), autocomplete: 'off', oninput: () => { UI.naming.text = box.value } }), stop = () => { UI.naming = null; draw() }
  return h('form', { class: 'naming', onsubmit: (e) => { e.preventDefault(); rename(s, box.value) }, onkeydown: (e) => { if (e.key === 'Escape') { e.stopPropagation(); stop() } } }, box, h('button', { class: 'btn', type: 'submit' }, t('common.save')), btn(t('common.cancel'), stop, 'ghost'))
}

async function disconnect(s) {
  if (!await confirmAsk(t('stores.leave_title', { name: s.name }), t('stores.leave_body', { market: t('market.' + s.market) }), t('stores.leave'), true)) return
  try { await call('stores.remove', { id: s.id }) } catch (e) { toast(errorText(e), 'error') }
  await load()
  go('stores', STATE.stores.length ? 'list' : 'pick')
}

function storeRow(s) {
  const open = UI.open === s.id, id = 'more-' + s.id
  return h('li', {}, h('div', { class: 'store' }, tile(s.market),
    h('div', { class: 'who' }, h('strong', {}, s.name), s.name !== t('market.' + s.market) && h('span', { class: 'sub' }, t('market.' + s.market))),
    stateOf(s),
    icoBtn(open ? 'chevron-down' : 'chevron-right', t('stores.details', { name: s.name }), () => { UI.open = open ? null : s.id; draw() }, { 'aria-expanded': String(open), 'aria-controls': open ? id : null, 'data-k': 'open-' + s.id })),
  open && h('dl', { class: 'more', id }, UI.naming?.id === s.id && [h('dt', {}, t('field.name')), h('dd', {}, nameForm(s))],
    [['stores.ship', placeText(s.places.ship)], ['stores.back', placeText(s.places.back)], [`field.${s.market}.${MARKETS[s.market].account}`, s.account], s.key_ends && ['stores.key_ends', dayText(s.key_ends)], s.market === 'coupang' && ['photos.title', placeName()]]
      .filter(Boolean).map(([k, v]) => [h('dt', {}, t(k)), h('dd', {}, v)]),
    h('div', { class: 'end' }, UI.naming?.id !== s.id && btn(t('stores.rename'), () => { UI.naming = { id: s.id, text: s.name }; draw(); byId('k-name').select() }, 'ghost', { 'data-k': 'name-' + s.id }), s.market === 'coupang' && btn(t('photos.change'), () => { closeHost(true); go('stores', 'photos') }, 'ghost', { 'data-k': 'photos-' + s.id }), ['ok', 'wait'].includes(s.state) && !s.ending && btn(t('stores.fix_keys'), () => openForm(s.market, s), 'ghost'), btn(t('stores.leave'), () => disconnect(s), 'ghost'))))
}
const listScreen = () => [
  head(t('tab.stores'), { side: h('button', { class: 'btn', type: 'button', onclick: () => go('stores', 'pick') }, svg('plus'), t('stores.add')) }),
  h('div', { class: 'body' }, h('ul', { class: 'stores' }, STATE.stores.map(storeRow))),
]
const storesTab = () => UI.view === 'form' && UI.form ? guideScreen() : UI.view === 'done' && joined() ? doneScreen() : UI.view === 'pick' || !STATE.stores.length ? pickScreen() : UI.view === 'photos' ? photosScreen() : listScreen()
