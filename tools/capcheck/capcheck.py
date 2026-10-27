#!/usr/bin/env python3
"""capcheck: static least-privilege check of a Microkit .system file for the reflex arc.

Usage: python3 -I tools/capcheck/capcheck.py <file.system>

PD roles are identified by name: cognitive (untrusted brain), guard, actuation. Rules:

  R1 untrusted-writes   cognitive maps no region writable except 'proposal', and 'proposal' is not
                        mapped into actuation (the brain's writes reach only the guard's input).
  R2 approved-writer    a region named 'approved' exists; the guard maps it writable; actuation maps
                        it read-only; no other PD maps it writable; cognitive does not map it.
  R3 state-writer       a region named 'state' exists; actuation maps it writable; every other PD
                        that maps it (guard, cognitive) maps it read-only.
  R4 no-brain-channel   no channel connects cognitive and actuation.
  R5 devices            device memory (phys_addr set) is never mapped into cognitive; actuator
                        devices only into actuation; the guard may map only timer devices
                        (region name starting with 'timer' or 'systimer').
  R6 guard-time-source  the guard declares at least one <irq> (its own timer).
  R7 priorities         priority(guard) > priority(actuation) > priority(cognitive).
  R0 xml                the file is well-formed XML (e.g. no '--' inside a comment).
  R8 well-formed        region sizes are page multiples; per PD: map vaddrs do not overlap,
                        setvar_vaddr symbols are unique, channel and irq ids do not collide;
                        every map names a declared region.

A map with no perms attribute is treated as writable (conservative). Prints PASS/FAIL per rule and
exits 1 if any rule fails.
"""
import re
import sys
import xml.etree.ElementTree as ET

PAGE = 0x1000
ROLES = ("cognitive", "guard", "actuation")


def num(s):
    return int(s.replace("_", ""), 0)


def is_timer(name):
    return name.startswith("timer") or name.startswith("systimer")


def parse(path):
    """Return (root, error). A file that is not well-formed XML (Microkit's parser rejects it too) is
    re-read with comments stripped so the remaining rules can still be reported."""
    try:
        return ET.parse(path).getroot(), None
    except ET.ParseError as e:
        text = re.sub(r"<!--.*?-->", "", open(path, encoding="utf-8").read(), flags=re.S)
        return ET.fromstring(text.encode("utf-8")), str(e)


def load(root):
    regions = {}
    for mr in root.iter("memory_region"):
        regions[mr.get("name")] = {
            "size": mr.get("size"),
            "device": mr.get("phys_addr") is not None,
        }
    pds = {}
    for pd in root.iter("protection_domain"):
        maps = []
        for m in pd.findall("map"):
            perms = m.get("perms", "rw")
            maps.append({
                "mr": m.get("mr"),
                "w": "w" in perms,
                "vaddr": m.get("vaddr"),
                "setvar": m.get("setvar_vaddr"),
            })
        irqs = [i.get("id") for i in pd.findall("irq")]
        pds[pd.get("name")] = {
            "priority": num(pd.get("priority", "0")),
            "maps": maps,
            "irqs": irqs,
        }
    channels = []
    for ch in root.iter("channel"):
        ends = [(e.get("pd"), e.get("id")) for e in ch.findall("end")]
        channels.append(ends)
    return regions, pds, channels


def mappers(pds, region):
    """{pd name: writable?} for every PD that maps `region`."""
    out = {}
    for name, pd in pds.items():
        for m in pd["maps"]:
            if m["mr"] == region:
                out[name] = out.get(name, False) or m["w"]
    return out


