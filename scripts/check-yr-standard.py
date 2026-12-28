# Copyright (c) 2026 VERA Atomic Contributors
# SPDX-License-Identifier: GPL-3.0-only
"""Audit the supplied eight standardized YR inputs offline. Never load them in a match.

Usage: python scripts/check-yr-standard.py INPUT [--annotations FILE] [--require-coverage | --require-resolved]

Writes the declaration ledger, effective values, register and dependency diagnostics
only below the ignored target/m10-completion/yr-standard directory. A passing audit
establishes source coverage, not asset decoding, gameplay or adoption by Atomic.
"""

import argparse
import csv
import hashlib
import io
import json
import re
from collections import Counter, defaultdict
from dataclasses import dataclass
from pathlib import Path


ROOT = Path(__file__).resolve().parents[1]
REPORT = ROOT / "target" / "m10-completion" / "yr-standard"
ROSTER = ROOT / "docs/reference/unit-registry.csv"
PACK = ROOT / "crates/engine-client/scenarios/skirmish-pack"
TECH = ("Building", "Infantry", "Vehicle", "Aircraft")
ROOTS = {"rules": "rulesmd.ini", "art": "artmd.ini", "sound": "soundmd.ini", "ui": "uimd.ini"}
# (section declarations, assignment lines, += lines, inheritance declarations, distinct children)
EXTENSIONS = {
    "extenginerules.ini": (85, 620, 209, 1, 1),
    "extengineart.ini": (24, 11, 0, 18, 17),
    "uiext.ini": (5, 65, 0, 0, 0),
}
TEST_FILE = "test.ini"
REVISION = "6b2d0adcba5ccaba6eacec3f4b1da26f817ad5b1"
# UTF-8, excluding BOM, CRLF normalized to LF. Line-based annotations are
# unsafe to reuse after an upstream edit, even with matching row counts.
DIGESTS = {
    "rulesmd.ini": "b05509f2c12d3a8582a4c21f21304e823b1c11ca6ccf59240fa777310fa1411f",
    "extenginerules.ini": "e5dcd4f047e95b5526dea72b5cf75b9e59b9eed30bca7707efb5da7368da516f",
    "artmd.ini": "dfb9a9e3f4147bee7c4c079c53995b58ebe9a20921cf96c7ccfe2d0afbaf595d",
    "extengineart.ini": "6180f34263352117c5cf4a41e2e1551f9a4ec13569e0bcf92db270c06a7cee16",
    "soundmd.ini": "601df709df03316094583cb7abf34e4706c57329871792dec1683d731e45d780",
    "uimd.ini": "8fbed616fe940b0a4929d195b666ce9f70f4cbf70fc36017ef85fb2084e71de8",
    "uiext.ini": "eb2d5a2236bcb2bd5c93579ec14a73fd88f12a24a8b5c73536e2015abb128d90",
    "test.ini": "0e69433e2e5585d5523630fbd01a9b4c912cd47aed758a44ece00d2f25a36e49",
}
ANNOTATION = ("File", "Line", "Class", "Condition", "Module", "Preset", "Evidence")
CLASSES = {"default", "conditional", "off", "overridden", "dependency", "external", "pending"}
MODULES = {p.parent.name for p in (ROOT / "crates").glob("*/Cargo.toml")} | {
    "yr-core", "skirmish-pack", "CnCNet", "M10", "M11", "M12", "M13", "M14", "M15", "-", "待核",
}
HEADER = re.compile(r"\[([^\[\]]+)\](?:\s*:\s*\[([^\[\]]+)\])?")
FIELD = re.compile(r"([A-Za-z0-9_.-]+|\+)\s*=(.*)")
INCLUDE = "#include"


class AuditError(ValueError):
    """Reject an ambiguous audit rather than claiming runtime equivalence."""


@dataclass(frozen=True)
class Line:
    file: str
    number: int
    section: str
    op: str
    key: str
    value: str

    @property
    def loc(self):
        return f"{self.file}:{self.number}"

    @property
    def field(self):
        return self.op in ("set", "append")


