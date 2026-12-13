//! Card database: static definitions generated from the resource bundle
//! (`tools/gen_carddb.py` -> `data/cards.json`, embedded at compile time).

use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

use crate::types::{Kw, Mech, Races};

/// Small non-cryptographic string hasher (FxHash) for the id -> CardId map: the ids are
/// looked up by content scripts on hot paths, and SipHash was measurable in profiles.
#[derive(Default, Clone, Copy)]
pub struct FxHasher(u64);

impl Hasher for FxHasher {
    #[inline]
    fn write(&mut self, bytes: &[u8]) {
        const K: u64 = 0x517c_c1b7_2722_0a95;
        let mut h = self.0;
        let mut b = bytes;
        while b.len() >= 8 {
            let w = u64::from_le_bytes(b[..8].try_into().unwrap());
            h = (h.rotate_left(5) ^ w).wrapping_mul(K);
            b = &b[8..];
        }
        if b.len() >= 4 {
            let w = u32::from_le_bytes(b[..4].try_into().unwrap()) as u64;
            h = (h.rotate_left(5) ^ w).wrapping_mul(K);
            b = &b[4..];
        }
        for &x in b {
            h = (h.rotate_left(5) ^ x as u64).wrapping_mul(K);
        }
        self.0 = h;
    }
    #[inline]
    fn write_u8(&mut self, i: u8) {
        self.0 = (self.0.rotate_left(5) ^ i as u64).wrapping_mul(0x517c_c1b7_2722_0a95);
    }
    #[inline]
    fn finish(&self) -> u64 {
        self.0
    }
}

type FxMap<K, V> = HashMap<K, V, BuildHasherDefault<FxHasher>>;

/// A card id resolved once and cached in a static: `cardid!("BG25_001")`. Use it instead of
/// `cid` / `db().id` wherever the lookup would otherwise run on a hot path.
#[macro_export]
macro_rules! cardid {
    ($id:expr) => {{
        static C: ::std::sync::OnceLock<$crate::cards::CardId> = ::std::sync::OnceLock::new();
        *C.get_or_init(|| $crate::cards::db().id($id))
    }};
}

/// Dense index into the card database.
///
/// The low 16 bits are the card's position in the table (up to 65,536 definitions); bits
/// 16-19 mark an owned instance. Before the 37.2 update this was a `u16` with a 12-bit
/// index and the marks in bits 12-15; the table outgrew 4,096 definitions.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Default)]
pub struct CardId(pub u32);

thread_local! {
    /// Set while a state saved with the old `u16` layout is read (`with_legacy_ids`).
    static LEGACY_IDS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Run `f` (a deserialization) reading card ids in the old `u16` layout when `legacy` is
/// set: index in bits 0-11, instance mark in bits 12-15. They are moved to this layout.
/// Card ids kept as plain integers (`id + 1` in counters and card data) are not rewritten;
/// they never hold a marked id in practice (spells and plain cards).
pub fn with_legacy_ids<R>(legacy: bool, f: impl FnOnce() -> R) -> R {
    let prev = LEGACY_IDS.with(|c| c.replace(legacy));
    let r = f();
    LEGACY_IDS.with(|c| c.set(prev));
    r
}

impl CardId {
    /// The id in this layout of `v` written with the old `u16` layout.
    pub fn from_legacy(v: u32) -> CardId {
        CardId((v & 0x0fff) | ((v >> 12 & 0xf) << Self::INSTANCE_SHIFT))
    }
}

impl<'de> Deserialize<'de> for CardId {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let v = u32::deserialize(d)?;
        Ok(if LEGACY_IDS.with(|c| c.get()) {
            CardId::from_legacy(v)
        } else {
            CardId(v)
        })
    }
}

