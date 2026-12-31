import { test } from 'node:test'
import assert from 'node:assert/strict'
import { join, dirname } from 'node:path'
import { fileURLToPath } from 'node:url'
import { readFileSync } from 'node:fs'

const PLUGIN = join(dirname(fileURLToPath(import.meta.url)), '..', '..', 'plugins', 'sales_ledger')
const read = (path) => readFileSync(join(PLUGIN, path), 'utf8')
const part = (path, from, to) => {
  const code = read(path), start = code.indexOf(from), end = code.indexOf(to, start)
  assert.ok(start >= 0 && end > start, `${path} has no ${from}`)
  return code.slice(start, end)
}
const core = (lang, places) => new Function('lang', 'S', 't', `${part('ui/parts.js', '// ---------- money', '// ---------- elements')}\nreturn { readNum, sameKey, itemKey, fits }`)(lang, { places }, (k) => k)

test('sales_ledger: a decimal typed with the mark of thousands is not taken as another number', () => {
  const nums = (lang, places, texts, at = places) => texts.map((x) => core(lang, places).readNum(x, at))
  assert.deepEqual(nums('es', 2, ['12.50', '12.5', '1.234', '1.234,5', '12,50', '-12.50']), [NaN, NaN, 123400, 123450, 1250, NaN])
  assert.deepEqual(nums('pt-BR', 2, ['12.50', '1.234.567']), [NaN, 123456700])
  assert.deepEqual(nums('en', 2, ['12,50', '1,234.50', '12.50']), [NaN, 123450, 1250])
  assert.deepEqual(nums('fr', 2, ['12,50', '12.50', '1 234']), [1250, 1250, 123400])
  assert.deepEqual(nums('es', 0, ['1.5'], 3), [NaN])
  // One digit taken out of `10,000` while typing: there are no decimals it could mean.
  assert.deepEqual(nums('ko', 0, ['10,00', '10,000']), [1000, 10000])
})

test('sales_ledger: the screen tells names apart as the server does', () => {
  const { sameKey, itemKey, fits } = core('ko', 0)
  assert.equal(sameKey('(주)달팽이 카페'), sameKey('달팽이카페'))
  assert.equal(sameKey('㈜달팽이-카페'), sameKey('달팽이카페'))
  assert.notEqual(sameKey('A+'), sameKey('A'))
  assert.notEqual(sameKey('-'), sameKey('!'))
  assert.notEqual(itemKey('1.5L'), itemKey('15L'))
  assert.equal(itemKey('종이컵.'), itemKey('종이 컵'))
  assert.deepEqual([fits('물 15L', '1.5L', itemKey), fits('물 1.5L', '1.5l', itemKey), fits('물 1.5L', '물1.5', itemKey)], [false, true, true])
})

test('sales_ledger: a refund goes out once, however it was typed', () => {
  const line = read('ui/pay.js').match(/^ *const args = .*$/m)[0]
  const sent = (amount, refund) => new Function('s', 'id', `${line}\nreturn args().amount`)({ amount, refund }, null)
  assert.deepEqual([sent(500, true), sent(-500, true), sent(-500, false), sent(500, false), sent(NaN, true)], [-500, -500, -500, 500, null])
})

/** The part of the draft that changes and sends, without a page. `call` stands in for the server. */
function draft(M, call) {
  const code = part('ui/draft.js', '// ---------- changes', '// ---------- pieces') + part('ui/draft.js', 'const apply = once', 'const again = once')
  const said = []
  const items = [{ id: 7, name: '냅킨', spec: '', unit: '박스', no_tax: false }]
  const made = new Function('M', 'call', 'sayError', 'itemOf', `
    let seen = '', drawn = '', turns = 0, timer = 0, flying = 0, chain = Promise.resolve(), unsaved = false
    const lang = 'ko', root = null, render = () => {}, patch = () => {}, reveal = () => {}, byId = () => null, once = (f) => f, run = (f) => f()
    const get = (kind, key) => (kind === 's' ? M.sales : M.payments).find((x) => x.key === key)
    ${code}
    return { changed, settled, pickCustomer, pickItem, apply, get }`)(M, call, (e) => said.push(e), (id) => items.find((i) => i.id === id))
  return { ...made, said }
}
const line = (more) => ({ item_id: null, new_item: false, plain: false, said: '리본', name: '리본', spec: '', unit: '', qty: 1000, price: 5, by: 'auto', ...more })

