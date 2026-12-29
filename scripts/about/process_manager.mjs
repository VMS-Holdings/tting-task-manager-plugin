import { join } from 'node:path'
import { DatabaseSync } from 'node:sqlite'
import { frameCover, take } from './shots.mjs'

const MB = 2 ** 20, GB = 2 ** 30, CORES = 8, MINUTE = 60_000
const HOME = '/Users/sora'
/** Made up: name, share of the whole CPU in percent, memory in MB, disk in KB a second, helpers. */
const APPS = [
  ['Tide Video', 34, 2900, 5200, ['Tide Video Export', 'Tide Video Preview']],
  ['Harbor Browser', 7.5, 1100, 160, ['Harbor Browser Tab', 'Harbor Browser Tab', 'Harbor Browser Tab', 'Harbor Browser Tab', 'Harbor Browser Tab', 'Harbor Browser Graphics', 'Harbor Browser Network']],
  ['Pebble Code', 3.2, 900, 90, ['Pebble Code Window', 'Pebble Code Search', 'Pebble Code Terminal']],
  ['Clover Mail', 0.6, 480, 20, ['Clover Mail Sync']],
  ['Lantern Music', 1.1, 310, 6, ['Lantern Music Player']],
  ['Paper Boat Notes', 0.3, 260, 0, ['Paper Boat Notes Window']],
  ['Acorn Backup', 2.4, 190, 1900, []],
  ['Kite Chat', 0.8, 520, 12, ['Kite Chat Window', 'Kite Chat Calls']],
]
const SYSTEM = [['launchd', 0.2, 24, '/sbin'], ['WindowServer', 2.1, 420, '/System/Library/CoreServices'], ['kernel_task', 1.4, 60, '/System/Library/Kernels'], ['mds', 0.4, 150, '/usr/libexec'], ['coreaudiod', 0.3, 40, '/usr/sbin'], ['bluetoothd', 0, 22, '/usr/sbin'], ['cfprefsd', 0, 14, '/usr/sbin'], ['distnoted', 0, 9, '/usr/sbin']]
const TOOLS = [['node', 1.6, 340, 40, `node server.js --port 3000`, 3000], ['postgres', 0.4, 210, 60, 'postgres -D data', 5432], ['zsh', 0, 8, 0, '-zsh', null]]

