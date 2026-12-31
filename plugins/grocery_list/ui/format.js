// What the screen and the widgets write the same way.
const what = (x) => [x.name, x.qty].filter(Boolean).join(' ')
/** How far a thing is from running out, by the days left that the server counted. */
const whenText = (d) => d.left < 0 ? t('due.past', { n: -d.left }) : d.left ? t('due.left', { n: d.left }) : t('due.today')
