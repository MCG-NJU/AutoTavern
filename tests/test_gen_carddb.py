"""tools/gen_carddb.py without the resource bundle: --base tables and new_cards overlays."""

import importlib.util
import json
from pathlib import Path

import pytest

ROOT = Path(__file__).resolve().parents[1]
TABLE = ROOT / "crates" / "taverngym" / "data" / "cards.json"


def load_gen():
    spec = importlib.util.spec_from_file_location("gen_carddb", ROOT / "tools" / "gen_carddb.py")
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


gen = load_gen()


def write(tmp_path, name, obj):
    p = tmp_path / name
    p.write_text(json.dumps(obj, ensure_ascii=False), encoding="utf-8")
    return str(p)


def pair(n):
    """A normal/Golden minion pair with made-up ids."""
    base = {"dbf": 900000 + 2 * n, "kind": "minion", "name": f"Test Minion {n}", "tier": 1,
            "atk": 1, "hp": 1, "races": ["BEAST"], "text": "Start of Combat: gain +1/+1."}
    normal = dict(base, id=f"TEST_{n:03}", golden=f"TEST_{n:03}_G")
    golden = dict(base, id=f"TEST_{n:03}_G", dbf=base["dbf"] + 1, normal=f"TEST_{n:03}",
                  atk=2, hp=2)
    return [normal, golden]


def test_reapplying_the_current_overlay_reproduces_the_committed_table():
    text = gen.generate(["--base", str(TABLE)])
    assert text == TABLE.read_text(encoding="utf-8")


def test_renames_reject_collisions_and_unknown_ids():
    db = gen.load_base(TABLE)
    first, second = (card["id"] for card in db["cards"][:2])
    with pytest.raises(gen.OverlayError, match="duplicate card id"):
        gen.apply_overlay(db, {"renames": {first: second}})
    with pytest.raises(gen.OverlayError, match="unknown card id"):
        gen.apply_overlay(db, {"renames": {"missing": "missing_too"}})


def test_new_cards_are_appended_and_existing_indices_stay(tmp_path):
    old = json.loads(TABLE.read_text(encoding="utf-8"))["cards"]
    new = [c for n in range(200) for c in pair(n)]
    overlay = write(tmp_path, "o.json", {
        "meta": {"server_patch": "test"},
        "new_cards": new,
        "cards": {"TEST_000": {"atk": 3}},
        "pools": {"minion": {"add": ["TEST_001"]}},
    })
    db = json.loads(gen.generate(["--base", str(TABLE), "--overlay", overlay]))
    cards = db["cards"]
    assert len(cards) == len(old) + 400 > 4096
    assert [c["id"] for c in cards[: len(old)]] == [c["id"] for c in old]
    assert [c["id"] for c in cards[len(old):]] == [c["id"] for c in new]
    first = cards[len(old)]
    assert first["atk"] == 3 and first["armor"] == 0 and first["pools"] == []
    assert "START_OF_COMBAT" in first["keywords"]
    added = cards[len(old) + 2]
    assert added["pools"] == ["minion"] and added["pool_tag"] == 1 and added["reachable"]
    assert cards[len(old) + 3]["reachable"]  # its Golden form
    assert db["meta"]["count"] == len(cards) and db["meta"]["server_patch"] == "test"

    # Applying the overlay again to its own output changes nothing.
    out = write(tmp_path, "cards.json", db)
    again = gen.generate(["--base", out, "--overlay", overlay])
    assert json.loads(again) == db


@pytest.mark.parametrize("overlay, message", [
    ({"cards": {"NOPE_001": {"atk": 1}}}, "unknown card id NOPE_001"),
    ({"pools": {"minion": {"add": ["NOPE_001"]}}}, "unknown card id NOPE_001"),
    ({"new_cards": [{"id": "X_1", "kind": "minion", "name": "x"}]}, "missing dbf"),
    ({"new_cards": [{"id": "X_1", "dbf": 1, "kind": "minon", "name": "x"}]}, "unknown kind"),
    ({"new_cards": [{"id": "X_1", "dbf": 1, "kind": "minion", "name": "x",
                     "races": ["BEEST"]}]}, "unknown races"),
    ({"new_cards": [{"id": "X_1", "dbf": 1, "kind": "minion", "name": "x",
                     "golden": "X_1_G"}]}, "golden form X_1_G is not in the table"),
    ({"new_cards": pair(0)[:1] + [dict(pair(0)[1], normal="AT_121")]}, "does not link back"),
])
def test_bad_overlays_are_refused(tmp_path, overlay, message):
    path = write(tmp_path, "o.json", overlay)
    with pytest.raises(gen.OverlayError, match=message):
        gen.generate(["--base", str(TABLE), "--overlay", path])
