// Reads a text into terms, duties or liftings: put it in, wait, then look over what was found beside the words it came from.
// Nothing is kept here: the chosen values go into a charter that is not saved yet, or into the form that is open.

// ---------- a value a person can put right ----------
const READ_PICKS = {
  span: [['day', 'unit.day'], ['month', 'unit.month']],
  per: [['day', 'unit.per_day'], ['month', 'unit.per_month']],
  comm: [['pct', 'unit.pct'], ['day', 'unit.per_day'], ['lump', 'unit.lump']],
  extra: [['lump', 'unit.lump'], ['per30', 'unit.per30'], ['average', 'unit.average'], ['month', 'unit.per_month']],
  freight: [['ton', 'unit.ton'], ['lump', 'unit.lump'], ['day', 'unit.per_day']],
  dem: [['day', 'unit.per_day'], ['hour', 'unit.per_hour']],
  state: [['ballast', 'report.ballast'], ['laden', 'report.laden']],
  port: [['delivery', 'f.delivery'], ['redelivery', 'f.redelivery']],
  buy: [['right', 'option.right'], ['duty', 'option.duty'], ['other', 'option.other']],
  yes: [[true, 'act.yes'], [false, 'act.no']],
  tol: ['MOLOO', 'MOLCO', 'MOO', 'MCO', 'LOO', 'LCO', 'NOOPT', 'MNMX', 'MNMXO', 'MNMXC'].map((x) => [x, `tol.${x}`]),
}
/** The cells of a term that has more than one: [cell, how it is written, its name, what stands before it]. */
const READ_CELLS = {
  laycan: [['from', 'stamp', 'report.from'], ['to', 'end', 'report.to', '~']],
  period: [['min', 'num', 'basis.min'], ['max', 'num', 'basis.max', '~'], ['max_unit', 'span', 'f.unit'], ['less', 'num', 'f.period_less', '−'], ['more', 'num', 'f.period_more', '+']],
  hire: [['rate', 'num', 'report.rate'], ['unit', 'per', 'f.unit', '/'], ['from', 'stamp', 'report.from', 'report.from']],
  comms: [['name', 'text', 'report.name'], ['rate', 'num', 'report.rate'], ['unit', 'comm', 'f.unit']],
  extras: [['name', 'text', 'report.name'], ['amount', 'num', 'report.amount'], ['unit', 'extra', 'f.unit', '/']],
  fuels: [['name', 'text', 'report.name'], ['del_est', 'num', 'report.del_qty', 'f.delivery'], ['del_price', 'num', 'report.del_price', '×'], ['red_est', 'num', 'report.red_qty', 'f.redelivery'], ['red_price', 'num', 'report.red_price', '×']],
  sea: [['speed', 'num', 'report.speed'], ['state', 'state', 'report.what']],
  notices: [['at', 'port', 'report.what'], ['days', 'int', 'report.days']],
  extensions: [['n', 'num', 'f.period'], ['unit', 'span', 'f.unit'], ['rate', 'num', 'report.rate'], ['rate_unit', 'per', 'f.unit', '/'], ['deadline', 'date', 'report.deadline', 'report.deadline']],
  purchases: [['what', 'buy', 'report.what'], ['price', 'num', 'report.price'], ['currency', 'text', 'f.currency'], ['deadline', 'date', 'report.deadline', 'report.deadline']],
  ports: [['port', 'text', 'report.port'], ['qty', 'num', 'report.qty'], ['rate', 'num', 'report.port_rate'], ['terms', 'text', 'report.terms']],
  freight: [['rate', 'num', 'report.rate'], ['unit', 'freight', 'f.unit', '/'], ['load', 'text', 'f.load_port'], ['dis', 'text', 'f.dis_port'], ['cargo', 'text', 'f.cargo']],
}
const READ_ONE = {
  cp_date: 'date', start: 'date', end: 'date', cycle: 'cycle', tol: 'tol', advance: 'yes', natural: 'yes', fuel_in_hire: 'yes', use_coa: 'yes',
  ...Object.fromEntries(['qty', 'tol_pct', 'min', 'max', 'firm', 'optional', 'per_lifting', 'invoice_pct', 'offhire_days', 'draft', 'min_invoice', 'stowage'].map((k) => [k, 'num'])),
}
const READ_TC = ['delivery', 'redelivery', 'period', 'cycle', 'natural', 'advance', 'offhire_days', 'hire', 'extras', 'fuels', 'fuel_in_hire', 'sea', 'stay', 'limits', 'follow', 'notices', 'extensions', 'purchases']
const READ_COA = ['start', 'end', 'firm', 'optional', 'per_lifting', 'cargoes', 'ship_types', 'noms']
const READ_BOTH = ['vessel', 'party', 'cp_date', 'form', 'place', 'currency', 'coordinator', 'area', 'ref', 'voyage', 'pay_terms', 'invoice_pct', 'note', 'laycan', 'comms']
const readFits = (kind, at) => {
  const top = at.split('/')[0]
  return READ_BOTH.includes(top) || (READ_TC.includes(top) ? kind === 'tc' : READ_COA.includes(top) ? kind === 'coa' : kind !== 'tc')
}
const readKey = (text) => (text && /^[a-z]+\./.test(text) ? t(text) : text)