def parse(filename, text):
    section = ""
    for number, raw in enumerate(text.splitlines(), 1):
        value = raw.partition(";")[0].strip()
        if not value:
            continue
        if head := HEADER.fullmatch(value):
            section, parent = head[1].strip(), (head[2] or "").strip()
            if not section or (head[2] and not parent):
                raise AuditError(f"{filename}:{number} empty section or parent")
            yield Line(filename, number, section, "inherit" if parent else "section", "", parent)
        elif value.startswith("["):
            raise AuditError(f"{filename}:{number} invalid section")
        elif match := FIELD.fullmatch(value):
            if not section:
                raise AuditError(f"{filename}:{number} assignment outside section")
            op = "append" if match[1] == "+" else "set"
            yield Line(filename, number, section, op, match[1], match[2].strip())
        else:
            # Includes prose with an embedded equals sign. Record, never parse.
            yield Line(filename, number, section, "unparsed", "", value)


def load_inputs(root):
    files = {}
    for name, expected in DIGESTS.items():
        path = root / name
        if not path.is_file():
            raise AuditError(f"missing {name}")
        text = path.read_text(encoding="utf-8-sig")
        if hashlib.sha256(text.encode()).hexdigest() != expected:
            raise AuditError(f"{name} differs from pinned {REVISION}. Review sources before reuse.")
        files[name] = list(parse(name, text))
    return files


def test_pattern(files):
    """Block the isolated file's defined symbols, including indirect references."""
    names = {"TestDeliverSpecial", TEST_FILE}
    for row in files[TEST_FILE]:
        if row.field and row.section == "SuperWeaponTypes" and row.value:
            names.add(row.value)
    return re.compile(r"(?<!\w)(?:" + "|".join(map(re.escape, sorted(names))) + r")(?!\w)", re.I)


def check_pack(pattern, directory):
    for path in sorted(directory.rglob("*.ini")):
        if "testing" in path.relative_to(directory).parts:
            continue
        for number, line in enumerate(path.read_text(encoding="utf-8-sig").splitlines(), 1):
            if pattern.search(line.partition(";")[0]):
                raise AuditError(f"{path.name}:{number} test dependency in the default package")


def load_order(files, pattern):
    """Ares new/misc/include.html: finish the parent, then load children depth first.

    These eight inputs are closed. Never interpret an INI value as a filesystem path.
    The project's only permitted reference to test.ini is deliberately isolated.
    """
    seen = set()

    def visit(file, stack):
        if file in stack:
            raise AuditError(f"{file} cyclic include")
        if file in seen:
            raise AuditError(f"{file} duplicate include")
        seen.add(file)
        yield file
        for row in files[file]:
            if row.section == INCLUDE and row.field:
                name = row.value.casefold()
                if name not in files:
                    raise AuditError(f"{row.loc} unknown include")
                if name == TEST_FILE:
                    if file != ROOTS["rules"] or name in seen:
                        raise AuditError(f"{row.loc} unexpected test include")
                    seen.add(name)
                else:
                    yield from visit(name, (*stack, file))
            elif row.op != "unparsed" and any(pattern.search(x) for x in (row.section, row.key, row.value)):
                raise AuditError(f"{row.loc} test dependency in active content")

    order = {stream: list(visit(root, ())) for stream, root in ROOTS.items()}
    if seen != set(files):
        raise AuditError("not reached by declared includes: " + ", ".join(sorted(set(files) - seen)))
    return order


def counts(rows):
    inherited = [r.section for r in rows if r.op == "inherit"]
    return (sum(r.op in ("section", "inherit") for r in rows), sum(r.field for r in rows),
            sum(r.op == "append" for r in rows), len(inherited), len(set(inherited)))


