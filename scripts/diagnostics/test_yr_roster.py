# Copyright (c) 2026 VERA Atomic Contributors
# SPDX-License-Identifier: GPL-3.0-only
"""Offline roster and presentation checks without installed game assets."""

import runpy
import tempfile
import unittest
from pathlib import Path
from types import SimpleNamespace


audit = SimpleNamespace(**runpy.run_path(str(Path(__file__).resolve().parents[1] / "check-yr-roster.py")))


class VisualAuditTests(unittest.TestCase):
    def test_shared_sheet_resolves_slots_by_stage_and_damage_band(self):
        body = {"productionanim": "Work", "productionanimdamaged": "Wear",
                "productionanimzadjust": "-3", "productionanimysort": "512",
                "idleanim": "Park", "idleanimzadjust": "-27"}
        art = {"Work": {"image": "ATCRANE", "loopend": "6"},
               "Wear": {"image": "ATCRANE", "start": "6", "loopend": "12"},
               "Park": {"image": "ATCRANE", "start": "5", "loopend": "6"}}

        def resolve(first, count, damaged=False):
            return audit.slot_depth(body, art, "agcrane.shp", first, count, damaged)

        self.assertEqual(resolve(0, 6), (5, 15))
        self.assertEqual(resolve(6, 6, True), (5, 15))
        self.assertEqual(resolve(5, 1), (29, -15))
        for first, count in [(0, 5), (0, 7), (6, 6)]:
            with self.assertRaisesRegex(SystemExit, "frame range"):
                resolve(first, count)
        with self.assertRaisesRegex(SystemExit, "frame range"):
            resolve(0, 6, True)

    def test_repeating_stage_and_forward_reverse_pair(self):
        body = {"activeanim": "Front", "activeanimzadjust": "2"}
        art = {"Front": {"image": "ATDOOR", "loopstart": "4", "loopend": "5"}}

        def slot(first, count):
            return audit.slot_depth(body, art, "asdoor.shp", first, count, False)

        self.assertEqual(slot(4, 1), (0, -15))
        self.assertEqual(slot(0, 5), (0, -15))
        body["specialanim"] = "Back"
        art["Back"] = {"image": "ATDOOR", "end": "5"}
        self.assertIsNone(slot(0, 5))

    def test_projected_height_follows_each_template_and_art_default(self):
        visuals = {"VisualPreset:Box": {"bracketlevels": "Collider"},
                   "HealthBar:Group": {"@preset": "Box", "templates": "HQ, Tower_OnMap"}}
        definitions = {"Entity:HQ": {"buildingroof.levels": "2"},
                       "Entity:Tower_OnMap": {"buildingroof.levels": "5"}}
        rules = {"HQ": {}, "Tower": {"image": "Spire"}}
        art = {"HQ": {}, "Spire": {"height": "5"}}

        def check():
            audit.check_brackets(visuals, definitions, set(rules), rules, art)

        check()
        with self.assertRaisesRegex(SystemExit, "expected 5"):
            definitions["Entity:Tower_OnMap"].clear()
            check()
        with self.assertRaisesRegex(SystemExit, "expected 5"):
            visuals["HealthBar:Group"]["bracketlevels"] = "2"
            check()

    def test_standard_inputs_are_pinned_before_loading(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            with self.assertRaisesRegex(SystemExit, "missing rulesmd.ini"):
                audit.standard_tables(root)
            (root / "rulesmd.ini").write_text("[Test]\nKey=1\n", encoding="utf-8")
            with self.assertRaisesRegex(SystemExit, "differs from pinned"):
                audit.standard_tables(root)


if __name__ == "__main__":
    unittest.main()
