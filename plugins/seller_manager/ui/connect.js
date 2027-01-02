// Connecting a store: one thing to do at a time, beside a picture of the marketplace's own page with the same numbers.
/** Half-done connections of this session, with what was pasted. Only the step outlives it. */
const DRAFTS = {}
const SITES = { naver: 'apicenter.commerce.naver.com', coupang: 'wing.coupang.com' }
/** The value a marketplace means when it says one is wrong. */
const WRONG = { naver: { key: 'id', secret: 'secret' }, coupang: { key: 'access', secret: 'secret', vendor: 'vendor' } }

// ---------- pictures of the marketplaces' pages ----------
/** The words on those pages, which are in Korean for every reader. */
const SEEN = {
  login: '로그인', start: '커머스API센터 시작하기', edit: '수정', ok: '확인',
  menu_1: '상품관리', menu_2: '가격관리', menu_3: '주문/배송', menu_4: '정산', my_id: '내 아이디', info: '판매자정보', account: '계정정보', info_more: '추가판매정보', leave: '로그아웃',
  keys: 'OPEN API 키 발급', key_go: 'API Key 발급 받기', use: '키의 사용 목적을 골라주세요', open_api: 'OPEN API', agree: '약관 동의 및 Key 발급받기', agree_1: 'API 이용 약관에 동의합니다', agree_2: '카테고리 자동 매칭 서비스 이용에 동의합니다', cancel: '취소',
  how: '업체 입력 방식', linker: '연동업체 선택', own: '자체개발(직접입력)', company: '업체명', url: 'URL', ip: 'IP 주소', vendor: '업체코드', until: '유효 기간', left: '180일 남음', ending: '7일 남음', again: '재발급', drop: '삭제', access: 'Access Key', secret: 'Secret Key', link_info: '연동 정보',
}
const hit = (n, key) => h('span', { class: 'hit' }, h('b', {}, n), SEEN[key])
/** A button whose name nobody here has seen. */
const unseen = (n) => h('span', { class: 'hit' }, h('b', {}, n), h('span', { class: 'ln blank' }))
const plain = (key) => h('span', { class: 'but' }, SEEN[key])
const place = (key) => h('span', { class: 'at' }, SEEN[key])
const row = (...x) => h('div', { class: 'rowx' }, x)
const card = (...x) => h('div', { class: 'card' }, x)
const line = (w) => h('span', { class: 'ln', style: `width:${w}%` })
const cell = (n, key, ...value) => h('div', { class: 'cellx' }, h('span', { class: 'cl' }, SEEN[key]), h('span', { class: 'cv' + (n ? ' on' : '') }, n > 0 && h('b', {}, n), value))
const ipText = () => UI.ip.ip ?? '…'
const shop = () => t('pic.my_shop')

/** `at`: the number each thing to press or fill has in this step. */
const press = (at, key) => at[key] ? hit(at[key], key) : plain(key)
const choose = (kind, at, key, on) => h('span', { class: 'pickx' }, h('i', { class: kind + (on ? ' on' : '') }), at[key] ? hit(at[key], key) : SEEN[key])
const popup = (title, body, ...ends) => h('div', { class: 'pop' }, h('strong', {}, SEEN[title]), body, h('div', { class: 'rowx end' }, ends))
const wingMenu = () => h('div', { class: 'wing' },
  h('div', { class: 'top' }, h('strong', {}, 'WING'), hit(1, 'my_id')),
  h('div', { class: 'left' }, ['menu_1', 'menu_2', 'menu_3', 'menu_4'].map((k) => h('span', {}, SEEN[k]))),
  h('div', { class: 'mid' }, line(80), line(60), line(70)),
  h('div', { class: 'under-id' }, ['info', 'account'].map((k) => h('span', {}, SEEN[k])), hit(2, 'info_more'), h('span', {}, SEEN.leave)))
