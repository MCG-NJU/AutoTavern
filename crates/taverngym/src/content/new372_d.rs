//! 37.2 Timewarp cards: the Timewarped minions and spells that are new in 37.2 (Minor
//! Timewarp: 3 Chronum, Major Timewarp: 5). Golden forms double the numbers (`me.g()`).

use super::gifts::{gifted_options, window_gifts};
use super::new372_a::{GROWING_OOZE, discard_target, random_tavern_spell};
use super::new372_b::INVOCATIONS;
use super::*;
use crate::cards::{CardDef, CardKind};

const GOLDRINNS_BLESSING: &str = "BG37_320";
const COMMAND_THE_ELEMENTS: &str = "BG37_894";
const ECHOING_ROAR: &str = "BG28_814";
const DRAGONSTORM: &str = "BG37_311";
const SANCTIFY: &str = "BG33_817";
const BANANA: &str = "BG28_897";
const CORRUPTED_COIN: &str = "BG36_303";
const PLANT: &str = "UNG_999t2t1";
const SATELLITE: &str = "BG31_171t";
const APPRENTICE: &str = "BG33_890t";
const GEM_TAUNT: &str = "BG20_GEM_Taunt";
const GEM_REBORN: &str = "BG20_GEM_Reborn";
const GEM_DIVINE_SHIELD: &str = "BG20_GEM_DivineShield";
const BLOOD_GEM: &str = "BG20_GEM";

pub const HARDLIGHT: &str = "BG37_176";
pub const TUMOR: &str = "BG37_Giant_525";
pub const VOIDPRIEST: &str = "BG37_Giant_529";
pub const DUKE: &str = "BG37_Giant_523";
pub const CONCIERGE: &str = "BG37_Giant_231";
pub const FUTURE_FIGHTER: &str = "BG37_Giant_402";
pub const LOOTER: &str = "BG37_Giant_233";
pub const WISDOMBALL: &str = "BG37_Giant_887";
const NIGHTMARE: &str = "BG37_Giant_822";
const MIRROR_MAGE: &str = "BG37_Giant_826";
const CHAMELEON: &str = "BG37_321";
const CLUNKER_JUNKER: &str = "BG29_503";
const MYCOLOGIST: &str = "BG37_Giant_805";

fn mission_left(sh: &crate::script::Shown, goal: i32) -> i32 {
    sh.minion.map_or(goal, |m| (goal - m.mission).max(0))
}

/// Whether a friendly board minion of `card` (normal or Golden) is on the side.
fn on_side(c: &Ctx, side: Side, card: &str) -> bool {
    let id = cid(card);
    c.boards[side]
        .iter()
        .any(|m| m.alive() && db().normal_of(m.card) == id)
}

/// Gain `atk`/`hp` and the Bonus Keywords in `kw` ("gain its Bonus Keywords and stats").
fn absorb(c: &mut Ctx, eid: EntityId, atk: i32, hp: i32, kw: Kw) {
    c.buff(eid, atk, hp);
    for k in BONUS_KWS {
        if kw.has(k) {
            c.give_kw(eid, k);
        }
    }
}

/// Double a minion's stats (gain its current Attack and Health).
fn double_stats(c: &mut Ctx, eid: EntityId) {
    if let Some((a, h)) = c.find_any(eid).map(|m| (m.atk, m.hp)) {
        c.buff(eid, a.max(0), h.max(0));
    }
}

/// The card of minion `eid`, alive or dead this combat.
fn card_of(c: &Ctx, side: Side, eid: EntityId) -> Option<CardId> {
    c.find_any(eid).map(|m| m.card).or_else(|| {
        c.cs[side]
            .dead
            .iter()
            .rev()
            .find(|d| d.eid == eid)
            .map(|d| d.card)
    })
}

fn minion_item(c: &mut Ctx, side: Side, card: CardId) -> Item {
    Item::Minion(c.new_minion(side, card))
}

fn card_item(c: &mut Ctx, side: Side, card: CardId) -> Item {
    if db().get(card).kind == CardKind::Minion {
        minion_item(c, side, card)
    } else {
        Item::spell(card)
    }
}

/// Discover a minion that passes `f` (pool, any Tier) with a fitting Dark Gift.
fn discover_gifted(c: &mut Ctx, side: Side, source: CardId, f: impl Fn(&CardDef) -> bool) -> bool {
    let turn = c.g.turn;
    let d = db();
    let cands: Vec<CardId> =
        c.g.universe
            .iter()
            .copied()
            .filter(|x| {
                let def = d.get(*x);
                f(def) && c.g.pool.get(*x) > 0 && crate::recruit::gift_discoverable(def, turn)
            })
            .collect();
    let gifts = window_gifts(c);
    let options = gifted_options(c, side, &cands, 3, &gifts, Races::NONE, false);
    if options.is_empty() {
        return false;
    }
    c.offer_discover(side, source, options);
    true
}

/// "Discover a minion of your most common type with a Dark Gift" (Tier `min..=max`).
fn discover_common_gifted(c: &mut Ctx, side: Side, source: CardId, min: u8, max: u8) {
    let Some(r) = c.most_common_race(side) else {
        return;
    };
    discover_gifted(c, side, source, |d| {
        d.races.intersects(r) && d.tier >= min && d.tier <= max
    });
}

/// Hand ids of the side's discardable cards, left to right.
fn discardable_hids(c: &Ctx, side: Side) -> Vec<EntityId> {
    c.player_ref(side).map_or(vec![], |p| {
        p.hand
            .iter()
            .filter(|h| crate::recruit::discardable(h))
            .map(|h| h.hid)
            .collect()
    })
}

/// Per-turn use count kept in the minion's `counter` ("(N times per turn.)").
fn use_per_turn(c: &mut Ctx, eid: EntityId, limit: i32) -> bool {
    match c.minion_mut(eid) {
        Some(m) if m.counter < limit => {
            m.counter += 1;
            true
        }
        _ => false,
    }
}

fn reset_counter(c: &mut Ctx, me: Me) {
    if let Some(m) = c.minion_mut(me.eid) {
        m.counter = 0;
    }
}

// ---------------------------------------------------------------------------- engine hooks

/// Timewarped Hardlight: after a friendly Divine Shield prevents `amount` damage, gain that
/// much Attack (Golden: twice).
pub fn shield_prevented(c: &mut Ctx, side: Side, amount: i32) {
    let id = cid(HARDLIGHT);
    let hl: Vec<(EntityId, i32)> = c.boards[side]
        .iter()
        .filter(|m| m.alive() && db().normal_of(m.card) == id)
        .map(|m| (m.eid, if m.golden { 2 } else { 1 }))
        .collect();
    for (e, g) in hl {
        c.buff(e, amount * g, 0);
    }
}

/// A hand card was discarded: Timewarped Tumor gains a discarded minion's Bonus Keywords and
/// stats; Timewarped Voidpriest gets a copy of it (3 times per turn).
pub fn on_discard_item(c: &mut Ctx, side: Side, item: &Item) {
    let (tumor, voidpriest) = (cid(TUMOR), cid(VOIDPRIEST));
    let watchers: Vec<(EntityId, CardId, i32)> = c.boards[side]
        .iter()
        .filter(|m| m.alive())
        .map(|m| (m.eid, db().normal_of(m.card), if m.golden { 2 } else { 1 }))
        .filter(|x| x.1 == tumor || x.1 == voidpriest)
        .collect();
    for (e, card, g) in watchers {
        if card == tumor {
            if let Item::Minion(m) = item {
                let kw = Kw(m.kw.0 & BONUS_KWS.iter().fold(0, |a, k| a | k.0));
                absorb(c, e, m.atk * g, m.hp * g, kw);
            }
        } else if use_per_turn(c, e, 3) {
            let copy = match item {
                Item::Minion(m) => Item::Minion(c.full_copy(m)),
                other => other.clone(),
            };
            c.add_to_hand(side, copy);
        }
    }
}

