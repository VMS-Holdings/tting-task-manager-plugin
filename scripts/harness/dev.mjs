// `dev`: keeps a plugin attached to the app that is running, and rebuilds it as its files change. The app reads the folders in
// <home>/plugins/dev.json; each is a real copy laid out like the bundle, since the app's sandbox lets a plugin read nothing else.
import { existsSync, mkdirSync, readFileSync, renameSync, watch, writeFileSync } from 'node:fs'
import { homedir } from 'node:os'
import { join, resolve } from 'node:path'
import { ROOT, readJson } from '../lib.mjs'
import { buildServer, copyFiles } from './stage.mjs'
import { staticFindings } from './static.mjs'

const APP_PORT = 7990
const SETTLE_MS = 250
export const stageOf = (id) => join(ROOT, '.cache/dev', id)
export const homeOf = (given) => resolve(given ?? process.env.TTING_HOME ?? join(homedir(), '.tting-os'))
const listOf = (home) => join(home, 'plugins/dev.json')

function readList(home) {
  const file = listOf(home)
  if (!existsSync(file)) return { dirs: [] }
  let v
  try { v = readJson(file) } catch (e) { throw new Error(`${file}: ${e.message}`) }
  if (!Array.isArray(v?.dirs)) throw new Error(`${file} has no list "dirs"`)
  return v
}

/** Changes the list in one step, so that the app never reads half of it. Other folders in it stay. */
export function setAttached(home, { add = [], remove = [] }) {
  const now = readList(home)
  const dirs = [...now.dirs.filter((d) => !remove.includes(d) && !add.includes(d)), ...add]
  if (dirs.length === now.dirs.length && dirs.every((d, i) => d === now.dirs[i])) return
  mkdirSync(join(home, 'plugins'), { recursive: true })
  const next = `${listOf(home)}.${process.pid}.tmp`
  writeFileSync(next, `${JSON.stringify({ ...now, dirs }, null, 2)}\n`)
  renameSync(next, listOf(home))
}

/** The port in <home>/config.yml, under `ports:` as `app:`. */
export function portOf(home) {
  const set = process.env.TTING_OS_APP_PORT || process.env.TTING_TASK_MANAGER_APP_PORT
  if (set) return Number(set)
  const file = join(home, 'config.yml')
  const block = existsSync(file) ? /^ports:[ \t]*\r?\n((?:[ \t]+.*(?:\r?\n|$)|[ \t]*\r?\n)*)/m.exec(readFileSync(file, 'utf8'))?.[1] : null
  return Number(/^[ \t]+app:[ \t]*(\d+)/m.exec(block ?? '')?.[1] ?? APP_PORT)
}

const appRuns = (home) => fetch(`http://127.0.0.1:${portOf(home)}/api/v1/health`, { signal: AbortSignal.timeout(2000) }).then((r) => r.ok, () => false)
const time = () => new Date().toTimeString().slice(0, 8)
const FROM_SOURCE = /^(src\/|Cargo\.(toml|lock)$|build\.(mjs|rs)$|migrations\/|bin\/)/
/** Not part of what runs. */
const ASIDE = /^(target\/|about\/|EVAL\.json$|CHANGELOG\.md$)|(^|\/)(\.|#)|~$|\.(swp|tmp)$/

export async function dev(ids, { home: given, off, pluginsDir = join(ROOT, 'plugins') } = {}) {
  const home = homeOf(given)
  for (const id of ids) if (!existsSync(join(pluginsDir, id, 'plugin.json'))) throw new Error(`plugins/${id}/plugin.json is not there`)
  if (off) {
    const mine = ids.length ? ids.map(stageOf) : readList(home).dirs.filter((d) => d.startsWith(join(ROOT, '.cache/dev/')))
    setAttached(home, { remove: mine })
    console.log(`Detached: ${mine.length ? mine.join(', ') : 'nothing was attached'}`)
    return 0
  }
  if (!ids.length) throw new Error('name the plugins: npm run harness -- dev <id…>')
  if (!existsSync(home)) throw new Error(`${home} is not there: start tting-os once, or give the folder of the app with --home`)
  readList(home)

  const say = (id, text) => console.log(`${time()} ${id}: ${text}`)
  const attached = new Set()
  async function update(id, build) {
    const dir = join(pluginsDir, id)
    const out = stageOf(id)
    mkdirSync(out, { recursive: true })
    try {
      // The server goes last: when it fails to build, the app keeps the one before with its own files.
      const at = Date.now()
      if (build) await buildServer(dir, out)
      const changed = copyFiles(dir, out)
      say(id, build ? `built in ${((Date.now() - at) / 1000).toFixed(1)} s` : changed.length ? `copied ${changed.slice(0, 5).join(', ')}${changed.length > 5 ? ` and ${changed.length - 5} more` : ''}` : 'nothing to copy')
    } catch (e) { say(id, `${e.message}. ${attached.has(id) ? 'The app keeps the one before.' : 'It is attached once it builds.'}`); return }
    // A file that goes away or is half written while it is read brings the next round by itself.
    let found = []
    try { found = staticFindings(dir, readJson(join(dir, 'plugin.json'))) } catch (e) { say(id, `not checked this time: ${e.message}`) }
    if (found.length) say(id, `${found.length} things the contract asks for are missing: npm run harness -- check ${id}`)
    if (!attached.has(id)) { attached.add(id); setAttached(home, { add: [out] }); say(id, `attached in ${listOf(home)}`) }
  }

  // One build at a time; changes that come meanwhile are taken together afterwards.
  const waiting = new Map(ids.map((id) => [id, true]))
  let busy = null
  let timer
  const work = async () => {
    while (waiting.size) {
      const [id, build] = waiting.entries().next().value
      waiting.delete(id)
      await update(id, build)
    }
    busy = null
  }
  const start = () => { busy ??= work() }
  const note = (id, build) => {
    waiting.set(id, (waiting.get(id) ?? false) || build)
    clearTimeout(timer)
    timer = setTimeout(start, SETTLE_MS)
  }
  const watchers = ids.map((id) => watch(join(pluginsDir, id), { recursive: true }, (_, name) => {
    const f = String(name ?? 'src/').split('\\').join('/')
    if (!ASIDE.test(f)) note(id, FROM_SOURCE.test(f))
  }))
  const onKit = ids.filter((id) => { const f = join(pluginsDir, id, 'Cargo.toml'); return existsSync(f) && readFileSync(f, 'utf8').includes('kit/rust') })
  if (onKit.length) watchers.push(watch(join(ROOT, 'kit/rust/src'), { recursive: true }, () => { for (const id of onKit) note(id, true) }))

  const stopped = new Promise((r) => { for (const s of ['SIGINT', 'SIGTERM', 'SIGHUP']) process.on(s, r) })
  start()
  await Promise.race([busy, stopped])
  console.log(await appRuns(home) ? 'The app is running: it shows the plugin in a few seconds.' : `The app is not running on port ${portOf(home)}: it attaches the plugin when it starts.`)
  console.log('Watching the files. Ctrl+C detaches and ends.')
  await stopped
  for (const w of watchers) w.close()
  clearTimeout(timer)
  setAttached(home, { remove: ids.map(stageOf) })
  console.log('Detached.')
  return 0
}
