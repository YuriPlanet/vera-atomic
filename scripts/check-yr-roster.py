# Copyright (c) 2026 VERA Atomic Contributors
# SPDX-License-Identifier: GPL-3.0-only
"""Compare the YR 1.001 registry and the default pack against their respective reference tables."""

import argparse
import csv
import io
import re
import runpy
import sys
from fractions import Fraction
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
PACK = ROOT / "crates/engine-client/scenarios/skirmish-pack"
MATRIX = ROOT / "docs/reference/unit-registry.csv"
KINDS = ("Building", "Infantry", "Vehicle", "Aircraft")
FIELDS = ("TechLevel", "Cost", "Strength", "Armor", "Sight", "Speed", "ROT", "Power",
          "BuildLimit", "RequiredHouses", "ForbiddenHouses", "Prerequisite")


def read(path):
    # Keep section names case sensitive. VIRUS is infantry, Virus is a warhead.
    sections = {}
    section = {}
    for raw in path.read_bytes().decode("latin-1").splitlines():
        line = raw.partition(";")[0].strip()
        if header := re.match(r"^\[([^\]]+)\]", line):
            section = sections.setdefault(header[1], {})
        elif "=" in line:
            key, value = line.split("=", 1)
            section[key.strip().lower()] = value.strip()
    return sections


def standard_tables(directory):
    audit = runpy.run_path(str(Path(__file__).with_name("check-yr-standard.py")))
    try:
        _, _, tables = audit["load_tables"](directory)
    except audit["AuditError"] as exc:
        raise SystemExit(f"Standard package: {exc}") from exc

    def fields(ledger):
        return {name: {key.lower(): row.value for key, row in section.items()}
                for name, section in ledger.values.items()}

    return fields(tables["rules"]), fields(tables["art"])


def pack_sources(entry):
    """Follow only the authored manifest, including nested preset libraries."""
    root = entry.resolve().parent
    sources = {}

    def visit(path):
        path = path.resolve()
        if not path.is_relative_to(root) or path in sources:
            raise SystemExit(f"Invalid or repeated pack include: {path.name}")
        fields = read(path)
        sources[path] = fields
        for name in fields.pop("#include", {}).values():
            visit(path.parent / name)

    visit(entry)
    return sources


def pack_sections(sources):
    return {key: value for sections in sources.values() for key, value in sections.items()}


def roster(rules, art):
    for kind in KINDS:
        for name in sorted(set(rules[kind + "Types"].values())):
            obj = rules.get(name, {})
            if not 1 <= int(obj.get("techlevel", -1)) <= 10:
                continue
            yield registry_row(kind, name, obj, art)
    # Keep the retail values for additional playable objects outside levels 1..10.
    for kind, name in (("Vehicle", "HIND"),):
        if name not in rules[kind + "Types"].values() or int(rules[name]["techlevel"]) != -1:
            raise SystemExit(f"Unexpected extension registration: {kind} {name}")
        yield registry_row(kind, name, rules[name], art)


def registry_row(kind, name, obj, art):
    image = obj.get("image", name)
    sprite = art.get(image, {})
    return [kind, name, name,
           *(obj.get(key.lower(), "") for key in FIELDS),
           obj.get("primary") or obj.get("weapon1", ""),
           obj.get("secondary") or obj.get("weapon2", ""),
           image, sprite.get("cameo", ""), sprite.get("foundation", "")]


