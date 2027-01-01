// Two cards for the desktop: whose noon report of today is missing, and which ship arrives where next.
const ROW = 28
const LATE = { missing: 0, draft: 1, before: 2, sent: 3, got: 3 }
const ICON = { missing: '!', sent: '✓', got: '✓' }
let S = null
let which = 'noon'
let compact = false
const open = () => post({ kind: 'go', route: { screen: 'plugin', key: 'voyage_reports' } })
const day = (w, o) => new Intl.DateTimeFormat(lang, { month: 'short', day: 'numeric', timeZone: 'UTC', ...o }).format(new Date(`${w.local}:00Z`))
const clock = (w) => w.local.slice(5).replace('T', ' ')
const miles = (n) => `${new Intl.NumberFormat(lang).format(Number(n))} ${t('unit.nm')}`

const row = (cls, title, ...children) => h('button', { class: `row ${cls}`.trim(), type: 'button', title, onclick: open }, ...children)
const line = (text) => row('empty', text, text)
const big = (cls, title, ...children) => h('button', { class: `big ${cls}`.trim(), type: 'button', title, onclick: open }, ...children)
const sample = () => S.sample && h('small', {}, t('widget.sample'))

const VIEWS = {
  noon: {
    none: 'widget.no_sea',
    rows: () => [...S.noon].sort((a, b) => LATE[a.state] - LATE[b.state]),
    row: (x) => row(x.state, `${x.name} ${t(`widget.${x.state}`)}`, h('span', {}, x.name), h('b', {}, ICON[x.state] && h('i', { 'aria-hidden': 'true' }, ICON[x.state]), t(`widget.${x.state}`))),
    one: (rows) => {
      const n = rows.filter((x) => x.state === 'missing').length
      return n ? big('missing', rows.filter((x) => x.state === 'missing').map((x) => x.name).join(', '), t('widget.n_missing', { n }), sample()) : big('', '', t('widget.all_in'), sample())
    },
  },
  eta: {
    none: 'widget.no_eta',
    rows: () => S.eta,
    row: (x) => {
      const when = x.passed ? t('widget.passed') : clock(x.when)
      return row(x.passed ? 'missing' : '', [x.name, x.port, clock(x.when), x.to_go && miles(x.to_go)].filter(Boolean).join(' · '), h('span', {}, x.name, ' · ', h('strong', {}, x.port)), h('b', {}, when), x.to_go && !x.passed && h('em', {}, miles(x.to_go)))
    },
    one: ([x]) => big(x.passed ? 'missing' : '', `${x.name} ${clock(x.when)}`, h('span', {}, x.port), h('small', {}, x.passed ? t('widget.passed') : day(x.when)), sample()),
  },
}
function draw() {
  if (!S) return
  const view = VIEWS[which]
  if (!S.ships) return put('widget', line(t('widget.no_ship')))
  const rows = view.rows()
  if (!rows.length) return put('widget', line(t(view.none)), S.sample && line(t('widget.sample')))
  if (compact) return put('widget', view.one(rows))
  const room = Math.max(1, Math.floor(innerHeight / ROW))
  // The last line counts what does not fit and says that the ships are made up.
  const fits = rows.length + (S.sample ? 1 : 0) <= room ? rows.length : Math.max(1, room - 1)
  const last = [rows.length > fits && `+${rows.length - fits}`, S.sample && t('widget.sample')].filter(Boolean).join(' · ')
  put('widget', rows.slice(0, fits).map(view.row), last && room > 1 && line(last))
  // The port matters more than the miles.
  for (const el of document.querySelectorAll('.row em')) if (el.parentNode.firstChild.scrollWidth > el.parentNode.firstChild.clientWidth) el.remove()
}
const read = async () => { const s = await call('widget'); return () => { S = s; draw() } }
const look = (m) => {
  if (m.route?.widget in VIEWS) which = m.route.widget
  compact = m.route?.compact === true
  draw()
}
addEventListener('resize', draw)

// The app does not say what the person changes in the plugin's own window, and noon passes by itself.
let rev = null
let read_at = 0
async function follow() {
  if (document.hidden || !S) return
  const now = await call('rev').then((r) => r.rev, () => rev)
  if (now === rev && Date.now() - read_at < 60_000) return
  rev = now
  read_at = Date.now()
  refresh()
}
setInterval(follow, 5000)

start({
  init(m) { look(m); read().then((show) => show(), (e) => put('widget', line(errorText(e)))) },
  reload: read,
  route: look,
})
