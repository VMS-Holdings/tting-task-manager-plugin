// kit/ui/core.js in a browser: what a person types while a tool changes the data under them.
import { after, before, test } from 'node:test'
import assert from 'node:assert/strict'
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { pathToFileURL } from 'node:url'
import { ROOT } from '../lib.mjs'
import { findChrome, openChrome } from '../harness/screen.mjs'
import { KIT_CORE } from '../harness/static.mjs'

const here = { skip: !findChrome() && 'no Chrome here' }
let dir, chrome
before(async () => {
  if (here.skip) return
  dir = mkdtempSync(join(tmpdir(), 'core-test-'))
  writeFileSync(join(dir, 'core.js'), readFileSync(KIT_CORE))
  chrome = await openChrome()
})
after(async () => { await chrome?.stop(); if (dir) rmSync(dir, { recursive: true, force: true }) })

/** `script` has `rows`, which is what is saved, and `draw`. `said` holds what the fields told the plugin. */
async function open(t, name, script) {
  writeFileSync(join(dir, `${name}.html`), `<!doctype html><div id="list"></div><button id="away">Away</button><script src="core.js"></script><script>
    const said = [], tell = (kind, who) => (e) => said.push([kind, who, e.target.value].join(' '))
    let slow = 0, reads = 0, draws = 0
    ${script}
    start({ init: draw, async reload() { reads++; const now = structuredClone(rows); await new Promise((r) => setTimeout(r, slow)); return () => { shown = now; draws++; draw() } } })
  </script>`)
  const errors = []
  const page = await chrome.page((m) => { if (m.method === 'Runtime.exceptionThrown') errors.push(m.params.exceptionDetails.exception?.description) })
  t.after(async () => { await page.close(); assert.deepEqual(errors, []) })
  await page.go(pathToFileURL(join(dir, `${name}.html`)).href)
  const until = async (what, fn) => { for (const end = Date.now() + 10_000; !(await page.run(fn).catch(() => false)); await new Promise((r) => setTimeout(r, 30))) assert.ok(Date.now() < end, what) }
  await until('loaded', () => document.readyState === 'complete' && typeof refresh === 'function')
  await page.run(() => postMessage({ kind: 'init', lang: 'en' }, '*'))
  await until('drawn', () => byId('list').childElementCount > 0)
  const js = (code) => page.run((code) => (0, eval)(code), code)
  const type = (text) => page.input('insertText', { text })
  const read = async () => { const n = await js('draws'); await js(`postMessage({ kind: 'event', event: { kind: 'changed', data: { scope: 'plugin:x' } } }, '*')`); for (const end = Date.now() + 10_000; await js('draws') === n || await js('refreshing'); await new Promise((r) => setTimeout(r, 30))) assert.ok(Date.now() < end, 'drawn again') }
  /** A tool changes `rows`, and the app says so. */
  const tool = async (code) => { await js(code); await read() }
  const enter = (n) => js(`(() => { const f = document.querySelectorAll('#list input, #list textarea, #list select')[${n}]; f.focus(); f.select?.() })()`)
  return { js, type, tool, enter, until, page, values: () => js(`[...document.querySelectorAll('#list input')].map((f) => f.value)`), focus: () => js(`[...document.querySelectorAll('#list input')].indexOf(document.activeElement)`), said: () => js('said.splice(0)') }
}

const PLAIN = `let rows = [['Savings', 10], ['Stocks', 20], ['Cash', 30]], shown = rows
  const draw = () => put('list', h('section', {}, h('h2', {}, shown.length + ' accounts'), h('div', {}, shown.map(([name, n]) => h('div', { class: 'row' }, h('span', {}, name), h('input', { 'aria-label': 'Amount', value: n, oninput: tell('input', name), onchange: tell('change', name) }), h('i', {}, Math.round(100 * n / shown.reduce((sum, r) => sum + r[1], 0)) + '%'))))))`

test('a row without `data-id`: what is typed stays in its row', here, async (t) => {
  const p = await open(t, 'plain', PLAIN)
  await p.enter(1)
  await p.type('77')
  await p.said()
  await p.tool("rows.unshift(['House', 5])")
  assert.deepEqual([await p.values(), await p.focus()], [['5', '10', '77', '30'], 2], 'a row before it, and every share is another one')
  await p.tool('rows.splice(0, 2)')
  assert.deepEqual([await p.values(), await p.focus()], [['77', '30'], 0], 'two rows less')
  assert.deepEqual(new Set(await p.said()), new Set(['input Stocks 77']), 'only its own row hears of it')
  await p.tool('rows.reverse()')
  assert.deepEqual([await p.values(), await p.focus()], [['30', '77'], 1], 'another order')
  await p.tool("rows = [rows[1]]")
  assert.deepEqual(await p.values(), ['77'], 'the only row left')
  await p.tool("rows.push(['Bonds', 1])")
  assert.deepEqual([await p.values(), await p.focus()], [['77', '1'], 0], 'and one more again')
})