/** The way the value at `at` is written: null when it has cells of its own. */
function readWay(at) {
  const parts = at.split('/')
  const last = parts.at(-1)
  if (parts.length === 1) return READ_CELLS[at] ? null : READ_ONE[at] ?? 'text'
  if (last === '+') return READ_CELLS[parts[0]] ? null : 'text'
  if (parts[0] === 'dem') return { per: 'dem', reversible: 'yes' }[last] ?? 'num'
  return READ_CELLS[parts[0]]?.find(([cell]) => cell === last)?.[1] ?? (['est', 'proj', 'act'].includes(last) ? 'stamp' : 'text')
}
/** One control. `set` gets the value for the server; what cannot be read stays in the field and is marked. */
function readControl(way, value, name, set, disabled) {
  if (way === 'cycle') {
    const all = [...new Set(['15', '30', String(value ?? '15'), 'month'])]
    return select(String(value ?? '15'), all.map((v) => [v, v === 'month' ? t('unit.per_month') : `${num(v)}${t('unit.days')}`]), set, { 'aria-label': name, disabled })
  }
  if (READ_PICKS[way]) {
    const all = READ_PICKS[way]
    const box = h('select', { 'aria-label': name, disabled, onchange: (e) => set(all[e.target.selectedIndex][0]) }, all.map(([v, key]) => h('option', { selected: v === value }, way === 'tol' ? `${v} · ${t(key)}` : t(key))))
    return box
  }
  const shown = way === 'num' || way === 'int' ? num(value) : value ?? ''
  const input = h('input', { value: shown, 'aria-label': name, title: name, disabled, class: way === 'num' || way === 'int' ? 'num' : '', oninput: () => {
    const v = { num: readNum, int: (s) => (/^\d{1,3}$/.test(s.trim()) ? Number(s) : s.trim() ? undefined : null), date: readDate, stamp: readStamp, end: (s) => readStamp(s, true), text: (s) => s.trim() }[way](input.value)
    if (v === undefined) input.setAttribute('aria-invalid', 'true')
    else input.removeAttribute('aria-invalid')
    set(v)
  } })
  return input
}
const READ_WRONG = { num: 'number', int: 'number', date: 'date', stamp: 'time', end: 'time' }
/** The controls of an item. They write into `x.value`, and `x.bad` holds the cells that cannot be read. */
function readEditor(x, touched) {
  const label = t(`f.${x.label}`)
  x.bad = new Map()
  /** What was read can be the wrong way round before anybody touches it. */
  const order = () => {
    const v = x.value
    const wrong = x.at === 'laycan' ? v.from && v.to && v.to < v.from && 'order' : x.at === 'period' && v.min && v.max && Number(v.max) < Number(v.min) && 'max_short'
    if (wrong) x.bad.set('order', wrong)
    else x.bad.delete('order')
  }
  order()
  const keep = (cell, way) => (v) => {
    if (v === undefined) x.bad.set(cell, READ_WRONG[way] ?? 'number')
    else {
      x.bad.delete(cell)
      if (cell === null) x.value = v
      else x.value = { ...x.value, [cell]: v, ...(cell === 'max_unit' ? { min_unit: v } : {}) }
    }
    order()
    touched()
  }
  const way = readWay(x.at)
  if (way) return h('div', { class: 'cells' }, readControl(way, x.value, label, keep(null, way), x.shut))
  const list = x.at.split('/')[0]
  const cells = READ_CELLS[list].filter(([cell], n) => n === 0 || (x.value[cell] != null && x.value[cell] !== ''))
  return h('div', { class: `cells of-${list}` }, cells.map(([cell, how, name, pre]) => [pre && h('span', { class: 'pre' }, readKey(pre)), readControl(how, x.value[cell], `${label} ${t(name)}`, keep(cell, how), x.shut)]),
    list === 'sea' && x.value.fuels?.length > 0 && h('span', { class: 'pre' }, x.value.fuels.map((f) => `${f.name} ${num(f.qty)}`).join(', ')))
}

