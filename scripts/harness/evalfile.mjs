// plugins/<id>/EVAL.json: the marks `npm run harness -- eval` gave a version. It stays in the repository and out of the bundle.
import { existsSync } from 'node:fs'
import { join } from 'node:path'
import { ROOT, readJson } from '../lib.mjs'

export const evalPath = (id) => join(ROOT, 'plugins', id, 'EVAL.json')

/** What to say about the marks of a plugin that keeps the contract, or null. It never stops a change. */
export function evalNote(id) {
  const m = readJson(join(ROOT, 'plugins', id, 'plugin.json'))
  if (!m.harness) return null
  if (!existsSync(evalPath(id))) return `not evaluated yet: npm run harness -- eval ${id}`
  const { version } = readJson(evalPath(id))
  return version === m.version ? null : `EVAL.json is of ${version}, plugin.json says ${m.version}: npm run harness -- eval ${id}`
}
