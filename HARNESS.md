# Making plugins with the harness

The way from an idea to a plugin people use, and back again when they report something. Plugins look different from each
other and behave the same: the app's assistant can see and press every screen, reads and changes the same data as the
person, and asks before anything that cannot be taken back.

Plugins are made for **tting-os**, and tried and checked there. One whose screen is useful on its own runs in
**tting-task-manager** too. The two stay separate apps: tting-os has the desktop with widgets, windows and files,
tting-task-manager has the work with tasks. Which of them a plugin is for is decided [before it is built](#which-app).

What a manifest holds, how texts and permissions work and how plugins ask each other is in [CONTRIBUTING.md](./CONTRIBUTING.md).
Every command below is `npm run harness -- <command>`; without one it prints them all.

## Stages

A stage is over when what is in the last column is there. `harness/roles.json` names the role skills of the app that help at
each stage, and the ones that know the field of the plugin's `category`. Use them from the start, not only at the evaluation.

| Stage | Do | Over when |
|---|---|---|
| Plan | Write down who does which task today, the first case the plugin solves from start to end, and what it leaves out. Run `npm run connections` for what other plugins already keep. Then decide [which app](#which-app) it is for, list what it stores, and [which widgets](#widgets) sum that up | Someone else can say from it what the first screen and each widget show |
| Build | `new <id> --apps … --name "…" --category …`, then replace the example part by part, along [A good plugin](#a-good-plugin) | `check <id> --code` is quiet: the files, the tests and clippy |
| Try in the app | `dev <id>`: work with the plugin attached to tting-os | The first case works by hand, and again by asking the assistant only. Each widget is on the desktop and right at every size |
| Show | The page, the notes in `CHANGELOG.md` (see [The page and the words](#the-page-and-the-words)), then `film <id>` with the `plugin-short` skill: [the video](#the-video) of the page | You have looked at the sheet of every language and would stop at the first picture yourself |
| Evaluate | `check <id> --run`, `eval <id>`, then look at each `bad`, `part` and `person` mark yourself | Nothing is `bad`, and what stays `part` has its reason in the pull request |
| Release | `npm run check`, a pull request | A person has looked at it and merged. Merging releases |
| Maintain | See [Maintaining](#maintaining) | |

A plugin that takes its shape from an existing service starts with the `create-to-plugin` skill instead of `new`. It copies the
same example, so the contract and every other stage hold for it too.

## Which app

`new` asks for it with `--apps` and has no default:

| `--apps` | When |
|---|---|
| `tting-os` | It needs what only tting-os has: widgets, the desktop, windows, files. A service that is all widgets is one of these, and nothing has to be made for tting-task-manager |
| `tting-os,tting-task-manager` | Its screen does the whole work on its own, without a widget |

It is written in `plugin.json` as `apps`, with the lowest version of each app, and the apps show it where they list the plugin:

```json
"apps": { "tting-os": "0.1.0", "tting-task-manager": "0.1.150" },
"minAppVersion": "0.1.150"
```

tting-task-manager decides by `minAppVersion`, so it is the same version as in `apps`. In a plugin that is for tting-os only it is
`99.0.0`, and tting-task-manager does not install it.

## The contract

`"harness"` in `plugin.json` says which version of this contract a plugin keeps in full: `2` is what this document asks for, and
`new` writes it. A plugin with `1` is from before `apps`, widgets, `data` and the video. It is checked by the rules it was made with,
and `check` only tells what `2` asks for on top. The apps do not read the number: a plugin builds, installs and runs the same with
either.

### What the manifest says

- `apps` and `minAppVersion`: see [Which app](#which-app).
- `app` holds the plugin's icon, the size it needs and its widgets. In tting-os it gives the plugin an icon in the Dock, its own
  window and what a person can put on the desktop. tting-task-manager shows every plugin on a screen of its own and does not read it.

  ```json
  "app": {
    "icon": "notebook-pen", "tile": "teal", "dock": true, "window": { "width": 1080, "height": 720 },
    "widgets": [{ "id": "due", "title": "$t:widget.title", "entry": "ui/widget.html", "w": 2, "h": 1 }]
  }
  ```

  `icon` is one of `ICONS` in `scripts/lib.mjs`, `tile` one of `amber` `coral` `green` `blue` `teal` `rose` `slate` `ink`. Choose the
  window size at which the first screen fits without scrolling sideways.
- `permissions.app` names what the plugin reads and does in the app. `process:read`, `process.end` and `process.slow` need
  tting-task-manager 0.1.158 or tting-os 0.1.8.

### Widgets

A widget sums up what the plugin keeps, on the desktop of tting-os. How many there are follows from the data: go through what the
plugin stores, and for each part write the question a person asks several times a day without wanting to open anything. "What is due
today?" and "How much is left this month?" are two widgets. A part nobody asks about gets none. Most plugins have one to three;
the app takes 8.

- `w` and `h` are cells, 1 to 4. The widget gets `148 × w − 20` by `148 × h − 62` pixels under its title, and the person can change
  the size: draw as many lines as fit, and never a scrollbar.
- `init` comes with `route: { widget, compact }`. `compact` is the size of one cell: show the one number or word that answers.
- The app draws the card and the title. Leave `html` and `body` transparent.
- Pressing something opens the plugin: `post({ kind: 'go', route: { screen: 'plugin', key: '<id>' } })`.
- Say what an empty storage means, and give `start` a `reload`, so that it follows what the assistant changes. The app does not tell a
  widget what the person changes in the plugin's own window: ask a cheap method for it every few seconds.

`ui/widget.*` of `plugins/hello` is one to start from.

### What the server tells the app

The answer to `activate` has, next to `methods` and `tools`:

| Field | Holds |
|---|---|
| `asks` | The methods a person must allow each time the assistant presses for them on the screen: what cannot be taken back or leaves the computer. `[]` when there are none |
| `covers`, in each tool | The methods the tool does the work of |
| `left_out` | `{ "<method>": "<why there is no tool for it>" }` |
| `data` | `{ "<table>": { "reads": ["<tool>"], "changes": ["<tool>"], "why": "" } }`, every table of the storage |

Every method is in the `covers` of a tool or in `left_out`. A call another plugin asks for (`provides`) needs neither. With
`kit/rust` you declare `covers` and `asks` where the tool is written, and the answer is put together from that:

```rust
Act { name: "delete", does: "Removes 1 to 100 greetings.", needs: &["ids"], asks: true, covers: &["delete"] },
```

An action with `asks` shows a card with exactly what will change, and runs only if that is still the same when the person says yes.

### Everything it keeps, through MCP

A plugin keeps its data in its own SQLite file. Nobody else opens that file: the app, its assistant, assistants outside the app and
other plugins all go through the plugin's MCP tools. So the tools have to reach all of it. For each table `data` names the tools
that read it and the ones that change it, and `check --run` holds that against the tables there are:

```rust
fn data(&self) -> &'static [Table] {
    &[
        Table { name: "greetings", reads: &["hello_greetings"], changes: &["hello_greet", "hello_edit", "hello_sample"], why: "" },
        Table { name: "seen", reads: &["hello_greetings"], changes: &[], why: "Counted by the plugin itself when a list is opened." },
    ]
}
```

`why` is for a table that no tool reads or changes, and has to be true: a cache, a counter, what a model must not see. "Only on the
screen" is no reason.

Other plugins get tools as well. Name one that only reads in `gives()` of the server and in `provides` of `plugin.json`
([Connecting plugins](./CONTRIBUTING.md#connecting-plugins)).

### One tool for one kind of thing

A tool is about one kind of thing the person keeps. Each kind has a tool that reads it and one that changes it, whose `action` says how:
add, change, delete. Two kinds never share a tool that changes them, also when their actions have the same names. A plugin for job applications
keeps four kinds and has four pairs:

| Kind | Reads | Changes |
|---|---|---|
| Applications | `job_applications_find` | `job_applications_edit` |
| Questions and answers | `job_applications_questions` | `job_applications_edit_question` |
| Dates | `job_applications_events` | `job_applications_edit_event` |
| Experiences | `job_applications_experiences` | `job_applications_edit_experience` |

- A kind is what a person would call by its own name, not a table: an invoice and its lines are one.
- What is about no kind has a tool of its own: an overview, an export, the settings, the sample data.
- `hello` keeps one kind, so it has one `hello_edit`, and `hello_sample` beside it for the sample. A second kind would get a tool of its own and not
  more actions in `hello_edit`.

### What the screen shows the assistant

The app puts a reader into the frame. It sees what a person using a screen reader gets, so there is no API to call:

- Everything that can be pressed is a `<button>`, a link or a field, and has a name: its text, `aria-label` or `title`.
- What is chosen says so with `aria-selected`, `aria-pressed`, `aria-current` or `aria-checked`, not only with a class.
- `data-tting-private` on an element keeps everything in it from the assistant. Put it on secrets.
- What a tool changes shows on the open screen at once. The app says so to the screen, and `ui/core.js` calls the `reload` you give
  to `start`: it reads the data and returns the function that draws it. What the person is typing, the cursor and the scroll position stay.
  Give each repeated row a `data-id`: without one a field is found by its label and the texts beside it, and when that is not certain
  the typed text is dropped rather than put into another row.
- A field that saves while the person is still in it says so with `TYPED.saved(field, text)`, with the text that was saved. Without it
  the old text is put back over what a tool has written since. While the screen is drawn anew, its fields get no `blur` and no `change`.
- What cannot be taken back asks first with `confirmAsk`, and its method is in `asks`. When the person has just said yes there, the
  app does not ask a second time.

### Where the person is

The app's back and forward buttons go through the places inside a plugin as well. A plugin with more than one screen has
`<script src="place.js"></script>` after `core.js`, and `sync` puts the file there:

```js
// Where the screen is drawn: which place it shows.
markPlace(U.item ? `items/${U.item}` : U.tab)

// Before `start`: the app went back or forward, or opens the plugin at a place. '' is the first screen.
onPlace((at) => {
  const [tab, item] = at.split('/')
  Object.assign(U, { tab: TABS.includes(tab) ? tab : TABS[0], item: item ?? null })
  if (S) draw()
})

start({ init(m) { placeFrom(m); load() }, route: placeFrom })
```

- A place is what a person would call another screen: a tab, a page, an opened item, also when it opens beside its list. A filter, a
  sort order, a dialog, a menu and a row that is only marked are none.
- What opens from a place has it as its beginning: `items`, then `items/42`. The plugin's own back button goes to `items` as always,
  and the app takes that as its way back.
- Names of screens and ids go in, never what a person wrote. What is not saved yet has `new` for its id. `items/42` then takes the
  place of `items/new`, and the way back does not lead to an empty form.
- A place that is over, such as the questions of a test once its result is shown, gives way with `markPlace(at, true)`.
- When something not saved stands in the way, ask as the plugin's own buttons do. If the person stays, call `markPlace` again with the
  place that is still open. An open dialog closes first.
- In an app that does not know places the plugin moves by itself, as before.

### What every plugin has in common

`kit/` holds it once. `kit/rust` is a crate the server depends on by path: the connection to the app, `host.*`, storage, texts,
tools with their cards, and the MCP server for assistants outside the app. `kit/ui/core.js` is copied into `ui/` unchanged,
because a bundle holds all its files; keep your own helpers in another file. `kit/ui/place.js` is copied the same way into a plugin
with more than one screen. `kit/build.mjs` compiles for each platform.

A change to the kit reaches people only with the next version of each plugin. After one, run `sync` on the plugins that use it,
and `check --run` on them. When three plugins needed the same helper, move it into the kit.

### The checks

`check` reads the files. `check --code` also runs the tests of the plugin and clippy. `check --run` does all of it and runs the plugin on
an empty storage, without a model and with a browser that opens its screens, empty and with the sample, in both themes, at the size of
its window and 480 px wide. Pull requests run everything on the plugins they change, and `npm run check` reads the files of every plugin.

| Seen in | Rules |
|---|---|
| The files | `no_app` · `no_apps` · `no_widget` · `no_short` · `unnamed` · `unseen` (pressed, but not a button) · `unmarked` (chosen by its class only) · `open_secret` · `kit_core` · `kit_place` · `browser_dialog` · `moves_all` · `moves_on` · `no_page` · `untold` · `no_tests` · `example_left` · `runs_text` · `loads_outside` · `open_frame` · `unnamed_host` · `to_tting` · `weak_line` |
| The code | `test_fails` · `lint` |
| The process | `no_start` · `no_tools` · `bad_tool` · `no_asks` · `uncovered` · `stray` · `unasked` · `undeclared_call` · `mcp_asks` · `mcp_down` · `takes_unknown` · `sample_fails` · `runs_unasked` · `deaf` · `slow_start` · `stays` · `noise` · `unreached` (a table without tools) · `not_a_tool` (given to other plugins) · `sql_breaks` · `secret_out` |
| The screen | `screen_blank` · `screen_error` · `screen_key` · `stale` · `no_place` · `no_return` · `unnamed_live` · `open_secret_live` · `faint` · `sideways` · `small` · `no_focus` · `raw_value` · `slow_call` · `slow_screen` · `restless` · `widget_cut` · `screen_stopped` · `text_runs` |

`no_apps`, `no_widget`, `no_short`, `unreached`, `not_a_tool` and `widget_cut` came with version 2 of the contract.

What is measured stops a change only where it is wrong for certain: text with a contrast under 2.5:1, which is paler than any color of the
app on any of its surfaces; a page wider than its window; a button under 24 px right beside another (a side given in % in its `style` is not
measured: it is what the bar of a chart says); a call of the screen over 1 second, a start or a first screen over 3; more than 5 calls in
2.5 seconds with nobody at it. Everything above that is a question of `eval`.

A plugin that has no `sample.load` or a call like it is looked at empty only. Give it a folder with a storage of made-up data:
`check <id> --run --data <folder>`, and the same for `eval`. The folder is copied, and stays out of the repository.

With `--run` the check goes to each tab, presses one button of each kind there, and lets the app lead back and forward each time the
plugin has told another place. It lists the ways it went under `[places]`, with the presses that changed most of the screen and told
no place: read them, since only you know which of them is another screen. Each widget is drawn at its size in all seven languages,
empty and with the sample data.

After that it is attacked: see [Security](#security) for what is tried, and for what only a reader finds.

Each finding says how to correct it. A finding that is wrong is a bug of the harness: correct the rule in `scripts/harness/`
and add the case to `scripts/test/harness.test.mjs`.

Plugins from before the contract are in `harness/debt.json` with what they lack, as a number for each rule. The checks stop a
change that makes a number larger. After making one smaller, run `debt <id>`. When none is left, add `"harness": 1`, or `2` when it
keeps the rest too: from then on the plugin has no debt. `drift` shows how far the common files of each plugin are from the kit.

## A good plugin

The contract lets a plugin work with the app. This is what makes it good to look at, to use and to keep. It comes from role skills of
the app, which also say how to get there: read the ones named at each part before you begin with it. On the right is what notices when a
line does not hold: a `rule` of `check`, or a *question* of `eval`.

### Design

Skill: `design-checks`.

| What holds | Noticed by |
|---|---|
| A widget answers its question at a glance, in the size of one cell too, on the card of either theme | *widget_answers* · `widget_cut` · `faint` |
| For each screen it is written down, with real content, what a person sees first, what they compare and what they press. The layout follows from that. One action is filled, the others are quieter and still look like buttons | *one_thing_first* · *content_decides* |
| Titles, lists and buttons share one left edge. What belongs together is closer (8 to 12 px) than the next group (16 to 24 px). A box is only around what is opened, moved or removed by itself | *grouped* |
| All screens use the same few sizes: text from 12 to 20 px, controls 32, 36 or 40 px high, one corner for each kind of element, a shadow only on what floats. What is pressed has 24 px on each side at least | *one_family* · `small` |
| Colors are the app's variables: `--ink` and `--ink2` for what is read, `--ink3` only for a hint a person can miss, `--accent` for the main action and what is chosen. A color of your own has a value for each theme. No state is told by its color alone | *color_means* · *both_themes* · `faint` |
| It holds with a very long name, the largest number, no entry, one and very many, and in a window of 480 px. Text in a row has `min-width: 0` and a limit of lines, and only a table or a board scrolls sideways, in its own box | *holds_content* · `sideways` |
| Something moves only when the person has to notice it. The property that changes is named, 200 ms are enough, and `prefers-reduced-motion` switches it off | `moves_all` · `moves_on` |
| Every text, icon, badge and line says something that is needed there. A sentence that explains the screen is none of them | *nothing_idle* |

### Use

Skills: `design-checks`, `scenario-playback`; for a model and for data about people `agent-eval` and `personal-data-review`.

| What holds | Noticed by |
|---|---|
| Who opens it for the first time sees what will be here and one way to start, and gets through the first case without help | *first_case* · *empty_state* · `screen_blank` |
| A press shows something at once. What may take longer than 0.3 s shows that it is working, and a second press does not run it twice | *waiting* |
| A failure says what happened and what to do next, and what was typed is still there | *failure* · `screen_error` |
| What can be taken back has an undo and no question. A question comes only before what cannot, with `confirmAsk`: `alert`, `confirm` and `prompt` of the browser do nothing in the app | *undo* · *ask_before_loss* · `browser_dialog` |
| A button names what happens when it is pressed, with one word for one action everywhere. One that cannot be pressed now says why | *button_words* · *why_not* |
| The result shows where the person is looking, and their filter, place and scroll position stay | *shows_result* · `stale` |
| The first case works with the keyboard alone: the focus is always seen, Escape closes a dialog, and the focus goes back to the button that opened it | *by_keyboard* · `no_focus` |
| Dates, amounts, states and empty values are written as a person writes them | `raw_value` · `screen_key` |
| The assistant gets through the first case with the tools alone, and reads and changes everything the person can. A card says exactly what will change, and a refusal says what to send instead | *reach* · *reach_all* · `unreached` · *card_says_what* · *tool_errors* · *left_out_true* |
| The person knows what is sent to a model and what it made. Code checks an answer against its source, the person sees it before it is saved, and without the model they can go on | *says_ai* · *checks_ai* · *without_ai* · *outside_text* |
| Only what is used about people is stored, and nothing about them leaves the computer before the person knows | *only_needed* · *leaves_computer* · *hidden_from_assistant* · `open_secret` |

### Code

Skill: `pr-workflow`.

| What holds | Noticed by |
|---|---|
| A failure stays a failure up to the screen. `unwrap_or_default()` on what the storage or the network answers, or an empty `catch`, turns it into "there is nothing" | *errors_kept* |
| What belongs together is written in one transaction. It is settled what a second call, and an answer that comes late, do to the same data | *writes_whole* |
| What comes in from the screen, the assistant, a file or the network is checked for length, range and type where it comes in. Values go into SQL as parameters | *input_checked* |
| A rule, a limit or a calculation stands in one place, and the screen takes it from the server. What every plugin does is in `kit/` | *rule_once* · `kit_core` |
| Each calculation, date rule and approval has a test. Change the rule on purpose, see the test fail and put the rule back: a test that still passes does not test it | *tests_catch* · `no_tests` · `test_fails` |
| A migration only adds, and what the version before stored still opens | *old_data* |
| `cargo clippy` says nothing. Names and comments say what the code does now, and what nothing uses is gone | *reads_well* · `lint` |

### Security

Skill: `security-audit`, on the change you made ("Diff review").

**What a person keeps in a plugin stays on their computer.** Nothing of it goes to tting. It goes to another service only when the
person connected that service, gave its address or asked for it, and its host stands in `permissions.network`, which the app shows
before it installs the plugin. `*` is for addresses only the person knows: name the hosts your code knows beside it.

| What holds | Noticed by |
|---|---|
| Something is sent only after the person pressed for it or switched it on, and no more than that needs | *sent_on_purpose* · `unnamed_host` · `to_tting` · `weak_line` |
| A key is read with `host.secret` where it is used and goes to its own service only. Answers, storage, files, logs, errors and addresses say at most that there is one | *keys_stay* · `secret_out` |
| Text stays text on the screen: `h()` and `textContent` draw it. Where the server has to make HTML, it escapes every value. HTML from outside is shown in a frame with `sandbox: ""` | *html_from_text* · `text_runs` · `runs_text` · `open_frame` |
| The screen runs and loads only the files of the plugin | `loads_outside` · `screen_stopped` |
| A value goes into SQL as a parameter. The name of a column and an order come from a list in the code. The words of a search go to FTS5 in double quotes, with each quote in them doubled | *sql_from_list* · `sql_breaks` |
| An address from a person, a file or a model is read over `http` or `https`, on the open internet only, with a limit on time and size: `plugin_kit::net::public_only` as the resolver of the client checks it again at each redirect. Where people keep files on a server of their own, the address they typed may lead there, a redirect may not. A request with a key follows no redirect | *addresses_checked* |
| A path stays in the folder it is meant for after `canonicalize`, and what is unpacked has a limit for all of it together | *files_in_place* |
| A program of `host.run` gets its arguments from the code. A value from outside comes in on its input, or where it cannot be read as an option. `claude` runs without tools | *program_arguments* |
| A text that begins with `=`, `+`, `-` or `@` goes into a spreadsheet as text. A link opens when it is pressed, and only `http` and `https` | *sheets_and_links* |
| What a page, a mail, a file or a model says can change what is shown. It sends, removes and runs nothing without a person in between | *text_gives_no_orders* |

What the app holds back, and what it cannot:

- **The screen** loads and sends only to its own files and to the hosts of `permissions.network`. With `"harness"` in the manifest it also
  runs scripts from files only: one written in the page, or in a text that became HTML, does nothing. `check --run` opens the screens
  under the same policy (`scripts/harness/policy.mjs`), so what the app would stop shows as `screen_stopped`.
- **The server** has no network at all when `permissions.network` is empty. With one host in it the operating system lets it reach every
  host, because it cannot tell them apart by name. That it keeps to the ones it names is up to its code.
- **A program** of `permissions.run` runs outside the sandbox, with everything the person may do.

`check --run` tries it on a copy of the storage: HTML behind every text a person could have written, with each tab, widget and kind of
button opened on it; a quote and a bracket in each value of every tool and every call of the screen, until SQLite says that a statement
broke; and a made-up secret for every one the plugin asks for, looked for in its answers, its storage and its log. The plugin has no
network during that, so nothing gets out. It does not reach what needs an account, a file or a value it cannot guess: read those
places yourself.

A hole in a plugin people already have is reported as [SECURITY.md](./SECURITY.md) says, not in a public issue.

### Speed

| What holds | Noticed by |
|---|---|
| The answer to `activate` and the first screen wait for the disk only. The network, a model and what counts everything come after | *quick_first* · `slow_start` · `slow_screen` |
| A list reads a part with a limit, through an index. Try it with ten thousand entries | *many_entries* · `slow_call` |
| What takes longer than a second runs apart from the call, says how far it is, and ends when the person stops it or the app closes | *long_work_apart* · `stays` |
| With nobody at it, a plugin does nothing. The app tells it when data changed, and a timer stops when the screen is hidden. What still has to run by itself runs in `tick`, which the app sends every minute, and is done before the answer: anything else a plugin asks the app for counts as use, except while it answers what a desktop widget asks by itself (tting-os), and the app updates a plugin only after five minutes without use | *quiet_idle* · `restless` |

### The page and the words

Skills: `copy-with-evidence`, `writing`.

| What holds | Noticed by |
|---|---|
| Name and description say who does which task with it. From the list alone a person can tell whether it is for them | *who_and_what* |
| The page names what has to be there before it works (every program in `permissions.run`, an account, a key, something to pay for, a country), what works without it, and what leaves the computer | *before_install* · `untold` |
| Every promise and number has its ground in the plugin and its condition beside it. The page also says what the plugin does not do where a person would expect it | *page_true* · *promise_backed* · *limits_said* |
| Pictures and steps follow one case with made-up data from its start to its result, in the words of the screen | *one_case_shown* · `no_page` |
| Someone outside the trade of software understands each text at the first reading. One thing has one name on the screen, in the settings, on the cards and on the page. The Korean texts are written in Korean and not translated | *plain_words* · *same_word* · *natural_ko* · *says_something* |
| The notes of a version say what changes for the person who uses it | *notes_for_person* |

### The video

Skill: `plugin-short` of this repository.

The page opens with a vertical video of the first case, 25 seconds at most and without sound. It is not edited: `film <id>` does the
`steps` of the page on the real screen, once for each language, and puts `short.title` in front. So it gets better by changing the
line, the steps, the sample data or the screen, and it is filmed again when one of them changes.

```bash
npm run harness -- film <id> --lang ko     # one language, until it is right
npm run harness -- film <id> --keep        # all seven, on the same sample data
```

Without `--keep` the sample data is made anew. Leave it out when a step saves something: the next video would begin with it.

| What holds | Noticed by |
|---|---|
| The line says what the reader gets, and is read at once over a screen that is already filled, in every language | *short_line* · *opens_well* · `no_short` |
| The steps go from what the person puts in to the result, and each result is inside the picture | *result_seen* |
| It is followed without sound: the title fits what is done under it, and no step looks like the one before | *followed_silent* |
| Everything in it is the plugin at work on made-up data, with no failure and no waiting | *shows_true* |

`film` writes a sheet of every video next to it in `dist/about/<id>/`. Look at each one, then let `eval` look: it gets a picture for each
second in Korean and English, and the first picture of all seven.

## Attached to the app

`dev` builds for your computer only, copies the plugin into `.cache/dev/<id>` laid out like its bundle, and names that folder in
`<home>/plugins/dev.json`:

```json
{ "dirs": ["/absolute/path/to/.cache/dev/work_notes"] }
```

The app reads the file while it runs, attaches and detaches the folders, and starts a plugin again when its files change. `<home>`
is `TTING_HOME`, or `~/.tting-os`, where tting-os keeps its data. Work on a home of its own (`--home`) when your real data should
stay out of it. `--home ~/.tting` attaches it to tting-task-manager instead, for a plugin that is for both.

Try both ways in: press through the first case, then ask the assistant for the same thing, once with the plugin's screen open and
once from another screen. Put each widget on the desktop, make it small and large, and change something in the plugin while you look
at it. What the assistant could not find on the screen has no name; what it could not do has no tool.

## Evaluation

`eval <id>` asks the questions in `harness/criteria.json` with the role skills as the measure. Every plugin gets eleven groups, and one or
two more for the field of its category:

| Area | What the judge sees |
|---|---|
| design | pictures of the screens (empty and with data, light, dark and 480 px wide) and of the widgets, what was measured, the style sheets |
| use | the same pictures, what can be pressed on each screen, the code of the screen, the texts |
| assistant · ai · personal data | the tools and their cards, the server, the manifest, the tables, the texts |
| code | the server, the screen, the tables and the tests, in up to four calls, with the results of the tests and clippy |
| security | the manifest, the server, the screen and the tables, in up to four calls |
| speed | how long the start, the screens and each call took, the tables, the server and the screen |
| words · page | the texts, the page, the notes of the version, and for the page the manifest, the tools, the server and the pictures |
| video | a picture for each second of it, how it begins in every language, the page. Without a video its questions stay open as `person` |
| field | what the skills of the category ask about |

A model marks each question `good`, `part` or `bad` and quotes the place that decides it. Code looks up the quote and counts the score. A
mark whose quote is not there, and a question the evidence cannot settle, becomes `person`.

It needs `claude` signed in, Chrome, Rust, and a checkout of the app next to this repository (or `--skills <its apps/skills>`). It spends
about 5 dollars and 10 at most; set `--budget` and `--model` to change that.

The result is `plugins/<id>/EVAL.json`: version, score, and for each question the mark, the place and the reason. Commit it. It
stays out of the bundle. A model's marks are a list of places to look at, not a measured quality: go through them, write your own
mark into `"person"` where you see it differently, and count again with `eval <id> --recount`. Scores of two versions of the
criteria are not compared. A low score does not stop a pull request; the person who merges reads it.

## Publishing

**As an official plugin.** Open a pull request here. After the merge it is built, signed and listed for everyone, with the apps it
is for. Then `node scripts/about/make.mjs <id>` takes the pictures and the video of the released version, and
`node scripts/about/publish.mjs <id>` puts the page into the app: "The plugin's page" in the [README](./README.md).

**From your own repository.** Fork this one, or make one with the same layout, and add its GitHub address in the app. It may be
private, and it needs no signature. The app shows where a plugin comes from before it installs it, and keeps one installation for an
id, so choose an id no official plugin has. A zip or a folder can be installed directly too. All of it is under **Settings →
Plugins** in the app.

## Maintaining

1. **Report.** A person tells the app's assistant what went wrong. In tting-task-manager it first looks through the issues and pull
   requests of the repository the plugin came from, and says so when the same thing is already being corrected or a newer version has
   it. Otherwise the report goes to the team's Slack with `Plugin: <id> <version>` as its first line. Make an issue here from it, with
   that line and without the person's own data. For a plugin from a folder, a file or another repository nothing is sent: the
   assistant says where to correct it.
2. **Reproduce** it with made-up data: `dev <id>` on a home of its own.
3. **Add a test that fails** for that reason, in `src/tests.rs` or `scripts/test/<id>.test.mjs`.
4. **Correct** the cause. Look for the same cause in other plugins; when it is in the common part, correct `kit/`.
5. **Check and evaluate again**: `cargo test`, `check <id> --run`, `eval <id>`. No mark goes down.
6. **Open the pull request with `Closes #<issue>` in its text**, so that the merge closes the issue and
   the assistant finds the correction when someone else reports the same.
7. **A person looks** at the change in the app and merges. The app takes the new version by itself and shows its notes, so write in
   them what changed for the one who reported it.

A mistake that could happen in any plugin becomes a rule of `check` or a question of `harness/criteria.json`, so that it is found
without a report the next time.
