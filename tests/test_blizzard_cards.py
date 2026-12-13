"""tools/blizzard_cards.py offline: the 37.2 overlay built from the committed card library snapshot."""

import importlib.util
import json
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]


def load(name):
    spec = importlib.util.spec_from_file_location(name, ROOT / "tools" / f"{name}.py")
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


bz = load("blizzard_cards")
gen = load("gen_carddb")


def built():
    return bz.built()


def test_the_committed_overlay_is_what_the_snapshot_builds():
    _, o = built()
    assert o == json.loads(bz.OVERLAY.read_text(encoding="utf-8"))


def test_texts_with_left_out_numbers_are_held_back():
    assert bz.has_holes("Give a minion + /+ . Improves after you buy 4 cards. ( left!)")
    assert bz.has_holes("Dig for a Golden minion! ( (Dig, Digs) left.)")
    assert bz.has_holes("Rally: This plays 4 permanent Blood (Gem,Gems) on itself.")
    assert bz.has_holes("After the first time this is sold, Pass it. After the first time this is sold, Pass it.")
    assert not bz.has_holes("Deathrattle: Your Beasts have +5/+5 this game (wherever they are).")
    # Same text but for the values the library leaves out: not a change.
    assert bz.skeleton("Gain 2 Gold. (3 turns left!)") == bz.skeleton("Gain Gold. ( (turn, turns) left!)")
    ov, o = built()
    hp = "TB_BaconShop_HP_001"
    assert "text" not in o["cards"].get(hp, {})
    for cid, text in ov.review.items():
        assert bz.has_holes(text)
        assert "text" not in o["cards"].get(cid, {})


def test_only_minion_pools_take_adds_of_known_cards():
    ov, o = built()
    for pool, ch in o["pools"].items():
        if pool not in bz.TRUSTED_ADDS:
            assert ch["add"] == []
    held = {ov.by_id[i]["name"] for i in ov.held_adds["hero"]}
    assert {"Queen Azshara", "Lady Vashj"} <= held


def test_the_overlay_applies_to_the_table(tmp_path):
    ov, o = built()
    base = tmp_path / "base.json"
    base.write_text(json.dumps(bz.base_table(), ensure_ascii=False), encoding="utf-8")
    manual = bz.OVERLAY.with_name("37.2.manual.json")
    text = gen.generate(["--base", str(base), "--overlay", str(bz.OVERLAY), "--overlay", str(manual)])
    # This intermediate table still uses the provisional ids from the preview.
    db = json.loads(text)
    cards = {c["id"]: c for c in db["cards"]}
    new = list(o["new_cards"])
    assert new and all(c["id"] == f"DBF_{c['dbf']}" for c in new)
    for c in new:
        assert cards[c["id"]]["dbf"] == c["dbf"]
    # The library's minion pool is the table's minion pool.
    want = {ov.cid(d) for d in ov.pools()["minion"]}
    assert {i for i, c in cards.items() if "minion" in c["pools"]} == want
    assert db["meta"]["server_patch"] == "37.2"


def test_release_overlay_resolves_preview_ids_and_reproduces_committed_table(tmp_path):
    preview = gen.generate([
        "--base", str(bz.BASE), "--overlay", str(bz.OVERLAY),
        "--overlay", str(bz.OVERLAY.with_name("37.2.manual.json")),
    ])
    path = tmp_path / "preview.json"
    path.write_text(preview, encoding="utf-8")
    patch = bz.OVERLAY.with_name("37.2.2.json")
    rendered = gen.generate(["--base", str(path), "--overlay", str(patch)])
    assert rendered == bz.TABLE.read_text(encoding="utf-8")
    assert gen.generate(["--base", str(bz.BASE)]) == rendered
    assert gen.generate(["--base", str(bz.TABLE), "--overlay", str(patch)]) == rendered

    db = json.loads(rendered)
    old = json.loads(preview)["cards"]
    cards = db["cards"]
    assert db["meta"]["server_patch"] == "37.2.2"
    assert len(cards) == len(old) + 2 == 4287
    assert not any(c["id"].startswith("DBF_") for c in cards)
    for before, after in zip(old, cards):
        if before["id"] == "HSBG_GrowingOoze":
            assert after["id"] == "BG36_305"
        else:
            assert after["dbf"] == before["dbf"]
    by_id = {c["id"]: c for c in cards}
    for banned in ("BG37_321", "BG37_Giant_233"):
        assert not by_id[banned]["pools"]


def test_patch_notes_fill_the_texts_the_library_leaves_out():
    ov, o = built()
    assert ov.filled, "the notes fill some texts"
    for cid, text in ov.filled.items():
        assert not bz.has_holes(text)
        new = [c for c in o["new_cards"] if c["id"] == cid]
        # A new card takes the text; a known one takes it when it differs from the table's.
        assert (new[0]["text"] if new else o["cards"].get(cid, {}).get("text", text)) == text
    # The page's shape: a section per kind; a new card's text in <p>, a changed one's as
    # "old → new".
    page = (
        "<h2>x</h2><section><h2>New Minions (2)</h2><ul>"
        "<li><strong>Efficient Engineer</strong> Tier 2 (Mech) 3/2<p>Activate (1): Gain 2 Gold.</p></li>"
        "<li><strong>Tipper</strong> Tier 3 3/4<ul><li><em>Text</em>: Old text → Activate (1): "
        "Increase your maximum Gold by 1.</li></ul></li>"
        "</ul></section>"
    )
    cards = bz.parse_notes(page)
    assert cards["Efficient Engineer"] == {"section": "New Minions", "tier": 2, "types": "Mech",
                                           "atk": 3, "hp": 2, "text": "Activate (1): Gain 2 Gold."}
    assert cards["Tipper"]["text"] == "Activate (1): Increase your maximum Gold by 1."


def test_chinese_texts_follow_number_changes_or_are_left_empty():
    assert bz.renumber("使其获得+3攻击力", "give it +3 Attack", "give it +2 Attack") == "使其获得+2攻击力"
    # Other words changed: no guess.
    assert bz.renumber("获得+3攻击力", "give it +3 Attack", "give it +2 Health") is None
    assert bz.has_holes("发动（ ）：吞食另一个友方随从")
    assert bz.has_holes("在你花掉 枚铸币后")
    ov, o = built()
    for cid in ov.dropped_zh:
        assert o["cards"][cid]["text_zh"] == ""
    for c in o["new_cards"]:
        assert not bz.has_holes(c["text_zh"])