test('a row without `data-id` that is gone, or cannot be told from another: nothing goes into the wrong one', here, async (t) => {
  const p = await open(t, 'gone', PLAIN)
  const lost = async (what, code, values) => {
    await p.js("rows = [['Savings', 10], ['Stocks', 20], ['Cash', 30]]")
    await p.tool('0')
    await p.enter(1)
    await p.type('77')
    await p.said()
    await p.tool(code)
    await p.type('8')
    assert.deepEqual([await p.values(), await p.focus(), await p.said()], [values, -1, []], what)
    await p.js("byId('away').focus()")
  }
  await lost('removed', 'rows.splice(1, 1)', ['10', '30'])
  await lost('another in its place', "rows[1] = ['Bonds', 40]", ['10', '40', '30'])
  await lost('two of the same name', "rows.push(['Stocks', 50])", ['10', '20', '30', '50'])
})

test('a plugin that draws around the person by itself, inside what `reload` returns', here, async (t) => {
  const p = await open(t, 'nested', PLAIN.replace('const draw =', 'const paint =') + '\n const draw = () => drawAround(paint)')
  await p.enter(1)
  await p.type('77')
  await p.tool("rows[1] = ['Bonds', 40]")
  assert.deepEqual([await p.values(), await p.focus()], [['10', '40', '30'], -1])
  await p.enter(1)
  await p.type('78')
  await p.js('shown.reverse(); draw()')
  assert.deepEqual([await p.values(), await p.focus()], [['30', '78', '10'], 1])
  await p.js('shown.push(shown.shift()); draw()')
  assert.deepEqual([await p.values(), await p.focus()], [['78', '10', '30'], 0], 'the plugin has put them into another order')
})

test('rows without any text: the same list keeps its place, another one does not', here, async (t) => {
  const p = await open(t, 'bare', `let rows = [1, 2, 3], shown = rows; const draw = () => put('list', shown.map((n) => h('p', {}, h('input', { 'aria-label': 'Score', value: n, oninput: tell('input', n) }))))`)
  await p.enter(1)
  await p.type('9')
  await p.tool('0')
  assert.deepEqual([await p.values(), await p.focus()], [['1', '9', '3'], 1])
  await p.tool('rows = [2, 3, 4]')
  assert.deepEqual([await p.values(), await p.focus()], [['2', '3', '4'], -1])
})

test('fields with a name of their own are found by it', here, async (t) => {
  const p = await open(t, 'named', `let rows = [{ id: 1, name: 'A', more: false }, { id: 2, name: 'B', more: false }], shown = rows
    const field = (label, id, value) => h('label', {}, h('span', {}, label), h('input', { id, value }), h('small', {}, value + ' of 9'))
    const draw = () => put('list', shown.map((r, n) => h('div', { 'data-id': r.id }, r.more && field('Nickname', null, ''), field('Name', null, r.name), h('input', { 'aria-label': 'Price of ' + r.name, value: '0' }), field('Code', 'code-' + n, 'c' + r.id))))`)
  await p.enter(3)
  await p.type('typed')
  await p.tool('rows[1].more = true')
  assert.deepEqual([await p.values(), await p.focus()], [['A', '0', 'c1', '', 'typed', '0', 'c2'], 4], 'a field more in the same row')
  await p.enter(5)
  await p.type('55')
  await p.tool("rows[1].name = 'C'")
  assert.deepEqual([await p.values(), await p.focus()], [['A', '0', 'c1', '', 'C', '55', 'c2'], 5], 'the label has the name of the row, and the row a `data-id`')
  await p.enter(6)
  await p.type('new')
  await p.tool("rows.unshift({ id: 9, name: 'Z' })")
  assert.deepEqual([await p.values(), await p.focus()], [['Z', '0', 'c9', 'A', '0', 'c1', '', 'C', '0', 'new'], 9], 'an `id` that counts the rows gives way to the `data-id`')
})

