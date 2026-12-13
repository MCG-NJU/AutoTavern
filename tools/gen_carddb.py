"""Generate the engine card database from the versioned snapshot and overlays.

Output: crates/taverngym/data/cards.json (embedded into the Rust engine at compile time).
Run:    python tools/gen_carddb.py          (write)
        python tools/gen_carddb.py --check  (exit 1 if the committed file is stale)

The default build uses tools/snapshots/cards_37.0.2.json.gz and all later overlays.
Use either option to choose a different base table.
  --bundle DIR (or TAVERNGYM_BUNDLE): build from the read-only resource bundle, then apply
      the overlays starting at 37.0.2.
  --base FILE: start from an already generated table (normally the committed cards.json)
      and apply only the given overlays on top. No bundle is needed; this is how patches
      after 37.0.2 are added.
  --overlay FILE (repeatable) replaces the default overlay list, applied in order.

An overlay may carry `new_cards`: complete card entries for ids the base table does not
have. They are appended after every existing card, in overlay order, so the index (CardId)
of every existing card stays the same. Re-applying an overlay to its own output is a no-op:
a `new_cards` id that is already in the table is updated in place.

Only game-relevant categories are exported; enchantments, cosmetics, anomalies and quest
objects stay in the bundle. Pool membership comes from rules/current_ruleset.json and the
current views -- never from the raw catalogue alone.

An overlay can use `renames` to resolve provisional ids in place before other edits.
Link fields such as `golden` and `normal` use the new ids in the same overlay.
"""

import copy
import gzip
import json
import os
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
BUNDLE = Path(os.environ.get("TAVERNGYM_BUNDLE", ROOT / "content_pack"))
OUT = ROOT / "crates" / "taverngym" / "data" / "cards.json"
# Patch overlay (37.0.2) on top of the read-only 253216 / 36.6.1 resource pack.
OVERLAY = ROOT / "tools" / "overlays" / "37.0.2.json"
SNAPSHOT = ROOT / "tools" / "snapshots" / "cards_37.0.2.json.gz"
PATCHES = [OVERLAY.with_name(name) for name in ("37.2.json", "37.2.manual.json", "37.2.2.json")]
OVERLAYS = [OVERLAY, *PATCHES]
# CardId keeps the table index in its low 16 bits (crates/taverngym/src/cards.rs).
MAX_CARDS = 1 << 16

KINDS = {
    "minion": "minion",
    "tavern_spell": "tavern_spell",
    "special_spell": "spell",
    "hero": "hero",
    "hero_power": "hero_power",
    "trinket": "trinket",
    "dark_gift": "dark_gift",
    "quest_or_quest_carrier": "quest",
    "quest_reward": "quest_reward",
}
RACES = ["BEAST", "DEMON", "DRAGON", "ELEMENTAL", "MECHANICAL", "MURLOC", "PIRATE",
         "QUILBOAR", "UNDEAD", "ABERRATION", "NAGA", "ALL"]
TAG_RE = re.compile(r"<[^>]+>")


def clean(text):
    t = TAG_RE.sub("", text or "").replace("[x]", "").replace("\xa0", " ")
    # A hyphenated word broken over two lines ("highest-\nAttack") is joined back with a
    # single space, any other line break becomes a space; runs of spaces collapse.
    t = t.replace("-\n", "- ").replace("\n", " ")
    return re.sub(r" {2,}", " ", t).strip()


def split_variants(text):
    """Card texts with a progress counter come as two variants glued together with the
    counter's value: "A (3 left!)3A (Done!)". Returns [first, second] ("" when single)."""
    if text.count("@") == 1:
        first, second = text.split("@", 1)
        return [first.strip(), second.strip()]
    head = text[:5]
    for m in re.finditer(r"\d+", text):
        # The second variant may itself start with a digit ("...2" + "2回合后...").
        for cut in range(m.end(), m.start(), -1):
            if m.start() >= 8 and text[cut:cut + 5] == head:
                return [text[:m.start()].strip(), text[cut:].strip()]
    return [text, ""]