def check_reference_links(rows, rules, art, sounds):
    """Check declaration edges only. Physical file decoding is a separate gate."""
    def resolve(table, key, owner):
        if key in table:
            return key
        # Only fall back to a unique case-folded spelling on a reference.
        matches = [k for k in table if k.casefold() == key.casefold()]
        if len(matches) != 1:
            raise SystemExit(f"{owner}: missing or ambiguous reference {key!r}")
        return matches[0]

    effects = set()
    voices = set()
    sequences = set()
    animations = set()
    for kind, name, *fields in rows:
        primary, secondary, image, cameo, _ = fields[-5:]
        sprite = art[resolve(art, image, name)]
        if not cameo:
            raise SystemExit(f"{name}: no reference Cameo")
        if kind == "Infantry":
            sequences.add(resolve(art, sprite.get("sequence", ""), name))
        for key, value in sprite.items():
            if re.fullmatch(r"activeanim(two|three|four)?(damaged)?", key):
                animations.add(resolve(art, value, name))
        for ref in (primary, secondary):
            if ref and ref.casefold() != "none":
                effects.add(resolve(rules, ref, name))
        for key in ("voiceselect", "voicemove", "voiceattack", "diesound", "movesound", "createsound"):
            ref = rules[name].get(key)
            if ref:
                voices.add(resolve(sounds, ref, name))
    for sound in sorted(voices):
        if not sounds[sound].get("sounds"):
            raise SystemExit(f"{sound}: no sound list")
    for key in ("warhead", "projectile"):
        refs = {resolve(rules, rules[effect].get(key, ""), effect) for effect in sorted(effects)}
        print(f"Reference {key}: {len(refs)}")
    print(f"Reference weapons: {len(effects)}, sequences: {len(sequences)}, "
          f"active animations: {len(animations)}, sound lists: {len(voices)}")


def related_forms(rows, rules):
    # A reference to a second object is not another technology entry.
    yield ["Kind", "ID", "Relation", "Reference", "ReferenceType", "TechLevel", "Image"]
    categories = {}
    for kind in KINDS:
        for name in rules[kind + "Types"].values():
            categories.setdefault(name, set()).add(kind)
    for kind, name, *_ in rows:
        obj = rules[name]
        for prop in ("FreeUnit", "DeploysInto", "UndeploysInto", "Enslaves", "Spawns", "UnloadingClass"):
            target = obj.get(prop.lower())
            if not target:
                continue
            kinds = categories.get(target, set())
            if len(kinds) != 1 or target not in rules:
                raise SystemExit(f"{kind} {name}.{prop}: invalid reference {target}")
            child = rules[target]
            yield [kind, name, prop, target, next(iter(kinds)), child.get("techlevel", ""), child.get("image", target)]
        if obj.get("deployfire", "").lower() == "yes":
            yield [kind, name, "DeployFire", name, "Mode", "", obj.get("image", name)]


def access_matrix(rows):
    # Require a reviewed disposition, even for reference-only entries. Do not infer
    # playability from a Cameo, a public name, or an unused production declaration.
    with MATRIX.with_name("production-access.csv").open(encoding="utf-8", newline="") as stream:
        records = list(csv.DictReader(stream))
    key_order = [(entry["Kind"], entry["ID"]) for entry in records]
    if key_order != [(kind, name) for kind, name, *_ in rows] or len(set(key_order)) != len(records):
        raise SystemExit("Access matrix must match the registry exactly once in registry order")
    for entry in records:
        if not entry["Scope"].strip():
            raise SystemExit(f"Empty scope for {entry['Kind']} {entry['ID']}")
    return {key: (entry["Access"], entry["Declaration"]) for key, entry in zip(key_order, records)}


