//! 37.2 shop minions (part A): neutral, Aberration, Beast and Demon cards that came back or
//! are new in 37.2. Numbers are the patch notes' (normal) and the card library's (Golden).

use super::*;
use crate::cards::CardKind;
use crate::script::{Hook, minion_has};

pub const GROWING_OOZE: &str = "BG36_305";
const BANANA: &str = "BG28_897";
const GOLDRINNS_BLESSING: &str = "BG37_320";
const STAFF_OF_ENRICHMENT: &str = "BG28_886";
const GEM_DIVINE_SHIELD: &str = "BG20_GEM_DivineShield";
const CUBLING: &str = "BG26_800t";
const CAT: &str = "BG_CFM_315t";
const CAT_G: &str = "TB_BaconUps_093t";
const MONKEY: &str = "BG37_330_Gt";

/// "(N left!)" of a Mission: what remains of `goal`.
fn mission_left(sh: &crate::script::Shown, goal: i32) -> i32 {
    sh.minion.map_or(goal, |m| (goal - m.mission).max(0))
}

/// A random Tavern spell the player could be offered (Tier up to theirs).
pub fn random_tavern_spell(c: &mut Ctx, side: Side, max_tier: u8) -> Option<CardId> {
    let _ = side;
    c.random_spell(|d| d.kind == CardKind::TavernSpell && d.pools.spell && d.tier <= max_tier)
}

/// Give `n` random Bonus Keywords the minion doesn't have yet, until next turn.
pub fn give_random_bonus_keywords_temp(c: &mut Ctx, eid: EntityId, n: i32) {
    for _ in 0..n {
        let have = c.find_any(eid).map(|m| m.kw).unwrap_or(Kw::NONE);
        let missing: Vec<Kw> = BONUS_KWS
            .iter()
            .copied()
            .filter(|k| !have.has(*k))
            .collect();
        let Some(&k) = c.g.rng.pick(&missing) else {
            return;
        };
        c.give_kw_temp(eid, k);
    }
}

/// The hand id of a discardable card (the Activate target), discarded; false if it can't be.
pub fn discard_target(c: &mut Ctx, side: Side, hid: EntityId) -> bool {
    let ok = c
        .player_ref(side)
        .and_then(|p| p.hand.iter().find(|h| h.hid == hid))
        .is_some_and(crate::recruit::discardable);
    ok && crate::recruit::discard_card(c, side, hid).is_some()
}

/// Minion types on the side's board (all-type minions count as every type).
fn controlled_types(c: &Ctx, side: Side) -> Races {
    c.boards[side]
        .iter()
        .filter(|m| m.alive())
        .fold(Races::NONE, |acc, m| acc.union(m.races))
}

fn free_travel_watch(c: &mut Ctx, me: Me) {
    let card = db().normal_of(me.card);
    if let Some(p) = c.player(me.side)
        && !p.effects.iter().any(|x| x.card == card)
    {
        p.effects
            .push(crate::state::PlayerEffect { card, stacks: 1 });
    }
}

fn growing_ooze_discarded(c: &mut Ctx, side: Side) {
    let card = cid(GROWING_OOZE);
    let k = 1 + c.card_data(side, card);
    let (a, h) = (2 * k, k);
    for m in c.friendly(side) {
        c.buff(m, a, h);
    }
    buff_deity(c, side, a, h);
    c.set_card_data(side, card, k);
}

/// Growing Ooze when discarded: "give your minions and Deity +2/+1. Improve future Growing
/// Oozes" (each discard adds +2/+1 to the next ones).
pub fn on_discard_372(c: &mut Ctx, side: Side, card: CardId) {
    if card == cid(GROWING_OOZE) {
        growing_ooze_discarded(c, side);
    }
}