class Ledger:
    """Keep namespaces separate. No blanket case-folding of VIRUS and Virus.

    Source lookups are exact (ra2-decomp src/ini.cpp Find_Section / Find_Entry).
    += retains insertion order, not a fabricated engine registration number.
    For the standardized [child]:[parent] form, inherit absent keys once. This
    input has no competing parents. Never guess between competing definitions.
    """

    def __init__(self, rows):
        self.rows = list(rows)
        self.values = {}
        self.headers = {}
        self.parents = {}
        self.previous = {}
        self.replaced = {}
        self.warnings = []
        self.inherited = {}
        spellings = {}
        for row in self.rows:
            if row.op == "unparsed":
                self.warn("unparsed", row)
            elif not row.field:
                first = spellings.setdefault(row.section.casefold(), row)
                if first.section != row.section:
                    self.warn("distinct_spelling", row, first.loc)
                previous = self.headers.get(row.section)
                if previous:
                    self.warn("repeated_section", row, previous.loc)
                self.headers[row.section] = row
                self.values.setdefault(row.section, {})
                if row.op == "inherit":
                    prior = self.parents.setdefault(row.section, row)
                    if prior is not row:
                        if prior.value != row.value:
                            raise AuditError(f"{row.loc} conflicting parents at {prior.loc}")
                        self.warn("repeated_inheritance", row, prior.loc)
            else:
                fields = self.values[row.section]
                key = ("+" + row.loc) if row.op == "append" else row.key
                old = fields.pop(key, None)
                if old:
                    self.previous[row.loc] = old.loc
                    self.replaced[old.loc] = row.loc
                fields[key] = row
        for section in self.parents:
            self._inherit(section, ())

    def warn(self, code, row, other=""):
        self.warnings.append((code, row.loc, row.section, other))

    def _inherit(self, section, stack):
        if section not in self.parents or section in self.inherited:
            return
        source = self.parents[section]
        parent = source.value
        if parent not in self.values:
            raise AuditError(f"{source.loc} missing parent")
        if parent == section or parent in stack:
            raise AuditError(f"{source.loc} cyclic inheritance")
        self._inherit(parent, (*stack, section))
        declared = self.values[section]
        fallback = {k: v for k, v in self.values[parent].items() if k not in declared}
        self.inherited[section] = fallback
        self.values[section] = {**fallback, **declared}

    def get(self, section, key, default=""):
        row = self.values.get(section, {}).get(key)
        return row.value if row is not None else default


# Only indexed section references. ArmorTypes, for example, is a mapping
# from custom armor names to percentages, not a list of section references.
REGISTERS = {
    "rules": tuple(kind + "Types" for kind in TECH) + (
        "Countries", "TerrainTypes", "SmudgeTypes", "OverlayTypes", "Animations",
        "VoxelAnims", "Particles", "ParticleSystems", "SuperWeaponTypes", "Warheads",
        "Tiberiums", "WeaponTypes", "DigitalDisplayTypes",
    ),
    "sound": ("SoundList",),
}


def registrations(tables):
    records = []
    by_id = {}
    for domain, sections in REGISTERS.items():
        ledger = tables[domain]
        for section in sections:
            target = tables["art"] if section == "Animations" else ledger
            numbers, names = {}, {}
            for row in ledger.rows:
                if row.section != section or not row.field:
                    continue
                if row.op != "append":
                    if not row.key.isdecimal():
                        raise AuditError(f"{row.loc} non-numeric registration")
                    existing = numbers.setdefault(int(row.key), row)
                    if existing is not row:
                        raise AuditError(f"{row.loc} duplicate number at {existing.loc}")
                name = row.value
                found = target.headers.get(name)
                if not name:
                    if section != "SoundList":
                        raise AuditError(f"{row.loc} registration without ID")
                    ledger.warn("empty_registration", row)
                else:
                    existing = names.setdefault(name.casefold(), row)
                    if existing is not row:
                        if section != "SoundList":
                            raise AuditError(f"{row.loc} duplicate name at {existing.loc}")
                        ledger.warn("duplicate_registration", row, existing.loc)
                    # Equal or case-related names across distinct registries
                    # require category-qualified lookup, not deduplication.
                    if other := by_id.get(name.casefold()):
                        if other.section != section:
                            ledger.warn("cross_category_name", row, other.loc)
                    by_id.setdefault(name.casefold(), row)
                    if not found:
                        if section != "OverlayTypes":
                            raise AuditError(f"{row.loc} registration without definition")
                        ledger.warn("no_named_definition", row)
                records.append((domain, section, row.key, name, row.loc, found.loc if found else ""))
    return records


def read_roster():
    with ROSTER.open(encoding="utf-8-sig", newline="") as source:
        expected = {}
        for raw in csv.DictReader(source):
            entry = (raw["Kind"], raw["ID"])
            if entry in expected:
                raise AuditError(f"{ROSTER.name} duplicate object")
            expected[entry] = raw["Atomic"]
        return expected