// ---------- the source ----------
/** The text with the found words marked. The words of `now` are marked strongly, whatever else lies over them. */
function readMarked(text, items, now, onpick) {
  const spans = items.filter((x) => x.from).map((x) => ({ x, a: x.from[0], b: x.from[1] })).filter((s) => s.b > s.a)
  const cuts = [...new Set([0, text.length, ...spans.flatMap((s) => [s.a, s.b])])].filter((n) => n >= 0 && n <= text.length).sort((p, q) => p - q)
  const out = []
  for (let i = 0; i + 1 < cuts.length; i++) {
    const [a, b] = [cuts[i], cuts[i + 1]]
    const over = spans.filter((s) => s.a <= a && s.b >= b)
    const words = text.slice(a, b)
    if (!over.length) { out.push(words); continue }
    const mine = over.find((s) => s.x === now)
    out.push(h('mark', { class: mine ? 'on' : '', onclick: () => onpick((mine ?? over[0]).x) }, words))
  }
  return out
}

const READ_BIG = 20 * 1024 * 1024
/** The window that reads and how it takes a file the app was given. */
let READ_TAKE = null
/**
 * Without `id` the terms become a new charter. With it: `terms` are held against that charter and `onSet` gets what to put into its form,
 * `duties` are added at once, and `onLiftings` gets the rows of a plan. `side` is the one a person has already chosen.
 */