/** One made-up computer. What a process has used grows with the time, as on a real one. */
export function app() {
  const start = Date.now(), booted = Math.floor(start / 1000) - 3 * 86400 - 5 * 3600
  const items = []
  const add = (name, parent, dir, cpu, mem, disk, more = {}) => {
    const pid = items.length ? items.at(-1).pid + 37 + (items.length * 53) % 211 : 1
    const path = `${dir}/${name}`
    items.push({ pid, parent, started: booted + 60 + items.length * 97, name, path, cwd: HOME, cmd: path, user: 'sora', mine: true, guarded: false, use: cpu, size: mem, disk, turn: pid % 7, ...more })
    return pid
  }
  for (const [name, cpu, mem, dir] of SYSTEM) add(name, name === 'launchd' ? null : 1, dir, cpu, mem, 0, { user: 'root', mine: false, guarded: true, cwd: '/' })
  for (const [name, cpu, mem, disk, helpers] of APPS) {
    const dir = `/Applications/${name}.app/Contents`, part = helpers.length ? 0.3 : 1
    const up = add(name, 1, `${dir}/MacOS`, cpu * part, mem * part, disk * part)
    helpers.forEach((x, i) => { const w = 2 * (helpers.length - i) / (helpers.length * (helpers.length + 1)) * 0.7; add(x, up, `${dir}/Frameworks/${x}.app/Contents/MacOS`, cpu * w, mem * w, disk * w) })
  }
  for (const [name, cpu, mem, disk, cmd] of TOOLS) add(name, 1, '/opt/homebrew/bin', cpu, mem, disk, { cmd, cwd: `${HOME}/projects/paper-boat` })
  const slow = new Set(), find = (name) => items.find((p) => p.name === name)
  const grown = (rate, s, turn) => rate * (s + 0.9 * (1 - Math.cos(s / 3 + turn)))
  const machine = (s) => {
    const all = items.reduce((a, p) => a + p.use * (1 + 0.3 * Math.sin(s / 3 + p.turn)), 0)
    return {
      os: 'macOS 26.1', cpu_name: 'Apple M4', booted,
      cores: Array.from({ length: CORES }, (_, i) => Math.max(1, Math.min(100, all * [1.7, 1.5, 1.3, 1.1, 0.9, 0.7, 0.5, 0.3][i] + 6 * Math.sin(s / 2 + i * 2)))),
      mem_total: 16 * GB, mem_used: Math.round((2.6 + 0.08 * Math.sin(s / 9)) * GB + items.reduce((a, p) => a + p.size, 0) * MB), swap_total: 2 * GB, swap_used: 410 * MB,
      volumes: [{ name: 'Macintosh HD', mount: '/', total: 494e9, free: 121e9 }],
      disk_read: Math.round(grown(2.1 * MB, s, 1)), disk_written: Math.round(grown(5.4 * MB, s, 4)), net_in: Math.round(grown(1.3 * MB, s, 2)), net_out: Math.round(grown(0.3 * MB, s, 5)),
    }
  }
  let last = { at: 0 }
  const answers = {
    'process.list': () => {
      const at = Date.now()
      // Like the app: several screens that look at almost the same moment share one read.
      if (at - last.at < 900) return last
      const s = (at - start) / 1000 + 600
      return last = { at, machine: machine(s), items: items.map(({ use, size, disk, turn, ...p }) => ({ ...p, cpu_ms: Math.round(grown(use * CORES * 10, s, turn)), mem: Math.round(size * MB), read: Math.round(grown(disk * 300, s, turn)), written: Math.round(grown(disk * 724, s, turn)) })) }
    },
    'process.detail': ({ pid }) => ({ slow: slow.has(pid), slow_sticks: false }),
    'process.ports': () => ({
      items: [
        ...TOOLS.filter((x) => x[5]).flatMap((x) => [{ port: x[5], addr: '127.0.0.1', proto: 'tcp', pid: find(x[0]).pid, listening: true }]),
        { port: 5000, addr: '0.0.0.0', proto: 'tcp', pid: find('Lantern Music').pid, listening: true }, { port: 8021, addr: '0.0.0.0', proto: 'tcp', pid: find('Kite Chat').pid, listening: true },
        { port: 9229, addr: '127.0.0.1', proto: 'tcp', pid: find('Pebble Code').pid, listening: true }, { port: 5353, addr: '0.0.0.0', proto: 'udp', pid: find('Harbor Browser').pid, listening: true },
        { port: 51820, addr: '192.0.2.14', proto: 'tcp', pid: find('Clover Mail').pid, listening: false },
      ].sort((a, b) => a.port - b.port),
    }),
    'process.holders': () => ({ pids: [find('Tide Video').pid, find('Tide Video Export').pid] }),
    'process.end': ({ targets }) => ({ items: targets.map(({ pid }) => { const i = items.findIndex((p) => p.pid === pid), [p] = i < 0 ? [] : items.splice(i, 1); return { pid, name: p?.name ?? '', outcome: p ? 'ended' : 'gone' } }) }),
    'process.slow': ({ targets, on }) => { for (const { pid } of targets) on ? slow.add(pid) : slow.delete(pid); return { changed: targets.length } },
  }
  return (method, args = {}) => { if (!answers[method]) throw new Error(`not made up: ${method}`); return answers[method](args) }
}

