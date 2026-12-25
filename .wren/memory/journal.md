# Journal skill (research papers)

Skill that helps from the first idea to a published paper. Built 2026-12-25, released as 0.4.1.

- Decided (user, 8 questions in 2 forms): built-in skill; release a new version; paywalled papers = stop only for MUST-READ ones, go on with abstracts for the rest; 9 stages with the user's OK after each; novelty = prior-art check + small experiment; the AI drafts sections, the user revises; manuscript format asked per paper (journal's template); any field, neutral.
- Rust (`providers.rs`): `Mode::Journal`, `JOURNAL_PROMPT` + `JOURNAL_CLAUDE` (AskUserQuestion) or `ASK_TEXT` (```wren-questions form for Codex / agy; Wren shows that form without the Ask skill). Like Deep research: high effort unless chosen, Codex `web_search="live"`, Claude `--allowedTools "WebSearch WebFetch"` (no Agent; with Deep research on too, only that skill's list is sent).
- Files the AI keeps in the user's project: `journal/` = status.md (read first in a new chat), library.md, to-download.md, papers/, notes/, gaps.md, novelty.md, experiments/, references.bib, manuscript/, submission/. Wren itself doesn't read or version them.
- UI: `skills.ts` (group Research, `/journal`), `types.ts` MODES, `SkillsMenu` HOW, `SkillIcon`, Pane starters / verb / note / placeholder. Phone uses MODES.
- Checked 2026-12-25 without key or email: Crossref, arXiv, DOAJ, Europe PMC answer; OpenAlex (503) and Semantic Scholar (429) refuse anonymous searches when busy; Unpaywall needs an email. So the prompt says: use another source, and never send the user's email without asking.
- Claude's Read tool can't open PDFs on a Mac without poppler; the prompt holds a PDFKit `osascript` one-liner that works without installing anything.
