// Pictures drawn for the sample items. A photo is a data URL or `art:<name>`; an item without one shows its first letter.
const ART = {
  soap: '<path d="M18 14h9v6h-9z" fill="#4b6bd6"/><path d="M20 9h11v4h-4v3h-7z" fill="#36509f"/><path d="M15 22c0-2 2-3 4-3h8c2 0 4 1 4 3v18c0 2-1 3-3 3H18c-2 0-3-1-3-3z" fill="#8fd0a8"/><path d="M15 27h16v10H15z" fill="#f7fbf4"/><circle cx="23" cy="32" r="3" fill="#f2c14e"/><circle cx="36" cy="17" r="2.5" fill="#bfe0f7"/><circle cx="39" cy="24" r="1.7" fill="#bfe0f7"/>',
  sponge: '<rect x="8" y="24" width="28" height="13" rx="3" fill="#f5cf58"/><rect x="8" y="24" width="28" height="5" rx="2.5" fill="#54a878"/><rect x="13" y="12" width="28" height="13" rx="3" fill="#f7a6b4"/><rect x="13" y="12" width="28" height="5" rx="2.5" fill="#d8627c"/><circle cx="17" cy="33" r="1.2" fill="#d9ad2c"/><circle cx="25" cy="32" r="1.5" fill="#d9ad2c"/><circle cx="31" cy="34" r="1" fill="#d9ad2c"/><circle cx="24" cy="21" r="1.2" fill="#dc8494"/><circle cx="33" cy="21" r="1.4" fill="#dc8494"/>',
  glove: '<path d="M17 43V28l-6-7c-1.500-2 1-4 3-2.500l4 3.500V9.500c0-3 4-3 4 0V19h1V7.500c0-3 4-3 4 0V19h1V9.500c0-3 4-3 4 0V21h1v-7c0-3 4-3 4 0v14c0 4-2 6-3 8v7z" fill="#f08a5d"/><path d="M16 39h19v5H16z" fill="#c9623a"/>',
  cup: '<path d="M17 8h18l-2 14H19z" fill="#e8dccb"/><path d="M14 15h20l-3 28H17z" fill="#fffaf2" stroke="#d8c7af"/><path d="M15.200 24h17.600l-1.300 10H16.500z" fill="#c98b5a"/><rect x="12.500" y="12.500" width="23" height="3.500" rx="1.700" fill="#d9c5a7"/>',
  towel: '<path d="M27 12h12v27H27z" fill="#eef2f5"/><path d="M27 12h12v27l-3-2-3 2-3-2-3 2z" fill="#dfe7ee"/><rect x="10" y="9" width="20" height="32" rx="9" fill="#fff" stroke="#cbd6df"/><ellipse cx="20" cy="14" rx="9.500" ry="4.500" fill="#e7edf2" stroke="#cbd6df"/><ellipse cx="20" cy="14" rx="3.500" ry="1.700" fill="#b98d62"/><path d="M14 26c3-2 5 2 8 0M14 33c3-2 5 2 8 0" stroke="#9cc3dd" fill="none" stroke-width="1.500"/>',
  bag: '<path d="M12 16h24l2 25H10z" fill="#d7ecf8" stroke="#a7cde4"/><path d="M17 16c0-9 14-9 14 0" fill="none" stroke="#7fb4d3" stroke-width="2"/><path d="M15 23h18v10H15z" fill="#5a9cc4"/><path d="M18 28h12" stroke="#fff" stroke-width="2"/>',
  wipes: '<rect x="7" y="21" width="34" height="20" rx="4" fill="#79c3c9"/><rect x="14" y="17" width="20" height="8" rx="3" fill="#f4fbfb" stroke="#a9d9dc"/><path d="M20 18c0-6 3-9 7-10 0 4 3 5 1 10z" fill="#fff" stroke="#c4dfe1"/><path d="M13 31h22M13 35h14" stroke="#e9f7f8" stroke-width="2"/>',
  wash: '<path d="M14 13h17l4 6v21c0 2-1 3-3 3H13c-2 0-3-1-3-3V19z" fill="#c7b2ea"/><path d="M25 7h7v7h-7z" fill="#8662c2"/><path d="M14 25h17v11H14z" fill="#faf7ff"/><path d="M22.500 27c2 2.500 3 3.500 3 5a3 3 0 0 1-6 0c0-1.500 1-2.500 3-5z" fill="#8662c2"/>',
  trash: '<path d="M15 17c-6 6-7 16-4 24 8 3 18 3 26 0 3-8 2-18-4-24z" fill="#59636e"/><path d="M15 17c3 2 15 2 18 0l4-7-7 2-6-4-6 4-7-2z" fill="#75818d"/><path d="M15 17c4 2 14 2 18 0" stroke="#e6c15c" stroke-width="2.500" fill="none"/><path d="M17 26c-1 4-1 8 0 11" stroke="#87939f" stroke-width="2" fill="none"/>',
  cloth: '<path d="M8 32l16-7 16 7-16 8z" fill="#8bb7e8"/><path d="M8 26l16-7 16 7-16 8z" fill="#fff" stroke="#c4d6ea"/><path d="M8 20l16-7 16 7-16 8z" fill="#f3a9a0"/><path d="M14 17.500l16 7.200M20 15l16 7" stroke="#fff" stroke-width="1.500"/>',
  straw: '<path d="M16 22l-3-14M21 22L20 6M27 22l2-15M31 22l5-13" stroke="#e2747e" stroke-width="3" stroke-linecap="round"/><path d="M18.500 22l-1-14M24 22V6M29 22l4-14" stroke="#5fae9b" stroke-width="3" stroke-linecap="round"/><path d="M12 20h24l-2 23H14z" fill="#f6dfa5" stroke="#dcbf77"/><path d="M13.500 27h21l-.7 8H14.200z" fill="#e2a63f"/>',
}
// Photos stay out of `state`: an item carries `p:<item>:<revision>`, and the picture is asked for once.
const photos = new Map()
let photoQueue = null
function loadPhoto(key) {
  if (photos.has(key)) return Promise.resolve(photos.get(key))
  photoQueue ??= { ids: new Set(), done: new Promise((r) => setTimeout(r, 20)).then(async () => {
    const ids = [...photoQueue.ids]
    photoQueue = null
    return (await call('photos', { ids }).catch(() => ({ photos: {} }))).photos
  }) }
  const id = Number(key.split(':')[1])
  photoQueue.ids.add(id)
  return photoQueue.done.then((got) => { const url = got[id] ?? ''; if (url) photos.set(key, url); return url })
}
const TILES = 6
/** The picture of an item, `size` pixels wide. */
function photo(item, size = 40, cls = '') {
  const src = item?.photo ?? ''
  const box = h('span', { class: `photo ${cls}`, style: `--s:${size}px`, 'aria-hidden': 'true' })
  if (src.startsWith('art:') && ART[src.slice(4)]) box.innerHTML = `<svg viewBox="0 0 48 48">${ART[src.slice(4)]}</svg>`
  else if (src.startsWith('data:image/')) box.append(h('img', { src, alt: '' }))
  else if (src.startsWith('p:')) loadPhoto(src).then((url) => { if (url) box.replaceChildren(h('img', { src: url, alt: '' })) })
  else {
    const name = String(item?.name ?? '').trim()
    const tone = [...name].reduce((n, c) => (n * 31 + c.codePointAt(0)) % 997, 7) % TILES
    box.classList.add('letter', `tone${tone}`)
    box.append([...name][0]?.toUpperCase() ?? '?')
  }
  return box
}
