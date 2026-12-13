mod common;
use common::*;
use taverngym::cards::CardKind;
use taverngym::content::{release_ready_held, timewarp};

#[test]
fn eternus_buys_in_the_major_timewarp_on_turn_one_and_unlocks_at_45() {
    let mut g = game(77);
    g.set_hero_power(0, 0, cid("BG37_HERO_301p"));
    g.with_recruit(0, |c| c.run_player_hook(0, |s| s.start_of_turn, "start"));
    assert!(g.players[0].skipping);
    assert_eq!(g.players[0].gold, 0);
    let Some(Pending::Timewarp {
        options,
        major: true,
        ..
    }) = g.players[0].pending.last()
    else {
        panic!("missing major visit")
    };
    let i = options
        .iter()
        .position(|(i, cost)| i.as_minion().is_some() && *cost <= 2)
        .unwrap();
    let card = options[i].0.card();
    g.apply(0, Action::Choose(i)).unwrap();
    let slot = g.players[0]
        .hand
        .iter()
        .position(|h| h.item.card() == card)
        .unwrap();
    assert_eq!(g.players[0].hand[slot].held_gold, 45);
    g.with_recruit(0, |c| release_ready_held(c, 0, 44));
    assert_eq!(g.players[0].hand[slot].locked, 1);
    g.with_recruit(0, |c| release_ready_held(c, 0, 1));
    assert_eq!(g.players[0].hand[slot].locked, 0);
}

#[test]
fn vanessa_counts_minion_buys_for_this_turn() {
    let mut g = game(78);
    g.set_hero_power(0, 0, cid("BG37_HERO_300p"));
    g.players[0].gold = 10;
    let shop = g.players[0]
        .shop
        .iter()
        .position(|s| s.item.as_minion().is_some())
        .unwrap();
    g.apply(0, Action::Buy(shop)).unwrap();
    g.apply(0, Action::HeroPower(0)).unwrap();
    g.apply(0, Action::Choose(0)).unwrap();
    assert_eq!(
        db().get(g.players[0].hand.last().unwrap().item.card()).tier,
        2
    );
    end_turn_all(&mut g);
    assert_eq!(g.players[0].stats.minions_bought_turn, 0);
}

#[test]
fn all_four_invocations_give_permanent_stats_and_a_temporary_elemental_keyword() {
    for (id, amount, kw) in [
        ("BG37_890", 6, Kw::DIVINE_SHIELD),
        ("BG37_891", 3, Kw::TAUNT),
        ("BG37_892", 4, Kw::REBORN),
        ("BG37_893", 5, Kw::WINDFURY),
    ] {
        let mut g = game(82);
        set_board(&mut g, 0, &["BGS_115", "BG29_864t"]);
        let before = stats(&g, 0);
        for (i, &(attack, health)) in before.iter().enumerate() {
            give(&mut g, 0, id);
            cast_on(&mut g, 0, i);
            assert_eq!(g.players[0].board[i].has(kw), i == 0);
            assert_eq!(stats(&g, 0)[i], (attack + amount, health + amount));
        }
        end_turn_all(&mut g);
        assert!(!g.players[0].board[0].has(kw));
        assert_eq!(
            stats(&g, 0)[0],
            (before[0].0 + amount, before[0].1 + amount)
        );
    }
}

#[test]
fn holmes_rewards_only_correct_guesses_and_the_golden_gives_two_copies() {
    for (id, copies) in [("BG37_Giant_910", 1), ("BG37_Giant_910_G", 2)] {
        for correct in [false, true] {
            let mut g = game(83);
            set_board(&mut g, 0, &[id]);
            set_board(&mut g, 1, &["BG29_864t"]);
            g.players[0].next_opponent = Some(1);
            g.apply(0, Action::Activate(0)).unwrap();
            let Some(Pending::Discover { options, .. }) = g.players[0].pending.last() else {
                panic!("missing guess")
            };
            let i = options
                .iter()
                .position(|x| (x.card() == cid("BG29_864t")) == correct)
                .unwrap();
            g.apply(0, Action::Choose(i)).unwrap();
            assert_eq!(g.players[0].hand.len(), if correct { copies } else { 0 });
        }
    }
}

