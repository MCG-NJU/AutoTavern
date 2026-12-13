//! 37.2.2 (260263), solo Battlegrounds. Exercise normal actions and combat events.
mod common;
use common::*;
use taverngym::content::timewarp;
use taverngym::state::ShopSlot;
use taverngym::types::Mech;

const GOLEM: &str = "BG29_864t";
const CAT: &str = "BG_CFM_315t";

#[test]
fn a_mention_of_a_keyword_is_not_a_granted_ability() {
    let mut g = game(81);
    for (id, kw) in [
        ("BG37_019", Kw::DIVINE_SHIELD),
        ("BG37_178", Kw::DIVINE_SHIELD),
        ("BG37_182", Kw::DIVINE_SHIELD),
        ("BG37_180", Kw::MAGNETIC),
        ("BG37_170", Kw::MAGNETIC),
        ("BG37_Giant_170", Kw::MAGNETIC),
        ("BG37_Giant_816", Kw::TAUNT),
        ("BG37_Giant_811", Kw::RESILIENT),
        ("BG34_Giant_110", Kw::DIVINE_SHIELD),
    ] {
        for card in [cid(id), db().golden_of(cid(id))] {
            let m = g.with_recruit(0, |c| c.new_minion(0, card));
            assert!(!m.has(kw), "spurious keyword on {id}");
        }
    }
    for id in ["BG37_173", "BG37_176", "BG37_176_G", "BG37_180"] {
        assert!(minion(&mut g, 0, id).has(Kw::DIVINE_SHIELD), "{id}");
    }
    for (id, flag) in [
        ("BG37_Giant_500", Mech::RALLY),
        ("BG37_Giant_823", Mech::DEATHRATTLE),
        ("BG37_876", Mech::DEATHRATTLE),
        ("BG37_Giant_402", Mech::BATTLECRY),
        ("BG37_035", Mech::BATTLECRY),
    ] {
        assert!(!db().get(cid(id)).mech.has(flag), "{id}");
    }
}

#[test]
fn damage_mission_counts_source_not_victim_and_only_once() {
    for (id, copies) in [("BG37_863", 1), ("BG37_863_G", 2)] {
        let mut g = game(82);
        set_board(&mut g, 0, &[id]);
        set_board(&mut g, 1, &[GOLEM]);
        let mut c = combat_ctx(&mut g);
        let (spy, victim) = (c.boards[0][0].eid, c.boards[1][0].eid);
        c.boards[0][0].set_stats(5, 100);
        c.boards[1][0].set_stats(5, 100);
        c.damage(victim, spy, 18);
        c.damage(spy, victim, 14);
        assert!(c.g.players[0].hand.is_empty());
        c.damage(spy, victim, 1);
        c.damage(spy, victim, 18);
        assert_eq!(c.g.players[0].hand.len(), copies);
        assert!(
            c.g.players[0]
                .hand
                .iter()
                .all(|h| h.item.card() == cid("BGS_Treasures_030"))
        );
    }
}

#[test]
fn humming_bird_covers_other_types_and_future_summons_only_this_combat() {
    for (id, extra) in [("BG26_805", 1), ("BG26_805_G", 2)] {
        let mut g = game(83);
        set_board(&mut g, 0, &[id, GOLEM]);
        {
            let mut c = combat_ctx(&mut g);
            c.run_board_hook(0, |s| s.start_of_combat, 1, "start");
            assert_eq!((c.boards[0][1].atk, c.boards[0][1].hp), (5 + extra, 5));
            c.destroy(c.boards[0][0].eid);
            c.resolve_deaths();
            let later = c.new_minion(0, cid(GOLEM));
            let e = c.summon(0, 1, later).unwrap();
            assert_eq!(
                (c.minion(e).unwrap().atk, c.minion(e).unwrap().hp),
                (5 + extra, 5)
            );
        }
        assert_eq!(stats(&g, 0)[1], (5, 5));
    }
}