impl CardId {
    /// Bit position of the instance mark.
    pub const INSTANCE_SHIFT: u32 = 16;
    /// Marks a second instance of a card that keeps its own state: Souvenir Stand's copy of
    /// a trinket the player already owns. It has the same card data and script (`db().get`
    /// and `script` ignore the mark) but is a different key for per-card counters.
    pub const COPY: u32 = 0x8 << Self::INSTANCE_SHIFT;
    /// Four bits above the index distinguish up to sixteen owned instances (Eclipse,
    /// Souvenir Stand, Cubes). Marked ids stay below 2^20, so they still fit the `i32`
    /// card-data and counter fields that store a card as `id + 1`.
    pub const INSTANCE_MASK: u32 = 0xf << Self::INSTANCE_SHIFT;
    pub const BASE_MASK: u32 = (1 << Self::INSTANCE_SHIFT) - 1;
    pub const INSTANCES: u32 = 16;
    pub fn instance(self, ordinal: u32) -> CardId {
        assert!(ordinal < Self::INSTANCES);
        let mark = (ordinal >> 1) | ((ordinal & 1) << 3);
        CardId(self.base().0 | (mark << Self::INSTANCE_SHIFT))
    }
    pub fn instance_ordinal(self) -> u32 {
        let mark = (self.0 & Self::INSTANCE_MASK) >> Self::INSTANCE_SHIFT;
        ((mark & 7) << 1) | (mark >> 3)
    }
    pub fn copy(self) -> CardId {
        CardId(self.0 | Self::COPY)
    }
    /// The card itself, without the copy mark.
    pub fn base(self) -> CardId {
        CardId(self.0 & Self::BASE_MASK)
    }
    /// Index into per-card tables.
    #[inline]
    pub fn idx(self) -> usize {
        (self.0 & Self::BASE_MASK) as usize
    }
}

impl std::fmt::Debug for CardId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match db().try_get(*self) {
            Some(c) => write!(f, "{}", c.id),
            None => write!(f, "CardId({})", self.0),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum CardKind {
    Minion,
    TavernSpell,
    Spell,
    Hero,
    HeroPower,
    TrinketLesser,
    TrinketGreater,
    DarkGift,
    Quest,
    QuestReward,
}

impl CardKind {
    fn parse(s: &str) -> CardKind {
        match s {
            "minion" => CardKind::Minion,
            "tavern_spell" => CardKind::TavernSpell,
            "spell" => CardKind::Spell,
            "hero" => CardKind::Hero,
            "hero_power" => CardKind::HeroPower,
            "trinket_lesser" => CardKind::TrinketLesser,
            "trinket_greater" => CardKind::TrinketGreater,
            "dark_gift" => CardKind::DarkGift,
            "quest" => CardKind::Quest,
            "quest_reward" => CardKind::QuestReward,
            other => panic!("unknown card kind {other}"),
        }
    }
    pub fn is_spell(self) -> bool {
        matches!(self, CardKind::TavernSpell | CardKind::Spell)
    }
    pub fn is_trinket(self) -> bool {
        matches!(self, CardKind::TrinketLesser | CardKind::TrinketGreater)
    }
}

/// Pool membership flags from rules/current_ruleset.json.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pools {
    pub minion: bool,
    pub tier7: bool,
    pub hero: bool,
    pub spell: bool,
    pub trinket: bool,
    /// Timewarp minions reachable by effects (Minor = Tier 3, Major = Tier 5).
    pub timewarp: bool,
}

#[derive(Clone, Debug)]
pub struct CardDef {
    pub cid: CardId,
    pub id: String,
    pub dbf: u32,
    pub kind: CardKind,
    pub name: String,
    pub name_zh: String,
    pub tier: u8,
    pub atk: i32,
    pub hp: i32,
    pub armor: i32,
    pub cost: i32,
    pub races: Races,
    /// Associated minion types (trinket offers; bundle `lobby_or_offer_association`).
    pub assoc: Races,
    /// Only in lobbies with one of these types (hsdata tag 4757: the Aberration subset of
    /// spells, trinkets and heroes). NONE = no requirement.
    pub lobby_req: Races,
    pub kw: Kw,
    pub mech: Mech,
    pub golden: Option<CardId>,
    pub normal: Option<CardId>,
    pub pools: Pools,
    pub text: String,
    pub text_zh: String,
    /// Raw client IS_BACON_POOL_MINION value (0 = absent).
    pub pool_tag: u8,
    /// Explicitly reachable from current pool roots (tokens, generated cards...).
    pub reachable: bool,
    pub hero_power: Option<CardId>,
    /// Spellcraft minion: the temporary spell it gives (BACON_SPELLCRAFT_ID).
    pub spellcraft: Option<CardId>,
    /// A Spellcraft spell (spell school SPELLCRAFT): temporary, discarded at end of turn.
    pub spellcraft_spell: bool,
    /// Quest progress goal (QUEST_PROGRESS_TOTAL); also counters of some rewards/minions.
    pub quest_goal: i32,
    /// Quest Reward: the card it refers to ("Get a copy of X"; BACON_CARD_DBID_REWARD).
    pub reward_card: Option<CardId>,
    /// Hero: its Buddy minion.
    pub buddy: Option<CardId>,
    /// Darkmoon Prize tier (1-4; 0 = not a prize).
    pub prize_tier: u8,
    /// Timewarp offers: the types this card is tied to (hsdata BACON_SUBSET_* tags; not
    /// always the minion's own types), its offer weight in percent, and the warband size
    /// it needs.
    pub tw_types: Races,
    pub tw_weight: u32,
    pub tw_min_minions: u8,
    /// Dark Gift offer window (first turn, last turn inclusive; None = open ended).
    pub window: Option<(u8, Option<u8>)>,
}