test('sales_ledger: a name typed for a line reaches the server as it was typed', async () => {
  const sent = []
  const M = { id: 1, state: 'ready', sales: [{ key: 's1', said: '가게', lines: [line()] }], payments: [] }
  const d = draft(M, async (name, args) => { sent.push([name, args.to, args.sales?.[0].lines[0].name]) })
  d.pickItem('s1', 0, 'plain', '빨간 리본')
  await d.settled()
  assert.deepEqual(sent, [['draft.edit', undefined, '빨간 리본']])
  d.pickItem('s1', 0, 'plain', '리본')
  await d.settled()
  assert.deepEqual(sent[1], ['draft.pick', 'plain', undefined])
})

test('sales_ledger: a draft does not go in while the last change of it is not kept', async () => {
  const sent = []
  let broken = true
  const M = { id: 1, state: 'ready', sales: [{ key: 's1', said: '가게', memo: '', lines: [line()] }], payments: [] }
  const d = draft(M, async (name) => {
    sent.push(name)
    if (broken) throw new Error('error.failed')
  })
  M.sales[0].memo = '급함'
  d.changed(0)
  await d.apply()
  assert.deepEqual([sent, d.said.length], [['draft.edit'], 1])
  broken = false
  await d.apply()
  assert.deepEqual(sent, ['draft.edit', 'draft.edit', 'draft.apply'])
})

test('sales_ledger: a pick does not drop the change before it that was not kept', async () => {
  const sent = []
  const M = { id: 1, state: 'ready', sales: [{ key: 's1', said: '가게', memo: '', lines: [line()] }], payments: [] }
  const d = draft(M, async (name, args) => {
    sent.push([name, args.sales?.[0].memo, args.sales?.[0].lines[0].item_id])
    if (sent.length === 1) throw new Error('error.failed')
  })
  M.sales[0].memo = '급함'
  d.changed(0)
  d.pickItem('s1', 0, 7)
  assert.equal(await d.settled(), true)
  assert.deepEqual(sent, [['draft.edit', '급함', 7], ['draft.edit', '급함', 7]])
})

test('sales_ledger: a tick is sent with what it was given for', () => {
  const tick = read('ui/draft.js').match(/onchange: \(e\) => (\{ .*? changed\(0\) \})/)[1]
  const x = { key: 's1', on: true, there: false }
  new Function('e', 'get', 'kind', 'x', 'changed', tick)({ target: { checked: false } }, () => x, 's', x, () => {})
  assert.deepEqual([x.on, x.chosen], [false, { on: false, there: false }])
})

test('sales_ledger: another item does not keep the price of the one a line came with', () => {
  const code = part('ui/form.js', 'function pickItem(', 'const items = (n)')
  const setup = part('ui/form.js', 'const own = new WeakSet()', 'st.typed =')
  const pick = (l, items, typed = false) => {
    const at = { lines: [{ qty: {}, unit: {}, price: {}, under() {} }] }
    const f = new Function('st', 'at', 'l', 'typed', 'items', `
      const sheet = { bad: {} }, noteBad = () => {}, changed = () => {}, step = () => {}, inBox = String, pricePlaces = () => 6
      ${setup}
      if (typeof keepPrice === 'function') keepPrice(l)
      if (typed) own.add(l)
      ${code}
      for (const i of items) pickItem(0, i, null, false, {}, true)`)
    f({ lines: [l] }, at, l, typed, items)
    return [l.item_id, l.by, l.price]
  }
  const came = () => ({ item_id: 1, name: '컵', qty: 1000, price: 900, by: 'hand' }), cup = { id: 1, name: '컵' }, box = { id: 2, name: '상자' }
  assert.deepEqual(pick(came(), [box]), [2, 'auto', null])
  assert.deepEqual(pick(came(), [box, cup]), [1, 'hand', 900])
  assert.deepEqual(pick(came(), [box], true), [2, 'hand', 900])
  assert.deepEqual(pick({ ...came(), item_id: null }, [box]), [2, 'hand', 900])
})

test('sales_ledger: the file of who owes holds what the search left', () => {
  assert.match(read('ui/receive.js'), /call\('export', \{ what: 'receivables', text: v\.words \}\)/)
})
