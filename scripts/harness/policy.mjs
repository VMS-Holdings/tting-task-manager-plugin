// What a plugin's screen may load and where it may send: the same header the apps give each file of a plugin
// (`frame_policy` in apps/src/modules/plugins/src/access.rs of both). A screen that needs more stops working in the app, so it is
// opened with this here too.

/** `api.example.com`, `*.example.com` or `*`. Anything else would write into the header, and is left out. */
const HOST = /^(\*|(\*\.)?[a-z0-9]([a-z0-9-]*[a-z0-9])?(\.[a-z0-9]([a-z0-9-]*[a-z0-9])?)*)$/i
const LOCAL = ['localhost', '127.0.0.1']

/** What `permissions.network` comes to in a policy. */
function places(network) {
  const out = []
  for (const host of network.filter((h) => HOST.test(h))) {
    if (host === '*') out.push('https:', 'wss:')
    else if (!LOCAL.includes(host)) out.push(`https://${host}`, `wss://${host}`)
    if (host === '*' || LOCAL.includes(host)) for (const l of host === '*' ? LOCAL : [host]) out.push(`http://${l}:*`, `ws://${l}:*`)
  }
  return [...new Set(out)].map((p) => ` ${p}`).join('')
}

/** A plugin with `harness` keeps its scripts in files. Without it, scripts written in the page run as well. */
export function framePolicy({ harness, permissions }) {
  const to = places(permissions?.network ?? [])
  return [
    "default-src 'none'",
    harness ? "script-src 'self' 'wasm-unsafe-eval'" : `script-src 'self' 'unsafe-inline' 'unsafe-eval' blob:${to}`,
    `style-src 'self' 'unsafe-inline'${harness ? '' : to}`,
    `font-src 'self' data:${harness ? '' : to}`,
    `img-src 'self' data: blob:${to}`,
    `media-src 'self' data: blob:${to}`,
    `connect-src 'self' data: blob:${to}`,
    "frame-src 'self' data: blob:",
    "worker-src 'self' blob:",
    "object-src 'none'",
    "base-uri 'none'",
    "form-action 'none'",
    "webrtc 'block'",
  ].join('; ')
}
