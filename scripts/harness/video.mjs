// `film`: the short video of a plugin's page, made by scripts/about/make.mjs as the plugin-short skill says, and laid out as pictures:
// a sheet for each language for the person, and a few for the judge of `eval`.
import { spawnSync } from 'node:child_process'
import { existsSync, mkdtempSync, readFileSync, readdirSync, rmSync, statSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { aboutOf } from '../about/about.mjs'
import { ROOT, languages, readJson, walk } from '../lib.mjs'
import { appDir } from './app.mjs'

/** A longer one has too many steps. */
export const LONGEST_S = 25
/** The languages whose whole video the judge sees. Of the others it sees the first picture. */
const WHOLE = ['ko', 'en']
/** Seconds in one picture for the judge, one image each. More of them and the letters are too small to read. */
const ROWS = 2, COLS = 6

const at = (dist, id) => join(dist, id)
const fileOf = (dist, id, lang) => join(at(dist, id), `${id}-short-${lang}.mp4`)
export const DIST = join(ROOT, 'dist/about')

function run(cmd, args) {
  const r = spawnSync(cmd, args, { encoding: 'utf8' })
  if (r.error?.code === 'ENOENT') throw new Error(`${cmd} is not installed: brew install ffmpeg`)
  if (r.status !== 0) throw new Error(`${cmd}: ${r.stderr.trim().slice(-300)}`)
  return r.stdout
}
const seconds = (file) => Number(run('ffprobe', ['-v', 'error', '-show_entries', 'format=duration', '-of', 'csv=p=0', file]))

/** Films the page of a plugin as it is now, and writes a sheet of each video to look at. */
export function film(id, { lang, keep, pluginsDir = join(ROOT, 'plugins') } = {}) {
  const about = join(pluginsDir, id, 'about/about.json')
  const page = existsSync(about) ? readJson(about) : null
  if (!page?.steps?.length || !page.short?.title) throw new Error(`plugins/${id}/about/about.json needs "steps" and "short": { "title": "$t:short.title" }: the video is made from them`)
  if (!existsSync(join(ROOT, 'scripts/about', `${id}.mjs`))) throw new Error(`scripts/about/${id}.mjs is not there: it loads the sample data and does the steps on the screen, as scripts/about/hello.mjs does`)
  const env = { ...process.env, TTM_APP: appDir() }
  const made = spawnSync(process.execPath, [join(ROOT, 'scripts/about/make.mjs'), id, '--local', '--only', 'video', ...(keep ? ['--keep'] : []), ...(lang ? ['--lang', lang] : [])], { cwd: ROOT, env, stdio: 'inherit' })
  if (made.status !== 0) return 1
  for (const l of lang ? lang.split(',') : languages().required) {
    const file = fileOf(DIST, id, l), sheet = join(at(DIST, id), `look-${l}.png`), long = seconds(file)
    run('ffmpeg', ['-v', 'error', '-y', '-i', file, '-vf', `fps=1,scale=300:-2,tile=${COLS}x${Math.ceil(Math.max(1, Math.round(long)) / COLS)}`, '-frames:v', '1', sheet])
    console.log(`${sheet}${long > LONGEST_S ? `  ${long.toFixed(1)} s is too long: leave out a step` : ''}`)
  }
  console.log('Look at every sheet: "Look at it" in .claude/skills/plugin-short/SKILL.md says for what. Then `eval` looks at the videos too.')
  return 0
}

/** Whether something of the plugin that the video shows was changed after it was made. */
export function outOfDate(id, { dist = DIST, pluginsDir = join(ROOT, 'plugins') } = {}) {
  const dir = join(pluginsDir, id)
  const made = languages().required.map((l) => fileOf(dist, id, l)).filter(existsSync).map((f) => statSync(f).mtimeMs)
  return made.length > 0 && ['ui', 'about', 'locales'].some((d) => walk(join(dir, d)).some((f) => statSync(join(dir, d, f)).mtimeMs > Math.min(...made)))
}

/** What the judge sees of the videos, as evidence of `evaluate.mjs`: a picture for each second, and how each language begins. Nothing without a video. */
export function videoPictures(id, { dist = DIST, pluginsDir = join(ROOT, 'plugins') } = {}) {
  const langs = languages().required.filter((l) => existsSync(fileOf(dist, id, l)))
  if (!langs.length) return []
  const tmp = mkdtempSync(join(tmpdir(), 'harness-video-'))
  const png = (f) => readFileSync(join(tmp, f)).toString('base64')
  try {
    const out = []
    for (const l of WHOLE.filter((x) => langs.includes(x))) {
      const long = seconds(fileOf(dist, id, l))
      run('ffmpeg', ['-v', 'error', '-y', '-i', fileOf(dist, id, l), '-vf', `fps=1,scale=300:-2,tile=${COLS}x${ROWS}`, join(tmp, `${l}-%d.png`)])
      const page = aboutOf(id, l, pluginsDir)
      const lines = [page.short?.title, ...page.steps.map((s) => s.title)].join('\n')
      const sheets = readdirSync(tmp).filter((f) => f.startsWith(`${l}-`)).sort()
      sheets.forEach((f, i) => out.push([`video ${l}, from second ${i * ROWS * COLS}`, `${lines}\n(one picture for each second, ${long.toFixed(1)} seconds in all)`, png(f), true]))
    }
    const begins = langs.flatMap((l) => ['-ss', '1', '-i', fileOf(dist, id, l)])
    const small = langs.map((_, i) => `[${i}:v]scale=300:-2[v${i}]`).join(';')
    const beside = langs.length > 1 ? `${small};${langs.map((_, i) => `[v${i}]`).join('')}hstack=inputs=${langs.length}` : 'scale=300:-2'
    run('ffmpeg', ['-v', 'error', '-y', ...begins, '-filter_complex', beside, '-frames:v', '1', join(tmp, 'begins.png')])
    out.push([`first picture of the video in ${langs.join(', ')}`, langs.map((l) => aboutOf(id, l, pluginsDir).short?.title).join('\n'), png('begins.png'), true])
    return out
  } finally { rmSync(tmp, { recursive: true, force: true }) }
}