const issue = (at, filled) => popup('keys', [
  h('div', { class: 'cellx' }, h('span', { class: 'cl' }, SEEN.how), row(choose('radio', at, 'linker'), choose('radio', at, 'own', true))),
  cell(at.company ?? 0, 'company', shop()), cell(at.url ?? 0, 'url', t('pic.my_url')), h('div', { class: 'tall' }, cell(at.ip ?? 0, 'ip', filled && ipText())),
], plain('cancel'), press(at, 'ok'))
const issued = (at, marked) => {
  const col = (key, ...body) => h('div', { class: marked && ['vendor', 'access', 'secret'].includes(key) ? 'on' : null }, h('span', { class: 'cl' }, SEEN[key]), body)
  return h('div', { class: 'card' }, h('strong', {}, SEEN.keys),
    h('div', { class: 'keys' }, col('vendor', 'A0001…'), col('access', '3f2b…'), col('secret', '9c81…'), col('until', SEEN[at.again ? 'ending' : 'left'], press(at, 'again'), plain('drop'))),
    row(place('link_info'), press(at, 'edit')))
}

/** Parts of Naver's own pages, in `naver/`. `size` is of the file, which is drawn twice as dense; the rest are places on it in percent: left, top, width, height. */
const SHOTS = {
  ask: { size: [1118, 746], go: [50.36, 82.97, 21.44, 10.54] },
  name: { size: [1053, 310], field: [33.72, 46.1, 59.96, 25.32] },
  terms: { size: [1008, 243], all: [0.1, 5, 59.7, 17.5], go: [49.4, 49.17, 47.6, 40] },
  new: { size: [1628, 288], go: [67.7, 32.87, 27.23, 34.27] },
  form: { size: [1193, 465], fields: [44.26, 29.57, 50.34, 66.09] },
  ip: { size: [1354, 129], field: [38.99, 21.88, 56.25, 60.94], text: [41.96, 37.5, 15.18, 31.25] },
  groups: { size: [1173, 271], add: [83.85, 50, 7.22, 21.64] },
  check: { size: [937, 117], box: [3.23, 32.76, 53.55, 32.76] },
  send: { size: [593, 145], go: [9.52, 18.06, 80.95, 65.28] },
  keys: { size: [1290, 242], id: [39.69, 13.33, 30.63, 21.67], secret: [39.69, 59.17, 47.19, 30.83] },
  mine: { size: [432, 117], go: [5.61, 46.55, 89.72, 43.1] },
  edit: { size: [830, 118], go: [84.95, 15.38, 13.11, 56.41] },
}
const spot = ([left, top, width, height]) => `left:${left}%;top:${top}%;width:${width}%;height:${height}%`
/** `at`: the number each place has in this step. */
const seen = (name, at) => {
  const { size: [wide, high], text, ...spots } = SHOTS[name]
  return h('div', { class: 'seen', style: `width:${wide / 2}px;aspect-ratio:${wide}/${high};--w:${wide / 2}` }, h('img', { src: `naver/${name}.webp`, alt: '', width: wide, height: high }),
    text && UI.ip.ip && h('span', { class: 'ipt', style: spot(text) }, UI.ip.ip), Object.entries(at).map(([k, n]) => h('i', { style: spot(spots[k]) }, h('b', {}, n))))
}