def set_texts(c):
    """Split glued variants of `text` / `text_zh` into the shown text and `text_alt*`. The
    Chinese variant shown is the one whose numbers match the English text."""
    en, en_alt = split_variants(c["text"])
    zh, zh_alt = split_variants(c.get("text_zh") or "")
    nums = lambda t: re.findall(r"\d+", t)
    if zh_alt and nums(zh) != nums(en) and nums(zh_alt) == nums(en):
        zh, zh_alt = zh_alt, zh
    if zh_alt == zh:
        zh_alt = ""
    c["text"], c["text_zh"] = en, zh
    for k, v in (("text_alt", en_alt), ("text_alt_zh", zh_alt)):
        if v:
            c[k] = v
        else:
            c.pop(k, None)


def text_keywords(kind, kws, text):
    """Mechanic labels the bundle tags miss (a minion whose text has "Start of Combat:")."""
    kws = set(kws)
    if kind == "minion" and "Start of Combat:" in text:
        kws.add("START_OF_COMBAT")
    return sorted(kws)


def load_json(rel):
    return json.loads((BUNDLE / rel).read_text(encoding="utf-8"))


def build():
    catalogue = {}
    with open(BUNDLE / "data" / "catalogue.jsonl", encoding="utf-8") as f:
        for line in f:
            o = json.loads(line)
            catalogue[o["id"]] = o

    spell_school = {}
    pool_tag = {}
    quest_goal = {}  # QUEST_PROGRESS_TOTAL (base quest / reward progress goal)
    prize_tier = {}  # BATTLEGROUNDS_DARKMOON_PRIZE_TURN (Darkmoon Prize tier 1-4)
    reward_dbf = {}  # BACON_CARD_DBID_REWARD: the card a Quest Reward refers to
    with open(BUNDLE / "data" / "raw_selected_entities.jsonl", encoding="utf-8") as f:
        for line in f:
            o = json.loads(line)
            s = (o.get("enUS") or {}).get("spellSchool")
            if s:
                spell_school[o["id"]] = s
            pt = ((o.get("xml") or {}).get("tags") or {}).get("BATTLEGROUNDS_DARKMOON_PRIZE_TURN")
            if pt:
                prize_tier[o["id"]] = pt
            rd = ((o.get("xml") or {}).get("tags") or {}).get("BACON_CARD_DBID_REWARD")
            if rd:
                reward_dbf[o["id"]] = rd
            q = ((o.get("xml") or {}).get("tags") or {}).get("QUEST_PROGRESS_TOTAL")
            if q is not None:
                quest_goal[o["id"]] = q
            t = ((o.get("xml") or {}).get("tags") or {}).get("IS_BACON_POOL_MINION")
            if t is not None:
                pool_tag[o["id"]] = t
    reachable = set(load_json("data/views/explicit_reachable_from_current_roots.json")["ids"])

    ruleset = load_json("rules/current_ruleset.json")
    trinket_rules = load_json("rules/trinket_offering.json")
    gift_rules = load_json("rules/dark_gift_offering.json")

    pools = {
        "minion": set(ruleset["regular_pool_candidate_ids"]),
        "tier7": set(ruleset["tier7_special_ids"]),
        "hero": set(ruleset["hero_candidate_ids"]),
        "spell": set(ruleset["spell_candidate_ids"]),
        "trinket": set(trinket_rules["candidate_ids"]) - set(trinket_rules["temporary_ban_ids"]),
        # Timewarp minions that effects can still reach (Minor = Tier 3, Major = Tier 5):
        # not rotated-out Naga, not temporarily banned.
        "timewarp": set(load_json("data/views/timewarp_all_assets.json")["ids"])
        - set(load_json("data/views/naga_rotation_excluded.json")["ids"])
        - set(load_json("data/views/temporary_bans.json")["ids"]),
    }
    gift_windows = {}
    for g in gift_rules["gifts"]:
        w = g.get("offer_window") or {}
        gift_windows[g["card_id"]] = [
            w.get("minimum_effective_button_turn") or w.get("minimum_turn_raw"),
            w.get("maximum_turn_raw"),
        ]
    hero_power_of = {}
    buddy_of = {}  # hero -> its Buddy minion
    spellcraft_of = {}  # Spellcraft minion -> its temporary spell (BACON_SPELLCRAFT_ID)
    for o in catalogue.values():
        for r in o["relationships"]:
            if r["relation"] == "hero_power" and r["from"] == o["id"]:
                hero_power_of.setdefault(o["id"], r["to"])
            if r["relation"] == "buddy" and r["from"] == o["id"]:
                buddy_of.setdefault(o["id"], r["to"])
            if r["relation"] == "spellcraft_spell" and r["from"] == o["id"]:
                spellcraft_of.setdefault(o["id"], r["to"])

    dbf_to_id = {o["dbf_id"]: o["id"] for o in catalogue.values()}
    cards = []
    for cid, o in catalogue.items():
        kind = KINDS.get(o["category"])
        if kind is None:
            continue
        stats = o.get("stats") or {}
        cost = (o.get("cost") or {}).get("current_intended")
        if kind == "trinket":
            school = spell_school.get(cid, "")
            kind = "trinket_greater" if school == "GREATER_TRINKET" else "trinket_lesser"
        in_pool = []
        for name, ids in pools.items():
            if cid in ids:
                in_pool.append(name)
        entry = {
            "id": cid,
            "dbf": o["dbf_id"],
            "kind": kind,
            "name": o["name"].get("enUS") or cid,
            "name_zh": o["name"].get("zhCN") or "",
            "tier": o.get("tier") or 0,
            "atk": stats.get("attack") or 0,
            "hp": stats.get("health") or 0,
            "armor": stats.get("armor") or 0,
            "cost": cost if isinstance(cost, int) else 0,
            "races": [r for r in o.get("race") or [] if r in RACES],
            # Offer association (trinkets): battlegroundsAssociatedRaces.
            "assoc": [r for r in o.get("associated_races") or [] if r in RACES],
            "keywords": text_keywords(
                kind,
                o.get("keywords") or [],
                clean((o.get("text_current_intended") or {}).get("enUS")),
            ),
            "golden": o.get("golden_id") or "",
            "normal": o.get("normal_id") or "",
            "pools": in_pool,
            "text": clean((o.get("text_current_intended") or {}).get("enUS")),
            "text_zh": clean((o.get("text_current_intended") or {}).get("zhCN")),
            # Raw client IS_BACON_POOL_MINION value (0 = absent, 1 = normal; see RulesConfig).
            "pool_tag": pool_tag.get(cid, 0),
            # Explicitly reachable from current pool roots (tokens, generated cards...).
            "reachable": cid in reachable,
        }
        if kind == "hero":
            entry["hero_power"] = hero_power_of.get(cid, "")
            entry["buddy"] = buddy_of.get(cid, "")
        if cid in prize_tier:
            entry["prize_tier"] = prize_tier[cid]
        if cid in reward_dbf:
            entry["reward_card"] = dbf_to_id.get(reward_dbf[cid], "")
        if cid in quest_goal:
            entry["quest_goal"] = quest_goal[cid]
        if spell_school.get(cid) == "SPELLCRAFT":
            entry["spellcraft_spell"] = True
        if cid in spellcraft_of:
            entry["spellcraft"] = spellcraft_of[cid]
        if kind == "dark_gift":
            entry["window"] = gift_windows.get(cid, [None, None])
        cards.append(entry)
    cards.sort(key=lambda c: c["id"])
    meta = {
        "client_version": ruleset["client_version"],
        "server_patch": ruleset["server_patch"],
        "source": "content pack of client 253216 / 36.6.1 (generated by tools/gen_carddb.py)",
        "count": len(cards),
    }
    return {"meta": meta, "cards": cards}


