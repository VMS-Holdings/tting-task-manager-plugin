// The talk beside the text, and the requests that are ready to send.

/** What was typed and not sent, by script. */
const UNSENT = new Map()
function newTalk(d) {
  const talk = { sending: null, wrong: null, moved: new Set(), picked: '' }
  talk.input = h('textarea', {
    id: 'talk-text', rows: 2, maxlength: 2000, 'aria-label': t('talk.ask'), placeholder: t('talk.placeholder'), value: UNSENT.get(d.id) ?? '',
    oninput: () => { UNSENT.set(d.id, talk.input.value); drawSend() },
    onfocus: () => {
      const ed = editorNow()
      if (ed?.last && !ed.last.collapsed && ed.last.startContainer.isConnected) { talk.picked = ed.pick(ed.last); drawAsk() }
    },
    onkeydown: (e) => { if (e.key === 'Enter' && !e.shiftKey && !inLetter(e)) { e.preventDefault(); sendTalk() } },
  })
  talk.send = icoBtn('send-horizontal', t('talk.send'), () => sendTalk(), { class: 'icon send', id: 'talk-send' })
  talk.list = h('div', { class: 'said-list', role: 'log', 'aria-label': t('desk.talk'), tabindex: 0 })
  talk.top = h('div', { class: 'slot' })
  talk.node = h('section', { class: 'talk', 'aria-label': t('desk.talk') }, talk.list, h('div', { class: 'ask' }, talk.top, h('div', { class: 'write' }, talk.input, talk.send)))
  return talk
}
function drawSend() {
  const { talk } = D, none = !talk.input.value.trim()
  talk.send.disabled = none || !!talk.sending || running(D.job)
  const name = none ? t('talk.cannot_send') : running(D.job) ? t('desk.readonly_writing') : t('talk.send')
  talk.send.setAttribute('aria-label', name)
  talk.send.title = name
  talk.input.style.height = 'auto'
  if (talk.input.isConnected) talk.input.style.height = `${Math.min(160, talk.input.scrollHeight + 2)}px`
}
function drawAsk() {
  const d = D, k = d.keep, { talk } = d
  const named = (label, select) => { const o = select.selectedOptions?.[0]; if (o) o.textContent = `${label}: ${o.textContent}`; return select }
  const voice = k.value('voice')
  const voices = [['', t('common.none')], ...S.voices.map((v) => [v.id, v.name])]
  talk.top.replaceChildren(
    h('div', { class: 'two' }, named(t('desk.voice'), pick(t('desk.voice'), voice ?? '', voices, (v) => k.set('voice', v === '' ? null : Number(v), { now: true }), { id: 'talk-voice', disabled: running(d.job) })),
      named(t('desk.template'), templatePick(k.value('template'), planPick('template'), { id: 'talk-template', disabled: running(d.job) }))),
    ...[clashOf(k, 'voice', drawDesk, (v) => S.voices.find((x) => x.id === v)?.name)].filter(Boolean),
    h('div', { class: 'tools' }, btn(t('talk.ready'), openReady, 'quiet', { icon: 'book-open', id: 'ready', title: `${t('talk.ready')} (${MAC ? '⌘' : 'Ctrl+'}J)` }), btn(`${t('desk.sources')} ${d.row.sources || ''}`.trim(), () => openSources(d.row), 'quiet', { icon: 'paperclip', id: 'talk-sources', title: `${t('desk.sources')} (${MAC ? '⌘' : 'Ctrl+'}K)` })),
    ...(talk.picked ? [h('div', { class: 'from-text' }, h('span', { class: 'cut2 gap' }, h('b', {}, `${t('talk.picked')} `), talk.picked), icoBtn('x', t('common.close'), () => { talk.picked = ''; if (editorNow()) editorNow().last = null; drawAsk(); talk.input.focus() }))] : []))
}
function drawTalk() {
  const { row, talk, job } = D, target = row.target
  const facts = [['title', D.keep.value('title')], ['topic', row.topic], ['angle', row.angle], ['target', `${target.about} · ${amount(target)}`]].filter(([, v]) => v)
  let down = false
  const key = JSON.stringify([facts, row.messages, talk.sending, talk.wrong, [...talk.moved], running(job), D.busy.has('swap')])
  if (talk.key !== key) {
    down = row.messages.length + (talk.sending ? 1 : 0) !== talk.count
    talk.key = key
    talk.count = row.messages.length + (talk.sending ? 1 : 0)
    talk.list.replaceChildren(h('dl', { class: 'msg first' }, facts.map(([k, v]) => [h('dt', {}, t(`talk.${k}`)), h('dd', {}, v)])),
      ...row.messages.map(message),
      ...(talk.sending ? [h('div', { class: 'msg me' }, talk.sending), h('div', { class: 'msg wait-line', role: 'status' }, spin(), t('talk.thinking'))] : []),
      ...(talk.wrong ? [h('div', { class: 'note err', role: 'alert' }, svg('triangle-alert'), h('span', {}, talk.wrong))] : []),
      ...(!row.messages.length && !talk.sending && !talk.wrong ? [h('p', { class: 'hint empty-talk' }, t('talk.empty'))] : []))
  }
  drawAsk()
  drawSend()
  if (down && talk.count) talk.list.scrollTop = talk.list.scrollHeight
}
function message(m) {
  const body = [m.picked && h('p', { class: 'cut3 quoted' }, m.picked), m.text]
  if (m.who === 'me') return h('div', { class: 'msg me', 'data-id': `m${m.id}` }, body)
  const moved = D.talk.moved.has(m.id), busy = D.busy.has('swap') || running(D.job)
  return h('div', { class: 'msg', 'data-id': `m${m.id}` }, body, m.swap && h('div', { class: 'swap' }, beforeAfter(m.old, m.new),
    m.swap !== 'waiting' ? h('p', { class: 'hint done' }, svg(m.swap === 'swapped' ? 'check' : 'x', 14), t(`talk.${m.swap}`))
      : moved ? [h('p', { class: 'bad', role: 'alert' }, t('mend.moved')), h('div', { class: 'go' }, btn(t('common.copy'), () => copyText(m.new), 'small', { icon: 'copy' }), btn(t('mend.ask_again'), () => askAnew(m), 'small', { icon: 'refresh-cw' }))]
        : h('div', { class: 'go' }, btn(t('mend.drop'), () => doing('swap', () => call('talk.drop', { message: m.id })), 'small quiet', { disabled: busy }), btn(t('mend.swap'), () => swapMessage(m), 'small', { icon: 'check', disabled: busy }))))
}
function swapMessage(m) {
  doing('swap', async (d) => {
    await swapWords(d, m.side, m.old, m.new, m.id)
    d.row.messages = d.row.messages.map((x) => (x.id === m.id ? { ...x, swap: 'swapped' } : x))
  }, (e) => { if (/error\.moved/.test(String(e?.message))) D.talk.moved.add(m.id); else sayError(e) })
}
/** The request before this answer goes back into the field. */
function askAnew(m) {
  const at = D.row.messages.findIndex((x) => x.id === m.id), asked = D.row.messages.slice(0, at).findLast((x) => x.who === 'me')
  sayInTalk(asked?.text ?? '')
}
function sayInTalk(text) {
  const { input } = D.talk
  input.value = [input.value.trim(), text].filter(Boolean).join('\n')
  UNSENT.set(D.id, input.value)
  if (narrow()) { D.tab = 'talk'; drawTabs() }
  drawSend()
  input.focus()
  input.setSelectionRange(input.value.length, input.value.length)
}
async function sendTalk() {
  const d = D, { talk } = d, text = talk.input.value.trim(), side = textSide()
  if (!text || talk.sending || running(d.job)) return
  const { picked } = talk
  Object.assign(talk, { sending: text, wrong: null, picked: '' })
  talk.input.value = ''
  drawTalk()
  try {
    if (!(await flushDesk())) throw new Error(d.T[side].clash ? 'error.moved' : 'error.storage')
    const got = await call('talk.say', { script: d.id, side, text, picked })
    d.row.messages = [...d.row.messages.filter((m) => !got.messages.some((x) => x.id === m.id)), ...got.messages]
    if (!talk.input.value) UNSENT.delete(d.id)
  } catch (e) {
    talk.wrong = /error\.no_ai/.test(String(e?.message)) ? t('talk.failed') : errorText(e)
    // What was asked is there again, in front of what was typed meanwhile.
    talk.input.value = [text, talk.input.value].filter(Boolean).join('\n')
    UNSENT.set(d.id, talk.input.value)
    talk.picked = picked
  }
  talk.sending = null
  if (d !== D) return
  if (R.page === 'desk') drawTalk()
}

