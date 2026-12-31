// Reading a drawing's file: opening PDF, TIFF and pictures, making the picture and the texts of each page, and sending them.
// The libraries are loaded when the first file is chosen.
const FILE_MAX = 30 * 1024 * 1024, FILES_MAX = 20, PAGES_MAX = 10, LONG_SIDE = 2200, THUMB_WIDTH = 480
const CHUNK = 720 * 1024
const ACCEPT = '.pdf,.png,.jpg,.jpeg,.webp,.tif,.tiff'
const pause = () => new Promise((r) => setTimeout(r))
/** What the person is told about one file. */
class FileProblem extends Error { constructor(why) { super(why); this.why = why } }

const vendor = (name) => new URL(`vendor/${name}`, document.baseURI).href
let pdfjs
function loadPdfjs() {
  // The screen's address is not http, where a worker is not certain: with `pdfjsWorker` set, pdf.js works in this thread.
  pdfjs ??= Promise.all(['pdf.js', 'pdf.worker.js'].map((name) => import(vendor(name))))
    .then(([lib, worker]) => { globalThis.pdfjsWorker = worker; return lib }).catch((e) => { pdfjs = null; throw e })
  return pdfjs
}
const script = (name) => new Promise((done, bad) => document.head.append(h('script', { src: vendor(name), onload: done, onerror: () => bad(new Error(name)) })))
let utif
const loadUtif = () => (utif ??= script('pako_inflate.js').then(() => script('UTIF.js')).then(() => globalThis.UTIF).catch((e) => { utif = null; throw e }))

function kindOf(name, bytes) {
  const at = (...codes) => codes.every((c, i) => bytes[i] === c)
  const head = String.fromCharCode(...bytes.subarray(0, 1024))
  if (head.includes('%PDF-')) return 'pdf'
  if (at(0x89, 0x50, 0x4e, 0x47)) return 'png'
  if (at(0xff, 0xd8, 0xff)) return 'jpg'
  if (head.startsWith('RIFF') && head.slice(8, 12) === 'WEBP') return 'webp'
  if (at(0x49, 0x49, 0x2a, 0) || at(0x4d, 0x4d, 0, 0x2a)) return 'tiff'
  return null
}
function canvasOf(w, h2) { const c = document.createElement('canvas'); c.width = Math.max(1, Math.round(w)); c.height = Math.max(1, Math.round(h2)); return c }
function scaled(source, w, h2, to) {
  const c = canvasOf(w * to, h2 * to), pen = c.getContext('2d')
  pen.fillStyle = '#fff'
  pen.fillRect(0, 0, c.width, c.height)
  pen.imageSmoothingQuality = 'high'
  pen.drawImage(source, 0, 0, c.width, c.height)
  return c
}

