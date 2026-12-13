use super::*;
use crate::cards::CardKind;

pub fn transform_scrolls(c: &mut Ctx, side: Side) {
    let Some(p) = c.owner[side] else { return };
    let slots: Vec<_> = c.g.players[p]
        .hand
        .iter()
        .filter(|h| {
            h.locked == 0 && (h.timewarp_scroll || h.item.card() == cid("BG34_Treasure_610"))
        })
        .map(|h| h.hid)
        .collect();
    for hid in slots {
        let Some(card) = timewarp::discover_cards(c, side, false, 2, 1, false)
            .first()
            .copied()
        else {
            continue;
        };
        let item = if db().get(card).kind == CardKind::Minion {
            Item::Minion(c.new_minion(side, card))
        } else {
            Item::spell(card)
        };
        let h = c.g.players[p]
            .hand
            .iter_mut()
            .find(|h| h.hid == hid)
            .unwrap();
        h.item = item;
        h.timewarp_scroll = true;
    }
}

fn previous_warband(c: &mut Ctx, me: Me, _: EntityId) {
    let mut candidates = c.player_ref(me.side).unwrap().previous_warband.clone();
    c.g.rng.shuffle(&mut candidates);
    let mut options = Vec::new();
    for (card, atk, hp, keywords) in candidates {
        if options.iter().any(|m: &Item| m.card() == card) {
            continue;
        }
        let mut m = c.new_minion(me.side, card);
        if me.card == cid("BG34_Treasure_902") {
            m.set_stats(atk, hp);
            for k in Kw::BONUS {
                if keywords.has(k) {
                    m.kw.set(k)
                }
            }
        } else {
            m.set_stats(20, 20);
        }
        options.push(Item::Minion(m));
        if options.len() == 3 {
            break;
        }
    }
    c.offer_discover(me.side, me.card, options);
}

fn transform_tavern(c: &mut Ctx, me: Me, target: EntityId) {
    let Some(races) = c.find_any(target).map(|m| m.races) else {
        return;
    };
    let slots: Vec<_> = c
        .player_ref(me.side)
        .unwrap()
        .shop
        .iter()
        .filter_map(|s| s.item.as_minion().map(|m| (s.sid, db().get(m.card).tier)))
        .collect();
    for (sid, tier) in slots {
        if let Some(card) = c.random_minion(|d| d.tier == tier && d.races.intersects(races)) {
            super::trinkets_p8::transform_any(c, me.side, sid, card);
        }
    }
}

pub fn scripts() -> Vec<(&'static str, Script)> {
    let summoning = Script {
        spell: Some(transform_tavern),
        spell_target: TargetSpec::FriendlyOrTavern,
        ..E
    };
    let thief = Script {
        spell: Some(previous_warband),
        ..E
    };
    vec![
        (
            "BGFYM_009",
            Script {
                deathrattle: Some(|c, me| {
                    if c.cs[me.side].deity_eid == me.eid {
                        c.cs[me.side].deity_awakened = false;
                        c.cs[me.side].aberration_deaths = 0;
                    }
                }),
                ..E
            },
        ),
        ("BG34_Giant_324", E), // Native Spellcraft gives the linked spell.
        ("BG34_Giant_324t", summoning),
        ("BG34_Giant_324_Gt", summoning),
        (
            "BG34_Giant_362",
            Script {
                deathrattle: Some(|c, me| {
                    for _ in 0..2 * me.g() {
                        c.cast_spell(me.side, cid("BG37_320"), 0, 0, 0)
                    }
                }),
                ..E
            },
        ),
        (
            "BG34_Giant_585",
            Script {
                rally: Some(|c, me, _| {
                    for _ in 0..me.g() {
                        if let Some(id) = c.random_minion(|d| d.races.intersects(Races::DRAGON)) {
                            c.give_card(me.side, id);
                        }
                    }
                }),
                ..E
            },
        ),
        ("BG34_Treasure_610", E), // Transform attached to the hand slot at start of turn.
        ("BG34_Treasure_902", thief),
        ("BG34_Treasure_966", thief),
    ]
}
