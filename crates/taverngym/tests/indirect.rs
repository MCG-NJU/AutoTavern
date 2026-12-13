//! Non-shop and hero-power checks generated against the pinned 260263 catalog.
mod common;
use common::*;
use taverngym::script::{flag, script};

#[test]
fn every_solo_hero_has_its_printed_power_and_armor() {
    let headers: Vec<(String, String, i32, i32, bool)> =
        serde_json::from_str(include_str!("heroes260263.json")).unwrap();
    assert_eq!(headers.len(), 118);
    let mut diff = Vec::new();
    for (hero, power, armor, cost, hidden) in headers {
        let h = cid(&hero);
        let p = cid(&power);
        let mut g = Game::new(711, RulesConfig::default());
        assert!(db().get(h).pools.hero);
        assert_eq!(db().get(h).hero_power, Some(p));
        assert_eq!(db().get(p).cost, cost, "price {hero}");
        let s = script(p).unwrap();
        // Triggered text without a hidden-cost tag is possible. Require these eight
        // independently reviewed zero-cost powers to trigger without a button too.
        let trigger = matches!(
            power.as_str(),
            "BG20_HERO_280p5"
                | "BG20_HERO_282p"
                | "BG24_HERO_100p"
                | "BG26_HERO_104p"
                | "TB_BaconShop_HP_042"
                | "TB_BaconShop_HP_036"
                | "TB_BaconShop_HP_038"
                | "TB_BaconShop_HP_057"
        );
        // Gallywix has hidden printed cost 1. The server rule is still passive.
        if trigger || hidden {
            assert_eq!(cost, i32::from(power == "TB_BaconShop_HP_008"), "{hero}");
        }
        if (hidden || trigger) != s.has_flag(flag::PASSIVE) {
            diff.push((power.clone(), hidden));
        }
        g.select_hero(0, h);
        assert_eq!(g.players[0].armor, armor, "{hero}");
        // on_attach can change a power, but the printed one has to be implemented.
        assert!(!g.players[0].powers.is_empty(), "{hero}");
    }
    assert!(
        diff.is_empty(),
        "inspect passive/hidden price exceptions: {diff:?}"
    );
}

#[test]
fn cthun_ends_without_gold_or_click_on_either_power_slot() {
    let h = cid("TB_BaconShop_HP_104");
    for i in [0, 1] {
        for t in [1, 4, 9] {
            let mut g = game(381);
            set_board(&mut g, 0, &["BG29_864t"]);
            g.turn = t;
            g.set_hero_power(0, i, h);
            g.players[0].gold = 6;
            assert!(g.apply(0, Action::HeroPower(i)).is_err());
            g.players[0].gold = 0;
            let (a, b) = stats(&g, 0)[0];
            g.apply(0, Action::EndTurn).unwrap();
            assert_eq!(stats(&g, 0)[0], (a + t as i32, b + t as i32));
        }
    }
}

#[test]
fn golden_tentacle_does_not_recover_obsolete_taunt() {
    let mut g = game(382);
    for (id, x) in [("BGFYM_002t", 1), ("BGFYM_002t_G", 2)] {
        let t = minion(&mut g, 0, id);
        assert_eq!((t.atk, t.hp), (x, x));
        assert!(!t.has(Kw::TAUNT));
    }
}

#[test]
fn nonshop_costs_are_current_without_adding_back_disabled_shops() {
    for (id, price) in [
        ("BG35_MagicItem_740", 0),
        ("BG36_MagicItem_308", 6),
        ("BG36_MagicItem_402", 2),
        ("BG36_MagicItem_423t", 0),
        ("BG36_MagicItem_450", 5),
    ] {
        let d = db().get(cid(id));
        assert_eq!(d.cost, price);
        assert!(!d.pools.trinket);
    }
    for id in ["BG36_206", "BG36_206_G"] {
        let d = db().get(cid(id));
        assert_eq!(d.tier, 5);
        assert!(!d.pools.minion);
    }
}
