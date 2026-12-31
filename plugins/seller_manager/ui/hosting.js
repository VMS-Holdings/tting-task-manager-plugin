// Where photos go up for Coupang, which takes them only as addresses. The seller chooses once, for every product.
const HOST = { form: null, busy: false, bad: null, empty: null, open: false }
const closeHost = (open = false) => Object.assign(HOST, { form: null, bad: null, empty: null, open })
const PHOTOS_SENT = 10
const naverShows = () => working('naver').length > 0
const placeReady = () => ({ ftp: !!SELLER.photo_host, paste: true, naver: naverShows() })[SELLER.photo_place] ?? false
const hostName = () => SELLER.photo_host.name || new URL(SELLER.photo_host.web).hostname
const placeName = () => !placeReady() ? t('photos.none') : { ftp: hostName, paste: () => t('photos.paste'), naver: () => t('photos.naver') }[SELLER.photo_place]()
async function choosePlace(k) {
  if (HOST.busy) return
  answer('photo_place', k); HOST.open = true; draw()
  if (k !== 'paste') return
  try { for (const p of (await call('photos.thumbs', { ids: [...PHOTOS.keys()] })).photos) PHOTOS.get(p.id).address = p.address } catch (e) { return tell(e) }
  draw()
}

// ---------- the seller's own hosting ----------
const toEdit = () => document.querySelector('[data-k="host-edit"]')?.focus()
async function linkHost() {
  const f = HOST.form
  if (HOST.busy) return
  const empty = ['ftp', 'user', 'pass', 'web'].find((k) => !f[k].trim() && !(k === 'pass' && SELLER.photo_host))
  Object.assign(HOST, { empty, bad: null, busy: !empty }); draw()
  if (empty) return byId('h-' + empty)?.focus()
  try {
    await flushSeller()
    knowSeller((await job('photos.host', f)).seller)
    HOST.form = null
    toast(t('photos.linked', { name: hostName() }))
  } catch (e) { HOST.bad = e.message }
  HOST.busy = false; draw()
  if (HOST.bad) byId('host-bad')?.focus()
  else toEdit()
}
async function leaveHost() {
  if (!await confirmAsk(t('photos.leave_title'), t('photos.leave_body'), t('photos.leave'), true)) return
  try { await flushSeller(); knowSeller((await call('photos.host_leave')).seller) } catch (e) { return tell(e) }
  closeHost(true); draw()
}
function hostBody() {
  const host = SELLER.photo_host
  if (host && !HOST.form) return [h('div', { class: 'linked' }, mark('ok', t('photos.linked', { name: hostName() })), h('span', { class: 'sub' }, host.web),
    btn(t('photos.edit'), () => { HOST.form = { ...host, pass: '', plain: false }; draw(); byId('h-name').focus() }, 'ghost', { 'data-k': 'host-edit' }), btn(t('photos.leave'), leaveHost, 'ghost')),
  host.plain && h('p', { class: 'sub' }, t('photos.plain')), h('p', { class: 'sub' }, t('photos.gone'))]
  const f = HOST.form ??= { name: '', ftp: '', user: '', pass: '', dir: '', web: '', plain: false }
  const box = (k, placeholder, extra = {}) => field(t('photos.' + k), textBox(f[k], (v) => { f[k] = v; f.plain = false; HOST.bad = HOST.empty = null; byId('host-bad')?.remove(); byId('h-' + k)?.removeAttribute('aria-invalid') }, { id: 'h-' + k, 'aria-invalid': HOST.empty === k ? 'true' : null, maxlength: 200, disabled: HOST.busy, spellcheck: 'false', placeholder, ...extra }), { id: 'h-' + k, note: ['name', 'dir'].includes(k) ? t('common.optional') : null })
  return [h('div', { class: 'grid' }, box('name', t('photos.name_eg')), box('ftp', 'ftp.example.com'), box('user', ''), box('pass', host ? t('photos.pass_same') : '', { type: 'password', 'data-tting-private': true }), box('dir', '/goods'), box('web', 'https://img.example.com/goods')),
    h('p', { class: 'lock' }, svg('key-round', 14), t('photos.safe')),
    HOST.bad && h('div', { class: 'alert', role: 'alert', id: 'host-bad', tabindex: '-1' }, svg('circle-alert'), h('div', {}, h('p', {}, errorText(new Error(HOST.bad))), HOST.bad === 'error.host_plain' && btn(t('photos.plain_go'), () => { f.plain = true; linkHost() }, '', { 'data-k': 'host-plain' }))),
    h('div', { class: 'linked' }, btn([HOST.busy && spin(), t(HOST.busy ? 'photos.checking' : 'photos.check')], linkHost, '', { disabled: HOST.busy, 'data-k': 'host-check' }),
      host && [btn(t('common.cancel'), () => { closeHost(true); draw(); toEdit() }, 'ghost', { disabled: HOST.busy }), btn(t('photos.leave'), leaveHost, 'ghost', { disabled: HOST.busy })])]
}

