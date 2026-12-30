import { DatabaseSync } from 'node:sqlite'
import { join } from 'node:path'
import { frameCover, launch, take } from './shots.mjs'

// ---------- pictures: made-up products, drawn ----------
const scene = (wall, floor, body) => `<svg xmlns="http://www.w3.org/2000/svg" width="900" height="900" viewBox="0 0 900 900"><defs>
<linearGradient id="wall" x2="0" y2="1"><stop stop-color="${wall[0]}"/><stop offset="1" stop-color="${wall[1]}"/></linearGradient>
<linearGradient id="floor" x2="0" y2="1"><stop stop-color="${floor[0]}"/><stop offset="1" stop-color="${floor[1]}"/></linearGradient>
<linearGradient id="side" x2="1"><stop stop-color="#000" stop-opacity=".16"/><stop offset=".28" stop-color="#fff" stop-opacity=".18"/><stop offset=".6" stop-color="#fff" stop-opacity="0"/><stop offset="1" stop-color="#000" stop-opacity=".22"/></linearGradient>
<filter id="soft" x="-30%" y="-80%" width="160%" height="260%"><feGaussianBlur stdDeviation="16"/></filter></defs>
<rect width="900" height="900" fill="url(#wall)"/><rect y="640" width="900" height="260" fill="url(#floor)"/>${body}</svg>`
const shade = (x, y, rx, ry = 26) => `<ellipse cx="${x}" cy="${y}" rx="${rx}" ry="${ry}" fill="#2b1d10" opacity=".32" filter="url(#soft)"/>`
const LINEN = [['#f3ede3', '#e9e0d2'], ['#dccbb3', '#cdb99d']], SAGE = [['#e6ebe2', '#d9e1d3'], ['#c9b596', '#b9a382']], CLAY = [['#f4e8df', '#ecdacd'], ['#d9b99f', '#c9a488']], MIST = [['#e8ecef', '#dbe2e7'], ['#c8b8a4', '#b7a58f']]

