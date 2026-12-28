# Copyright (c) 2026 VERA Atomic Contributors
# SPDX-License-Identifier: GPL-3.0-only
"""Offline roster and presentation checks without installed game assets."""

import runpy
import tempfile
import unittest
from pathlib import Path
from types import SimpleNamespace


audit = SimpleNamespace(**runpy.run_path(str(Path(__file__).resolve().parents[1] / "check-yr-roster.py")))


def slot_depth(body, art, image, first, count, damaged):
    return audit.slot_depth(body, audit.matching_slots(body, art, image, first, count, damaged))


class VisualAuditTests(unittest.TestCase):
    def test_shared_sheet_resolves_slots_by_stage_and_damage_band(self):
        body = {"productionanim": "Work", "productionanimdamaged": "Wear",
                "productionanimzadjust": "-3", "productionanimysort": "512",
                "idleanim": "Park", "idleanimzadjust": "-27"}
        art = {"Work": {"image": "ATCRANE", "loopend": "6"},
               "Wear": {"image": "ATCRANE", "start": "6", "loopend": "12"},
               "Park": {"image": "ATCRANE", "start": "5", "loopend": "6"}}

        def resolve(first, count, damaged=False):
            return slot_depth(body, art, "agcrane.shp", first, count, damaged)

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
            return slot_depth(body, art, "asdoor.shp", first, count, False)

        self.assertEqual(slot(4, 1), (0, -15))
        self.assertEqual(slot(0, 5), (0, -15))
        body["specialanim"] = "Back"
        art["Back"] = {"image": "ATDOOR", "end": "5"}
        self.assertIsNone(slot(0, 5))

    def test_one_shot_damage_band_reused_in_reverse_stops_before_shadow(self):
        body = {"superanimfourdamaged": "Fold", "superanimfourzadjust": "-20"}
        art = {"Fold": {"image": "GTDEVICE", "start": "12", "loopend": "12",
                        "end": "24", "reverse": "yes"}}
        self.assertEqual(slot_depth(body, art, "ggdevice.shp", 12, 12, True), (22, -15))
        for count in (11, 13):
            with self.assertRaisesRegex(SystemExit, "no matching ART frame range"):
                slot_depth(body, art, "ggdevice.shp", 12, count, True)

    def test_explicit_health_cannot_invent_a_missing_band(self):
        body = {"activeanim": "Work"}
        art = {"Work": {"image": "ATDOOR", "loopend": "3"}}
        self.assertEqual(audit.matching_slots(body, art, "agdoor.shp", 0, 3, None), {"activeanim"})
        with self.assertRaisesRegex(SystemExit, "frame range"):
            audit.matching_slots(body, art, "agdoor.shp", 0, 3, True)

    def test_closed_body_only_covers_the_pose_that_was_declared(self):
        art = {"ATDOOR": {"superanim": "Shut", "superanimdamaged": "Wear"},
               "Shut": {"image": "ATSHUT", "loopend": "1"},
               "Wear": {"image": "ATSHUT", "start": "1", "loopend": "2"}}
        primary = {"image": "agshut.shp"}
        damaged = primary | {"idle.start": "1", "role": "ReplaceBody", "when.healthatmost": "50"}
        seen = audit.body_animation_slots("ATDOOR", art, primary, False)
        self.assertEqual(seen, {"superanim"})
        self.assertFalse(audit.body_animation_slots("ATDOOR", art, damaged | {"idle.start": "0"}, True))
        self.assertFalse(audit.body_animation_slots("ATDOOR", art, damaged | {"role": "Overlay"}, True))
        with self.assertRaisesRegex(SystemExit, "superanimdamaged=Wear"):
            audit.check_animation_coverage({"HQ": seen}, {"HQ": {"image": "ATDOOR"}}, art)
        seen.update(audit.body_animation_slots("ATDOOR", art, damaged, True))
        self.assertEqual(seen, {"superanim", "superanimdamaged"})

    def test_unavailable_sheet_is_not_an_exemption_for_another_building(self):
        with self.assertRaisesRegex(SystemExit, r"\[HQ\] activeanim=GAGAP_A") as result:
            audit.check_animation_coverage({"GAGAP": set(), "HQ": set()},
                                           {"GAGAP": {}, "HQ": {"image": "GAGAP"}},
                                           {"GAGAP": {"activeanim": "GAGAP_A"}})
        self.assertNotIn("[GAGAP]", str(result.exception))

    def test_fixed_rate_requires_ticks_except_for_service_or_normalized_strips(self):
        fields = {"idle.frames": "5", "idle.ticks": "9"}

        def check(options, **clip):
            audit.check_fixed_rate("Layer:HQ:Work", options, {"activeanim"}, {"activeanim": "Work"},
                                   {"Work": {"rate": "100"} | clip})

        check(fields)
        for diff in ({"idle.ticks": "8"}, {"idle.ticksbyrate": "100"}, {"idle.cyclebyrate": "100"}):
            with self.assertRaisesRegex(SystemExit, "fixed Idle.Ticks=9"):
                check(fields | diff)
        check({"idle.frames": "5", "when.delivery": "Cargo"})
        check({"idle.frames": "5"}, normalized="yes")
        check({"idle.frames": "1"})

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
