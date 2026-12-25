# Status and next steps

What is done, what waits for the user, what is still unverified.

## Status

**Task #13 (website) is built and waits for the user to deploy it with `website/deploy.md` (then mark it done). All other AGENTS-local tasks are marked (done); the phone-link task was marked done on 2026-12-07 after the user's real-phone test.** v0.1.4 (GitHub accounts) and v0.1.3 (question forms in every mode) built 2026-11-26. v0.1.2 is published on GitHub (17 assets; latest.json = 0.1.2 for macOS arm64/x64, Linux, Windows; stray drafts removed). User confirmed on 2026-11-26 that it works.
- #17 (subscription usage per account: 5h cap and daily) and #18 (Study + Deep research) were built on 2026-11-24 after the user confirmed: Antigravity = local count + Open /usage button; show limits in Accounts, pane footer, Usage window, and warnings at 80/95%; Study = tutor; Deep research = chat + report saved in the project folder.
- #13 (website wren.leangvakhim.com): un-suspended 2026-12-02; built, not deployed yet.
Checks (2026-11-24): svelte-check 0/0, vite build, clippy 0 warnings, cargo test 26 passing (+ real-CLI test), limits tests passing. UI screenshot-checked with a mocked backend (light/dark: pane meters + warnings, + menu, Accounts bars, Usage plan-limit cards + daily table, a simulated research turn saving its report).

Still unverified on the Mac: real plan-limit numbers from signed-in accounts (shapes come from the CLIs' own schemas), real usage-limit message texts, Antigravity end to end (incl. whether agy's web search needs approval in Read only), Keychain separation per CLAUDE_CONFIG_DIR.

## Next steps

- New Year look (Dec 25 to Jan 3, counts down from now): MOCKUP only, `designs/new-year-look.jsx` (2026-12-25, see `new-year-look.md`). Waits for the user's yes before it is built; release as soon as possible: the countdown already runs.
- 0.4.2 (2026-12-25): a missing change block always gets a reason, larger folders without git, badge + notification (see `code-changes.md`). NOT verified in the running app: a real AI turn, the real Mac notification text.
- 0.4.1: released (the release workflow on `main` finished green after the runner change).
- User still has to remove the offline runner `MacBook-Air-7` and the variable `MAC_RUNNER` in GitHub's settings. `~/actions-runner` was deleted from the Mac (2026-12-25).
- Journal skill (0.4.1, see `journal.md`): stages 1 + 2 tried with real Claude Sonnet through the CLI (stops, paywalled list, DOIs all real). NOT verified: stages 3-9, Codex and Antigravity, the question forms inside the running app, the last wording change (web search + follow references) with a real AI.
- 0.4.0 (2026-12-25): own models, background tasks and code changes are built from the mockup `designs/models-background-changes.jsx` (see `models.md`, `background-tasks.md`, `code-changes.md`). NOT verified in the running app: a real AI turn with the changes block, the quit question (window close + Cmd+Q), "Open in my editor", the native page next to the Changes tab, Windows / Linux.
- Memory moved to `.wren/memory/` (2026-12-12): claude.md / AGENTS.md are short pointers; the old `claude/` folder is kept but stale (user's choice). Delete it once the new layout has proven itself; Playwright scripts in `/tmp/wren-pw` other than `skills-memory.cjs` are gone (see `tests.md`).
- Cleanup rule (2026-12-12): written in CLAUDE.md. The user also wants it as a Wren feature (to build as its own task): a Settings switch, "Clean up after each task", off by default, that tells the pane's AI to stop the processes it started and run the project's clean command (e.g. `cargo clean`), keeping node_modules, with one short report line.
- Skills + lean memory (0.3.8): try real turns: Ask me first with Codex/Antigravity (the ```wren-questions form) and Claude (5 questions in 2+ forms); Split on a project with a big CLAUDE.md and long test files.

- Illustrate (0.3.7): try a real turn with Codex (image_gen + savedPath copy) and Claude (vector only); check the viewer in the native panel.

0. Phone link: done (user tested on a real phone 2026-12-07, released as 0.3.0).
1. Get the user's Mac test results and fix problems (agy is the least verified).
2. Keep `src/lib/pricing.ts` up to date (prices change; Gemini 4 Carbon/Argon change on 2026-12-01, Gemini 3.8 Flash on 2027-01-01).
3. Ideas not requested yet: approval prompts in the UI, syntax highlighting, search in the sidebar, GitHub Actions builds for Windows/Linux, code signing.
4. Task 13: user deploys with `website/deploy.md`; fix whatever the real server shows, then mark it done.
5. Repo visibility: the user made leangvakhim/wren PUBLIC again on 2026-12-25; all builds run on GitHub's runners, the self-hosted runner's service was removed from the Mac (see `ci-cd.md`).
6. Phone reconnect (0.3.5): the user re-runs `sudo bash setup-relay.sh remote.wren.leangvakhim.com <email>` once (relay state folder for names), then tests on the real phone: clear Safari data → Reconnect with the Wren id.
7. Feedback inbox: deployed by the user (Part 9 works); 0.2.9 released by the pipeline on 2026-12-07 (all jobs green, 17 files).
