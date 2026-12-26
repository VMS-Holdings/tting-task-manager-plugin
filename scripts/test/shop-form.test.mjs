import { test } from 'node:test'
import assert from 'node:assert/strict'
import { join, dirname } from 'node:path'
import { fileURLToPath } from 'node:url'
import { readFileSync } from 'node:fs'

const UI = join(dirname(fileURLToPath(import.meta.url)), '..', '..', 'plugins', 'shop', 'ui')

/** What a screen file defines. A name it takes from the other files is one of `given`, or does nothing. */
function screens(file, given, wanted = []) {
  const all = { SCREENS: {}, t: (k, v) => v ? { k, ...v } : k, ...given }
  const names = new Proxy(all, { has: (_, k) => !(k in globalThis), get: (_, k) => k in all ? all[k] : k === Symbol.unscopables ? undefined : () => {} })
  return new Function('names', `with (names) { ${readFileSync(join(UI, file), 'utf8')}\nreturn { SCREENS, ${wanted.join(', ')} } }`)(names)
}

test('shop: a product form saves only what was changed in it', async () => {
  const supplier = (id) => ({ id, cur: 'KRW', local: 3000, intl: 0 }), page = { name: '우산', url: 'https://example.com/1', no: '', moq: 0, stock: null, options: [], images: ['https://example.com/new.jpg'], img: 'ask', price: 6000, currency: 'KRW', supplier_id: 'v' }
  const { productForm } = screens('collect.js', {
    M: { base: 'KRW', suppliers: [supplier('v')], currencies: ['KRW'] }, supplier, rateOf: () => 1, per: () => 1, typed: (x) => String(x ?? ''), parse: (x) => Number(x) || 0,
    offerOf: (p) => p.offers[0], act: (_, f) => f(), call: async () => page,
  }, ['productForm'])
  const product = (images) => ({ id: 'p', name: '우산', raw: '우산', descr: '', cat: '생활', brand: '', origin: '', img: 'ok', way_id: 'fast', images, offers: [{ id: 'o', supplier_id: 'v', no: '1', url: 'https://example.com/1', price: 5000, local: 3000, intl: 0, moq: 10, stock: 7 }], skus: [{ id: 'k1', code: 'A', name: '빨강', stock: 5 }, { id: 'k2', code: 'B', name: '파랑', stock: 3 }] })
  const sent = (n) => JSON.parse(JSON.stringify(productForm.toSave(n)))

  const n = productForm.from(product([{ id: 'i' }]))
  const option = (id, code, name) => ({ id, code, name, key: name, there: null })
  assert.deepEqual(sent(n), { id: 'p', skus: [option('k1', 'A', '빨강'), option('k2', 'B', '파랑')], offer: { id: 'o', stock: 7 } })

  Object.assign(n, { name: '고친 이름', way: '', price: '5500' })
  n.opts[1].n = '4'
  n.images.pop()
  assert.deepEqual(sent(n), { id: 'p', name: '고친 이름', way_id: '', images: [], skus: [option('k1', 'A', '빨강'), { ...option('k2', 'B', '파랑'), stock: 4 }], offer: { id: 'o', price: 5500, stock: 7 } })

  const bare = productForm.from(product([]))
  await productForm.read(bare)
  assert.deepEqual([sent(bare).images, sent(bare).img, sent(bare).offer.moq], [[{ url: 'https://example.com/new.jpg' }], 'ask', undefined])
})

test('shop: the purchase sheet has the orders that came after the list was read', async () => {
  const buys = ['o1', 'o2'].map((id) => ({ id: 'b-' + id, line_id: id, state: 'buy', supplier_id: 'v', qty: 1 })), shown = []
  const L = { buys: buys.slice(0, 1) }, X = {}
  const { SCREENS } = screens('orders.js', {
    L, X, M: { base: 'KRW' }, ORDER_STEPS: [], supplier: () => ({ cur: 'KRW' }), load: async () => { L.buys = buys; X.buys = new Map(buys.map((b) => [b.id, b])) },
    grid: (_, spec) => spec, wayOpts: () => [], btn: (_, go) => go, workBtn: (_, text) => text, need: (_, go) => go, popup: (_, body, more) => shown.push(more.foot()[0]),
  })
  await SCREENS.orders.view().tools([{ id: 'o1', state: 'buy' }, { id: 'o2', state: 'buy' }])[0]()
  assert.deepEqual(shown, [{ k: 'buys.mark', n: 2 }])
})

test('shop: what was left alone in a shop is told', () => {
  const said = []
  const { tellSent } = screens('sell.js', { toast: (text, kind) => said.push([text, kind]), said: (x) => x, t: (k, v) => v ? `${k} ${v.n}` : k }, ['tellSent'])
  tellSent({ sent: 0, file: 0, failed: 0, skipped: 2 }, 'sell.listed')
  tellSent({ sent: 1, file: 0, failed: 0, skipped: 2 }, 'sell.listed')
  tellSent({ sent: 1, file: 0, failed: 3, skipped: 2, error: 'error.rate' }, 'sell.listed')
  assert.deepEqual(said, [['sell.skipped 2', 'info'], ['sell.listed 1 sell.skipped 2', 'ok'], ['sell.failed 3 error.rate sell.skipped 2', 'error']])
})

test('shop: a listing says what went wrong and whose images wait for a yes', async () => {
  const said = [], rows = [{ id: 'l', channel_id: 'c', state: 'wait' }]
  const { SCREENS } = screens('sell.js', {
    L: { listings: rows }, M: { base: 'KRW', cats: [] }, ST: { listings: { sel: new Set() } }, shops: () => [{ id: 'c', way: 'file' }], idsOf: (x) => x.map((r) => r.id),
    grid: (_, spec) => spec, wayOpts: () => [], btn: (_, go) => go, sub: (x) => x, said: (x) => x, colon: () => ': ', toast: (text) => said.push(text),
    act: (_, f) => f(), call: async () => ({ files: [], n: 1, asked: ['우산', '양말'] }), keepFile: async (r) => r,
  })
  const spec = SCREENS.listings.view(), state = spec.cols.find((c) => c.h === 'grid.state').cell
  assert.ok(state({ state: 'on', why: '', detail: 'error.network' }).includes('error.network'))
  assert.ok(state({ state: 'halt', why: 'out', detail: '' }).includes('sell.why.out'))
  spec.right[1]()
  await new Promise(setImmediate)
  assert.deepEqual(said, [{ k: 'sell.image_first', name: '우산', n: 2 }])
})
