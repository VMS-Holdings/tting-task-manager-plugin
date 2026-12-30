// The code of a plugin's server: do its tests pass, does the compiler's own reviewer (clippy) find anything, and what a person reading
// it would want to know first. Everything is built in one folder, so what the plugins have in common is built once.
import { existsSync, readFileSync } from 'node:fs'
import { join } from 'node:path'
import { spawn } from 'node:child_process'
import { ROOT, walk } from '../lib.mjs'
import { withCargo } from './stage.mjs'

function cargo(args, dir) {
  return new Promise((resolve, reject) => {
    const p = spawn('cargo', args, { cwd: dir, env: { ...withCargo(), CARGO_TARGET_DIR: join(ROOT, 'target') } })
    let out = '', err = ''
    p.stdout.on('data', (d) => { out += d })
    p.stderr.on('data', (d) => { err += d })
    p.on('error', reject)
    p.on('close', (code) => resolve({ code, out, err }))
  })
}

/** What clippy says, once for each place: `{ lint, file, line, text }`. */
export function lints(out) {
  const all = new Map()
  for (const l of out.split('\n')) {
    let m
    try { m = JSON.parse(l) } catch { continue }
    if (m.reason !== 'compiler-message' || !m.message.code || !['warning', 'error'].includes(m.message.level)) continue
    const at = m.message.spans.find((s) => s.is_primary)
    const file = at?.file_name.replaceAll('\\', '/')
    // The kit is looked at with its own tests.
    if (!file || file.startsWith('..') || file.startsWith('/')) continue
    all.set(`${m.message.code.code} ${file}:${at.line_start}`, { lint: m.message.code.code.replace('clippy::', ''), file, line: at.line_start, text: m.message.message })
  }
  return [...all.values()]
}

/** `{ findings, measured }` for the server in `dir`. Without Rust there is nothing to say. */
export async function codeFindings(dir) {
  if (!existsSync(join(dir, 'Cargo.toml'))) return { findings: [], measured: null }
  const findings = []
  const tests = await cargo(['test', '--quiet', '--locked'], dir)
  const passed = [...tests.out.matchAll(/test result: \w+\. (\d+) passed; (\d+) failed/g)].reduce((n, m) => [n[0] + +m[1], n[1] + +m[2]], [0, 0])
  if (tests.code !== 0) {
    const failed = [...new Set([...tests.out.matchAll(/^ {4}([\w:]+)$/gm)].map((m) => m[1]))]
    for (const name of failed.length ? failed : [tests.err.trim().split('\n').filter((l) => /^error/.test(l))[0] ?? `cargo test exited with ${tests.code}`]) findings.push({ rule: 'test_fails', text: name })
  }
  const clippy = async (...what) => {
    const r = await cargo(['clippy', '--quiet', '--locked', ...what, '--message-format=json', '--', '-W', 'clippy::too_many_lines', '-W', 'clippy::unwrap_used'], dir)
    if (r.code !== 0 && /no such command|is not installed/.test(r.err)) throw new Error('clippy is missing: rustup component add clippy')
    return lints(r.out)
  }
  // Without the tests first: what is only fine in a test is told from what runs on somebody's computer.
  const own = await clippy()
  const only = (lint) => own.filter((l) => l.lint === lint)
  for (const l of await clippy('--all-targets')) if (!['too_many_lines', 'unwrap_used'].includes(l.lint)) findings.push({ rule: 'lint', file: l.file, line: l.line, text: `${l.lint}: ${l.text}` })
  const at = (l) => `${l.file}:${l.line}`
  return { findings, measured: {
    tests_passed: passed[0], tests_failed: passed[1],
    functions_over_100_lines: only('too_many_lines').map(at),
    unwrap_outside_tests: only('unwrap_used').slice(0, 30).map(at),
    ...sizes(dir),
  } }
}

/** The largest files, and SQL that is put together from text. Tests do not count, in their own file or at the end of another. */
function sizes(dir) {
  const files = walk(join(dir, 'src')).filter((f) => f.endsWith('.rs') && !/(^|\/)tests?(\.rs|\/)/.test(f)).map((f) => [`src/${f}`, readFileSync(join(dir, 'src', f), 'utf8').split(/^#\[cfg\(test\)\]\nmod \w+ \{/m)[0]])
  return {
    lines: files.reduce((n, [, t]) => n + t.split('\n').length, 0),
    largest_files: files.map(([f, t]) => [f, t.split('\n').length]).sort((a, b) => b[1] - a[1]).slice(0, 5).map(([f, n]) => `${f} ${n}`),
    sql_put_together: files.flatMap(([f, t]) => [...t.matchAll(/format!\(\s*"[^"]*\b(SELECT|INSERT|UPDATE|DELETE)\b[^"]*\{/g)].map((m) => `${f}:${t.slice(0, m.index).split('\n').length}`)).slice(0, 20),
  }
}