#[test]
fn nzoth_sleeps_and_reawakens_after_three_more_non_deity_aberrations() {
    let mut g = game(79);
    g.players[0].deity.as_mut().unwrap().card = cid("BGFYM_009");
    set_board(&mut g, 0, &["BG36_098"; 6]);
    let mut c = combat_ctx(&mut g);
    let six: Vec<_> = c.boards[0].iter().map(|m| m.eid).collect();
    for (i, e) in six.into_iter().enumerate() {
        c.destroy(e);
        c.resolve_deaths();
        if i == 2 || i == 5 {
            let m = c.boards[0].iter().find(|m| m.is_card("BGFYM_009")).unwrap();
            assert!(m.has(Kw::TAUNT));
            let id = m.eid;
            c.destroy(id);
            c.resolve_deaths();
        } else {
            assert!(!c.boards[0].iter().any(|m| m.is_card("BGFYM_009")));
        }
    }
}

#[test]
fn previous_warband_spells_offer_prior_minions_with_the_printed_stats() {
    for (spell, expected) in [
        ("BG34_Treasure_902", (32, 48)),
        ("BG34_Treasure_966", (20, 20)),
    ] {
        let mut g = game(80);
        g.players[0].previous_warband = vec![(cid("BG29_864t"), 32, 48, Kw::TAUNT)];
        give(&mut g, 0, spell);
        play_last(&mut g, 0);
        g.apply(0, Action::Choose(0)).unwrap();
        let m = g.players[0].hand.last().unwrap().item.as_minion().unwrap();
        assert_eq!((m.atk, m.hp), expected);
        assert_eq!(m.has(Kw::TAUNT), spell == "BG34_Treasure_902");
    }
}

// Exercise normal and Golden minion recruit/combat hooks and spell play via real actions.
// This catches broken routing and crashes; exact per-card effect assertions are separate.
#[test]
fn exercise_new_release_cards_at_their_playable_entry_points() {
    let mut visited = 0;
    for d in db().iter().filter(|d| {
        d.id.starts_with("BG37_")
            && (d.pools.minion
                || d.pools.spell
                || d.pools.timewarp
                || d.normal.is_some_and(|n| {
                    let b = db().get(n);
                    b.pools.minion || b.pools.timewarp
                }))
    }) {
        let mut g = game(1000 + u64::from(d.cid.0));
        set_board(&mut g, 0, &["BG29_864t", "BG25_001"]);
        set_board(&mut g, 1, &["BG29_864t", "BG25_001"]);
        g.players[0].tier = 6;
        if d.pools.timewarp && d.normal.is_none() {
            let item = if d.kind == CardKind::Minion {
                Item::Minion(minion(&mut g, 0, &d.id))
            } else {
                Item::spell(d.cid)
            };
            g.with_recruit(0, |c| timewarp::bought(c, 0, item));
        } else {
            give(&mut g, 0, &d.id);
        }
        if let Some(hand) = g.players[0]
            .hand
            .iter()
            .position(|h| h.item.card() == d.cid)
        {
            let a = Action::Play { hand, pos: 0 };
            if g.legal_mask(0)[a.encode()] {
                g.apply(0, a).unwrap();
            }
        }
        for _ in 0..16 {
            if g.players[0].pending.is_empty() {
                break;
            }
            g.apply(0, Action::Choose(0)).unwrap();
        }
        let o = fight(&mut g);
        assert!(!o.truncated, "{}", d.id);
        visited += 1;
    }
    assert!(visited >= 150, "only {visited} pool cards exercised");
}

#[test]
fn ordinary_timewarped_thief_needs_six_previous_minions() {
    let mut g = game(97);
    for previous_size in [5, 6] {
        g.players[0].previous_warband =
            vec![(cid("BG29_864t"), 5, 5, Kw::default()); previous_size];
        g.with_recruit(0, |c| {
            let choices = timewarp::discover_cards(c, 0, true, 1, 512, false);
            assert_eq!(
                choices.contains(&cid("BG34_Treasure_966")),
                previous_size >= 6
            );
        });
    }
}

#[test]
fn december_eleventh_server_bans_and_unbans() {
    for id in ["BG37_Giant_233", "BG37_Giant_233_G"] {
        assert!(!db().get(cid(id)).pools.timewarp);
    }
    assert!(db().get(cid("BG34_HeroPowerSpell_017")).pools.timewarp);
    assert!(!db().get(cid("BG37_321")).pools.minion);
    for id in ["BG36_MagicItem_412", "BG36_MagicItem_412t2"] {
        assert!(db().get(cid(id)).pools.trinket);
    }
    assert!(db().get(cid("BGS_121")).pools.minion);
    assert!(db().get(cid("BG34_320")).pools.tier7);
}
