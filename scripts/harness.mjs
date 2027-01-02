#!/usr/bin/env node
// The way from an idea to a plugin people use, in commands. HARNESS.md says when to use which.
// Usage: npm run harness -- <command>
import { parseArgs } from 'node:util'
import { pluginIds } from './lib.mjs'

const HELP = `npm run harness -- <command>

  new <id> --apps tting-os[,tting-task-manager] [--name "Name"] [--category <category>]
      Makes plugins/<id> from plugins/hello and lists what is still the example. --apps says which app it is for.
  dev <id…> [--home <folder>]
      Builds, attaches to the app and rebuilds as the files change. Ctrl+C detaches. dev --off detaches what a killed run left.
  check [<id…> | --all] [--run] [--code] [--bundle <file or folder>] [--no-screen] [--no-code]
      Checks the files. With --run it also builds the plugin, runs it on an empty storage, opens and measures its screen, and runs
      its tests and clippy. --code is only the tests and clippy, --bundle runs a bundle of npm run package instead.
  eval <id> [--budget <dollars>] [--model <model>] [--skills <folder>] [--data <folder>] [--fresh] [--recount]
      Marks design, use, code, speed, words, the page and its video with the role skills of the app, from the files of the plugin and
      pictures of its screens, and writes plugins/<id>/EVAL.json. Needs claude. About 5 dollars, 10 at most by default.
      --data is a folder with a storage of made-up data, for a plugin that cannot load a sample by itself. check --run takes it too.
      --recount counts again after a person wrote "person" marks into the file. --fresh asks what was already answered.
  film <id> [--lang <language>] [--keep]
      Films the page of the plugin as it is now, in every language, and lays each video out as a sheet to look at. The first line, the
      steps and what to look for are in the plugin-short skill. eval looks at the videos afterwards. Needs the app next to this
      repository, and ffmpeg. --keep takes the sample data of the last time,
      with what the steps have saved in it.
  drift [<id…>]
      How far the files every plugin has in common have moved away from kit/.
  sync <id…>
      Copies kit/ui/core.js into the plugin, and kit/ui/place.js when its page has a <script src="place.js">.
  debt [<id…> | --all] [--allow-more] [--no-screen] [--no-code]
      Writes what is left to do for plugins from before the contract into harness/debt.json. Runs them like check --run.`

const OPTIONS = {
  all: { type: 'boolean' }, run: { type: 'boolean' }, bundle: { type: 'string' }, 'no-screen': { type: 'boolean' }, code: { type: 'boolean' }, 'no-code': { type: 'boolean' }, 'allow-more': { type: 'boolean' },
  apps: { type: 'string' }, name: { type: 'string' }, category: { type: 'string' }, home: { type: 'string' }, off: { type: 'boolean' }, lang: { type: 'string' }, keep: { type: 'boolean' },
  model: { type: 'string' }, data: { type: 'string' }, budget: { type: 'string' }, skills: { type: 'string' }, fresh: { type: 'boolean' }, recount: { type: 'boolean' }, help: { type: 'boolean', short: 'h' },
}

async function main() {
  const { values: v, positionals: [command, ...ids] } = parseArgs({ allowPositionals: true, options: OPTIONS })
  if (!command || v.help) { console.log(HELP); return command || v.help ? 0 : 2 }
  const known = pluginIds()
  if (!['new'].includes(command)) for (const id of ids) if (!known.includes(id)) throw new Error(`plugins/${id} is not there`)
  const some = () => { if (!ids.length && !v.all) throw new Error(`name the plugins, or --all: npm run harness -- ${command} <id…>`); return v.all ? known : ids }
  const one = () => { if (ids.length !== 1) throw new Error(`name one plugin: npm run harness -- ${command} <id>`); return ids[0] }
  switch (command) {
    case 'new': return (await import('./harness/new.mjs')).newPlugin(one(), { apps: v.apps, ...(v.name && { name: v.name }), ...(v.category && { category: v.category }) })
    case 'dev': return (await import('./harness/dev.mjs')).dev(ids, v)
    case 'check': return (await import('./harness/check.mjs')).check(some(), { run: v.run, bundle: v.bundle, screen: !v['no-screen'], code: v['no-code'] ? false : v.code, data: v.data })
    case 'eval': return (await import('./harness/evaluate.mjs')).evaluate(one(), v)
    case 'film': return (await import('./harness/video.mjs')).film(one(), v)
    case 'drift': return (await import('./harness/drift.mjs')).drift(ids.length ? ids : known)
    case 'sync': return (await import('./harness/drift.mjs')).sync(some())
    case 'debt': return (await import('./harness/check.mjs')).pay(some(), { allowMore: v['allow-more'], screen: !v['no-screen'], code: v['no-code'] ? false : undefined })
    default: throw new Error(`there is no command "${command}"\n\n${HELP}`)
  }
}

main().then((code) => process.exit(code), (e) => { console.error(e.message); process.exit(1) })
