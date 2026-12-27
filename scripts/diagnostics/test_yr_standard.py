# Copyright (c) 2026 VERA Atomic Contributors
# SPDX-License-Identifier: GPL-3.0-only
"""Synthetic cases for scripts/check-yr-standard.py. No game files required."""

import csv
import io
import runpy
import unittest
from pathlib import Path
from types import SimpleNamespace


audit = SimpleNamespace(**runpy.run_path(str(Path(__file__).resolve().parents[1] / "check-yr-standard.py")))
Error = audit.AuditError


def ledger(text, name="rulesmd.ini"):
    return audit.Ledger(audit.parse(name, text))


def fixture():
    sources = {
        "rulesmd.ini": "[#include]\n+=extenginerules.ini\n+=test.ini\n[Unit]\nKey=base\n",
        "extenginerules.ini": "[Unit]\nKey=extension\n",
        "artmd.ini": "[#include]\n+=extengineart.ini\n",
        "extengineart.ini": "[Picture]\nRate=2\n",
        "soundmd.ini": "[SoundList]\n1=Clip\n[Clip]\nSounds=sample\n",
        "uimd.ini": "[#include]\n+=uiext.ini\n",
        "uiext.ini": "[Buttons]\nOn=yes\n",
        "test.ini": "[SuperWeaponTypes]\n+=LabOnly\n[LabOnly]\nEnable=yes\n",
    }
    return {name: list(audit.parse(name, text)) for name, text in sources.items()}


def order(files):
    return audit.load_order(files, audit.test_pattern(files))


class InputTests(unittest.TestCase):
    def test_reports_cannot_select_a_destination_outside_ignored_target(self):
        for filename in ("../report.csv", str(audit.ROOT / "report.csv")):
            with self.subTest(filename=filename), self.assertRaisesRegex(Error, "target"):
                audit.report_path(filename)

    def test_post_parent_depth_first_and_no_test_delivery(self):
        files = fixture()
        files["extenginerules.ini"].extend(audit.parse("extenginerules.ini", "[#include]\n1=inner.ini"))
        files["inner.ini"] = list(audit.parse("inner.ini", "[Child]\nValue=1"))
        loaded = order(files)
        self.assertEqual(loaded["rules"], ["rulesmd.ini", "extenginerules.ini", "inner.ini"])
        self.assertNotIn("test.ini", [name for group in loaded.values() for name in group])
        rules = audit.Ledger(row for name in loaded["rules"] for row in files[name])
        self.assertEqual(rules.get("Unit", "Key"), "extension")
        self.assertEqual(rules.replaced["rulesmd.ini:5"], "extenginerules.ini:2")
        self.assertEqual(rules.previous["extenginerules.ini:2"], "rulesmd.ini:5")

    def test_include_graph_is_closed(self):
        for name, diagnostic in [("rulesmd.ini", "cyclic"), ("../other.ini", "unknown"),
                                 ("test.ini", "unexpected test")]:
            with self.subTest(name=name), self.assertRaisesRegex(Error, diagnostic):
                files = fixture()
                files["extenginerules.ini"] = list(
                    audit.parse("extenginerules.ini", f"[#include]\n+={name}"))
                order(files)
        files = fixture()
        files["uimd.ini"] = []
        with self.assertRaisesRegex(Error, "not reached"):
            order(files)
        files = fixture()
        files["rulesmd.ini"].extend(audit.parse("rulesmd.ini", "[#include]\n+=extenginerules.ini"))
        with self.assertRaisesRegex(Error, "duplicate include"):
            order(files)

    def test_test_symbols_are_forbidden_even_without_registration(self):
        for text in ("[LabOnly]\nMode=1", "[Feature]\nGrant=Effect(a,lAbOnLy)",
                     "[Feature]\nWeapon=TestDeliverSpecial", "[x]:[LabOnly]"):
            with self.subTest(text=text), self.assertRaisesRegex(Error, "test dependency"):
                files = fixture()
                files["extenginerules.ini"] = list(audit.parse("extenginerules.ini", text))
                order(files)
        files = fixture()
        files["extenginerules.ini"] = list(
            audit.parse("extenginerules.ini", "[Feature]\nParent=OtherLabOnly ; LabOnly"))
        order(files)

    def test_source_order_blank_values_and_malformed_prose(self):
        table = ledger("[A]\nKey=first\n+=item\n[A]\n+=item\nKey= ; clear\n"
                       "prose about Key=bad\nOff=no\n[Other]\nKey=x=y")
        self.assertEqual(audit.counts(table.rows), (3, 6, 2, 0, 0))
        self.assertEqual(table.get("A", "Key", "absent"), "")
        self.assertEqual(table.get("A", "Missing", "absent"), "absent")
        self.assertEqual(table.get("A", "Off"), "no")
        self.assertEqual(table.get("Other", "Key"), "x=y")
        self.assertEqual([r.number for r in table.values["A"].values()], [3, 5, 6, 8])
        self.assertEqual(table.replaced["rulesmd.ini:2"], "rulesmd.ini:6")
        self.assertEqual([w[0] for w in table.warnings], ["repeated_section", "unparsed"])
        for bad in ("[missing", "[]", "[a]:[]", "key=missing-section"):
            with self.subTest(bad=bad), self.assertRaises(Error):
                ledger(bad)

    def test_inherit_once_follow_explicit_values(self):
        table = ledger("[Root]\nX=0\nY=first\n[Parent]:[Root]\nY=second\n"
                       "[Child]:[Parent]\nX=\n[Child]:[Parent]\nZ=own")
        self.assertEqual(audit.counts(table.rows), (4, 5, 0, 3, 2))
        self.assertEqual(table.get("Child", "X"), "")
        self.assertEqual(table.get("Child", "Y"), "second")
        self.assertEqual(table.get("Child", "Z"), "own")
        self.assertEqual(table.values["Child"]["Y"].number, 5)
        self.assertEqual(len(table.inherited["Child"]), 1)
        self.assertIn("repeated_inheritance", [r[0] for r in table.warnings])

    def test_reject_ambiguous_inheritance(self):
        for text, error in (("[A]:[B]", "missing"), ("[A]:[B]\n[B]:[A]", "cyclic"),
                            ("[A]:[A]", "cyclic"), ("[A]:[B]\n[A]:[C]", "conflicting")):
            with self.subTest(text=text), self.assertRaisesRegex(Error, error):
                ledger(text)