/** `id` names the texts of a step. One step lasts as long as the marketplace shows one page. */
const STEPS = {
  naver: [
    { id: 'enter', open: true, pic: () => [line(38), line(64), row(hit(1, 'login')), row(hit(2, 'start'))] },
    { id: 'account', skip: true, pic: () => [seen('ask', { go: 1 }), seen('name', { field: 2 }), seen('terms', { all: 3, go: 3 })] },
    { id: 'register', pic: () => [seen('new', { go: 1 }), seen('form', { fields: 2 })] },
    { id: 'computer', ip: 1, pic: () => [seen('ip', { field: 1 }), seen('groups', { add: 2 }), seen('check', { box: 3 }), seen('send', { go: 4 })] },
    { id: 'values', paste: true, pic: () => [seen('keys', { id: 1, secret: 2 })] },
  ],
  coupang: [
    { id: 'enter', open: true, pic: () => [wingMenu()] },
    { id: 'ask', pic: () => [
      card(h('strong', {}, SEEN.keys), line(70), row(hit(1, 'key_go'))),
      popup('use', [choose('radio', { open_api: 2 }, 'open_api', true), h('span', { class: 'pickx' }, h('i', { class: 'radio' }), line(40))], plain('cancel'), hit(2, 'ok')),
      popup('agree', [choose('check', { agree_1: 3 }, 'agree_1', true), choose('check', { agree_2: 3 }, 'agree_2', true)], plain('cancel'), hit(4, 'agree')),
    ] },
    { id: 'shop', give: { n: 3, text: SITES.coupang }, pic: () => [issue({ own: 1, company: 2, url: 3 })] },
    { id: 'computer', ip: 1, pic: () => [issue({ ip: 1, ok: 2 }, true)] },
    { id: 'values', paste: true, pic: () => [issued({}, true)] },
  ],
}
/** Only this computer's address has to be registered again. */
const MOVED = {
  naver: { id: 'moved', open: true, ip: 3, pic: () => [seen('mine', { go: 1 }), seen('edit', { go: 2 }), seen('ip', { field: 3 }), row(unseen(4))] },
  coupang: { id: 'moved', open: true, ip: 2, pic: () => [issued({ edit: 1 }), h('div', { class: 'pop' }, h('div', { class: 'tall' }, cell(2, 'ip', h('span', {}, '198.51.100.7, ', h('strong', {}, ipText())))), h('div', { class: 'rowx end' }, unseen(3)))] },
}
const RENEW = {
  naver: { id: 'renew', open: true, pic: () => [seen('mine', { go: 1 }), seen('keys', { id: 2, secret: 2 })] },
  coupang: { id: 'renew', open: true, pic: () => [wingMenu(), issued({ again: 3 })] },
}
const stepsOf = (f) => f.kind === 'move' ? [MOVED[f.market]] : f.kind === 'renew' ? [RENEW[f.market], STEPS[f.market].at(-1)] : STEPS[f.market]
/** Once Coupang has given the values, an address is put right where the connection is edited, not where it was first asked for. */
const stepOf = (f) => f.kind === 'new' && f.market === 'coupang' && f.trouble?.code === 'ip' ? MOVED.coupang : stepsOf(f)[f.n]
const isLast = (f) => f.n === stepsOf(f).length - 1

// ---------- where the seller is ----------
/** `fix`: a store that is already here. `n`: the step to open at, else where the seller stopped. */
function openForm(market, fix = null, n = null) {
  const now = UI.form
  if (now?.market === market && now.fix?.id === fix?.id && n != null) { if (now.n !== Math.min(n, stepsOf(now).length - 1)) toStep(now, n); return }
  const f = !fix && DRAFTS[market] || {
    market, fix, kind: !fix ? 'new' : KEEPS_KEYS.includes(fix.state) ? 'move' : 'renew', n: fix ? 0 : STATE.steps?.[market] ?? 0,
    keys: {}, issued: null, old: !!fix && fix.state !== 'wait' && !fix.ending, went: false, busy: false, say: null, ask: null, trouble: ['denied', 'vendor'].includes(fix?.state) ? { code: fix.state, words: fix.words } : null, wrong: null,
  }
  if (!fix) DRAFTS[market] = f
  f.n = Math.min(n ?? f.n, stepsOf(f).length - 1)
  UI.form = f
  go('stores', 'form')
  loadIp()
}
function toStep(f, n, trouble = null) {
  Object.assign(f, { n: Math.min(n, stepsOf(f).length - 1), say: null, ask: null, trouble })
  if (f.kind === 'new') {
    if (STATE.steps) STATE.steps[f.market] = f.n
    call('stores.step', { market: f.market, step: f.n }).catch(() => {})
  }
  draw()
  ;(trouble ? byId('trouble') : document.querySelector('.guide h2'))?.focus()
}
const stepBack = (f) => f.n ? toStep(f, f.n - 1) : go('stores', f.fix ? 'list' : 'pick')

async function loadIp() {
  UI.ip = { state: 'wait' }
  drawIp()
  const ip = await call('ip').then((r) => r.ip, () => null)
  UI.ip = ip ? { state: 'ok', ip } : { state: 'none' }
  drawIp()
}
function ipBox() {
  if (UI.ip.state === 'ok') return [h('code', {}, UI.ip.ip), btn(t('guide.copy'), () => copyText(UI.ip.ip, () => byId('ip')?.querySelector('.btn').replaceChildren(svg('check'), t('common.copied'))), '', { icon: 'copy', 'data-k': 'copy-ip', 'aria-label': t('connect.copy_ip') })]
  if (UI.ip.state === 'wait') return [spin(), h('span', { class: 'sub' }, t('connect.ip_wait'))]
  return [h('span', { class: 'sub' }, t('connect.ip_none')), btn(t('common.retry'), loadIp)]
}
const giveLine = (text) => { const b = btn(t('guide.copy'), () => copyText(text, () => b.replaceChildren(svg('check'), t('common.copied'))), '', { icon: 'copy', 'data-k': 'copy-text', 'aria-label': `${t('guide.copy')} ${text}` }); return h('span', { class: 'ip' }, h('code', {}, text), b) }
const ipLine = () => h('span', { class: 'ip', id: 'ip', role: 'status' }, ipBox())
function drawIp() {
  byId('ip')?.replaceChildren(...ipBox())
  if (UI.form) byId('pic')?.replaceChildren(...stepOf(UI.form).pic())
}

