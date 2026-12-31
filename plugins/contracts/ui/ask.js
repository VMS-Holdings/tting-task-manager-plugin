// Asking about contracts: a panel at the right that stays while the person looks around the page beside it.
const Ask = { scope: { kind: 'all' }, chat: null, text: '', job: null, bad: '' }
const askName_ = (s) => (s.kind === 'folder' ? S.folders.find((f) => f.id === s.id)?.name : s.kind === 'contract' ? s.name ?? t('ask.this') : null) ?? t('menu.list')
function openAsk(scope = { kind: 'all' }) {
  const page = document.querySelector('.page')
  if (page.querySelector('.asking')) return closeAsk()
  if (Ask.scope.kind !== scope.kind || Ask.scope.id !== scope.id) Object.assign(Ask, { scope, chat: null, bad: '' })
  const box = h('aside', { class: 'asking', role: 'complementary', 'aria-label': t('menu.ask') })
  page.append(box)
  page.classList.add('with-ask')
  drawAsk(box).then(() => byId('ask-text')?.focus())
}
function closeAsk() { document.querySelector('.asking')?.remove(); document.querySelector('.page')?.classList.remove('with-ask'); byId('ask-open')?.focus() }
addEventListener('keydown', (e) => { if (e.key === 'Escape' && !e.isComposing && !popFrom && e.target.closest?.('.asking')) closeAsk() })
async function drawAsk(box = document.querySelector('.asking')) {
  if (!box) return
  const chat = Ask.chat ? await act(() => call('chats.get', { id: Ask.chat })) : null
  if (Ask.chat && !chat) Ask.chat = null
  const input = h('textarea', { id: 'ask-text', rows: 1, value: Ask.text, maxlength: 2000, placeholder: t('ask.placeholder'), 'aria-label': t('ask.placeholder'), oninput: (e) => { Ask.text = e.target.value; grow(e.target) }, onkeydown: (e) => { if (entered(e) && !e.shiftKey) { e.preventDefault(); sendAsk() } } })
  const talk = h('div', { class: 'talk', role: 'log' }, !chat?.turns.length && !Ask.job ? askHints() : chat?.turns.map((x) => askTurn(x)),
    Ask.job && [Ask.pending && h('div', { class: 'mine say' }, Ask.pending), h('div', { class: 'row sub', style: 'margin:8px 0' }, spin(), t('ask.reading'), link(t('common.stop'), () => act(() => call('jobs.stop', { id: Ask.job }))))],
    Ask.bad && h('div', { class: 'askbad' }, h('p', { class: 'bad' }, Ask.bad), h('div', { class: 'row' }, btn(t('common.again'), sendAsk, 's'), btn(t('ask.find'), () => go('search', { q: (Ask.text.split(/\s+/).sort((a, b) => b.length - a.length)[0] ?? '').slice(0, 40) }), 's', { icon: 'search' }))))
  putIn(box, h('header', {}, icoBtn('x', t('common.close'), closeAsk), h('b', { class: 'gap' }, t('menu.ask')), icoBtn('history', t('ask.past'), (e) => askPast(e.currentTarget)), btn(t('ask.new'), () => { Object.assign(Ask, { chat: null, bad: '', text: '' }); drawAsk().then(() => byId('ask-text')?.focus()) }, 's', { icon: 'pen', id: 'ask-new' })),
    talk, h('div', { class: 'say' }, h('div', { class: 'row', style: 'margin-bottom:6px' }, h('button', { type: 'button', class: 'pill navy', title: t('ask.scope'), onclick: (e) => askScopes(e.currentTarget) }, svg(Ask.scope.kind === 'contract' ? 'doc' : 'box', 12), clip(askName_(Ask.scope)), svg('down', 11))),
      h('div', { class: 'saybox' }, input, icoBtn('up', t('ask.send'), sendAsk, 's', { id: 'ask-send', disabled: !!Ask.job }))), h('p', { class: 'foot' }, t('common.ai_note')))
  grow(input)
  talk.scrollTop = talk.scrollHeight
}
const grow = (el) => { el.style.height = 'auto'; el.style.height = Math.min(120, el.scrollHeight) + 'px' }
const askHints = () => h('div', { class: 'hints' }, svg('spark', 22), h('p', { class: 'sub' }, t('ask.empty')), ['a', 'b', 'c'].map((k) => btn(t('ask.hint_' + k), () => { Ask.text = t('ask.hint_' + k); sendAsk() })))
function askTurn(x) {
  if (x.who === 'me') return h('div', { class: 'mine say' }, x.text)
  const m = x.more ?? {}
  return h('div', { class: 'answer' }, rich(x.text), m.of > 1 && h('p', { class: 'tiny' }, m.read < m.of ? t('ask.read_some', { of: m.of, n: m.read }) : t('ask.read_all', { n: m.of })),
    m.cites?.length > 0 && h('div', { class: 'cites card' }, h('p', { class: 'tiny strong' }, t('ask.cites')), m.cites.map((c) => (c.gone ? h('p', { class: 'cite none' }, svg('doc', 14), t('ask.gone')) : h('button', { type: 'button', class: 'cite', onclick: () => go('detail', { id: c.contract, quote: c.quote, file: c.file }) }, svg('doc', 14), h('span', {}, clip(c.name), h('small', {}, [c.place, S.folders.find((f) => f.id === c.folder)?.name].filter(Boolean).join(' · '))))))))
}
async function sendAsk() {
  const text = Ask.text.trim()
  if (!text || Ask.job) return byId('ask-text')?.focus()
  Ask.bad = ''
  try {
    const out = await call('ask', { chat: Ask.chat, scope: { kind: Ask.scope.kind, id: Ask.scope.id ?? null }, text })
    Object.assign(Ask, { chat: out.chat, job: out.job, text: '', pending: null })
    await drawAsk()
    await job(out.job)
  } catch (e) { Ask.bad = errorText(e); Ask.text ||= text }
  Ask.job = null
  await drawAsk()
}
const askScopes = (anchor) => menu(anchor, [{ icon: 'doc', text: t('menu.list'), on: Ask.scope.kind === 'all', run: () => setScope({ kind: 'all' }) }, Ask.scope.kind === 'contract' && { icon: 'doc', text: askName_(Ask.scope), on: true, run: () => {} }, null, ...S.folders.map((f) => ({ icon: 'box', text: f.name, on: Ask.scope.kind === 'folder' && Ask.scope.id === f.id, run: () => setScope({ kind: 'folder', id: f.id }) }))])
const setScope = (scope) => { Ask.scope = scope; drawAsk() }
async function askPast(anchor) {
  const d = await act(() => call('chats.list', { kind: 'ask' }))
  if (!d) return
  pop(anchor, (close) => d.rows.length ? h('div', { class: 'pastlist' }, d.rows.map((c) => h('div', { class: 'row', 'data-id': c.id }, h('button', { type: 'button', class: 'mi gap', onclick: () => { close(); Object.assign(Ask, { chat: c.id, scope: c.scope, bad: '' }); drawAsk() } }, h('span', {}, clip(c.title), h('small', { class: 'tiny' }, when(c.at)))), icoBtn('trash', t('common.delete'), async () => { close(); if (await confirmAsk(t('ask.delete'), t('common.no_undo'), t('common.delete'), true)) { await act(() => call('chats.delete', { id: c.id })); if (Ask.chat === c.id) Ask.chat = null; drawAsk() } }, 's')))) : h('p', { class: 'sub', style: 'padding:12px 14px' }, t('ask.past_none')), { width: 300, right: true })
}