impl CardDef {
    pub fn is_golden(&self) -> bool {
        self.normal.is_some()
    }
    pub fn is_minion(&self) -> bool {
        self.kind == CardKind::Minion
    }
}

#[derive(Deserialize)]
struct RawDb {
    meta: RawMeta,
    cards: Vec<RawCard>,
}

#[derive(Deserialize)]
pub struct RawMeta {
    pub client_version: String,
    pub server_patch: String,
}

#[derive(Deserialize)]
struct RawCard {
    id: String,
    dbf: u32,
    kind: String,
    name: String,
    name_zh: String,
    tier: u8,
    atk: i32,
    hp: i32,
    armor: i32,
    cost: i32,
    races: Vec<String>,
    #[serde(default)]
    assoc: Vec<String>,
    #[serde(default)]
    lobby_req: Vec<String>,
    keywords: Vec<String>,
    golden: String,
    normal: String,
    pools: Vec<String>,
    text: String,
    #[serde(default)]
    text_zh: String,
    #[serde(default)]
    pool_tag: u8,
    #[serde(default)]
    reachable: bool,
    #[serde(default)]
    hero_power: String,
    #[serde(default)]
    spellcraft: String,
    #[serde(default)]
    spellcraft_spell: bool,
    #[serde(default)]
    quest_goal: i32,
    #[serde(default)]
    reward_card: String,
    #[serde(default)]
    buddy: String,
    #[serde(default)]
    prize_tier: u8,
    #[serde(default)]
    tw_types: Vec<String>,
    #[serde(default)]
    tw_weight: Option<u32>,
    #[serde(default)]
    tw_min_minions: u8,
    #[serde(default)]
    window: Option<(Option<u8>, Option<u8>)>,
}

pub struct CardDb {
    pub client_version: String,
    pub server_patch: String,
    /// A hash of the card ids in table order. A `CardId` is a position in this table, so a
    /// saved game is only good for the table it was written with (`Game::check_loaded`).
    pub fingerprint: u64,
    /// The old `u16` CardId layout fingerprints of this table's first 1 to 4,096 cards: a save
    /// written with an earlier table in that layout loads (its ids moved, `Game::from_json`)
    /// when that table is a prefix of this one, as patch overlays only append cards. Sorted.
    legacy_prefixes: Vec<u64>,
    cards: Vec<CardDef>,
    by_id: FxMap<String, CardId>,
}

/// Layout tag hashed into `CardDb::fingerprint` (see `CardId`).
const CARD_ID_LAYOUT: &str = "cardid-u32-i16";

const CARDS_JSON: &str = include_str!("../data/cards.json");

static DB: OnceLock<CardDb> = OnceLock::new();

/// Global card database (parsed once on first use).
pub fn db() -> &'static CardDb {
    DB.get_or_init(|| CardDb::parse(CARDS_JSON))
}