#[test]
fn adventurer_costs_one_targets_only_others_and_is_not_a_battlecry() {
    for (id, count) in [("BG37_035", 2), ("BG37_035_G", 4)] {
        let mut g = game(84);
        set_board(&mut g, 0, &[GOLEM]);
        give(&mut g, 0, id);
        play_last(&mut g, 0);
        assert!(g.players[0].pending.is_empty());
        assert_eq!(stats(&g, 0)[0], (5, 5));
        g.players[0].gold = 1;
        g.apply(0, Action::Activate(1)).unwrap();
        let Some(Pending::Target { options, .. }) = g.players[0].pending.last() else {
            panic!("target")
        };
        assert!(!options.contains(&g.players[0].board[1].eid));
        let i = options
            .iter()
            .position(|id| *id == g.players[0].board[0].eid)
            .unwrap();
        g.apply(0, Action::Choose(i)).unwrap();
        assert_eq!(g.players[0].gold, 0);
        assert_eq!(stats(&g, 0)[0], (5 + count, 5 + count));
    }
}

#[test]
fn adventurer_can_play_gems_on_a_tavern_minion_and_counts_distinct_keywords() {
    let mut g = game(184);
    set_board(&mut g, 0, &["BG37_035", GOLEM, GOLEM]);
    g.players[0].board[1].give(Kw::TAUNT);
    g.players[0].board[2].give(Kw::TAUNT);
    let target = minion(&mut g, 0, GOLEM);
    let sid = g.alloc_eid();
    g.players[0].shop = vec![ShopSlot::new(sid, Item::Minion(target))];
    g.apply(0, Action::Activate(0)).unwrap();
    let Some(Pending::Target { options, .. }) = g.players[0].pending.last() else {
        panic!("target")
    };
    let i = options.iter().position(|id| *id == sid).unwrap();
    g.apply(0, Action::Choose(i)).unwrap();
    let m = g.players[0].shop[0].item.as_minion().unwrap();
    assert_eq!((m.gems, m.atk, m.hp), (4, 9, 9));
}

#[test]
fn clan_trainer_only_changes_two_lowest_attack_minions_and_costs_three() {
    for (id, times) in [("BG37_Giant_891", 2), ("BG37_Giant_891_G", 3)] {
        let mut g = game(85);
        set_board(&mut g, 0, &[id, GOLEM, GOLEM, GOLEM]);
        for (m, i) in g.players[0].board.iter_mut().zip([8, 2, 5, 1]) {
            m.set_stats(i, 3);
        }
        g.players[0].gold = 2;
        assert!(g.apply(0, Action::Activate(0)).is_err());
        g.players[0].gold = 3;
        g.apply(0, Action::Activate(0)).unwrap();
        assert_eq!(g.players[0].gold, 0);
        assert_eq!(
            stats(&g, 0),
            [(8, 3), (2 * times, 3 * times), (5, 3), (times, 3 * times)]
        );
    }
}

#[test]
fn price_not_base_card_cost_controls_freedom_fighter() {
    for (card, price, bonus) in [(GOLEM, 3, 0), ("BG37_238", 2, 5)] {
        let mut g = game(86);
        set_board(&mut g, 0, &["BG37_033", "BG26_135"]);
        let initial = stats(&g, 0)[1];
        let m = minion(&mut g, 0, card);
        let e = g.alloc_eid();
        g.players[0].shop = vec![ShopSlot::new(e, Item::Minion(m))];
        assert_eq!(g.slot_price(0, 0).unwrap().0, price);
        g.apply(0, Action::Buy(0)).unwrap();
        assert_eq!(stats(&g, 0)[1], (initial.0 + bonus, initial.1 + bonus));
    }
}

#[test]
fn cage_gnawer_needs_three_deaths_then_casts_once_or_twice() {
    for (id, amount) in [("BG37_Giant_303", 2), ("BG37_Giant_303_G", 4)] {
        let mut g = game(87);
        set_board(&mut g, 0, &[id, GOLEM, GOLEM, GOLEM, CAT]);
        let mut c = combat_ctx(&mut g);
        for i in 1..=3 {
            let eid = c.boards[0][1].eid;
            c.destroy(eid);
            c.resolve_deaths();
            assert_eq!(
                c.g.players[0].stats.beast_atk,
                if i == 3 { amount } else { 0 }
            );
        }
        assert_eq!(c.boards[0][1].hp, 1 + amount);
    }
}

#[test]
fn two_satellites_inherit_stats_and_keywords() {
    for (id, golden) in [("BG37_Giant_170", false), ("BG37_Giant_170_G", true)] {
        let mut g = game(88);
        set_board(&mut g, 0, &[id]);
        g.players[0].board[0].set_stats(17, 31);
        g.players[0].board[0].give(Kw::TAUNT);
        g.apply(0, Action::Sell(0)).unwrap();
        assert_eq!(g.players[0].hand.len(), 2);
        for h in &g.players[0].hand {
            let m = h.item.as_minion().unwrap();
            assert_eq!(
                (db().normal_of(m.card), m.golden),
                (cid("BG31_171t"), golden)
            );
            assert_eq!((m.atk, m.hp), (17, 31));
            assert!(m.has(Kw::TAUNT) && m.has(Kw::MAGNETIC));
        }
    }
}

