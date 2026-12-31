// The short of an article: its scenes one after another, each with its narration when there is one.
function player(d, { onplay = () => {}, onprogress = () => {} } = {}) {
  let n = 0, playing = false, offset = 0, from = 0, timer = null, poster = !!d.poster, mute = false
  const at = d.scenes.map((_, i) => d.scenes.slice(0, i).reduce((a, s) => a + s.duration_ms, 0))
  const total = d.duration_ms
  const stage = h('div', { class: 'stage paused' })
  const audio = h('audio', { preload: 'auto', onended: next })
  const toggle = h('button', { class: 'btn play', type: 'button', id: 'play', onclick: () => (playing ? pause() : play()) })
  const time = h('span', { class: 'num sub' })
  const parts = d.scenes.map((s, i) => h('button', { type: 'button', class: 'part', style: `flex-grow:${s.duration_ms}`, 'aria-label': t('short.scene', { n: i + 1 }), title: s.heading || null, onclick: () => { stop(); load(i); play() } }, h('i')))
  const lines = h('details', { class: 'script' }, h('summary', {}, t('short.script')), h('ol', {}, d.scenes.map((s) => h('li', {}, s.narration))))

  /** The sound of the scene sets its time. Without one, or when it cannot be played, the clock does. */
  const heard = () => !mute && d.scenes[n].audio
  const inScene = () => (heard() ? audio.currentTime * 1000 : offset + (playing ? performance.now() - from : 0))
  function show() {
    const now = at[n] + (poster ? 0 : Math.min(inScene(), d.scenes[n].duration_ms))
    time.textContent = `${clock(now)} / ${clock(total)}`
    parts.forEach((p, i) => { p.firstChild.style.width = `${i < n ? 100 : i > n || poster ? 0 : Math.min(100, (inScene() / d.scenes[i].duration_ms) * 100)}%` })
    if (playing) { onprogress(Math.round((now / total) * 100)); requestAnimationFrame(show) }
  }
  const draw = () => { stage.innerHTML = poster ? d.poster : d.scenes[n].svg }
  const label = () => toggle.replaceChildren(svg(playing ? 'pause' : 'play'), t(playing ? 'short.pause' : 'short.play'))
  function load(i, asPoster = false) {
    n = i
    offset = 0
    poster = asPoster && !!d.poster
    audio.removeAttribute('src')
    if (heard()) audio.src = d.scenes[i].audio
    draw()
    label()
    show()
  }
  function play() {
    if (playing) return
    if (poster) { poster = false; draw() }
    playing = true
    label()
    stage.classList.remove('paused')
    const s = d.scenes[n]
    if (heard()) audio.play().catch(unheard)
    else { from = performance.now(); timer = setTimeout(next, Math.max(0, s.duration_ms - offset)) }
    onplay()
    show()
  }
  function unheard(e) {
    if (e.name === 'AbortError') return
    pause()
    if (e.name === 'NotAllowedError') return
    mute = true
    audio.removeAttribute('src')
    play()
  }
  function pause() {
    if (!playing) return
    if (!heard()) offset += performance.now() - from
    clearTimeout(timer)
    audio.pause()
    playing = false
    stage.classList.add('paused')
    label()
    show()
  }
  const stop = () => { pause(); offset = 0 }
  function next() {
    if (n + 1 < d.scenes.length) { clearTimeout(timer); playing = false; load(n + 1); play() } else { onprogress(100); stop(); load(0, true) }
  }
  load(0, true)
  return { el: h('div', { class: 'player' }, stage, h('div', { class: 'parts' }, parts), h('div', { class: 'controls' }, toggle, time), audio, lines), play, pause, stop, playing: () => playing }
}
