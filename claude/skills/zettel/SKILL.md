---
name: zettel
description: Draft, refine and link atomic zettelkasten cards (one idea per markdown file) in the user's notes vaults, ~/.notes (personal) or ~/.work (work), in a back-and-forth conversation. Use when the user asks a question they want to capture as a note, pastes text with [[marked]] phrases to link, asks to "zettel", "make a card", "add a note", "link this to my notes", or wants an existing card updated, split or linked. Also use when a message starts or ends with `pp` (put in personal notes) or `ww` (put in work notes).
---

# Zettel: conversational card drafting

Work with the user to turn a question or a rough text into **one card that
holds one idea**, linked into the existing vault. The flow borrows from
LangChain's OpenWiki (an LLM-maintained, linked markdown wiki with an index,
a log and grounded claims), adapted to a hand-written zettelkasten: the user
owns the words and the decisions; you search, propose, and edit only after
they agree.

## Vaults

| Vault | Alias | Path | Use for |
|-------|-------|------|---------|
| personal | `pp` | `~/.notes` | default |
| work | `ww` | `~/.work` | when the user says "work", or the topic is clearly employer work |

**Aliases:** `pp` or `ww` as a standalone word, usually at the start or end
of a message, picks the vault and means "put this into that vault's notes":
start the loop at step 1 with the rest of the message. `pp`/`ww` alone, with
no other text, means "file the idea we have been discussing". An alias always
wins over guessing; mid-conversation, it moves the draft to that vault (redo
the search there, since links must point inside it).

Layout, as in `~/.notes` (assume the same for `~/.work`, but check):

- `content/*.md`: cards, flat, kebab-case names (`graph-based-slam.md`).
- `journal/YYYY-MM-DD.md`: daily log; lists the cards touched that day. This
  is the vault's OpenWiki-style `log.md`.
- `index.md`: entry points to topic outline cards. Reserved, not a card.
- Some vaults are git repos. Never commit unless asked.

If the chosen vault does not exist, say so and ask before creating it.

**Federation rule:** never copy text from `~/.work` into `~/.notes` or the
reverse. Link across vaults only when the user asks for it.

## Helper script

`scripts/zk` (next to this file) indexes a vault. Run it as
`python3 <skill-dir>/scripts/zk --vault ~/.notes <cmd>`:

- `search TERM...`: rank cards by name, title, tags and body matches.
- `links CARD` / `backlinks CARD`: graph neighbours of a card.
- `broken`, `orphans`, `tags`: vault health and tag vocabulary.

Use `rg` on the vault too; read the candidate cards themselves before you
propose a link to them. A file name is not enough to judge what a card says.

## Card format

Match the existing cards; read two or three nearby ones before drafting.

```markdown
---
tags: [zettelkasten, backlinks]
---

# Human readable title

One idea, in the user's own words, a few short paragraphs at most.
Inline links to other cards read as part of a sentence, e.g. the
[outline cards](zettelkasten-outline.md) make arguments visible.
A claim taken from outside is backed by a reference-style [source][1].

[1]: https://example.com/source
```

- File name: kebab-case of the idea, stable forever (cards are not renamed).
- Links to cards: relative `[text](other-card.md)`; from journal entries use
  `/content/other-card.md`. Do not use `[[wiki]]` links in new text.
- Frontmatter: only `tags`, and only when tags help; reuse existing tags
  (`zk tags`) before inventing one.
- Grounded claims (OpenWiki): every factual claim that did not come from the
  user carries a reference link. Never invent a source.
- One idea per card. If the draft holds two ideas, propose a split.

## The loop

### 1. Capture

The user gives one of:

- **A question**: answer it briefly, then propose the one idea worth keeping
  as a card. Do not dump the answer in as a card.
- **A text with marked phrases**: `[[phrase]]` or `[phrase]` marks text the
  user wants linked. Unmarked text may also deserve links; you may suggest
  those, kept apart from the marked ones.
- **A request about an existing card**: start at step 2 with that card.

Settle the vault (`pp`/`ww` if given, else default personal) and restate the single idea in one line.
If you can't, ask what the one idea is.

### 2. Search the vault

For the idea and for each marked phrase:

1. `zk search` with two or three wordings, plus `rg -il` for synonyms.
2. Read the top candidates, and `zk backlinks` of the best one to find the
   outline/hub card it belongs to.
3. Check whether the idea already has a card. If it does, the default is to
   **update that card**, not to create a duplicate.

### 3. Propose

Reply with a short proposal, not finished files:

```
Idea: <one line>
Action: new card `content/<name>.md`  |  update `content/<card>.md`

Links:
  [[phrase A]] → bayesian-network.md      (defines the term)
  [[phrase B]] → ? no card. Create stub / leave plain / link external
  extra: "factor graph" → factor-graph.md  (suggested, unmarked)

Edits to other cards:
  graph-based-slam.md: add a sentence linking back here
  slam.md (outline): add a bullet for this card

Draft:
  <full card text>
```

For each link, one reason. For each missing target, offer the choices: new
stub card, plain text, or external link. Keep unmarked suggestions few and
worth it.

### 4. Refine

Iterate on whatever the user changes: wording, which links to keep, split or
merge, new name, other target card. Show only what changed (the changed
paragraph or link lines), not the whole proposal again. Keep the user's
phrasing; tighten, don't rewrite their voice. Ask one question at a time
when something is open.

### 5. Write

Only when the user says to (e.g. "write it", "ok", "ship"):

1. Write or edit the card.
2. Apply the agreed edits to other cards: backlinks and outline bullets.
3. Add `- [Title](/content/<name>.md)` to today's `journal/YYYY-MM-DD.md`,
   creating it with a `# YYYY-MM-DD` heading if it is missing. Skip this if
   the user says no.
4. Run `zk links <card>` and `zk broken` and fix any broken link you added.
5. Report the files changed in a few lines. Offer a git commit if the vault
   is a repo; do not commit unasked.

## Rules

- Never write to a vault before the user approves the proposal.
- Never delete or rename a card unless asked; propose it instead.
- Edit other cards narrowly: add a link or a sentence, don't restyle them.
- Prefer linking to a specific card over a broad hub; link the hub only when
  no specific card fits.
- Do not move content between personal and work vaults.