def render(db):
    # One card per line: diff-friendly and still compact.
    lines = ['{"meta":' + json.dumps(db["meta"], ensure_ascii=False) + ',"cards":[']
    body = [json.dumps(c, ensure_ascii=False, separators=(",", ":")) for c in db["cards"]]
    lines.append(",\n".join(body))
    lines.append("]}")
    return "\n".join(lines) + "\n"


CARD_KINDS = {"minion", "tavern_spell", "spell", "hero", "hero_power", "trinket_lesser",
              "trinket_greater", "dark_gift", "quest", "quest_reward"}
POOLS = {"minion", "tier7", "hero", "spell", "trinket", "timewarp"}
# Fields a new card must spell out; the rest default as in the bundle build.
NEW_CARD_REQUIRED = ("id", "dbf", "kind", "name")
NEW_CARD_DEFAULTS = {
    "name_zh": "", "tier": 0, "atk": 0, "hp": 0, "armor": 0, "cost": 0, "races": [],
    "assoc": [], "keywords": [], "golden": "", "normal": "", "pools": [], "text": "",
    "text_zh": "", "pool_tag": 0, "reachable": False,
}
TEXT_FIELDS = ("text", "text_zh")


class OverlayError(Exception):
    pass


def new_card_entry(card):
    """A complete table entry for an overlay's `new_cards` item, in the bundle build's key
    order (one card per line in cards.json, so the order shows in diffs)."""
    missing = [k for k in NEW_CARD_REQUIRED if k not in card]
    if missing:
        raise OverlayError(f"new card {card.get('id', '?')}: missing {', '.join(missing)}")
    entry = {k: card[k] for k in NEW_CARD_REQUIRED}
    for k, v in NEW_CARD_DEFAULTS.items():
        # Copied: the defaults' lists must not be shared between cards.
        entry[k] = copy.deepcopy(card.get(k, v))
    for k, v in card.items():
        if k not in entry:
            entry[k] = copy.deepcopy(v)
    if "minion" in entry["pools"] and "pool_tag" not in card:
        entry["pool_tag"] = 1
    entry["keywords"] = text_keywords(entry["kind"], entry["keywords"], entry["text"])
    return entry