#[test]
fn scout_can_offer_sevens_only_when_unlocked() {
    for (tier7, target) in [(false, 6), (true, 7)] {
        let mut g = game(89);
        g.turn = 11;
        g.players[0].tier7 = tier7;
        set_board(&mut g, 0, &["BG37_Giant_895"]);
        g.players[0].board[0].counter = 5;
        g.apply(0, Action::Sell(0)).unwrap();
        let Some(Pending::Discover { options, .. }) = g.players[0].pending.last() else {
            panic!("no scout choices")
        };
        assert!(!options.is_empty());
        assert!(options.iter().all(|m| db().get(m.card()).tier == target));
    }
}

#[test]
fn morchie_and_mycologist_charge_two_and_offer_the_correct_number_of_choices() {
    for (id, count) in [
        ("BG37_Giant_899", 1),
        ("BG37_Giant_899_G", 2),
        ("BG37_Giant_805", 1),
        ("BG37_Giant_805_G", 2),
    ] {
        let mut g = game(90);
        set_board(&mut g, 0, &[id]);
        g.players[0].tier = 4;
        g.players[0].gold = 2;
        g.apply(0, Action::Activate(0)).unwrap();
        assert_eq!(g.players[0].gold, 0, "{id}");
        assert_eq!(g.players[0].pending.len(), count, "{id}");
        for _ in 0..count {
            let Some(Pending::Discover { options, .. }) = g.players[0].pending.last() else {
                panic!("choices")
            };
            assert!(!options.is_empty());
            for item in options {
                let d = db().get(item.card());
                if id.contains("899") {
                    assert!(
                        d.pools.timewarp
                            && d.cost == 2
                            && d.tier == 3
                            && item.as_minion().is_some()
                    );
                } else {
                    assert!(d.pools.spell && d.tier <= 4);
                }
            }
            g.apply(0, Action::Choose(0)).unwrap();
        }
        let apprentices = g.players[0]
            .hand
            .iter()
            .filter(|h| h.item.card() == cid("BG33_890t"))
            .count();
        assert_eq!(apprentices, if id.contains("805") { count } else { 0 });
    }
}

#[test]
fn timewarp_filters_each_equipped_power_and_keeps_unrestricted_combinations() {
    let shared = [
        "BG26_HERO_104p",
        "TB_BaconShop_HP_046",
        "BG31_HERO_005p",
        "BG23_HERO_306p",
    ];
    let copy_only = ["BG37_HERO_301p", "BG34_HERO_004p"];
    let fighter_only = [
        "TB_BaconShop_HP_008",
        "TB_BaconShop_HP_054",
        "TB_BaconShop_HP_056",
        "TB_BaconShop_HP_066",
        "TB_BaconShop_HP_014",
    ];
    for slot in [0, 1] {
        for hp in shared
            .iter()
            .chain(&copy_only)
            .chain(&fighter_only)
            .chain(&["TB_BaconShop_HP_035"])
        {
            for (card, anchor, major, allowed) in [
                (
                    "BG37_Giant_891",
                    "BG34_Giant_206",
                    false,
                    !shared.contains(hp) && !copy_only.contains(hp),
                ),
                (
                    "BG34_Giant_072",
                    "BG34_Giant_206",
                    false,
                    !shared.contains(hp) && !copy_only.contains(hp),
                ),
                (
                    "BG37_Giant_402",
                    "BG24_003",
                    true,
                    !shared.contains(hp) && !fighter_only.contains(hp),
                ),
            ] {
                let mut g = game(91);
                g.lobby_races = Races::MURLOC.union(Races::DRAGON);
                g.set_hero_power(0, slot, cid(hp));
                set_board(&mut g, 0, &[anchor; 5]);
                let choices = g.with_recruit(0, |c| {
                    timewarp::discover_minions(c, 0, major, if major { 1 } else { 2 }, 512)
                });
                assert_eq!(
                    choices.contains(&cid(card)),
                    allowed,
                    "{card}, {hp}, slot {slot}"
                );
            }
        }
    }
}