/// Timewarped Concierge: Tavern spells that give stats cost (1) less (Golden: 2).
pub fn concierge_discount(c_board: &[Minion], card: CardId) -> i32 {
    let id = cid(CONCIERGE);
    let n: i32 = c_board
        .iter()
        .filter(|m| db().normal_of(m.card) == id)
        .map(|m| if m.golden { 2 } else { 1 })
        .sum();
    if n > 0 && gives_stats(card) { n } else { 0 }
}

/// A Tavern spell whose text gives stats ("+2/+2", "+4 Attack", "+3 Health").
pub fn gives_stats(card: CardId) -> bool {
    let t = &db().get(card).text;
    let b = t.as_bytes();
    (0..b.len().saturating_sub(1)).any(|i| b[i] == b'+' && b[i + 1].is_ascii_digit())
}

/// Timewarped Future Fighter: Battlecry minions in the Tavern cost (1) less (Golden: 2).
pub fn future_fighter_discount(board: &[Minion]) -> i32 {
    let id = cid(FUTURE_FIGHTER);
    board
        .iter()
        .filter(|m| db().normal_of(m.card) == id)
        .map(|m| if m.golden { 2 } else { 1 })
        .sum()
}

/// Timewarped Looter: after a Refresh, the Tavern's minions from Tier 2 or below become
/// random Bounties.
pub fn looter_refresh(c: &mut Ctx, side: Side) {
    if !on_side(c, side, LOOTER) {
        return;
    }
    let Some(p) = c.owner[side] else { return };
    let low: Vec<EntityId> = c.g.players[p]
        .shop
        .iter()
        .filter(|s| s.item.as_minion().is_some_and(|m| m.tier <= 2))
        .map(|s| s.sid)
        .collect();
    for sid in low {
        let Some(m) = c.take_from_shop(side, sid) else {
            continue;
        };
        c.g.pool.return_minion(&m);
        let Some(&b) = c.g.rng.pick(&BOUNTIES) else {
            return;
        };
        let new = c.g.alloc_eid();
        c.g.players[p]
            .shop
            .push(crate::state::ShopSlot::new(new, Item::spell(cid(b))));
    }
}

/// Timewarped Wisdomball: this turn, a Refresh is helpful half of the time.
pub fn wisdomball_helps(c: &mut Ctx, side: Side) -> bool {
    let turn = c.g.turn as i32;
    c.card_data(side, cid(WISDOMBALL)) == turn + 1 && c.g.rng.below(2) == 0
}

/// Discover picks that do more than land in hand.
pub fn after_discover_372(
    c: &mut Ctx,
    side: Side,
    source: CardId,
    card: CardId,
    hid: Option<EntityId>,
) {
    let src = db().normal_of(source);
    if src == cid(MYCOLOGIST) {
        // Timewarped Mycologist: also get a 1/1 Murloc that teaches the Discovered spell.
        let mut a = c.new_minion(side, cid(APPRENTICE));
        a.counter = card.0 as i32 + 1;
        c.add_to_hand(side, Item::Minion(a));
    } else if src == cid(CHAMELEON) {
        // Cunning Chameleon: copy the Deathrattle of the Discovered minion until next turn.
        let Some(e) = c.boards[side]
            .iter()
            .find(|m| db().normal_of(m.card) == src && m.counter > 0)
            .map(|m| m.eid)
        else {
            return;
        };
        if let Some(m) = c.minion_mut(e) {
            m.counter = card.0 as i32 + 1;
            m.attached.push(card);
        }
    } else if src == cid(CLUNKER_JUNKER) {
        // Clunker Junker: the Discovered Mech is Magnetized to the chosen Mech at once.
        let host = c.boards[side]
            .iter()
            .find(|m| m.is(Races::MECH) && m.counter == -(source.0 as i32))
            .map(|m| m.eid);
        let (Some(host), Some(hid)) = (host, hid) else {
            return;
        };
        let Some(pl) = c.player(side) else { return };
        let Some(i) = pl.hand.iter().position(|h| h.hid == hid) else {
            return;
        };
        let h = pl.hand.remove(i);
        if let Some(m) = c.minion_mut(host) {
            m.counter = 0;
        }
        if let Item::Minion(m) = h.item {
            crate::recruit::magnetize_onto(c, side, host, m);
        }
    }
}

/// Squirky's tags live above bit 20 of a stat spell's data (whose data is otherwise 0).
const SQUIRKY_TAG: i32 = 1 << 20;

/// The extra stats a Tavern spell copy gives from Squirky (+3/+3 per tag).
pub fn squirky_extra(data: i32) -> i32 {
    if data >= SQUIRKY_TAG {
        3 * (data / SQUIRKY_TAG)
    } else {
        0
    }
}

// ---------------------------------------------------------------------------- scripts

fn command_the_elements(c: &mut Ctx, me: Me) {
    give_n(c, me.side, COMMAND_THE_ELEMENTS, me.g() as usize);
}

fn get_dragonstorm(c: &mut Ctx, me: Me) {
    give_n(c, me.side, DRAGONSTORM, me.g() as usize);
}

fn breakout(c: &mut Ctx, me: Me) {
    lockbox_or_hasten(c, me.side, me.g());
}

fn sweet_tooth(c: &mut Ctx, me: Me) {
    give_n(c, me.side, CORRUPTED_COIN, me.g() as usize);
}

fn assistant(c: &mut Ctx, me: Me) {
    c.add_fodder(me.side, me.g() as u8, 3);
}

fn scrapsmith(c: &mut Ctx, me: Me) {
    give_random_of(
        c,
        me.side,
        &[GEM_TAUNT, GEM_DIVINE_SHIELD, GEM_REBORN],
        me.g(),
    );
}

fn gem_smuggler(c: &mut Ctx, me: Me) {
    for e in c.friendly(me.side) {
        if e != me.eid {
            gems_on(c, me.side, e, 2 * me.g());
        }
    }
}

