// Where the app is on this computer: its role skills are the measure of `eval`, and its Playwright films the page of a plugin.
import { spawnSync } from 'node:child_process'
import { existsSync } from 'node:fs'
import { dirname, join, resolve } from 'node:path'
import { ROOT } from '../lib.mjs'

/** The `apps` folder of each checkout that may be there: the one in TTM_APP, else those next to this repository, also from a worktree of it. */
export function checkouts() {
  if (process.env.TTM_APP) return [resolve(process.env.TTM_APP)]
  const common = spawnSync('git', ['rev-parse', '--path-format=absolute', '--git-common-dir'], { cwd: ROOT, encoding: 'utf8' }).stdout?.trim()
  return [...new Set([ROOT, common && dirname(common)].filter(Boolean).map(dirname))].flatMap((d) => ['tting-os', 'tting-task-manager'].map((n) => join(d, n, 'apps')))
}

function first(all, holds, what) {
  const found = all.find((d) => existsSync(join(d, holds)))
  if (!found) throw new Error(`${what} at ${all.join(' or ')}`)
  return found
}

/** The folder that holds `role-skills/`: the one given, or that of the app. */
export const skillsDir = (given) => first(given ? [resolve(given)] : checkouts().map((d) => join(d, 'skills')), 'role-skills', 'the role skills are missing: check out the app next to this repository, or give its apps/skills with --skills. They are not')
/** The checkout whose packages are installed. */
export const appDir = () => first(checkouts(), 'src/apps/desktop/node_modules', 'the app is needed to film: check it out next to this repository with its packages installed, or name its apps folder in TTM_APP. It is not')