pub fn scripts() -> Vec<(&'static str, Script)> {
    vec![
        // ------------------------------------------------------------------ neutral
        // Patron Gatherer: Mission: fill your warband (7 minions) to give your minions +2/+1
        // (+4/+2) permanently.
        (
            "BG37_400",
            Script {
                on_event: Some(|c, me, e| {
                    if matches!(e, Event::Summoned { side, .. } if *side == me.side)
                        && c.friendly(me.side).len() >= 7
                    {
                        c.mission_progress(me.side, me.eid, 1);
                    }
                }),
                listens: ev::SUMMONED,
                mission: Some((1, |c, me| {
                    for m in c.friendly(me.side) {
                        c.buff_perm(me.side, m, 2 * me.g(), me.g());
                    }
                })),
                ..E
            },
        ),
        // Free Travel Winner: Mission: once this survives combat, get 1 (2) Triple Rewards.
        // Like Timewarped Winner: a death in combat is marked on the warband copy; one on the
        // board at the start of the turn without the mark survived.
        (
            "BG30_103",
            Script {
                on_event: Some(|c, me, e| {
                    if matches!(e, Event::Played { eid, .. } | Event::Summoned { eid, .. }
                        if *eid == me.eid)
                    {
                        free_travel_watch(c, me);
                    }
                }),
                listens: ev::PLAYED | ev::SUMMONED,
                persistent_event: Some(|c, me, e| {
                    if let Event::Died {
                        side, eid, card, ..
                    } = e
                        && *side == me.side
                        && c.combat
                        && db().normal_of(*card) == me.card
                        && let Some(p) = c.owner[me.side]
                        && let Some(m) = c.g.players[p].board.iter_mut().find(|m| m.eid == *eid)
                    {
                        m.counter = 1;
                    }
                }),
                persistent_listens: ev::DIED,
                start_of_turn: Some(|c, me| {
                    free_travel_watch(c, me);
                    let Some(m) = c.minion_mut(me.eid) else {
                        return;
                    };
                    let died = m.counter == 1;
                    m.counter = 0;
                    if !died && c.g.turn > 1 {
                        c.mission_progress(me.side, me.eid, 1);
                    }
                }),
                mission: Some((1, |c, me| {
                    for _ in 0..me.g() {
                        give_triple_reward(c, me.side);
                    }
                })),
                ..E
            },
        ),
        // Obsessive Artisan: Mission: buy 5 cards to Discover 1 (2) Tier 4 minions.
        (
            "BG37_001",
            Script {
                on_event: Some(|c, me, e| {
                    if matches!(e, Event::Bought { side, .. } if *side == me.side) {
                        c.mission_progress(me.side, me.eid, 1);
                    }
                }),
                listens: ev::BOUGHT,
                mission: Some((5, |c, me| {
                    for _ in 0..me.g() {
                        c.discover_minion(me.side, me.card, 3, |d| d.tier == 4);
                    }
                })),
                shown: Some(|_, sh| vec![5, 4, mission_left(sh, 5)]),
                ..E
            },
        ),
        // Reef Explorer: Battlecry: Discover 1 (2) minions of a type you don't control.
        (
            "BG23_016",
            Script {
                battlecry: Some(|c, me, _| {
                    let have = controlled_types(c, me.side);
                    let tier = c.tier(me.side);
                    for _ in 0..me.g() {
                        c.discover_minion(me.side, me.card, 3, |d| {
                            d.tier <= tier
                                && !d.races.is_none()
                                && d.races != Races::ALL
                                && !d.races.intersects(have)
                        });
                    }
                }),
                ..E
            },
        ),
        // Temple Keeper: Activate (0): give another minion 2 (4) random Bonus Keywords until
        // next turn.
        (
            "BG37_312",
            Script {
                activate: Some((0, TargetSpec::FriendlyOther, |c, me, t| {
                    give_random_bonus_keywords_temp(c, t, 2 * me.g());
                })),
                ..E
            },
        ),
        // Hog Watcher: Battlecry: get 1 (2) Blood Gems that also give a Quilboar Divine Shield.
        (
            "BG33_888",
            Script {
                battlecry: Some(|c, me, _| give_n(c, me.side, GEM_DIVINE_SHIELD, me.g() as usize)),
                ..E
            },
        ),
        // Kangor's Apprentice: Deathrattle: summon plain copies of your first 2 (4) Mechs that
        // died this combat.
        (
            "BGS_012",
            Script {
                deathrattle: Some(|c, me| {
                    let n = 2 * me.g() as usize;
                    let mechs: Vec<CardId> = c.cs[me.side]
                        .dead
                        .iter()
                        .filter(|d| {
                            d.eid != me.eid && db().get(d.card).races.intersects(Races::MECH)
                        })
                        .take(n)
                        .map(|d| d.card)
                        .collect();
                    for (i, card) in mechs.into_iter().enumerate() {
                        let m = c.new_minion(me.side, card);
                        c.summon(me.side, me.pos + i, m);
                    }
                }),
                ..E
            },
        ),
        // Eclectic Musician: at the end of your turn, give a friendly minion of each type
        // +4/+3 (+8/+6) and improve this (counter = improvements).
        (
            "BG37_318",
            Script {
                end_of_turn: Some(|c, me| {
                    let n = c.minion(me.eid).map_or(0, |m| m.counter);
                    let v = me.g() * (1 + n);
                    for (eid, _) in one_minion_per_type(c, me.side, |_| true) {
                        c.buff(eid, 4 * v, 3 * v);
                    }
                    c.counter_perm(me.side, me.eid, 1);
                }),
                shown: Some(|_, sh| {
                    let v = sh.g() * (1 + sh.counter());
                    vec![4 * v, 3 * v]
                }),
                flags: flag::IMPROVES,
                ..E
            },
        ),
        // Mantid Queen: Start of Combat: for each of your minion types, gain +5/+5 and a random
        // Bonus Keyword (Golden: twice).
        (
            "BG22_402",
            Script {
                start_of_combat: Some(|c, me| {
                    let n = distinct_type_count(c, me.side) * me.g();
                    for _ in 0..n {
                        c.buff(me.eid, 5, 5);
                        give_random_bonus_keyword(c, me.eid);
                    }
                }),
                ..E
            },
        ),
        // ------------------------------------------------------------------ Aberration
        // Erupting Eyestalk: whenever you summon an Aberration, give this and your Deity +2/+1
        // (+4/+2).
        (
            "BG37_050",
            Script {
                on_event: Some(|c, me, e| {
                    if let Event::Summoned { side, eid } = e
                        && *side == me.side
                        && *eid != me.eid
                        && c.minion(*eid).is_some_and(|m| m.is(Races::ABERRATION))
                    {
                        c.buff(me.eid, 2 * me.g(), me.g());
                        buff_deity(c, me.side, 2 * me.g(), me.g());
                    }
                }),
                listens: ev::SUMMONED,
                ..E
            },
        ),
        // Faceless Necromancer: Activate (0): discard a card to give your 1 (2) left-most
        // Aberrations Reborn until next turn.
        (
            "BG37_512",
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
                    for eid in targets {
                        c.give_kw_temp(eid, Kw::REBORN);
                    }
                })),
                ..E
            },
        ),
        // Sickly Ooze: Rally: get 1 (2) Growing Oozes.
        (
            "BG37_521",
            Script {
                rally: Some(|c, me, _| give_n(c, me.side, GROWING_OOZE, me.g() as usize)),
                ..E
            },
        ),
        // Underrot Infestor: Deathrattle: summon 2 (4) 1/1 Tentacles with this minion's Attack.
        (
            "BG37_051",
            Script {
                deathrattle: Some(|c, me| {
                    let atk = c.deathrattle_stats(me.side, me.eid).map_or(1, |s| s.0);
                    for i in 0..(2 * me.g()) as usize {
                        let mut t = c.new_minion(me.side, cid(TENTACLE));
                        t.set_stats(atk, 1);
                        c.summon(me.side, me.pos + i, t);
                    }
                }),
                ..E
            },
        ),
        // Vindictive Preacher: Avenge (3): give your Deity +7/+7 (+14/+14).
        (
            "BG37_054",
            Script {
                avenge: Some((3, 3, |c, me| buff_deity(c, me.side, 7 * me.g(), 7 * me.g()))),
                ..E
            },
        ),
        // Tainted Tormentor: whenever you summon an Aberration, give it +3 (+6) Attack,
        // improved by each card you've discarded this game.
        (
            "BG37_049",
            Script {
                on_event: Some(|c, me, e| {
                    if let Event::Summoned { side, eid } = e
                        && *side == me.side
                        && *eid != me.eid
                        && c.minion(*eid).is_some_and(|m| m.is(Races::ABERRATION))
                    {
                        let d = c.player_ref(me.side).map_or(0, |p| p.stats.cards_discarded);
                        c.buff(*eid, 3 * me.g() * (1 + d), 0);
                    }
                }),
                listens: ev::SUMMONED,
                shown: Some(|c, sh| {
                    let d = c.player_ref(sh.side).map_or(0, |p| p.stats.cards_discarded);
                    vec![3 * sh.g() * (1 + d)]
                }),
                ..E
            },
        ),
        // Shambling Shadowfiend: Activate (0): discard a card and its neighbors; gain 1 (2) Gold
        // for each discarded.
        (
            "BG37_052",
            Script {
                activate: Some((0, TargetSpec::Hand, |c, me, t| {
                    let Some(p) = c.player_ref(me.side) else {
                        return;
                    };
                    let Some(i) = p.hand.iter().position(|h| h.hid == t) else {
                        return;
                    };
                    let hids: Vec<EntityId> = (i.saturating_sub(1)..=(i + 1).min(p.hand.len() - 1))
                        .map(|j| p.hand[j].hid)
                        .collect();
                    if !discard_target(c, me.side, t) {
                        return;
                    }
                    let mut n = 1;
                    for h in hids.into_iter().filter(|h| *h != t) {
                        if discard_target(c, me.side, h) {
                            n += 1;
                        }
                    }
                    c.gain_gold(me.side, n * me.g());
                })),
                ..E
            },
        ),
        // Ominous Ooze: Battlecry and Deathrattle: get 1 (2) Growing Oozes.
        (
            "BG37_514",
            Script {
                battlecry: Some(|c, me, _| give_n(c, me.side, GROWING_OOZE, me.g() as usize)),
                deathrattle: Some(|c, me| give_n(c, me.side, GROWING_OOZE, me.g() as usize)),
                ..E
            },
        ),
        // Merciless Warden: Avenge (4): deal damage equal to this minion's Attack to the
        // highest-Health enemy minion (Golden: twice).
        (
            "BG37_510",
            Script {
                avenge: Some((4, 4, |c, me| {
                    for _ in 0..me.g() {
                        let Some(atk) = c.minion(me.eid).map(|m| m.atk) else {
                            return;
                        };
                        let foe = 1 - me.side;
                        let target = c.boards[foe]
                            .iter()
                            .filter(|m| m.alive())
                            .max_by_key(|m| m.hp)
                            .map(|m| m.eid);
                        if let Some(t) = target {
                            c.damage(me.eid, t, atk);
                        }
                    }
                })),
                ..E
            },
        ),
        // Growing Ooze (token): its effect is when discarded (`on_discard_372`).
        (GROWING_OOZE, E),
        // ------------------------------------------------------------------ Beast
        // Manasaber: Deathrattle: summon two (four) 0/1 Cublings with Taunt.
        (
            "BG26_800",
            Script {
                deathrattle: Some(|c, me| summon_n(c, me, CUBLING, 2 * me.g() as usize, false)),
                ..E
            },
        ),
        // Alleycat: Battlecry: summon a 1/1 (2/2) Cat.
        (
            "BG_CFM_315",
            Script {
                battlecry: Some(|c, me, _| {
                    let cat = if me.golden { CAT_G } else { CAT };
                    let m = c.new_minion(me.side, cid(cat));
                    let pos = c.pos_right_of(me.eid);
                    c.summon(me.side, pos, m);
                }),
                ..E
            },
        ),
        // Young Mukla: Battlecry: get 2 (4) Tavern Dish Bananas.
        (
            "BG37_325",
            Script {
                battlecry: Some(|c, me, _| give_n(c, me.side, BANANA, 2 * me.g() as usize)),
                ..E
            },
        ),
        // Monstrous Macaw: Rally: trigger your left-most Deathrattle (except this minion's)
        // (Golden: twice).
        (
            "BGS_078",
            Script {
                rally: Some(|c, me, _| {
                    for _ in 0..me.g() {
                        let target = c.boards[me.side]
                            .iter()
                            .find(|m| {
                                m.alive() && m.eid != me.eid && minion_has(m, Hook::Deathrattle)
                            })
                            .map(|m| m.eid);
                        if let Some(t) = target {
                            c.trigger_deathrattles(me.side, t);
                        }
                    }
                }),
                ..E
            },
        ),
        // Great Wolf Cub: Battlecry: get 1 (2) Goldrinn's Blessings.
        (
            "BG37_322",
            Script {
                battlecry: Some(|c, me, _| give_n(c, me.side, GOLDRINNS_BLESSING, me.g() as usize)),
                ..E
            },
        ),
        // Flying Monkey: Deathrattle: get 2 (4) Tavern Dish Bananas.
        (
            "BG37_326",
            Script {
                deathrattle: Some(|c, me| give_n(c, me.side, BANANA, 2 * me.g() as usize)),
                ..E
            },
        ),
        // Great Direwolf: Rally: get 1 (2) Goldrinn's Blessings.
        (
            "BG37_327",
            Script {
                rally: Some(|c, me, _| give_n(c, me.side, GOLDRINNS_BLESSING, me.g() as usize)),
                ..E
            },
        ),
        // U'cha the Mighty: Deathrattle: summon a 2/2 (4/4) Monkey, improved by each Tavern
        // spell you've cast this game.
        (
            "BG37_330",
            Script {
                deathrattle: Some(|c, me| {
                    let n = c
                        .player_ref(me.side)
                        .map_or(0, |p| p.stats.tavern_spells_cast);
                    let v = 2 * me.g() * (1 + n);
                    let mut m = c.new_minion(me.side, cid(MONKEY));
                    m.set_stats(v, v);
                    c.summon(me.side, me.pos, m);
                }),
                shown: Some(|c, sh| {
                    let n = c
                        .player_ref(sh.side)
                        .map_or(0, |p| p.stats.tavern_spells_cast);
                    let v = 2 * sh.g() * (1 + n);
                    vec![v, v]
                }),
                ..E
            },
        ),
        // Ribbiting Magician: Avenge (3): your Tavern spells give an extra +2/+1 (+4/+2) this
        // game.
        (
            "BG37_323",
            Script {
                avenge: Some((3, 3, |c, me| {
                    let g = me.g();
                    c.bump_player_stat(me.side, |s| {
                        s.spell_atk = s.spell_atk.saturating_add(2 * g);
                        s.spell_hp = s.spell_hp.saturating_add(g);
                    });
                })),
                ..E
            },
        ),
        // Loti, Devilsaur Form: Mission: once this deals 40 damage, get 1 (2) random Tier 7
        // minions.
        (
            "BG37_324",
            Script {
                on_event: Some(|c, me, e| {
                    if let Event::Damaged { source, amount, .. } = e
                        && *source == me.eid
                        && *amount > 0
                    {
                        c.mission_progress(me.side, me.eid, *amount);
                    }
                }),
                listens: ev::DAMAGED,
                mission: Some((40, |c, me| {
                    for _ in 0..me.g() {
                        if let Some(x) = c.random_minion(|d| d.pools.tier7) {
                            c.give_card(me.side, x);
                        }
                    }
                })),
                shown: Some(|_, sh| vec![40, 7, mission_left(sh, 40)]),
                ..E
            },
        ),
        // Elder Moonbeast: whenever you cast a spell on this, give your Beasts +3/+3 (+6/+6)
        // this game (wherever they are).
        (
            "BG37_328",
            Script {
                on_event: Some(|c, me, e| {
                    if matches!(e, Event::SpellCast { side, target, .. }
                        if *side == me.side && *target == me.eid)
                    {
                        let v = 3 * me.g();
                        c.bump_player_stat(me.side, |s| {
                            s.beast_atk = s.beast_atk.saturating_add(v);
                            s.beast_hp = s.beast_hp.saturating_add(v);
                        });
                    }
                }),
                listens: ev::SPELL_CAST,
                ..E
            },
        ),
        // ------------------------------------------------------------------ Demon
        // Imp-erial: Mission: once this is attacked 5 times, get 1 (2) random Golden Demons.
        (
            "BG37_008",
            Script {
                on_event: Some(|c, me, e| {
                    if matches!(e, Event::Attacks { defender, .. } if *defender == me.eid) {
                        c.mission_progress(me.side, me.eid, 1);
                    }
                }),
                listens: ev::ATTACKS,
                mission: Some((5, |c, me| {
                    let tier = c.tier(me.side);
                    for _ in 0..me.g() {
                        let pick = c.random_minion(|d| {
                            d.pools.minion && d.tier <= tier && d.races.intersects(Races::DEMON)
                        });
                        if let Some(x) = pick {
                            c.give_card(me.side, db().golden_of(x));
                        }
                    }
                })),
                shown: Some(|_, sh| vec![5, mission_left(sh, 5)]),
                ..E
            },
        ),
        // Shadowdancer: Deathrattle: get 1 (2) Staffs of Enrichment.
        (
            "BG32_891",
            Script {
                deathrattle: Some(|c, me| give_n(c, me.side, STAFF_OF_ENRICHMENT, me.g() as usize)),
                ..E
            },
        ),
        // Pain Promoter: +1/+2 (+2/+4) for each damage your hero has taken this game: an aura
        // in `engine::bonus_of` (`PlayerStats::hero_damage_taken`).
        ("BG37_007", E),
        // Dream Inquisitor: whenever you cast a Tavern spell, deal 1 damage to your hero and give
        // your Demons +1/+1 (Golden: twice).
        (
            "BG32_892",
            Script {
                on_event: Some(|c, me, e| {
                    if matches!(e, Event::SpellCast { side, tavern: true, .. } if *side == me.side)
                    {
                        for _ in 0..me.g() {
                            c.hero_damage(me.side, 1);
                            for m in c.friendly_where(me.side, |m| m.is(Races::DEMON)) {
                                c.buff(m, 1, 1);
                            }
                        }
                    }
                }),
                listens: ev::SPELL_CAST,
                ..E
            },
        ),
        // Void Pup Trainer: Battlecry: give minions in the Tavern from Tier 3 and below +5/+5
        // (+10/+10) this game.
        (
            "BG35_152",
            Script {
                battlecry: Some(|c, me, _| {
                    let v = 5 * me.g();
                    let Some(p) = c.owner[me.side] else { return };
                    let pl = &mut c.g.players[p];
                    pl.stats.tavern_low_atk = pl.stats.tavern_low_atk.saturating_add(v);
                    pl.stats.tavern_low_hp = pl.stats.tavern_low_hp.saturating_add(v);
                    pl.stats.tavern_buffed = true;
                    let held = pl.stats.tavern_trinket_bonus;
                    for s in pl.shop.iter_mut() {
                        if let Item::Minion(m) = &mut s.item
                            && m.tier <= 3
                        {
                            m.add_stats_under_tavern_held(v, v, held);
                        }
                    }
                }),
                ..E
            },
        ),
        // Nonchalant Napper: whenever this is attacked, get 1 (2) random Tavern spells.
        (
            "BG37_006",
            Script {
                on_event: Some(|c, me, e| {
                    if matches!(e, Event::Attacks { defender, .. } if *defender == me.eid) {
                        let tier = c.tier(me.side);
                        for _ in 0..me.g() {
                            if let Some(s) = random_tavern_spell(c, me.side, tier) {
                                c.give_card(me.side, s);
                            }
                        }
                    }
                }),
                listens: ev::ATTACKS,
                ..E
            },
        ),
    ]
}