test('what the plugin draws by itself while a person types keeps the place in the list', here, async (t) => {
  const p = await open(t, 'lines', `let rows = [[1, 2], [3, 4], ['', '']], shown = rows
    const draw = () => put('list', shown.map((r) => h('p', {}, r.map((v, k) => h('input', { 'aria-label': k ? 'Price' : 'Number', value: v, oninput: (e) => { r[k] = e.target.value; if (shown.at(-1).some(String)) shown.push(['', '']); drawAround(draw) } })), h('b', {}, String(r[0] * r[1])))))`)
  await p.enter(5)
  await p.js('document.activeElement.focus()')
  for (const c of ['5', '6']) await p.type(c)
  assert.deepEqual([await p.values(), await p.focus()], [['1', '2', '3', '4', '', '56', '', ''], 5], 'a row was added under it, and its sum is another one')
  await p.enter(2)
  for (const c of ['7', '8']) await p.type(c)
  assert.deepEqual([(await p.values())[2], await p.focus()], ['78', 2])
})

const NOTE = `let rows = { note: 'old' }, shown = rows, timer, asked = 0, last = null
  const save = (f) => { const text = f.value; rows = { note: text }; TYPED.saved?.(f, text) }
  const draw = () => put('list', h('input', { 'aria-label': 'Note', value: shown.note, oninput: (e) => { tell('input', 'note')(e); last = e.target }, onchange: tell('change', 'note'), onblur: tell('blur', 'note') }))`

test('a field that is saved takes what comes from outside', here, async (t) => {
  const p = await open(t, 'saved', NOTE)
  await p.enter(0)
  await p.type('mine')
  await p.tool('0')
  assert.deepEqual(await p.values(), ['mine'], 'not saved yet: it stays')
  await p.js('save(last)')
  await p.said()
  await p.tool("rows = { note: 'mine and yours' }")
  assert.deepEqual([await p.values(), await p.focus(), await p.said()], [['mine and yours'], 0, []], 'saved: the new text shows, and nothing says the old one again')
  await p.js("byId('away').focus()")
  assert.deepEqual(await p.said(), ['blur note mine and yours'])

  await p.enter(0)
  await p.type('one')
  await p.js("last.value = 'one two'; TYPED.saved(last, 'one')")
  await p.tool("rows = { note: 'yours' }")
  assert.deepEqual(await p.values(), ['one two'], 'typed on while it was saved: it is not saved')

  await p.js('window.first = last; 0')
  await p.tool('0')
  await p.js("TYPED.saved(first, 'one two')")
  await p.tool("rows = { note: 'yours again' }")
  assert.deepEqual(await p.values(), ['yours again'], 'the field was drawn anew while it was saved')

  await p.type('last')
  await p.js('TYPED.field = null')
  await p.tool("rows = { note: 'by hand' }")
  assert.deepEqual(await p.values(), ['by hand'], 'the way from before `TYPED.saved`')
})

test('two fields that take turns are followed when one is saved', here, async (t) => {
  const p = await open(t, 'turns', `let rows = 0, shown = 0; const two = ['a', 'b'].map((v) => h('input', { 'aria-label': 'Note', value: v }))
    const draw = () => put('list', two[shown % 2])`)
  await p.enter(0)
  await p.type('text')
  for (let n = 0; n < 3; n++) await p.tool('rows++')
  await p.js("TYPED.saved(two[0], 'text')")
  assert.equal(await p.js('TYPED.field'), null)
})

test('saved while the data is read: what was read before the saving is not shown', here, async (t) => {
  const p = await open(t, 'late', NOTE)
  await p.enter(0)
  await p.type('mine')
  await p.js("slow = 300; refresh(); 0")
  await p.js('save(last)')
  await p.until('drawn', () => draws > 0 && !refreshing)
  assert.deepEqual([await p.values(), await p.js('[reads, draws]')], [['mine'], [2, 1]])
})

test('a field that is drawn anew is not left, and tells the plugin when it is', here, async (t) => {
  const p = await open(t, 'left', NOTE)
  await p.enter(0)
  await p.type('half')
  await p.said()
  await p.tool("rows = { note: 'yours' }")
  await p.tool('0')
  assert.deepEqual(new Set(await p.said()), new Set(['input note half']), 'neither `change` nor `blur`')
  await p.js("byId('away').focus()")
  assert.deepEqual(await p.said(), ['change note half', 'blur note half'], 'the person leaves it')
  await p.enter(0)
  await p.js("byId('away').focus()")
  assert.deepEqual(await p.said(), ['blur note half'], 'once is enough')

  await p.enter(0)
  await p.type('more')
  await p.tool('0')
  await p.type('!')
  await p.said()
  await p.js("byId('away').focus()")
  assert.deepEqual(await p.said(), ['change note more!', 'blur note more!'], 'typed on after it was drawn: the browser says it')

  await p.enter(0)
  await p.type('key')
  await p.tool('0')
  await p.said()
  for (const type of ['keyDown', 'keyUp']) await p.page.input('dispatchKeyEvent', { type, key: 'Enter', code: 'Enter', windowsVirtualKeyCode: 13, ...(type === 'keyDown' && { text: '\r' }) })
  await p.js("byId('away').focus()")
  assert.deepEqual(await p.said(), ['change note key', 'blur note key'], 'Enter')

  await p.enter(0)
  await p.tool("rows = { note: 'nobody typed' }")
  await p.js("byId('away').focus()")
  assert.deepEqual(await p.said(), ['blur note nobody typed'])
})

