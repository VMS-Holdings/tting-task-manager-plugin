---
name: plugin-harness
description: Plans, builds, tries in the app, evaluates, releases and maintains a plugin of this repository with `npm run harness`. Use it for any work under plugins/ or kit/: a new plugin, a change to one, a bug report about one, a failing check, an evaluation. For a plugin that takes its shape from an existing service use create-to-plugin first.
---

# Plugin harness

Read `HARNESS.md` first; it is the source for the stages, the contract and the commands. This file only says how to work through it.

1. **Find the stage.** New idea: Plan. Existing plugin: read its `plugin.json`, `CHANGELOG.md` and `EVAL.json`, then go to Build or Maintaining. A service to take the shape from (「○○ 같은 플러그인」): `create-to-plugin`, then come back at "Try in the app".
2. **Ask which app a new plugin is for** before you make anything, unless the person has said it: tting-os only, or tting-task-manager too. "Which app" in `HARNESS.md` says what decides it. Give the answer you would choose and why, and pass theirs to `new --apps`. In the same turn show what the plugin will store and the widgets that follow from it, one line each.
3. **Load the role skills** that `harness/roles.json` names for the stage and for the plugin's `category`, from the app's `apps/skills` or the skills you have. Follow them as you work. When one is not there, go on with the questions it has in `harness/criteria.json`.
4. **Do the stage until its last column holds**, then go to the next one without waiting. Decide small things yourself and write the choice into the pull request. Ask the person only about what the plugin is for, who uses it, and what it may do on its own.
5. **Keep `npm run harness -- dev <id>` running** with tting-os while you build, in the background, and stop it by its process id. Without the app, use `check <id> --run`.
6. **Prove it in tting-os.** Say what you ran and what came out: `cargo test`, `check <id> --run`, `eval <id>`, the first case done once by hand and once by the assistant, and each widget on the desktop. Do not write a mark into `"person"` of `EVAL.json`: it is for a person's own verdict.
7. **Film the page** with the `plugin-short` skill, once the screen stays as it is.
8. **Stop at the merge.** Merging to `main` releases, so a person does it. A pull request that corrects a report has `Closes #<issue>` in its text.

- Do not get past a check by changing `harness/debt.json`, lowering or removing `"harness"`, or writing a reason into `left_out` or `data` that is not true.
- Do not start from another plugin's code or screen: common code is in `kit/`, the example is `plugins/hello`.
- Use made-up data only. The repository is public.