const BASKET = 'M232 372 C236 560 262 706 296 756 Q450 806 604 756 C638 706 664 560 668 372 Z'
const rope = (from, to, step, color) => Array.from({ length: Math.floor((to - from) / step) }, (_, i) => { const y = from + i * step; return `<path d="M200 ${y} Q450 ${y + 62} 700 ${y}" fill="none" stroke="${color}" stroke-width="3" opacity=".5"/>` }).join('')
const basket = (inside, color = '#e8d9bf', line = '#b89f78') => `${shade(450, 776, 240)}
<ellipse cx="450" cy="372" rx="218" ry="58" fill="#8f7750"/>${inside}
<clipPath id="b"><path d="${BASKET}"/></clipPath><g clip-path="url(#b)"><rect x="180" y="300" width="540" height="520" fill="${color}"/>${rope(330, 800, 22, line)}<rect x="180" y="300" width="540" height="520" fill="url(#side)"/></g>
<path d="M232 372 Q450 470 668 372" fill="none" stroke="${color}" stroke-width="20" stroke-linecap="round"/><path d="M232 372 Q450 470 668 372" fill="none" stroke="${line}" stroke-width="3" opacity=".6" transform="translate(0 8)"/>
<path d="M238 440 C168 440 168 560 250 556" fill="none" stroke="${line}" stroke-width="20" stroke-linecap="round"/><path d="M662 440 C732 440 732 560 650 556" fill="none" stroke="${line}" stroke-width="20" stroke-linecap="round"/>`
const jar = (x, y, w, h, fill, level) => `${shade(x + w / 2, y + h + 4, w * 0.56, 18)}<rect x="${x}" y="${y}" width="${w}" height="${h}" rx="26" fill="#fff" opacity=".55"/>
<rect x="${x + 9}" y="${y + h * level}" width="${w - 18}" height="${h * (1 - level) - 10}" rx="18" fill="${fill}"/><rect x="${x}" y="${y}" width="${w}" height="${h}" rx="26" fill="none" stroke="#9fb0b5" stroke-width="5"/>
<path d="M${x + 20} ${y + 30} v${h - 76}" stroke="#fff" stroke-width="10" stroke-linecap="round" opacity=".8"/><rect x="${x - 4}" y="${y - 40}" width="${w + 8}" height="46" rx="12" fill="#b98350"/><rect x="${x - 4}" y="${y - 40}" width="${w + 8}" height="14" rx="7" fill="#d3a478"/>`
const peg = (x) => `<ellipse cx="${x}" cy="404" rx="24" ry="24" fill="#6f4a2a" opacity=".35"/><circle cx="${x}" cy="394" r="24" fill="#d9ab7c"/><circle cx="${x - 6}" cy="387" r="9" fill="#efcda6"/>`
const PICTURES = [
  scene(...LINEN, basket('')),
  scene(...SAGE, jar(170, 420, 170, 330, '#e9d3a2', 0.34) + jar(372, 350, 170, 400, '#a9683e', 0.42) + jar(574, 470, 170, 280, '#f3efe6', 0.3)),
  scene(...CLAY, `<path d="M180 150 h540" stroke="#a87a52" stroke-width="16" stroke-linecap="round"/><path d="M362 158 C372 230 380 250 384 286 M538 158 C528 230 520 250 516 286" stroke="#8b9a84" stroke-width="14" fill="none"/>
    <path d="M378 280 H522 L540 380 C592 400 634 420 646 446 L664 742 Q450 790 236 742 L254 446 C266 420 308 400 360 380 Z" fill="#a9b8a0"/><path d="M378 280 H522 L540 380 C592 400 634 420 646 446 L664 742 Q450 790 236 742 L254 446 C266 420 308 400 360 380 Z" fill="url(#side)" opacity=".7"/>
    <path d="M330 540 H570 V650 Q450 690 330 650 Z" fill="#9aab91" stroke="#7f9176" stroke-width="4" stroke-dasharray="12 8"/><path d="M450 540 V672" stroke="#7f9176" stroke-width="4" stroke-dasharray="12 8"/>`),
  scene(...MIST, `${shade(450, 778, 190)}<path d="M450 470 C440 330 470 230 450 130" stroke="#5f7f55" stroke-width="10" fill="none"/>${[[450, 190, -30], [462, 280, 32], [448, 330, -48], [456, 390, 46], [450, 150, 8], [446, 440, -20]].map(([x, y, r]) => `<g transform="translate(${x} ${y}) rotate(${r})"><path d="M0 0 C40 -70 40 -130 0 -170 C-40 -130 -40 -70 0 0" fill="#6f9463" transform="scale(${r < 0 ? 0.92 : 1})"/><path d="M0 0 V-150" stroke="#8fb283" stroke-width="4"/></g>`).join('')}
    <path d="M300 470 H600 L572 750 Q450 790 328 750 Z" fill="#f4f0ea"/><path d="M300 470 H600 L572 750 Q450 790 328 750 Z" fill="url(#side)"/><rect x="284" y="440" width="332" height="56" rx="16" fill="#fbf8f3"/><rect x="284" y="440" width="332" height="56" rx="16" fill="url(#side)" opacity=".7"/>`),
  scene(...LINEN, `${shade(450, 760, 260)}<clipPath id="c"><rect x="240" y="250" width="420" height="510" rx="46"/></clipPath><g transform="rotate(-6 450 500)"><rect x="240" y="250" width="420" height="510" rx="46" fill="#d2a469"/><g clip-path="url(#c)">${[300, 360, 420, 480, 540, 600].map((x, i) => `<rect x="${x - 60}" y="250" width="60" height="510" fill="${i % 2 ? '#dcb27b' : '#c99a5e'}" opacity=".6"/>`).join('')}</g><rect x="240" y="250" width="420" height="510" rx="46" fill="none" stroke="#a97c45" stroke-width="7"/><circle cx="450" cy="312" r="26" fill="#efe6d8" stroke="#a97c45" stroke-width="6"/></g>
    <g transform="translate(300 640)"><circle r="62" fill="#e1553f"/><circle cx="-18" cy="-20" r="16" fill="#f08a76"/><path d="M-20 -56 Q0 -40 20 -58 M0 -48 V-76" stroke="#4d7a43" stroke-width="10" fill="none" stroke-linecap="round"/></g>`),
  scene(...SAGE, `<rect x="150" y="350" width="600" height="88" rx="20" fill="#c08f5f"/><rect x="150" y="350" width="600" height="22" rx="11" fill="#d6a878"/>${[240, 380, 520, 660].map(peg).join('')}
    <path d="M360 420 C360 520 326 540 316 580 H444 C434 540 400 520 400 420" fill="none" stroke="#3f5a78" stroke-width="12"/><path d="M290 576 H470 L486 780 Q380 806 274 780 Z" fill="#4d6b8c"/><path d="M290 576 H470 L486 780 Q380 806 274 780 Z" fill="url(#side)" opacity=".7"/>
    <path d="M660 420 C690 480 706 560 700 700 M660 420 C636 480 628 560 634 690" stroke="#e3d6c2" stroke-width="44" stroke-linecap="round" fill="none"/>`),
  scene(...CLAY, `${shade(450, 742, 280)}<ellipse cx="450" cy="640" rx="290" ry="96" fill="#b07f50"/><ellipse cx="450" cy="622" rx="290" ry="96" fill="#cf9f6c"/><ellipse cx="450" cy="626" rx="252" ry="76" fill="#bb8a58"/>
    <path d="M300 520 h150 v66 a62 62 0 0 1 -62 56 h-26 a62 62 0 0 1 -62 -56 z" fill="#f5efe6"/><ellipse cx="375" cy="520" rx="75" ry="20" fill="#8a5a38"/><path d="M450 540 h22 a26 26 0 0 1 0 58 h-28" fill="none" stroke="#f5efe6" stroke-width="13"/>
    <ellipse cx="588" cy="640" rx="86" ry="28" fill="#f8f3ea"/><path d="M536 618 q52 -58 104 0 q-52 26 -104 0" fill="#d99b52"/><path d="M556 606 l14 -18 M582 600 l8 -20 M608 602 l4 -18" stroke="#b87a35" stroke-width="7" stroke-linecap="round"/>`),
  scene(...MIST, `${shade(450, 742, 270)}<path d="M394 440 C400 340 350 300 390 230 C440 270 500 230 540 270 C560 330 500 380 506 440 Z" fill="#fff"/><path d="M430 440 C436 360 420 320 452 280 M476 440 C480 380 500 340 498 300" stroke="#dfe3e6" stroke-width="6" fill="none"/>
    <path d="M210 460 L280 410 H620 L690 460 Z" fill="#e0b588"/><ellipse cx="450" cy="438" rx="110" ry="17" fill="#6f4a2a"/><path d="M394 440 C410 400 490 400 506 440 Z" fill="#fff"/><rect x="210" y="458" width="480" height="270" rx="18" fill="#cf9d6a"/>${[500, 548, 596, 644, 692].map((y, i) => `<path d="M226 ${y} C330 ${y - 14 + i * 5} 540 ${y + 18 - i * 6} 676 ${y - 4}" stroke="#b9834f" stroke-width="4" fill="none" opacity=".6"/>`).join('')}<rect x="210" y="458" width="480" height="270" rx="18" fill="url(#side)" opacity=".7"/>`),
  // The basket once more, for its detail page: full, then close.
  scene(...SAGE, basket('<path d="M270 380 C280 280 350 270 390 300 C430 230 520 240 548 296 C600 270 640 320 632 384 Q450 440 270 380 Z" fill="#fbfaf7"/><path d="M390 300 C404 330 402 370 396 400 M548 296 C536 330 540 366 548 398" stroke="#dcd6cb" stroke-width="7" fill="none"/><path d="M300 372 C320 330 360 330 380 392 Z" fill="#8fa8b8"/>')),
  scene(['#e8d9bf', '#dcc9a8'], ['#dcc9a8', '#d2bd99'], `${Array.from({ length: 13 }, (_, i) => `<g transform="translate(0 ${i * 74 - 20})"><rect x="-20" width="940" height="66" rx="33" fill="${i % 2 ? '#ecdfc8' : '#e4d3b5'}"/>${Array.from({ length: 22 }, (_, k) => `<path d="M${k * 44 - 20} 8 q30 24 14 50" stroke="#b89f78" stroke-width="5" fill="none" opacity=".55"/>`).join('')}</g>`).join('')}<path d="M260 -20 C250 420 640 420 640 -20" fill="none" stroke="#a78a5e" stroke-width="66" stroke-linecap="round"/><path d="M260 -20 C250 420 640 420 640 -20" fill="none" stroke="#c4a87b" stroke-width="44" stroke-linecap="round"/>`),
]
let drawn = null
/** Each picture as `photos.add` takes it from the screen. */
const pictures = () => drawn ??= (async () => {
  const browser = await launch()
  const shot = async (svg, size) => {
    const page = await browser.newPage({ viewport: { width: size, height: size } })
    await page.setContent(`<body style="margin:0"><img src="data:image/svg+xml;base64,${Buffer.from(svg).toString('base64')}" style="display:block;width:${size}px">`)
    await page.locator('img').evaluate((img) => img.decode())
    const jpeg = await page.screenshot({ type: 'jpeg', quality: 88 })
    await page.close()
    return `data:image/jpeg;base64,${jpeg.toString('base64')}`
  }
  try { return await Promise.all(PICTURES.map(async (svg) => ({ data: await shot(svg, 900), w: 900, h: 900, thumb: await shot(svg, 160) }))) } finally { await browser.close() }
})()