def registers(text):
    return audit.registrations({"rules": ledger(text), "sound": ledger(""), "art": ledger("")})


class RegistrationTests(unittest.TestCase):
    def test_independent_qualifiers_and_case_preserved(self):
        result = registers("[InfantryTypes]\n1=ABC\n[Warheads]\n1=Abc\n[ABC]\nHP=9\n[Abc]\nMultiplier=1")
        self.assertEqual([(r[1], r[3], r[5]) for r in result],
                         [("InfantryTypes", "ABC", "rulesmd.ini:5"),
                          ("Warheads", "Abc", "rulesmd.ini:7")])

    def test_duplicate_number_and_name_checked_before_overwrite(self):
        for data, message in (("01=A\n1=B", "duplicate number"), ("1=A\n1=B", "duplicate number"),
                              ("1=A\n+=A", "duplicate name"), ("1=A\n2=a", "duplicate name"),
                              ("1=", "without ID"), ("1=C", "without definition")):
            with self.subTest(data=data), self.assertRaisesRegex(Error, message):
                registers(f"[VehicleTypes]\n{data}\n[A]\n[a]\n[B]")

    def test_diagnose_optional_slots_and_missing_overlay_definitions(self):
        tables = {"rules": ledger("[OverlayTypes]\n1=Unresolved"), "art": ledger(""),
                  "sound": ledger("[SoundList]\n1=Sample\n2=Sample\n3=\n[Sample]")}
        self.assertEqual(len(audit.registrations(tables)), 4)
        self.assertEqual([w[0] for w in tables["rules"].warnings], ["no_named_definition"])
        self.assertEqual([w[0] for w in tables["sound"].warnings],
                         ["duplicate_registration", "empty_registration"])

    def test_qualified_dependencies_and_missing_bindings(self):
        defs = ("[A]\nImage=Hero\nPrimary=W\n[W]\nWarhead=WH\nProjectile=P\n[WH]\n[P]\n"
                "[WeaponTypes]\n+=W\n[Warheads]\n1=WH")
        art = "[Hero]\nCameo=HeroIcon\nSequence=Walk\n[Walk]"
        tables = {"rules": ledger(defs), "art": ledger(art), "sound": ledger("")}
        units = [("Infantry", "A")]
        self.assertEqual([r[1] for r in audit.dependencies(tables, units)],
                         ["Image", "Sequence", "Primary", "Warhead", "Projectile"])
        tables["art"] = ledger(art.replace("[Walk]", "[WALK]\n[walk]"))
        with self.assertRaisesRegex(Error, "ambiguous Sequence"):
            audit.dependencies(tables, units)
        tables["art"] = ledger(art)
        tables["rules"] = ledger(defs.replace("[P]", ""))
        with self.assertRaisesRegex(Error, "missing or ambiguous Projectile"):
            audit.dependencies(tables, units)

    def test_reference_uses_qualified_type_before_case_fallback(self):
        defs = ("[ABC]\nPrimary=W\n[Abc]\n[W]\nWarhead=ABC\nProjectile=P\n[P]\n"
                "[WeaponTypes]\n+=W\n[Warheads]\n1=Abc\n[InfantryTypes]\n1=ABC")
        tables = {"rules": ledger(defs), "art": ledger("[ABC]\nCameo=Icon\nSequence=Walk\n[Walk]"),
                  "sound": ledger("")}
        edges = audit.dependencies(tables, [("Infantry", "ABC")])
        self.assertEqual([(e[3], e[5]) for e in edges if e[1] == "Warhead"], [("ABC", "Abc")])
        self.assertIn("reference_case", [w[0] for w in tables["rules"].warnings])


