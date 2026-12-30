// Pictures: chosen or dropped files, made small enough, kept by the server, and shown from there.
const PHOTOS = new Map()
const PICTURES = 'image/png,image/jpeg,image/webp,image/gif'
const SHEETS = '.xlsx,.xls,.xlsm,.csv,.tsv'
const WIDE = 1600, TALL = 12000
/** Coupang takes no product picture smaller than 500 pixels. */
const SMALL = 600
const THUMB = 160

function chooseFiles(accept, multiple = false) {
  return new Promise((resolve) => {
    const box = h('input', { type: 'file', accept, multiple, style: 'display:none' })
    box.addEventListener('cancel', () => { box.remove(); resolve([]) })
    box.addEventListener('change', () => { box.remove(); resolve([...box.files]) })
    document.body.append(box)
    box.click()
  })
}
/** A file the server has to read: the app copies it into the plugin's folder first. */
async function sendFile(accept) {
  const files = (await chooseFiles(accept)).slice(0, 1)
  return files.length ? (await request('import_files', { files, x: 0, y: 0 })).items?.[0]?.path : null
}
const dataOf = (file) => new Promise((resolve, reject) => {
  const r = new FileReader()
  r.onload = () => resolve(r.result)
  r.onerror = () => reject(new Error('error.photo'))
  r.readAsDataURL(file)
})
function imageOf(data) {
  return new Promise((resolve, reject) => {
    const img = new Image()
    img.onload = () => resolve(img)
    img.onerror = () => reject(new Error('error.photo'))
    img.src = data
  })
}
function paper(w, height) {
  const c = document.createElement('canvas')
  c.width = Math.max(1, Math.round(w)); c.height = Math.max(1, Math.round(height))
  const g = c.getContext('2d', { willReadFrequently: true })
  g.fillStyle = '#fff'; g.fillRect(0, 0, c.width, c.height)
  g.imageSmoothingQuality = 'high'
  return [c, g]
}
/** The part of a picture that fills a box of this shape. */
function coverDraw(g, img, x, y, w, height) {
  const iw = img.naturalWidth || img.width, ih = img.naturalHeight || img.height, k = Math.max(w / iw, height / ih)
  g.drawImage(img, (iw - w / k) / 2, (ih - height / k) / 2, w / k, height / k, x, y, w, height)
}
/** Keeps a drawn picture and returns its number. */
async function keepCanvas(c) {
  const [small, g] = paper(THUMB, THUMB)
  coverDraw(g, c, 0, 0, THUMB, THUMB)
  const thumb = small.toDataURL('image/jpeg', 0.8)
  const { id } = await call('photos.add', { data: c.toDataURL('image/jpeg', 0.92), w: c.width, h: c.height, thumb })
  PHOTOS.set(id, { id, w: c.width, h: c.height, thumb })
  return id
}
async function keepData(data) { return keepImage(await imageOf(data)) }
function keepImage(img) {
  const iw = img.naturalWidth || img.width, ih = img.naturalHeight || img.height
  const k = Math.min(Math.max(1, SMALL / Math.min(iw, ih)), WIDE / iw, TALL / ih)
  const [c, g] = paper(iw * k, ih * k)
  g.drawImage(img, 0, 0, c.width, c.height)
  return keepCanvas(c)
}
/** Keeps several pictures. One that cannot be read is told and left out. */
async function keepAll(list, read, done) {
  const ids = []
  let failed = null
  for (const one of list) {
    try { ids.push(await keepData(await read(one))) } catch (e) { failed = e }
    done?.(ids)
  }
  if (failed) toast(errorText(failed), 'error')
  return ids
}
const keepFiles = (files) => keepAll(files, dataOf)
const keepUrls = (urls, done) => keepAll(urls, async (url) => (await call('photos.fetch', { url })).data, done)
const openDropped = async (x) => (await call('photos.open', { path: x.path })).data
const keepDropped = (items) => keepAll(items, openDropped)

/** Reads the small pictures the screen does not have yet. */
async function knowPhotos(ids) {
  const missing = [...new Set(ids)].filter((id) => id && !PHOTOS.has(id))
  if (missing.length) for (const p of (await call('photos.thumbs', { ids: missing })).photos) PHOTOS.set(p.id, p)
}
const FULL = new Map()
/** The whole picture, ready to draw. */
function fullPhoto(id) {
  if (!FULL.has(id)) FULL.set(id, call('photos.get', { id }).then((r) => imageOf(r.data)).catch((e) => { FULL.delete(id); throw e }))
  return FULL.get(id)
}
const thumbSrc = (src, cls = 'thumb', alt = '') => src ? h('img', { class: cls, src, alt }) : h('span', { class: cls + ' ph', 'aria-hidden': 'true' }, svg('package', 18))
const thumbOf = (id, cls, alt) => thumbSrc(PHOTOS.get(id)?.thumb, cls, alt)