/** Thirty days: busy in the daytime, a backup at night, a long export yesterday afternoon. */
export async function seed(p) {
  const db = new DatabaseSync(join(p.data, 'process_manager.sqlite'))
  const now = Math.floor(Date.now() / MINUTE)
  const noise = (i, n) => { const x = Math.sin(i * 12.9898 + n * 78.233) * 43758.5453; return x - Math.floor(x) }
  const sample = db.prepare('INSERT OR REPLACE INTO samples VALUES (?, ?, ?, ?, ?, ?, ?, ?)'), busy = db.prepare('INSERT OR REPLACE INTO busy VALUES (?, ?, ?, ?, ?)')
  const today = Math.floor((now + 540) / 1440)
  db.exec('BEGIN')
  APPS.forEach(([name], i) => db.prepare('INSERT OR IGNORE INTO apps VALUES (?, ?)').run(i + 1, name))
  for (let ago = 30 * 1440; ago > 0; ago -= ago > 1500 ? 5 : 1) {
    const at = now - ago, day = Math.floor((at + 540) / 1440), hour = ((at + 540) % 1440) / 60, slow = noise(Math.floor(at / 40), 3)
    if ((day + 3) % 7 > 4 && hour < 13) continue
    if (hour > 1.5 && hour < 8) continue
    const work = hour > 9 && hour < 19 ? 1 : 0.35, exporting = (today - day) % 6 === 1 && hour > 15 && hour < 17, backup = hour < 1
    const use = APPS.map(([name, cpu, mem, , kids], i) => [i + 1, name === 'Tide Video' ? (exporting ? 58 + 8 * noise(at, 1) : 1.2 * work) : name === 'Acorn Backup' ? (backup ? 21 : 0.4) : cpu * work * (0.4 + 1.3 * noise(Math.floor(at / 25), i)), mem * (0.7 + 0.3 * work) * MB, kids.length + 1])
    const cpu = Math.min(98, use.reduce((a, u) => a + u[1], 4 + 5 * slow) + 3 * noise(at, 9))
    sample.run(at, cpu, Math.round((5.5 + 3.2 * work + (exporting ? 2.4 : 0) + 0.8 * slow) * GB), 16 * GB, Math.round((0.2 + work * slow + (exporting ? 7 : 0)) * MB), Math.round((0.3 + 0.8 * work * slow + (exporting ? 13 : 0) + (backup ? 9 : 0)) * MB), Math.round((0.1 + 2.4 * work * noise(at, 5) * slow) * MB), Math.round((0.05 + 0.4 * work * slow + (backup ? 3 : 0)) * MB))
    for (const u of use) if (u[1] >= 0.2) busy.run(at, u[0], u[1], Math.round(u[2]), u[3])
  }
  db.exec('COMMIT')
  db.close()
}

const key = (f, k) => f.locator(`[data-k="${k}"]`)
const row = (f, name) => f.locator('.inner .tr').filter({ has: f.locator('.cut', { hasText: new RegExp(`^${name}$`) }) }).first()

export async function shoot(b, p, s, lang, out) {
  const open = (tab) => async (f) => { await key(f, `tab-${tab}`).click(); await f.locator('nav').hover() }
  const pick = async (f) => { await row(f, 'Tide Video').click(); await f.locator('.panel dl, .panel .nums').first().waitFor(); await f.locator('nav').hover() }
  // The little lines need some seconds to grow.
  const lived = (then, ms = 24_000) => async (f, page) => { await page.waitForTimeout(ms); await then?.(f, page) }
  await take(b, p.base, lang, out, [
    { name: 'apps', w: 1200, h: 750, go: lived(pick) },
    { name: 'list', w: 1000, h: 625, go: lived() },
    { name: 'performance', w: 1200, h: 750, go: lived(open('performance'), 178_000) },
    { name: 'history', w: 1200, h: 750, go: async (f) => { await open('history')(f); await f.locator('.then tbody tr').first().waitFor() } },
    { name: 'ports', w: 1200, h: 750, go: async (f) => { await open('ports')(f); await f.locator('tbody tr').first().waitFor() } },
    { name: 'good-end', w: 960, h: 600, go: lived(async (f) => { await pick(f); await key(f, 'end').click(); await f.locator('.pop').waitFor() }, 6000) },
    { name: 'good-files', w: 900, h: 562, go: async (f) => { await open('files')(f); await key(f, 'path').fill(`${HOME}/Movies/summer-trip.mov`); await key(f, 'path').press('Enter'); await f.locator('tbody tr').first().waitFor() } },
    { name: 'step-pick', w: 1000, h: 625, go: lived(pick, 12_000) },
    { name: 'step-end', w: 1000, h: 625, go: lived(async (f) => { await pick(f); await key(f, 'end').click(); await f.locator('.pop').waitFor() }, 12_000) },
    { name: 'step-past', w: 1000, h: 625, go: async (f) => { await open('history')(f); await f.locator('.segments button').nth(2).click(); await f.locator('.then tbody tr').first().waitFor() } },
  ])
  await frameCover(b, out, 'list', 1000)
}
