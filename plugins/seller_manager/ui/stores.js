// The free tab: connected stores, and the screen that takes a marketplace's keys.
const MARKETS = {
  naver: { letter: 'N', site: 'https://apicenter.commerce.naver.com/', fields: [['id'], ['secret', true]], account: 'id' },
  coupang: { letter: 'C', site: 'https://wing.coupang.com/', fields: [['vendor'], ['access'], ['secret', true]], account: 'vendor' },
}
/** The keys themselves are fine: only this computer's address has to be registered again. */
const KEEPS_KEYS = ['ip']
const tile = (market) => h('span', { class: 'tile ' + market, 'aria-hidden': 'true' }, MARKETS[market].letter)
/** The reader's own date, as `2026-12-30`. */
const today = () => { const d = new Date(); return new Date(d - d.getTimezoneOffset() * 60000).toISOString().slice(0, 10) }

function openForm(market, fix = null) {
  const keep = !!fix && KEEPS_KEYS.includes(fix.state)
  UI.form = {
    market, fix, keep, busy: false, shown: false,
    trouble: fix && fix.state !== 'ok' ? { code: fix.state, words: fix.words } : null,
    name: fix?.name ?? '', issued: today(), wing: '', keys: fix ? { [MARKETS[market].account]: fix.account } : {},
  }
  go('stores', 'form')
  loadIp()
}

async function loadIp() {
  UI.ip = { state: 'wait' }
  drawIp()
  const ip = await call('ip').then((r) => r.ip, () => null)
  UI.ip = ip ? { state: 'ok', ip } : { state: 'none' }
  drawIp()
}
function ipBox() {
  if (UI.ip.state === 'ok') return [h('code', {}, UI.ip.ip), icoBtn('copy', t('connect.copy_ip'), () => copyText(UI.ip.ip))]
  if (UI.ip.state === 'wait') return [spin(), h('span', { class: 'sub' }, t('connect.ip_wait'))]
  return [h('span', { class: 'sub' }, t('connect.ip_none')), btn(t('common.retry'), loadIp, 'ghost')]
}
function drawIp() { byId('ip')?.replaceChildren(...ipBox()) }

async function submit() {
  const f = UI.form
  if (f.busy) return
  const missing = !f.keep && MARKETS[f.market].fields.find(([k]) => !f.keys[k]?.trim())
  if (missing) {
    f.trouble = null
    f.empty = missing[0]
    draw()
    return byId('k-' + missing[0])?.focus()
  }
  Object.assign(f, { busy: true, trouble: null, empty: null })
  draw()
  const keys = { market: f.market, name: f.name.trim() || (f.market === 'coupang' ? t('market.coupang') : ''), keys: f.keys, issued: f.issued, wing_id: f.wing }
  try {
    const r = f.keep ? await call('stores.check', { id: f.fix.id }) : f.fix ? await call('stores.rekey', { ...keys, id: f.fix.id }) : await call('stores.connect', keys)
    if (r.ok && f.wing.trim() && SELLER) SELLER.wing_ids[r.id] = f.wing.trim()
    if (UI.form !== f) {
      if (r.ok) toast(t('connect.done'))
      await load()
      return UI.form || draw()
    }
    if (r.ok) {
      toast(t('connect.done'))
      UI.form = null
      await load()
      return go('stores', 'list')
    }
    f.trouble = r.trouble
    if (['key', 'secret', 'vendor', 'denied'].includes(r.trouble.code)) f.keep = false
  } catch (e) {
    if (UI.form !== f) return
    f.trouble = { text: errorText(e) }
  }
  f.busy = false
  draw()
  byId('trouble')?.focus()
}

function troubleBox({ code, words, text }) {
  const market = t('market.' + UI.form.market)
  return h('div', { class: 'alert', role: 'alert', id: 'trouble', tabindex: '-1' }, svg('circle-alert'), h('div', {},
    h('strong', {}, text ?? t(`why.${code}.title`, { market })),
    code && h('p', {}, t(`why.${code}.body`, { market })),
    words && h('p', { class: 'words' }, t('why.words', { market, words }))))
}

function keyField([key, hidden], f) {
  const id = 'k-' + key, label = t(`field.${f.market}.${key}`), empty = f.empty === key
  const box = h('input', { class: 't', id, type: hidden && !f.shown ? 'password' : 'text', 'data-tting-private': hidden || null, autocomplete: 'off', spellcheck: 'false', value: f.keys[key] ?? '', disabled: f.busy, 'aria-invalid': empty ? 'true' : null, 'aria-describedby': empty ? id + '-e' : null, oninput: (e) => { f.keys[key] = e.target.value } })
  const eye = hidden && icoBtn(f.shown ? 'eye-off' : 'eye', t(f.shown ? 'field.hide' : 'field.show', { label }), () => { f.shown = !f.shown; draw(); byId(id).focus() })
  return h('div', { class: 'field' }, h('label', { for: id }, label), h('div', { class: hidden ? 'with' : null }, box, eye), empty && h('p', { class: 'bad', id: id + '-e' }, t('field.empty', { label })))
}

