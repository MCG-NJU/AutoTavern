# TavernGym 37.2 preview

This page describes the intermediate preview. See [37.2.2](PATCH_37.2.2.md) for the current release.

[Back to AutoTavern](../README.md)

Work toward Hearthstone Battlegrounds **37.2** (Season 15, released 2026-12-01). The card table
is on 37.2, the changed cards' scripts follow it, and every card in a 37.2 pool (minions, Tavern
spells, Timewarp cards) has a script (`tests/cards_372.rs` checks this).

## Card table

- `CardId` is a `u32`: the low 16 bits are the table index (up to 65,536 cards), bits 16-19
  mark owned instances. Every existing card keeps its index. The layout is part of
  `CardDb::fingerprint`. A save written in the old `u16` layout (such as the released
  TavernBench states) still loads through `Game::from_json` when its table is a prefix of this
  one (at most 4,096 cards; the 37.0.2 table had 3,983): 37.2 only appends cards. Saves from
  any other table are refused.
- `tools/gen_carddb.py` applies, by default, `tools/overlays/37.0.2.json`, `37.2.json` and
  `37.2.manual.json`; `--base crates/taverngym/data/cards.json` does so without the resource
  bundle, and reapplying them to the committed table changes nothing. An overlay's `new_cards`
  are appended after every existing card. The table has 4,285 cards (`meta.server_patch`
  37.2; `client_version` stays 37.0.2 until the client data is out).
- `tools/blizzard_cards.py fetch` saves the official Battlegrounds card library
  (hearthstone.blizzard.com, en-us and zh-cn) to `tools/snapshots/blizzard.json`;
  `tools/blizzard_cards.py notes` saves the 37.2 patch notes of hsbg.cards to
  `tools/snapshots/hsbg_37.2.json`; `tools/blizzard_cards.py overlay` builds
  `tools/overlays/37.2.json` from both against the 37.0.2 table kept in
  `tools/snapshots/cards_37.0.2.json.gz`. Cards are matched by `dbf`. A card the table lacks
  becomes a new card with the provisional id `DBF_<dbf>` until the client data with its real id
  is out. Known cards get their Attack, Health, Tier, Cost, text and keywords; a minion's own
  keywords (Taunt, Divine Shield, Battlecry, ...) follow its new text.
- The library leaves out numbers it fills in at runtime ("Give a minion + /+ .", "Activate
  ( )"). The patch notes list the full text of every new and changed card in its normal form:
  where the library has gaps, the notes' text is used (37 cards). A remaining text with gaps
  is not applied and is listed in `tools/overlays/37.2.review.json`, as is everything below.
- Chinese texts: the library's is used when it has no gaps. Otherwise, when only numbers
  changed, the table's text gets the new numbers; when the wording changed too, it is left
  empty rather than describing the 37.0.2 card (9 changed cards, and new cards without a
  complete text).
- `tools/overlays/37.2.manual.json` holds what neither source gives: Golden texts whose
  numbers both leave out (the normal text with the Golden amounts), Ozumat's Tentacle (1/1,
  no Taunt) and Growing Ooze (`HSBG_GrowingOoze`, the Aberration token that Timewarped Rot
  gives, which only the patch notes describe). A new minion the library has no Golden form for (Scaled Sovereign) gets one with
  double stats, listed under `made_up_goldens` in the review file.
- Only the minion pools are taken from the library as they are. The hero, spell, trinket and
  timewarp lists there ignore the Naga rotation and bans (they show Queen Azshara while no Naga
  minion is in the pool), so a known card they list that our pool leaves out is held in the
  review file instead of added. Removals and new cards are applied.
- The snapshot of 2026-11-29: 301 new cards, 149 changed ones; minion pool +41/-114 (as the
  patch notes list it) plus the new minions; spell -9, trinket -21, timewarp -46.
- 37.2 removed Dark Paradox: a lobby whose pool has none of its forms has no Paradox
  (`Game::paradox` is `None`).

## Changed card scripts

