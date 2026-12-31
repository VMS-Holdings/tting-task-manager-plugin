// Buttons, the line at the bottom of the screen, and files in and out.
/** Waits for a letter that is being composed (Korean, Japanese, Chinese): drawing over the field then would break it. */
const settled = (work) => (TYPED.composing ? TYPED.composing.then(work) : work())
// What is chosen in a list is kept at once, so nothing of it is owed when the page is drawn anew.
addEventListener('change', (e) => { if (e.target.tagName === 'SELECT' && TYPED.field === e.target) TYPED.field = null })

/** The field a refusal is about: `bad.date@evidence.date`. */
const errorField = (e) => /@([\w.]+)/.exec(String(e?.message ?? e))?.[1] ?? ''

const spin = () => h('span', { class: 'spin', 'aria-hidden': 'true' })
const btn = (text, onclick, cls = '', extra = {}) => h('button', { class: 'btn ' + cls, type: 'button', onclick, ...extra }, text)
const link = (text, onclick, extra = {}) => h('button', { class: 'link', type: 'button', onclick, ...extra }, text)
const icoBtn = (icon, label, onclick, extra = {}) => h('button', { class: 'icon', type: 'button', 'aria-label': label, title: label, onclick, ...extra }, svg(icon, 16))
const select = (value, options, onchange, extra = {}) => {
  const el = h('select', { class: 'in', onchange: (e) => onchange(e.target.value), ...extra }, options.map(([v, label]) => h('option', { value: v }, label)))
  el.value = value ?? ''
  return el
}

let sayTimer
/** A line at the bottom of the screen, with one thing to do about it. */
function say(text, { error = false, act = null, ms = 4000 } = {}) {
  clearTimeout(sayTimer)
  const close = () => put('say')
  put('say', h('div', { class: 'said' + (error ? ' error' : '') }, h('span', {}, text), act && btn(act[0], () => { close(); act[1]() }, 'plain')))
  // The bar of picked rows wraps to any height, and its buttons must stay in reach.
  const bar = !document.querySelector('.panel') && document.querySelector('.pickbar')
  byId('say').style.bottom = bar ? `${innerHeight - bar.getBoundingClientRect().top + 8}px` : ''
  sayTimer = setTimeout(close, ms)
}
const sayError = (e) => say(errorText(e), { error: true, ms: 6000 })

// ---------- files in and out ----------
/** The app copies files into the plugin's folder and out to Downloads. Outside it nothing answers, so the screen does both itself. */
let inApp = null
const answers = () => (inApp ??= new Promise((done) => {
  request('import_files', { files: [] }).then(() => done(true), () => done(true))
  const asked = seq
  setTimeout(() => { waiting.delete(asked); done(false) }, 1200)
}))
const PIECE = 3 * 256 * 1024
const base64 = (bytes) => { let s = ''; for (let i = 0; i < bytes.length; i += 8192) s += String.fromCharCode(...bytes.subarray(i, i + 8192)); return btoa(s) }
async function putFile(file, at) {
  if (file.size > 50 * 1024 * 1024) throw new Error('error.file_big')
  let upload
  for (let from = 0; ; from += PIECE) {
    const done = from + PIECE >= file.size
    const r = await call('file.put', { name: file.name, data: base64(new Uint8Array(await file.slice(from, from + PIECE).arrayBuffer())), upload, done, ...at })
    if (done) return r.file
    upload = r.upload
  }
}
/** `File[]` to `[{id, name, size, twin}]`, kept in the plugin's folder and not linked to an expense yet. */
async function takeFiles(files, at = here()) {
  if (!files.length) return []
  if (await answers()) return (await call('file.take', { items: (await request('import_files', { files: [...files] })).items, ...at })).files
  const out = []
  for (const f of files) out.push(await putFile(f, at))
  return out
}
/** Saves a file the plugin made (`{file, name}`) to the person's Downloads folder. */
async function saveOut({ file, name }) {
  if (await answers()) await request('save_file', { file })
  else {
    const { data } = await call('file.data', { file })
    const a = h('a', { href: URL.createObjectURL(new Blob([Uint8Array.from(atob(data), (c) => c.charCodeAt(0))])), download: name })
    a.click()
    setTimeout(() => URL.revokeObjectURL(a.href), 10000)
  }
  say(t('ui.downloaded', { name }))
}
