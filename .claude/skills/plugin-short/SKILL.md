---
name: plugin-short
description: Makes or corrects the short vertical video that opens a plugin's page in tting-os - its first line (`short.title`), the steps it shows, filming it in seven languages, looking at the result and releasing it. Use it when a plugin gets a page, when its screen changes enough that the video is out of date, when `npm run harness -- check` says `no_short`, or when someone says a video is dull, too fast, unreadable or wrong. Not for videos to post on social media with a voice, and not for the pictures alone (`make.mjs --only pictures`).
---

# The short video of a plugin's page

The video is 1080 × 1920, has no sound, and is made from what the page already has. You do not edit it. You change what it is made from and film again.

| In the video | Where it comes from |
|---|---|
| The first picture, 2.4 seconds | `short.title` in `about/<lang>.json`, over the plugin's screen as it is when opened |
| One part per step, 3.4 to 6 seconds | `steps` of `about/about.json`: the step's `title` on top, and the `go` of its picture in `scripts/about/<id>.mjs` done on the real screen |
| The end, 1.6 seconds | the plugin's icon and name, and the first line once more |
| Cursor, zoom, colours | `scripts/about/film.mjs`, the same for every plugin |

## 1. The first line

It is also the still picture people see before it plays, in the list of plugins and on the page, so it has to work alone.

- Say what the reader gets, not what the plugin has. 「말하듯 적으면 가계부가 정리돼요」, not 「AI 가계부 플러그인」.
- No greeting, no "introducing", no name of the plugin: the name is right above it.
- One thought. It has to fit two lines, three at most: about 20 letters in Korean, Japanese or Chinese, 40 in the others.
- Nothing the video does not show, and no number unless it is on the screen.
- Write it anew in each of the seven languages. Do not translate word for word.

## 2. The steps

- Two to four. One step says and shows one thing.
- Together they are the first case from its start to its result: what the person puts in, what they press, what comes out.
- The title says what the person does or gets, in one sentence of the reader's language. There is no voice: the title and the screen have to be enough.
- `go` in `scripts/about/<id>.mjs` does the step the way a person would: `fill`, `click`, `selectOption`. Something written straight into the page is not seen being done.
- A step that begins with the same presses as the one before continues from there; the presses are not shown twice.
- Wait for the result (`waitFor`), never for a number of seconds. Waiting is cut out of the video.
- The steps are done in a window 480 wide, then 640, then as wide as the picture. When it says that a step failed at 480, look why: a narrow window of tting-os has the same problem.

## 3. Film

```bash
export TTM_APP=../tting-os/apps
node scripts/about/make.mjs <id> --lang ko --local --only video   # one language first
node scripts/about/make.mjs <id> --local --only video --keep      # then all seven
```

`--local` films `plugins/<id>` as it is now. Leave it out for a released plugin. The files are `dist/about/<id>/<id>-short-<lang>.mp4`.

## 4. Look at it

```bash
ffmpeg -y -i dist/about/<id>/<id>-short-ko.mp4 -vf "fps=1,scale=300:-1,tile=6x4" -frames:v 1 dist/about/<id>/look-ko.png
```

Open the sheet of every language and correct what you find.

| Look for | Correct it in |
|---|---|
| The first picture is an empty or loading screen | `seed` of `scripts/about/<id>.mjs`: it needs sample data that fills the first screen. When the first step has to begin on the empty screen, `opens: 'result'` in its picture opens the video with what that step ends with |
| A line in three rows, a word cut in two, two texts on top of each other | the text of that language |
| The result of a step is outside the picture | `clip` of that step's picture |
| Two steps that look the same, or one where nothing changes | `steps` and its `go` |
| It is longer than 25 seconds | fewer steps |
| A real company, person, address or price | `scripts/about/samples/<lang>.json`: everything is made up. The video says "Example data" all the time |
| A step says what is not on the screen | the text, not the screen |

Do not add glow, particles, purple gradients or bouncing: every plugin's video is drawn in one way so that they look like one shop. A change of the way itself goes into `film.mjs` and means that every plugin is filmed again.

## 5. Release

```bash
node scripts/about/publish.mjs <id>
```

It refuses a page without all seven videos, and takes the pictures from the last release when you filmed only the video. The app shows it once the registry is signed, a few minutes later.