/** Opens a file. Gives { pages, draw(n) → canvas, texts(n), pdf, close }. */
async function openDrawing(kind, bytes) {
  if (kind === 'pdf') return openPdf(bytes)
  if (kind === 'tiff') {
    const lib = await loadUtif()
    let frames
    try { frames = lib.decode(bytes.buffer).filter((f) => f.t256 && f.t257) } catch { throw new FileProblem('broken') }
    if (!frames.length) throw new FileProblem('broken')
    return {
      pages: frames.length, texts: async () => [], close() {},
      async draw(n) {
        const f = frames[n - 1]
        try { lib.decodeImage(bytes.buffer, f) } catch { throw new FileProblem('broken') }
        const { width, height } = f
        if (!width || !height || !f.data?.length) throw new FileProblem('broken')
        const full = canvasOf(width, height)
        full.getContext('2d').putImageData(new ImageData(new Uint8ClampedArray(lib.toRGBA8(f)), width, height), 0, 0)
        f.data = null
        return scaled(full, width, height, Math.min(1, LONG_SIDE / Math.max(width, height)))
      },
    }
  }
  let picture
  try { picture = await createImageBitmap(new Blob([bytes], { type: `image/${kind === 'jpg' ? 'jpeg' : kind}` })) } catch { throw new FileProblem('broken') }
  return { pages: 1, texts: async () => [], close() { picture.close() }, draw: async () => scaled(picture, picture.width, picture.height, Math.min(1, LONG_SIDE / Math.max(picture.width, picture.height))) }
}
async function openPdf(bytes) {
  const lib = await loadPdfjs()
  let doc
  try {
    doc = await lib.getDocument({ data: bytes.slice(), isEvalSupported: false, cMapUrl: vendor('cmaps/'), cMapPacked: true, standardFontDataUrl: vendor('standard_fonts/'), verbosity: 0 }).promise
  } catch (e) {
    if (e?.name === 'PasswordException') throw new FileProblem('locked')
    if (['InvalidPDFException', 'FormatError', 'UnknownErrorException', 'MissingPDFException'].includes(e?.name)) throw new FileProblem('broken')
    throw e
  }
  const viewOf = async (n, scale = 1) => { const page = await doc.getPage(n); return { page, view: page.getViewport({ scale }) } }
  return {
    pages: doc.numPages, pdf: doc, close: () => doc.destroy(),
    async draw(n) {
      const { page, view: one } = await viewOf(n)
      const view = page.getViewport({ scale: LONG_SIDE / Math.max(one.width, one.height) })
      const c = canvasOf(view.width, view.height)
      await paintPdf(page, c, view)
      page.cleanup()
      return c
    },
    async texts(n) {
      const { page, view } = await viewOf(n)
      return pieces((await page.getTextContent()).items, view, lib.Util.transform)
    },
  }
}
/** pdf.js draws in short steps between frames. There are no frames while the window is hidden, and then it draws in one go. */
function paintPdf(page, canvas, viewport, held = () => {}) {
  const task = page.render({ canvasContext: canvas.getContext('2d', { alpha: false }), viewport, background: '#fff', intent: document.hidden ? 'print' : 'display' })
  held(task)
  return task.promise
}
const TEXTS_MAX = 4000
/**
 * The texts of a page with their places, the page being 1 wide and 1 high. A turned text gets the upright box around it.
 * A PDF often cuts one dimension into several texts, so what stands on one line without a gap is put together.
 */
function pieces(items, view, times) {
  const out = []
  let last = null
  for (const it of items) {
    if (!it.str) continue
    const [a, b, c, d, x, y] = times(view.transform, it.transform)
    const size = Math.hypot(c, d) || Math.hypot(a, b)
    const wide = Math.hypot(a, b) || size
    const run = { s: it.str, x, y, ux: a / wide, uy: b / wide, vx: c / size, vy: d / size, size, w: it.width * view.scale }
    if (!run.s.trim()) { if (last) last.space = true; continue }
    if (last && Math.abs(last.ux - run.ux) + Math.abs(last.uy - run.uy) < 0.02 && Math.abs(last.size - run.size) < 0.1 * size) {
      const dx = run.x - last.x, dy = run.y - last.y
      const along = dx * last.ux + dy * last.uy - last.w, off = Math.abs(dx * last.uy - dy * last.ux)
      if (off < 0.1 * size && along > -0.3 * size && along < 0.4 * size) {
        last.s += (last.space || along > 0.2 * size) && !last.s.endsWith(' ') && !run.s.startsWith(' ') ? ` ${run.s}` : run.s
        last.w += along + run.w
        last.space = false
        continue
      }
    }
    out.push(last = run)
  }
  return out.slice(0, TEXTS_MAX).map((r) => {
    const corners = [[0, -0.22], [r.w, -0.22], [0, 0.9], [r.w, 0.9]].map(([u, v]) => [r.x + r.ux * u + r.vx * v * r.size, r.y + r.uy * u + r.vy * v * r.size])
    const xs = corners.map((p) => p[0] / view.width), ys = corners.map((p) => p[1] / view.height)
    const clip = (n) => Math.min(1, Math.max(0, n)), round = (n) => Math.round(n * 1e5) / 1e5
    const left = clip(Math.min(...xs)), top = clip(Math.min(...ys))
    return { s: r.s.trim().replace(/\s+/g, ' '), box: [left, top, clip(Math.max(...xs)) - left, clip(Math.max(...ys)) - top].map(round) }
  }).filter((p) => p.s && p.box[2] > 0 && p.box[3] > 0)
}

const base64 = (blob) => new Promise((done, bad) => { const r = new FileReader(); r.onload = () => done(r.result.slice(r.result.indexOf(',') + 1)); r.onerror = () => bad(r.error); r.readAsDataURL(blob) })
const png = async (canvas) => base64(await new Promise((r) => canvas.toBlob(r, 'image/png')))
const bytesOf = (text) => { const raw2 = atob(text), out = new Uint8Array(raw2.length); for (let i = 0; i < raw2.length; i++) out[i] = raw2.charCodeAt(i); return out }

