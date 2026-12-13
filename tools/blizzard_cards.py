"""Battlegrounds card data from the official card library (hearthstone.blizzard.com).

The card library page (https://hearthstone.blizzard.com/<locale>/battlegrounds) loads its cards
from an unauthenticated JSON endpoint, `/<locale>/api/cards`. Before a patch reaches the client
data (HearthSim/hsdata), it already lists the new pool. This tool turns it into a patch overlay
for tools/gen_carddb.py:

    python tools/blizzard_cards.py fetch               # write tools/snapshots/blizzard.json
    python tools/blizzard_cards.py overlay             # write tools/overlays/37.2.json
    python tools/gen_carddb.py --base crates/taverngym/data/cards.json \\
        --overlay tools/overlays/37.2.json

`fetch` keeps only the fields the overlay uses, for every listed card and every card they point
to (Golden forms, Hero Powers, Buddies, tokens). `overlay` is offline: it compares the snapshot
with the committed table by database id (`dbf`) and writes stat, tier, cost and text changes,
pool membership, and `new_cards` for ids the table does not have.

The library has no card id strings ("BG34_123"). New cards get the provisional id `DBF_<dbf>`
until the client data with their real ids is available.
"""

import argparse
import collections
import copy
import gzip
import json
import re
import sys
import time
import urllib.parse
import urllib.request
from datetime import datetime, timezone
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
TABLE = ROOT / "crates" / "taverngym" / "data" / "cards.json"
# The 37.0.2 table the 37.2 overlay is built against (cards.json itself already has 37.2).
BASE = ROOT / "tools" / "snapshots" / "cards_37.0.2.json.gz"
SNAPSHOT = ROOT / "tools" / "snapshots" / "blizzard.json"
OVERLAY = ROOT / "tools" / "overlays" / "37.2.json"
# Pools whose library list applies the rotation and bans: their adds are taken as they are.
TRUSTED_ADDS = {"minion", "tier7"}
REVIEW = ROOT / "tools" / "overlays" / "37.2.review.json"
# The 37.2 patch notes of hsbg.cards: full card texts with the numbers the library leaves out.
NOTES_URL = "https://hsbg.cards/patch-notes/37.2"
NOTES = ROOT / "tools" / "snapshots" / "hsbg_37.2.json"
HOST = "https://hearthstone.blizzard.com"
# Locale of the table's `name` / `text`, and of `name_zh` / `text_zh`.
LOCALES = {"en": ("en-us", "en_US"), "zh": ("zh-cn", "zh_CN")}
# Library card types listed for Battlegrounds (`bgCardType`).
LISTS = ["minion", "spell", "hero", "timewarp", "trinket"]
KEEP = ("id", "cardTypeId", "minionTypeId", "multiTypeIds", "spellSchoolId", "attack", "health",
        "armor", "manaCost", "name", "text", "keywordIds", "childIds", "parentId")
KEEP_BG = ("tier", "hero", "duosOnly", "solosOnly", "upgradeId", "heroPowerId", "companionId")

# Library minion type ids (page metadata `minionTypes`).
TYPES = {11: "UNDEAD", 14: "MURLOC", 15: "DEMON", 17: "MECHANICAL", 18: "ELEMENTAL", 20: "BEAST",
         23: "PIRATE", 24: "DRAGON", 26: "ALL", 43: "QUILBOAR", 92: "NAGA", 126: "ABERRATION"}
# Library keyword ids (page metadata `keywords`) to the table's keyword names. 442 and 443
# (Resilient, Mission) are on the 37.2 cards but not yet in the page metadata.
KEYWORDS = {1: "TAUNT", 3: "DIVINE_SHIELD", 6: "STEALTH", 8: "BATTLECRY", 11: "WINDFURY",
            12: "DEATHRATTLE", 17: "IMMUNE", 21: "DISCOVER", 66: "MAGNETIC", 78: "REBORN",
            198: "AVENGE", 261: "VENOMOUS", 360: "BACON_RALLY", 442: "RESILIENT", 443: "MISSION"}
NEW_KEYWORDS = {"RESILIENT", "MISSION"}
TAG_RE = re.compile(r"<[^>]+>")


# ------------------------------------------------------------------------------------ fetch