def check_training(definitions, rows, rules):
    # Reference work is 54 stages of 1..255 frames each. Exit time is separate.
    general = rules["General"]
    rate = Fraction(general["buildspeed"]) * 900 / 1000
    wall = Fraction(general["wallbuildspeedcoefficient"])
    originals = {template: rules[name] for _, name, template, *_ in rows}
    products = set()
    for section, options in definitions.items():
        if not section.startswith("Ability:"):
            continue
        for route in ("trainunit.", "buildstructure.", "trainsupportunit."):
            template = options.get(route + "product")
            if not template or template not in originals:
                continue
            obj = originals[template]
            cost = int(obj["cost"])
            multiplier = Fraction(obj.get("buildtimemultiplier", "1"))
            if obj.get("wall", "").lower() == "yes":
                multiplier *= wall
            frames = 54 * min(255, max(1, rate * cost * multiplier // 54))
            for key, expected in (("cost", cost), ("frames", frames)):
                if options.get(route + key) != str(expected):
                    raise SystemExit(f"{section} {template}: expected {route}{key}={expected}")
            products.add(template)
    print(f"Matched direct costs and training times: {len(products)}")
    return products


ANIMATION = re.compile(r"(active|special|idle|production|super)anim(two|three|four)?(damaged)?")
# These sheets are absent in all seven original image candidates. GAREFN
# keeps L3 on its highest optional tier. The gap generator retains its body.
MISSING_SHEETS = {("GAGAP", "GAGAP_A"), ("GAGAP", "GAGAP_AD"), ("GAREFN", "GAREFNL4")}


def image_key(name):
    """Theater discovery substitutes only the second letter."""
    return (name[:1] + name[2:]).upper()


def animation_slots(body):
    for slot, name in body.items():
        if ANIMATION.fullmatch(slot) and name.strip().lower() not in ("", "none", "<none>"):
            yield slot, name


def matching_slots(body, art, image, start, frames, damaged):
    slots = [(slot, art.get(name, {})) for slot, name in animation_slots(body)
             if image_key(art.get(name, {}).get("image", name)) == image_key(Path(image).stem)]
    if not slots:
        raise SystemExit(f"{image}: missing ART slot depth")
    # A layer with no health condition may cover both damage bands. An
    # explicit condition must never match the other band by default.
    matches = set()
    for slot, clip in slots:
        if damaged is not None and slot.endswith("damaged") != damaged:
            continue
        first = int(clip.get("start", 0))
        repeat = int(clip.get("loopstart", first))
        end = int(clip.get("loopend", -1))
        if start not in (first, repeat) or (end > repeat and start + frames != end):
            continue
        # A one-shot sheet can give an exclusive End or the length of a
        # later segment (e.g. service arms). A reverse LoopEnd may equal Start.
        stop = int(clip.get("end", -1))
        if end <= repeat and stop > 0 and start + frames != (stop if stop > first else first + stop):
            continue
        matches.add(slot)
    if not matches:
        raise SystemExit(f"{image}: no matching ART frame range [{start}, {start + frames})")
    return matches


def body_animation_slots(image, art, fields, damaged):
    """Only an actual closed pose can satisfy the corresponding ART slot."""
    sheet = fields.get("image", "")
    if not sheet or image_key(Path(sheet).stem) == image_key(image):
        return set()
    if damaged and (fields.get("role") != "ReplaceBody" or "when.healthatmost" not in fields):
        return set()
    start = int(fields.get("idle.start", 0))
    if int(fields.get("idle.frames", 1)) != 1:
        return set()
    matches = set()
    for slot, name in animation_slots(art[image]):
        clip = art.get(name, {})
        if (slot.endswith("damaged") == damaged
                and image_key(clip.get("image", name)) == image_key(Path(sheet).stem)
                and int(clip.get("start", 0)) == start
                and int(clip.get("loopend", 0)) == start + 1):
            matches.add(slot)
    return matches


def slot_depth(body, slots):
    # Damage variants inherit the host slot's adjustment.
    candidates = set()
    for slot in slots:
        stem = slot.removesuffix("damaged")
        candidates.add((int(body.get(stem + "zadjust", 0)), int(body.get(stem + "ysort", 0))))
    if len(candidates) > 1:
        return None  # One sprite can serve different forward and reverse slots.
    z, sort = candidates.pop()
    # The draw point is the NW corner, 256 leptons before the cell's centre
    # in X+Y. Atomic measures sort adjustments in projected screen rows.
    return 2 - z, round((sort - 256) * 15 / 256)


def check_fixed_rate(section, effective, slots, body, art):
    """Ordinary strips with Normalized=no keep a fixed number of ticks per frame."""
    if int(effective.get("idle.frames", 1)) < 2 or "when.delivery" in effective:
        return  # The transfer animation is synchronized to the depot's service clock.
    for slot in slots:
        clip = art[body[slot]]
        rate = int(clip.get("rate", 0))
        if rate <= 0 or clip.get("normalized", "no").lower() in ("yes", "true", "1"):
            continue
        delay = max(1, 900 // rate)
        if (int(effective.get("idle.ticks", 1)) != delay
                or "idle.ticksbyrate" in effective or "idle.cyclebyrate" in effective):
            raise SystemExit(f"[{section}] ART [{body[slot]}] requires fixed Idle.Ticks={delay}")


def check_animation_coverage(covered, rules, art):
    missing = []
    unavailable = []
    for name, seen in sorted(covered.items()):
        body = art[rules[name].get("image", name)]
        for slot, animation in animation_slots(body):
            if slot not in seen:
                target = unavailable if (name, animation) in MISSING_SHEETS else missing
                target.append(f"[{name}] {slot}={animation}")
    if missing:
        raise SystemExit("Unbound building animation slots:\n" + "\n".join(missing))
    print(f"Bound ART slots: {sum(map(len, covered.values()))}. "
          f"Unavailable retail sheets: {', '.join(unavailable) or 'none'}")


def check_layer_depths(visuals, buildings, rules, art, covered):
    counts = {}
    layered = {}
    mismatches = []
    for section, fields in visuals.items():
        if not section.startswith("Layer:"):
            continue
        _, names, layer = section.split(":")
        preset = fields.get("@preset", "")
        effective = visuals.get("VisualPreset:" + preset, {}) | fields
        for template in names.split(","):
            name = template.strip().removesuffix("_OnMap")
            if name not in buildings:
                continue
            obj = rules[name]
            body = art[obj.get("image", name)]
            # Door bodies and floors use their draw paths, not animation slots.
            if preset == "YRBuildingBackplateStyle":
                if (image_key(Path(effective["image"]).stem) != image_key(obj.get("image", name))
                        or effective.get("order") != "Behind"
                        or int(effective.get("idle.start", 0)) != int("when.healthatmost" in effective)):
                    raise SystemExit(f"[{section}] expected the original backing sheet and damage band")
                group = "backplate"
                expected = (-1, 0, "Building", "yes")
            elif preset in ("YRBayDoorStyle", "YRBayDamagedStyle"):
                group = "door"
                expected = (40 if layer.startswith("Layer_Roof") else 20, 0, "Building", "yes")
            elif preset == "YRBayFloorStyle" or layer == "Layer_Bib":
                group = "floor"
                expected = (3 if layer == "Layer_Bib" else 2, 0, "Ground", "yes")
            elif effective.get("kind") == "VXL":
                if obj.get("turretanimisvoxel", "").lower() not in ("yes", "true", "1"):
                    raise SystemExit(f"[{section}] no voxel turret in rules")
                # Building art is lifted by half a tile. Anchor is subtracted.
                anchor = -int(obj.get("turretanimx", 0)), 15 - int(obj.get("turretanimy", 0))
                if tuple(map(int, effective["anchor"].split(","))) != anchor:
                    raise SystemExit(f"[{section}] expected Anchor={anchor} from turret draw point")
                group = "voxel"
                expected = (-int(obj["turretanimzadjust"]), -13, "Mounted", "no")
            elif preset == "YRDamagedBodyStyle":
                covered[name].update(body_animation_slots(obj.get("image", name), art, effective, True))
                continue
            elif preset in ("YRBuildUpStyle", "YRDeployStructureStyle", "YRPowerIconStyle", "YRRepairIconStyle"):
                continue
            else:
                group = "animation"
                health = ("when.healthatmost" in effective if
                          {"when.healthatmost", "when.healthabove"} & effective.keys() else None)
                slots = matching_slots(body, art, effective["image"], int(effective.get("idle.start", 0)),
                                       int(effective.get("idle.frames", 1)), health)
                if effective.get("when.publictimer"):
                    reverse = effective.get("playback") == "ReverseThenHide"
                    slots = {s for s in slots if (art[body[s]].get("reverse") == "yes") == reverse}
                    if not slots:
                        raise SystemExit(f"[{section}] wrong playback direction")
                covered[name].update(slots)
                depth = slot_depth(body, slots)
                if depth is None:
                    # Multi-slot composites have a client-defined back/front pair.
                    # Validate both passes without claiming a unique ART ZAdjust.
                    direction = effective.get("playback")
                    order = effective.get("order")
                    if direction not in ("Once", "Reverse") or order not in ("Above", "Behind"):
                        raise SystemExit(f"[{section}] ambiguous ART slots without an explicit pass")
                    bias = int(fields["depthbias"])
                    passes = layered.setdefault((template, direction), {})
                    if passes.setdefault(order, bias) != bias:
                        raise SystemExit(f"[{section}] inconsistent damage layer depth")
                    group = "composite"
                    depth = (bias, -15)
                else:
                    check_fixed_rate(section, effective, slots, body, art)
                if effective.get("role") == "ReplaceBody":
                    expected = (depth[0], 0, "Building", "yes")
                else:
                    expected = (*depth, "Mounted", "no")
            actual = (int(effective.get("depthbias", 0)), int(effective.get("ysortadjust", 0)),
                      effective.get("depthmode", "Building"), effective.get("depthwrite", "yes"))
            if actual != expected:
                mismatches.append(f"[{section}] depth {actual}, expected {expected}")
            counts[group] = counts.get(group, 0) + 1
    if mismatches:
        raise SystemExit("\n".join(mismatches))
    for key, passes in layered.items():
        if not passes.keys() == {"Behind", "Above"} or passes["Behind"] >= passes["Above"]:
            raise SystemExit(f"{key}: incomplete or inverted composite layers")
    print("Checked building layers (composite = relative order only):", counts)


def check_brackets(visuals, definitions, buildings, rules, art):
    """Check the authored source of the projected height. The client tests verify pixel rounding."""
    checked = 0
    for section, fields in visuals.items():
        if not section.startswith("HealthBar:"):
            continue
        style = visuals.get("VisualPreset:" + fields.get("@preset", ""), {}) | fields
        for template in map(str.strip, style["templates"].split(",")):
            name = template.removesuffix("_OnMap")
            if name not in buildings:
                continue
            image = rules[name].get("image", name)
            expected = int(art[image].get("height", 2))
            actual = style.get("bracketlevels")
            if actual == "Collider":
                actual = definitions.get("Entity:" + template, {}).get("buildingroof.levels")
            if actual is None or int(actual) != expected:
                raise SystemExit(f"[{section}] {template} bracket height {actual}, "
                                 f"expected {expected} from ART [{image}]")
            checked += 1
    print(f"Matched building bracket heights: {checked}")


def check_building_offsets(rules, art, definitions):
    """Audit primary declarations. The client tests also verify expanded layer inheritance."""
    buildings = set(rules["BuildingTypes"].values())
    sources = pack_sources(PACK / "visuals.ini")
    covered = {}
    checked = shifted = 0
    visuals = pack_sections(sources)
    for path, sections in sources.items():
        for section, fields in sections.items():
            kind, _, names = section.partition(":")
            if kind not in ("Visual", "OptionalVisual"):
                continue
            fields = visuals.get("VisualPreset:" + fields.get("@preset", ""), {}) | fields
            for template in names.split(","):
                name = template.strip().removesuffix("_OnMap")
                if name not in buildings:
                    continue
                image = rules[name].get("image", name)
                slots = covered.setdefault(name, set())
                slots.update(body_animation_slots(image, art, fields, False))
                expected = art[image].get("zshapepointmove", "0,0")
                actual = fields.get("zshapepointmove", "0,0")
                if tuple(map(int, actual.split(","))) != tuple(map(int, expected.split(","))):
                    raise SystemExit(f"{path.name} [{section}] ZShapePointMove={actual}, "
                                     f"expected {expected} from ART [{image}]")
                bias = -int(art[image].get("normalzadjust", 0))
                if int(fields.get("depthbias", 0)) != bias:
                    raise SystemExit(f"{path.name} [{section}] expected DepthBias={bias} from ART [{image}]")
                checked += 1
                shifted += expected != "0,0"
    storage = pack_sections(pack_sources(PACK / "visuals/profiles/storage.ini"))
    check_layer_depths(visuals | storage, buildings, rules, art, covered)
    check_animation_coverage(covered, rules, art)
    check_brackets(visuals, definitions, buildings, rules, art)
    print(f"Matched building ZShapePointMove and NormalZAdjust: {checked} ({shifted} shifted)")


def inventory(rows, rules, definitions):
    """Report declarations only. Admission and successful production require runtime tests."""
    products = check_training(definitions, rows, rules)
    # Validate country and prerequisite references against the supplied registry.
    countries = set(rules["Countries"].values())
    buildings = set(rules["BuildingTypes"].values())
    groups = {}
    for group in ("power", "factory", "barracks", "radar", "tech", "proc"):
        members = rules["General"]["prerequisite" + group].split(",")
        groups[group] = {member.strip() for member in members}
        if not groups[group] <= buildings:
            raise SystemExit(f"Invalid prerequisite group {group}: {groups[group] - buildings}")
    alternate = rules["General"]["prerequisiteprocalternate"]
    if alternate not in rules["VehicleTypes"].values():
        raise SystemExit(f"Unknown alternative resource provider {alternate}")
    for kind, name, *_ in rows:
        obj = rules[name]
        for key in ("requiredhouses", "forbiddenhouses", "prerequisite"):
            for value in filter(None, map(str.strip, obj.get(key, "").split(","))):
                if key == "prerequisite":
                    if value in buildings or value.lower() in groups:
                        continue
                elif value in countries:
                    continue
                raise SystemExit(f"{kind} {name}: unknown {key} reference {value}")
    access = access_matrix(rows)
    sidebar = pack_sections(pack_sources(PACK / "sidebar.ini"))
    allowed = {
        "preview only": {"待开放"},
        "production declared": {"前置可用", "基础可用", "完整可用"},
    }
    groups = {}
    for kind, name, template, *_, row_cameo, _footprint in rows:
        entity = definitions.get(f"Entity:{template}")
        card = f"Locked{template}"
        preview = sidebar.get(f"Button:{card}", {})
        if entity is None:
            gate = definitions.get(f"UiButton:{card}", {})
            if (preview.get("action") != "Unavailable" or not preview.get("note")
                    or preview.get("rulebutton") != card or "ability" in preview
                    or not gate.get("visiblecondition") or gate.get("@publicbinding") != "yes"
                    or preview.get("cameo", "").lower() != f"{row_cameo}.shp".lower()):
                raise SystemExit(f"Missing checked preview of {kind} {template}")
            group = "preview only"
        elif preview:
            raise SystemExit(f"Live template {template} still has a disabled duplicate")
        elif entity.get("@publicbinding", "").lower() not in {"yes", "true"}:
            raise SystemExit(f"Missing public binding for {kind} {template}")
        elif template in products:
            group = "production declared"
        else:
            raise SystemExit(f"No production declaration for {template}")
        level, expected = access[kind, name]
        if expected != group or level not in allowed[group]:
            raise SystemExit(f"{kind} {name}: review {level!r} against {group!r}")
        groups.setdefault(group, []).append(name)
    for label, names in sorted(groups.items()):
        print(f"{label} ({len(names)}): {', '.join(names)}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("reference", type=Path, help="Original INI directory, outside the project")
    parser.add_argument("--standard", type=Path, help="Pinned standard INIs with all formal extensions")
    report = parser.add_mutually_exclusive_group()
    report.add_argument("--print-matrix", action="store_true", help="Print the reference CSV")
    report.add_argument("--print-forms", action="store_true", help="Print attached objects and deployed modes")
    args = parser.parse_args()
    rules = read(args.reference / "rulesmd.ini")
    art = read(args.reference / "artmd.ini")
    rows = list(roster(rules, art))
    forms = list(related_forms(rows, rules))
    if args.print_forms:
        csv.writer(sys.stdout, lineterminator="\n").writerows(forms)
        return
    table = io.StringIO()
    writer = csv.writer(table, lineterminator="\n")
    writer.writerow(["Kind", "ID", "Atomic", *FIELDS, "Primary", "Secondary", "Image", "Cameo", "Foundation"])
    writer.writerows(rows)
    if args.print_matrix:
        print(table.getvalue(), end="")
        return
    expected = list(csv.reader(MATRIX.read_text(encoding="utf-8").splitlines()))
    actual = list(csv.reader(table.getvalue().splitlines()))
    if expected != actual:
        raise SystemExit("Registry differs. Compare --print-matrix with " + MATRIX.name)
    for kind in KINDS:
        names = [row[1] for row in rows if row[0] == kind]
        print(f"{kind}: {len(names)}")
    other = MATRIX.with_name("unit-forms.csv")
    if list(csv.reader(other.read_text(encoding="utf-8").splitlines())) != forms:
        raise SystemExit("Auxiliary references differ. Compare --print-forms with " + other.name)
    print(f"Related forms: {len(forms) - 1}")
    check_reference_links(rows, rules, art, read(args.reference / "soundmd.ini"))
    if args.standard:
        rules, art = standard_tables(args.standard)
    else:
        print("Comparing pack against raw retail INIs. Use --standard for the default pack.")
    definitions = pack_sections(pack_sources(PACK / "rules.ini"))
    check_building_offsets(rules, art, definitions)
    inventory(rows, rules, definitions)


if __name__ == "__main__":
    main()
