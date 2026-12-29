import { mkdirSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { inquiries } from './inquiries.mjs'
import { until } from './rig.mjs'
import { at, frameCover, scrollTo, take } from './shots.mjs'

function metrics(s, object) {
  const c = s.columns
  const base = { calc: 'aggregate', object, grain: 'day', filters: [], derived: null, percentile: null, sla: null, target: null, time: null, description: '' }
  return {
    count: { ...base, agg: 'count', field: c.id, by: [c.channel, c.type, c.region], good_direction: 'down' },
    open: { ...base, agg: 'count', field: c.id, by: [c.type, c.channel], good_direction: 'down', filters: [{ field: c.status, op: 'ne', values: [s.done] }] },
    wait: { ...base, agg: 'avg', field: c.wait, by: [c.channel, c.region], good_direction: 'down' },
    slow: { ...base, agg: 'percentile', percentile: 95, field: c.wait, by: [c.type], good_direction: 'down' },
    fast: { ...base, agg: 'sla', field: null, by: [c.channel], good_direction: 'up', sla: { start: c.at, end: c.first, minutes: 30, goal: null } },
    score: { ...base, agg: 'avg', field: c.score, by: [c.type, c.channel], good_direction: 'up' },
  }
}

export async function seed(p, s) {
  const added = await p.call('data.add_source', { kind: 'csv_file', name: s.file, file_name: s.file, text: inquiries(s), header: true })
  const source = await until(async () => (await p.call('data.sources')).sources.find((x) => x.id === added.id && x.status !== 'syncing'), 'csv import')
  const draft = await p.call('data.draft_object', { source: added.id, table: source.tables[0].name })
  const object = await p.call('data.save_object', { object: { ...draft, name: s.object, key: s.columns.id, time: s.columns.at, status_column: s.columns.status } })
  const id = {}
  for (const [k, m] of Object.entries(metrics(s, object.id))) id[k] = (await p.call('data.save_metric', { metric: { ...m, ...s.metrics[k] } })).id
  mkdirSync(join(p.data, 'docs'), { recursive: true })
  for (const d of s.docs) {
    writeFileSync(join(p.data, 'docs', d.name), d.text)
    await p.call('docs.add_scope', { kind: 'file', path: `docs/${d.name}`, name: d.name })
  }
  await until(async () => (await p.call('docs.overview')).scopes.every((x) => x.status === 'ok'), 'document index')
  const rule = { grain: 'day', baseline: 14, method: 'stddev', direction: 'up', value: 2, op: 'gt', check: 'daily', time: '09:00', dest: { slack: false, task: true, project: '' } }
  const save = async (r) => (await p.call('alert.save_rule', { rule: { ...rule, ...r } })).id
  const rules = [
    await save({ kind: 'anomaly', name: s.rules.spike, metrics: [id.count], filters: [{ field: s.columns.type, op: 'in', values: [s.types[0]] }] }),
    await save({ kind: 'report', name: s.rules.weekly, check: 'weekly', weekday: 1, metrics: [id.count, id.score, id.fast] }),
    await save({ kind: 'threshold', name: s.rules.slow, value: 30, metrics: [id.wait] }),
  ]
  const alerts = []
  for (const r of rules) alerts.push((await p.call('alert.run_rule', { id: r })).alert)
  if (!alerts[0]) throw new Error('the spike rule raised no alert')
  const rec = await p.call('assist.recommend', { alert: alerts[0].id })
  const done = await until(async () => { const r = await p.call('assist.rec', { id: rec.id }); return r.status !== 'running' && r }, 'recommendations')
  if (!done.options?.length) throw new Error(`no recommendation: ${done.error}`)
  await p.call('docs.ask', { question: s.question })
}

/** How long a card refund takes: the sample documents answer it in every language, so its task shows a draft. */
const answerable = (s) => s.texts[2][1].slice(0, 30)

/** Conversations of the last minutes, so the to-do tab has rows: nobody has answered them yet. */
async function conversations(p, s) {
  const time = (min) => new Date(Date.now() + 9 * 36e5 - min * 6e4).toISOString().slice(0, 16).replace('T', ' ')
  const rows = s.texts.flatMap((list, i) => list.slice(0, 2).map((text, j) => [`C-${i}${j}`, time(4 + i * 9 + j * 5), text]))
  const text = [['id', 'at', 'text'], ...rows].map((r) => r.map((v) => `"${String(v).replaceAll('"', '""')}"`).join(',')).join('\n')
  await p.call('cx.save_types', { q_type: s.types, service_type: [], customer_type: [] })
  await p.call('cx.import_csv', { text, source: 'csv', map: { id: 'id', created_at: 'at', text: 'text' } })
  await p.call('cx.classify', { limit: 30 })
  await p.call('cx.run_tasks')
  await until(async () => {
    const row = (await p.call('cx.inbox', { state: 'reply' })).rows.find((r) => r.title.startsWith(answerable(s)))
    return row && (await p.call('cx.task', { ticket: row.ticket })).draft.text
  }, 'reply draft')
}

const TABS = ['todo', 'now', 'voc', 'agents', 'why', 'act', 'doc', 'data']

export async function shoot(b, p, s, lang, out) {
  const { m } = p
  await conversations(p, s)
  const tab = (f, k) => f.locator('.tabs .tab').nth(TABS.indexOf(k)).click()
  const part = (f, key) => f.locator('.toolbar .seg').first().getByRole('button', { name: m(`data.ui.tab_${key}`), exact: true }).click()
  const alert = async (f, page) => {
    await tab(f, 'act')
    await page.waitForTimeout(1500)
    await f.locator('.li, .item, [role=button], button').filter({ hasText: s.rules.spike }).first().click()
    await at(f, m('assist.ui.recs')).waitFor()
    await page.waitForTimeout(1200)
  }
  const recs = (f) => f.getByText(m('assist.ui.recs'), { exact: true }).last()
  const crop = (locate, dx, width, dy = dx) => async (f) => { const r = await locate(f).boundingBox(); return { x: r.x - dx, y: r.y - dy, width, height: width / 1.6 } }
  await take(b, p.base, lang, out, [
    { name: 'board', w: 1000, h: 625, go: async (f, page) => { await tab(f, 'now'); await page.waitForTimeout(1500); await scrollTo(at(f, m('board.ui.metrics')), 20) } },
    { name: 'todo', go: async (f, page) => { await tab(f, 'todo'); await f.locator('.pick.todo').filter({ hasText: answerable(s) }).click(); await page.waitForTimeout(1500) } },
    { name: 'now', go: async (f, page) => { await tab(f, 'now'); await page.waitForTimeout(1500) } },
    { name: 'why', go: async (f, page) => { await tab(f, 'why'); await page.waitForTimeout(1500); await f.getByText(m('board.ui.explaining')).waitFor({ state: 'detached', timeout: 60_000 }) } },
    { name: 'act', go: alert },
    { name: 'doc', go: async (f, page) => { await tab(f, 'doc'); await page.waitForTimeout(800); await at(f, s.question).click(); await page.waitForTimeout(700) } },
    { name: 'metrics', go: async (f, page) => { await tab(f, 'data'); await page.waitForTimeout(800); await part(f, 'metrics'); await page.waitForTimeout(900) } },
    { name: 'good-check', w: 900, h: 700, go: async (f, page) => { await tab(f, 'now'); await page.waitForTimeout(1500) }, clip: async (f) => { const r = await at(f, m('shell.to_check')).boundingBox(); return { x: 8, y: r.y - 16, width: 640, height: 400 } } },
    { name: 'good-why', w: 760, h: 1300, go: async (f, page) => { await tab(f, 'why'); await page.waitForTimeout(2500) }, clip: crop((f) => at(f, m('board.ui.drivers')), 16, 736) },
    { name: 'good-act', w: 960, h: 1300, go: alert, clip: crop(recs, 12, 628) },
    { name: 'step-file', w: 1100, h: 500, go: async (f, page) => { await tab(f, 'data'); await page.waitForTimeout(800); await part(f, 'sources'); await page.waitForTimeout(700); await f.locator('.bar .r button').last().click(); await page.waitForTimeout(700) }, clip: async () => ({ x: 300, y: 0, width: 800, height: 500 }) },
    { name: 'step-metrics', w: 1100, h: 500, go: async (f, page) => {
      await tab(f, 'data'); await page.waitForTimeout(800); await part(f, 'metrics'); await page.waitForTimeout(700)
      await at(f, m('data.ui.ai_metrics')).click()
      const boxes = f.locator('.li.top input')
      const again = f.getByRole('button', { name: m('data.ui.remake'), exact: true })
      for (let tries = 1; ; tries++) {
        await again.and(f.locator(':enabled')).waitFor({ timeout: 150_000 })
        if (await boxes.count()) break
        if (tries === 3) throw new Error('the model suggested no metrics')
        await again.click()
      }
      for (let i = 0; i < Math.min(3, await boxes.count()); i++) if (!(await boxes.nth(i).isChecked())) await boxes.nth(i).click()
    }, clip: async () => ({ x: 300, y: 0, width: 800, height: 500 }) },
    { name: 'step-task', w: 1000, h: 1300, go: alert, clip: crop(recs, 14, 712) },
  ])
  await frameCover(b, out, 'board')
}