def roster(rules, expected):
    """Build the roster from the inputs first. The checked-in CSV is a cross-check."""
    registered, found, totals = set(), {}, Counter()
    for kind in TECH:
        for row in rules.values[kind + "Types"].values():
            name = row.value
            registered.add(name)
            try:
                level = int(rules.get(name, "TechLevel", "-1"))
            except ValueError as exc:
                raise AuditError(f"{row.loc} invalid technology level") from exc
            if 1 <= level <= 10:
                totals[kind] += 1
            elif (kind, name) != ("Vehicle", "HIND"):
                continue
            elif level != -1 or "TechLevel" not in rules.values[name]:
                raise AuditError(f"{row.loc} unexpected HIND eligibility")
            found[kind, name] = (kind, name, expected.get((kind, name), ""), level,
                                 row.loc, rules.values[name]["TechLevel"].loc)
    for name, values in rules.values.items():
        if "TechLevel" in values and "Strength" in values and name not in registered:
            rules.warn("unregistered_object", values["TechLevel"])
    if totals != dict(zip(TECH, (52, 30, 41, 2))) or ("Vehicle", "HIND") not in found:
        raise AuditError("expected 125 standard objects plus HIND")
    if found.keys() != expected.keys():
        raise AuditError(f"object kind/ID differs from {ROSTER.name}")
    return list(found.values())


def dependencies(tables, units):
    """Audit the declaration graph only. Do not infer physical MIX availability."""
    rules, art, sound = (tables[name] for name in ("rules", "art", "sound"))
    edges = []
    checked_weapons = set()
    groups = {name: {row.value for row in owner.values.get(name, {}).values() if row.value}
              for name, owner in (("Warheads", rules), ("WeaponTypes", rules),
                                  ("Animations", rules), ("SoundList", sound))}

    def bind(unit, owner, key, target, fallback="", group=None):
        origin = owner.values[unit].get(key)
        source = origin or owner.headers[unit]
        allowed = groups[group] if group else target.headers
        names = []
        for name in (origin.value if origin else fallback).split(","):
            name = name.strip()
            if name.casefold() in ("", "none", "<none>"):
                continue
            symbol = name
            if name not in allowed:
                candidates = [s for s in allowed if s.casefold() == name.casefold()]
                if len(candidates) != 1:
                    raise AuditError(f"{source.loc} missing or ambiguous {key} reference")
                symbol = candidates[0]
            if symbol not in target.headers:
                raise AuditError(f"{source.loc} missing {key} definition")
            if symbol != name:
                owner.warn("reference_case", source, target.headers[symbol].loc)
            names.append(symbol)
            edges.append((unit, key, source.loc, name, target.headers[symbol].loc, symbol))
        return names

    for kind, unit, *_ in units:
        images = bind(unit, rules, "Image", art, unit)
        if len(images) != 1 or not art.get(images[0], "Cameo"):
            raise AuditError(f"{rules.headers[unit].loc} missing Image or Cameo")
        image = images[0]
        if kind == "Infantry" and not bind(image, art, "Sequence", art):
            raise AuditError(f"{art.headers[image].loc} missing infantry sequence")
        for key in art.values[image]:
            if re.fullmatch(r"(Active|Idle|Production)Anim(Two|Three|Four)?(Damaged)?", key):
                bind(image, art, key, art)
        for key in rules.values[unit]:
            if key.startswith("Voice") or re.search(r"Sound[12]?$", key):
                bind(unit, rules, key, sound, group="SoundList")
            if re.fullmatch(r"(Elite)?(Primary|Secondary|Weapon\d+)", key):
                for weapon in bind(unit, rules, key, rules, group="WeaponTypes"):
                    if weapon in checked_weapons:
                        continue
                    checked_weapons.add(weapon)
                    for required, group in (("Warhead", "Warheads"), ("Projectile", None)):
                        if not bind(weapon, rules, required, rules, group=group):
                            raise AuditError(f"{rules.headers[weapon].loc} missing {required}")
                    bind(weapon, rules, "Report", sound, group="SoundList")
                    bind(weapon, rules, "Anim", art, group="Animations")
    return edges


def line_numbers(spec, rows, at):
    for part in spec.split(","):
        match = re.fullmatch(r"([1-9]\d*)(?:\s*-\s*([1-9]\d*))?", part.strip())
        if not match:
            raise AuditError(f"{at} invalid Line")
        start, end = int(match[1]), int(match[2] or match[1])
        if start > end or start not in rows or end not in rows:
            raise AuditError(f"{at} Line endpoints must be active declarations in ascending order")
        for line in range(start, end + 1):
            if line in rows:
                yield rows[line]


