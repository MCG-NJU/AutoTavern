//! 37.2 shop minions (part B): Dragon, Elemental, Mech, Murloc, Pirate, Quilboar and Undead
//! cards that came back or are new in 37.2.

use super::new372_a::{give_random_bonus_keywords_temp, random_tavern_spell};
use super::*;
use crate::script::{Hook, minion_has};

const ECHOING_ROAR: &str = "BG28_814";
const DRAGONSTORM: &str = "BG37_311";
const CHROMADRAKES: [&str; 3] = ["BG34_634t", "BG34_635t", "BG34_636t"];
pub const INVOCATIONS: [&str; 4] = ["BG37_891", "BG37_892", "BG37_893", "BG37_890"];
const COMMAND_THE_ELEMENTS: &str = "BG37_894";
const ELEMENTAL_OF_SURPRISE: &str = "BG26_175";
const AUTOMATON: &str = "BG_TTN_401";
const SANCTIFY: &str = "BG33_817";
const BIG_BRANN_PLAY: &str = "BGS_Treasures_030";
const DEEPWATER_CLAN: &str = "BG35_149";
const GEM_TAUNT: &str = "BG20_GEM_Taunt";
const GEM_REBORN: &str = "BG20_GEM_Reborn";
const UNHOLY_RITUAL: &str = "BG37_900";
const TOMB_TURNING: &str = "BG34_888";
const SKELETON: &str = "BG_ICC_026t";

fn mission_left(sh: &crate::script::Shown, goal: i32) -> i32 {
    sh.minion.map_or(goal, |m| (goal - m.mission).max(0))
}

fn buff_race(c: &mut Ctx, side: Side, race: Races, a: i32, h: i32) {
    for m in c.friendly_where(side, |m| m.is(race)) {
        c.buff(m, a, h);
    }
}

fn buff_all(c: &mut Ctx, side: Side, a: i32, h: i32) {
    for m in c.friendly(side) {
        c.buff(m, a, h);
    }
}

/// `n` random pool minions of the player's Tier or lower that pass `f`, to hand.
fn give_random_minions(
    c: &mut Ctx,
    side: Side,
    n: i32,
    f: impl Fn(&crate::cards::CardDef) -> bool,
) {
    let tier = c.tier(side);
    for _ in 0..n {
        if let Some(card) = c.random_minion(|d| d.pools.minion && d.tier <= tier && f(d)) {
            c.give_card(side, card);
        }
    }
}

fn give_magnetic_mechs(c: &mut Ctx, side: Side, n: i32) {
    give_random_minions(c, side, n, |d| {
        d.races.intersects(Races::MECH) && d.kw.has(Kw::MAGNETIC)
    });
}

/// "Reduce the cost of cards in the Tavern by (n)": the slots' prices, `slots` = which ones.
fn discount_tavern(c: &mut Ctx, side: Side, n: i32, slots: Option<Vec<usize>>) {
    let Some(p) = c.owner[side] else { return };
    let len = c.g.players[p].shop.len();
    let which = slots.unwrap_or_else(|| (0..len).collect());
    for i in which {
        let price = c.g.slot_base_price(p, i);
        if let Some(s) = c.g.players[p].shop.get_mut(i) {
            s.price = Some((price - n).max(0));
        }
    }
}

/// The friendly minion with a Bonus Keyword count of `m`.
fn bonus_count(m: &Minion) -> i32 {
    BONUS_KWS.iter().filter(|k| m.kw.has(**k)).count() as i32
}

fn is_friendly_keyword_gain(e: &Event, side: Side) -> bool {
    matches!(e, Event::KeywordGained { side: s, .. } if *s == side)
}