def apply_overlay(db, overlay, touched=None):
    """Apply a patch overlay (tools/overlays/*.json) on top of a table: new cards (appended),
    per-card field changes, pool changes, gift windows. Ids whose text needs splitting into
    variants (new cards, changed texts) are added to `touched`."""
    if touched is None:
        touched = set()
    cards = db["cards"]
    by_id = {c["id"]: c for c in cards}
    # Resolve preview ids without changing numeric card indices or their order.
    for old, new in overlay.get("renames", {}).items():
        if old not in by_id:
            if new in by_id:
                continue  # Already applied.
            raise OverlayError(f"renames: unknown card id {old}")
        if new in by_id:
            raise OverlayError(f"renames: duplicate card id {new}")
        entry = by_id.pop(old)
        entry["id"] = new
        by_id[new] = entry
        if old in touched:
            touched.remove(old)
            touched.add(new)
    for card in overlay.get("new_cards", []):
        entry = new_card_entry(card)
        cid = entry["id"]
        if cid in by_id:
            # Re-applied to its own output: update in place, keep the index.
            by_id[cid].clear()
            by_id[cid].update(entry)
        else:
            cards.append(entry)
            by_id[cid] = entry
        touched.add(cid)

    def card(cid, where):
        if cid not in by_id:
            raise OverlayError(f"{where}: unknown card id {cid} (add it under new_cards)")
        return by_id[cid]

    for cid, fields in overlay.get("cards", {}).items():
        c = card(cid, "cards")
        for k, v in fields.items():
            if k == "keywords_add":
                c["keywords"] = sorted(set(c["keywords"]) | set(v))
            elif k == "keywords_remove":
                c["keywords"] = sorted(set(c["keywords"]) - set(v))
            else:
                c[k] = v
            if k in TEXT_FIELDS:
                touched.add(cid)
    for pool, ch in overlay.get("pools", {}).items():
        for cid in ch.get("add", []):
            c = card(cid, f"pools.{pool}.add")
            if pool not in c["pools"]:
                c["pools"].append(pool)
            if pool == "minion":
                c["pool_tag"] = 1
            c["reachable"] = True
            if c["golden"]:
                card(c["golden"], f"golden of {cid}")["reachable"] = True
        for cid in ch.get("remove", []):
            c = card(cid, f"pools.{pool}.remove")
            c["pools"] = [x for x in c["pools"] if x != pool]
            if pool == "minion":
                c["pool_tag"] = 0
    db["meta"].update(overlay.get("meta", {}))
    return db