class AnnotationTests(unittest.TestCase):
    def setUp(self):
        self.name = "extenginerules.ini"
        self.tables = {"rules": ledger("[X]\nA=yes\n; skipped\nB=0\nC=no\nA=off\n+=one", self.name)}

    def labels(self, *notes):
        buf = io.StringIO()
        writer = csv.writer(buf)
        writer.writerow(audit.ANNOTATION)
        writer.writerows(notes)
        return audit.annotations(buf.getvalue(), self.tables)

    def note(self, lines, category="conditional", module="engine-sim+yr-core"):
        return self.name, lines, category, "有电且落位", module, "待核", "实战，待测"

    def test_comma_and_ranges_skip_comments_but_require_exact_endpoints(self):
        labels = self.labels(self.note("2-4,7"), self.note("5-6", "off", "-"))
        self.assertEqual(audit.coverage(self.tables, labels, True),
                         ({"conditional": 3, "off": 2}, 0))
        self.assertEqual(labels[self.name + ":7"][1], "有电且落位")
        self.assertEqual(self.labels(self.note("2", "overridden"))[self.name + ":2"][0],
                         "overridden")

    def test_labels_cannot_silently_cover_gaps_or_invent_enabled_values(self):
        for lines in ("", "-1", "1", "2-3", "4-2", "2,2", "2-5,4", "7-8", "1a"):
            with self.subTest(lines=lines), self.assertRaises(Error):
                self.labels(self.note(lines))
        for note in [self.note("7", "unknown"), self.note("2", "off"), self.note("6", "overridden"),
                     self.note("7", module="bad"), self.note("7")[:-1], self.note("7") + ("extra",),
                     ("test.ini", *self.note("7")[1:])]:
            with self.subTest(note=note), self.assertRaises(Error):
                self.labels(note)
        with self.assertRaisesRegex(Error, "duplicate"):
            self.labels(self.note("2-5"), self.note("4"))
        with self.assertRaisesRegex(Error, "columns"):
            audit.annotations("File,Line,Wrong\n", self.tables)

    def test_explicit_pending_is_distinct_from_unexamined(self):
        labels = self.labels(self.note("2", "pending", "待核"))
        self.assertEqual(audit.coverage(self.tables, labels, False), ({"pending": 5}, 4))
        with self.assertRaisesRegex(Error, "4 unannotated"):
            audit.coverage(self.tables, labels, True)

    def test_resolved_gate_rejects_missing_and_pending_even_with_complete_annotations(self):
        pending = self.labels(self.note("2-7", "pending", "待核"))
        self.assertEqual(audit.coverage(self.tables, pending, True), ({"pending": 5}, 0))
        with self.assertRaisesRegex(Error, "5 pending extension assignments, first .*:2"):
            audit.coverage(self.tables, pending, False, resolved=True)
        with self.assertRaisesRegex(Error, "5 unannotated extension assignments"):
            audit.coverage(self.tables, {}, False, resolved=True)
        covered = self.labels(self.note("2-7", "dependency"))
        self.assertEqual(audit.coverage(self.tables, covered, False, resolved=True),
                         ({"dependency": 5}, 0))

    def test_annotate_both_inheritance_lines_even_for_one_effective_parent(self):
        self.tables = {"rules": ledger("[Base]\nX=yes\n[Child]:[Base]\n[Child]:[Base]", self.name)}
        missing = self.labels(self.note("2-3", "dependency"))
        self.assertEqual(audit.coverage(self.tables, missing, True), ({"dependency": 1}, 0))
        self.assertEqual(audit.coverage(self.tables, missing, False, inheritance=True),
                         ({"dependency": 1, "pending": 1}, 1))
        with self.assertRaisesRegex(Error, "1 unannotated extension inheritances, first .*:4"):
            audit.coverage(self.tables, missing, True, inheritance=True)
        pending = self.labels(self.note("2-3", "dependency"), self.note("4", "pending", "待核"))
        with self.assertRaisesRegex(Error, "1 pending extension inheritances, first .*:4"):
            audit.coverage(self.tables, pending, False, inheritance=True, resolved=True)
        all_rows = self.labels(self.note("2-4", "dependency"))
        self.assertEqual(audit.coverage(self.tables, all_rows, True, inheritance=True),
                         ({"dependency": 2}, 0))


if __name__ == "__main__":
    unittest.main()
