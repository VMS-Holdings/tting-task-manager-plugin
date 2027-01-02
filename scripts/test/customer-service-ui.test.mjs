import { test } from 'node:test'
import assert from 'node:assert/strict'
import { join, dirname } from 'node:path'
import { fileURLToPath } from 'node:url'
import { readFileSync } from 'node:fs'

const UI = join(dirname(fileURLToPath(import.meta.url)), '..', '..', 'plugins', 'customer_service', 'ui')
const read = (file) => readFileSync(join(UI, file), 'utf8')
const drafts = read('parts.js').split(/^(?=\/\/ -+ .* -+$)/m).find((p) => p.startsWith('// ---------- drafts '))

/** One section of the screen without a page. `inner` are functions it keeps to itself, `env` what it finds around it. */
function section(name, inner, env) {
  const nothing = () => () => null
  const around = new Proxy(env, { has: (o, k) => typeof k === 'string' && !(k in globalThis), get: (o, k) => k === Symbol.unscopables ? undefined : k in o ? o[k] : nothing() })
  const source = read(`${name}.js`).replace(/\n  return \{ S, (?=[^\n]*\}\n\}\)\(\)\s*$)/, `\n  return { ${inner}, S, `)
  return new Function('around', `with (around) { ${drafts}\n${source}\nreturn ${name} }`)(around)
}
/** A server whose answers come when the test says so. */
function server() {
  const asked = []
  const call = (method, args) => new Promise((resolve, reject) => asked.push({ method, args, resolve, reject }))
  const scope = () => ({ t: String, has: () => true, errorText: String, call, readOne: call })
  return { asked, scope }
}
const settle = () => new Promise((r) => setTimeout(r))

test('customer_service: what the person adds to a list is there once after it was saved', () => {
  const { follow, settled } = new Function(`${drafts}\nreturn { follow, settled }`)()
  const of = (...values) => ({ categories: values.map((value) => ({ value, rule: '' })) })
  const values = (S) => S.d.categories.map((c) => c.value).join()
  const S = {}
  follow(S, 'd', of('A', 'B')).categories.push({ value: 'C', rule: '' })
  const sent = structuredClone(S.d)
  follow(S, 'd', of('A', 'B', 'C'))
  settled(S, 'd', sent, of('A', 'B', 'C'))
  assert.equal(values(S), 'A,B,C')
  const T = {}
  follow(T, 'd', of('A', 'B')).categories.push({ value: 'C', rule: '' }, { value: 'D', rule: '' })
  follow(T, 'd', of('A', 'B', 'X', 'C'))
  assert.equal(values(T), 'A,B,X,C,D')
})

test('customer_service: a list shows the answer to the last question, not the last answer', async () => {
  const { asked, scope } = server()
  const board = section('board', 'loadRecords', { scope, app: { render() {} }, document: { addEventListener() {} }, window: { addEventListener() {} } })
  Object.assign(board.S.rec, { object: 'o', q: '' })
  board.loadRecords(true)
  board.S.rec.q = '환불'
  board.loadRecords()
  const [all, some] = asked.filter((x) => x.method === 'records')
  some.resolve({ rows: ['환불'] })
  await settle()
  all.resolve({ rows: ['환불', '배송'] })
  await settle()
  assert.deepEqual(board.S.rec.data.rows, ['환불'])
})

test('customer_service: an inquiry stays open while its reply is being typed', async () => {
  const { asked, scope } = server()
  const TYPED = { field: { id: 'draft-1' } }
  const cx = section('cx', 'readTask', { scope, TYPED, app: { render() {}, tab: () => 'todo' }, matchMedia: () => ({ matches: false, addEventListener() {} }) })
  Object.assign(cx.S, { ov: {}, sel: '1', auto: '1', detail: false, task: { ticket: '1' } })
  const answer = async () => { asked.shift().resolve({ rows: [{ ticket: '2' }] }); await settle() }
  cx.refreshInbox(true)
  await answer()
  assert.equal(cx.S.sel, '1')
  TYPED.field = null
  cx.refreshInbox(true)
  asked.splice(0, asked.length - 1)
  await answer()
  assert.equal(cx.S.sel, '2')
})

test('customer_service: the template is drawn also when the overview could not be read', () => {
  const { scope } = server()
  const cx = section('cx', 'viewTemplate', { scope, app: { render() {} }, matchMedia: () => ({ matches: false, addEventListener() {} }) })
  const settings = { agent_basis: 'end', concurrency: {}, handle_minutes: {}, person_minutes: {}, sla_minutes: {}, risk_words: [] }
  Object.assign(cx.S, { ov: null, tpl: { types: { q_type: [], service_type: [], customer_type: [] }, settings, ai: [], metrics: [], tickets: 0 } })
  cx.viewTemplate()
  assert.equal(cx.S.setDraft.agent_basis, 'end')
})