// ---------- addresses the seller has already ----------
const photosOf = (p) => [...new Set([...p.body.photos.slice(0, PHOTOS_SENT), ...wholePage(p)])]
/** The address as a browser writes it, or null when Coupang would not take it. */
function tidyAddress(text) {
  const line = text.trim()
  let u
  try { u = new URL(line) } catch { return null }
  return !/\s/.test(line) && /^https?:$/.test(u.protocol) && !u.username && !u.password && u.hostname.includes('.') && ['', '80', '443'].includes(u.port) && u.pathname.length > 1 && u.href.length <= 200 ? u.href : null
}
/** What is written for each photo and not saved yet. */
const ADDRESSES = new Map()
const addressOf = (id) => ADDRESSES.get(id) ?? PHOTOS.get(id)?.address ?? ''
const addressed = (ids) => ids.every((id) => tidyAddress(addressOf(id)))
async function flushAddresses() {
  const all = [...ADDRESSES].map(([id, text]) => [id, tidyAddress(text)]).filter(([, url]) => url)
  if (!all.length) return
  await call('photos.paste', { addresses: Object.fromEntries(all) })
  for (const [id, url] of all) {
    const photo = PHOTOS.get(id)
    if (photo) photo.address = url
    if (tidyAddress(ADDRESSES.get(id) ?? '') === url) ADDRESSES.delete(id)
  }
}
function addressNote(ids) {
  const all = ids.map(addressOf).filter((x) => x.trim()), bad = all.find((x) => !tidyAddress(x))
  if (bad) return h('p', { class: 'bad' }, t('photos.paste_bad', { line: bad.trim().slice(0, 80) }))
  return addressed(ids) ? mark('ok', t('photos.paste_ok')) : h('p', { class: 'sub' }, t('photos.paste_how', { now: all.length, all: ids.length }))
}
function addressBox(p, ids, touched) {
  const note = `address-note-${p.id}`, { photos, page } = p.body, all = photos.slice(0, PHOTOS_SENT).every((id) => ids.includes(id))
  const label = (id) => {
    const [n, at, last] = [photos, page.photos, SELLER.notice.photos].map((list) => list.indexOf(id) + 1)
    return n && (all || !at && !last) ? t('reg.photo_n', { n }) : at ? t('photos.page_n', { n: at }) : t('reg.guide_n', { n: last })
  }
  const wrong = (id) => String(!!addressOf(id).trim() && !tidyAddress(addressOf(id)))
  const typed = (id) => (e) => { ADDRESSES.set(id, e.target.value); e.target.setAttribute('aria-invalid', wrong(id)); swap(note, addressNote(ids)); touched() }
  /** Several lines at once fill the boxes from here on. */
  const pasted = (n) => (e) => {
    const all = e.clipboardData.getData('text').split(/\s+/).filter(Boolean)
    if (all.length < 2 || !all.every((x) => /^https?:\/\//i.test(x))) return
    e.preventDefault()
    ids.slice(n, n + all.length).forEach((id, k) => ADDRESSES.set(id, all[k]))
    if (all.length > ids.length - n) toast(t('photos.paste_more', { n: all.length - ids.length + n }), 'info')
    draw(); flushAddresses().catch(tell)
  }
  return [h('div', { class: 'addresses' }, ids.map((id, n) => h('label', {}, thumbOf(id, 'mini'), h('span', { class: 'lab' }, label(id)),
    h('input', { class: 't', type: 'url', 'data-k': `address-${p.id}-${id}`, 'aria-label': `${label(id)}, ${p.name}`, 'aria-invalid': wrong(id), autocomplete: 'off', spellcheck: 'false', placeholder: 'https://', value: addressOf(id), oninput: typed(id), onpaste: pasted(n), onchange: () => flushAddresses().catch(tell) })))),
  h('div', { id: note, role: 'status' }, addressNote(ids))]
}

// ---------- choosing ----------
/** `inner`: what goes below pasting. */
function placePicker(inner) {
  const now = SELLER.photo_place, host = ['ftp', 'paste'].includes(now)
  const one = (k, on, off, set, body) => h('div', { class: 'place' + (off ? ' off' : '') }, h('label', {}, h('input', { type: 'radio', name: 'place', checked: on, disabled: off || HOST.busy, 'data-k': 'place-' + k, onchange: set }),
    h('span', {}, h('b', {}, t('photos.' + k)), h('span', { class: 'sub' }, t(!off ? `photos.${k}_note` : STATE.stores.some((s) => s.market === k) ? 'photos.naver_broken' : 'photos.naver_off')))), on && h('div', { class: 'inner' }, body()))
  return h('div', { class: 'places', role: 'radiogroup', 'aria-label': t('photos.title') },
    one('host', host, false, () => choosePlace('ftp'), () => [segments(now, [['ftp', t('photos.link')], ['paste', t('photos.paste')]], choosePlace), now === 'ftp' ? hostBody() : [inner?.() ?? h('p', { class: 'sub' }, t('photos.paste_later')), h('p', { class: 'sub' }, t('photos.gone'))]]),
    one('naver', now === 'naver' && naverShows(), !naverShows(), () => choosePlace('naver'), () => h('p', { class: 'sub' }, t('photos.naver_how'))))
}
/** `p`: the one product being sent. Many at once each have an item of their own. */
function placeNeed(p, ids = p && photosOf(p)) {
  const pasting = () => !!p && SELLER.photo_place === 'paste'
  return { key: 'photos', title: t('photos.title'), done: () => placeReady() && (!pasting() || addressed(ids)), body: (touched) => {
    const inner = p && (() => addressBox(p, ids, touched))
    if (placeReady() && !HOST.open) return [h('div', { class: 'linked' }, h('span', {}, placeName()), btn(t('photos.change_short'), () => { HOST.open = true; draw(); document.querySelector('.places input:checked, .places input')?.focus() }, 'ghost', { 'data-k': 'place-change' })), pasting() && inner()]
    return [h('p', {}, t('photos.why')), placePicker(inner)]
  } }
}
const addressNeed = (p, ids = photosOf(p)) => ({ key: 'addresses-' + p.id, title: t('photos.addresses'), note: p.name, done: () => addressed(ids), body: (touched) => addressBox(p, ids, touched) })
const placeSent = () => (SELLER.photo_place === 'paste' ? t('photos.pasted') : placeName())
/** `where`: the place when they were sent. */
const photosKept = (ids, where, naver) => h('section', { class: 'rest' }, h('h3', { class: 'sec' }, t('photos.where')), h('div', { class: 'linked' }, h('div', { class: 'minis' }, ids.map((id) => thumbOf(id, 'mini'))), h('span', {}, where)), !naver && h('p', { class: 'sub' }, t('photos.gone')))
const photosScreen = () => [head(t('photos.title'), { back: () => go('stores', 'list') }), h('div', { class: 'body' }, h('div', { class: 'edit' }, h('p', {}, t('photos.change_note')), placePicker()))]
