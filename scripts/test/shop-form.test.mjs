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
  return new Function('names', `with (names) { ${[file].flat().map((f) => readFileSync(join(UI, f), 'utf8')).join('\n')}\nreturn { SCREENS, ${wanted.join(', ')} } }`)(names)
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

const settled = () => new Promise(setImmediate)

test('shop: waiting for the lists ends when a later reading is shown', async () => {
  const asked = [], UI = { pops: [], cur: 'x' }, SCREENS = { edit: { follow() {} } }
  const { load, readLists, L } = screens('parts.js', { UI, SCREENS, console: { error() {} }, needs: () => ['orders'], call: (name) => new Promise((end, fail) => asked.push({ name, end, fail })) }, ['load', 'readLists', 'L'])
  const answer = (rows) => asked.splice(0).forEach((a) => a.end(a.name === 'base.meta' ? { ways: [] } : rows))
  let done
  load(['products']).then((ok) => { done = ok })
  const early = asked.splice(0), later = readLists()
  early.forEach((a) => a.end(a.name === 'base.meta' ? { ways: [] } : [{ id: 'old' }]))
  await settled()
  assert.equal(done, undefined)
  assert.deepEqual(asked.map((a) => a.name), ['base.meta', 'pool.products', 'sell.orders'])
  answer([{ id: 'new' }])
  ;(await later)()
  await settled()
  assert.equal(done, true)
  assert.equal(L.products[0].id, 'new')

  const broken = load()
  asked.splice(0).forEach((a) => a.fail(new Error('error.storage')))
  assert.equal(await broken, false)
})

test('shop: a form does not save what was removed meanwhile', async () => {
  let pop, up = true
  const sent = [], M = { inlets: [{ id: 'i', kind: 'file', name: '판매자센터', config: { url: 'https://example.com' } }] }
  const { inletPop } = screens('inquiries.js', {
    M, by: (list, id) => list.find((i) => i.id === id), upToDate: async (gone) => up && !gone?.(),
    formOf: (_, find) => ({ gone: () => !find() }), popup: (_, body, more) => pop = { ...more }, workBtn: (_, text, go) => go, btn: () => null, send: async (method) => { sent.push(method); return { id: 'i' } },
  }, ['inletPop'])
  inletPop(M.inlets[0])
  const save = pop.foot()[0]
  await save()
  assert.deepEqual(sent, ['inquiries.inlet_save'])
  up = false
  await save()
  up = true
  M.inlets = []
  await save()
  assert.deepEqual(sent, ['inquiries.inlet_save'])
})

test('shop: a price rule is saved as typed when the tab closes at once', async () => {
  const ST = {}, sent = [], M = { base: 'KRW', price: { times: 2, floor: 0, unit: 10 }, ways: [] }
  let read
  const st = (k, make = () => ({})) => ST[k] ??= make()
  const { SCREENS } = screens('base.js', {
    M, ST, st, L: { products: [] }, WHOLE: ['KRW'], parse: (x) => Number(x), shops: () => [], upToDate: () => new Promise((r) => { read = r }), load: () => new Promise((r) => { read = r }),
    h: (tag, a) => ({ tag, a }), unit: (x) => x, formTable: (rows) => rows, section: () => null, plainTable: () => null, select: () => null, send: async (method, args) => { sent.push(args); return true },
  })
  const field = SCREENS.pricing.view()[0][0][0][1].a
  field.oninput({ target: { value: '2.5' } })
  field.onblur()
  delete ST.pricing
  M.price = { times: 2, floor: 500, unit: 10 }
  read(true)
  await settled()
  assert.deepEqual(sent, [{ times: 2.5, floor: 500, unit: 10 }])
})

test('shop: a product that was just added opens', () => {
  const L = { products: [{ id: 'a' }] }, ST = {}
  const { SCREENS } = screens('collect.js', { L, ST, M: { suppliers: [], sources: [] }, product: (id) => L.products.find((p) => p.id === id) })
  const edit = SCREENS.edit
  edit.preset('b')
  assert.equal(edit.gone(), false)
  L.products = [{ id: 'a' }]
  assert.equal(edit.gone(), true)
  L.products = [{ id: 'a' }, { id: 'b' }]
  assert.equal(edit.gone(), false)
})

test('shop: a buyer window stays when one reading fails', async () => {
  const shut = []
  let pop, answer = { buyer: { note: '', channels: [] }, orders: [], inquiries: [] }
  const { buyerPop } = screens('buyers.js', { call: async () => { if (answer instanceof Error) throw answer; return answer }, popup: (_, body, more) => pop = more, shut: (p) => shut.push(p), console: { error() {} } }, ['buyerPop'])
  buyerPop('b')
  await settled()
  answer = new Error('error.storage')
  await pop.follow()
  assert.equal(shut.length, 0)
  answer = new Error('error.gone')
  await pop.follow()
  assert.equal(shut.length, 1)
})