pub fn scripts() -> Vec<(&'static str, Script)> {
    vec![
        // ------------------------------------------------------------------ Dragon
        // Emerald Proto-Whelp: at the end of your turn, gain +1/+1 (+2/+2).
        (
            "BG28_590",
            Script {
                end_of_turn: Some(|c, me| c.buff(me.eid, me.g(), me.g())),
                ..E
            },
        ),
        // Future Fighter: at the end of your turn, reduce the cost of the next 1 (2) Battlecry
        // minions you buy by (1) (`PlayerStats::battlecry_discounts`).
        (
            "BG37_009",
            Script {
                end_of_turn: Some(|c, me| {
                    let n = me.g() as usize;
                    c.bump_player_stat(me.side, |s| {
                        while s.battlecry_discounts.len() < n {
                            s.battlecry_discounts.push(0);
                        }
                        for d in s.battlecry_discounts.iter_mut().take(n) {
                            *d += 1;
                        }
                    });
                }),
                ..E
            },
        ),
        // Reverber Drake: Battlecry: cast Echoing Roar on a friendly minion (Golden: twice).
        (
            "BG31_300",
            Script {
                battlecry: Some(|c, me, t| {
                    if c.minion(t).is_none() {
                        return;
                    }
                    for _ in 0..me.g() {
                        c.you_cast(me.side, cid(ECHOING_ROAR), 0, t, 0);
                    }
                }),
                battlecry_target: TargetSpec::Friendly,
                ..E
            },
        ),
        // Twilight Traverser: at the end of your turn, get 1 (2) random Chromadrakes.
        (
            "BG37_012",
            Script {
                end_of_turn: Some(|c, me| give_random_of(c, me.side, &CHROMADRAKES, me.g())),
                ..E
            },
        ),
        // Timeless Mount: Deathrattle and Rally: get 1 (2) Echoing Roars.
        (
            "BG37_304",
            Script {
                deathrattle: Some(|c, me| give_n(c, me.side, ECHOING_ROAR, me.g() as usize)),
                rally: Some(|c, me, _| give_n(c, me.side, ECHOING_ROAR, me.g() as usize)),
                ..E
            },
        ),
        // Nether Drake: at the end of your turn, give your Dragons +2/+1 (+4/+2) and improve
        // this (counter = improvements).
        (
            "BG24_003",
            Script {
                end_of_turn: Some(|c, me| {
                    let n = c.minion(me.eid).map_or(0, |m| m.counter);
                    let v = me.g() * (1 + n);
                    buff_race(c, me.side, Races::DRAGON, 2 * v, v);
                    c.counter_perm(me.side, me.eid, 1);
                }),
                shown: Some(|_, sh| {
                    let v = sh.g() * (1 + sh.counter());
                    vec![2 * v, v]
                }),
                flags: flag::IMPROVES,
                ..E
            },
        ),
        // Ignition Specialist: at the end of your turn, get 2 (4) random Tavern spells.
        (
            "BG28_595",
            Script {
                end_of_turn: Some(|c, me| {
                    let tier = c.tier(me.side);
                    for _ in 0..2 * me.g() {
                        if let Some(s) = random_tavern_spell(c, me.side, tier) {
                            c.give_card(me.side, s);
                        }
                    }
                }),
                ..E
            },
        ),
        // Efficient Engineer: Activate (1): trigger another friendly minion's end of turn
        // effects (Golden: twice).
        (
            "BG31_301",
            Script {
                activate: Some((1, TargetSpec::FriendlyOther, |c, me, t| {
                    c.run_minion_hook(me.side, t, |s| s.end_of_turn, me.g() as u32, "end of turn");
                })),
                ..E
            },
        ),
        // Fire-forged Evoker: Start of Combat: give your Dragons +2/+2 (+4/+4). Improves
        // permanently after you cast a Tavern spell (counter = improvements).
        (
            "BG32_822",
            Script {
                start_of_combat: Some(|c, me| {
                    let n = c.minion(me.eid).map_or(0, |m| m.counter);
                    let v = 2 * me.g() * (1 + n);
                    buff_race(c, me.side, Races::DRAGON, v, v);
                }),
                on_event: Some(|c, me, e| {
                    if matches!(e, Event::SpellCast { side, tavern: true, .. } if *side == me.side)
                    {
                        c.counter_perm(me.side, me.eid, 1);
                    }
                }),
                listens: ev::SPELL_CAST,
                shown: Some(|_, sh| {
                    let v = 2 * sh.g() * (1 + sh.counter());
                    vec![v, v]
                }),
                flags: flag::IMPROVES,
                ..E
            },
        ),
        // Scaled Sovereign: Activate (2): cast Dragonstorm. After you play a Dragon, refresh
        // this (it can be Activated again this turn).
        (
            "BG37_011",
            Script {
                activate: Some((2, TargetSpec::None, |c, me, _| {
                    c.you_cast(me.side, cid(DRAGONSTORM), 0, 0, 0);
                })),
                on_event: Some(|c, me, e| {
                    if let Event::Played { side, played, .. } = e
                        && *side == me.side
                        && played.races.intersects(Races::DRAGON)
                        && let Some(m) = c.minion_mut(me.eid)
                    {
                        m.activations = 0;
                    }
                }),
                listens: ev::PLAYED,
                ..E
            },
        ),
        // ------------------------------------------------------------------ Elemental
        // Tsunami Surfer: at the end of your turn, get 1 (2) random Elemental Invocations.
        (
            "BG37_015",
            Script {
                end_of_turn: Some(|c, me| give_random_of(c, me.side, &INVOCATIONS, me.g())),
                ..E
            },
        ),
        // Driftaway Djinni: whenever a friendly minion gains a Bonus Keyword, gain +3/+4
        // (Golden: twice).
        (
            "BG37_887",
            Script {
                on_event: Some(|c, me, e| {
                    if is_friendly_keyword_gain(e, me.side) {
                        c.buff(me.eid, 3 * me.g(), 4 * me.g());
                    }
                }),
                listens: ev::KEYWORD_GAINED,
                ..E
            },
        ),
        // Effusive Dancer: Battlecry and Deathrattle: get 1 (2) random Elemental Invocations.
        (
            "BG37_016",
            Script {
                battlecry: Some(|c, me, _| give_random_of(c, me.side, &INVOCATIONS, me.g())),
                deathrattle: Some(|c, me| give_random_of(c, me.side, &INVOCATIONS, me.g())),
                ..E
            },
        ),
        // Crafty Cookfire: Mission: once friendly minions gain Bonus Keywords 8 times, get 1 (2)
        // Elementals of Surprise.
        (
            "BG37_886",
            Script {
                on_event: Some(|c, me, e| {
                    if is_friendly_keyword_gain(e, me.side) {
                        c.mission_progress(me.side, me.eid, 1);
                    }
                }),
                listens: ev::KEYWORD_GAINED,
                mission: Some((8, |c, me| {
                    give_n(c, me.side, ELEMENTAL_OF_SURPRISE, me.g() as usize);
                })),
                shown: Some(|_, sh| vec![8, mission_left(sh, 8)]),
                ..E
            },
        ),
        // Gentle Djinni: Deathrattle: get 1 (2) random Elementals.
        (
            "BGS_121",
            Script {
                deathrattle: Some(|c, me| {
                    let me_card = db().normal_of(me.card);
                    give_random_minions(c, me.side, me.g(), |d| {
                        d.races.intersects(Races::ELEMENTAL) && d.cid != me_card
                    });
                }),
                ..E
            },
        ),
        // Thunder Knight: when you sell this, get 1 (2) Command the Elements.
        (
            "BG37_013",
            Script {
                on_sell: Some(|c, me| give_n(c, me.side, COMMAND_THE_ELEMENTS, me.g() as usize)),
                ..E
            },
        ),
        // Wave Watcher: at the end of your turn, give your Elementals +3/+3 (Golden: twice);
        // repeat for each different Bonus Keyword in your warband.
        (
            "BG37_883",
            Script {
                end_of_turn: Some(|c, me| {
                    let k = me.g() * (1 + distinct_bonus_keywords(c, me.side));
                    for _ in 0..k {
                        buff_race(c, me.side, Races::ELEMENTAL, 4, 3);
                    }
                }),
                ..E
            },
        ),
        // Land Upheaver: Deathrattle: give your Elementals +3/+2 (Golden: twice), improved by
        // each Elemental you played this game.
        (
            "BG37_014",
            Script {
                deathrattle: Some(|c, me| {
                    let n = c
                        .player_ref(me.side)
                        .map_or(0, |p| p.stats.elementals_played);
                    let v = 1 + n;
                    for _ in 0..me.g() {
                        buff_race(c, me.side, Races::ELEMENTAL, 3 * v, 2 * v);
                    }
                }),
                shown: Some(|c, sh| {
                    let n = c
                        .player_ref(sh.side)
                        .map_or(0, |p| p.stats.elementals_played);
                    vec![3 * (1 + n), 2 * (1 + n)]
                }),
                ..E
            },
        ),
        // Desert Duelist: whenever a friendly minion gains a Bonus Keyword, give your minions
        // +6/+6 (Golden: twice).
        (
            "BG37_888",
            Script {
                on_event: Some(|c, me, e| {
                    if is_friendly_keyword_gain(e, me.side) {
                        buff_all(c, me.side, 6 * me.g(), 6 * me.g());
                    }
                }),
                listens: ev::KEYWORD_GAINED,
                ..E
            },
        ),
        // ------------------------------------------------------------------ Mech
        // Ancestral Automaton: +4/+2 (+8/+4) for each other one summoned this game: an aura in
        // `engine::bonus_of`; `Ctx::summon` counts them.
        (AUTOMATON, E),
        // Deflect-o-Bot: whenever you summon a Mech during combat, gain +2 (+4) Attack and
        // Divine Shield.
        (
            "BGS_071",
            Script {
                on_event: Some(|c, me, e| {
                    if let Event::Summoned { side, eid } = e
                        && c.combat
                        && *side == me.side
                        && *eid != me.eid
                        && c.minion(*eid).is_some_and(|m| m.is(Races::MECH))
                    {
                        c.buff(me.eid, 2 * me.g(), 0);
                        c.give_kw(me.eid, Kw::DIVINE_SHIELD);
                    }
                }),
                listens: ev::SUMMONED,
                ..E
            },
        ),
        // Prototype Builder: once you have space each combat, summon an Ancestral Automaton
        // (Golden: a Golden one) with this minion's Bonus Keywords.
        (
            "BG37_018",
            Script {
                start_of_combat: Some(|c, me| {
                    let kw = c.minion(me.eid).map_or(Kw::NONE, |m| {
                        Kw(BONUS_KWS
                            .iter()
                            .filter(|k| m.kw.has(**k))
                            .fold(0, |a, k| a | k.0))
                    });
                    let card = if me.golden {
                        db().golden_of(cid(AUTOMATON))
                    } else {
                        cid(AUTOMATON)
                    };
                    let mut m = c.new_minion(me.side, card);
                    m.give(kw);
                    c.when_space(me.side, crate::engine::SpaceReq::Minion(m));
                }),
                ..E
            },
        ),
        // Bot Launcher: Mission: once 5 friendly minions lose Divine Shield, get 2 (4) random
        // Magnetic Mechs.
        (
            "BG37_180",
            Script {
                on_event: Some(|c, me, e| {
                    if matches!(e, Event::ShieldLost { side, .. } if *side == me.side) {
                        c.mission_progress(me.side, me.eid, 1);
                    }
                }),
                listens: ev::SHIELD_LOST,
                mission: Some((5, |c, me| give_magnetic_mechs(c, me.side, 2 * me.g()))),
                shown: Some(|_, sh| vec![5, mission_left(sh, 5)]),
                ..E
            },
        ),
        // Auto Assembler: Magnetic. Deathrattle: summon an Ancestral Automaton (Golden: a
        // Golden one).
        (
            "BG32_172",
            Script {
                deathrattle: Some(|c, me| {
                    let card = if me.golden {
                        db().golden_of(cid(AUTOMATON))
                    } else {
                        cid(AUTOMATON)
                    };
                    let m = c.new_minion(me.side, card);
                    c.summon(me.side, me.pos, m);
                }),
                ..E
            },
        ),
        // Divine Sparkbot: Deathrattle: get 1 (2) Sanctifies.
        (
            "BG33_809",
            Script {
                deathrattle: Some(|c, me| give_n(c, me.side, SANCTIFY, me.g() as usize)),
                ..E
            },
        ),
        // Hammer Hero: after a friendly minion loses Divine Shield, give your minions +1/+1
        // (+2/+2). After you Magnetize, improve this (counter = improvements).
        (
            "BG37_019",
            Script {
                on_event: Some(|c, me, e| match e {
                    Event::ShieldLost { side, .. } if *side == me.side => {
                        let n = c.minion(me.eid).map_or(0, |m| m.counter);
                        let v = me.g() * (1 + n);
                        buff_all(c, me.side, v, v);
                    }
                    Event::Magnetized { side, .. } if *side == me.side => {
                        c.counter_perm(me.side, me.eid, 1);
                    }
                    _ => {}
                }),
                listens: ev::SHIELD_LOST | ev::MAGNETIZED,
                shown: Some(|_, sh| {
                    let v = sh.g() * (1 + sh.counter());
                    vec![v, v]
                }),
                flags: flag::IMPROVES,
                ..E
            },
        ),
        // Scrap Scraper: Deathrattle: get 1 (2) random Magnetic Mechs.
        (
            "BG26_148",
            Script {
                deathrattle: Some(|c, me| give_magnetic_mechs(c, me.side, me.g())),
                ..E
            },
        ),
        // Junk Jouster: after you Magnetize a minion, give your minions +5/+5 (+10/+10).
        (
            "BG34_175",
            Script {
                on_event: Some(|c, me, e| {
                    if matches!(e, Event::Magnetized { side, .. } if *side == me.side) {
                        buff_all(c, me.side, 5 * me.g(), 5 * me.g());
                    }
                }),
                listens: ev::MAGNETIZED,
                ..E
            },
        ),
        // Defense Mechanism: Taunt. Whenever this is attacked, give 1 (2) different friendly
        // minions Divine Shield.
        (
            "BG37_182",
            Script {
                on_event: Some(|c, me, e| {
                    if !matches!(e, Event::Attacks { defender, .. } if *defender == me.eid) {
                        return;
                    }
                    let mut pool =
                        c.friendly_where(me.side, |m| m.eid != me.eid && !m.has(Kw::DIVINE_SHIELD));
                    c.g.rng.shuffle(&mut pool);
                    for t in pool.into_iter().take(me.g() as usize) {
                        c.give_kw(t, Kw::DIVINE_SHIELD);
                    }
                }),
                listens: ev::ATTACKS,
                ..E
            },
        ),
        // Surging Sanctifier: after you cast a spell on this, cast Sanctify (Golden: twice).
        (
            "BG37_173",
            Script {
                on_event: Some(|c, me, e| {
                    if let Event::SpellCast {
                        side, target, card, ..
                    } = e
                        && *side == me.side
                        && *target == me.eid
                        && *card != cid(SANCTIFY)
                    {
                        for _ in 0..me.g() {
                            c.you_cast(me.side, cid(SANCTIFY), 0, 0, 0);
                        }
                    }
                }),
                listens: ev::SPELL_CAST,
                ..E
            },
        ),
        // Light Generator: after a friendly minion loses Divine Shield, your Tavern spells give
        // an extra +2 (+4) Attack this game.
        (
            "BG37_178",
            Script {
                on_event: Some(|c, me, e| {
                    if matches!(e, Event::ShieldLost { side, .. } if *side == me.side) {
                        let g = me.g();
                        c.bump_player_stat(me.side, |s| {
                            s.spell_atk = s.spell_atk.saturating_add(2 * g)
                        });
                    }
                }),
                listens: ev::SHIELD_LOST,
                ..E
            },
        ),
        // ------------------------------------------------------------------ Murloc
        // Greymist Infiltrator: Mission: once this deals 15 damage, get 1 (2) Big Brann Plays.
        (
            "BG37_863",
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
                mission: Some((15, |c, me| {
                    give_n(c, me.side, BIG_BRANN_PLAY, me.g() as usize)
                })),
                shown: Some(|_, sh| vec![15, mission_left(sh, 15)]),
                ..E
            },
        ),
        // Apprentice of Sefin: at the end of your turn, gain +2/+2 and a random Bonus Keyword
        // (Golden: +4/+4 and two).
        (
            "BG32_332",
            Script {
                end_of_turn: Some(|c, me| {
                    c.buff(me.eid, 2 * me.g(), 2 * me.g());
                    for _ in 0..me.g() {
                        give_random_bonus_keyword(c, me.eid);
                    }
                }),
                ..E
            },
        ),
        // Deepwater Chieftain: Battlecry and Deathrattle: get 1 (2) Deepwater Clans.
        (
            "BG35_143",
            Script {
                battlecry: Some(|c, me, _| give_n(c, me.side, DEEPWATER_CLAN, me.g() as usize)),
                deathrattle: Some(|c, me| give_n(c, me.side, DEEPWATER_CLAN, me.g() as usize)),
                ..E
            },
        ),
        // Ambitious Recruit: Battlecry: give a (random) minion in your hand +6/+6 (+12/+12),
        // improved by the Tavern spells you've cast this turn.
        (
            "BG37_864",
            Script {
                battlecry: Some(|c, me, _| {
                    let n = c
                        .player_ref(me.side)
                        .map_or(0, |p| p.stats.tavern_spells_cast_turn);
                    let v = 6 * me.g() * (1 + n);
                    let hids: Vec<EntityId> = c
                        .player_ref(me.side)
                        .map(|p| {
                            p.hand
                                .iter()
                                .filter(|h| h.item.as_minion().is_some())
                                .map(|h| h.hid)
                                .collect()
                        })
                        .unwrap_or_default();
                    if let Some(&t) = c.g.rng.pick(&hids) {
                        c.buff(t, v, v);
                    }
                }),
                shown: Some(|c, sh| {
                    let n = c
                        .player_ref(sh.side)
                        .map_or(0, |p| p.stats.tavern_spells_cast_turn);
                    let v = 6 * sh.g() * (1 + n);
                    vec![v, v]
                }),
                ..E
            },
        ),
        // Gorloc Gardener: after you play 3 minions, get 1 (2) random Tier 3 Tavern spells
        // (counter = minions played toward the next).
        (
            "BG37_022",
            Script {
                on_event: Some(|c, me, e| {
                    let Event::Played { side, played, .. } = e else {
                        return;
                    };
                    if *side != me.side || played.source == me.eid {
                        return;
                    }
                    let Some(m) = c.minion_mut(me.eid) else {
                        return;
                    };
                    m.counter += 1;
                    if m.counter < 3 {
                        return;
                    }
                    m.counter = 0;
                    for _ in 0..me.g() {
                        let s = c.random_spell(|d| {
                            d.kind == crate::cards::CardKind::TavernSpell
                                && d.pools.spell
                                && d.tier == 3
                        });
                        if let Some(s) = s {
                            c.give_card(me.side, s);
                        }
                    }
                }),
                listens: ev::PLAYED,
                shown: Some(|_, sh| vec![3, 3, 3 - sh.counter()]),
                ..E
            },
        ),
        // Bloodfin Scholar: at the end of your turn, cast a copy of the left-most Tavern spell
        // in your hand (on this if it takes a target) (Golden: twice).
        (
            "BG37_023",
            Script {
                end_of_turn: Some(|c, me| {
                    let spell = c.player_ref(me.side).and_then(|p| {
                        p.hand.iter().find_map(|h| match h.item {
                            Item::Spell { card, data } if is_tavern_spell(card) => {
                                Some((card, data))
                            }
                            _ => None,
                        })
                    });
                    let Some((card, data)) = spell else {
                        return;
                    };
                    let targeted = script(card).is_some_and(|s| s.spell_target != TargetSpec::None);
                    let target = if targeted { me.eid } else { 0 };
                    for _ in 0..me.g() {
                        c.you_cast(me.side, card, data, target, 0);
                    }
                }),
                ..E
            },
        ),
        // Primitive Painter: after you play a card from Tier 3 or below, give your Murlocs
        // +4/+4 (+8/+8).
        (
            "BG33_893",
            Script {
                on_event: Some(|c, me, e| {
                    if let Event::CardPlayed { side, card, eid } = e
                        && *side == me.side
                        && *eid != me.eid
                        && (1..=3).contains(&db().get(*card).tier)
                    {
                        buff_race(c, me.side, Races::MURLOC, 4 * me.g(), 4 * me.g());
                    }
                }),
                listens: ev::CARD_PLAYED,
                ..E
            },
        ),
        // ------------------------------------------------------------------ Pirate
        // Cut-rate Crewman: Taunt. This costs (2) (`Game::slot_base_price`).
        ("BG37_238", E),
        // Hostile Haggler: at the start of your turn, reduce the cost of two random cards in
        // the Tavern by (1) ((2)).
        (
            "BG37_031",
            Script {
                start_of_turn: Some(|c, me| {
                    let Some(p) = c.owner[me.side] else { return };
                    let mut slots: Vec<usize> = (0..c.g.players[p].shop.len()).collect();
                    c.g.rng.shuffle(&mut slots);
                    slots.truncate(2);
                    discount_tavern(c, me.side, me.g(), Some(slots));
                }),
                ..E
            },
        ),
        // Ambitious Cannoneer: Mission: end your turn with this at 6 Attack or higher to
        // increase your maximum Gold by 1 (2).
        (
            "BG37_314",
            Script {
                end_of_turn: Some(|c, me| {
                    if c.minion(me.eid).is_some_and(|m| m.atk >= 6) {
                        c.mission_progress(me.side, me.eid, 1);
                    }
                }),
                mission: Some((1, |c, me| c.add_max_gold(me.side, me.g()))),
                ..E
            },
        ),
        // Peggy Sturdybone: whenever a card is added to your hand, give another friendly
        // Pirate +2/+2 (Golden: twice).
        (
            "BG25_032",
            Script {
                on_event: Some(|c, me, e| {
                    if !matches!(e, Event::CardAdded { side, .. } if *side == me.side) {
                        return;
                    }
                    for _ in 0..me.g() {
                        if let Some(t) = c.random_friendly_other(me, |m| m.is(Races::PIRATE)) {
                            c.buff(t, 2, 2);
                        }
                    }
                }),
                listens: ev::CARD_ADDED,
                ..E
            },
        ),
        // Ruthless Pursuer: when you sell this, Refresh the Tavern with two (four) extra
        // Bounties that cost (1).
        (
            "BG37_232",
            Script {
                on_sell: Some(|c, me| {
                    c.refresh_shop(me.side);
                    let Some(p) = c.owner[me.side] else { return };
                    for _ in 0..2 * me.g() {
                        let Some(&b) = c.g.rng.pick(&BOUNTIES) else {
                            return;
                        };
                        let sid = c.g.alloc_eid();
                        let mut slot = crate::state::ShopSlot::new(sid, Item::spell(cid(b)));
                        slot.price = Some(1);
                        c.g.players[p].shop.push(slot);
                    }
                }),
                ..E
            },
        ),
        // Crooked Banker: Activate (1): reduce the cost of cards in the Tavern by (1) ((2)).
        (
            "BG37_231",
            Script {
                activate: Some((1, TargetSpec::None, |c, me, _| {
                    discount_tavern(c, me.side, me.g(), None);
                })),
                ..E
            },
        ),
        // Freedom Fighter: whenever you buy a card that costs (2) or less, give your Pirates
        // +5/+5 (Golden: twice).
        (
            "BG37_033",
            Script {
                on_event: Some(|c, me, e| {
                    if matches!(e, Event::Bought { side, price, .. } if *side == me.side && *price <= 2)
                    {
                        for _ in 0..me.g() {
                            buff_race(c, me.side, Races::PIRATE, 5, 5);
                        }
                    }
                }),
                listens: ev::BOUGHT,
                ..E
            },
        ),
        // Wizened Captain: whenever you cast a Tavern spell, give your Pirates +3/+2 (Golden:
        // twice).
        (
            "BG33_826",
            Script {
                on_event: Some(|c, me, e| {
                    if matches!(e, Event::SpellCast { side, tavern: true, .. } if *side == me.side)
                    {
                        buff_race(c, me.side, Races::PIRATE, 3 * me.g(), 2 * me.g());
                    }
                }),
                listens: ev::SPELL_CAST,
                ..E
            },
        ),
        // ------------------------------------------------------------------ Quilboar
        // Moon-Bacon Jazzer: Battlecry: your Blood Gems give an extra +1 (+2) Health this game.
        (
            "BG26_159",
            Script {
                battlecry: Some(|c, me, _| gem_bonus(c, me.side, 0, me.g())),
                ..E
            },
        ),
        // Bristleback Bully: Taunt. Deathrattle: get 1 (2) Blood Gems that also give a Quilboar
        // Taunt.
        (
            "BG35_432",
            Script {
                deathrattle: Some(|c, me| give_n(c, me.side, GEM_TAUNT, me.g() as usize)),
                ..E
            },
        ),
        // Prickly Piper: Deathrattle: your Blood Gems give an extra +1 (+2) Attack this game.
        (
            "BG26_160",
            Script {
                deathrattle: Some(|c, me| gem_bonus(c, me.side, me.g(), 0)),
                ..E
            },
        ),
        // Tenacious Thorn-witch: Mission: once 8 spells are cast on this, your Blood Gems give
        // an extra +2/+2 (+4/+4) this game.
        (
            "BG37_037",
            Script {
                on_event: Some(|c, me, e| {
                    if matches!(e, Event::SpellCast { side, target, .. }
                        if *side == me.side && *target == me.eid)
                    {
                        c.mission_progress(me.side, me.eid, 1);
                    }
                }),
                listens: ev::SPELL_CAST,
                mission: Some((8, |c, me| gem_bonus(c, me.side, 2 * me.g(), 2 * me.g()))),
                shown: Some(|_, sh| vec![8, 2 * sh.g(), 2 * sh.g(), mission_left(sh, 8)]),
                ..E
            },
        ),
        // Redtusk Thornraiser: at the end of your turn, get 1 (2) Blood Gems that also give a
        // Quilboar Reborn.
        (
            "BG35_433",
            Script {
                end_of_turn: Some(|c, me| give_n(c, me.side, GEM_REBORN, me.g() as usize)),
                ..E
            },
        ),
        // Brutal Bristlethorn: after you spend 5 Gold, gain a random Bonus Keyword (Golden:
        // two) until next turn (counter = Gold spent toward the next).
        (
            "BG37_038",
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
                    m.counter += *amount;
                    let mut times = 0;
                    while m.counter >= 5 {
                        m.counter -= 5;
                        times += 1;
                    }
                    for _ in 0..times {
                        give_random_bonus_keywords_temp(c, me.eid, me.g());
                    }
                }),
                listens: ev::GOLD_SPENT,
                shown: Some(|_, sh| vec![5, 5 - sh.counter()]),
                ..E
            },
        ),
        // Three Lil' Quilboar: Deathrattle: this plays 3 (6) Blood Gems on all your Quilboar.
        (
            "BG26_867",
            Script {
                deathrattle: Some(|c, me| {
                    for t in c.friendly_where(me.side, |m| m.is(Races::QUILBOAR)) {
                        gems_on(c, me.side, t, 3 * me.g());
                    }
                }),
                ..E
            },
        ),
        // Voidtouched Geopriestess: whenever a friendly minion gains a Bonus Keyword, this plays
        // 2 (4) Blood Gems on all your minions.
        (
            "BG37_034",
            Script {
                on_event: Some(|c, me, e| {
                    if is_friendly_keyword_gain(e, me.side) {
                        for t in c.friendly_where(me.side, |m| m.eid != me.eid) {
                            gems_on(c, me.side, t, 2 * me.g());
                        }
                    }
                }),
                listens: ev::KEYWORD_GAINED,
                ..E
            },
        ),
        // Dauntless Adventurer: Activate (1) plays 2 (4) Blood Gems on another minion,
        // improved by each different Bonus Keyword in your warband.
        (
            "BG37_035",
            Script {
                activate: Some((1, TargetSpec::AnyOther, |c, me, t| {
                    if c.find_any(t).is_none() {
                        return;
                    }
                    let n = 2 * me.g() * (1 + distinct_bonus_keywords(c, me.side));
                    gems_on(c, me.side, t, n);
                })),
                shown: Some(|c, sh| {
                    vec![1, 2 * sh.g() * (1 + distinct_bonus_keywords(c, sh.side))]
                }),
                ..E
            },
        ),
        // Bloodsnout Warlord: whenever a friendly Rally minion attacks, this plays 3 (6) Blood
        // Gems on all your minions.
        (
            "BG33_884",
            Script {
                on_event: Some(|c, me, e| {
                    if let Event::Attacks { side, attacker, .. } = e
                        && *side == me.side
                        && c.minion(*attacker)
                            .is_some_and(|m| minion_has(m, Hook::Rally))
                    {
                        for t in c.friendly(me.side) {
                            gems_on(c, me.side, t, 3 * me.g());
                        }
                    }
                }),
                listens: ev::ATTACKS,
                ..E
            },
        ),
        // Earthsong Shaman: Windfury. At the end of your turn, this plays a Blood Gem (Golden:
        // 2) on your other minions; repeat for each Bonus Keyword this has.
        (
            "BG35_431",
            Script {
                end_of_turn: Some(|c, me| {
                    let k = c.minion(me.eid).map_or(0, bonus_count);
                    let n = me.g() * (1 + k);
                    for t in c.friendly_where(me.side, |m| m.eid != me.eid) {
                        gems_on(c, me.side, t, n);
                    }
                }),
                ..E
            },
        ),
        // ------------------------------------------------------------------ Undead
        // Patrolling Gargoyle: Battlecry: get 1 (2) Unholy Rituals.
        (
            "BG37_041",
            Script {
                battlecry: Some(|c, me, _| give_n(c, me.side, UNHOLY_RITUAL, me.g() as usize)),
                ..E
            },
        ),
        // Crypt Crawler: Mission: once 15 friendly minions die, your Undead have +10 (+20)
        // Attack this game, wherever they are.
        (
            "BG37_042",
            Script {
                on_event: Some(|c, me, e| {
                    if matches!(e, Event::Died { side, eid, .. } if *side == me.side && *eid != me.eid)
                    {
                        c.mission_progress(me.side, me.eid, 1);
                    }
                }),
                listens: ev::DIED,
                mission: Some((15, |c, me| {
                    let v = 10 * me.g();
                    c.bump_player_stat(me.side, |s| s.undead_atk = s.undead_atk.saturating_add(v));
                })),
                shown: Some(|_, sh| vec![15, 10 * sh.g(), mission_left(sh, 15)]),
                ..E
            },
        ),
        // Graveyard Skulker: Activate (0): destroy another friendly Undead to gain 2 (4) Gold.
        (
            "BG37_870",
            Script {
                activate: Some((
                    0,
                    TargetSpec::FriendlyRaceOther(Races::UNDEAD),
                    |c, me, t| {
                        if !c
                            .minion(t)
                            .is_some_and(|m| m.alive() && m.is(Races::UNDEAD))
                        {
                            return;
                        }
                        c.destroy(t);
                        c.resolve_deaths();
                        c.gain_gold(me.side, 2 * me.g());
                    },
                )),
                ..E
            },
        ),
        // Saronite Colossus: whenever you would summon an excess minion, give your
        // highest-Health minion +12/+12 (+24/+24).
        (
            "BG37_039",
            Script {
                on_event: Some(|c, me, e| {
                    if !matches!(e, Event::SummonFailed { side, .. } if *side == me.side) {
                        return;
                    }
                    let t = c.boards[me.side]
                        .iter()
                        .filter(|m| m.alive())
                        .max_by_key(|m| m.hp)
                        .map(|m| m.eid);
                    if let Some(t) = t {
                        c.buff(t, 12 * me.g(), 12 * me.g());
                    }
                }),
                listens: ev::SUMMON_FAILED,
                ..E
            },
        ),
        // Scaretaker: Activate (1): cast Unholy Ritual on another Undead (Golden: twice).
        (
            "BG37_871",
            Script {
                activate: Some((
                    1,
                    TargetSpec::FriendlyRaceOther(Races::UNDEAD),
                    |c, me, t| {
                        for _ in 0..me.g() {
                            c.you_cast(me.side, cid(UNHOLY_RITUAL), 0, t, 0);
                        }
                    },
                )),
                ..E
            },
        ),
        // Ossifier: whenever you cast a spell on this, summon 1 (2) 1/1 Skeletons; 3 times per
        // turn (counter = this turn's, reset at the start of the turn).
        (
            "BG37_110",
            Script {
                on_event: Some(|c, me, e| {
                    if !matches!(e, Event::SpellCast { side, target, .. }
                        if *side == me.side && *target == me.eid)
                    {
                        return;
                    }
                    let Some(m) = c.minion_mut(me.eid) else {
                        return;
                    };
                    if m.counter >= 3 {
                        return;
                    }
                    m.counter += 1;
                    let pos = c.pos_right_of(me.eid);
                    c.summon_card(me.side, pos, cid(SKELETON), me.g() as usize);
                }),
                listens: ev::SPELL_CAST,
                start_of_turn: Some(|c, me| {
                    if let Some(m) = c.minion_mut(me.eid) {
                        m.counter = 0;
                    }
                }),
                ..E
            },
        ),
        // Thundering Abomination: whenever you summon an Undead, gain +3/+3 (+6/+6) permanently
        // (+9/+9 (+18/+18) if it doesn't fit).
        (
            "BG30_124",
            Script {
                on_event: Some(|c, me, e| match e {
                    Event::Summoned { side, eid }
                        if *side == me.side
                            && *eid != me.eid
                            && c.minion(*eid).is_some_and(|m| m.is(Races::UNDEAD)) =>
                    {
                        c.buff_perm(me.side, me.eid, 3 * me.g(), 3 * me.g());
                    }
                    Event::SummonFailed { side, races, .. }
                        if *side == me.side && races.intersects(Races::UNDEAD) =>
                    {
                        c.buff_perm(me.side, me.eid, 9 * me.g(), 9 * me.g());
                    }
                    _ => {}
                }),
                listens: ev::SUMMONED | ev::SUMMON_FAILED,
                ..E
            },
        ),
        // Wintergrasp Ghoul: Deathrattle: get 1 (2) Tomb Turnings.
        (
            "BG34_694",
            Script {
                deathrattle: Some(|c, me| give_n(c, me.side, TOMB_TURNING, me.g() as usize)),
                ..E
            },
        ),
        // Shackled Shade: whenever a friendly Deathrattle minion dies, your Undead have +3 (+6)
        // Attack this game (wherever they are).
        (
            "BG37_876",
            Script {
                on_event: Some(|c, me, e| {
                    let Event::Died {
                        side, eid, card, ..
                    } = e
                    else {
                        return;
                    };
                    if *side != me.side || *eid == me.eid {
                        return;
                    }
                    let had = c.dead_record(*side, *eid).map_or_else(
                        || db().get(*card).mech.has(Mech::DEATHRATTLE),
                        |d| d.had_deathrattle,
                    );
                    if had {
                        let v = 3 * me.g();
                        c.bump_player_stat(me.side, |s| {
                            s.undead_atk = s.undead_atk.saturating_add(v)
                        });
                    }
                }),
                listens: ev::DIED,
                ..E
            },
        ),
        // Catacomb Crasher: whenever you would summon an excess minion, give your minions
        // +3/+2 (+6/+4) permanently.
        (
            "BG30_129",
            Script {
                on_event: Some(|c, me, e| {
                    if matches!(e, Event::SummonFailed { side, .. } if *side == me.side) {
                        for t in c.friendly(me.side) {
                            c.buff_perm(me.side, t, 3 * me.g(), 2 * me.g());
                        }
                    }
                }),
                listens: ev::SUMMON_FAILED,
                ..E
            },
        ),
    ]
}
