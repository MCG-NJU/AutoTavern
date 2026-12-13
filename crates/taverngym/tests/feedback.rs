//! Regression tests for Tentacle of C'Thun and Timewarped Whelp Smuggler.
//! Only the indirect feedback through a Smuggler is excluded.
mod common;
use common::*;
const T: &str = "TB_BaconShop_HERO_29_Buddy";
const G: &str = "TB_BaconShop_HERO_29_Buddy_G";
const W: &str = "BG34_Giant_064";
const U: &str = "BG36_345";

#[test]
fn two_tentacles_without_smuggler_remain_independent() {
    let mut g = game(84);
    set_board(&mut g, 0, &[T, T, U]);
    let id = g.players[0].board[2].eid;
    g.with_recruit(0, |c| c.buff(id, 2, 1));
    assert_eq!(stats(&g, 0), vec![(4, 4), (4, 4), (5, 4)]);
}

#[test]
fn single_tentacle_keeps_smuggler_health_and_other_payments() {
    let mut g = game(85);
    set_board(&mut g, 0, &[T, W, U]);
    let id = g.players[0].board[2].eid;
    g.with_recruit(0, |c| c.buff(id, 2, 1));
    assert_eq!(stats(&g, 0)[0], (5, 11));
    assert_eq!(stats(&g, 0)[2], (5, 7));
    assert_eq!(g.players[0].board[0].temp_atk, 2);
}

#[test]
fn dual_tentacles_keep_external_buffs_and_smuggler_health() {
    let mut g = game(86);
    set_board(&mut g, 0, &[T, T, W, U]);
    let id = g.players[0].board[3].eid;
    g.with_recruit(0, |c| {
        c.buff(id, 0, 1);
        c.buff_temp(id, 1, 0);
        c.buff(id, 1, 1);
    });
    for m in &g.players[0].board[..2] {
        assert_eq!((m.atk, m.hp, m.temp_atk, m.temp_hp), (8, 23, 5, 5));
    }
    // External +Attack on a Tentacle: the other one receives both gains.
    let own = g.players[0].board[0].eid;
    g.with_recruit(0, |c| c.buff(own, 1, 0));
    assert_eq!(stats(&g, 0)[0], (9, 26));
    assert_eq!(stats(&g, 0)[1], (10, 31));
}

#[test]
fn golden_tentacle_and_multiple_smugglers_are_finite() {
    let mut g = game(87);
    set_board(&mut g, 0, &[G, T, W, "BG34_Giant_064_G", U]);
    let id = g.players[0].board[4].eid;
    let before = stats(&g, 0);
    g.with_recruit(0, |c| c.buff(id, 0, 1));
    assert_eq!(stats(&g, 0)[0], (before[0].0 + 2, before[0].1 + 11));
    assert_eq!(stats(&g, 0)[1], (before[1].0 + 1, before[1].1 + 10));
}

#[test]
fn second_tentacle_completes_a_real_full_board_mission() {
    let mut g = game(88);
    set_board(
        &mut g,
        0,
        &["BG37_400_G", T, "BG26_963", "BG31_300", "BG28_590", W],
    );
    give(&mut g, 0, "BG34_Giant_585");
    give(&mut g, 0, T);
    let a = Action::Play { hand: 1, pos: 5 };
    assert!(g.legal_mask(0)[a.encode()]);
    g.apply(0, a).unwrap();
    let board = &g.players[0].board;
    assert_eq!(board.len(), 7);
    assert_eq!(board[1].card, board[5].card);
    assert!(board[1].temp_atk > 0);
    assert_eq!(board[1].temp_atk, board[5].temp_atk);
    assert_eq!(board[1].hp, board[5].hp);
}