// ---------- sending ----------
/** What is being sent and what could not be: { items: [{ name, state: wait|work|done|bad, why, page, pages }], stop }. */
const UP = { items: [], working: false, stop: false }
let pickedFor = null
function pickFiles(part = null) { pickedFor = part; byId('file').click() }
byId('file').accept = ACCEPT
byId('file').addEventListener('change', (e) => { const files = [...e.target.files], part = pickedFor; e.target.value = ''; pickedFor = null; if (S) takeFiles(files, part) })
/** The app gives a file dropped on its window as a path, which only the server can open. */
async function takeAppFiles(items, target) {
  if (OVER.length) return
  const part = dropPart(target)
  const files = []
  for (const { path, name } of items) {
    const words = name || path.split(/[\\/]/).pop()
    try { files.push(new File([bytesOf((await call('upload.take', { path })).data)], words)) } catch (e) { console.error(e); UP.items.push({ name: words, state: 'bad', why: 'choose', words: errorKey(e) }) }
  }
  if (files.length) takeFiles(files, part)
  else draw()
}
async function takeFiles(files, part = null) {
  if (!files.length) return
  const items = files.map((file, n) => ({ name: file.name, file, part, state: n < FILES_MAX ? 'wait' : 'bad', why: n < FILES_MAX ? null : 'many' }))
  UP.items = [...UP.items.filter((i) => i.state !== 'done'), ...items]
  draw()
  if (UP.working) return
  Object.assign(UP, { working: true, stop: false })
  const done = [], from = placeOf()
  for (let item; (item = UP.items.find((i) => i.state === 'wait')) && !UP.stop;) {
    item.state = 'work'
    drawUploads()
    try { done.push(await upload(item)); item.state = 'done' } catch (e) {
      if (UP.stop) break
      if (!(e instanceof FileProblem)) console.error(e)
      Object.assign(item, { state: 'bad', why: e instanceof FileProblem ? e.why : /error\.[a-z_]+/.test(e?.message) ? null : 'failed', words: errorKey(e) })
    }
    item.file = null
    await pause()
  }
  UP.items = UP.items.filter((i) => i.state === 'bad')
  Object.assign(UP, { working: false, stop: false })
  if (!done.length) return draw()
  const first = done[0]
  if (S.defaults.read_at_once) for (const d of done) await call('read.start', { file: d.file }).catch((e) => console.error(e))
  // Who has gone on to something else meanwhile, or is writing, stays there.
  const stay = placeOf() !== from || (first.part !== U.id && isWriting())
  await (stay ? load() : openPart(first.part))
  const same = done.find((d) => d.same)
  say(same ? t('list.same', { name: same.same.number || t('app.unnamed') }) : t('list.uploaded', { n: done.length }), same ? { act: [t('app.see'), () => openPart(same.same.id)] } : stay ? { act: [t('app.see'), () => openPart(first.part)] } : {})
}
const isWriting = () => OVER.length > 0 || !!FORM || (isTypedIn(document.activeElement) && !!document.activeElement.closest('.work'))
const errorKey = (e) => (/error\.[a-z_]+/.test(e?.message) ? errorText(e) : null)
async function upload(item) {
  const { file, part } = item
  if (file.size > FILE_MAX) throw new FileProblem('big')
  if (!file.size) throw new FileProblem('broken')
  let bytes
  try { bytes = new Uint8Array(await file.arrayBuffer()) } catch { throw new FileProblem('broken') }
  const kind = kindOf(file.name, bytes)
  if (!kind) throw new FileProblem('kind')
  const drawing = await openDrawing(kind, bytes)
  let id = null
  const halt = () => { if (UP.stop) throw new FileProblem('stopped') }
  try {
    item.pages = Math.min(drawing.pages, PAGES_MAX)
    // Drawn before anything is sent: a file that cannot be drawn leaves no part behind.
    let canvas = await drawing.draw(1)
    id = (await call('upload.start', { name: file.name, kind, size: file.size, ...(part ? { part } : {}) })).upload
    for (let at = 0; at < bytes.length; at += CHUNK) {
      halt()
      await call('upload.data', { upload: id, data: await base64(new Blob([bytes.subarray(at, at + CHUNK)])) })
    }
    for (let n = 1; n <= item.pages; n++) {
      halt()
      item.page = n
      drawUploads()
      await pause()
      canvas ??= await drawing.draw(n)
      const args = { upload: id, n, w: canvas.width, h: canvas.height, image: await png(canvas), texts: await drawing.texts(n) }
      if (n === 1) args.thumb = await png(scaled(canvas, canvas.width, canvas.height, Math.min(1, THUMB_WIDTH / canvas.width)))
      canvas = null
      await call('upload.page', args)
    }
    return await call('upload.finish', { upload: id, pages: drawing.pages })
  } catch (e) {
    if (id != null) call('upload.cancel', { upload: id }).catch(() => {})
    throw e
  } finally { drawing.close() }
}
/** Only the lines of the upload, not the whole screen: it changes with every page. */
function drawUploads() { if (HELD) return void HELD.then(drawUploads); const box = byId('uploads'); if (box) box.replaceWith(uploadBox()); else draw() }
function uploadBox() {
  const bad = UP.items.filter((i) => i.state === 'bad'), now = UP.items.find((i) => i.state === 'work'), all = UP.items.length - bad.length
  return h('div', { id: 'uploads', hidden: !UP.items.length },
    UP.working && now && h('div', { class: 'up', role: 'status' }, spin(), h('span', { class: 'what' }, h('b', {}, now.name), h('small', {}, [all > 1 && t('list.up_file', { n: UP.items.filter((i) => i.state === 'done').length + 1, all }), now.page ? t('list.up_page', { n: now.page, all: now.pages }) : t('list.up_open')].filter(Boolean).join(' · '))), icoBtn('x', t('list.up_stop'), () => { UP.stop = true; drawUploads() }, {}, 's')),
    bad.map((i) => h('div', { class: 'up fail' }, h('span', { class: 'what' }, h('b', {}, i.name), h('small', {}, i.words ?? t(`file.why.${i.why}`))), icoBtn('x', t('app.close'), () => { UP.items = UP.items.filter((x) => x !== i); draw() }, {}, 's'))))
}