pub fn scripts() -> Vec<(&'static str, Script)> {
    vec![
        // ------------------------------------------------------------------ Minor (3)
        // Timewarped Clan Trainer: Activate (2): double the stats of your two (three)
        // lowest-Attack minions.
        (
            "BG37_Giant_891",
            Script {
                activate: Some((3, TargetSpec::None, |c, me, _| {
                    let mut v: Vec<(EntityId, i32)> = c.boards[me.side]
                        .iter()
                        .filter(|m| m.alive())
                        .map(|m| (m.eid, m.atk))
                        .collect();
                    v.sort_by_key(|x| x.1);
                    for (e, _) in v.into_iter().take(2) {
                        if let Some((a, h)) = c.minion(e).map(|m| (m.atk, m.hp)) {
                            c.buff(
                                e,
                                a.max(0).saturating_mul(me.g()),
                                h.max(0).saturating_mul(me.g()),
                            );
                        }
                    }
                })),
                ..E
            },
        ),
        // Timewarped Contortionist: Rally: your Tavern spells give an extra +1/+1 (+2/+2).
        (
            "BG37_Giant_806",
            Script {
                rally: Some(|c, me, _| {
                    let g = me.g();
                    c.bump_player_stat(me.side, |s| {
                        s.spell_atk = s.spell_atk.saturating_add(g);
                        s.spell_hp = s.spell_hp.saturating_add(g);
                    });
                }),
                ..E
            },
        ),
        // Timewarped Telescope: Discover a minion of your most common type with a Dark Gift.
        (
            "BG37_Giant_882",
            Script {
                spell: Some(|c, me, _| {
                    let tier = c.tier(me.side);
                    discover_common_gifted(c, me.side, me.card, 1, tier);
                }),
                ..E
            },
        ),
        // Timewarped Outpourer: whenever you play an Elemental, cast a random Elemental
        // Invocation on it (Golden: twice).
        (
            "BG37_Giant_835",
            Script {
                on_event: Some(|c, me, e| {
                    let Event::Played { side, eid, played } = e else {
                        return;
                    };
                    if *side != me.side || !played.races.intersects(Races::ELEMENTAL) {
                        return;
                    }
                    for _ in 0..me.g() {
                        if let Some(&s) = c.g.rng.pick(&INVOCATIONS) {
                            c.you_cast(me.side, cid(s), 0, *eid, 0);
                        }
                    }
                }),
                listens: ev::PLAYED,
                ..E
            },
        ),
        // Timewarped Avalanche Caller: Activate (0): sell a friendly minion to gain its Bonus
        // Keywords and stats (Golden: double the stats).
        (
            "BG37_Giant_836",
            Script {
                activate: Some((0, TargetSpec::FriendlyOther, |c, me, t| {
                    let Some((s, i)) = c.locate(t) else { return };
                    if s != me.side {
                        return;
                    }
                    let m = &c.boards[s][i];
                    let (a, h, kw) = (m.atk, m.hp, m.kw);
                    c.sell_minion(s, i);
                    let kw = Kw(kw.0 & BONUS_KWS.iter().fold(0, |x, k| x | k.0));
                    absorb(c, me.eid, a * me.g(), h * me.g(), kw);
                })),
                ..E
            },
        ),
        // Timewarped Prophet of the Boar: Taunt. After you play a Quilboar, get a Blood Gem
        // and play another on this (Golden: 2 each).
        (
            "BG37_Giant_815",
            Script {
                on_event: Some(|c, me, e| {
                    let Event::Played { side, played, .. } = e else {
                        return;
                    };
                    if *side != me.side
                        || played.source == me.eid
                        || !played.races.intersects(Races::QUILBOAR)
                    {
                        return;
                    }
                    give_n(c, me.side, BLOOD_GEM, me.g() as usize);
                    gems_on(c, me.side, me.eid, me.g());
                }),
                listens: ev::PLAYED,
                ..E
            },
        ),
        // Timewarped Scrapsmith: Battlecry and Deathrattle: get a Blood Gem that gives a
        // Quilboar Taunt, Divine Shield or Reborn.
        (
            "BG37_Giant_816",
            Script {
                battlecry: Some(|c, me, _| scrapsmith(c, me)),
                deathrattle: Some(scrapsmith),
                ..E
            },
        ),
        // Timewarped Sr. Scout: when you sell this, Discover a Tier 2 minion with a Dark Gift.
        // Improves each turn (+1 Tier, counter = improvements, up to Tier 6).
        (
            "BG37_Giant_895",
            Script {
                start_of_turn: Some(|c, me| {
                    c.counter_perm(me.side, me.eid, 1);
                }),
                on_sell: Some(|c, me| {
                    let cap = if c.player_ref(me.side).is_some_and(|p| p.tier7) {
                        7
                    } else {
                        6
                    };
                    let t = (2 + me.data.max(0)).min(cap) as u8;
                    for _ in 0..me.g() {
                        discover_gifted(c, me.side, me.card, |d| d.tier == t);
                    }
                }),
                ..E
            },
        ),
        // Timewarped Reflector: after you cast a Tavern spell on a friendly minion, this casts
        // it on the minion to the left of it (Golden: twice).
        (
            "BG37_Giant_896",
            Script {
                on_event: Some(|c, me, e| {
                    let Event::SpellCast {
                        side,
                        card,
                        target,
                        tavern: true,
                        data,
                        opt,
                    } = e
                    else {
                        return;
                    };
                    if *side != me.side || *target == 0 || !c.on_board(*target) {
                        return;
                    }
                    let Some((s, i)) = c.locate(me.eid) else {
                        return;
                    };
                    if i == 0 || c.locate(*target).is_none_or(|x| x.0 != me.side) {
                        return;
                    }
                    let left = c.boards[s][i - 1].eid;
                    if left == *target {
                        return;
                    }
                    for _ in 0..me.g() {
                        c.cast_spell(me.side, *card, *data, left, *opt);
                    }
                }),
                listens: ev::SPELL_CAST,
                ..E
            },
        ),
        // Timewarped Cutlassier: Mission: add 15 cards to your hand for your Tavern spells to
        // give an extra +5/+5 (+10/+10) this game.
        (
            "BG37_516",
            Script {
                on_event: Some(|c, me, e| {
                    if matches!(e, Event::CardAdded { side, .. } if *side == me.side) {
                        c.mission_progress(me.side, me.eid, 1);
                    }
                }),
                listens: ev::CARD_ADDED,
                mission: Some((15, |c, me| {
                    let g = 5 * me.g();
                    c.bump_player_stat(me.side, |s| {
                        s.spell_atk = s.spell_atk.saturating_add(g);
                        s.spell_hp = s.spell_hp.saturating_add(g);
                    });
                })),
                shown: Some(|_, sh| {
                    let g = if sh.golden { 2 } else { 1 };
                    vec![mission_left(sh, 15), 5 * g, 5 * g, mission_left(sh, 15)]
                }),
                ..E
            },
        ),
        // Timewarped Graverobber: Activate (0): destroy another friendly minion to gain
        // "Deathrattle: Summon that minion" until next turn (counter = its card + 1).
        (
            "BG37_Giant_825",
            Script {
                activate: Some((0, TargetSpec::FriendlyOther, |c, me, t| {
                    let Some(card) = c.minion(t).map(|m| db().normal_of(m.card)) else {
                        return;
                    };
                    c.destroy(t);
                    if let Some(m) = c.minion_mut(me.eid) {
                        m.counter = card.0 as i32 + 1;
                    }
                })),
                start_of_turn: Some(reset_counter),
                deathrattle: Some(|c, me| {
                    let n = c.cs[me.side]
                        .dead
                        .iter()
                        .rev()
                        .find(|d| d.eid == me.eid)
                        .map_or(0, |d| d.counter);
                    if n > 0 {
                        let card = CardId((n - 1) as u32);
                        for _ in 0..me.g() {
                            c.summon_card(me.side, me.pos, card, 1);
                        }
                    }
                }),
                ..E
            },
        ),
        // Timewarped Morchie: Activate (4): Discover a 2-Cost minion from the Minor Timewarp.
        (
            "BG37_Giant_899",
            Script {
                activate: Some((2, TargetSpec::None, |c, me, _| {
                    for _ in 0..me.g() {
                        let cards = super::timewarp::discover_minions(c, me.side, false, 2, 3);
                        let options = cards
                            .into_iter()
                            .map(|x| minion_item(c, me.side, x))
                            .collect();
                        c.offer_discover(me.side, me.card, options);
                    }
                })),
                ..E
            },
        ),
        // Timewarped Holmes: Activate (0): guess which minion is in your next opponent's
        // warband (a Discover of three: one is in it) to get a copy of it.
        (
            "BG37_Giant_910",
            Script {
                activate: Some((0, TargetSpec::None, |c, me, _| {
                    let Some(p) = c.owner[me.side] else { return };
                    let Some(opp) = c.g.players[p].next_opponent else {
                        return;
                    };
                    let warband: Vec<CardId> = c.g.players[opp]
                        .board
                        .iter()
                        .map(|m| db().normal_of(m.card))
                        .collect();
                    let Some(&right) = c.g.rng.pick(&warband) else {
                        return;
                    };
                    let tier = c.g.players[opp].tier;
                    let mut cards: Vec<CardId> = c
                        .minion_options(me.side, 2, |d| d.tier <= tier && !warband.contains(&d.cid))
                        .into_iter()
                        .map(|x| x.card())
                        .collect();
                    cards.push(right);
                    c.g.rng.shuffle(&mut cards);
                    c.set_card_data(me.side, me.card, right.0 as i32);
                    let options = cards
                        .into_iter()
                        .map(|id| minion_item(c, me.side, id))
                        .collect();
                    c.offer_discover(me.side, me.card, options);
                })),
                discover_pick: Some(|c, side, source, item| {
                    if item.card().0 as i32 != c.card_data(side, source) {
                        return None;
                    }
                    if db().get(source).normal.is_some() {
                        c.give_card(side, item.card());
                    }
                    Some(item)
                }),
                ..E
            },
        ),
        // Timewarped Amalgam of the Deep: Activate (1): choose another friendly minion;
        // Discover a minion of the same type.
        (
            "BG37_Giant_911",
            Script {
                activate: Some((1, TargetSpec::FriendlyOther, |c, me, t| {
                    let Some(r) = c.minion(t).map(|m| m.races) else {
                        return;
                    };
                    if r.is_none() {
                        return;
                    }
                    let tier = c.tier(me.side);
                    c.discover_minion(me.side, me.card, 3, |d| {
                        d.races.intersects(r) && d.tier <= tier
                    });
                })),
                ..E
            },
        ),
        // Timewarped Rylak: Taunt. Deathrattle: trigger the Battlecries of adjacent minions.
        (
            "BG37_Giant_300",
            Script {
                deathrattle: Some(|c, me| {
                    let b = &c.boards[me.side];
                    let mut adj = vec![];
                    if me.pos > 0
                        && let Some(m) = b.get(me.pos - 1)
                    {
                        adj.push(m.eid);
                    }
                    if let Some(m) = b.get(me.pos) {
                        adj.push(m.eid);
                    }
                    for _ in 0..me.g() {
                        for &e in &adj {
                            c.trigger_battlecry_ext(me.side, e);
                        }
                    }
                }),
                ..E
            },
        ),
        // Timewarped Fruit Vendor: Activate (0): get 3 (6) Tavern Dish Bananas.
        (
            "BG37_Giant_301",
            Script {
                activate: Some((0, TargetSpec::None, |c, me, _| {
                    give_n(c, me.side, BANANA, 3 * me.g() as usize);
                })),
                ..E
            },
        ),
        // Timewarped Cub: Deathrattle: get a Goldrinn's Blessing.
        (
            "BG37_Giant_302",
            Script {
                deathrattle: Some(|c, me| give_n(c, me.side, GOLDRINNS_BLESSING, me.g() as usize)),
                ..E
            },
        ),
        // Timewarped Necromancer: Reborn. Activate (0): discard a card to give your left-most
        // Aberration (two) Reborn.
        (
            "BG37_Giant_520",
            Script {
                activate: Some((0, TargetSpec::Hand, |c, me, t| {
                    if !discard_target(c, me.side, t) {
                        return;
                    }
                    let targets: Vec<EntityId> = c
                        .friendly_where(me.side, |m| m.is(Races::ABERRATION))
                        .into_iter()
                        .take(me.g() as usize)
                        .collect();
                    for e in targets {
                        c.give_kw(e, Kw::REBORN);
                    }
                })),
                ..E
            },
        ),
        // Timewarped Soldier: whenever this gains stats, also give the stats to your Deity.
        (
            "BG37_Giant_521",
            Script {
                on_stats: Some(|c, me| {
                    let (a, h) = c.stat_gain;
                    if !c.combat && (a > 0 || h > 0) {
                        buff_deity(c, me.side, a.max(0) * me.g(), h.max(0) * me.g());
                    }
                }),
                ..E
            },
        ),
        // Timewarped Willbreaker: Activate (1): get 3 random Tavern spells; after you cast
        // one, discard the others.
        (
            "BG37_Giant_522",
            Script {
                activate: Some((1, TargetSpec::None, |c, me, _| {
                    let tier = c.tier(me.side);
                    for _ in 0..me.g() {
                        let spells: Vec<CardId> = (0..3)
                            .filter_map(|_| random_tavern_spell(c, me.side, tier))
                            .collect();
                        crate::recruit::give_linked_group(c, me.side, &spells, 1);
                    }
                })),
                ..E
            },
        ),
        // Timewarped Duke: has +4/+4 (+8/+8) for each card you've discarded this game
        // (`engine::bonus_of`).
        (DUKE, E),
        // Timewarped Rot: after you cast a spell on this, get a Growing Ooze (2 times per
        // turn; counter = this turn's).
        (
            "BG37_Giant_524",
            Script {
                start_of_turn: Some(reset_counter),
                on_event: Some(|c, me, e| {
                    if matches!(e, Event::SpellCast { side, target, .. }
                        if *side == me.side && *target == me.eid)
                        && use_per_turn(c, me.eid, 2)
                    {
                        give_n(c, me.side, GROWING_OOZE, me.g() as usize);
                    }
                }),
                listens: ev::SPELL_CAST,
                ..E
            },
        ),
        // Timewarped Tumor: whenever you discard a minion, gain its Bonus Keywords and stats
        // (`on_discard_item`).
        (TUMOR, E),
        // Timewarped Recyclebot: when you sell this, get a Magnetic Satellite with this
        // minion's Bonus Keywords and stats.
        (
            "BG37_Giant_170",
            Script {
                on_sell: Some(|c, me| {
                    let Some((a, h, kw)) = c.selling else { return };
                    let card = if me.golden {
                        db().golden_of(cid(SATELLITE))
                    } else {
                        cid(SATELLITE)
                    };
                    for _ in 0..2 {
                        let mut m = c.new_minion(me.side, card);
                        m.set_stats(a, h);
                        for k in BONUS_KWS {
                            if kw.has(k) {
                                m.give(k);
                            }
                        }
                        c.add_to_hand(me.side, Item::Minion(m));
                    }
                }),
                ..E
            },
        ),
        // Timewarped Breakout: Battlecry, Deathrattle and Rally: get a Lockbox, or open
        // yours 1 turn sooner.
        (
            "BG37_Giant_230",
            Script {
                battlecry: Some(|c, me, _| breakout(c, me)),
                deathrattle: Some(breakout),
                rally: Some(|c, me, _| breakout(c, me)),
                ..E
            },
        ),
        // Timewarped Mycologist: Activate (1): Discover a Tavern spell and get a 1/1 Murloc
        // to teach that spell (`after_discover_372`).
        (
            MYCOLOGIST,
            Script {
                activate: Some((2, TargetSpec::None, |c, me, _| {
                    let tier = c.tier(me.side);
                    for _ in 0..me.g() {
                        c.discover_spell(me.side, me.card, 3, |d| {
                            d.kind == CardKind::TavernSpell && d.pools.spell && d.tier <= tier
                        });
                    }
                })),
                ..E
            },
        ),
        // Timewarped Assistant: Battlecry and Rally: add a Fodder to your next 3 Refreshes.
        (
            "BG37_Giant_304",
            Script {
                battlecry: Some(|c, me, _| assistant(c, me)),
                rally: Some(|c, me, _| assistant(c, me)),
                ..E
            },
        ),
        // Timewarped Picky Eater: Activate (0): choose a minion in the Tavern; consume it to
        // gain its Bonus Keywords and stats.
        (
            "BG37_Giant_305",
            Script {
                activate: Some((0, TargetSpec::Tavern, |c, me, t| {
                    if let Some(kw) = c.consume(me.side, me.eid, t, me.g()) {
                        for k in BONUS_KWS {
                            if kw.has(k) {
                                c.give_kw(me.eid, k);
                            }
                        }
                    }
                })),
                ..E
            },
        ),
        // Timewarped Reverber Drake: Activate (0): cast Echoing Roar on this and another
        // friendly minion.
        (
            "BG37_Giant_306",
            Script {
                activate: Some((0, TargetSpec::FriendlyOther, |c, me, t| {
                    for _ in 0..me.g() {
                        c.you_cast(me.side, cid(ECHOING_ROAR), 0, me.eid, 0);
                        c.you_cast(me.side, cid(ECHOING_ROAR), 0, t, 0);
                    }
                })),
                ..E
            },
        ),
        // Timewarped Traverser: at the end of your turn, get a random Chromadrake and trigger
        // its Battlecry.
        (
            "BG37_Giant_307",
            Script {
                end_of_turn: Some(|c, me| {
                    for _ in 0..me.g() {
                        let Some(&d) = c.g.rng.pick(&super::CHROMADRAKES) else {
                            return;
                        };
                        let card = cid(d);
                        c.give_card(me.side, card);
                        if let Some(f) = script(card).and_then(|s| s.battlecry) {
                            f(
                                c,
                                Me {
                                    card,
                                    golden: false,
                                    ..me
                                },
                                0,
                            );
                        }
                    }
                }),
                ..E
            },
        ),
        // ------------------------------------------------------------------ Major (5)
        // Timewarped Muscle-o-Tron: Mission: Magnetize 3 Mechs to this to double its stats.
        (
            "BG37_170",
            Script {
                on_event: Some(|c, me, e| {
                    if matches!(e, Event::Magnetized { side, host, .. }
                        if *side == me.side && *host == me.eid)
                    {
                        c.mission_progress(me.side, me.eid, 1);
                    }
                }),
                listens: ev::MAGNETIZED,
                mission: Some((3, |c, me| {
                    for _ in 0..me.g() {
                        double_stats(c, me.eid);
                    }
                })),
                shown: Some(|_, sh| vec![3, mission_left(sh, 3)]),
                ..E
            },
        ),
        // Timewarped Hardlight: Divine Shield (`shield_prevented`).
        (HARDLIGHT, E),
        // Timewarped Mecherel: Divine Shield. After another friendly minion loses Divine
        // Shield, gain Divine Shield.
        (
            "BG37_181",
            Script {
                on_event: Some(|c, me, e| {
                    if matches!(e, Event::ShieldLost { side, eid } if *side == me.side && *eid != me.eid)
                    {
                        c.give_kw(me.eid, Kw::DIVINE_SHIELD);
                    }
                }),
                listens: ev::SHIELD_LOST,
                ..E
            },
        ),
        // Timewarped Thunder Knight: Battlecry and Deathrattle: get a Command the Elements.
        (
            "BG37_Giant_830",
            Script {
                battlecry: Some(|c, me, _| command_the_elements(c, me)),
                deathrattle: Some(command_the_elements),
                ..E
            },
        ),
        // Timewarped Nether Construct: Activate (1): double the stats of minions in the
        // Tavern.
        (
            "BG37_Giant_831",
            Script {
                activate: Some((1, TargetSpec::None, |c, me, _| {
                    for _ in 0..me.g() {
                        for sid in c.tavern_minions(me.side) {
                            double_stats(c, sid);
                        }
                    }
                })),
                ..E
            },
        ),
        // Timewarped Slinger: Battlecry: make another Murloc Golden.
        (
            "BG37_Giant_801",
            Script {
                battlecry: Some(|c, _, t| {
                    if let Some(m) = c.minion_mut(t)
                        && !m.golden
                        && db().get(m.card).golden.is_some()
                    {
                        super::spells::make_golden(m);
                    }
                }),
                battlecry_target: TargetSpec::FriendlyRaceOther(Races::MURLOC),
                ..E
            },
        ),
        // Timewarped Flat Tusk: whenever you spend 5 Gold, this plays a Blood Gem on all your
        // Quilboar (counter = Gold spent toward the next).
        (
            "BG37_Giant_810",
            Script {
                on_event: Some(|c, me, e| {
                    let Event::GoldSpent { side, amount } = e else {
                        return;
                    };
                    if *side != me.side {
                        return;
                    }
                    let Some(m) = c.minion_mut(me.eid) else {
                        return;
                    };
                    m.counter += amount;
                    let n = m.counter / 5;
                    m.counter %= 5;
                    for _ in 0..n {
                        for q in c.friendly_where(me.side, |m| m.is(Races::QUILBOAR)) {
                            gems_on(c, me.side, q, me.g());
                        }
                    }
                }),
                listens: ev::GOLD_SPENT,
                shown: Some(|_, sh| vec![5, 5 - sh.minion.map_or(0, |m| m.counter)]),
                ..E
            },
        ),
        // Timewarped Sergeant: Deathrattle: give your other minions +3 (+6) Health. Improves
        // permanently after this gains Attack (counter = improvements).
        (
            "BG37_Giant_820",
            Script {
                on_stats: Some(|c, me| {
                    if c.stat_gain.0 > 0 {
                        c.counter_perm(me.side, me.eid, 1);
                    }
                }),
                deathrattle: Some(|c, me| {
                    let n = c.cs[me.side]
                        .dead
                        .iter()
                        .rev()
                        .find(|d| d.eid == me.eid)
                        .map_or(0, |d| d.counter);
                    let h = 3 * me.g() * (1 + n);
                    for e in c.friendly(me.side) {
                        if e != me.eid {
                            c.buff(e, 0, h);
                        }
                    }
                }),
                ..E
            },
        ),
        // Timewarped Wallow: Activate (3): Discover a minion of your most common type from
        // Tier 4 or above with a Dark Gift.
        (
            "BG37_Giant_892",
            Script {
                activate: Some((3, TargetSpec::None, |c, me, _| {
                    discover_common_gifted(c, me.side, me.card, 4, 6);
                })),
                ..E
            },
        ),
        // Timewarped Tickatus: Activate (3): Discover a Tier 3 Darkmoon Prize.
        (
            "BG37_Giant_897",
            Script {
                activate: Some((3, TargetSpec::None, |c, me, _| {
                    super::darkmoon::discover_prize(c, me.side, me.card, 3);
                })),
                ..E
            },
        ),
        // Timewarped Fuel: Discover two Tier 6 minions with Dark Gifts.
        (
            "BG37_Giant_885",
            Script {
                spell: Some(|c, me, _| {
                    for _ in 0..2 {
                        discover_gifted(c, me.side, me.card, |d| d.tier == 6);
                    }
                }),
                ..E
            },
        ),
        // Timewarped Rite of Atrocity: choose a minion to get a plain copy of, with a Dark Gift
        // that fits it.
        (
            "BG37_Giant_886",
            Script {
                spell: Some(|c, me, t| {
                    let Some(card) = c.find_any(t).map(|m| db().normal_of(m.card)) else {
                        return;
                    };
                    let gifts = window_gifts(c);
                    let mut valid: Vec<_> = gifts
                        .into_iter()
                        .filter(|g| gift_fits(c, me.side, *g, db().get(card), db().get(card).tier))
                        .collect();
                    c.g.rng.shuffle(&mut valid);
                    let options: Vec<_> = valid
                        .into_iter()
                        .take(3)
                        .map(|g| {
                            let mut m = c.new_minion(me.side, card);
                            m.attached.push(g);
                            gift_init(&mut m, g, c.g.turn);
                            Item::Minion(m)
                        })
                        .collect();
                    if options.is_empty() {
                        c.give_card(me.side, card);
                    } else {
                        c.offer_discover(me.side, me.card, options);
                    }
                }),
                spell_target: TargetSpec::Friendly,
                ..E
            },
        ),
        // Timewarped Story: give a minion every Bonus Keyword.
        (
            "BG37_Giant_889",
            Script {
                spell: Some(|c, _, t| {
                    for k in BONUS_KWS {
                        c.give_kw(t, k);
                    }
                }),
                spell_target: TargetSpec::FriendlyOrTavern,
                ..E
            },
        ),
        // Timewarped Replicator: Deathrattle: discard your 2 right-most cards to summon a
        // Timewarped Replicator.
        (
            "BG37_515",
            Script {
                deathrattle: Some(|c, me| {
                    let hids = discardable_hids(c, me.side);
                    if hids.len() < 2 {
                        return;
                    }
                    for &h in hids.iter().rev().take(2) {
                        crate::recruit::discard_card(c, me.side, h);
                    }
                    c.summon_card(me.side, me.pos, me.card, 1);
                }),
                ..E
            },
        ),
        // Timewarped Mirror Mage: Activate (0): get a plain copy of a random friendly minion
        // (except Timewarped minions).
        (
            MIRROR_MAGE,
            Script {
                activate: Some((0, TargetSpec::None, |c, me, _| {
                    for _ in 0..me.g() {
                        let cards: Vec<CardId> = c.boards[me.side]
                            .iter()
                            .filter(|m| m.alive() && m.eid != me.eid)
                            .map(|m| db().normal_of(m.card))
                            .filter(|x| !db().get(*x).name.starts_with("Timewarped"))
                            .collect();
                        let Some(&card) = c.g.rng.pick(&cards) else {
                            return;
                        };
                        let mut m = c.new_minion(me.side, card);
                        c.take_pool_copy(&mut m);
                        c.add_to_hand(me.side, Item::Minion(m));
                    }
                })),
                ..E
            },
        ),
        // Timewarped Nightmare: Deathrattle: give a different friendly Undead "Deathrattle:
        // Summon a Timewarped Nightmare." (the card is attached as that text; attached, its
        // Deathrattle summons).
        (
            NIGHTMARE,
            Script {
                deathrattle: Some(|c, me| {
                    let host = card_of(c, me.side, me.eid).map(|x| db().normal_of(x));
                    if host == Some(cid(NIGHTMARE)) {
                        let undead: Vec<EntityId> =
                            c.friendly_where(me.side, |m| m.is(Races::UNDEAD) && m.eid != me.eid);
                        if let Some(&t) = c.g.rng.pick(&undead)
                            && let Some(m) = c.minion_mut(t)
                        {
                            m.attached.push(me.card);
                        }
                    } else {
                        c.summon_card(me.side, me.pos, me.card, 1);
                    }
                }),
                ..E
            },
        ),
        // Timewarped Sabercat: whenever a friendly Deathrattle minion dies, your Tavern spells
        // give an extra +1 (+2) Attack this game.
        (
            "BG37_Giant_823",
            Script {
                on_event: Some(|c, me, e| {
                    let Event::Died {
                        side, card, eid, ..
                    } = e
                    else {
                        return;
                    };
                    if *side == me.side
                        && c.dead_record(*side, *eid).map_or_else(
                            || db().get(*card).mech.has(Mech::DEATHRATTLE),
                            |d| d.had_deathrattle,
                        )
                    {
                        let g = me.g();
                        c.bump_player_stat(me.side, |s| {
                            s.spell_atk = s.spell_atk.saturating_add(2 * g)
                        });
                    }
                }),
                listens: ev::DIED,
                ..E
            },
        ),
        // Timewarped Piggy Bank: gain 2 Gold (improves each turn: its spell data).
        (
            "BG37_Giant_880",
            Script {
                spell: Some(|c, me, _| c.gain_gold(me.side, 2 + me.data.max(0))),
                shown: Some(|_, sh| vec![2 + sh.data.max(0)]),
                flags: flag::IMPROVES,
                ..E
            },
        ),
        // Timewarped Murozond: Activate (0): Discover a 2-Cost card from the Major Timewarp.
        (
            "BG37_Giant_893",
            Script {
                activate: Some((0, TargetSpec::None, |c, me, _| {
                    let cards = super::timewarp::discover_cards(c, me.side, true, 2, 3, false);
                    let options = cards
                        .into_iter()
                        .map(|x| card_item(c, me.side, x))
                        .collect();
                    c.offer_discover(me.side, me.card, options);
                })),
                ..E
            },
        ),
        // Timewarped Endurer: after you play a Blood Gem on a minion, give it Resilient until
        // next turn (3 times per turn).
        (
            "BG37_Giant_811",
            Script {
                start_of_turn: Some(reset_counter),
                on_event: Some(|c, me, e| {
                    let Event::GemPlayed { side, target } = e else {
                        return;
                    };
                    if *side == me.side && use_per_turn(c, me.eid, 3) {
                        c.give_kw_temp(*target, Kw::RESILIENT);
                    }
                }),
                listens: ev::GEM_PLAYED,
                ..E
            },
        ),
        // Timewarped Gem Smuggler: Battlecry and Activate (0): this plays 2 (4) Blood Gems on
        // all your other minions.
        (
            "BG37_Giant_812",
            Script {
                battlecry: Some(|c, me, _| gem_smuggler(c, me)),
                activate: Some((0, TargetSpec::None, |c, me, _| gem_smuggler(c, me))),
                ..E
            },
        ),
        // Timewarped Phalanx: Deathrattle: give a friendly minion of each type +2/+2
        // permanently. Improves after you play a minion with no type (counter).
        (
            "BG37_Giant_894",
            Script {
                on_event: Some(|c, me, e| {
                    if matches!(e, Event::Played { side, played, .. }
                        if *side == me.side && played.races.is_none())
                    {
                        c.counter_perm(me.side, me.eid, 1);
                    }
                }),
                listens: ev::PLAYED,
                deathrattle: Some(|c, me| {
                    let n = c.cs[me.side]
                        .dead
                        .iter()
                        .rev()
                        .find(|d| d.eid == me.eid)
                        .map_or(0, |d| d.counter);
                    let v = 2 * me.g() * (1 + n);
                    for (e, _) in one_minion_per_type(c, me.side, |_| true) {
                        c.buff_perm(me.side, e, v, v);
                    }
                }),
                ..E
            },
        ),
        // Timewarped Amalgadon: Divine Shield, Taunt, Windfury, Venomous. Deathrattle: summon
        // two 1/1 Plants.
        (
            "BG37_Giant_900",
            Script {
                deathrattle: Some(|c, me| summon_n(c, me, PLANT, 2, me.golden)),
                ..E
            },
        ),
        // Timewarped Ball of Minions: Activate (3): give a different friendly minion this
        // minion's stats.
        (
            "BG37_Giant_901",
            Script {
                activate: Some((3, TargetSpec::FriendlyOther, |c, me, t| {
                    if let Some((a, h)) = c.minion(me.eid).map(|m| (m.atk, m.hp)) {
                        c.buff(t, a, h);
                    }
                })),
                ..E
            },
        ),
        // Timewarped Tour Group: whenever you play a card, give friendly minions of its Tier
        // or higher +2/+2 (+4/+4).
        (
            "BG37_Giant_902",
            Script {
                on_event: Some(|c, me, e| {
                    let Event::CardPlayed { side, card, .. } = e else {
                        return;
                    };
                    if *side != me.side {
                        return;
                    }
                    let tier = db().get(*card).tier;
                    let v = 2 * me.g();
                    for t in c.friendly_where(me.side, |m| m.tier >= tier) {
                        c.buff(t, v, v);
                    }
                }),
                listens: ev::CARD_PLAYED,
                ..E
            },
        ),
        // Timewarped K'Thir: Activate (0): discard all cards in your hand; give your minions
        // +5/+5 (+10/+10) for each discarded.
        (
            "BG37_Giant_526",
            Script {
                activate: Some((0, TargetSpec::None, |c, me, _| {
                    let n = discardable_hids(c, me.side)
                        .into_iter()
                        .filter(|h| crate::recruit::discard_card(c, me.side, *h).is_some())
                        .count() as i32;
                    let v = 3 * me.g() * n;
                    if v > 0 {
                        for t in c.friendly(me.side) {
                            c.buff(t, v, v);
                        }
                    }
                })),
                ..E
            },
        ),
        // Timewarped Converter: Deathrattle: give your Deity +4/+4 (+8/+8), improved by
        // +1/+1 (+2/+2) for each card you've discarded this game.
        (
            "BG37_Giant_528",
            Script {
                deathrattle: Some(|c, me| {
                    let n = c.player_ref(me.side).map_or(0, |p| p.stats.cards_discarded);
                    let v = me.g() * (3 + n);
                    buff_deity(c, me.side, v, v);
                }),
                shown: Some(|c, sh| {
                    let n = c.player_ref(sh.side).map_or(0, |p| p.stats.cards_discarded);
                    let g = if sh.golden { 2 } else { 1 };
                    vec![g * (3 + n), g * (3 + n)]
                }),
                ..E
            },
        ),
        // Timewarped Voidpriest: after you discard a card, get a copy of it (3 times per
        // turn; `on_discard_item`, counter = this turn's).
        (
            VOIDPRIEST,
            Script {
                start_of_turn: Some(reset_counter),
                ..E
            },
        ),
        // Timewarped Spawn of N'Zoth: Deathrattle: give this minion's maximum stats to your
        // Deity.
        (
            "BG37_Giant_531",
            Script {
                deathrattle: Some(|c, me| {
                    let peak = c
                        .dead_record(me.side, me.eid)
                        .map(|d| d.peak_atk)
                        .or_else(|| c.minion(me.eid).map(|m| m.peak_atk))
                        .unwrap_or(0);
                    buff_deity(c, me.side, peak.max(0).saturating_mul(me.g()), 0);
                }),
                ..E
            },
        ),
        // Timewarped Clunker: Activate (2): Discover 3 Magnetic Mechs.
        (
            "BG37_Giant_533",
            Script {
                activate: Some((2, TargetSpec::None, |c, me, _| {
                    let tier = c.tier(me.side);
                    for _ in 0..3 {
                        c.discover_minion(me.side, me.card, 3, |d| {
                            d.races.intersects(Races::MECH)
                                && d.kw.has(Kw::MAGNETIC)
                                && d.tier <= tier
                        });
                    }
                })),
                ..E
            },
        ),
        // Timewarped Sanctifier: at the end of your turn, cast Sanctify; repeat for each
        // friendly minion with Divine Shield.
        (
            "BG37_Giant_171",
            Script {
                end_of_turn: Some(|c, me| {
                    let n = c
                        .friendly_where(me.side, |m| m.has(Kw::DIVINE_SHIELD))
                        .len();
                    for _ in 0..me.g() * (1 + n as i32) {
                        c.you_cast(me.side, cid(SANCTIFY), 0, 0, 0);
                    }
                }),
                ..E
            },
        ),
        // Timewarped Bubblebot: Start of Combat: give adjacent minions Divine Shield; one that
        // already has it takes 2 more hits to break.
        (
            "BG37_Giant_172",
            Script {
                start_of_combat: Some(|c, me| {
                    let Some((s, i)) = c.locate(me.eid) else {
                        return;
                    };
                    let adj: Vec<EntityId> = [i.wrapping_sub(1), i + 1]
                        .into_iter()
                        .filter_map(|j| c.boards[s].get(j).map(|m| m.eid))
                        .collect();
                    for e in adj {
                        let had = c.minion(e).is_some_and(|m| m.has(Kw::DIVINE_SHIELD));
                        if had {
                            if let Some(m) = c.minion_mut(e) {
                                m.shield_hits = m.shield_hits.saturating_add(2 * me.g() as u8);
                            }
                        } else {
                            c.give_kw(e, Kw::DIVINE_SHIELD);
                        }
                    }
                }),
                ..E
            },
        ),
        // Timewarped Concierge: Tavern spells that give stats cost (1) less
        // (`concierge_discount`).
        (CONCIERGE, E),
        // Timewarped Deliverer: Activate (2): Discover a Golden Tier 4 minion.
        (
            "BG37_Giant_232",
            Script {
                activate: Some((2, TargetSpec::None, |c, me, _| {
                    let options: Vec<Item> = c
                        .minion_options(me.side, 3, |d| d.tier == 4 && d.golden.is_some())
                        .into_iter()
                        .map(|x| {
                            let mut m = c.new_minion(me.side, db().golden_of(x.card()));
                            m.triple_reward = false;
                            Item::Minion(m)
                        })
                        .collect();
                    c.offer_discover(me.side, me.card, options);
                })),
                ..E
            },
        ),
        // Timewarped Looter: the Tavern offers Bounties for minions from Tier 2 or below
        // (`looter_refresh`).
        (
            LOOTER,
            Script {
                on_fill_shop: Some(|c, me| looter_refresh(c, me.side)),
                ..E
            },
        ),
        // Timewarped Eye of Go'rath: Start of Combat: gain the stats of your Deity.
        (
            "BG37_Giant_534",
            Script {
                start_of_combat: Some(|c, me| {
                    let Some((a, h)) = c
                        .player_ref(me.side)
                        .and_then(|p| p.deity.as_ref())
                        .map(|d| (d.atk, d.hp))
                    else {
                        return;
                    };
                    c.buff(me.eid, a * me.g(), h * me.g());
                }),
                ..E
            },
        ),
        // Timewarped Sweet Tooth: Battlecry and Deathrattle: get a Corrupted Coin.
        (
            "BG37_Giant_535",
            Script {
                battlecry: Some(|c, me, _| sweet_tooth(c, me)),
                deathrattle: Some(sweet_tooth),
                ..E
            },
        ),
        // Timewarped Wisdomball: your Refreshes this turn will occasionally be helpful
        // (`wisdomball_helps`; card data = turn + 1).
        (
            WISDOMBALL,
            Script {
                spell: Some(|c, me, _| {
                    let turn = c.g.turn as i32;
                    c.set_card_data(me.side, cid(WISDOMBALL), turn + 1);
                }),
                ..E
            },
        ),
        // Timewarped Mount: Battlecry, Deathrattle and Rally: get a Dragonstorm.
        (
            "BG37_Giant_400",
            Script {
                battlecry: Some(|c, me, _| get_dragonstorm(c, me)),
                deathrattle: Some(get_dragonstorm),
                rally: Some(|c, me, _| get_dragonstorm(c, me)),
                ..E
            },
        ),
        // Timewarped Engineer: Activate (3): trigger all friendly end of turn effects.
        (
            "BG37_Giant_401",
            Script {
                activate: Some((3, TargetSpec::None, |c, me, _| {
                    for e in c.friendly(me.side) {
                        if e != me.eid {
                            c.run_minion_hook(
                                me.side,
                                e,
                                |s| s.end_of_turn,
                                me.g() as u32,
                                "end of turn",
                            );
                        }
                    }
                })),
                ..E
            },
        ),
        // Timewarped Future Fighter: Battlecry minions in the Tavern cost (1) less
        // (`future_fighter_discount`).
        (FUTURE_FIGHTER, E),
        // Timewarped Huhuran: whenever you play a Deathrattle or Rally minion, trigger its
        // Deathrattles and Rallies.
        (
            "BG37_Giant_500",
            Script {
                on_event: Some(|c, me, e| {
                    let Event::Played { side, eid, played } = e else {
                        return;
                    };
                    if *side != me.side || played.source == me.eid {
                        return;
                    }
                    let Some(m) = c.minion(*eid) else {
                        return;
                    };
                    let deathrattle =
                        crate::script::minion_has(m, crate::script::Hook::Deathrattle);
                    let rally = crate::script::minion_has(m, crate::script::Hook::Rally);
                    for _ in 0..me.g() {
                        if deathrattle {
                            c.trigger_deathrattles(me.side, *eid);
                        }
                        if rally {
                            c.trigger_rally(me.side, *eid, 0);
                        }
                    }
                }),
                listens: ev::PLAYED,
                ..E
            },
        ),
        // Timewarped Mosher: Resilient. Activate (1): give another Demon +15 (+30) Health and
        // Resilient.
        (
            "BG37_Giant_502",
            Script {
                activate: Some((
                    1,
                    TargetSpec::FriendlyRaceOther(Races::DEMON),
                    |c, me, t| {
                        c.buff(t, 0, 30 * me.g());
                        c.give_kw(t, Kw::RESILIENT);
                    },
                )),
                ..E
            },
        ),
        // Timewarped Terrorguard: after you cast a Tavern spell, add 2 (4) Fodders to your next
        // Refresh.
        (
            "BG37_Giant_503",
            Script {
                on_event: Some(|c, me, e| {
                    if matches!(e, Event::SpellCast { side, tavern: true, .. } if *side == me.side)
                    {
                        c.add_fodder(me.side, 2 * me.g() as u8, 1);
                    }
                }),
                listens: ev::SPELL_CAST,
                ..E
            },
        ),
        // Timewarped Cage Gnawer: whenever another friendly Beast attacks, cast Goldrinn's
        // Blessing.
        (
            "BG37_Giant_303",
            Script {
                avenge: Some((3, 3, |c, me| {
                    for _ in 0..me.g() {
                        c.you_cast(me.side, cid(GOLDRINNS_BLESSING), 0, 0, 0);
                    }
                })),
                ..E
            },
        ),
        // ------------------------------------------------------------------ shop leftovers
        // Squirky: Activate (0): choose a Tavern spell in your hand that gives stats; it gives
        // an extra +3/+3 (+6/+6) (`squirky_extra`).
        (
            "BG37_862",
            Script {
                activate: Some((0, TargetSpec::Hand, |c, me, t| {
                    let Some(pl) = c.player(me.side) else { return };
                    let Some(h) = pl.hand.iter_mut().find(|h| h.hid == t) else {
                        return;
                    };
                    if let Item::Spell { card, data } = &mut h.item
                        && is_tavern_spell(*card)
                        && gives_stats(*card)
                        && *data % SQUIRKY_TAG == 0
                    {
                        *data += SQUIRKY_TAG * me.g();
                    }
                })),
                ..E
            },
        ),
        // Clunker Junker: Battlecry: choose a friendly Mech; Discover a Mech to Magnetize to
        // it (the chosen Mech is marked in its counter until the pick).
        (
            CLUNKER_JUNKER,
            Script {
                battlecry: Some(|c, me, t| {
                    let Some(m) = c.minion_mut(t) else { return };
                    m.counter = -(me.card.0 as i32);
                    let tier = c.tier(me.side);
                    for _ in 0..me.g() {
                        c.discover_minion(me.side, me.card, 3, |d| {
                            d.races.intersects(Races::MECH)
                                && d.kw.has(Kw::MAGNETIC)
                                && d.tier <= tier
                        });
                    }
                }),
                battlecry_target: TargetSpec::FriendlyRaceOther(Races::MECH),
                ..E
            },
        ),
        // Cunning Chameleon: Activate (2): Discover a Deathrattle minion; copy its Deathrattle
        // until next turn (the pick is attached; `after_discover_372`).
        (
            CHAMELEON,
            Script {
                activate: Some((2, TargetSpec::None, |c, me, _| {
                    if let Some(m) = c.minion_mut(me.eid) {
                        m.counter = 1;
                    }
                    let tier = c.tier(me.side);
                    c.discover_minion(me.side, me.card, 3, |d| {
                        d.mech.has(Mech::DEATHRATTLE) && d.tier <= tier
                    });
                })),
                start_of_turn: Some(|c, me| {
                    // The copied Deathrattle ends: drop the attached pick.
                    let Some(m) = c.minion_mut(me.eid) else {
                        return;
                    };
                    if m.counter > 1 {
                        let card = CardId((m.counter - 1) as u32);
                        if let Some(i) = m.attached.iter().rposition(|x| *x == card) {
                            m.attached.remove(i);
                        }
                    }
                    m.counter = 0;
                }),
                ..E
            },
        ),
    ]
}