// ---------- what the seller sells ----------
const NAVER = 1, COUPANG = 2
/** By store: product, price, what one costs, which supplier sends it, how often it is bought. */
const SOLD = {
  [NAVER]: [[0, 24900, 9800, 0, 5], [1, 19800, 8200, 1, 3], [2, 22000, 9000, 0, 2], [3, 15800, 6900, 1, 2], [4, 16500, 6400, 1, 2], [5, 12900, 4300, 0, 3], [6, 28000, 12500, 1, 2]],
  [COUPANG]: [[0, 26700, 9800, 0, 6], [1, 21200, 8200, 1, 4], [2, 23600, 9000, 0, 2], [3, 9900, 6900, 1, 3]],
}
const FEE = { [NAVER]: 0.0563, [COUPANG]: 0.108 }, SHIP = 3000
/** Orders that came in today or yesterday: store, which of its products, pieces, buyer. */
const FRESH = [[COUPANG, 0, 1, 0], [NAVER, 0, 1, 1], [NAVER, 1, 2, 2], [COUPANG, 1, 1, 3], [NAVER, 6, 1, 4], [COUPANG, 2, 1, 5], [NAVER, 2, 1, 6]]
const DRAFT = 7
/** Buyers in Korea read it, so a page made here is in Korean in every language of the app. */
const SECTIONS = [
  ['cover', 8, '빨래가 모이는 자리를\n포근하게', '부드러운 면 로프를 촘촘히 엮은 바구니예요.'],
  ['point', 9, '손에 닿는 손잡이까지\n면 로프로', '몸통과 손잡이를 같은 로프로 이어 엮었어요.'],
  ['split', 0, '쓰지 않을 때는\n납작하게', '접어서 서랍장 옆 좁은 틈에 세워 두세요.'],
  ['plain', 0, '크기와 관리', '지름 40cm, 높이 35cm예요.\n젖은 수건으로 닦고 그늘에서 말려 주세요.'],
]
/** What Coupang asks about the draft's category, with its answers. Coupang asks in Korean. With these the names of delivery companies stay below the edge of the video. */
const ASKED = [['색상', '내추럴'], ['재질', '원목'], ['크기', '24cm'], ['수량', '1개']]
const DAY = 864e5, pad = (n) => String(n).padStart(2, '0')
const dayOf = (ago) => { const d = new Date(Date.now() - ago * DAY); return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}` }
/** The money of a month says something after its first days; before that the last one is shown. */
const early = () => new Date().getDate() < 10
/** The same numbers every time. */
const dice = (seed) => () => { seed = (seed * 1103515245 + 12345) % 2147483648; return seed / 2147483648 }

export async function seed(p, s) {
  for (const id of ['register', 'page', 'sell']) await p.call('features.set', { id, on: true })
  const photos = []
  for (const one of await pictures()) photos.push((await p.call('photos.add', one)).id)
  const now = Math.floor(Date.now() / 1000)
  const db = new DatabaseSync(join(p.data, 'seller_manager.sqlite'))
  db.exec('PRAGMA busy_timeout = 10000')
  const place = (code, name) => ({ ship: [{ code, name, address: '' }], back: [{ code, name, address: '' }] })
  // Read ten years from now, so the plugin does not ask the marketplaces about stores that are not there.
  const store = db.prepare('INSERT INTO stores (id, market, account, name, places, key_ends, checked_at) VALUES (?, ?, ?, ?, ?, ?, ?)')
  for (const [id, market, name] of [[NAVER, 'naver', s.stores[0]], [COUPANG, 'coupang', s.stores[0]]]) {
    store.run(id, market, `example-${id}`, name, JSON.stringify(place(`P${id}`, s.place)), market === 'coupang' ? dayOf(-150) : null, now + 3650 * 86400)
    db.prepare('INSERT INTO settings (key, value) VALUES (?, ?)').run(`orders.${id}.at`, String(now - 180))
  }
  await p.call('seller.save', { seller: { tel: '02-000-0000', courier: 'CJGLS', ship_fee: SHIP, free_over: 50000, back_fee: SHIP, ship_days: 2, wing_ids: { [COUPANG]: 'example' }, places: {} } })

  const cats = (n) => ({ naver: { id: `n${n}`, path: s.paths[0] }, coupang: { id: `c${n}`, path: s.moved[n - 4] ?? s.paths[1] } })
  for (const [n, [name]] of s.goods.entries()) {
    const at = Object.keys(SOLD).map(Number).filter((id) => SOLD[id].some((x) => x[0] === n)), price = (id) => SOLD[id]?.find((x) => x[0] === n)?.[1] ?? 0
    const { id } = await p.call('reg.save', { id: 0, name, body: {
      photos: n ? [photos[n]] : [photos[0], photos[8], photos[9]], price: price(NAVER) || 14900, cprice: price(COUPANG) || (n === DRAFT ? 15900 : 0), stock: 80, origin: s.origin,
      desc: s.desc, stores: at.length ? at : [NAVER, COUPANG], cats: cats(n), ...(n === DRAFT && { attrs: Object.fromEntries(ASKED) }),
    } })
    for (const [k, to] of at.entries()) {
      const wait = to === COUPANG && n === 2
      db.prepare('INSERT INTO listings (product_id, store_id, state, market_no, shop_no, sent_at) VALUES (?, ?, ?, ?, ?, ?)').run(id, to, wait ? 'wait' : 'ok', `m${to}${n}`, wait ? '' : `s${to}${n}`, now - (n * 9 + k) * 86400)
    }
    db.prepare('UPDATE products SET changed_at = ? WHERE id = ?').run(now - (n === DRAFT ? 0 : n + 1) * 86400, id)
  }
  await p.call('page.save', { id: 0, name: s.goods[0][0], kind: 'page', product: null, body: { photos: [photos[8], photos[9], photos[0]], sections: SECTIONS.map(([kind, photo, title, text]) => ({ kind, title, text, ...(kind !== 'plain' && { photo: photos[photo] }) })), saved: 'product' } })

  const goods = {}
  for (const [id, list] of Object.entries(SOLD)) goods[id] = list.map(([n, , cost, by]) => Number(db.prepare('INSERT INTO goods (store_id, market_no, option, name, supplier, cost, ship_cost) VALUES (?, ?, ?, ?, ?, ?, ?)').run(Number(id), `m${id}${n}`, s.goods[n][1], s.goods[n][0], s.suppliers[by], cost, SHIP).lastInsertRowid))
  const add = db.prepare("INSERT INTO orders (store_id, market, market_key, order_no, goods_id, name, option, qty, amount, ship_paid, fee, state, day, receiver, phone, address, seen_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, '010-0000-0000', ?, ?)")
  let no = 1200
  const order = (id, k, qty, who, state, ago) => {
    const [n, price] = SOLD[id][k], amount = price * qty, key = `${dayOf(ago).replaceAll('-', '')}${++no}`
    add.run(id, id === COUPANG ? 'coupang' : 'naver', key, key, goods[id][k], s.goods[n][0], s.goods[n][1], qty, amount, id !== COUPANG && amount < 20000 ? SHIP : 0, Math.round(amount * FEE[id]), state, dayOf(ago), s.buyers[who % s.buyers.length], `example ${who}`, now)
  }
  const roll = dice(7), bag = Object.entries(SOLD).flatMap(([id, list]) => list.flatMap((x, k) => Array(x[4]).fill([Number(id), k])))
  db.exec('BEGIN')
  for (let ago = 62; ago > 1; ago--) for (let i = 0, many = 4 + Math.floor(roll() * 5); i < many; i++) order(...bag[Math.floor(roll() * bag.length)], roll() > 0.88 ? 2 : 1, i, 'done', ago)
  FRESH.toReversed().forEach(([id, k, qty, who], i) => order(id, k, qty, who, 'new', i < 3 && !early() ? 1 : 0))
  // Every day has its ads, so nothing is said to be missing.
  for (let ago = 62; ago > 0; ago--) for (const [id, much] of [[NAVER, 9000], [COUPANG, 11000]]) db.prepare('INSERT INTO store_ads (store_id, day, amount) VALUES (?, ?, ?)').run(id, dayOf(ago), much + Math.floor(roll() * 9) * 100)
  db.exec('COMMIT')
  db.close()
}

// ---------- the screens ----------
/** Calls that would leave this computer. For the pictures none does: each is answered here or refused. */
const OUTSIDE = ['ip', 'stores.connect', 'stores.rekey', 'stores.check', 'stores.refresh', 'photos.fetch', 'reg.read_url', 'reg.read_text', 'reg.draft', 'reg.tags', 'reg.guess', 'reg.categories', 'reg.asks', 'reg.send', 'reg.swap', 'reg.live', 'reg.naver_products', 'reg.naver_item', 'reg.learn', 'page.write', 'page.words', 'sell.collect', 'sell.confirm', 'sell.send']
/** The screen begins slow work with `start` and asks for the answer; here the answer is there at once. */
const closed = (page, own = {}) => page.route('**/rpc', async (route) => {
  const { method, args } = route.request().postDataJSON(), slow = method === 'start', name = slow ? args.method : method
  if (name in own) { const value = await own[name](slow ? args.args : args); return route.fulfill({ json: { ok: true, value: slow ? { value } : value } }) }
  return OUTSIDE.includes(name) ? route.fulfill({ json: { ok: false, error: { message: 'error.failed' } } }) : route.continue()
})

export async function shoot(b, p, s, lang, out) {
  const face = async (n) => (await pictures())[n].data
  const tab = (f, name) => f.locator(`[data-k=tab-${name}]`).click()
  const open = async (f, name, wait) => { await tab(f, name); await f.locator(wait).first().waitFor() }
  const { products } = await p.call('reg.list'), id = (n) => products.find((x) => x.name === s.goods[n][0]).id
  const guess = (id, path) => ({ ok: true, found: [{ id, path }] })

  /** Connects one more store. The picture stops at the filled form; the video goes on to the list. */
  const connect = async (f, page) => {
    const state = await p.call('state'), added = { ...state.stores.find((x) => x.id === NAVER), id: 9, name: s.stores[1] }
    let there = false
    await closed(page, { ip: () => ({ ip: '203.0.113.24' }), 'stores.connect': () => { there = true; return { ok: true, id: 9 } }, state: () => (there ? { ...state, stores: [...state.stores, added] } : state) })
    await f.locator('.head .btn').click()
    await f.locator('.pick li button').first().click()
    await f.locator('#ip code').waitFor()
    await f.locator('#k-id').fill('example-id')
    await f.locator('#k-secret').fill('example-secret')
    if (!b.record) return
    await f.locator('.form button[type=submit]').click()
    await f.getByText(s.stores[1], { exact: true }).waitFor()
  }
  /** In the narrowest window of the video the lists leave a product's name room for a few letters a line, so the next one is taken. */
  const roomy = (page) => { if (b.record && page.viewportSize().width < 640) throw new Error('the lists need more room') }
  const list = async (f, page) => {
    roomy(page)
    await closed(page, {
      'reg.guess': ({ stores }) => Object.fromEntries(stores.map((x) => [x, x === COUPANG ? guess(`c${DRAFT}`, s.paths[1]) : guess(`n${DRAFT}`, s.paths[0])])),
      'reg.asks': () => ({ ok: true, attrs: ASKED.map(([name, value]) => ({ name, values: [value], units: [], group: '' })), notices: [], certs: [] }),
      'reg.send': ({ store }) => (store === COUPANG ? { ok: true, state: 'wait' } : { ok: true, state: 'ok', shop_no: 's1' }),
    })
    await tab(f, 'register')
    await f.locator(`[data-k=p-${id(DRAFT)}]`).click()
    await f.locator('.foot .btn.primary').click()
    await f.locator('#send:enabled').click()
    await f.locator('.mk .state.wait').waitFor()
  }
  const sell = async (f, page) => {
    roomy(page)
    await closed(page)
    await open(f, 'sell', '.list')
  }
  const slips = async (f, page) => { await sell(f, page); await f.locator('.foot .btn.primary').click(); await f.locator('.slip').first().waitFor() }
  const money = async (f, page) => {
    await sell(f, page)
    await f.locator('[data-k=deep-profit]').click()
    if (early()) await f.locator('.head .push .icon').first().click()
    await f.locator('.ladder').waitFor()
  }
  const items = async (f, page) => {
    await money(f, page)
    await f.locator('[data-k=seg-items]').click()
    await f.locator(`[data-k=see-${COUPANG}]`).click()
  }
  /** A supplier's page, read. */
  const cost = async (f, page) => {
    const picture = await face(0)
    await closed(page, {
      'reg.read_url': () => ({ ok: true, item: { found: true, name: '棉绳洗衣篮', name_ko: s.goods[0][0], price: 42, currency: 'CNY', rate: 205, option_name: '', option_name2: '', options: [], photos_allowed: true, images: ['https://supplier.example/basket.jpg'], url: 'https://supplier.example/basket' } }),
      'photos.fetch': () => ({ data: picture }),
    })
    await tab(f, 'register')
    await f.locator('.head .btn.primary').click()
    await f.locator('.pick li button').first().click()
    await f.locator('#g-url').fill('https://supplier.example/basket')
    await f.locator('form .btn.primary').click()
    await f.locator('#g-out').waitFor()
    await f.locator('[data-k=g-abroad]').fill('1900')
    await f.locator('.cols section').nth(1).locator('.btn').click()
    await f.locator('img.big').waitFor()
  }
  const move = async (f, page) => {
    const rows = await Promise.all(SOLD[NAVER].map(async ([n, price]) => ({ no: `m${NAVER}${n}`, shop_no: `s${NAVER}${n}`, name: s.goods[n][0], price, off: 0, image: products.find((x) => x.name === s.goods[n][0]).thumb, category: '', dup: SOLD[COUPANG].some((x) => x[0] === n) })))
    await closed(page, {
      'reg.naver_products': () => ({ ok: true, rows, whole: true, more: false }),
      // It is here already under this number, so the plugin opens what it has and writes nothing new.
      'reg.naver_item': ({ no }) => { const r = rows.find((x) => x.no === no); return { ok: true, name: r.name, price: r.price, stock: 80, images: [], html: '', option_name: '', option_name2: '', options: [], tags: [], left_out: [], origin: s.origin, maker: '', category: { id: '1', path: '' } } },
      'reg.guess': ({ product, stores }) => { const n = s.goods.findIndex((x) => x[0] === product.name); return Object.fromEntries(stores.map((x) => [x, guess(`c${n}`, s.moved[n - 4])])) },
      'reg.asks': () => ({ ok: true, attrs: [], notices: [], certs: [] }),
    })
    await tab(f, 'register')
    await f.locator('.head .btn.primary').click()
    await f.locator('.pick li button').nth(2).click()
    await f.locator('[data-k=mv-all]').click()
    await f.locator('.foot .btn.primary').click()
    await f.locator('#mv-out tr').nth(2).waitFor()
  }
  const paper = async (f, page) => {
    await closed(page)
    await tab(f, 'page')
    await f.locator('.rows li button').first().click()
    await f.locator('.ds canvas').nth(2).waitFor()
  }
  /** A 16:10 piece of the screen that begins at an element. */
  const part = (sel) => async (f) => { const r = await f.locator(sel).first().boundingBox(); return { x: r.x - 16, y: r.y - 14, width: r.width + 32, height: (r.width + 32) * 0.625 } }
  const full = { w: 1200, h: 750 }, step = { w: 1000, h: 625 }
  await take(b, p.base, lang, out, [
    { name: 'orders', ...full, go: sell },
    { name: 'profit', ...full, go: money },
    { name: 'products', ...full, go: async (f, page) => { await closed(page); await open(f, 'register', '.list') } },
    { name: 'page', ...full, go: paper },
    { name: 'good-cost', w: 1000, h: 900, go: cost, clip: part('.edit.wide') },
    { name: 'good-items', w: 1000, h: 900, go: items, clip: part('.list') },
    { name: 'good-move', w: 1000, h: 900, go: move, clip: part('.rule') },
    { name: 'step-connect', ...step, go: connect },
    { name: 'step-list', ...step, go: list },
    { name: 'step-orders', ...step, go: slips },
    { name: 'step-profit', ...step, go: money },
  ])
  await frameCover(b, out, 'profit', 1000)
}
