// `drift`: how far the files every plugin has in common have moved away from the ones in kit/. `sync` puts the screen's ones back.
import { copyFileSync, existsSync, readFileSync } from 'node:fs'
import { join } from 'node:path'
import { ROOT, readJson } from '../lib.mjs'
import { KIT_CORE, KIT_PLACE } from './static.mjs'

/** The file in a plugin, and the one in the kit. */
const COMMON = [['ui/core.js', KIT_CORE], ...['rpc', 'host', 'text', 'mcp', 'db'].map((n) => [`src/${n}.rs`, join(ROOT, 'kit/rust/src', `${n}.rs`)])]

const lines = (text) => text.split('\n').map((l) => l.trim()).filter((l) => l && !/^[})\];,]+$/.test(l))
/** Share of the lines of `a` that `b` has too, 0 to 100. */
export function shared(a, b) {
  const left = new Map()
  for (const l of lines(b)) left.set(l, (left.get(l) ?? 0) + 1)
  const mine = lines(a)
  const same = mine.filter((l) => left.get(l) > 0 && left.set(l, left.get(l) - 1))
  return mine.length ? Math.floor((100 * same.length) / mine.length) : 100
}

/** Copies with the same text get the same letter, the most common one A. */
function letters(texts) {
  const n = new Map()
  for (const t of texts.filter((t) => t !== null)) n.set(t, (n.get(t) ?? 0) + 1)
  const order = [...n].sort((a, b) => b[1] - a[1]).map(([t]) => t)
  const letter = (i) => (i < 26 ? String.fromCharCode(65 + i) : `${letter(Math.floor(i / 26) - 1)}${String.fromCharCode(65 + (i % 26))}`)
  return { of: (t) => letter(order.indexOf(t)), kinds: order.length }
}

export function drift(ids, log = console.log) {
  const plugins = ids.map((id) => ({ id, m: readJson(join(ROOT, 'plugins', id, 'plugin.json')) }))
  const rows = plugins.map(({ id, m }) => [id, m.harness ? 'yes' : '–'])
  const last = ['own versions', '']
  const onKit = ids.map((id) => { const f = join(ROOT, 'plugins', id, 'Cargo.toml'); return existsSync(f) && /^plugin_kit\b/m.test(readFileSync(f, 'utf8')) })
  for (const [file, kit] of COMMON) {
    const texts = ids.map((id) => { const f = join(ROOT, 'plugins', id, file); return existsSync(f) ? readFileSync(f, 'utf8') : null })
    const canon = readFileSync(kit, 'utf8')
    const own = texts.map((t) => (t === canon ? null : t))
    const { of, kinds } = letters(own)
    texts.forEach((t, i) => rows[i].push(t === null ? (onKit[i] && kit.endsWith('.rs') ? 'kit' : '–') : t === canon ? 'same' : `${of(t)} ${shared(t, canon)}%`))
    last.push(String(kinds))
  }
  const table = [['plugin', 'harness', ...COMMON.map(([f]) => f)], ...rows, last]
  const width = table[0].map((_, i) => Math.max(...table.map((r) => r[i].length)))
  for (const r of table) log(r.map((c, i) => c.padEnd(width[i])).join('  ').trimEnd())
  log('\nkit: uses the one of the kit. –: has no such file. same: the text of the kit. A 40%: its own copy, where one letter is one text, with 40% of its lines in the kit.')
  return 0
}

/** `place.js` goes to every plugin whose page asks for it, `core.js` only to the ones that keep the contract: the others have their own. */
export function sync(ids, { pluginsDir = join(ROOT, 'plugins'), log = console.log } = {}) {
  let failed = 0
  for (const id of ids) {
    const dir = join(pluginsDir, id)
    const m = readJson(join(dir, 'plugin.json'))
    const files = m.ui ? [...(m.harness ? [['core.js', KIT_CORE]] : []), ...(readFileSync(join(dir, m.ui), 'utf8').includes('"place.js"') ? [['place.js', KIT_PLACE]] : [])] : []
    if (!files.length) { failed++; log(`${id}: left alone. Only a plugin with "harness": 1 and a screen uses kit/ui/core.js as it is, and its page has no place.js`); continue }
    for (const [name, from] of files) {
      const to = join(dir, 'ui', name)
      const same = existsSync(to) && readFileSync(to, 'utf8') === readFileSync(from, 'utf8')
      if (!same) copyFileSync(from, to)
      log(`${id}: ui/${name} ${same ? 'is the one of the kit' : 'copied from the kit'}`)
    }
  }
  return failed ? 1 : 0
}
