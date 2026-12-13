# TavernGym 37.2.2

This release targets solo Battlegrounds client **37.2.2.260263** with the December 11
pool changes. The [37.2 preview](PATCH_37.2.md) describes the underlying Mission and
Resilient mechanics. The [content report](CONTENT.md) lists the registered cards.

## Upgrading a policy

| Interface | 37.0.2 | 37.2.2 |
| --- | ---: | ---: |
| Numeric features | 3,227 | 3,497 |
| Card indices per observation | 124 | 124 |
| Entries in the card table | 3,983 | 4,287 |
| Discrete actions | 245 | 245 |

Read the dimensions from `taverngym.layout()`, `OBS_FLOATS`, `OBS_CARDS` and
`N_CARDS`. Card index zero denotes an empty slot in an observation. Allow 4,288
embedding rows. Update the per-minion features and expand the embedding table before
reusing 37.0.2 weights, or retrain. The wider card identifier preserves the table index
in its low 16 bits. The loader recognizes compatible legacy saves by their table prefix.

On a hand of more than ten cards, action 196 cycles the visible page. Check the legal
mask before using it. Indexed play and magnetize actions address that page. Normal
hands still use the first page. [Timewarp](TIMEWARP.md) visits are enabled by default.
Trinket and Dark Gift offers are disabled in the default rules. A completed game can
supply the previous warband for the same seat on an environment reset.

The published TavernBench tasks, labels, states and scores are unchanged. Their
historical results used older rules. Use the original release to reproduce those runs.

## Stat gain recursion

Two Tentacles of C'Thun and a Timewarped Whelp Smuggler could recurse until the
process overflowed its stack. The first Tentacle's temporary attack triggers Smuggler.
The extra health then appears to come from Smuggler, so the other Tentacle pays out,
starting the same chain in reverse.

The simulator keeps the health bonus and skips the secondary Tentacle trigger for
the current payout recipient. It restores the previous recipient after nested effects.
This is a finite resolution for the simulator. The live server's precise resolution
has not been verified. [Regression cases](../crates/taverngym/tests/feedback.rs)
cover independent buffs, golden copies, multiple Smugglers and a full-board Mission.

## Rebuilding the table offline

Run `python tools/gen_carddb.py --check` at the repository root. The generator starts
with the 37.0.2 snapshot, applies the 37.2 preview and manual overlays, then applies
[37.2.2](../tools/overlays/37.2.2.json). The final step resolves 302 preview identifiers
in place and appends the two N'Zoth forms. The generator verifies reciprocal card links.
Run without `--check` to rewrite the table.

The catalog combines [English](https://api.hearthstonejson.com/v1/260263/enUS/cards.json)
and [Chinese](https://api.hearthstonejson.com/v1/260263/zhCN/cards.json) client data with
[the pinned Battlegrounds definitions](https://github.com/HearthSim/hsdata/blob/22e9205de8998008bb479cf92e62b2c6d393b333/CardDefs.Bacon.xml).
Rules and availability follow the [December 7 hotfix](https://us.forums.blizzard.com/en/hearthstone/t/3721-hotfix-patch/168963),
[37.2.2 patch notes](https://hearthstone.blizzard.com/en-us/news/24323167/3722-patch-notes)
and [December 11 bans](https://us.forums.blizzard.com/en/hearthstone/t/bans-what-and-where/151289).
Cunning Chameleon and Timewarped Looter retain their definitions for lookup and are
excluded from offers. Server-side randomization and undocumented interactions may differ.