// ---------- the values ----------
/** Tells what a pasted text is from its shape: `k` a value's name, `say` what is wrong with it, or nothing when it could be any. */
function sortOut(market, v) {
  if (/[●•*]{3}/.test(v)) return { say: 'masked' }
  if (/[^\x21-\x7e]/.test(v) || v.length < 6) return { say: 'foreign' }
  if (market === 'naver') {
    if (/^[\w-]+$/.test(v)) return { k: 'id' }
    if (/^\$2[aby]\$\d\d\$[./A-Za-z0-9]{22}$/.test(v)) return { k: 'secret' }
    return { say: v.includes('$') ? 'cut' : 'foreign' }
  }
  if (/^[AC]\d{5,}$/i.test(v)) return { k: 'vendor' }
  if (/^[0-9a-f]{8}(-[0-9a-f]{4}){3}-[0-9a-f]{12}$/i.test(v)) return { k: 'access' }
  if (/^[0-9a-f]{40}$/i.test(v)) return { k: 'secret' }
  return {}
}
const lacking = (f) => MARKETS[f.market].fields.map(([k]) => k).filter((k) => !f.keys[k] || f.wrong === k)
function put(f, k, v) {
  f.keys[k] = v
  if (f.wrong === k) f.wrong = null
  f.trouble = null
}
function take(f, text) {
  const v = text.trim()
  if (!v || f.busy) return
  const several = v.split(/\s+/).map((x) => [x, sortOut(f.market, x).k]).filter(([x, k]) => k && (k !== 'id' || x.length > 12))
  Object.assign(f, { say: null, ask: null })
  if (/\s/.test(v) && several.length) several.forEach(([x, k]) => put(f, k, x))
  else {
    const { k, say } = sortOut(f.market, v), left = lacking(f)
    // One of the two is no id: either this, or the one taken for it before.
    if (k === 'id' && v !== f.keys.id && left.length && !left.includes('id')) f.ask = v
    else if (k) put(f, k, v)
    else say ? f.say = say : f.ask = v
  }
  draw()
  ;(document.querySelector('.asked .btn') ?? byId('drop') ?? byId('next'))?.focus()
}
addEventListener('paste', (e) => {
  const f = UI.form
  if (!f || !stepsOf(f)[f.n].paste || e.target.matches?.('input[type=date]')) return
  e.preventDefault()
  take(f, e.clipboardData.getData('text'))
})
const brief = (k, v) => k === 'secret' ? '…' + v.slice(-4) : v.length > 12 ? v.slice(0, 4) + '…' + v.slice(-4) : v

