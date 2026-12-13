//! A test-only Mission card for the engine's Mission support (37.2), registered only in this
//! crate's unit tests: no 37.2 Mission card is in the card table yet. It uses Deserted Golem, a
//! vanilla token without a script of its own.
//!
//! "Mission: attack 2 times. Reward: gain +2/+1 (+4/+2)."

use super::*;

pub const CARD: &str = "BG29_864t";
const GOAL: i32 = 2;

pub fn scripts() -> Vec<(&'static str, Script)> {
    vec![(
        CARD,
        Script {
            after_attack: Some(|c, me| {
                c.mission_progress(me.side, me.eid, 1);
            }),
            mission: Some((GOAL, |c, me| {
                let (a, h) = if me.golden { (4, 2) } else { (2, 1) };
                c.buff_perm(me.side, me.eid, a, h);
            })),
            ..Script::EMPTY
        },
    )]
}

#[cfg(test)]
mod tests {
    use crate::actions::Action;
    use crate::cards::db;
    use crate::state::{Item, Minion};
    use crate::{Game, RulesConfig};

    use super::{CARD, GOAL};

    fn game() -> Game {
        let mut g = Game::new(11, RulesConfig::default());
        for p in 0..8 {
            g.apply(p, Action::Choose(0)).unwrap();
        }
        for p in 0..8 {
            g.players[p].board.clear();
            g.players[p].hand.clear();
        }
        g
    }

    fn minion(g: &mut Game, p: usize, atk: i32, hp: i32) -> Minion {
        let mut m = g.with_recruit(p, |c| c.new_minion(0, db().id(CARD)));
        m.atk = atk;
        m.hp = hp;
        m.max_hp = hp;
        m
    }

    #[test]
    fn the_reward_runs_once_when_the_goal_is_reached() {
        let mut g = game();
        let m = minion(&mut g, 0, 5, 5);
        let eid = m.eid;
        g.players[0].board = vec![m];
        let step = |g: &mut Game| g.with_recruit(0, |c| c.mission_progress(0, eid, 1));
        assert!(!step(&mut g));
        assert_eq!(g.players[0].board[0].mission_state(), Some((1, GOAL)));
        assert_eq!(
            (g.players[0].board[0].atk, g.players[0].board[0].hp),
            (5, 5)
        );
        assert!(step(&mut g));
        assert!(g.players[0].board[0].mission_done);
        assert_eq!(
            (g.players[0].board[0].atk, g.players[0].board[0].hp),
            (7, 6)
        );
        // Complete: further progress neither counts nor rewards again.
        assert!(!step(&mut g));
        assert_eq!(g.players[0].board[0].mission, GOAL);
        assert_eq!(
            (g.players[0].board[0].atk, g.players[0].board[0].hp),
            (7, 6)
        );
        // No progress for nothing, and none for a card without a Mission.
        let plain = g.with_recruit(0, |c| c.new_minion(0, db().id("BG25_001")));
        assert_eq!(plain.mission_state(), None);
        let peid = plain.eid;
        g.players[0].board.push(plain);
        assert!(!g.with_recruit(0, |c| c.mission_progress(0, peid, 5)));
        assert_eq!(g.players[0].board[1].mission, 0);
    }

    #[test]
    fn progress_and_reward_in_combat_reach_the_warband() {
        let mut g = game();
        // A 1/50 that attacks a 0/2 twice: the second attack completes the Mission.
        let attacker = minion(&mut g, 0, 1, 50);
        g.players[0].board = vec![attacker];
        let target = minion(&mut g, 1, 0, 2);
        g.players[1].board = vec![target];
        let out = g.simulate_combat(0, Some(1), None);
        assert_eq!(out.winner, 0);
        assert_eq!(out.stats[0].attacks, 2);
        let m = &g.players[0].board[0];
        assert!(m.mission_done);
        assert_eq!(m.mission, GOAL);
        assert_eq!((m.atk, m.max_hp), (3, 51));
    }

    #[test]
    fn a_golden_keeps_the_furthest_progress_of_its_parts() {
        let mut g = game();
        let mut parts: Vec<Minion> = (0..3).map(|_| minion(&mut g, 0, 5, 5)).collect();
        parts[0].mission = GOAL;
        parts[0].mission_done = true;
        parts[1].mission = 1;
        g.players[0].board = parts;
        g.with_recruit(0, |c| c.check_triples(0));
        assert!(g.players[0].board.is_empty());
        let golden = g.players[0]
            .hand
            .iter()
            .find_map(|h| match &h.item {
                Item::Minion(m) if m.golden => Some(m.clone()),
                _ => None,
            })
            .expect("a Golden in hand");
        assert_eq!(golden.mission_state(), Some((1, GOAL)));
        assert!(!golden.mission_done);
        let eid = golden.eid;
        g.players[0].board.push(golden);
        assert!(g.with_recruit(0, |c| c.mission_progress(0, eid, GOAL)));
        assert!(g.players[0].board[0].mission_done);
    }

    #[test]
    fn the_observation_shows_an_open_mission_and_its_progress() {
        use crate::obs::{GLOBAL_F, MINION_F, N_QUESTS, PENDING_KINDS, QUEST_F, observe};
        let mut g = game();
        let mut m = minion(&mut g, 0, 5, 5);
        m.mission = 1;
        g.players[0].board = vec![m];
        let board = GLOBAL_F + N_QUESTS * QUEST_F + PENDING_KINDS;
        let tail = |g: &Game| {
            let o = observe(g, 0);
            (
                o.floats[board + MINION_F - 2],
                o.floats[board + MINION_F - 1],
            )
        };
        assert_eq!(tail(&g), (1.0, 0.5));
        g.players[0].board[0].mission = GOAL;
        g.players[0].board[0].mission_done = true;
        assert_eq!(tail(&g), (0.0, 0.0));
    }
}
