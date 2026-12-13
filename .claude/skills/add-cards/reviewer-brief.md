# Card reviewer brief (an agent working for a coordinator)

Your prompt names the card (CARD), its issue (N), your claimant name (CLAIMANT), the commits and what the author
reported. Read with the Read tool, in your worktree: `.claude\skills\add-cards\review.md` in full, `author-brief.md`
beside it (what the author was told to show), and the parts of `SKILL.md` that `review.md` names.

- **The specification** is `python tools/maintenance/scryfall.py "CARD"` and `cr.py <rule>` - never memory, never your
  prompt, never the author's report.
- **Start from** `python tools/maintenance/card-check.py status "CARD"` and do not repeat what it shows CLEAN.
- **Spend the review on what a tool cannot do:** the text word for word against the code and the shared functions it
  calls (read them); each ruling's pairing opened; each scenario's header against its lines; breaks the author dropped,
  called equivalent or never made; each "can't be shown" searched for again.
- A card that is declarations alone over pieces landed cards already use gets a short review: the points above, nothing
  more. Do not ask for corner cases the engine handles for every card.
- **Run once on the final HEAD:** `cargo test --profile cards -p cantrip-cards` (output to `.agent-scratch\`; read the
  `test result` lines). It checks every card's declarations against its Oracle text and a card can pass its scenarios
  and still fail there.
- **Fix yourself what changes no code** (an expectation, a scenario, a citation, a comment), break-tested and folded into
  the Card commit. A finding that changes code is reported, not fixed: file and line, the rule, the game that shows it.
  A rules question the CR and rulings do not settle is reported with each reading; never pick one.
  A ruling settles it, against your own reading of the CR too: the card's own, else the newest of a card with the same wording.
- Log `review-started`, then `review-passed` or `review-blocked --findings <n>` (`card-issues.py --as CLAIMANT log N ...`).
  Leave `git status` clean, then leave the worktree.

Commands, files and waiting follow `author-brief.md`, "How you work".

Report: the verdict; the commits as they stand; what you fixed, with the break that proves each; blocking findings; the
pass line on the final HEAD; and what the author could have caught itself that `author-brief.md` does not say.
