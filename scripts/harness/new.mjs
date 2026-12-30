// `new`: a plugin that builds and runs from the first minute, made from plugins/hello, and the list of what still stands from it.
import { cpSync, existsSync, readFileSync, readdirSync, writeFileSync } from 'node:fs'
import { extname, join } from 'node:path'
import { APPS, CATEGORIES, ID_RE, NOT_FOR_TASK_MANAGER, ROOT, languages, readJson, walk } from '../lib.mjs'
import { EXAMPLE, staticFindings } from './static.mjs'

const LEFT_BEHIND = /(^|\/)(target|EVAL\.json|\.DS_Store)$/

export const titleOf = (id) => id.split('_').map((w) => w[0].toUpperCase() + w.slice(1)).join(' ')

/** Cargo keeps the packages of its lock file in order. */
const sorted = (lock) => {
  const [head, ...packages] = lock.trimEnd().split('\n\n[[package]]\n')
  return `${head}\n\n${packages.sort((a, b) => (/name = "(.*)"/.exec(a)[1] < /name = "(.*)"/.exec(b)[1] ? -1 : 1)).map((p) => `[[package]]\n${p}`).join('\n\n')}\n`
}

/** What only the author can decide, so there is no default. */
export function appsOf(given) {
  const apps = [...new Set((given ?? '').split(',').map((s) => s.trim()).filter(Boolean))]
  if (apps.includes(APPS[0]) && apps.every((a) => APPS.includes(a))) return apps
  throw new Error(`say which app the plugin is for:
  --apps ${APPS[0]}                      It needs what only tting-os has: widgets, the desktop, windows and files.
                                       A service that is all widgets is one of these.
  --apps ${APPS.join(',')}   Its screen is useful on its own too, without a widget.
Every plugin is for tting-os. It is built and checked there in both cases.`)
}

export function makePlugin(id, { name = titleOf(id), apps, category = 'common', pluginsDir = join(ROOT, 'plugins'), aboutDir = join(ROOT, 'scripts/about') } = {}) {
  if (!ID_RE.test(id ?? '') || id === EXAMPLE) throw new Error(`the id must match ${ID_RE} and not be ${EXAMPLE}`)
  if (!CATEGORIES.includes(category)) throw new Error(`--category must be one of ${CATEGORIES.join(', ')}`)
  const chosen = appsOf(apps)
  const to = join(pluginsDir, id)
  if (existsSync(to)) throw new Error(`plugins/${id} is already there`)
  cpSync(join(ROOT, 'plugins', EXAMPLE), to, { recursive: true, filter: (f) => !LEFT_BEHIND.test(f) })

  const edit = (file, change) => {
    const before = readFileSync(join(to, file), 'utf8')
    const after = change(before)
    if (after === before) throw new Error(`${file}: the ${EXAMPLE} example has changed and nothing was renamed. Correct scripts/harness/new.mjs`)
    writeFileSync(join(to, file), after)
  }
  const renamed = (s) => s.replaceAll(EXAMPLE, id).replaceAll(`the ${titleOf(EXAMPLE)} plugin`, `the ${name} plugin`)
  const m = readJson(join(to, 'plugin.json'))
  m.settings = m.settings.filter((s) => s.key === 'model')
  m.apps = Object.fromEntries(chosen.map((a) => [a, m.apps[a]]))
  Object.assign(m, { id, version: '0.1.0', category, minAppVersion: m.apps[APPS[1]] ?? NOT_FOR_TASK_MANAGER, server: { ...m.server, bin: `bin/${id}` }, mcp: { ...m.mcp, name: id.replaceAll('_', '-') } })
  writeFileSync(join(to, 'plugin.json'), `${JSON.stringify(m, null, 2)}\n`)
  for (const file of ['Cargo.toml', 'Cargo.lock']) edit(file, (s) => s.replace(new RegExp(`name = "${EXAMPLE}"\nversion = ".*"`), `name = "${id}"\nversion = "0.1.0"`))
  writeFileSync(join(to, 'Cargo.lock'), sorted(readFileSync(join(to, 'Cargo.lock'), 'utf8')))
  edit('build.mjs', renamed)
  edit('ui/widget.js', (s) => s.replace(`key: '${EXAMPLE}'`, `key: '${id}'`))
  for (const file of walk(to).filter((f) => /^(src|skills)\//.test(f) && ['.rs', '.md'].includes(extname(f)))) writeFileSync(join(to, file), renamed(readFileSync(join(to, file), 'utf8')))
  writeFileSync(join(to, 'CHANGELOG.md'), '# Changelog\n\n## 0.1.0\n\n- First version.\n')

  // The name is written in every language. What only the author can say is left empty, and the i18n gate stops on it.
  for (const lang of languages().required) {
    const file = join(to, 'locales', `${lang}.json`)
    const texts = readJson(file)
    for (const key of Object.keys(texts.settings)) if (!key.startsWith('model')) delete texts.settings[key]
    writeFileSync(file, `${JSON.stringify({ ...texts, name, description: '', menu: name }, null, 2)}\n`)
  }
  for (const f of readdirSync(join(to, 'about')).filter((f) => f !== 'about.json')) writeFileSync(join(to, 'about', f), `${JSON.stringify(emptied(readJson(join(to, 'about', f))), null, 2)}\n`)
  cpSync(join(ROOT, 'scripts/about', `${EXAMPLE}.mjs`), join(aboutDir, `${id}.mjs`))
  return { dir: to, left: staticFindings(to, m).filter((f) => f.rule === 'example_left') }
}

const emptied = (o) => Object.fromEntries(Object.entries(o).map(([k, v]) => [k, v && typeof v === 'object' && !Array.isArray(v) ? emptied(v) : typeof v === 'string' ? '' : v]))

export function newPlugin(id, options) {
  const { left } = makePlugin(id, options)
  const files = [...new Set(left.map((f) => f.file))]
  console.log(`plugins/${id} is made. It builds and runs now, as the ${EXAMPLE} example under its own name.

See it in the app while you work:   npm run harness -- dev ${id}
Write in all seven languages:       locales/*.json "description", and about/*.json
Pictures and video of its page:     scripts/about/${id}.mjs, then npm run harness -- film ${id} (skill: plugin-short)
Still the example, to be replaced (CONTRIBUTING.md says with what):
${files.map((f) => `  ${f} (${left.filter((x) => x.file === f).length})`).join('\n')}

npm run harness -- check ${id} is quiet when nothing of the example is left.`)
  return 0
}