def get(locale, params):
    path, loc = LOCALES[locale]
    query = urllib.parse.urlencode({"locale": loc, "gameMode": "battlegrounds", **params})
    req = urllib.request.Request(f"{HOST}/{path}/api/cards?{query}",
                                 headers={"User-Agent": "Mozilla/5.0", "Accept": "application/json"})
    for attempt in range(4):
        try:
            with urllib.request.urlopen(req, timeout=60) as r:
                return json.load(r)
        except OSError:
            if attempt == 3:
                raise
            time.sleep(2 ** attempt)


def trim(card):
    out = {k: card[k] for k in KEEP if k in card}
    bg = card.get("battlegrounds") or {}
    out["bg"] = {k: bg[k] for k in KEEP_BG if k in bg}
    return out


def refs(card):
    bg = card["bg"]
    ids = [bg.get(k) for k in ("upgradeId", "heroPowerId", "companionId")]
    return [i for i in ids + card.get("childIds", []) if i]


def fetch():
    cards = {loc: {} for loc in LOCALES}
    lists = {}
    for kind in LISTS:
        for loc in LOCALES:
            d = get(loc, {"bgCardType": kind, "pageSize": 1000})
            if d["pageCount"] != 1:
                sys.exit(f"{kind}: {d['cardCount']} cards on {d['pageCount']} pages")
            for c in d["cards"]:
                cards[loc][c["id"]] = trim(c)
            if loc == "en":
                lists[kind] = sorted(c["id"] for c in d["cards"])
    # Follow Golden forms, Hero Powers, Buddies and tokens.
    for _ in range(4):
        missing = sorted({i for c in cards["en"].values() for i in refs(c)} - set(cards["en"]))
        if not missing:
            break
        for loc in LOCALES:
            for k in range(0, len(missing), 50):
                d = get(loc, {"ids": ",".join(map(str, missing[k:k + 50])), "pageSize": 100})
                for c in d["cards"]:
                    cards[loc][c["id"]] = trim(c)
    snap = {
        "meta": {"source": f"{HOST}/<locale>/api/cards?gameMode=battlegrounds",
                 "fetched": datetime.now(timezone.utc).date().isoformat(), "locales": list(LOCALES)},
        "lists": lists,
        "cards": {str(i): {loc: cards[loc].get(i) for loc in LOCALES}
                  for i in sorted(cards["en"])},
    }
    SNAPSHOT.parent.mkdir(parents=True, exist_ok=True)
    SNAPSHOT.write_text(json.dumps(snap, ensure_ascii=False, separators=(",", ":")) + "\n",
                        encoding="utf-8")
    print(f"wrote {SNAPSHOT}: {len(snap['cards'])} cards, "
          + ", ".join(f"{k} {len(v)}" for k, v in lists.items()))


def parse_notes(page):
    """The cards of an hsbg.cards patch-notes page: name -> {section, tier, types, atk, hp,
    text} (`text` is the new text; changed cards list theirs as "old -> new")."""
    import html as h
    page = page.replace("<!-- -->", "")
    page = page[page.find("<h2>"):]
    plain = lambda x: h.unescape(TAG_RE.sub("", x)).strip()
    out = {}
    for head, body in re.findall(r"<section><h2>(.*?)</h2>(.*?)</section>", page, re.DOTALL):
        section = re.sub(r"\s*\(\d+\)$", "", plain(head))
        for li in re.findall(r"<li><strong>(.*?)(?=<li><strong>|$)", body, re.DOTALL):
            name = plain(re.match(r"(.*?)</strong>", li, re.DOTALL).group(1))
            head_line = plain(re.split(r"<(?:p|ul)>", li)[0].split("</strong>", 1)[-1])
            m = re.search(r"Tier (\d+)", head_line)
            stats = re.search(r"(\d+)/(\d+)\s*$", head_line)
            types = re.search(r"\(([^)]*)\)", head_line)
            card = {"section": section, "tier": int(m.group(1)) if m else None,
                    "types": types.group(1) if types else "",
                    "atk": int(stats.group(1)) if stats else None,
                    "hp": int(stats.group(2)) if stats else None}
            p = re.search(r"<p>(.*?)</p>", li, re.DOTALL)
            t = re.search(r"<em>Text</em>:(.*?)</li>", li, re.DOTALL)
            if p:
                card["text"] = plain(p.group(1))
            elif t and " → " in plain(t.group(1)):
                card["text"] = plain(t.group(1)).split(" → ", 1)[1]
            out.setdefault(name, card)
    return out