function pasteStep(f) {
  const label = (k) => t(`field.${f.market}.${k}`), left = lacking(f), all = MARKETS[f.market].fields.map(([k]) => k)
  return [
    h('ul', { class: 'vals' }, MARKETS[f.market].fields.map(([k]) => {
      const has = f.keys[k], wrong = f.wrong === k
      return h('li', { class: wrong ? 'wrong' : has ? 'on' : null }, has ? svg(wrong ? 'circle-alert' : 'circle-check', 18) : h('i', { class: 'open' }),
        h('span', { class: 'who' }, h('strong', {}, label(k)), h('span', { class: 'sub', 'data-tting-private': true }, wrong ? t('guide.wrong') : has ? brief(k, has) : t('guide.none'))),
        has && !wrong && !f.busy && btn(t('guide.again'), () => { delete f.keys[k]; Object.assign(f, { say: null, ask: null, trouble: null }); draw(); byId('drop').focus() }, 'ghost', { 'aria-label': `${label(k)} ${t('guide.again')}` }))
    })),
    f.ask ? h('div', { class: 'asked' }, h('p', {}, t('guide.which')), h('code', { 'data-tting-private': true }, brief('', f.ask)), h('div', { class: 'acts' }, (left.length && f.market === 'coupang' ? left : all).map((k) => btn(label(k), () => { if (sortOut(f.market, f.ask).k === 'id' && k === 'secret') f.say = 'cut'; else put(f, k, f.ask); f.ask = null; draw(); (byId('drop') ?? byId('next')).focus() })), btn(t('common.cancel'), () => { f.ask = null; draw(); (byId('drop') ?? byId('next')).focus() }, 'ghost')))
      : (left.length > 0 || f.say) && h('div', { class: 'putin' }, h('label', { for: 'drop' }, t('guide.drop')), h('span', { class: 'sub', id: 'drop-n' }, t('guide.drop_note')),
        h('input', { class: 't', id: 'drop', 'data-tting-private': true, autocomplete: 'off', spellcheck: 'false', disabled: f.busy, 'aria-describedby': f.say ? 'drop-s' : 'drop-n', 'aria-invalid': f.say ? 'true' : null, oninput: (e) => { if (e.inputType === 'insertFromDrop') take(f, e.target.value) } }),
        f.say && h('p', { class: 'said', id: 'drop-s', role: 'alert' }, svg('circle-alert', 15), t('guide.' + f.say))),
    f.market === 'coupang' && f.old && h('div', { class: 'field' }, h('label', { for: 'k-issued' }, t('field.issued')),
      h('input', { class: 't', id: 'k-issued', type: 'date', max: today(), value: f.issued ?? today(), disabled: f.busy, onchange: (e) => { f.issued = e.target.value } }), h('p', { class: 'sub' }, t('field.issued_note'))),
  ]
}

async function submit(f) {
  if (f.busy) return
  if (f.kind !== 'move') {
    if (byId('drop')?.value.trim()) take(f, byId('drop').value)
    if (f.ask && lacking(f).length) return document.querySelector('.asked .btn').focus()
    f.ask = null
    if (lacking(f).length) {
      f.say ??= 'left'
      draw()
      return byId('drop')?.focus()
    }
  }
  Object.assign(f, { busy: true, trouble: null, say: null })
  draw()
  const keys = { market: f.market, name: f.fix?.name ?? (f.market === 'coupang' ? t('market.coupang') : ''), keys: f.keys, issued: f.old && f.issued || today() }
  try {
    const r = f.kind === 'move' ? await call('stores.check', { id: f.fix.id }) : f.fix ? await call('stores.rekey', { ...keys, id: f.fix.id }) : await call('stores.connect', keys)
    f.busy = false
    if (r.ok || r.wait) {
      if (!f.fix) delete DRAFTS[f.market]
      const here = UI.form === f
      if (!here || f.fix) toast(t(r.wait ? 'wait.title' : 'connect.done'), r.wait ? 'info' : 'ok')
      await load()
      if (!here) return UI.form || draw()
      if (f.fix && !r.wait) return go('stores', 'list')
      return showJoined(r.id ?? f.fix.id)
    }
    failed(f, r.trouble)
  } catch (e) {
    Object.assign(f, { busy: false, trouble: { text: errorText(e) } })
    if (UI.form !== f) return toast(errorText(e), 'error')
    draw()
    byId('trouble')?.focus()
  }
}
/** Shows what the marketplace said on the step where it is put right. */
function failed(f, trouble) {
  const market = t('market.' + f.market)
  if (WRONG[f.market][trouble.code]) {
    if (f.kind === 'move') f.kind = 'renew'
    f.wrong = f.keys[WRONG[f.market][trouble.code]] ? WRONG[f.market][trouble.code] : null
  }
  if (trouble.code === 'ip') loadIp()
  if (UI.form !== f) { f.trouble = trouble; return toast(t(`why.${trouble.code}.title`, { market }), 'error') }
  const computer = f.kind === 'new' && (trouble.code === 'ip' || trouble.code === 'denied' && f.market === 'naver')
  toStep(f, computer ? stepsOf(f).findIndex((s) => s.ip) : stepsOf(f).length - 1, trouble)
}
function troubleBox(f) {
  const { code, words, text } = f.trouble, market = t('market.' + f.market), own = `why.${code}.body_${f.market}`
  return h('div', { class: 'alert', role: 'alert', id: 'trouble', tabindex: '-1' }, svg('circle-alert'), h('div', {},
    h('strong', {}, text ?? t(`why.${code}.title`, { market })),
    code && h('p', {}, t(typeof raw(own) === 'string' ? own : `why.${code}.body`, { market })),
    code === 'ip' && !stepsOf(f)[f.n].ip && ipLine(),
    words && h('details', { class: 'fold' }, h('summary', {}, svg('chevron-right', 14), t('why.said', { market })), h('p', { class: 'words' }, words))))
}