def annotations(text, tables):
    """An annotation names an authored field or inheritance, not a guessed default."""
    eligible = defaultdict(dict)
    replaced = set()
    for table in tables.values():
        replaced.update(table.replaced)
        for row in table.rows:
            if row.field or row.op == "inherit":
                eligible[row.file][row.number] = row
    reader = csv.reader(io.StringIO(text, newline=""), strict=True)
    if tuple(next(reader, ())) != ANNOTATION:
        raise AuditError("expected annotation columns " + ",".join(ANNOTATION))
    labels = {}
    for columns in reader:
        at = f"annotations:{reader.line_num}"
        if len(columns) != len(ANNOTATION) or not all(c.strip() for c in columns):
            raise AuditError(f"{at} missing or extra columns")
        filename, span, category, condition, module, preset, evidence = map(str.strip, columns)
        if filename not in eligible:
            raise AuditError(f"{at} unknown or excluded source")
        if category not in CLASSES:
            raise AuditError(f"{at} unknown Class")
        if any(part.strip() not in MODULES for part in module.split("+")):
            raise AuditError(f"{at} unknown Module")
        for row in line_numbers(span, eligible[filename], at):
            if row.loc in labels:
                raise AuditError(f"{at} duplicate coverage of {row.loc}")
            if category == "overridden" and row.loc not in replaced:
                raise AuditError(f"{at} no overriding declaration for {row.loc}")
            if category == "off" and not (
                row.value.casefold() in {"no", "false", "off"}
                or row.value in {"0", ""} and condition not in {"-", "待核"}
            ):
                raise AuditError(f"{at} no explicit disable at {row.loc}")
            labels[row.loc] = (category, condition, module, preset, evidence)
    return labels


PENDING = ("pending", "-", "-", "-", "-")


def coverage(tables, labels, required, *, inheritance=False, resolved=False):
    """Count authored lines, including repeated declarations of the same parent."""
    total = Counter()
    missing = []
    pending = []
    for ledger in tables.values():
        for row in ledger.rows:
            requested = row.op == "inherit" if inheritance else row.field
            if row.file in EXTENSIONS and requested:
                if row.loc not in labels:
                    missing.append(row.loc)
                category = labels.get(row.loc, PENDING)[0]
                total[category] += 1
                if category == "pending":
                    pending.append(row.loc)
    kind = "inheritances" if inheritance else "assignments"
    if (required or resolved) and missing:
        raise AuditError(f"{len(missing)} unannotated extension {kind}, first {missing[0]}")
    if resolved and pending:
        raise AuditError(f"{len(pending)} pending extension {kind}, first {pending[0]}")
    return dict(total), len(missing)


def report_path(name):
    path = REPORT / name
    if path.name != name or path.resolve() != ROOT / "target/m10-completion/yr-standard" / name:
        raise AuditError("report must stay under the local target directory")
    if path.exists() and path.stat().st_nlink != 1:
        raise AuditError("refusing to write through a hard link")
    return path


def csv_report(name, columns, rows):
    with report_path(name).open("w", encoding="utf-8", newline="") as out:
        writer = csv.writer(out, lineterminator="\n")
        writer.writerow(columns)
        writer.writerows(rows)


def write_reports(files, tables, summary, registry, units, edges, labels):
    if REPORT.resolve() != ROOT / "target/m10-completion/yr-standard":
        raise AuditError("report path must stay under the local target directory")
    REPORT.mkdir(parents=True, exist_ok=True)
    headers = ("Stream", "Order", "File", "Line", "Section", "Operation", "Key", "RawValue",
               "Previous", "ReplacedBy", *ANNOTATION[2:])

    def trace(extensions_only):
        for stream, names in summary["load_order"].items():
            ledger = tables[stream]
            ordered = (r for name in names for r in files[name])
            for index, row in enumerate(ordered, 1):
                if extensions_only and (row.file not in EXTENSIONS or not row.field):
                    continue
                op = row.op
                if row.section == INCLUDE and row.field:
                    op = "excluded" if row.value.casefold() == TEST_FILE else "include"
                default = PENDING if op in {"set", "append", "inherit"} else ("",) * 5
                yield (stream, index, row.file, row.number, row.section, op, row.key, row.value,
                       ledger.previous.get(row.loc, ""), ledger.replaced.get(row.loc, ""),
                       *labels.get(row.loc, default))

    csv_report("trace.csv", headers, trace(False))
    csv_report("extensions.csv", headers, trace(True))
    csv_report("effective.csv", ("Stream", "Section", "Order", "Key", "RawValue", "Origin",
                                 "InheritedVia"), (
        (stream, section, index, row.key, row.value, row.loc,
         ledger.parents[section].loc if row.section != section else "")
        for stream, ledger in tables.items() for section, fields in ledger.values.items()
        for index, row in enumerate(fields.values(), 1)
    ))
    csv_report("diagnostics.csv", ("Stream", "Code", "Origin", "Section", "Related"), (
        (stream, *warning) for stream, ledger in tables.items() for warning in ledger.warnings
    ))
    csv_report("registry.csv", ("Stream", "Registry", "Key", "Name", "Origin", "Definition"),
               registry)
    csv_report("roster.csv", ("Kind", "ID", "Atomic", "TechLevel", "Registration", "TechOrigin"),
               units)
    csv_report("dependencies.csv", ("Owner", "Field", "Origin", "Name", "Definition", "Symbol"),
               edges)
    report_path("summary.json").write_text(json.dumps(summary, ensure_ascii=False, indent=2)
                                            + "\n", encoding="utf-8")