def notes():
    req = urllib.request.Request(NOTES_URL, headers={"User-Agent": "Mozilla/5.0"})
    with urllib.request.urlopen(req, timeout=60) as r:
        cards = parse_notes(r.read().decode("utf-8"))
    NOTES.write_text(json.dumps({"meta": {"source": NOTES_URL,
                                          "fetched": datetime.now(timezone.utc).date().isoformat()},
                                 "cards": cards}, ensure_ascii=False, indent=1) + "\n",
                     encoding="utf-8")
    print(f"wrote {NOTES}: {len(cards)} cards, {sum('text' in c for c in cards.values())} texts")


# ---------------------------------------------------------------------------------- overlay

def clean(text):
    t = TAG_RE.sub("", text or "").replace("[x]", "").replace("\xa0", " ")
    t = t.replace("-\n", "- ").replace("\n", " ")
    return plurals(re.sub(r" {2,}", " ", t).strip())


def plurals(text):
    """"1 extra Tavern (spell, spells)" -> "1 extra Tavern spell": the library writes both forms
    where the client picks one by a number; a number a few words before decides."""
    def pick(m):
        n = re.findall(r"\d+", m.group(1))
        if not n:
            return m.group(0)
        return m.group(1) + (m.group(2) if n[-1] == "1" else m.group(3))
    return re.sub(r"(\d+(?: [\w'-]+){0,3} )\((\w+), ?(\w+)\)", pick, text)


def keywords_of(c, kind, text):
    kws = {KEYWORDS[k] for k in c.get("keywordIds", []) if k in KEYWORDS}
    if kind == "minion" and "Start of Combat:" in text:
        kws.add("START_OF_COMBAT")
    if kind == "minion" and ("At the end of your turn" in text or "End of Turn" in text):
        kws.add("END_OF_TURN_TRIGGER")
    return sorted(kws)


def races_of(c):
    ids = [c.get("minionTypeId")] + list(c.get("multiTypeIds") or [])
    return sorted({TYPES[i] for i in ids if i in TYPES})