def check(path):
    root, err = parse(path)
    regions, pds, channels = load(root)
    results = []

    def rule(rid, ok, why):
        results.append((rid, ok, why))

    if err:
        rule("R0 xml", False, "not well-formed XML (%s); rules below read it with comments stripped" % err)

    missing = [r for r in ROLES if r not in pds]
    if missing:
        rule("R0 roles", False, "missing protection domains: " + ", ".join(missing))
        return results

    # R1
    bad = []
    for m in pds["cognitive"]["maps"]:
        if m["w"] and m["mr"] != "proposal":
            bad.append("cognitive writes '%s'" % m["mr"])
    if "actuation" in mappers(pds, "proposal"):
        bad.append("'proposal' is mapped into actuation")
    rule("R1 untrusted-writes", not bad, "; ".join(bad) or "cognitive writes only 'proposal' (guard input)")

    # R2
    if "approved" not in regions:
        rule("R2 approved-writer", False, "no region named 'approved'")
    else:
        mp = mappers(pds, "approved")
        bad = []
        if not mp.get("guard"):
            bad.append("guard does not map 'approved' writable")
        if "actuation" not in mp:
            bad.append("actuation does not map 'approved'")
        elif mp["actuation"]:
            bad.append("actuation maps 'approved' writable")
        if "cognitive" in mp:
            bad.append("cognitive maps 'approved'")
        others = [p for p, w in mp.items() if w and p != "guard"]
        if others:
            bad.append("other writers: " + ", ".join(sorted(others)))
        rule("R2 approved-writer", not bad, "; ".join(bad) or "only the guard writes 'approved'; actuation reads it")

    # R3
    if "state" not in regions:
        rule("R3 state-writer", False, "no region named 'state'")
    else:
        mp = mappers(pds, "state")
        bad = []
        if not mp.get("actuation"):
            bad.append("actuation does not map 'state' writable")
        others = [p for p, w in mp.items() if w and p != "actuation"]
        if others:
            bad.append("other writers: " + ", ".join(sorted(others)))
        rule("R3 state-writer", not bad, "; ".join(bad) or "only actuation writes 'state'")

    # R4
    bad = [ends for ends in channels if {p for p, _ in ends} == {"cognitive", "actuation"}]
    rule("R4 no-brain-channel", not bad,
         "cognitive<->actuation channel present" if bad else "no channel between cognitive and actuation")

    # R5
    bad = []
    for name, pd in pds.items():
        for m in pd["maps"]:
            reg = regions.get(m["mr"])
            if not reg or not reg["device"]:
                continue
            if name == "cognitive":
                bad.append("cognitive maps device '%s'" % m["mr"])
            elif name == "guard" and not is_timer(m["mr"]):
                bad.append("guard maps non-timer device '%s'" % m["mr"])
            elif name not in ("guard", "actuation"):
                bad.append("%s maps device '%s'" % (name, m["mr"]))
    rule("R5 devices", not bad, "; ".join(bad) or "no device in cognitive; actuator devices only in actuation; guard: timer only")

    # R6
    n = len(pds["guard"]["irqs"])
    rule("R6 guard-time-source", n > 0, "guard has %d irq(s)" % n if n else "guard has no irq (no independent timer)")

    # R7
    g, a, c = pds["guard"]["priority"], pds["actuation"]["priority"], pds["cognitive"]["priority"]
    rule("R7 priorities", g > a > c, "guard %d, actuation %d, cognitive %d" % (g, a, c))

    # R8
    bad = []
    for rname, reg in regions.items():
        if reg["size"] is None or num(reg["size"]) % PAGE:
            bad.append("region '%s' size not a page multiple" % rname)
    for name, pd in pds.items():
        spans, syms = [], set()
        for m in pd["maps"]:
            if m["mr"] not in regions:
                bad.append("%s maps undeclared region '%s'" % (name, m["mr"]))
                continue
            if m["vaddr"] is not None and regions[m["mr"]]["size"] is not None:
                lo = num(m["vaddr"])
                spans.append((lo, lo + num(regions[m["mr"]]["size"]), m["mr"]))
            if m["setvar"]:
                if m["setvar"] in syms:
                    bad.append("%s: duplicate setvar '%s'" % (name, m["setvar"]))
                syms.add(m["setvar"])
        spans.sort()
        for (l1, h1, n1), (l2, _, n2) in zip(spans, spans[1:]):
            if l2 < h1:
                bad.append("%s: '%s' overlaps '%s'" % (name, n1, n2))
        ids = [i for ends in channels for p, i in ends if p == name] + pd["irqs"]
        dup = sorted({i for i in ids if ids.count(i) > 1})
        if dup:
            bad.append("%s: channel/irq id collision %s" % (name, ",".join(dup)))
    rule("R8 well-formed", not bad, "; ".join(bad) or "sizes, vaddrs, symbols and ids consistent")
    return results


def main(argv):
    if len(argv) != 2:
        print("usage: capcheck.py <file.system>", file=sys.stderr)
        return 2
    results = check(argv[1])
    for rid, ok, why in results:
        print("%s %-22s %s" % ("PASS" if ok else "FAIL", rid, why))
    failed = sum(1 for _, ok, _ in results if not ok)
    print("%s: %s (%d/%d rules failed)" % (argv[1], "FAIL" if failed else "PASS", failed, len(results)))
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