// ---------- the screens ----------
function guideScreen() {
  const f = UI.form, list = stepsOf(f), s = stepOf(f), key = `guide.${f.market}.${s.id}`, has = (k) => typeof raw(`${key}.${k}`) === 'string', last = isLast(f), market = t('market.' + f.market)
  const todo = [1, 2, 3, 4].filter((n) => has('do_' + n))
  const opens = s.open && h('button', { class: 'btn lg' + (f.went ? '' : ' primary'), type: 'button', 'data-k': 'open', onclick: () => { f.went = true; openUrl(MARKETS[f.market].site); draw() } }, svg('external-link'), t(`connect.open_${f.market}`))
  const word = f.busy ? 'connect.going' : !last ? 'guide.next' : f.kind === 'move' ? 'guide.moved' : f.trouble ? 'connect.again' : 'connect.go'
  return h('div', { class: 'guide' },
    h('form', { class: 'steps', novalidate: true, onsubmit: (e) => { e.preventDefault(); last ? submit(f) : toStep(f, f.n + 1) } },
      h('div', { class: 'top' }, icoBtn('chevron-left', t('common.back'), () => stepBack(f)), h('span', { class: 'what-for' }, f.fix ? t('connect.fix', { name: f.fix.name }) : t('connect.title', { market })), list.length > 1 && h('span', { class: 'sub push' }, t('guide.of', { n: f.n + 1, total: list.length }))),
      list.length > 1 && h('div', { class: 'pips', 'aria-hidden': 'true' }, list.map((_, i) => h('i', { class: i <= f.n ? 'on' : null }))),
      h('div', { class: 'now' }, h('h2', { tabindex: '-1' }, t(`guide.${f.market}.${list[f.n].id}.title`)), s === list[f.n] && has('lead') && h('p', { class: 'tell' }, t(key + '.lead')), f.trouble && troubleBox(f), opens,
        todo.length > 0 && h('ol', { class: 'todo' }, todo.map((n) => h('li', {}, h('b', {}, n), h('div', {}, h('span', {}, t(`${key}.do_${n}`)), s.ip === n && ipLine(), s.give?.n === n && giveLine(s.give.text))))),
        s.paste && pasteStep(f),
        h('button', { class: 'btn lg next' + (s.open && !f.went ? '' : ' primary'), type: 'submit', id: 'next', disabled: f.busy, 'aria-busy': f.busy ? 'true' : null }, f.busy && spin(), t(word)),
        s.skip && btn(t(key + '.skip'), () => toStep(f, f.n + 1), 'ghost'),
        f.kind === 'move' && btn(t('connect.new_keys'), () => { f.kind = 'renew'; toStep(f, 0) }, 'ghost'),
        s.paste && h('p', { class: 'lock' }, svg('key-round', 14), t('connect.safe'))),
      h('div', { class: 'under' }, has('help') && h('details', { class: 'fold' }, h('summary', {}, svg('chevron-right', 14), t('guide.differs')), h('div', {}, h('strong', {}, t(key + '.help')), h('p', {}, t(key + '.help_body')))),
        !last && f.kind !== 'move' && btn(t('guide.have'), () => { f.old = true; toStep(f, list.length - 1) }, 'ghost'))),
    h('div', { class: 'look' }, h('div', { class: 'web', role: 'img', 'aria-label': t('guide.picture', { market }) }, h('div', { class: 'bar' }, h('i'), h('i'), h('i'), h('span', {}, SITES[f.market]), h('strong', {}, t('guide.follow'))), h('div', { class: 'pg', id: 'pic' }, s.pic())), MARKETS[f.market].real && btn(t('guide.real', { market }), () => openUrl(MARKETS[f.market].real), '', { icon: 'external-link', 'data-k': 'real' })))
}