def load_tables(root):
    """Validate the pinned sources and apply the formal extensions without writing reports."""
    files = load_inputs(root)
    pattern = test_pattern(files)
    order = load_order(files, pattern)
    check_pack(pattern, PACK)
    for file, expected in EXTENSIONS.items():
        if counts(files[file]) != expected:
            raise AuditError(f"{file} extension declaration counts differ")
    tables = {domain: Ledger(r for name in names for r in files[name] if r.section != INCLUDE)
              for domain, names in order.items()}
    return files, order, tables


def audit(root, notes=None, require_coverage=False, *, require_resolved=False):
    files, order, tables = load_tables(root)
    registry = registrations(tables)
    units = roster(tables["rules"], read_roster())
    edges = dependencies(tables, units)
    labels = annotations(notes.read_text(encoding="utf-8-sig"), tables) if notes else {}
    classes, missing = coverage(tables, labels, require_coverage, resolved=require_resolved)
    inherited, missing_inherited = coverage(tables, labels, require_coverage, inheritance=True,
                                             resolved=require_resolved)
    summary = {
        "scope": "static declarations and references only",
        "revision": REVISION,
        "sha256_utf8_lf": DIGESTS,
        "load_order": order,
        "excluded": [TEST_FILE],
        "extensions": {
            name: dict(zip(("sections", "fields", "appends", "inheritances", "children"),
                           counts(files[name])))
            for name in EXTENSIONS
        },
        "extension_classes": classes,
        "unannotated_extension_fields": missing,
        "extension_inheritance_classes": inherited,
        "unannotated_extension_inheritances": missing_inherited,
        "objects": dict(Counter(kind for kind, _, _, level, *_ in units if 1 <= level <= 10)),
        "additional": ["HIND"],
        "registrations": len(registry),
        "section_references": len(edges),
        "replaced": {stream: len(ledger.replaced) for stream, ledger in tables.items()},
        "diagnostics": dict(Counter(warning[0] for t in tables.values() for warning in t.warnings)),
    }
    write_reports(files, tables, summary, registry, units, edges, labels)
    return summary


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("reference", type=Path, help="Directory containing the eight pinned files")
    parser.add_argument("--annotations", type=Path, help="UTF-8 CSV: " + ",".join(ANNOTATION))
    parser.add_argument("--require-coverage", action="store_true",
                        help="Require annotations for 696 fields and 19 inheritances (pending is valid)")
    parser.add_argument("--require-resolved", action="store_true",
                        help="Require full classification of extension rows, rejecting pending labels")
    args = parser.parse_args()
    try:
        report = audit(args.reference, args.annotations, args.require_coverage,
                       require_resolved=args.require_resolved)
    except (AuditError, csv.Error) as exc:
        parser.exit(1, f"audit failed: {exc}\n")
    except (OSError, UnicodeError) as exc:
        parser.exit(1, f"audit I/O failed ({type(exc).__name__}), check input and report paths\n")
    print("Static declarations only. 125 objects + HIND. Test payload excluded.")
    for file, counts_by_kind in report["extensions"].items():
        print(file, counts_by_kind)
    print(f"{sum(report['extension_classes'].values())} extension assignments:",
          report["extension_classes"], "unannotated:", report["unannotated_extension_fields"])
    print(f"{sum(report['extension_inheritance_classes'].values())} extension inheritances:",
          report["extension_inheritance_classes"], "unannotated:",
          report["unannotated_extension_inheritances"])
    print("Diagnostics:", report["diagnostics"])
    print("Details:", REPORT.relative_to(ROOT).as_posix())


if __name__ == "__main__":
    main()