class Overlay:
    def __init__(self, snap, table, notes_snap=None):
        self.snap = snap
        self.cards = table["cards"]
        self.by_dbf = {c["dbf"]: c for c in self.cards}
        self.by_id = {c["id"]: c for c in self.cards}
        self.lib = {int(k): v for k, v in snap["cards"].items()}
        # A pool minion whose Golden form the library does not publish yet gets one made up:
        # double stats, the normal text (Scaled Sovereign).
        self.made_up_goldens = {}
        for dbf in snap["lists"]["minion"]:
            card = self.lib[dbf]
            up = card["en"]["bg"].get("upgradeId")
            if up and up not in self.lib:
                gold = copy.deepcopy(card)
                for loc in gold.values():
                    if loc:
                        loc["id"] = up
                        loc["attack"], loc["health"] = 2 * loc["attack"], 2 * loc["health"]
                        loc["bg"].pop("upgradeId", None)
                self.lib[up] = gold
                self.made_up_goldens[up] = dbf
        self.kind_of_type = self.learn_kinds()
        # Patch-note texts by card name (normal forms only), for library texts with gaps.
        self.notes = {n: c["text"] for n, c in (notes_snap or {}).get("cards", {}).items()
                      if c.get("text")}
        self.goldens = set(self.golden_pairs().values())
        # Texts taken from the patch notes, by card id.
        self.filled = {}
        self.renumbered_zh = {}
        self.dropped_zh = {}
        # Texts with numbers left out, by card id: not applied (see changes()).
        self.review = {}
        # Pool adds of known cards not applied, by pool (see build()).
        self.held_adds = {}

    def learn_kinds(self):
        """The table kind each library card type has for known cards (timewarp cards and
        trinkets share a type: told apart by stats and spell school)."""
        votes = collections.defaultdict(collections.Counter)
        for dbf, c in self.lib.items():
            if dbf in self.by_dbf:
                votes[self.key(c["en"])][self.by_dbf[dbf]["kind"]] += 1
        return {k: v.most_common(1)[0][0] for k, v in votes.items()}

    @staticmethod
    def key(c):
        return (c["cardTypeId"], "attack" in c, c.get("spellSchoolId"))

    def cid(self, dbf):
        known = self.by_dbf.get(dbf)
        return known["id"] if known else f"DBF_{dbf}"

    def golden_pairs(self):
        """normal dbf -> golden dbf, from `upgradeId`."""
        return {dbf: c["en"]["bg"]["upgradeId"] for dbf, c in self.lib.items()
                if c["en"]["bg"].get("upgradeId") in self.lib}

    def pools(self):
        lists = self.snap["lists"]
        gold = self.golden_pairs()
        solo = lambda dbf: not self.lib[dbf]["en"]["bg"].get("duosOnly")
        tier = lambda dbf: self.lib[dbf]["en"]["bg"].get("tier", 0)
        minions = [d for d in lists["minion"] if solo(d)]
        timewarp = [d for d in lists["timewarp"] if solo(d)]
        return {
            "minion": {d for d in minions if 1 <= tier(d) <= 6},
            "tier7": {d for d in minions if tier(d) == 7},
            "hero": {d for d in lists["hero"] if solo(d)},
            "spell": {d for d in lists["spell"] if solo(d)},
            "trinket": {d for d in lists["trinket"] if solo(d)},
            # The table's timewarp pool also holds the Golden forms.
            "timewarp": set(timewarp) | {gold[d] for d in timewarp if d in gold},
        }

    def entry(self, dbf, gold, normal_of, pools):
        c, zh = self.lib[dbf]["en"], self.lib[dbf]["zh"] or {}
        kind = self.kind_of_type.get(self.key(c))
        if kind is None:
            raise SystemExit(f"{dbf} {c['name']}: no table kind for library type {self.key(c)}")
        text = self.text_of(dbf, self.cid(dbf))
        # A Chinese text with left-out numbers is left empty, as is one beside an English
        # text taken from the patch notes.
        zh_text = clean(zh.get("text"))
        if has_holes(zh_text) or self.cid(dbf) in self.filled:
            zh_text = ""
        e = {
            "id": self.cid(dbf), "dbf": dbf, "kind": kind, "name": c["name"],
            "name_zh": zh.get("name", ""), "tier": c["bg"].get("tier", 0),
            "atk": c.get("attack", 0), "hp": c.get("health", 0), "armor": c.get("armor", 0),
            "cost": c.get("manaCost", 0) if kind != "minion" else 3,
            "races": races_of(c), "keywords": keywords_of(c, kind, text),
            "golden": self.cid(gold[dbf]) if dbf in gold else "",
            "normal": self.cid(normal_of[dbf]) if dbf in normal_of else "",
            "pools": [p for p, ids in pools.items() if dbf in ids],
            "text": text, "text_zh": zh_text, "reachable": True,
        }
        if kind == "hero":
            hp = c["bg"].get("heroPowerId")
            e["hero_power"] = self.cid(hp) if hp else ""
            buddy = c["bg"].get("companionId")
            e["buddy"] = self.cid(buddy) if buddy else ""
        return e

    def text_of(self, dbf, card_id):
        """A card's English text: the library's, or the patch notes' when the library left
        numbers out and the notes list the card (normal forms; the notes have no Golden text)."""
        c = self.lib[dbf]["en"]
        text = clean(c.get("text"))
        if dbf not in self.goldens and c["name"] in self.notes:
            note = self.notes[c["name"]]
            # Gaps, or the same words with other numbers: the library also drops a count
            # and shows it where the Activate cost goes ("Activate (2): Give another minion
            # random Bonus Keywords" for "Activate (0): ... 2 random Bonus Keywords").
            numbers_moved = (skeleton(note) == skeleton(text)
                             and DIGITS_RE.findall(note) != DIGITS_RE.findall(text)
                             and len(DIGITS_RE.findall(note)) > len(DIGITS_RE.findall(text)))
            if not has_holes(note) and (has_holes(text) or numbers_moved):
                self.filled[card_id] = note
                return note
        return text

    def changes(self, known, dbf):
        """Field changes of a card the table already has."""
        c, zh = self.lib[dbf]["en"], self.lib[dbf]["zh"] or {}
        out = {}
        if "attack" in c and known["kind"] == "minion":
            for field, v in (("atk", c["attack"]), ("hp", c["health"])):
                if known[field] != v:
                    out[field] = v
        tier = c["bg"].get("tier")
        if tier and known["tier"] != tier and known["kind"] in ("minion", "tavern_spell"):
            out["tier"] = tier
        if known["kind"] in ("tavern_spell", "trinket_lesser", "trinket_greater") \
                and "manaCost" in c and known["cost"] != c["manaCost"]:
            out["cost"] = c["manaCost"]
        text, text_zh = self.text_of(dbf, known["id"]), clean(zh.get("text"))
        if not text:
            pass
        elif has_holes(text):
            # The library leaves out the numbers it fills in at runtime ("Give a minion + /+ ."):
            # such a text would overwrite the table's complete one. If it differs in more than
            # those numbers, it is listed for review.
            if skeleton(text) != skeleton(known["text"]):
                self.review[known["id"]] = text
        elif skeleton(text) == skeleton(known["text"]) \
                and len(DIGITS_RE.findall(text)) < len(DIGITS_RE.findall(known["text"])):
            # Fewer numbers in the same words: the library left some out ("feed Banana").
            pass
        elif norm(text) != norm(known["text"]):
            out["text"] = text
            if text_zh and not has_holes(text_zh) and norm(text_zh) != norm(known["text_zh"]):
                out["text_zh"] = text_zh
            else:
                zh_new = renumber(known["text_zh"], known["text"], text)
                if zh_new:
                    out["text_zh"] = zh_new
                    self.renumbered_zh[known["id"]] = zh_new
                elif known["text_zh"] and (
                        skeleton(text) != skeleton(known["text"])
                        or DIGITS_RE.findall(known["text_zh"]) != DIGITS_RE.findall(text)):
                    # The table's Chinese text says what the card did before: left empty
                    # rather than wrong until the library has the new one.
                    out["text_zh"] = ""
                    self.dropped_zh[known["id"]] = known["text_zh"]
        ours = set(known["keywords"])
        add = set(keywords_of(c, known["kind"], text)) & NEW_KEYWORDS - ours
        remove = set()
        if "text" in out and known["kind"] == "minion":
            # The library's keyword list also names keywords a card only gives ("give a minion
            # Divine Shield"), so a minion's own keywords come from its new text instead.
            own = own_keywords(out["text"])
            add |= own - ours
            remove = (ours & OWN_KEYWORDS) - own
        if add:
            out["keywords_add"] = sorted(add)
        if remove:
            out["keywords_remove"] = sorted(remove)
        return out

    def build(self):
        gold = self.golden_pairs()
        normal_of = {g: n for n, g in gold.items()}
        pools = self.pools()
        new = [self.entry(d, gold, normal_of, pools) for d in sorted(self.lib)
               if d not in self.by_dbf]
        changed = {}
        for dbf in sorted(self.lib):
            known = self.by_dbf.get(dbf)
            if known:
                ch = self.changes(known, dbf)
                if ch:
                    changed[known["id"]] = ch
        pool_changes = {}
        for pool, ids in pools.items():
            ours = {c["dbf"] for c in self.cards if pool in c["pools"]}
            add = sorted(self.cid(d) for d in ids - ours if d in self.by_dbf)
            remove = sorted(self.cid(d) for d in ours - ids)
            if pool not in TRUSTED_ADDS:
                # The library lists these pools without the rotation and ban exclusions (it
                # shows Naga heroes, spells and trinkets while no Naga minion is in the pool):
                # a known card it lists that the table leaves out stays out, for review.
                self.held_adds[pool] = add
                add = []
            pool_changes[pool] = {"add": add, "remove": remove}
        return {
            "meta": {
                "server_patch": "37.2",
                "overlay": "tools/overlays/37.2.json (tools/blizzard_cards.py, card library "
                           f"snapshot {self.snap['meta']['fetched']})",
            },
            "new_cards": new,
            "cards": changed,
            "pools": pool_changes,
        }


