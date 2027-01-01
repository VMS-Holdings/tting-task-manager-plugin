// The box to paste orders and payments in, files, and what is seen while the text is read or could not be.
const composer = (() => {
  const LETTERS = 6000, SHOWN = 60000
  let root = null, box, C, wrong = '', shownFor = '', sample = null, sampleDone = false, over = 0
  const letters = () => [...box.value.trim()].length
  const D = () => S.draft
  const mode = () => D()?.state === 'reading' ? 'reading' : D()?.state === 'failed' ? 'failed' : D()?.state === 'ready' && D().nothing ? 'nothing' : 'idle'

  /** Made once: a new box in the middle of typing would break the input of Korean, Japanese and Chinese. */
  function make() {
    box = h('textarea', { id: 'read-text', rows: 4, spellcheck: 'false', oninput: () => { wrong = ''; update() }, onkeydown: (e) => { if (e.key === 'Enter' && (e.metaKey || e.ctrlKey) && !e.isComposing) { e.preventDefault(); read() } } })
    C = {
      title: h('h2'), status: h('div', { class: 'reading', role: 'status' }), bad: h('p', { class: 'bad', role: 'alert' }),
      pick: h('input', { type: 'file', accept: '.txt,.csv,text/plain,text/csv', hidden: true, onchange: (e) => { const f = e.target.files[0]; e.target.value = ''; if (f) takeFile(f) } }),
      file: btn('', () => C.pick.click(), 'quiet', { id: 'read-file' }),
      sale: btn('', () => openSaleForm({}), 'quiet', { id: 'read-sale' }), pay: btn('', () => openPayment({}), 'quiet', { id: 'read-pay' }),
      drop: btn('', () => discard(true), 'quiet', { id: 'read-discard' }),
      stop: btn('', once(() => run(() => call('draft.stop', { id: D().id }))), '', { id: 'read-stop' }),
      go: btn('', () => read(), 'accent', { id: 'read-go' }), ai: h('p', { class: 'hint' }),
    }
    root = h('section', { class: 'compose', ondragover: (e) => { e.preventDefault(); root.classList.add('over') }, ondragleave: () => root.classList.remove('over'), ondrop: (e) => {
      root.classList.remove('over')
      const f = e.dataTransfer?.files[0]
      if (!f) return
      e.preventDefault()
      if (mode() !== 'reading') takeFile(f)
    } }, C.title, box, C.status, C.bad, h('div', { class: 'bar' }, C.file, C.pick, C.sale, C.pay, h('span', { class: 'gap' }), C.drop, C.stop, C.go), C.ai)
  }

  function draw(place) {
    if (!root) make()
    if (root.parentNode !== place) place.replaceChildren(root)
    const m = mode(), d = D()
    if (m !== 'idle' && (m === 'reading' || shownFor !== `${d.id}/${d.text}`)) { box.value = d.text; shownFor = `${d.id}/${d.text}` }
    followSample()
    C.title.textContent = t('read.title')
    box.placeholder = t('read.placeholder')
    box.setAttribute('aria-label', t('read.title'))
    C.file.replaceChildren(svg('file', 15), t('read.file'))
    C.sale.textContent = t('read.write_sale')
    C.pay.textContent = t('read.write_payment')
    C.drop.textContent = t('draft.discard')
    C.stop.textContent = t('read.stop')
    C.ai.textContent = t('read.to_ai')
    update()
  }
  /** Only what depends on the text and the reading, never the box itself. */
  function update() {
    const m = mode(), n = letters(), reading = m === 'reading', stuck = m === 'failed' || m === 'nothing'
    over = n > LETTERS ? n : 0
    box.readOnly = reading
    root.classList.toggle('stuck', stuck)
    C.status.hidden = !reading && !stuck
    const said = reading ? [spin(), h('span', {}, t('read.reading'))]
      : m === 'failed' ? [svg('alert'), h('div', {}, h('b', {}, t('read.failed')), h('p', {}, t('read.failed_hint')))]
      : m === 'nothing' ? [svg('alert'), h('div', {}, h('b', {}, t('read.nothing')), d0().lost > 0 && h('p', {}, t('draft.lost', { n: d0().lost })))] : []
    if (C.status.dataset.mode !== m + lang) { C.status.dataset.mode = m + lang; C.status.replaceChildren(...said) }
    C.bad.textContent = wrong || (over ? t('read.too_long', { n: over }) : '')
    C.bad.hidden = !C.bad.textContent
    C.file.hidden = reading
    C.sale.hidden = C.pay.hidden = !reading && !stuck
    C.stop.hidden = !reading
    C.drop.hidden = !stuck
    C.go.hidden = reading
    C.go.id = stuck ? 'read-again' : 'read-go'
    C.go.textContent = t(stuck ? 'read.again' : 'read.go')
    C.go.disabled = !n || !!over
    byId('sample-load')?.classList.toggle('accent', !n)
    box.style.height = 'auto'
    if (box.scrollHeight) box.style.height = `${Math.min(box.scrollHeight + 2, 340)}px`
  }
  const d0 = () => D() ?? {}

  /** The sample ledger comes with a text to try. It is offered once, and never over what a person wrote. */
  async function followSample() {
    if (!S.sample.on) {
      if (sample !== null && box.value === sample) { box.value = ''; update() }
      sample = null
      sampleDone = false
      return
    }
    if (D()) sampleDone = true
    if (sampleDone) return
    sampleDone = true
    try {
      const { text } = await call('sample.text')
      sample = text
      if (!box.value.trim() && !D() && S.sample.on) fill(text)
    } catch (e) { console.error(e) }
  }
  function fill(text) {
    if (!root) make()
    box.value = text
    wrong = ''
    update()
    box.scrollTop = 0
  }

  const read = once(async () => {
    if (mode() === 'reading' || !box.value.trim() || letters() > LETTERS) return
    const text = box.value.trim()
    wrong = ''
    const ok = await run(() => call('draft.read', { text, ...((box.value === sample || (d0().sample && text === d0().text)) && { sample: true }) }))
    if (ok) byId('read-stop')?.focus({ preventScroll: true })
  })
  /** Drops the draft and its text. `ask`: only when a person has not said so yet. */
  async function discard(ask) {
    const { id } = D()
    if (ask && !await confirmAsk(t('draft.discard_title'), t('draft.discard_body'), t('draft.discard'), true)) return
    if (!await run(() => call('draft.discard', { id }))) return
    fill('')
    box.focus({ preventScroll: true })
  }

  // ---------- files ----------
  const OLD = { ko: 'euc-kr', ja: 'shift_jis', 'zh-Hans': 'gb18030' }
  function decode(bytes) {
    const mark = bytes[0] === 0xff && bytes[1] === 0xfe ? 'utf-16le' : bytes[0] === 0xfe && bytes[1] === 0xff ? 'utf-16be' : null
    if (mark) return new TextDecoder(mark).decode(bytes)
    try { return new TextDecoder('utf-8', { fatal: true }).decode(bytes) } catch { return new TextDecoder(OLD[lang] ?? 'windows-1252').decode(bytes) }
  }
  async function takeFile(file) {
    wrong = ''
    try {
      if (!/\.(txt|csv)$/i.test(file.name)) throw new Error()
      const text = decode(new Uint8Array(await file.arrayBuffer())).replace(/\r\n?/g, '\n').trim()
      if (!text || text.includes('\0')) throw new Error()
      const all = [box.value === sample ? '' : box.value.trimEnd(), text].filter(Boolean).join('\n'), n = [...all].length
      // A whole export would only choke the box: its length is said and the box stays as it was.
      if (n > SHOWN) { wrong = t('read.too_long', { n }); return update() }
      fill(all)
      box.focus({ preventScroll: true })
    } catch {
      wrong = t('read.file_bad')
      update()
    }
  }
  return { draw, fill, discard }
})()
