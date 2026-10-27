#!/usr/bin/env bash
# Asserts capcheck outcomes: v1 files FAIL, v2 files PASS, and each single-rule mutation of the v2
# file FAILs on the rule it breaks (so "v1 fails" does not rest on one rule).
# Usage: bash tools/capcheck/test_capcheck.sh   (from anywhere; dependency-free)
set -u
here=$(cd "$(dirname "$0")" && pwd)
repo=$(cd "$here/../.." && pwd)
cc="python3 -I $here/capcheck.py"
tmp=$(mktemp -d "${TMPDIR:-/tmp}/capcheck.XXXXXX")
trap 'rm -rf "$tmp"' EXIT
fails=0

expect() { # expect <PASS|FAIL> <file> [rule-id]
    out=$($cc "$2" 2>&1); rc=$?
    if [ "$1" = PASS ]; then
        [ $rc -eq 0 ] && echo "ok   PASS $2" || { echo "BAD  expected PASS: $2"; echo "$out"; fails=$((fails+1)); }
    else
        if [ $rc -ne 0 ] && { [ -z "${3:-}" ] || echo "$out" | grep -q "^FAIL $3"; }; then
            echo "ok   FAIL $2 ${3:-}"
        else
            echo "BAD  expected FAIL ${3:-}: $2"; echo "$out"; fails=$((fails+1))
        fi
    fi
}

expect FAIL "$repo/kernel/reflex.system" R1
expect FAIL "$repo/kernel/reflex.system" R4
expect FAIL "$repo/kernel/reflex.system" R6
expect FAIL "$repo/kernel/reflex-hw.system" R1
expect FAIL "$repo/kernel/reflex-hw.system" R4
expect PASS "$repo/kernel/v2/reflex-v2.system"
expect PASS "$repo/kernel/v2/reflex-hw-v2.system"

v2="$repo/kernel/v2/reflex-v2.system"
hw="$repo/kernel/v2/reflex-hw-v2.system"
mut() { # mut <name> <rule> <source> <python replacement script: s -> s>
    python3 -I -c "import sys; s=open(sys.argv[1]).read(); t=$4; assert t!=s, 'mutation did not apply'; open(sys.argv[2],'w').write(t)" "$3" "$tmp/$1.system" \
        || { echo "BAD  mutation $1 did not apply"; fails=$((fails+1)); return; }
    expect FAIL "$tmp/$1.system" "$2"
}
mut brain_rw_state      R1 "$v2" 's.replace("<map mr=\"state\"     vaddr=\"0x2_000_001_000\" perms=\"r\"  cached=\"true\" setvar_vaddr=\"state_vaddr\" />", "<map mr=\"state\"     vaddr=\"0x2_000_001_000\" perms=\"rw\" cached=\"true\" setvar_vaddr=\"state_vaddr\" />", 1)'
mut brain_maps_approved R2 "$v2" 's.replace("<map mr=\"telemetry\" vaddr=\"0x2_000_003_000\" perms=\"r\"", "<map mr=\"approved\"  vaddr=\"0x2_000_002_000\" perms=\"r\"  /><map mr=\"telemetry\" vaddr=\"0x2_000_003_000\" perms=\"r\"", 1)'
mut actuation_rw_approved R2 "$v2" 's.replace("<map mr=\"approved\"  vaddr=\"0x2_000_002_000\" perms=\"r\" ", "<map mr=\"approved\"  vaddr=\"0x2_000_002_000\" perms=\"rw\"", 1)'
mut no_approved         R2 "$v2" 's.replace("name=\"approved\"", "name=\"approved2\"")'
mut guard_rw_state      R3 "$v2" 's.replace("<map mr=\"state\"     vaddr=\"0x2_000_001_000\" perms=\"r\"  cached=\"true\" setvar_vaddr=\"state_vaddr\" />\n        <map mr=\"approved\"", "<map mr=\"state\"     vaddr=\"0x2_000_001_000\" perms=\"rw\" cached=\"true\" setvar_vaddr=\"state_vaddr\" />\n        <map mr=\"approved\"", 1)'
mut brain_channel       R4 "$v2" 's.replace("</system>", "<channel><end pd=\"cognitive\" id=\"5\" /><end pd=\"actuation\" id=\"5\" /></channel>\n</system>")'
mut gpio_in_brain       R5 "$hw" 's.replace("setvar_vaddr=\"telemetry_vaddr\" />\n    </protection_domain>\n\n    <protection_domain name=\"guard\"", "setvar_vaddr=\"telemetry_vaddr\" />\n        <map mr=\"gpio\" vaddr=\"0x3_000_000\" perms=\"rw\" cached=\"false\" />\n    </protection_domain>\n\n    <protection_domain name=\"guard\"", 1)'
mut pwm_in_guard        R5 "$hw" 's.replace("setvar_vaddr=\"timer_vaddr\" />\n        <!-- system timer compare channel 1", "setvar_vaddr=\"timer_vaddr\" />\n        <map mr=\"pwm\" vaddr=\"0x3_004_000\" perms=\"rw\" cached=\"false\" />\n        <!-- system timer compare channel 1", 1)'
mut no_guard_irq        R6 "$v2" 's.replace("<irq irq=\"27\" id=\"2\" trigger=\"level\" />", "")'
mut prio_swap           R7 "$v2" 's.replace("name=\"actuation\" priority=\"200\"", "name=\"actuation\" priority=\"254\"")'
mut irq_id_clash        R8 "$v2" 's.replace("<irq irq=\"27\" id=\"2\"", "<irq irq=\"27\" id=\"1\"")'
mut comment_dashes      R0 "$v2" 's.replace("Specification: not built", "Specification -- not built", 1)'

if [ $fails -eq 0 ]; then echo "test_capcheck: all assertions passed"; else echo "test_capcheck: $fails assertion(s) failed"; exit 1; fi
