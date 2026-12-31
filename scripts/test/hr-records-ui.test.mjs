import { test } from 'node:test'
import assert from 'node:assert/strict'
import { join, dirname } from 'node:path'
import { fileURLToPath } from 'node:url'
import { readFileSync } from 'node:fs'

const PLUGIN = join(dirname(fileURLToPath(import.meta.url)), '..', '..', 'plugins', 'hr_records')
const read = (path) => readFileSync(join(PLUGIN, path), 'utf8')

test('hr_records: a day that does not exist is shown as it was written', () => {
  const days = read('ui/parts.js').match(/^\/\/ -+ days -+$[\s\S]*?(?=^\/\/ -+ )/m)[0]
  const words = read('ui/parts.js').match(/^const shown[\s\S]*?^}/m)[0]
  const t = (key, vars) => `${key} ${Object.values(vars).join(' ')}`
  const { problemText, shown } = new Function('lang', 'S', 't', `${days}\n${words}\nreturn { problemText, shown }`)('ko', { today: '2026-12-29' }, t)
  assert.equal(problemText({ code: 'date_bad', vars: { text: '2026-02-31' } }), 'block.date_bad 2026-02-31')
  assert.equal(problemText({ code: 'after_exit', vars: { exit: '2026-02-28' } }), 'block.after_exit 2월 28일')
  assert.equal(shown('2026-13-01'), '2026-13-01')
})

test('hr_records: a list that waits for its columns is on the screen without a single row', () => {
  const line = read('ui/write.js').match(/^const hasDraft = .*$/m)[0]
  const has = (D) => new Function('D', 'S', `${line}\nreturn hasDraft()`)(D, { draft: { left: 0 } })
  assert.deepEqual([{ rows: [], table: { need_map: true } }, { rows: [{}], table: null }, { rows: [], table: null }, null].map(has), [true, true, false, false])
})

test('hr_records: what was typed and not saved is not thrown away without asking', async () => {
  const code = read('ui/main.js').match(/^\/\/ -+ typed and not saved -+$[\s\S]*?(?=^\/\/ -+ )/m)?.[0]
  assert.ok(code, 'nothing asks')
  const run = async (hand, orgForm, answer) => {
    const asked = [], gone = []
    const leave = new Function('W', 'U', 'E', 'editPatch', 'confirmAsk', 't', `${code}\nreturn leave`)({ hand }, { orgForm }, null, () => ({}), async () => (asked.push(1), answer), (k) => k)
    await leave(() => gone.push(1))()
    return [asked.length, gone.length]
  }
  const blank = { people: [], set: {}, name: '', info: {}, until: '', reason: '', title: '', body: '', labels: '' }
  const opened = (w) => ({ ...w, was: JSON.stringify([w.people, w.set, w.name, w.info, w.until, w.reason, w.title, w.body, w.labels]) })
  assert.deepEqual(await run(null, null, false), [0, 1])
  assert.deepEqual(await run(opened(blank), null, false), [0, 1])
  assert.deepEqual(await run({ ...opened(blank), set: { post: '팀장' } }, null, false), [1, 0])
  assert.deepEqual(await run({ ...opened(blank), set: { post: '팀장' } }, null, true), [1, 1])
  assert.deepEqual(await run(null, { was: { name: '' }, v: { name: '개발팀' } }, false), [1, 0])
})