// ---------- ready requests ----------
const READY = [['structure', ['hook', 'pace', 'bridges', 'ending', 'loops']], ['content', ['simpler', 'examples', 'gaps', 'stay', 'check']], ['pull', ['react', 'feel', 'gain', 'call']]]
function openReady() {
  if (!D || LAYERS.length) return
  let group = 0, at = 0, q = ''
  const find = h('input', { id: 'ready-find', type: 'search', autofocus: true, placeholder: t('ready.find'), 'aria-label': t('ready.find'), role: 'combobox', 'aria-expanded': 'true', 'aria-controls': 'ready-list', oninput: () => { q = find.value.trim().toLowerCase(); at = 0; layer.draw() } })
  const items = () => (q ? READY.flatMap(([, all]) => all).filter((x) => q.split(/\s+/).every((w) => `${t(`ready.${x}`)} ${t(`ready.${x}_say`)}`.toLowerCase().includes(w))) : READY[group][1])
  const take = async (x) => { if (!x) return; await layer.close(true); sayInTalk(t(`ready.${x}_say`)) }
  const turn = (n) => { group = (n + READY.length) % READY.length; at = 0; layer.draw() }
  const layer = open((l) => {
    const list = items()
    find.setAttribute('aria-activedescendant', list[at] ? `ready-${list[at]}` : '')
    return [dialogTop(l, t('ready.title')), find,
      !q && h('div', { class: 'seg', role: 'tablist' }, READY.map(([name], n) => h('button', { type: 'button', role: 'tab', 'aria-selected': n === group, onclick: () => { turn(n); find.focus() } }, t(`ready.${name}`)))),
      h('div', { class: 'ready', id: 'ready-list', role: 'listbox', 'aria-label': t('ready.title') }, list.length ? list.map((x, n) => h('button', { class: 'item', type: 'button', role: 'option', id: `ready-${x}`, 'aria-selected': n === at, tabindex: -1, onclick: () => take(x) }, !q && h('kbd', {}, n + 1), h('span', {}, h('b', {}, t(`ready.${x}`)), h('span', { class: 'hint cut1' }, t(`ready.${x}_say`))))) : h('p', { class: 'hint' }, t('ready.none')))]
  }, { cls: 'dialog picker', label: t('ready.title') })
  layer.key = (e) => {
    if (e.metaKey || e.ctrlKey || e.altKey) { if (e.key.toLowerCase() === 'j') { e.preventDefault(); layer.close() } return }
    const list = items(), typed = document.activeElement === find
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') { at = (at + (e.key === 'ArrowDown' ? 1 : -1) + list.length) % (list.length || 1); layer.draw(); byId(`ready-${list[at]}`)?.scrollIntoView({ block: 'nearest' }) }
    else if ((e.key === 'ArrowLeft' || e.key === 'ArrowRight') && !q) turn(group + (e.key === 'ArrowRight' ? 1 : -1))
    else if (/^[1-9]$/.test(e.key) && !q) take(list[Number(e.key) - 1])
    else if (e.key === 'Enter' && typed) take(list[at])
    else return
    e.preventDefault()
  }
}