impl CardDb {
    fn parse(json: &str) -> CardDb {
        let raw: RawDb = serde_json::from_str(json).expect("cards.json parses");
        assert!(
            raw.cards.len() <= CardId::BASE_MASK as usize + 1,
            "card table exceeds the reviewed CardId instance layout"
        );
        let mut by_id = FxMap::with_capacity_and_hasher(raw.cards.len(), Default::default());
        for (i, c) in raw.cards.iter().enumerate() {
            by_id.insert(c.id.clone(), CardId(i as u32));
        }
        let lookup = |s: &str| {
            if s.is_empty() {
                None
            } else {
                by_id.get(s).copied()
            }
        };
        let cards = raw
            .cards
            .iter()
            .enumerate()
            .map(|(i, c)| {
                let mut kw = Kw::NONE;
                let mut mech = Mech(0);
                for k in &c.keywords {
                    kw.set(Kw::from_name(k));
                    mech.0 |= Mech::from_name(k).0;
                }
                if c.text.contains("Activate (") {
                    mech.0 |= Mech::ACTIVATE.0;
                }
                let mut races = Races::NONE;
                for r in &c.races {
                    races = races.union(Races::from_name(r));
                }
                let mut assoc = Races::NONE;
                for r in &c.assoc {
                    assoc = assoc.union(Races::from_name(r));
                }
                CardDef {
                    cid: CardId(i as u32),
                    id: c.id.clone(),
                    dbf: c.dbf,
                    kind: CardKind::parse(&c.kind),
                    name: c.name.clone(),
                    name_zh: c.name_zh.clone(),
                    tier: c.tier,
                    atk: c.atk,
                    hp: c.hp,
                    armor: c.armor,
                    cost: c.cost,
                    races,
                    assoc,
                    lobby_req: c
                        .lobby_req
                        .iter()
                        .fold(Races::NONE, |a, r| a.union(Races::from_name(r))),
                    kw,
                    mech,
                    golden: lookup(&c.golden),
                    normal: lookup(&c.normal),
                    pools: Pools {
                        minion: c.pools.iter().any(|p| p == "minion"),
                        tier7: c.pools.iter().any(|p| p == "tier7"),
                        hero: c.pools.iter().any(|p| p == "hero"),
                        spell: c.pools.iter().any(|p| p == "spell"),
                        trinket: c.pools.iter().any(|p| p == "trinket"),
                        timewarp: c.pools.iter().any(|p| p == "timewarp"),
                    },
                    text: c.text.clone(),
                    text_zh: c.text_zh.clone(),
                    pool_tag: c.pool_tag,
                    reachable: c.reachable,
                    hero_power: lookup(&c.hero_power),
                    spellcraft: lookup(&c.spellcraft),
                    spellcraft_spell: c.spellcraft_spell,
                    quest_goal: c.quest_goal,
                    reward_card: lookup(&c.reward_card),
                    buddy: lookup(&c.buddy),
                    prize_tier: c.prize_tier,
                    tw_types: c
                        .tw_types
                        .iter()
                        .fold(Races::NONE, |a, r| a.union(Races::from_name(r))),
                    tw_weight: c.tw_weight.unwrap_or(100),
                    tw_min_minions: c.tw_min_minions,
                    window: c.window.map(|(a, b)| (a.unwrap_or(0), b)),
                }
            })
            .collect();
        // FNV-1a over the CardId layout tag and the ids, each followed by a separator. The
        // tag makes saves written with the old u16 layout (marks in bits 12-15) fail
        // `Game::check_loaded` even when the table itself is unchanged.
        let fnv = |tag: Option<&str>| {
            let mut h = 0xcbf2_9ce4_8422_2325u64;
            let ids = raw.cards.iter().map(|c| c.id.as_str());
            for s in tag.into_iter().chain(ids) {
                for b in s.bytes().chain(std::iter::once(0)) {
                    h = (h ^ b as u64).wrapping_mul(0x0100_0000_01b3);
                }
            }
            h
        };
        let fingerprint = fnv(Some(CARD_ID_LAYOUT));
        let mut legacy_prefixes = Vec::with_capacity(raw.cards.len().min(0x1000));
        let mut h = 0xcbf2_9ce4_8422_2325u64;
        for c in raw.cards.iter().take(0x1000) {
            for b in c.id.bytes().chain(std::iter::once(0)) {
                h = (h ^ b as u64).wrapping_mul(0x0100_0000_01b3);
            }
            legacy_prefixes.push(h);
        }
        legacy_prefixes.sort_unstable();
        CardDb {
            client_version: raw.meta.client_version,
            server_patch: raw.meta.server_patch,
            fingerprint,
            legacy_prefixes,
            cards,
            by_id,
        }
    }

    pub fn len(&self) -> usize {
        self.cards.len()
    }

