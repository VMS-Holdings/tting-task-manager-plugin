// `check` and `debt`: runs the rules of the contract on plugins and says what stops a change.
import { cpSync, existsSync, mkdirSync, mkdtempSync, readdirSync, rmSync, statSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join, resolve } from 'node:path'
import { ROOT, readJson } from '../lib.mjs'
import { attack, cutOff } from './attack.mjs'
import { codeFindings } from './code.mjs'
import { processFindings } from './contract.mjs'
import { judge, readDebt, writeDebt } from './debt.mjs'
import { evalNote } from './evalfile.mjs'
import { startPlugin } from './proc.mjs'
import { RULES, asked, count } from './rules.mjs'
import { findChrome, openChrome, screenFindings, widgetFindings } from './screen.mjs'
import { PLATFORM, buildServer, copyFiles, unpack } from './stage.mjs'
import { HARNESS, staticFindings } from './static.mjs'

const SHOWN = 12

/** The bundle of this computer's platform, in the file or folder given. */
function bundleFile(at, m) {
  const path = resolve(at)
  if (statSync(path).isFile()) return path
  const name = (p) => `${m.id}-${m.version}-${p}.tar.gz`
  for (const dir of [join(path, m.id), path]) {
    const file = existsSync(dir) && readdirSync(dir).find((f) => f === name(PLATFORM) || f === name('any'))
    if (file) return join(dir, file)
  }
  throw new Error(`${at} has no ${name(PLATFORM)}`)
}

/**
 * Runs the plugin itself on an empty storage in a folder that is removed afterwards. `filled`: a folder with a storage of made-up data to
 * start from instead, for a plugin that cannot load a sample by itself. It is copied. `attacked`: what somebody with bad intentions would
 * do is tried on it too.
 */
export async function runFindings(id, { dir = join(ROOT, 'plugins', id), bundle, chrome, screens, went, measured = {}, pictures, filled, attacked = false } = {}) {
  const at = mkdtempSync(join(tmpdir(), `harness-${id}-`))
  const [out, data] = [join(at, 'plugin'), join(at, 'data')]
  mkdirSync(out)
  if (filled) cpSync(resolve(filled), data, { recursive: true })
  else mkdirSync(data)
  let p
  try {
    if (bundle) unpack(bundleFile(bundle, readJson(join(dir, 'plugin.json'))), out)
    else { copyFiles(dir, out); await buildServer(dir, out, { locked: true }) }
    p = await startPlugin(out, data)
    const look = async (tabs, changes, title) => [
      ...await screenFindings(p, chrome, { tabs, changes, title, screens, went, look: true, measured, pictures }),
      ...await widgetFindings(p, chrome, { filled: tabs, changes, screens, pictures }),
    ]
    const r = await processFindings(p, chrome && p.manifest.ui ? look : null, !!filled)
    measured.start_ms = r.start
    if (!attacked || !r.answer) return r
    if (!p.ended) { p.kill(); await p.exit }
    return { ...r, findings: [...r.findings, ...(await attack(out, data, chrome)).findings] }
  } catch (e) {
    return { findings: [{ rule: 'no_start', text: e.message }], answer: null }
  } finally {
    if (p && !p.ended) { p.kill(); await p.exit }
    rmSync(at, { recursive: true, force: true, maxRetries: 5, retryDelay: 200 })
  }
}

const place = (f) => (f.file ? `${f.file}${f.line ? `:${f.line}` : ''} ` : '')

/** Prints one plugin. True when it stops the change. */
export function report(manifest, findings, seen, debt, log = console.log) {
  const { over, paid, owed, next } = judge(manifest, findings, seen, debt)
  const owes = Object.entries(owed).map(([r, n]) => `${r} ${n}`).join(', ')
  log(`[${over.length ? 'fail' : 'pass'}] ${manifest.id}${owes ? ` (debt: ${owes})` : ''}`)
  for (const { rule, allowed, findings: all } of over) {
    log(`  ${rule}${allowed ? `: ${all.length}, and harness/debt.json allows ${allowed}` : ''} → ${RULES[rule].fix.replace('<id>', manifest.id)}`)
    for (const f of all.slice(0, SHOWN)) log(`    - ${place(f)}${f.text}`)
    if (all.length > SHOWN) log(`    - and ${all.length - SHOWN} more`)
  }
  for (const { rule, from, to } of paid) log(`  ${rule}: ${from} → ${to}. Write it down: npm run harness -- debt ${manifest.id}`)
  if (next.length && manifest.harness) log(`[note] ${manifest.id}: "harness": ${HARNESS} also asks for ${next.join(', ')}`)
  if (over.length && !manifest.harness && !debt[manifest.id]) log(`  A plugin that started before the contract can be put on the list once: npm run harness -- debt ${manifest.id} --allow-more`)
  return over.length > 0
}