# A number the library fills in at runtime and leaves out of its text: "+ /+", "( left!)",
# "(turn, turns)", or a word run of two spaces.
HOLE_RE = re.compile(r"\+(?![\d])|/\+(?!\d)|/ |\( |\(\w+, ?\w+\)|\s[.,)]|\b(?:of|gain|Gain|get|Get) Gold"
                     # Chinese: "发动（ ）", "花掉 枚" (Chinese text has no spaces).
                     r"|（\s*）|[一-鿿]\s+[一-鿿]")


# Keywords a minion has when its text names them: evergreen ones in the leading list ("Taunt,
# Reborn", "Divine Shield, Windfury"), triggers by their label ("Battlecry and Deathrattle:").
EVERGREEN = {"Taunt": "TAUNT", "Divine Shield": "DIVINE_SHIELD", "Windfury": "WINDFURY",
             "Reborn": "REBORN", "Venomous": "VENOMOUS", "Stealth": "STEALTH",
             "Resilient": "RESILIENT", "Magnetic": "MAGNETIC"}
TRIGGERS = {"Battlecry": "BATTLECRY", "Deathrattle": "DEATHRATTLE", "Avenge": "AVENGE",
            "Rally": "BACON_RALLY", "Mission": "MISSION"}
OWN_KEYWORDS = set(EVERGREEN.values()) | set(TRIGGERS.values())
_TRIGGER_NAMES = "|".join(TRIGGERS)
LABEL_RE = re.compile(rf"\b({_TRIGGER_NAMES})(?= *(?:\(\d*\))? *:| and (?:{_TRIGGER_NAMES})\b)")


