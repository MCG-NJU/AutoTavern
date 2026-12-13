//! 37.2 engine mechanics: Resilient and the Bonus Keyword set. Mission's progress and reward are
//! covered by the unit tests in `src/content/mission_test.rs`, which register a test-only
//! Mission card (no 37.2 Mission card is in the table yet).

mod common;
use common::*;
use taverngym::combat::resilient_damage;

/// Deserted Golem: a vanilla 5/5 token without a script.
const GOLEM: &str = "BG29_864t";

/// Player 0 has a 0/7 wall (it never attacks); player 1's 5/5 Golem attacks it until it dies.
/// Returns how many attacks that took.
fn attacks_to_kill_wall(resilient: bool) -> u16 {
    let mut g = game(3);
    let mut wall = minion(&mut g, 0, GOLEM);
    wall.atk = 0;
    wall.hp = 7;
    wall.max_hp = 7;
    if resilient {
        wall.kw.set(Kw::RESILIENT);
    }
    g.players[0].board = vec![wall];
    set_board(&mut g, 1, &[GOLEM]);
    let out = g.simulate_combat(0, Some(1), None);
    assert_eq!(out.winner, 1);
    assert!(!out.truncated);
    out.stats[1].attacks
}

#[test]
fn resilient_halves_the_damage_of_the_attacker_rounded_up() {
    assert_eq!(
        (0..=5).map(resilient_damage).collect::<Vec<_>>(),
        [0, 1, 1, 2, 2, 3]
    );
    assert_eq!(resilient_damage(-2), -2);
    // 7 Health: two 5-damage hits kill it, three 3-damage hits are needed when Resilient.
    assert_eq!(attacks_to_kill_wall(false), 2);
    assert_eq!(attacks_to_kill_wall(true), 3);
}

#[test]
fn resilient_does_not_reduce_the_damage_it_takes_when_it_attacks() {
    // A Resilient 5/5 attacking a 5/5 takes the full 5 back: both die.
    let mut g = game(4);
    let mut attacker = minion(&mut g, 0, GOLEM);
    attacker.kw.set(Kw::RESILIENT);
    g.players[0].board = vec![attacker];
    set_board(&mut g, 1, &[GOLEM]);
    // Equal minion counts: the higher Tavern Tier attacks first.
    g.players[0].tier = 2;
    let out = g.simulate_combat(0, Some(1), None);
    assert_eq!(out.stats[0].attacks, 1);
    assert_eq!(out.winner, 2, "both 5/5s die in one exchange");
}

#[test]
fn resilient_replaces_stealth_among_the_bonus_keywords() {
    assert!(Kw::BONUS.contains(&Kw::RESILIENT));
    assert!(!Kw::BONUS.contains(&Kw::STEALTH));
    assert_eq!(Kw::from_name("RESILIENT"), Kw::RESILIENT);
    let mut g = game(5);
    let mut seen = Kw::NONE;
    for _ in 0..60 {
        set_board(&mut g, 0, &[GOLEM]);
        let eid = g.players[0].board[0].eid;
        g.with_recruit(0, |c| taverngym::content::give_random_bonus_keyword(c, eid));
        seen.set(g.players[0].board[0].kw);
    }
    assert!(!seen.has(Kw::STEALTH));
    assert!(seen.has(Kw::RESILIENT));
    let mut m = minion(&mut g, 0, GOLEM);
    m.kw.set(Kw::RESILIENT);
    m.kw.set(Kw::STEALTH);
    assert_eq!(m.kw.count_bonus(), 1);
}

#[test]
fn the_minion_features_carry_resilient_and_a_mission_slot() {
    use taverngym::obs::MINION_F;
    // 8 base values, one per keyword (13 with Resilient), the minion types, then 2 for Missions.
    assert_eq!(Kw::NAMES.len(), 13);
    assert_eq!(MINION_F, 8 + 13 + Races::COUNT + 2);
    let mut g = game(6);
    set_board(&mut g, 0, &[GOLEM]);
    let o = taverngym::obs::observe(&g, 0);
    assert_eq!(o.floats.len(), taverngym::obs::OBS_FLOATS);
}

#[test]
fn a_state_saved_before_the_u32_card_ids_still_loads() {
    let d = db();
    // The 37.0.2 table (3,983 cards, the released TavernBench states) is a prefix of this one:
    // 37.2 only appended cards.
    let legacy = d
        .legacy_prefix_fingerprint(3983)
        .expect("the 37.0.2 table fits the old layout");
    assert_ne!(legacy, d.fingerprint);
    assert!(d.is_legacy_table(legacy) && d.is_legacy_table(0));
    assert!(!d.is_legacy_table(d.fingerprint));
    assert!(d.legacy_prefix_fingerprint(4097).is_none());
    // Old layout: index in bits 0-11, instance mark in bits 12-15.
    let rider = cid("BG25_001");
    assert_eq!(CardId::from_legacy(rider.0), rider);
    assert_eq!(CardId::from_legacy(rider.0 | 0x8000), rider.copy());
    assert_eq!(CardId::from_legacy(rider.0 | 0x1000), rider.instance(2));

    let mut g = game(7);
    set_board(&mut g, 0, &[GOLEM, "BG25_001"]);
    let current = serde_json::to_string(&g).unwrap();
    let back = Game::from_json(&current).unwrap();
    assert_eq!(back.players[0].board[1].card, rider);
    // The same state as an old save: its table field holds the old fingerprint.
    let mut v: serde_json::Value = serde_json::from_str(&current).unwrap();
    v["card_table"] = serde_json::json!(legacy);
    v["players"][0]["board"][1]["card"] = serde_json::json!(rider.0 | 0x8000);
    let old = Game::from_json(&v.to_string()).unwrap();
    assert_eq!(old.card_table, d.fingerprint);
    assert_eq!(old.players[0].board[1].card, rider.copy());
    // An old save's pool has one entry per card of its (shorter) table.
    let n = v["pool"]["counts"].as_array().unwrap().len();
    v["pool"]["counts"] = serde_json::json!(vec![0u16; 3983]);
    let old = Game::from_json(&v.to_string()).unwrap();
    assert_eq!(old.pool.counts.len(), n);
    // A pool of another length does not match the table it claims.
    v["pool"]["counts"] = serde_json::json!(vec![0u16; 3000]);
    assert!(Game::from_json(&v.to_string()).is_err());
    v["pool"]["counts"] = serde_json::json!(vec![0u16; n]);
    // Any other table is still refused.
    v["card_table"] = serde_json::json!(legacy ^ 1);
    assert!(Game::from_json(&v.to_string()).is_err());
}