const manifestOf = (pluginsDir, id) => {
  const file = join(pluginsDir, id, 'plugin.json')
  if (!existsSync(file)) throw new Error(`plugins/${id}/plugin.json is not there`)
  return readJson(file)
}

/** The rules that need no build, for scripts/verify-plugin.mjs too. */
export function checkFiles(ids, { pluginsDir = join(ROOT, 'plugins'), debt = readDebt(), log } = {}) {
  let failed = 0
  for (const id of ids) {
    const m = manifestOf(pluginsDir, id)
    if (report(m, staticFindings(join(pluginsDir, id), m), ['files'], debt, log)) failed++
  }
  return failed
}

async function eachRun(ids, { bundle, screen = true, code = !bundle, filled }, then) {
  const bin = screen && findChrome()
  if (screen && !bin) console.log('No Chrome on this computer: the screens are not opened. Set CHROME to its program to open them.')
  if (!cutOff()) console.log('The network cannot be taken from a program on this computer: whether a secret comes out again is not tried.')
  const chrome = bin ? await openChrome(bin) : null
  try {
    for (const id of ids) {
      const m = manifestOf(join(ROOT, 'plugins'), id)
      const went = []
      const { findings, answer } = await runFindings(id, { bundle, chrome, went, filled, attacked: true })
      // Without an answer nothing was looked at beyond the start.
      const seen = answer ? ['files', 'process', ...(chrome && m.ui ? ['screen'] : [])] : ['files', 'process']
      if (code && answer) { findings.push(...(await codeFindings(join(ROOT, 'plugins', id))).findings); seen.push('code') }
      await then(m, [...staticFindings(join(ROOT, 'plugins', id), m), ...findings], seen, answer)
      if (went.length) console.log(`[places] ${id}: ${[...new Set(went)].join(', ')}`)
    }
  } finally { await chrome?.stop() }
}

/** `run` builds and opens it, `code` is only its tests and clippy, `bundle` runs what was packaged. */
export async function check(ids, { run, bundle, screen, code, data, debt = readDebt() } = {}) {
  let failed = 0
  if (run || bundle) await eachRun(ids, { bundle, screen, filled: data, ...(code === false && { code }) }, (m, findings, seen) => { if (report(m, findings, seen, debt)) failed++ })
  else if (code) {
    for (const id of ids) {
      const dir = join(ROOT, 'plugins', id), m = manifestOf(join(ROOT, 'plugins'), id)
      if (report(m, [...staticFindings(dir, m), ...(await codeFindings(dir)).findings], ['files', 'code'], debt)) failed++
    }
  } else failed = checkFiles(ids, { debt })
  for (const id of ids) { const note = evalNote(id); if (note) console.log(`[note] ${id}: ${note}`) }
  return failed ? 1 : 0
}

/** Writes the numbers of today. More than the list says goes in only with `allowMore`. */
export async function pay(ids, { allowMore, screen, code } = {}) {
  const debt = readDebt()
  let refused = 0
  await eachRun(ids, { screen, ...(code === false && { code }) }, (m, findings, seen, answer) => {
    if (m.harness) { delete debt[m.id]; console.log(`${m.id}: keeps the contract, no debt`); return }
    if (!answer) { refused++; console.log(`${m.id}: did not start, nothing written\n  ${findings.find((f) => f.rule === 'no_start').text}`); return }
    const { over } = judge(m, findings, seen, debt)
    if (over.length && !allowMore) { refused++; console.log(`${m.id}: more than the list says (${over.map((o) => `${o.rule} ${o.allowed} → ${o.findings.length}`).join(', ')}). Fix it, or add --allow-more and say why in the pull request`); return }
    const kept = Object.fromEntries(Object.entries(debt[m.id] ?? {}).filter(([r]) => RULES[r] && !seen.includes(RULES[r].seen)))
    debt[m.id] = { ...kept, ...count(findings.filter((f) => asked(m.harness, f.rule))) }
    console.log(`${m.id}: ${Object.entries(debt[m.id]).map(([r, n]) => `${r} ${n}`).join(', ') || `nothing left: add "harness": 1 to its plugin.json, or ${HARNESS} when it keeps all of the contract`}`)
  })
  writeDebt(debt)
  return refused ? 1 : 0
}

