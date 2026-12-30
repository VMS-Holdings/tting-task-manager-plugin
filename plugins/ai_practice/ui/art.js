// Every picture of the plugin, drawn from a few shapes. Grounds follow the theme through CSS variables (--ga … --gk); the picture names its own ground --gr.
const { picture, lineArt, helperFace, testArt, finishArt } = (() => {
const INK = '#2A2F5B', PAPER = '#FFFFFF', EDGE = '#D5D9EE', INDIGO = '#4B57C8', SOFT = '#B9C0F0', CORAL = '#EF7B63', SUN = '#F5B942', MINT = '#43B88C', SKY = '#6FB4E8', PINK = '#E58BB0'
const SKIN = ['#F2C6A5', '#D99B73', '#8D5B3F', '#F6D3B8']
const R = (x, y, w, h, r, f, more = '') => `<rect x="${x}" y="${y}" width="${w}" height="${h}" rx="${r}" fill="${f}" ${more}/>`
const C = (x, y, r, f, more = '') => `<circle cx="${x}" cy="${y}" r="${r}" fill="${f}" ${more}/>`
const P = (d, f, more = '') => `<path d="${d}" fill="${f}" ${more}/>`
const L = (d, c, w = 4, more = '') => `<path d="${d}" fill="none" stroke="${c}" stroke-width="${w}" stroke-linecap="round" stroke-linejoin="round" ${more}/>`
const G = (x, y, s, inner, turn = 0) => `<g transform="translate(${x} ${y}) rotate(${turn}) scale(${s})">${inner}</g>`

const HAIR = {
  short: (c) => P('M-19 -14C-22 -38 -8 -42 4 -40C18 -39 22 -28 19 -13C15 -22 8 -26 -4 -26C-12 -26 -17 -21 -19 -14Z', c),
  bob: (c) => P('M-22 4C-28 -30 -14 -42 1 -42C18 -42 27 -28 22 4C18 8 13 6 13 2L13 -18C4 -20 -6 -24 -10 -28C-12 -22 -14 -18 -14 -12L-13 2C-13 6 -18 8 -22 4Z', c),
  bun: (c) => C(2, -44, 9, c) + P('M-19 -12C-23 -36 -10 -40 2 -40C16 -40 22 -30 19 -12C14 -24 6 -27 0 -27C-8 -27 -16 -22 -19 -12Z', c),
  curly: (c) => [[-15, -28, 9], [-5, -36, 10], [8, -36, 10], [17, -27, 8], [-19, -17, 6], [20, -16, 6]].map(([x, y, r]) => C(x, y, r, c)).join(''),
  side: (c) => P('M-18 -10C-24 -34 -8 -43 8 -40C22 -37 22 -20 18 -10C18 -20 14 -26 10 -29C2 -24 -10 -24 -15 -26C-17 -21 -18 -16 -18 -10Z', c),
}
/** A bust. `arm`: paths from the shoulders, each ending in a hand. `mood`: smile, cross or talk. */
function person({ skin = 0, hair = 'short', color = INK, top = INDIGO, mood = 'smile', arm = [], tie = null, glasses = false, headset = false }) {
  const tone = SKIN[skin]
  const mouth = mood === 'cross' ? L('M-5 -1Q0 -6 5 -1', '#7A3B2E', 2.2) + L('M-11 -20L-4 -17M11 -20L4 -17', color, 2.4)
    : mood === 'talk' ? P('M-5 -5Q0 4 5 -5Z', '#8E3B34') : L('M-5 -5Q0 1 5 -5', '#7A3B2E', 2.2)
  return P('M-42 88C-43 42 -30 24 0 24C30 24 43 42 42 88Z', top)
    + P('M-9 6H9V24C9 33 -9 33 -9 24Z', tone, 'style="filter:brightness(.9)"') + P('M-13 24L0 42L13 24', PAPER) + P('M-9 22C-9 33 9 33 9 22Z', tone, 'style="filter:brightness(.9)"')
    + (tie ? P('M-4 36H4L6 62L0 70L-6 62Z', tie) : '')
    + C(-18, -11, 4, tone) + C(18, -11, 4, tone) + R(-18, -34, 36, 44, 18, tone)
    + C(-7, -12, 2.1, INK) + C(7, -12, 2.1, INK) + mouth + HAIR[hair](color)
    + (glasses ? `<g fill="none" stroke="${INK}" stroke-width="1.8"><circle cx="-7.5" cy="-12" r="6"/><circle cx="7.5" cy="-12" r="6"/><path d="M-1.5 -12H1.5"/></g>` : '')
    + (headset ? L('M-20 -12C-22 -46 22 -46 20 -12', INK, 3.4) + R(-24, -18, 8, 15, 4, CORAL) + L('M-20 -4C-18 6 -10 6 -7 4', INK, 2.6) : '')
    + arm.map(([d, x, y]) => L(d, top, 14, 'style="filter:brightness(.92)"') + C(x, y, 7.5, tone)).join('')
}
const lines = (x, y, widths, c = EDGE, gap = 11, h = 5) => widths.map((w, i) => R(x, y + i * gap, w, h, h / 2, c)).join('')
const sheet = (w, h, inner = '') => R(0, 0, w, h, 7, PAPER) + inner
const bubble = (w, h, f, inner = '', tail = 'l') => R(0, 0, w, h, 12, f) + (tail === 'l' ? P(`M14 ${h - 2}V${h + 13}L30 ${h - 2}Z`, f) : tail === 'r' ? P(`M${w - 14} ${h - 2}V${h + 13}L${w - 30} ${h - 2}Z`, f) : '') + inner
const spark = (c = SUN) => P('M0 -13C1.6 -4 4 -1.6 13 0C4 1.6 1.6 4 0 13C-1.6 4 -4 1.6 -13 0C-4 -1.6 -1.6 -4 0 -13Z', c)
const tick = (c = MINT, r = 12) => C(0, 0, r, c) + L(`M${-r * 0.42} 0.5L${-r * 0.1} ${r * 0.36}L${r * 0.45} ${-r * 0.32}`, PAPER, r * 0.22)
const laptop = (inner = '') => R(-52, -70, 104, 70, 7, INK) + R(-46, -64, 92, 58, 4, PAPER) + inner + P('M-66 0H66L60 9H-60Z', '#C9CEE8')
const plant = () => P('M-13 0H13L10 26H-10Z', CORAL) + L('M0 0V-26M0 -8C-4 -20 -16 -22 -20 -22M0 -12C4 -26 14 -28 20 -30', MINT, 5)
const mug = (c = CORAL) => R(-9, -18, 18, 18, 4, c) + L('M9 -13C17 -14 17 -4 9 -5', c, 3)
const desk = (y) => R(-300, y, 960, 80, 0, 'var(--gr)') + R(-300, y, 960, 80, 0, PAPER, 'opacity=".55"') + R(-300, y, 960, 5, 0, PAPER)

const ART = {
  basics: () => G(64, 46, 1, bubble(232, 132, PAPER, '', 'l'))
    + [[82, 62, INDIGO], [184, 62, CORAL], [82, 118, SUN], [184, 118, MINT]].map(([x, y, c], i) => R(x, y, 94, 46, 8, c) + C(x + 20, y + 23, 10, '#fff', 'opacity=".32"') + (i === 0 ? C(x + 20, y + 20, 4, '#fff') + P(`M${x + 13} ${y + 30}C${x + 13} ${y + 24} ${x + 27} ${y + 24} ${x + 27} ${y + 30}Z`, '#fff') : i === 1 ? C(x + 20, y + 23, 4.5, '#fff') : i === 2 ? L(`M${x + 16} ${y + 23}L${x + 19} ${y + 26}L${x + 25} ${y + 19}`, '#fff', 2.6) : R(x + 15, y + 18, 10, 10, 2, '#fff')) + lines(x + 38, y + 15, [42, 28], 'rgba(255,255,255,.8)', 11, 5)).join('')
    + G(312, 44, 1.5, spark()) + G(334, 74, 0.8, spark(CORAL)) + G(38, 176, 0.9, spark(INDIGO)),
  mail: () => G(112, 116, 1.05, person({ skin: 0, hair: 'bob', color: '#4A2E2A', top: MINT, headset: true, arm: [['M34 50C44 66 34 72 18 72', 14, 72]] })) + desk(196)
    + G(196, 58, 1, R(0, 22, 128, 88, 9, SOFT) + R(14, -14, 100, 84, 6, PAPER) + lines(28, 2, [50, 72, 72, 44]) + P('M0 40V101C0 106 4 110 9 110H119C124 110 128 106 128 101V40L64 82Z', INDIGO) + L('M4 106L48 70M124 106L80 70', '#3A45AE', 3))
    + G(318, 58, 1, C(0, 0, 15, CORAL) + L('M0 -7V2M0 7.5V7.6', '#fff', 4)),
  thread: () => [0, 1, 2, 3].map((i) => G(44 + i * 7, 34 + i * 36, 1, R(0, 0, 132, 46, 8, PAPER) + C(20, 23, 10, [CORAL, SUN, SKY, MINT][i]) + lines(38, 14, [76 - i * 8, 58 + i * 6], EDGE, 12, 5))).join('')
    + L('M208 112H236M226 101L237 112L226 123', INDIGO, 6) + G(252, 62, 1, bubble(82, 88, INDIGO, [0, 1, 2].map((i) => C(16, 22 + i * 22, 4, SUN) + R(26, 19 + i * 22, [42, 34, 44][i], 6, 3, '#fff')).join(''), 'l')) + G(334, 48, 0.9, spark()),
  copy: () => [[36, 78, -6, SKY, 'M26 58L46 34L66 58Z'], [132, 52, 0, INDIGO, ''], [232, 78, 6, SUN, 'M30 34H62V58H30Z']].map(([x, y, t, c, d], i) => G(x, y, 1, R(0, 0, 94, 124, 8, PAPER) + R(9, 9, 76, 58, 5, c, i === 1 ? '' : 'opacity=".55"') + (d ? P(d, PAPER) : G(47, 38, 1.5, spark(SUN))) + lines(12, 80, [62, 52, 34], i === 1 ? SOFT : EDGE, 12, 5), t)).join('') + G(222, 56, 1.1, tick(MINT, 14)) + G(48, 40, 0.9, spark(CORAL)) + G(316, 50, 0.8, spark(INDIGO)),
  doc: () => G(72, 40, 1, sheet(112, 150, lines(14, 16, [54], INDIGO, 10, 8) + lines(14, 38, [84, 78, 84, 50]) + R(14, 88, 84, 44, 5, '#E9ECFB') + R(24, 110, 10, 16, 2, SKY) + R(42, 100, 10, 26, 2, INDIGO) + R(60, 94, 10, 32, 2, CORAL) + R(78, 104, 10, 22, 2, SUN)), -6)
    + G(186, 66, 1, R(0, 0, 60, 54, 6, SUN) + lines(10, 12, [38, 30, 36], 'rgba(42,47,91,.4)', 11, 4), 7) + G(256, 54, 1, R(0, 0, 60, 54, 6, PINK) + lines(10, 12, [30, 38, 22], 'rgba(42,47,91,.4)', 11, 4), -5) + G(214, 134, 1, R(0, 0, 60, 54, 6, SKY) + lines(10, 12, [38, 26, 34], 'rgba(42,47,91,.4)', 11, 4), -3)
    + G(302, 128, 1, R(-7, 0, 14, 58, 2, INDIGO) + P('M-7 58H7L0 76Z', '#F2C6A5') + P('M-2.5 69.5H2.5L0 76Z', INK) + R(-7, -10, 14, 12, 4, CORAL), 28),
  meeting: () => R(224, 22, 104, 66, 6, PAPER) + [0, 1, 2].map((i) => G(240, 38 + i * 17, 0.55, tick(i < 2 ? MINT : EDGE)) + R(254, 35 + i * 17, 56 - i * 10, 5, 2.5, EDGE)).join('')
    + G(84, 110, 0.95, person({ skin: 1, hair: 'curly', color: '#2D2327', top: CORAL, mood: 'talk' })) + G(180, 104, 0.95, person({ skin: 0, hair: 'side', color: '#6B4A35', top: INDIGO, glasses: true })) + G(276, 112, 0.95, person({ skin: 3, hair: 'bun', color: '#3B2B3F', top: SUN }))
    + P('M20 188C20 168 340 168 340 188V240H20Z', PAPER) + P('M20 188C20 168 340 168 340 188V194C340 176 20 176 20 194Z', EDGE)
    + G(100, 200, 1, R(-24, -8, 48, 28, 3, '#E9ECFB') + lines(-17, -2, [30, 22], SOFT, 9, 4), -5) + G(180, 208, 0.9, mug()) + G(262, 204, 1, R(-24, -8, 48, 28, 3, '#E9ECFB') + lines(-17, -2, [26, 32], SOFT, 9, 4), 6)
    + G(34, 28, 1, bubble(76, 40, PAPER, lines(13, 13, [50, 32], SOFT, 10, 5))),
  talk: () => R(150, 28, 178, 118, 8, PAPER) + R(150, 28, 178, 10, 4, INDIGO) + R(172, 100, 20, 30, 3, SOFT) + R(202, 84, 20, 46, 3, SKY) + R(232, 66, 20, 64, 3, INDIGO) + L('M172 86L212 68L242 52L300 50', CORAL, 4) + C(300, 50, 6, CORAL) + lines(266, 80, [44, 34, 40], EDGE, 13, 6)
    + G(92, 112, 1.12, person({ skin: 0, hair: 'side', color: '#38281F', top: CORAL, mood: 'talk', arm: [['M34 46C50 42 56 26 58 14', 58, 10]] }))
    + [196, 246, 296].map((x, i) => C(x, 206, 17, [INK, '#5B4031', '#2D2327'][i]) + P(`M${x - 30} 244C${x - 30} 222 ${x + 30} 222 ${x + 30} 244Z`, [SUN, MINT, SKY][i])).join('') + G(330, 178, 1, bubble(0, 0, 'none')) + G(306, 160, 1, bubble(40, 28, SUN, L('M16 11C16 4 25 5 24 11C24 14 20 14 20 17M20 21.5V21.6', INK, 2.8), 'l')),
  sheet: () => { let g = ''; for (let r = 0; r < 5; r++) for (let c = 0; c < 4; c++) g += R(46 + c * 46, 62 + r * 25, 43, 22, 2, r === 0 ? SOFT : c === 0 ? '#E9ECFB' : '#F6F7FD') + (r && !(r === 3 && c === 2) ? R(54 + c * 46, 71 + r * 25, 16 + ((r * 7 + c * 11) % 14), 4.5, 2, '#AEB5DA') : '')
    return R(34, 30, 208, 168, 9, PAPER) + R(46, 40, 26, 14, 4, INDIGO) + R(78, 40, 150, 14, 4, '#EEF0FB') + L('M87 47H92M97 44V50M100 47H94', INK, 1.6) + lines(108, 44.5, [70], INDIGO, 5, 5) + g + R(137, 136, 45, 24, 3, 'none', `stroke="${CORAL}" stroke-width="3.5"`) + L('M153 143L165 153M165 143L153 153', CORAL, 3.4)
      + G(262, 88, 1, R(0, 0, 74, 88, 9, PAPER) + R(12, 48, 11, 28, 2.5, MINT) + R(31, 34, 11, 42, 2.5, SUN) + R(50, 18, 11, 58, 2.5, INDIGO)) + G(292, 56, 1, bubble(52, 24, INDIGO, lines(10, 9.5, [32], '#fff', 5, 5), 'l')) },
  sales: () => G(102, 118, 1.08, person({ skin: 3, hair: 'bun', color: '#4A2E2A', top: INDIGO, mood: 'talk', arm: [['M34 48C48 66 62 66 72 64', 76, 63]] })) + G(258, 118, 1.08, person({ skin: 2, hair: 'short', color: '#1F1A1C', top: SUN, tie: null, arm: [['M-34 48C-48 66 -58 66 -66 64', -70, 63]] })) + desk(200)
    + G(56, 24, 1, bubble(82, 42, PAPER, P('M19 28L30 15L41 28Z', MINT) + lines(48, 14, [22, 16], EDGE, 10, 5))) + G(220, 22, 1, bubble(82, 42, PAPER, C(24, 21, 10, SUN) + L('M24 15V27M20.5 18H26C29 18 29 23 24 23', INK, 0) + lines(42, 14, [26, 18], EDGE, 10, 5), 'r')) + G(182, 60, 1, spark()),
  account: () => G(78, 30, 1, P('M0 0H104V158L91 148L78 158L65 148L52 158L39 148L26 158L13 148L0 158Z', PAPER) + lines(16, 18, [46], INDIGO, 10, 7) + [0, 1, 2, 3].map((i) => R(16, 42 + i * 18, 40 - (i % 2) * 10, 5, 2.5, EDGE) + R(72, 42 + i * 18, 18, 5, 2.5, i === 2 ? CORAL : SOFT)).join('') + L('M16 118H90', EDGE, 2) + R(16, 126, 26, 6, 3, INK) + R(64, 126, 26, 6, 3, INDIGO), -4)
    + G(208, 72, 1, R(0, 0, 84, 112, 11, INK) + R(11, 12, 62, 22, 5, '#CDEBDD') + lines(40, 20, [26], MINT, 5, 6) + [0, 1, 2].flatMap((r) => [0, 1, 2].map((c) => R(11 + c * 22, 44 + r * 21, 18, 15, 4, r === 2 && c === 2 ? CORAL : '#59609A'))).join(''))
    + [0, 1, 2].map((i) => `<ellipse cx="318" cy="${192 - i * 11}" rx="24" ry="8.5" fill="#D9982A"/><ellipse cx="318" cy="${188 - i * 11}" rx="24" ry="8.5" fill="${SUN}"/>`).join('') + G(306, 48, 0.9, tick(MINT, 17)),
  tech: () => G(180, 176, 1.75, laptop(lines(-38, -54, [18], CORAL, 9, 4.5) + lines(-16, -54, [34], SOFT, 9, 4.5) + lines(-30, -44, [26], INDIGO, 9, 4.5) + lines(0, -44, [18], EDGE, 9, 4.5) + lines(-30, -34, [40], MINT, 9, 4.5) + lines(-38, -24, [22], CORAL, 9, 4.5) + lines(-12, -24, [30], EDGE, 9, 4.5)))
    + G(40, 34, 1, R(0, 0, 70, 90, 6, SUN) + R(0, 0, 12, 90, 5, '#D9982A') + R(24, 18, 34, 7, 3, PAPER) + R(24, 32, 24, 5, 2.5, PAPER), -9)
    + G(304, 66, 1, [0, 45, 90, 135].map((a) => `<rect x="-6" y="-31" width="12" height="62" rx="4" fill="${INDIGO}" transform="rotate(${a})"/>`).join('') + C(0, 0, 22, INDIGO) + C(0, 0, 9, 'var(--gr)')) + G(300, 150, 0.8, spark(CORAL)),
  safety: () => G(68, 38, 1, sheet(128, 158, lines(16, 18, [60], INK, 10, 7) + lines(16, 42, [96, 88, 96]) + R(12, 78, 104, 19, 4, '#FCE3DD') + R(18, 85, 78, 5, 2.5, CORAL) + lines(16, 108, [90, 96, 54])), -4)
    + G(212, 112, 1, C(0, 0, 40, '#DDEBFA', 'opacity=".9"') + C(0, 0, 40, 'none', `stroke="${INK}" stroke-width="8"`) + L('M29 30L56 60', INK, 12) + L('M-13 -13L13 13M13 -13L-13 13', CORAL, 8))
    + G(298, 78, 1.15, P('M0 -36C14 -26 24 -25 33 -25V2C33 24 16 36 0 43C-16 36 -33 24 -33 2V-25C-24 -25 -14 -26 0 -36Z', INDIGO) + P('M0 -36C14 -26 24 -25 33 -25V2C33 24 16 36 0 43Z', '#3A45AE') + L('M-13 3L-3 13L15 -8', PAPER, 7)),
  made: () => G(94, 38, 1, R(0, 0, 150, 164, 12, INDIGO) + R(12, 0, 138, 156, 9, PAPER) + [22, 54, 86, 118].map((y) => R(-7, y, 24, 9, 4.5, SOFT)).join('') + lines(34, 24, [70], INDIGO, 10, 8) + lines(34, 46, [92, 80]) + R(34, 76, 92, 50, 7, '#E9ECFB') + C(56, 94, 8, SUN) + P('M38 122L66 98L84 114L98 104L122 122Z', MINT), -5)
    + G(276, 122, 1, R(-5, -8, 10, 76, 4, INK) + R(-5, -8, 10, 15, 4, SUN), 34) + G(298, 76, 1.7, spark()) + G(332, 110, 0.9, spark(CORAL)) + G(264, 52, 0.9, spark(INDIGO)),
}
const SCENE = {
  counter: () => R(30, 24, 90, 66, 6, '#fff', 'opacity=".7"') + L('M46 58L64 44L80 54L104 36', CORAL, 4) + G(104, 116, 1.08, person({ skin: 0, hair: 'bob', color: '#4A2E2A', top: MINT, arm: [['M34 50C42 68 50 72 58 72', 62, 72]] })) + G(262, 108, 1.16, person({ skin: 1, hair: 'short', color: '#2D2327', top: CORAL, mood: 'cross', arm: [['M-34 46C-46 40 -52 30 -54 18', -54, 14]] })) + R(16, 188, 180, 60, 6, INDIGO) + R(8, 180, 196, 12, 4, PAPER) + G(168, 180, 1, plant().replace(/M0 0V/, 'M0 0V')) + G(38, 180, 0.8, mug(SUN)),
  room: () => ART.meeting(),
  desk: () => R(212, 26, 110, 84, 6, '#fff', 'opacity=".75"') + R(264, 26, 6, 84, 0, 'var(--gr)') + R(212, 65, 110, 6, 0, 'var(--gr)') + G(150, 112, 1.12, person({ skin: 3, hair: 'side', color: '#6B4A35', top: SKY, glasses: true })) + desk(200) + G(150, 200, 1.05, R(-50, -64, 100, 64, 7, INK) + C(0, -32, 7, SOFT) + P('M-62 0H62L56 7H-56Z', '#C9CEE8')) + G(270, 200, 1, mug()) + G(56, 174, 1, plant()),
  phone: () => G(126, 116, 1.2, person({ skin: 1, hair: 'bun', color: '#2D2327', top: SUN, mood: 'talk', arm: [['M34 48C50 34 40 10 26 -4', 24, -8]] })) + G(155, 104, 1, R(-7, -18, 14, 34, 4, INK), 14) + desk(206) + G(218, 44, 1, bubble(104, 56, PAPER, lines(15, 14, [74, 58, 66], SOFT, 11, 5))) + L('M184 82C192 88 192 98 184 104M194 74C208 86 208 102 194 112', CORAL, 5) + G(280, 206, 1, R(-32, -14, 64, 14, 3, CORAL) + R(-28, -26, 58, 12, 3, INDIGO)),
  stage: () => ART.talk(),
  two: () => R(134, 28, 92, 60, 6, '#fff', 'opacity=".7"') + G(180, 58, 1.1, spark(SUN)) + G(94, 118, 1.14, person({ skin: 0, hair: 'side', color: '#38281F', top: INDIGO, mood: 'talk' })) + G(266, 118, 1.14, person({ skin: 2, hair: 'curly', color: '#1F1A1C', top: PINK })) + desk(200) + G(156, 208, 0.95, mug()) + G(206, 208, 0.95, mug(SUN)),
  site: () => [[24, 96], [44, 60], [272, 74], [304, 104]].map(([x, y], i) => R(x, y, 34, 124, 3, [SOFT, SKY, SOFT, SKY][i], 'opacity=".75"')).join('') + L('M212 190V36M196 48H316M212 36L316 48', SUN, 7) + L('M296 50V84', INK, 3) + R(284, 84, 24, 18, 3, CORAL) + [[90, 0, CORAL, 'short'], [184, 1, MINT, 'bob']].map(([x, sk, t, hr]) => G(x, 122, 1.1, person({ skin: sk, hair: hr, color: '#38281F', top: t, mood: x === 90 ? 'talk' : 'smile' }) + P('M-24 -22C-24 -48 24 -48 24 -22Z', SUN) + R(-29, -25, 58, 7, 3.5, '#D9982A') + R(-34, 58, 68, 8, 0, '#FBE7A8'))).join('') + desk(208) + G(300, 208, 1, P('M-14 0L0 -36L14 0Z', CORAL) + R(-20, -4, 40, 7, 3, CORAL) + P('M-8.5 -14H8.5L5.5 -22H-5.5Z', PAPER)),
  video: () => R(50, 26, 260, 160, 12, INK) + [[60, 36, 0, 'bob', '#4A2E2A', CORAL, 'smile', '#FFE9D6'], [184, 36, 1, 'short', '#2D2327', MINT, 'talk', '#DDEBFA'], [60, 110, 3, 'side', '#6B4A35', SUN, 'smile', '#E2F4EB'], [184, 110, 2, 'curly', '#1F1A1C', INDIGO, 'smile', '#FBE3EE']].map(([x, y, sk, hr, hc, t, m, bg], i) => `<svg x="${x}" y="${y}" width="116" height="66" viewBox="0 0 116 66">${R(0, 0, 116, 66, 6, bg)}${G(58, 34, 0.7, person({ skin: sk, hair: hr, color: hc, top: t, mood: m }))}</svg>${i === 1 ? R(x, y, 116, 66, 6, 'none', `stroke="${SUN}" stroke-width="3"`) : ''}`).join('') + desk(206) + P('M150 186H210L216 212H144Z', '#C9CEE8'),
}
const GROUND = { basics: 'a', mail: 'b', thread: 'i', copy: 'j', doc: 'c', meeting: 'd', talk: 'e', sheet: 'f', sales: 'g', account: 'h', tech: 'i', safety: 'j', made: 'k', counter: 'b', room: 'd', desk: 'a', phone: 'g', stage: 'e', two: 'c', site: 'h', video: 'i' }
/** A 3:2 picture. `shape` moves the soft circle behind it, so that two courses of one kind do not look the same. */
function picture(key, shape = 0, wide = false) {
  const draw = ART[key] ?? SCENE[key] ?? SCENE.two
  const g = GROUND[key] ?? 'c'
  const blob = [[84, 70, 96], [286, 190, 110], [196, 20, 100]][shape % 3]
  return `<svg class="pic" viewBox="${wide ? '-115 0 590 240' : '0 0 360 240'}" preserveAspectRatio="xMidYMid slice" aria-hidden="true" style="--gr:var(--g${g})">${R(-300, 0, 960, 240, 0, 'var(--gr)')}${C(blob[0], blob[1], blob[2], `var(--g${g}2)`)}${draw()}</svg>`
}
/** The four kinds of practice in lines, 48 wide. */
const LINE = {
  role: '<path d="M30 8H10a4 4 0 0 0-4 4v14a4 4 0 0 0 4 4h2v7l8-7h10a4 4 0 0 0 4-4V12a4 4 0 0 0-4-4Z"/><path d="M34 18h4a4 4 0 0 1 4 4v12a4 4 0 0 1-4 4h-1v6l-7-6h-7a4 4 0 0 1-3-1.500"/><path d="M13 16h14M13 22h8"/>',
  learn: '<path d="M36 26V12a5 5 0 0 0-5-5H11a5 5 0 0 0-5 5v24a5 5 0 0 0 5 5h14"/><path d="M13 16h16M13 23h16M13 30h8"/><path d="M36 30c.9 5 2 6.100 7 7-5 .9-6.100 2-7 7-.9-5-2-6.100-7-7 5-.9 6.100-2 7-7Z"/>',
  drill: '<circle cx="24" cy="24" r="18"/><circle cx="24" cy="24" r="11"/><circle cx="24" cy="24" r="4"/><path d="m27 21 12-12M36 6v6h6"/>',
  story: '<path d="M24 44V30"/><path d="M24 30c0-7-12-5-12-14V9M24 30c0-7 12-5 12-14V9"/><path d="m7 13 5-6 5 6M31 13l5-6 5 6"/><circle cx="24" cy="35" r="0.500"/>',
}
const lineArt = (key, size = 48) => `<svg class="lineart" width="${size}" height="${size}" viewBox="0 0 48 48" fill="none" stroke="currentColor" stroke-width="2.200" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${LINE[key]}</svg>`
const helperFace = (size = 56) => `<svg width="${size}" height="${size}" viewBox="0 0 56 56" aria-hidden="true">${C(28, 28, 28, 'var(--main-soft)')}${L('M28 9V15', INDIGO, 3)}${C(28, 8, 3, CORAL)}${R(12, 16, 32, 25, 10, INDIGO)}${R(16, 21, 24, 15, 7, PAPER)}${C(23, 28, 2.6, INK)}${C(33, 28, 2.6, INK)}${L('M25 32.5Q28 35 31 32.5', INK, 1.8)}${R(8, 25, 4, 9, 2, SOFT)}${R(44, 25, 4, 9, 2, SOFT)}</svg>`
const testArt = () => `<svg width="240" height="150" viewBox="0 0 240 150" aria-hidden="true">${[44, 120, 196].map((x, i) => `<circle cx="${x}" cy="44" r="25" fill="${i === 0 ? MINT : 'none'}" stroke="${i === 0 ? MINT : 'var(--line)'}" stroke-width="6"/>`).join('')}${L('M33 45L41 53L56 36', PAPER, 6)}${G(120, 100, 0.92, person({ skin: 0, hair: 'bun', color: '#38281F', top: INDIGO, arm: [['M-34 46C-52 38 -58 14 -62 -8', -63, -13]] }))}</svg>`
const finishArt = (ok = true) => `<svg class="finish" width="200" height="200" viewBox="0 0 200 200" aria-hidden="true">${ok ? [[30, 44, SUN], [172, 52, CORAL], [22, 140, SKY], [180, 142, PINK], [100, 8, INDIGO]].map(([x, y, c], i) => `<g class="bit" style="animation-delay:${0.35 + i * 0.06}s">${G(x, y, 1, i % 2 ? C(0, 0, 6, c) : spark(c))}</g>`).join('') : ''}<circle class="disc" cx="100" cy="104" r="66" fill="${ok ? 'var(--good)' : 'var(--bad)'}"/>${ok ? '<path class="stroke" d="M70 106L92 128L132 82" pathLength="1"/>' : '<path class="stroke" d="M78 82L122 126M122 82L78 126" pathLength="1"/>'}</svg>`
return { picture, lineArt, helperFace, testArt, finishArt }
})()