test('a box that is put back as it is keeps what it owes, and a choice is told once', here, async (t) => {
  const p = await open(t, 'box', `let rows = 0, shown = 0; const box = h('textarea', { 'aria-label': 'Text', onchange: tell('change', 'box'), onblur: tell('blur', 'box') })
    const draw = () => put('list', box, h('select', { 'aria-label': 'Kind', onchange: tell('change', 'kind') }, ['a', 'b'].map((v) => h('option', { value: v }, v))))`)
  await p.enter(0)
  await p.type('text')
  await p.tool('0')
  assert.deepEqual(await p.said(), [])
  await p.js("byId('away').focus()")
  assert.deepEqual(await p.said(), ['change box text', 'blur box text'])
  await p.enter(1)
  for (const type of ['keyDown', 'keyUp']) await p.page.input('dispatchKeyEvent', { type, key: 'b', code: 'KeyB', windowsVirtualKeyCode: 66, ...(type === 'keyDown' && { text: 'b' }) })
  assert.deepEqual(await p.said(), ['change kind b'])
  await p.tool('0')
  await p.js("byId('away').focus()")
  assert.deepEqual([await p.js("document.querySelector('select').value"), await p.said()], ['b', []])
})

test('nothing is drawn in the middle of a character, also when the next one begins at once', here, async (t) => {
  const p = await open(t, 'hangul', NOTE)
  await p.enter(0)
  await p.page.input('imeSetComposition', { text: 'ㅎ', selectionStart: 1, selectionEnd: 1 })
  await p.js("rows = { note: 'yours' }; refresh(); 0")
  await new Promise((r) => setTimeout(r, 100))
  // The key that ends one character begins the next one, before anything else runs.
  await p.js("last.dispatchEvent(new CompositionEvent('compositionend', { bubbles: true })); last.dispatchEvent(new CompositionEvent('compositionstart', { bubbles: true })); 0")
  await new Promise((r) => setTimeout(r, 200))
  assert.equal(await p.js('draws'), 0)
  await p.type('한')
  await p.until('drawn', () => draws === 1 && !refreshing)
  assert.deepEqual([await p.values(), await p.focus()], [['한'], 0])
  await p.page.input('imeSetComposition', { text: 'ㄱ', selectionStart: 1, selectionEnd: 1 })
  await p.js("put('list', h('p', {}, '-')); 0")
  await p.tool('0')
  assert.deepEqual(await p.values(), ['yours'], 'a field that went away in the middle of a character holds nothing up')
})

test('the widget of the example reads again after a failure, and keeps what it shows', here, async (t) => {
  const ui = (name) => readFileSync(join(ROOT, 'plugins/hello/ui', name), 'utf8')
  writeFileSync(join(dir, 'widget.js'), ui('widget.js'))
  writeFileSync(join(dir, 'widget.html'), `<!doctype html><div id="widget"></div><script>
    let down = true
    const answer = () => (down ? { ok: false, error: { message: 'error.failed' } } : { ok: true, value: { rev: 1, rows: [{ id: 1, name: 'Mina', text: 'Hello, Mina!' }] } })
    addEventListener('message', ({ data }) => { if (data.kind === 'call') postMessage({ kind: 'result', seq: data.seq, ...answer() }, '*') })
  </script><script src="core.js"></script><script src="widget.js"></script>`)
  const page = await chrome.page(() => {})
  t.after(() => page.close())
  await page.go(pathToFileURL(join(dir, 'widget.html')).href)
  const shows = async (text) => { for (const end = Date.now() + 10_000; await page.run(() => document.getElementById('widget')?.innerText) !== text; await new Promise((r) => setTimeout(r, 50))) assert.ok(Date.now() < end, text) }
  const init = (failed) => page.run((failed) => postMessage({ kind: 'init', lang: 'en', locale_messages: { 'error.failed': failed } }, '*'), failed)
  while (!(await page.run(() => document.readyState === 'complete' && !!LINK.handlers).catch(() => false))) await new Promise((r) => setTimeout(r, 50))
  await init('Failed')
  await shows('Failed')
  await page.run(() => { down = false })
  await shows('Hello, Mina!')
  await page.run(() => { down = true })
  await init('Échec')
  await new Promise((r) => setTimeout(r, 300))
  await shows('Hello, Mina!')
})
