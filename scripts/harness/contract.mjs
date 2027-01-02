// What only a running plugin shows: the answers of its process to the app, against HARNESS.md, "The contract".
import { cpSync, mkdtempSync, readFileSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { extname, join } from 'node:path'
import { walk } from '../lib.mjs'
import { mcpTools, quickest, startPlugin, tablesOf } from './proc.mjs'
import { calledMethods } from './source.mjs'

const MAX_TOOLS = 100
/** Every plugin starts with the app. What takes longer is done after the answer. */
export const SLOW_START_MS = 3000
/** A method named like this usually cannot be taken back, or leaves the computer. */
const RISKY = /(^|[._])(delete|remove|send|approve|publish|post|pay|submit|purge|clear|reset|wipe|erase)([._]|$)/
const LOADS_SAMPLE = /^(sample|samples|demo)[._](load|fill|add|start|on|put)$|^(load|fill|add)[._](sample|samples|demo)$/

const toolProblem = (t) => {
  if (typeof t?.name !== 'string' || !/^[a-z0-9_]{1,64}$/.test(t.name) || t.name.includes('__')) return 'its name must be lowercase letters, digits and single _, up to 64'
  if (typeof t.description !== 'string' || !t.description.trim()) return 'it has no description'
  if (t.inputSchema?.type !== 'object') return 'inputSchema.type must be "object"'
  if (t.ask != null && typeof t.ask !== 'boolean' && !Array.isArray(t.ask)) return '`ask` must be true, false or a list of actions'
  return null
}

/** What the screen calls by a written name, over all of `ui/`. */
export function screenCalls(dir) {
  const out = new Set()
  for (const f of walk(join(dir, 'ui'))) {
    const src = readFileSync(join(dir, 'ui', f), 'utf8')
    const parts = extname(f) === '.js' ? [src] : /\.html?$/.test(f) ? [...src.matchAll(/<script[^>]*>([\s\S]*?)<\/script>/gi)].map((m) => m[1]) : []
    for (const p of parts) for (const m of calledMethods(p)) out.add(m)
  }
  return [...out]
}

/**
 * Every table the plugin made against `data` of the answer: { "<table>": { reads: [tools], changes: [tools], why? } }.
 * `tables` is null when nobody could look into the storage.
 */
export function dataFindings(answer, manifest, tables) {
  const out = []
  const add = (rule, text) => out.push({ rule, text })
  const tools = new Map((Array.isArray(answer?.tools) ? answer.tools : []).map((t) => [t?.name, t?.annotations?.readOnlyHint === true]))
  const data = answer?.data && typeof answer.data === 'object' ? answer.data : {}
  for (const table of tables ?? []) if (!data[table]) add('unreached', `the table "${table}" is not in \`data\`: nobody can tell how the assistant reads and changes it`)
  for (const [table, d] of Object.entries(data)) {
    if (tables && !tables.includes(table)) { add('unreached', `\`data\` names "${table}", which is no table of the storage`); continue }
    const why = typeof d?.why === 'string' && d.why.trim()
    for (const [kind, reads] of [['reads', true], ['changes', false]]) {
      const named = Array.isArray(d?.[kind]) ? d[kind] : []
      if (!named.length && !why) add('unreached', `no tool ${kind} "${table}", and \`why\` gives no reason`)
      for (const t of named) {
        if (!tools.has(t)) add('unreached', `"${table}": there is no tool "${t}"`)
        else if (tools.get(t) !== reads) add('unreached', `"${table}": the tool "${t}" ${reads ? 'can change things, and is named under `reads`' : 'only reads, and is named under `changes`'}`)
      }
    }
  }
  for (const { method } of manifest.provides ?? []) {
    if (!tools.has(method)) add('not_a_tool', `provides "${method}", which is no tool of the plugin`)
    else if (!tools.get(method)) add('not_a_tool', `provides "${method}", which can change things`)
    else if (!(answer.methods ?? []).includes(method)) add('not_a_tool', `provides "${method}", and \`methods\` does not name it: the app refuses the call`)
  }
  return out
}

/** Judges the answer to `activate`. */
export function answerFindings(answer, manifest, called = []) {
  const out = []
  const add = (rule, text) => out.push({ rule, text })
  const list = (v) => (Array.isArray(v) ? v : [])
  const methods = list(answer?.methods)
  const tools = list(answer?.tools)
  const given = new Set((manifest.provides ?? []).map((p) => p.method))
  const leftOut = answer?.left_out && typeof answer.left_out === 'object' ? answer.left_out : {}
  const covers = new Map()
  for (const t of tools) for (const m of list(t?.covers)) covers.set(m, [...(covers.get(m) ?? []), t.name])

  if (!tools.length) add('no_tools', 'activate gives no tools: the assistant can do nothing here')
  if (tools.length > MAX_TOOLS) add('bad_tool', `${tools.length} tools: the app leaves out what comes after ${MAX_TOOLS}`)
  const names = new Set()
  for (const t of tools) {
    const why = toolProblem(t) ?? (names.has(t.name) ? 'the name is used twice' : null)
    if (why) add('bad_tool', `tool "${t?.name}": ${why}`)
    names.add(t?.name)
  }
  if (!Array.isArray(answer?.asks)) add('no_asks', 'activate gives no `asks`: the app has to guess what a person must allow')
  for (const m of methods) {
    if (given.has(m) || covers.has(m)) continue
    if (typeof leftOut[m] === 'string' && leftOut[m].trim()) continue
    add('uncovered', `no tool covers "${m}" and left_out gives no reason`)
  }
  for (const [where, all] of [['covers', [...covers.keys()]], ['left_out', Object.keys(leftOut)], ['asks', list(answer?.asks)]]) {
    for (const m of all) if (!methods.includes(m)) add('stray', `${where} names "${m}", which is not in methods`)
  }
  if (Array.isArray(answer?.asks)) {
    for (const m of methods) if (RISKY.test(m) && !given.has(m) && !answer.asks.includes(m) && !covers.has(m)) add('unasked', `"${m}" is in left_out and not in asks: the assistant could press it without asking`)
  }
  // A screen may put a prefix of its own before the name.
  for (const m of called) if (!methods.some((x) => x === m || x.endsWith(`.${m}`))) add('undeclared_call', `the screen calls "${m}", which activate does not name: the app refuses it`)
  return out
}

const fails = (promise) => promise.then(() => false, (e) => (/no answer|process/.test(e.message) ? e.message : true))

/** The same plugin once more, beside the one that runs, on a copy of its storage: how long its `activate` takes. */
async function startAgain({ dir, data }) {
  const at = mkdtempSync(join(tmpdir(), 'harness-start-'))
  cpSync(data, at, { recursive: true })
  const p = await startPlugin(dir, at)
  try {
    const from = performance.now()
    await p.activate()
    return performance.now() - from
  } finally {
    p.kill()
    await p.exit
    rmSync(at, { recursive: true, force: true, maxRetries: 5, retryDelay: 200 })
  }
}

/** Starts, asks and stops. `look(tabs, changes, title)` opens the screen, once with an empty storage and once with the sample, when there is a browser. `filled`: the storage has data already. */
export async function processFindings(p, look, filled = false) {
  const out = []
  const add = (rule, text) => out.push({ rule, text })
  let answer
  const from = performance.now()
  try { answer = await p.activate() } catch (e) {
    add('no_start', `activate: ${e.message}${p.stderr ? `\n${p.stderr.trim().split('\n').slice(-3).join('\n')}` : ''}`)
    p.kill()
    return { findings: out, answer: null }
  }
  const start = await quickest(performance.now() - from, SLOW_START_MS, () => startAgain(p).catch(() => Infinity))
  if (start > SLOW_START_MS) add('slow_start', `activate takes ${(start / 1000).toFixed(1)} s`)
  out.push(...answerFindings(answer, p.manifest, screenCalls(p.dir)))
  out.push(...dataFindings(answer, p.manifest, await tablesOf(p)))
  if (p.manifest.mcp) {
    try {
      const tools = await mcpTools(p)
      const asking = new Map((answer.tools ?? []).filter((t) => t.ask).map((t) => [t.name, t.ask]))
      for (const t of tools) {
        const ask = asking.get(t.name)
        const open = ask === true ? [''] : (t.inputSchema?.properties?.action?.enum ?? []).filter((a) => ask?.includes(a))
        if (open.length) add('mcp_asks', `the MCP server offers "${[t.name, ...open].filter(Boolean).join(' ')}", which needs a card nobody can show there`)
      }
    } catch (e) { add('mcp_down', `the MCP server: ${e.message}`) }
  }
  for (const [what, ask] of [
    ['a method that does not exist', () => p.call('harness.nothing')],
    ['a tool that does not exist', () => p.request('tool', { name: 'harness_nothing', args: {} })],
    ['a message that does not exist', () => p.request('harness.nothing', {})],
  ]) {
    const r = await fails(ask())
    if (r !== true) add('takes_unknown', `${what}: ${r || 'answered as if it had worked'}`)
  }
  const seen = []
  const sample = filled ? null : (answer.methods ?? []).find((m) => LOADS_SAMPLE.test(m))
  const changes = !!p.manifest.harness && (answer.tools ?? []).some((t) => t?.annotations?.readOnlyHint !== true)
  if (look && sample) seen.push(...await look(false, false, 'empty storage'))
  if (sample) { const r = await p.call(sample, {}, 60_000).then(() => null, (e) => e.message); if (r) add('sample_fails', `"${sample}": ${r}`) }
  if (look) seen.push(...await look(true, changes, sample || filled ? 'with data' : 'empty storage'))
  out.push(...new Map(seen.map((f) => [`${f.rule} ${f.key ?? f.text}`, f])).values())
  // With the sample in, what asks has something to work on.
  for (const t of (answer.tools ?? []).filter((t) => t?.ask)) {
    for (const action of Array.isArray(t.ask) ? t.ask : [null]) {
      const ran = await p.request('tool', { name: t.name, args: action ? { action } : {} }).then(() => true, () => false)
      if (ran) add('runs_unasked', `${t.name}${action ? ` ${action}` : ''} ran without the approval it asks for`)
    }
  }
  for (const [method, params] of [['lang_changed', { lang: 'ko' }], ['config_changed', { config: {} }]]) {
    const r = await p.request(method, params).then(() => null, (e) => e.message)
    if (r) add('deaf', `${method}: ${r}`)
  }
  p.request('dispose', {}, 5000).catch(() => {})
  const left = await Promise.race([p.exit.then(() => true), new Promise((r) => setTimeout(r, 5000, false))])
  if (!left) { add('stays', 'dispose: the process is still running after 5 s'); p.kill() }
  if (p.noise.length) add('noise', `stdout has text that is not a message of the protocol: ${p.noise[0]}`)
  return { findings: out, answer, start }
}

