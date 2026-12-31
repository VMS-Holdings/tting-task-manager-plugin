// What hangs on every document: its files, the history of its case, and closing the case.

const fileSize = (n) => (n >= 1048576 ? `${new Intl.NumberFormat(lang, { maximumFractionDigits: 1 }).format(n / 1048576)} MB` : `${comma(Math.max(1, Math.round(n / 1024)))} KB`)
/** The files of `owner` with a way to add one. `lines` lets a file belong to one line; `onchange` gets the files after a change. */
function filesBox(owner, owner_id, files, { lines = [], onchange } = {}) {
  const change = async (work) => { const r = await act(work); if (r) onchange?.(r.files); return r }
  const chip = (f) => {
    const line = lines.find((l) => (l.id ?? l.order_line_id) === f.line_id)
    const b = h('button', { class: 'chip', type: 'button', 'data-id': `file-${f.id}`, 'aria-expanded': false, title: [f.name, fileSize(f.size)].join(', '), onclick: () => menu(b, [
      [t('attach.save'), () => act(async () => { await saveFile(await call('files.open', { id: f.id })) }), { icon: 'download' }],
      [t('attach.change_kind'), () => kindWin(f, change), { icon: 'pen' }],
      [t('common.delete'), async () => { if (await confirmAsk(t('attach.drop_title', { name: f.name }), t('attach.drop_body'), t('common.delete'), true)) change(() => call('files.delete', { id: f.id })) }, { danger: true, icon: 'trash' }],
    ]) }, svg('clip', 14), h('span', { class: 'clip' }, f.name), h('span', { class: 'sub clip' }, [code('file_kind', f.kind), line?.name].filter(Boolean).join(', ')))
    return b
  }
  return h('div', { class: 'chips files' }, files.map(chip), dropZone(t('attach.add'), (file) => attachWin(file, { lines, send: (kind, line_id) => change(async () => call('files.add', { owner, owner_id, line_id, kind, token: await sendFile(file) })) })))
}
const kindPick = (value, onchange) => pick(value, codes('file_kind', CODES.file_kind), onchange, { 'data-first': true })
function kindWin(f, change) {
  let kind = f.kind
  const win = openWin({
    title: () => t('attach.change_kind'), w: 380, dirty: () => kind !== f.kind, body: () => field(f.name, kindPick(kind, (v) => { kind = v })),
    foot: () => [h('span', { class: 'gap' }), btn(t('common.cancel'), () => win.close(), 'quiet'), btn(t('common.save'), async () => { if (await change(() => call('files.kind', { id: f.id, kind }))) win.close(true) }, 'main')],
  })
}
function attachWin(file, { lines, send }) {
  if (file.size > FILE_TOP) return say(t('error.too_big'), { error: true, ms: 7000 })
  let kind = /\.(png|jpe?g|heic|webp|gif)$/i.test(file.name) ? 'photo' : 'other', line = null, busy = false
  const attach = async () => {
    if (busy) return
    busy = true; win.draw()
    if (await send(kind, line)) win.close(true)
    busy = false; win.draw()
  }
  const win = openWin({
    title: () => t('attach.title'), w: 420,
    body: () => [h('p', { class: 'about' }, svg('clip'), h('b', { class: 'clip' }, file.name), h('span', { class: 'sub' }, fileSize(file.size))), h('div', { class: 'form' }, field(t('attach.kind'), kindPick(kind, (v) => { kind = v })),
      lines.length > 0 && field(t('attach.line'), pick(line ?? '', [['', t('attach.whole')], ...lines.map((l) => [l.id ?? l.order_line_id, l.name])], (v) => { line = v ? Number(v) : null })))],
    foot: () => [h('span', { class: 'gap' }), btn(t('common.cancel'), () => win.close(), 'quiet'), btn([busy && spin(), t('attach.put')], attach, 'main', { disabled: busy })],
  })
}

const PAPER = { request: ['requests', 'request_state'], quote_request: ['quotes', 'quote_request_state'], quote: ['quotes', 'asked_state'], order: ['orders', 'order_state'], delivery: ['deliveries', 'delivery_state'] }
/** Everything that came from one request, in the order it happened. */
function historyDrawer(kase) {
  const win = openWin({
    side: true, id: 'case', title: () => t('case.title'), tags: () => kase.closed_on && state(t('case.closed', { date: date(kase.closed_on) })),
    body: () => [course(kase), h('ol', { class: 'trail' }, kase.history.map((x) => {
      const [tab, set] = PAPER[x.kind]
      return h('li', { 'data-id': `${x.kind}-${x.id}-${x.number}` }, h('span', { class: 'dot ' + x.kind }, svg(tab, 16)), h('button', { type: 'button', onclick: () => go(`${tab}/${x.id}`) },
        h('span', { class: 'sub' }, t('case.' + x.kind), h('span', { class: 'num' }, shortDate(x.date))), h('span', { class: 'tags' }, h('b', { class: 'num clip' }, x.number || t('case.no_number')), stateOf(set, x.state)), x.who && h('span', { class: 'sub clip' }, x.who), svg('open', 14)))
    }))],
    foot: () => [h('span', { class: 'gap' }), btn(kase.closed_on ? t('case.open') : t('case.close'), () => closeCase(kase))],
  })
  return win
}
/** Closes a case, or opens a closed one again. What is still open in it is told first. */
async function closeCase(kase) {
  if (kase.closed_on) {
    if (await act(() => call('cases.open', { id: kase.id })) && await closeWins()) say(t('case.opened'))
    return
  }
  let r = await act(() => call('cases.close', { id: kase.id }))
  if (r?.left) {
    const { lines, drafts } = r.left
    if (!(await confirmAsk(t('case.close_title'), [lines > 0 && t('case.left_lines', { n: lines }), drafts > 0 && t('case.left_drafts', { n: drafts })].filter(Boolean).join(' '), t('case.close'), true))) return
    r = await act(() => call('cases.close', { id: kase.id, sure: true }))
  }
  if (r?.closed_on && await closeWins()) say(t('case.done'), { act: [t('case.open'), () => act(() => call('cases.open', { id: kase.id }))] })
}
