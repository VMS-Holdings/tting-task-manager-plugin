import { test } from 'node:test'
import assert from 'node:assert/strict'
import { join, dirname } from 'node:path'
import { fileURLToPath } from 'node:url'
import { readFileSync } from 'node:fs'

const UI = join(dirname(fileURLToPath(import.meta.url)), '..', '..', 'plugins', 'project_budget', 'ui')
const part = (file, name) => readFileSync(join(UI, file), 'utf8').split(/^(?=\/\/ -+ .* -+$)/m).find((p) => p.startsWith(`// ---------- ${name} `))

/** The reading of the screen without a page: `fail` names the method that does not answer, `drawn` is what each drawing showed. */
function screen() {
  const at = { fail: null, drawn: [], errors: 0, side: [] }
  const own = { tab: 'spends' }, list = { vendor: '' }
  const call = async (method) => {
    if (at.fail === method) throw new Error('error.storage')
    return method === 'state' ? { project: U.project ?? 1, year: 2026, projects: [{ id: 1 }, { id: 2 }], ui: own, rev: 1 } : { of: list.vendor }
  }
  const U = { project: null, year: null, tab: 'spends', active: true }
  const SCREENS = { spends: { load: () => call('spends'), choice: () => [[list, ['vendor']]], draw: (d) => at.drawn.push([U.project, list.vendor, d.of]) } }
  const node = { classList: { remove() {}, toggle() {} } }
  const env = { U, SCREENS, call, windows: [], byId: () => node, put() {}, h: () => ({}), t: String, icoBtn() {}, svg() {}, btn() {}, say() {}, sayError: () => { at.errors++ },
    drawTop: () => { at.top = U.project }, drawTabs() {}, tellPlace() {}, drawAround: (draw) => draw(), firstTime() {}, console: { error() {} } }
  const made = new Function(...Object.keys(env), `let S = null, turn = 0, settled = 0, leads = 0
    const DRAWN = {}
    ${part('parts.js', 'the side')}
    ${part('main.js', 'the state')}
    return { readAgain, openSide, owes: () => owed, shown: () => sideNow }`)(...Object.values(env))
  return { at, U, list, ...made }
}

test('project_budget: a failed reading leaves the choice that the rows on the screen belong to', async () => {
  const { at, U, list, readAgain, owes } = screen()
  await readAgain()
  Object.assign(list, { vendor: 'Pennyfold' })
  U.project = 2
  at.fail = 'spends'
  await readAgain()
  assert.deepEqual(at.drawn, [[1, '', ''], [1, '', '']])
  assert.deepEqual([at.top, at.errors, owes()], [1, 1, true])
  at.fail = null
  Object.assign(list, { vendor: 'Pennyfold' })
  await readAgain()
  assert.deepEqual([at.drawn.at(-1), owes()], [[1, 'Pennyfold', 'Pennyfold'], false])
})

test('project_budget: a side that could not be read stays and is read again', async () => {
  const { at, readAgain, openSide, owes, shown } = screen()
  await readAgain()
  let fails = false
  const side = { load: async () => { if (fails) throw new Error(fails); return {} }, draw: () => (at.side.push(1), { title: '' }) }
  await openSide(side)
  fails = 'error.storage'
  await readAgain()
  assert.deepEqual([shown() === side, at.side.length, owes()], [true, 2, true])
  fails = false
  await readAgain()
  assert.equal(owes(), false)
  fails = 'error.gone'
  await readAgain()
  assert.deepEqual([shown(), owes()], [null, false])
})

test('project_budget: what a tab is read with can be put back', () => {
  // What `load` fills itself is not chosen.
  const filled = ['LIST.rows', 'LIST.picked', 'B.draft']
  for (const [file, tabs] of [['report.js', ['report']], ['budget.js', ['budget']], ['lists.js', ['changes', 'orders', 'spends']]]) {
    const code = readFileSync(join(UI, file), 'utf8')
    for (const tab of tabs) {
      const own = code.split(`screen('${tab}', {`)[1]
      const asks = own.slice(own.search(/^ {2}(async )?load/m), own.search(/^ {2}draw/m))
      const load = asks.includes('spendRange()') ? asks + code.match(/^function spendRange[\s\S]*?^}/m)[0] : asks
      const read = new Set([...load.matchAll(/\b(?:s\.ui|LIST|B|R)\.\w+/g)].map((m) => m[0].replace(/^s\.ui/, 'S.ui')))
      const back = [...(own.match(/^ {2}choice: (.*)$/m)?.[1] ?? '').matchAll(/\[([\w.]+), \[([^\]]*)\]/g)].flatMap(([, of, keys]) => keys.match(/\w+/g).map((k) => `${of}.${k}`))
      assert.deepEqual([...read].filter((x) => !filled.includes(x) && !back.includes(x)), [], tab)
    }
  }
})