async function openRead({ id = null, what = 'terms', onSet = null, onLiftings = null, side = undefined, file = null } = {}) {
  const R = { text: '', first: '', sampled: null, file: null, turn: 0, out: null, items: [], now: null, kind: 'tc', side: 'in', attach: true, busy: false, asking: false, clock: null }
  const change = id != null && what === 'terms'
  const title = t(change ? 'read.title_change' : what === 'terms' ? 'read.title' : `read.title_${what}`)
  const note = h('p', { class: 'wrong', role: 'alert' })
  const drawn = h('div', { class: 'readroom' })
  const count = h('button', { type: 'button', class: 'badge due', hidden: true, id: 'read-check', onclick: () => nextCheck() })

  const leave = async () => {
    if (R.asking) return false
    const typed = R.file || (R.text.trim() && R.text !== R.first && R.text !== R.sampled) || R.items.length > 0
    if (!typed) return true
    R.asking = true
    const yes = await confirmAsk(t('read.leave'), t('read.leave_body'), t('act.discard'), true)
    R.asking = false
    return yes
  }
  const d = dialog({ title, width: 960, id: dialogs.length ? 'dlg-read' : 'dlg', head: [count], body: [drawn], leave: async () => { const yes = await leave(); if (yes) stop(); return yes } })
  READ_TAKE = { box: d.box, take }
  d.box.classList.add('reader')
  const heading = d.box.querySelector('h2')
  const alive = (mine) => mine === R.turn && d.box.isConnected
  /** What is still on its way is thrown away. */
  function stop() { R.turn++; clearInterval(R.clock); R.clock = null }
  const shut = async () => { stop(); await d.close(true) }

  // ---------- 1. put it in ----------
  function drawIn(focus = true) {
    heading.textContent = title
    count.hidden = true
    R.out = null
    R.items = []
    const area = h('textarea', { id: 'read-text', 'aria-label': t('read.text'), placeholder: t(change || what === 'terms' ? 'read.place' : `read.place_${what}`), spellcheck: 'false', maxlength: 400000, value: R.text, oninput: () => { R.text = area.value; note.textContent = ''; ready() } })
    const picker = h('input', { type: 'file', hidden: true, 'aria-label': t('read.pick'), accept: '.pdf,.docx,.txt,.eml,.md,.csv,.tsv,.png,.jpg,.jpeg,.webp,.gif', onchange: () => { take(picker.files[0]); picker.value = '' } })
    const sends = h('span', { class: 'sub' }, t(R.file ? 'read.sends_file' : 'read.sends'))
    const go = btn(t('read.go'), () => run(), 'main', { id: 'read-go' })
    const ready = () => { go.disabled = !R.file && !R.text.trim() }
    drawn.replaceChildren(h('div', { class: 'putin' },
      R.file
        ? h('div', { class: 'filecard' }, svg('doc', 24), h('div', { class: 'cut' }, h('b', { class: 'cut' }, R.file.name), h('span', { class: 'sub' }, readSize(R.file.size))), h('span', { class: 'gap' }), icoBtn('x', t('read.drop_file'), () => { R.file = null; drawIn() }))
        : area,
      h('div', { class: 'bar' }, h('button', { type: 'button', class: 'btn', id: 'read-pick', onclick: () => picker.click() }, svg('clip'), t('read.pick')), picker, h('span', { class: 'sub' }, t('read.kinds')), h('span', { class: 'gap' }),
        what === 'terms' && !change && !R.file && h('button', { type: 'button', class: 'link', id: 'read-sample', onclick: sample }, t('read.sample'))),
      note, h('div', { class: 'dropmark', 'aria-hidden': 'true' }, t('read.drop'))))
    d.foot.replaceChildren(sends, h('span', { class: 'gap' }), btn(t('act.cancel'), () => d.close()), go)
    ready()
    if (focus) (R.file ? go : area).focus()
  }
  async function sample() {
    try {
      const { text } = await call('read.sample')
      if (R.out || R.file || !d.box.isConnected) return
      R.text = R.sampled = text
      note.textContent = ''
      drawIn(false)
      byId('read-go').focus()
    } catch (e) { note.textContent = errorText(e) }
  }
  function take(file) {
    if (!file || R.out || R.clock) return
    if (file.size > READ_BIG) { note.textContent = t('error.file_big'); return }
    R.file = file
    note.textContent = ''
    drawIn()
  }
  let over = 0
  const mark = (on) => d.box.classList.toggle('dropping', on && !R.out && !R.clock)
  d.box.addEventListener('dragenter', (e) => { e.preventDefault(); over++; mark(true) })
  d.box.addEventListener('dragleave', () => { over = Math.max(0, over - 1); mark(over > 0) })
  d.box.addEventListener('dragover', (e) => e.preventDefault())
  d.box.addEventListener('drop', (e) => {
    const file = e.dataTransfer?.files?.[0]
    over = 0
    mark(false)
    if (!file) return
    e.preventDefault()
    take(file)
  })

  // ---------- 2. wait ----------
  async function run() {
    if (R.clock || (!R.file && !R.text.trim())) return
    const mine = ++R.turn
    const began = Date.now()
    const doing = h('b', { role: 'status' }, t(R.file ? 'read.sending' : `read.working_${change ? 'change' : what}`))
    const passed = h('span', { class: 'sub' }, t('read.seconds', { n: 0 }))
    R.clock = setInterval(() => { passed.textContent = t('read.seconds', { n: Math.floor((Date.now() - began) / 1000) }) }, 1000)
    count.hidden = true
    note.textContent = ''
    drawn.replaceChildren(h('div', { class: 'waiting' }, spin(), doing, passed))
    const halt = btn(t('act.stop'), () => { stop(); drawIn() }, '', { id: 'read-stop' })
    d.foot.replaceChildren(h('span', { class: 'gap' }), halt)
    halt.focus()
    try {
      let token
      if (R.file) {
        token = R.file.token ??= await sendFile(R.file)
        if (!alive(mine)) return
        doing.textContent = t(`read.working_${change ? 'change' : what}`)
      }
      const out = await call('read', { ...(token ? { token } : { text: R.text }), ...(id != null ? { id } : {}), what })
      if (!alive(mine)) return
      stop()
      R.out = out
      R.items = (out.items ?? []).map((x) => ({ ...x, on: x.on !== false && !x.locked, seen: false, bad: new Map() }))
      R.kind = out.kind
      R.side = out.side
      if (side && side !== R.side) turnSide(side)
      R.picture = out.picture && R.file?.type?.startsWith('image/') ? await readPicture(R.file) : null
      if (d.box.isConnected && R.out === out) drawOut()
    } catch (e) {
      if (!alive(mine)) return
      stop()
      drawIn()
      note.textContent = errorText(e)
    }
  }

  // ---------- 3. look it over ----------
  /** The counterparty is the other one of the two when the side changes. */
  function turnSide(to) {
    const mine = to === 'in' ? 'party_owner' : 'party_charterer'
    const parties = R.items.filter((x) => x.at === 'party')
    if (parties.some((x) => x.label === mine)) for (const x of parties) x.on = x.label === mine && x.check !== 'no_source'
    R.side = to
  }
  const usable = (x) => !x.locked && (id != null || what !== 'terms' || readFits(R.kind, x.at))
  const chosen = () => R.items.filter((x) => x.on && usable(x))
  const open = (x) => usable(x) && (x.bad.size > 0 || (x.check && !x.seen))
  function nextCheck() {
    const left = R.items.filter(open)
    const x = left[(left.indexOf(R.now) + 1) % left.length]
    if (x) { x.el.querySelector('input').focus(); pick(x) }
  }
  function pick(x, scroll = true) {
    if (R.now === x) return
    R.now?.el?.classList.remove('on')
    R.now = x
    x.el?.classList.add('on')
    if (scroll) x.el?.scrollIntoView({ block: 'nearest' })
    drawSource()
  }
  function drawSource() {
    const box = d.box.querySelector('.srctext')
    if (!box) return
    box.replaceChildren(...readMarked(R.out.text, R.items.filter((x) => usable(x)), R.now, (x) => { pick(x); x.el.querySelector('input:not(:disabled)')?.focus() }))
    const now = box.querySelector('mark.on')
    if (!now) return
    const pane = box.closest('.src')
    const [a, b] = [now.getBoundingClientRect(), pane.getBoundingClientRect()]
    if (a.top < b.top + 8 || a.bottom > b.bottom - 8) pane.scrollTop += a.top - b.top - pane.clientHeight / 3
  }
  let foot = () => {}
  function tell() {
    const n = R.items.filter(open).length
    count.hidden = n === 0
    count.textContent = t('read.to_check', { n })
    foot()
  }
  function row(x) {
    const free = usable(x)
    x.shut = !free
    const name = what === 'terms' ? t(`f.${x.label}`) : ''
    const touched = () => {
      x.seen = true
      if (!x.on) { x.on = true; box.checked = true }
      sayBad()
      tell()
    }
    const box = h('input', { type: 'checkbox', checked: x.on && free, disabled: !free, 'aria-label': what === 'terms' ? name : x.name ?? x.quote, onchange: () => { x.on = box.checked; x.seen = true; pick(x, false); tell() } })
    const bad = h('span', { class: 'wrong' })
    const sayBad = () => { bad.textContent = x.bad.size ? t(`bad.${[...x.bad.values()][0]}`) : '' }
    const why = x.locked ? h('span', { class: 'badge', title: t('error.locked') }, svg('lock', 13), t('error.locked')) : !free ? h('span', { class: 'badge' }, t('read.other_kind')) : x.check ? h('span', { class: 'badge due' }, t(`check.${x.check}`)) : null
    const middle = { terms: () => readEditor(x, touched), duties: () => dutyLine(x, touched), liftings: () => liftLine(x) }[what]()
    x.el = h('div', { class: `term is-${what}${free ? '' : ' shut'}`, 'data-id': x.key, onfocusin: () => pick(x, false) },
      h('label', { class: 'tick' }, box, what === 'terms' && h('span', {}, name)),
      h('div', { class: 'val' }, middle, bad,
        h('div', { class: 'proof' }, change && h('span', { class: 'was' }, x.was ? t('read.was', { v: x.was }) : t('read.was_none')), why, x.quote && x.quote !== x.value && h('button', { type: 'button', class: 'q', title: t('read.source'), onclick: () => pick(x, false) }, x.quote))))
    sayBad()
    return x.el
  }
  function dutyLine(x, touched) {
    const [icon, kind] = { notice: ['notice', t('due_kind.notice')], ext: ['option', t('option.ext')], buy: ['option', t('option.buy')], task: ['task', t('sub.tasks')] }[x.as] ?? ['task', '']
    const day = x.date ? dayText(x.date, true) : null
    const base = x.base !== 'none' && x.days != null ? t(`task.${x.base}`) : null
    // A notice counts back from its day; a task has the sign.
    const n = x.as === 'notice' ? -x.days : x.days
    const when = [base && (n === 0 ? t('read.on_day', { base }) : t(n < 0 ? 'read.before' : 'read.after', { base, n: Math.abs(n) })), day ?? t('read.no_date')].filter(Boolean).join(' · ')
    return h('div', { class: 'duty' }, h('span', { class: 'badge' }, svg(icon, 13), kind),
      x.as === 'task' ? h('input', { value: x.name, maxlength: 120, 'aria-label': t('report.name'), oninput: (e) => { x.name = e.target.value.trim(); if (x.name) x.bad.delete('name'); else x.bad.set('name', 'need_name'); touched() } }) : h('b', {}, x.name),
      h('span', { class: 'sub' }, when, x.as === 'notice' && ` · ${t(x.send ? 'report.send' : 'report.receive')}`))
  }
  function liftLine(x) {
    return h('div', { class: 'duty' }, h('b', { class: 'num' }, x.qty ? num(x.qty) : t('read.empty')), h('span', {}, x.from ? `${stamp(x.from)} ~ ${stamp(x.to)}` : t('read.no_date')),
      h('span', { class: 'sub' }, [[x.load, x.dis].filter(Boolean).join(' → '), x.vessel].filter(Boolean).join(' · ')))
  }

  function drawOut() {
    const { out } = R
    heading.textContent = t('read.check_title')
    R.now = null
    const notes = [
      out.by === 'rules' && what !== 'liftings' && h('div', { class: 'hint' }, h('span', {}, t('read.by_rules')), btn(t('read.again'), () => back(run), 'small')),
      out.cut && h('div', { class: 'hint' }, t('read.cut')),
      out.picture && h('div', { class: 'hint' }, t('read.picture')),
    ]
    const list = h('div', { class: 'termlist' })
    const drawList = () => {
      list.replaceChildren(...(R.items.length ? R.items.map(row) : [h('div', { class: 'blank' }, h('p', {}, t(change ? 'read.same' : what === 'terms' ? (out.text ? 'read.none' : 'read.none_picture') : `read.none_${what}`)))]))
      tell()
    }
    const kinds = what === 'terms' && !change && h('div', { class: 'kindline' },
      select(R.kind, ['tc', 'voyage', 'coa'].map((k) => [k, t(`kind.${k}`)]), (k) => { R.kind = k; drawOutAgain('read-kind') }, { id: 'read-kind', 'aria-label': t('make.kind') }),
      segment(R.side, newSides(R.kind).map(([v, name, about]) => [v, name, { title: about, id: `read-side-${v}` }]), (v) => { turnSide(v); drawOutAgain(`read-side-${v}`) }, t('make.side')))
    drawn.replaceChildren(h('div', { class: 'read' },
      h('div', { class: 'src', tabindex: 0, role: 'region', 'aria-label': t('read.source') }, R.picture ? h('img', { src: R.picture, alt: R.file.name }) : out.text ? h('div', { class: 'srctext' }) : h('div', { class: 'filecard' }, svg('doc', 24), h('b', { class: 'cut' }, R.file?.name))),
      h('div', { class: 'found', role: 'region', 'aria-label': t('read.found') }, kinds, notes, list, note)))
    note.textContent = ''
    const go = btn('', () => finish(), 'main', { id: 'read-make' })
    const attach = what === 'terms' && !change && out.text && h('label', { class: 'check' }, h('input', { type: 'checkbox', checked: R.attach, onchange: (e) => { R.attach = e.target.checked; tell() } }), t('read.attach'))
    foot = () => {
      const n = chosen().length
      go.replaceChildren(what === 'terms' && !change ? t('read.make') : t({ terms: 'read.change', duties: 'read.add', liftings: 'read.rows' }[what], { n }))
      go.disabled = R.busy || (n === 0 && !(what === 'terms' && !change && out.text && R.attach))
    }
    d.foot.replaceChildren(...[attach, h('span', { class: 'gap' }), btn(t('read.back'), () => back(drawIn), '', { id: 'read-back' }), go].filter(Boolean))
    drawList()
    drawSource()
    ;(R.items.length ? list.querySelector('input:not(:disabled)') : d.foot.querySelector('.btn'))?.focus()
  }
  function drawOutAgain(focus) {
    const top = d.box.querySelector('.found')?.scrollTop
    drawOut()
    byId(focus)?.focus()
    d.box.querySelector('.found').scrollTop = top
  }

  /** Leaves the list. What was put right in it is asked about first. */
  async function back(then) {
    if (R.busy || (R.items.some((x) => x.seen) && !(await leave()))) return
    then()
  }
  async function finish() {
    if (R.busy) return
    const items = chosen()
    const wrong = items.find((x) => x.bad.size)
    if (wrong) { pick(wrong); (wrong.el.querySelector('[aria-invalid]') ?? wrong.el.querySelector('.val input'))?.focus(); return }
    const send = items.map(({ el, bad, seen, shut, ...x }) => x)
    if (what === 'liftings') { await shut(); return onLiftings ? onLiftings(send) : openPlan({ id, what: 'liftings', rows: send }) }
    R.busy = true
    foot()
    note.textContent = ''
    const mine = R.turn
    try {
      if (what === 'duties') {
        const view = await call('read.add', { id, items: send })
        if (view.bad) { note.textContent = t(`bad.${view.bad[0]?.key}`); return }
        await shut()
        sayUndo(t('read.added', { n: send.length }), view.undo, refresh)
        await refresh()
      } else if (change) {
        const { set } = await call('read.set', { id, items: send })
        if (!alive(mine)) return
        await shut()
        await onSet?.(set)
      } else {
        const view = await call('read.apply', { kind: R.kind, side: R.side, items: send, ...(R.attach && R.out.text ? { source: R.out.text } : {}) })
        if (!alive(mine)) return
        await shut()
        await openDraft(view)
      }
    } catch (e) { note.textContent = errorText(e) } finally { R.busy = false; if (d.box.isConnected) foot() }
  }

  drawIn()
  if (file) take(file)
  // The clauses that were attached to the charter are the text to look for duties in.
  if (what === 'duties' && id != null) {
    try {
      const { doc } = await call('open', { id })
      if (d.box.isConnected && !R.text && !R.file && !R.out && !R.clock && doc.source) { R.text = R.first = doc.source; drawIn() }
    } catch (e) { note.textContent = errorText(e) }
  }
}
const readSize = (n) => (n < 1024 * 1024 ? `${comma(Math.max(1, Math.round(n / 1024)))} KB` : `${comma(Math.round(n / 104857.6) / 10)} MB`)
const readPicture = (file) => new Promise((done) => {
  const r = new FileReader()
  r.onload = () => done(r.result)
  r.onerror = () => done(null)
  r.readAsDataURL(file)
})