def validate(db):
    """Checks the engine relies on (cards.rs parses the table and links forms by id)."""
    cards = db["cards"]
    errors = []
    if len(cards) > MAX_CARDS:
        errors.append(f"{len(cards)} cards exceed the CardId limit of {MAX_CARDS}")
    by_id = {}
    for i, c in enumerate(cards):
        cid = c.get("id", f"#{i}")
        if cid in by_id:
            errors.append(f"{cid}: duplicate id")
        by_id[cid] = c
    for c in cards:
        cid = c["id"]
        if c["kind"] not in CARD_KINDS:
            errors.append(f"{cid}: unknown kind {c['kind']!r}")
        for field in ("races", "assoc", "lobby_req", "tw_types"):
            bad = [r for r in c.get(field, []) if r not in RACES]
            if bad:
                errors.append(f"{cid}: unknown {field} {bad}")
        bad = [p for p in c["pools"] if p not in POOLS]
        if bad:
            errors.append(f"{cid}: unknown pools {bad}")
        for link, back in (("golden", "normal"), ("normal", "golden")):
            other = c.get(link)
            if not other:
                continue
            if other not in by_id:
                errors.append(f"{cid}: {link} form {other} is not in the table")
            elif by_id[other].get(back) != cid:
                errors.append(f"{cid}: {link} form {other} does not link back")
    if errors:
        raise OverlayError("invalid card table:\n  " + "\n  ".join(errors))
    db["meta"]["count"] = len(cards)
    return db


def load_base(path):
    raw = Path(path).read_bytes()
    db = json.loads(gzip.decompress(raw) if str(path).endswith(".gz") else raw)
    if not isinstance(db.get("cards"), list) or "meta" not in db:
        raise OverlayError(f"{path} is not a generated card table")
    return db


def finish(db, only=None):
    """Split glued text variants: every card for a bundle build, only `only` otherwise (the
    base table's texts are already split)."""
    for c in db["cards"]:
        if only is None or c["id"] in only:
            set_texts(c)
    return db


def arg_values(argv, flag):
    out = []
    for i, a in enumerate(argv):
        if a == flag:
            if i + 1 >= len(argv):
                sys.exit(f"{flag} needs a value")
            out.append(argv[i + 1])
    return out


def generate(argv):
    """The table text for these arguments (see the module docstring)."""
    global BUNDLE
    overlays = [Path(p) for p in arg_values(argv, "--overlay")]
    base = arg_values(argv, "--base")
    if not base and "--bundle" not in argv and "TAVERNGYM_BUNDLE" not in os.environ:
        base = [SNAPSHOT]
    if base:
        db = load_base(base[-1])
        # A resolved table no longer contains the preview ids. Replaying the
        # preview on it would append those provisional cards a second time.
        if not overlays:
            patch = db["meta"].get("server_patch")
            overlays = PATCHES[-1:] if patch in ("37.2", "37.2.2") else PATCHES
        touched = set()
        for path in overlays:
            db = apply_overlay(db, json.loads(path.read_text(encoding="utf-8")), touched)
        db = finish(db, only=touched)
    else:
        if "--bundle" in argv:
            BUNDLE = Path(arg_values(argv, "--bundle")[-1])
        if not (BUNDLE / "data" / "catalogue.jsonl").is_file():
            sys.exit(
                f"no resource bundle at {BUNDLE} (pass --bundle DIR, set TAVERNGYM_BUNDLE, "
                "or start from a generated table with --base FILE)"
            )
        db = build()
        for path in overlays or OVERLAYS:
            db = apply_overlay(db, json.loads(path.read_text(encoding="utf-8")))
        db = finish(db)
    return render(validate(db))


def main():
    argv = sys.argv[1:]
    out = Path(arg_values(argv, "--out")[-1]) if "--out" in argv else OUT
    try:
        text = generate(argv)
    except OverlayError as e:
        sys.exit(str(e))
    if "--check" in argv:
        if not out.exists() or out.read_text(encoding="utf-8") != text:
            print(f"{out} is stale; run python tools/gen_carddb.py")
            sys.exit(1)
        print("cards.json up to date")
        return
    out.write_text(text, encoding="utf-8")
    print(f"wrote {out} ({len(text) // 1024} KiB, {text.count(chr(10)) - 2} cards)")


if __name__ == "__main__":
    main()