def own_keywords(text):
    kws = {TRIGGERS[m.group(1)] for m in LABEL_RE.finditer(text)}
    rest = text
    while True:
        rest = rest.lstrip(" ,.")
        word = next((w for w in EVERGREEN if rest.startswith(w)), None)
        if word is None:
            break
        kws.add(EVERGREEN[word])
        rest = rest[len(word):]
    return kws


DIGITS_RE = re.compile(r"\d+")
# Words a number belongs between that the library printed without it.
GAP_RE = re.compile(r"\b(?:[Ss]pend|have|gains?|[Dd]eal|feed|extra) (?:Gold|damage|Bananas?|whenever)\b"
                    r"|\b(?:a|two) Tier (?=[a-z])|\bnext you\b")


def has_holes(text):
    """Numbers left out, or a text the library repeats ("Pass it. After the first time ...")."""
    return bool(HOLE_RE.search(text) or GAP_RE.search(text)
                or re.match(r"^(.{20,}?)\s*\1", text))


def renumber(zh, old_en, new_en):
    """The table's Chinese text with the new English numbers, when only numbers changed and
    the Chinese text has the old English numbers in the same order; None otherwise."""
    old_n, new_n = DIGITS_RE.findall(old_en), DIGITS_RE.findall(new_en)
    if not zh or skeleton(old_en) != skeleton(new_en) or len(old_n) != len(new_n) \
            or DIGITS_RE.findall(zh) != old_n or old_n == new_n:
        return None
    it = iter(new_n)
    return DIGITS_RE.sub(lambda _: next(it), zh)


def norm(text):
    """A text without spacing and punctuation differences between the client data and the
    card library."""
    return re.sub(r"[\s.,:;!()\-*@]+", "", text or "").lower()


def skeleton(text):
    """A text without its numbers, plural forms, spacing and punctuation: two texts with the same
    skeleton differ only in values the library leaves out or fills in."""
    # "(turn, turns)": the plural, the usual form for the numbers in the table's texts.
    t = re.sub(r"\(\w+, ?(\w+)\)", r"\1", text or "")
    return re.sub(r"[\s.,:;!()\-*@+/0-9]+", "", t).lower()


def base_table():
    return json.loads(gzip.decompress(BASE.read_bytes()).decode("utf-8"))


def built():
    """The overlay builder for the committed snapshots, and what it builds."""
    snap = json.loads(SNAPSHOT.read_text(encoding="utf-8"))
    notes_snap = json.loads(NOTES.read_text(encoding="utf-8")) if NOTES.exists() else None
    ov = Overlay(snap, base_table(), notes_snap)
    return ov, ov.build()


def overlay():
    ov, o = built()
    OVERLAY.write_text(json.dumps(o, ensure_ascii=False, indent=1) + "\n", encoding="utf-8")
    review = {
        "texts": {i: {"table": ov.by_id[i]["text"], "library": t}
                  for i, t in sorted(ov.review.items())},
        "from_patch_notes": dict(sorted(ov.filled.items())),
        "renumbered_zh": dict(sorted(ov.renumbered_zh.items())),
        "dropped_zh": dict(sorted(ov.dropped_zh.items())),
        "made_up_goldens": [ov.cid(d) for d in sorted(ov.made_up_goldens)],
        "held_pool_adds": {p: [{"id": i, "name": ov.by_id[i]["name"]} for i in ids]
                           for p, ids in ov.held_adds.items() if ids},
    }
    REVIEW.write_text(json.dumps(review, ensure_ascii=False, indent=1) + "\n", encoding="utf-8")
    pools = ", ".join(f"{p} +{len(c['add'])}/-{len(c['remove'])}" for p, c in o["pools"].items())
    print(f"wrote {OVERLAY}: {len(o['new_cards'])} new cards, {len(o['cards'])} changed, {pools}; "
          f"{len(review['texts'])} texts with left-out numbers listed in {REVIEW.name}")


def main():
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("command", choices=["fetch", "notes", "overlay"])
    args = ap.parse_args()
    {"fetch": fetch, "notes": notes, "overlay": overlay}[args.command]()


if __name__ == "__main__":
    main()