    /// Whether a save's `card_table` is this table, or a prefix of it, in the old `u16` CardId
    /// layout (0: a state from before the field, also written with that layout).
    pub fn is_legacy_table(&self, card_table: u64) -> bool {
        card_table == 0 || self.legacy_prefixes.binary_search(&card_table).is_ok()
    }

    /// The old-layout fingerprint of this table's first `n` cards (1 to 4,096).
    pub fn legacy_prefix_fingerprint(&self, n: usize) -> Option<u64> {
        if n == 0 || n > self.cards.len().min(0x1000) {
            return None;
        }
        let mut h = 0xcbf2_9ce4_8422_2325u64;
        for c in &self.cards[..n] {
            for b in c.id.bytes().chain(std::iter::once(0)) {
                h = (h ^ b as u64).wrapping_mul(0x0100_0000_01b3);
            }
        }
        Some(h)
    }
    pub fn is_empty(&self) -> bool {
        self.cards.is_empty()
    }
    pub fn get(&self, c: CardId) -> &CardDef {
        &self.cards[c.idx()]
    }
    pub fn try_get(&self, c: CardId) -> Option<&CardDef> {
        self.cards.get(c.idx())
    }
    pub fn find(&self, id: &str) -> Option<CardId> {
        self.by_id.get(id).copied()
    }
    /// Lookup by string id; panics with the id on a typo (scripts use this).
    pub fn id(&self, id: &str) -> CardId {
        self.find(id)
            .unwrap_or_else(|| panic!("card id not in database: {id}"))
    }
    pub fn iter(&self) -> impl Iterator<Item = &CardDef> {
        self.cards.iter()
    }
    /// Golden form of a card if it has one (identity otherwise).
    pub fn golden_of(&self, c: CardId) -> CardId {
        self.get(c).golden.unwrap_or(c)
    }
    /// Normal form of a card (identity for non-golden cards).
    pub fn normal_of(&self, c: CardId) -> CardId {
        self.get(c).normal.unwrap_or(c)
    }
}

/// Convenience: `cid("BG25_001")`.
pub fn cid(id: &str) -> CardId {
    db().id(id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_and_links_golden() {
        let d = db();
        assert!(d.len() > 3000);
        assert_eq!(d.client_version, crate::GAME_VERSION);
        let rider = d.id("BG25_001");
        let def = d.get(rider);
        assert_eq!((def.tier, def.atk, def.hp), (1, 2, 1));
        assert!(def.kw.has(Kw::TAUNT) && def.kw.has(Kw::REBORN));
        assert!(def.races.contains(Races::UNDEAD));
        assert!(def.pools.minion);
        let g = d.golden_of(rider);
        assert_ne!(g, rider);
        assert_eq!(d.normal_of(g), rider);
        assert_eq!(d.get(g).atk, 4);
    }

    #[test]
    fn pool_counts_match_current_ruleset() {
        // Build 260263 and December 11 server bans.
        let d = db();
        assert_eq!(d.iter().filter(|c| c.pools.minion).count(), 240);
        assert_eq!(d.iter().filter(|c| c.pools.hero).count(), 118);
        assert_eq!(d.iter().filter(|c| c.pools.spell).count(), 75);
        assert_eq!(d.iter().filter(|c| c.pools.trinket).count(), 213);
    }

    #[test]
    fn all_races_sentinel() {
        let paradox = db().get(db().id("BG36_360t3"));
        assert_eq!(paradox.races, Races::ALL);
    }

    #[test]
    fn card_ids_past_4096_keep_their_instance_marks() {
        // Indices from 4,096 up used to collide with the instance marks (bits 12-15).
        for idx in [0u32, 4095, 4096, 5000, CardId::BASE_MASK] {
            let c = CardId(idx);
            assert_eq!(c.copy(), c.instance(1));
            for ordinal in 0..CardId::INSTANCES {
                let m = c.instance(ordinal);
                assert_eq!(m.base(), c);
                assert_eq!(m.idx(), idx as usize);
                assert_eq!(m.instance_ordinal(), ordinal);
                // Stored as `id + 1` in i32 card data and counters.
                assert!(i32::try_from(m.0 + 1).is_ok());
            }
        }
        assert_eq!(CardId(5000).instance(0), CardId(5000));
    }
}