const demo = () => h('figure', { class: 'demo' }, h('figcaption', {}, t(featureOn('sell') ? 'pick.demo' : 'pick.demo_add', { feature: t('feature.sell.name') }), h('span', { class: 'tag' }, t('pick.eg'))),
  h('dl', {}, [['new', t('pick.orders', { n: 3 })], ['send', t('pick.orders', { n: 2 })], ['left', won(412000)]].map(([k, v]) => h('div', {}, h('dt', {}, t('pick.' + k)), h('dd', { class: 'num' }, v)))))
const pickScreen = () => [
  head('', { back: STATE.stores.length ? () => go('stores', 'list') : null }),
  h('div', { class: 'body' }, h('div', { class: 'pick' }, h('h2', { tabindex: '-1' }, t('stores.which')),
    h('ul', {}, Object.keys(MARKETS).map((m) => { const n = DRAFTS[m]?.n ?? STATE.steps?.[m] ?? 0; return h('li', {}, h('button', { type: 'button', onclick: () => openForm(m) }, tile(m),
      h('span', { class: 'who' }, h('strong', {}, t('market.' + m)), n > 0 && h('span', { class: 'sub' }, t('guide.resume', { n: n + 1, total: STEPS[m].length }))), svg('chevron-right'))) })),
    !STATE.stores.length && demo())),
]

/** The store that was just connected. */
const joined = () => STATE.stores.find((s) => s.id === UI.joined?.id)
function showJoined(id) {
  UI.joined = { id }
  markPlace('stores/done', true)
  go('stores', 'done')
}
/** Reads the last orders once, which also tells whether the keys may read them. */
async function countOrders() {
  const j = UI.joined
  if (j.asked || joined()?.state !== 'ok') return
  j.asked = true
  j.said = await job('stores.recent', { id: j.id }).catch(() => ({}))
  if (UI.joined === j && isAt('stores.done')) draw()
}
async function checkNow(s) {
  UI.checking = s.id
  draw()
  try {
    const r = await call('stores.check', { id: s.id })
    toast(r.ok ? t('connect.done') : r.wait ? t('wait.still') : t(`why.${r.trouble.code}.title`, { market: t('market.' + s.market) }), r.ok ? 'ok' : r.wait ? 'info' : 'error')
  } catch (e) { toast(errorText(e), 'error') }
  UI.checking = null
  await load()
  draw()
}
function doneScreen() {
  const s = joined(), said = UI.joined.said, more = btn(t('joined.more'), () => go('stores', 'pick'), 'lg'), sells = featureOn('sell')
  const screen = (icon, kind, title, body, ...ends) => [head('', { back: () => go('stores', 'list') }), h('div', { class: 'body' }, h('div', { class: 'fin ' + kind }, svg(icon, 28), h('h2', { tabindex: '-1' }, title), body, h('div', { class: 'acts' }, ends)))]
  if (s.state === 'wait') return screen('clock', 'wait', t('wait.title'), h('p', {}, t('wait.body')),
    h('button', { class: 'btn primary lg', type: 'button', 'data-k': 'now', disabled: UI.checking === s.id, onclick: () => checkNow(s) }, UI.checking === s.id && spin(), t('wait.now')), more, btn(t('wait.retype'), () => openForm(s.market, s, 1), 'ghost'))
  if (s.state !== 'ok') return screen('circle-alert', 'off', t('state.' + s.state), null, stateOf(s)[1])
  if (!UI.joined.asked) setTimeout(countOrders)
  const orders = said?.orders
  const body = said?.trouble?.code === 'denied' ? notice('bad', t('joined.denied'), t(`joined.denied_${s.market}`))
    : h('p', { role: 'status' }, !said ? [spin(), t('joined.reading')] : orders == null ? t('joined.can') : [orders ? t('joined.found', { n: orders }) : t('joined.none'), !sells && [' ', t('joined.add', { feature: t('feature.sell.name') })]])
  return screen('circle-check', 'ok', t('joined.title', { name: s.name }), body, sells ? bigBtn(t('joined.orders'), () => go('sell')) : bigBtn(t('joined.add_go', { feature: t('feature.sell.name') }), () => openOffer('sell', null, () => go('stores', 'done'))), more)
}