The scripts of the changed cards follow their 37.2 texts, among them: Activate replaces the
turn-based triggers of Timewarped Tipper (1), Bloodbinder, Bandit (discard a hand card),
Devourer and Stone Age Slab (0); Goldrinn gives Beasts +5/+5 this game (`PlayerStats::beast_atk`
/ `beast_hp`); Timewarped Nalaa, Painter, Sensei and Prismscale act at the end of turn;
Hooktusk buffs other Pirates; Timewarped Collector needs another Golden minion; Scarlet Survivor
keeps Divine Shield; Rescue Bot has a Battlecry; Lubber's Tavern spells give +2/+2. Number
changes (Saurolisk, Hyena, Rewinder, Imp-filtrator, Leviathan, Nomi, Botanist, ...) follow the
table. Timewarped Tichondrius grows by one step each turn (the step size is a guess until the
client data is out).

- The Minor Timewarp always offers a Hero Power: since 37.2 every "Power of" spell costs 1, so
  offer shapes without a cheap non-minion are skipped there (before, only in experimental mode).

## New and returning cards

The scripts are in `src/content/new372_a.rs` (neutral, Aberration, Beast, Demon),
`new372_b.rs` (the other types), `new372_c.rs` (Tavern spells and the spells cards give) and
`new372_d.rs` (Timewarp cards). Numbers are the patch notes' for normal forms and the library's
(or `37.2.manual.json`'s) for Golden ones. Engine support they added:

- Events `KeywordGained` (a board minion newly has a Bonus Keyword) and `SummonFailed` (a
  summon found the board full).
- `PlayerStats`: `hero_damage_taken` (Pain Promoter), `automatons_summoned` (Ancestral
  Automaton: each one counts itself once, marked in its `counter`), `tavern_low_atk/hp` (Void
  Pup Trainer: Tavern minions of Tier 3 or below) and `battlecry_discounts` (Future Fighter).
- Prices: `Game::slot_base_price` is a slot's price before discounts and trinkets; "reduce the
  cost of cards in the Tavern" lowers it (Hostile Haggler), a price set on a spell slot now
  counts (Bounties), Cut-rate Crewman costs (2), Timewarped Future Fighter lowers Battlecry
  minions and Timewarped Concierge Tavern spells that give stats (their text has a "+n").
- `Ctx::stat_gain` gives an `on_stats` hook the gain (Timewarped Soldier, Sergeant);
  `Ctx::selling` the sold minion's stats (Timewarped Recyclebot).
- Hooks in the engine: a Divine Shield that absorbs a hit (Timewarped Hardlight), a discarded
  hand card (Timewarped Tumor, Voidpriest), a Discover pick (Timewarped Mycologist, Cunning
  Chameleon, Clunker Junker), a helpful Refresh (Timewarped Wisdomball) and the Tavern fill
  (Timewarped Looter turns minions of Tier 2 or below into Bounties).
- Squirky tags a stat spell in hand through its spell data (bit 20 and up: +3/+3 each).

Simulator choices where the text leaves the rule open: Timewarped Holmes's guess is random
among its real minion and two others; Timewarped Rite of Atrocity gives the plain copy with one
fitting Dark Gift instead of a choice; Timewarped Sr. Scout improves only on the board; a Golden
Timewarped Nightmare passes the Golden form; Cunning Chameleon keeps the copied Deathrattle as
an attachment until the next turn starts.

## Keywords and mechanics

- **Resilient** (`Kw::RESILIENT`, card keyword `RESILIENT`): a minion that is attacked takes
  half of the attacker's hit, rounded up (`combat::resilient_damage`). Cleave splash, the hit it
  takes back when it attacks and other damage are not reduced. The keyword name in the client
  data is not known yet; `RESILIENT` is a placeholder until the 37.2 data is available.
- **Bonus Keywords**: Resilient replaces Stealth (`Kw::BONUS`, `content::BONUS_KWS`,
  `demons::bonus_keywords`).
- **Mission**: `Script::mission = Some((goal, reward))`. A card's hooks report progress with
  `Ctx::mission_progress`; the reward runs once, when the goal is reached. Progress made in
  combat is kept on the warband. Simulator convention until the server's rule is known: a
  Golden made from a triple keeps the furthest progress of its parts and stays complete if any
  part completed its Mission. `Minion::mission` / `mission_done` hold the state;
  `debug::minion_json` shows it as `mission`.

## Interface

- Each minion block of the observation adds one keyword value (Resilient) and two Mission
  values: 3,497 floats per observation instead of 3,227. Models trained on the 37.0.2 layout
  need retraining or an adapter. The action space (245) and card indices (124) are unchanged.