function formScreen() {
  const f = UI.form, { site, fields } = MARKETS[f.market], market = t('market.' + f.market)
  const step = (n, extra) => h('li', { class: n === 2 && f.trouble?.code === 'ip' ? 'hot' : null }, h('span', { class: 'n num', 'aria-hidden': 'true' }, n), h('div', { class: 'c' }, h('strong', {}, t(`connect.${f.market}_${n}`)), extra, h('ul', { class: 'how' }, [1, 2, 3, 4].map((i) => `connect.${f.market}_${n}_${i}`).filter((k) => typeof raw(k) === 'string').map((k) => h('li', {}, t(k))))))
  const word = f.busy ? 'connect.going' : f.trouble ? 'connect.again' : 'connect.go'
  return [
    head(f.fix ? t('connect.fix', { name: f.fix.name }) : t('connect.title', { market }), { back: () => go('stores', STATE.stores.length && f.fix ? 'list' : 'pick') }),
    h('div', { class: 'body' }, h('div', { class: 'conn' },
      h('ol', { class: 'steps' },
        step(1, h('button', { class: 'btn', type: 'button', onclick: () => openUrl(site) }, svg('external-link'), t(`connect.open_${f.market}`))),
        step(2, h('div', { class: 'ip', id: 'ip', role: 'status' }, ipBox())),
        step(3)),
      h('form', { class: 'form', novalidate: true, onsubmit: (e) => { e.preventDefault(); submit() } },
        f.trouble && troubleBox(f.trouble),
        !f.keep && [
          h('div', { class: 'field' }, h('label', { for: 'k-name' }, t('field.name'), h('em', {}, t('field.name_note'))),
            h('input', { class: 't', id: 'k-name', maxlength: 40, value: f.name, disabled: f.busy, placeholder: f.market === 'naver' ? t('field.name_auto') : market, oninput: (e) => { f.name = e.target.value } })),
          fields.map((x) => keyField(x, f)),
          f.market === 'coupang' && h('div', { class: 'field' }, h('label', { for: 'k-issued' }, t('field.issued')),
            h('input', { class: 't', id: 'k-issued', type: 'date', max: today(), value: f.issued, disabled: f.busy, onchange: (e) => { f.issued = e.target.value } }),
            h('p', { class: 'sub' }, t('field.issued_note'))),
          f.market === 'coupang' && !f.fix && h('div', { class: 'field' }, h('label', { for: 'k-wing' }, t('need.wing'), h('em', {}, t('common.optional'))),
            h('input', { class: 't', id: 'k-wing', autocomplete: 'off', spellcheck: 'false', value: f.wing, disabled: f.busy, oninput: (e) => { f.wing = e.target.value } }),
            h('p', { class: 'sub' }, t('field.wing_note'))),
        ],
        h('button', { class: 'btn primary lg', type: 'submit', disabled: f.busy, 'aria-busy': f.busy ? 'true' : null }, f.busy && spin(), t(word)),
        f.keep && btn(t('connect.new_keys'), () => { f.keep = false; f.trouble = null; draw(); byId('k-' + fields[0][0]).focus() }, 'ghost'),
        h('p', { class: 'lock' }, svg('key-round', 14), t('connect.safe'))))),
  ]
}

const pickScreen = () => [
  head('', { back: STATE.stores.length ? () => go('stores', 'list') : null }),
  h('div', { class: 'body' }, h('div', { class: 'pick' }, h('h2', { tabindex: '-1' }, t('stores.which')),
    h('ul', {}, Object.keys(MARKETS).map((m) => h('li', {}, h('button', { type: 'button', onclick: () => openForm(m) }, tile(m),
      h('span', { class: 'who' }, h('strong', {}, t('market.' + m)), h('span', { class: 'sub' }, t(`stores.need_${m}`)), m === 'coupang' && [h('span', { class: 'sub' }, t('stores.papers_coupang')), h('span', { class: 'sub' }, t('stores.pictures_coupang'))]), svg('chevron-right'))))))),
]

function stateOf(s) {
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
  open && h('dl', { class: 'more', id },
    [['stores.ship', placeText(s.places.ship)], ['stores.back', placeText(s.places.back)], [`field.${s.market}.${MARKETS[s.market].account}`, s.account], s.key_ends && ['stores.key_ends', dayText(s.key_ends)], s.market === 'coupang' && ['photos.title', placeName()]]
      .filter(Boolean).map(([k, v]) => [h('dt', {}, t(k)), h('dd', {}, v)]),
    h('div', { class: 'end' }, s.market === 'coupang' && btn(t('photos.change'), () => { closeHost(true); go('stores', 'photos') }, 'ghost', { 'data-k': 'photos-' + s.id }), s.state === 'ok' && !s.ending && btn(t('stores.fix_keys'), () => openForm(s.market, { ...s, state: 'ok' }), 'ghost'), btn(t('stores.leave'), () => disconnect(s), 'ghost'))))
}
const listScreen = () => [
  head(t('tab.stores'), { side: h('button', { class: 'btn', type: 'button', onclick: () => go('stores', 'pick') }, svg('plus'), t('stores.add')) }),
  h('div', { class: 'body' }, h('ul', { class: 'stores' }, STATE.stores.map(storeRow))),
]
const storesTab = () => UI.view === 'form' && UI.form ? formScreen() : UI.view === 'pick' || !STATE.stores.length ? pickScreen() : UI.view === 'photos' ? photosScreen() : listScreen()
