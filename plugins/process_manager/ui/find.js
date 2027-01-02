// From a port or a file to the process behind it.
const seeBtn = (r) => r.name ? btn(t('find.see'), () => reveal(r), 'small') : null
async function readPorts() {
  S.ports = (await call('ports.list')).rows
  if (S.tab === 'ports') redraw()
}
const placeOf = (addr) => ['0.0.0.0', '::'].includes(addr) ? t('ports.anyone') : /^(127\.|::1$)/.test(addr) ? t('ports.here') : addr
function viewPorts() {
  const f = S.portFilter, body = h('tbody'), none = h('p', { class: 'soft none' })
  const paint = () => {
    const q = f.q.trim().toLowerCase()
    const seen = new Set(), rows = (S.ports ?? []).filter((r) => (f.all || r.listening) && (!q || String(r.port).startsWith(q) || [r.name, r.app_name].some((x) => x?.toLowerCase().includes(q))))
      // One program often waits on the same port over IPv4 and IPv6.
      .filter((r) => { const k = [r.port, r.proto, r.pid, placeOf(r.addr)].join(); return !seen.has(k) && seen.add(k) })
    body.replaceChildren(...rows.slice(0, 500).map((r) => h('tr', { 'data-id': [r.proto, r.addr, r.port, r.pid].join() }, h('td', { class: 'port' }, h('b', {}, r.port), ' ', h('span', { class: 'soft' }, r.proto.toUpperCase())),
      h('td', {}, h('span', { class: 'cut' }, r.name ?? t('ports.unknown')), r.app_name && r.app_name !== r.name ? h('small', {}, r.app_name) : null), h('td', { class: 'soft' }, placeOf(r.addr)), h('td', { class: 'num soft' }, r.pid), h('td', { class: 'end' }, seeBtn(r)))))
    none.textContent = !S.ports ? t('common.loading') : rows.length ? '' : t('ports.none')
  }
  PAINT.add(paint)
  return h('div', { class: 'page' }, h('div', { class: 'line bar' }, segments(t('ports.show'), f.all, [[false, t('ports.listening')], [true, t('ports.all')]], (v) => { f.all = v; redraw() }),
    input('port-q', f.q, (v) => { f.q = v; paint() }, { type: 'search', class: 'search', placeholder: t('ports.search'), 'aria-label': t('ports.search') }), h('span', { class: 'grow' }), icoBtn('refresh', t('common.refresh'), () => guard(readPorts()))),
    h('table', { class: 'list' }, h('thead', {}, h('tr', {}, h('th', {}, t('ports.port')), h('th', {}, t('col.name')), h('th', {}, t('ports.from')), h('th', { class: 'num' }, 'PID'), h('th'))), body), none, h('p', { class: 'soft' }, t('ports.note')))
}

function viewFiles() {
  const f = S.file
  const find = async () => {
    if (!f.path.trim()) return
    f.busy = true
    f.told = ''
    redraw()
    try { Object.assign(f, { found: await call('files.users', { path: f.path }) }) } catch (e) { f.found = null; f.told = e }
    f.busy = false
    if (S.tab === 'files') redraw()
  }
  const rows = f.found?.rows
  return h('div', { class: 'page' }, h('h1', {}, t('files.title')), h('p', { class: 'soft' }, t('files.text')),
    h('form', { class: 'line', onsubmit: (e) => { e.preventDefault(); find() } }, input('path', f.path, (v) => { f.path = v }, { class: 'grow', placeholder: t('files.hint'), 'aria-label': t('files.path'), spellcheck: 'false' }), h('button', { class: 'btn primary', disabled: f.busy }, f.busy ? spin() : null, t('files.find'))),
    f.told ? h('p', { class: 'bad' }, failText(f.told)) : null,
    !rows ? null : !rows.length ? h('div', { class: 'empty' }, h('h2', {}, t('files.none')), h('p', {}, t('files.none_text')))
      : h('table', { class: 'list' }, h('tbody', {}, rows.map((r) => h('tr', { 'data-id': r.pid }, h('td', {}, h('span', { class: 'cut' }, r.name), h('small', { class: 'cut' }, r.path)), h('td', { class: 'num soft' }, r.pid), h('td', { class: 'end' }, seeBtn(r)))))))
}