// ---------- the original, for what the saved picture does not show ----------
let ORIGINAL = { file: null, open: null }
function original(file) {
  if (ORIGINAL.file !== file.id) {
    ORIGINAL.open?.then((d) => d.close()).catch(() => {})
    const open = call('file.open', { file: file.id }).then(({ data, kind }) => openDrawing(kind, bytesOf(data)))
    ORIGINAL = { file: file.id, open }
    open.catch(() => { if (ORIGINAL.open === open) ORIGINAL = { file: null, open: null } })
  }
  return ORIGINAL.open
}
function closeOriginal() { ORIGINAL.open?.then((d) => d.close()).catch(() => {}); ORIGINAL = { file: null, open: null } }

// ---------- dropping ----------
/** On the page of a part a file joins that part. On the list, and where no part is open, each one becomes a part. */
const dropPart = (target) => (U.tab === 'parts' && U.part && U.view === 'drawing' && !locked(U.part) && target?.closest?.('.work') ? U.part.id : null)
let dragged = null
function dragOver(target) {
  const where = target == null || U.tab !== 'parts' || OVER.length || !S ? null : dropPart(target) ? '.work' : noParts() && !U.id ? '.first' : '.list'
  if (where === dragged) return
  dragged = where
  document.querySelector('.dropping')?.remove()
  const box = where && document.querySelector(where)
  box?.append(h('div', { class: 'dropping' }, h('span', {}, svg('up', 20), t(where === '.work' ? 'file.drop_here' : 'list.drop'))))
}
addEventListener('dragover', (e) => { if (!e.dataTransfer?.types.includes('Files')) return; e.preventDefault(); dragOver(e.target) })
addEventListener('dragleave', (e) => { if (!e.relatedTarget) dragOver(null) })
addEventListener('drop', (e) => {
  if (!e.dataTransfer?.files.length) return
  e.preventDefault()
  const part = dropPart(e.target), files = [...e.dataTransfer.files]
  dragOver(null)
  if (S && U.tab === 'parts' && !OVER.length) takeFiles(files, part)
})
