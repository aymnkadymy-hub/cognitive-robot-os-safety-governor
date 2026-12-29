//! Architectural, security-boundary, and static RAM budget gates.
//!
//! Inspired by Firmware/EspressoOS budget and privilege tests: automatically verifies on every
//! `cargo test --workspace` that:
//! 1. Both Microkit XML descriptions enforce single-writer 3-page MMU isolation (Formal Assumption A2).
//! 2. `SafetyMemory<128, 2>` and IPC wire frames stay strictly within their static RAM / page budgets.
//! 3. `#![forbid(unsafe_code)]` is enforced across all safety, ABI, cognition, HAL, policy, and body crates.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use governor_abi::{ApprovalFrame, ProposalFrame, SensorFrame, PAGE_SIZE};
use safety_memory::SafetyMemory;

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .to_path_buf()
}

fn parse_pd_maps(xml: &str) -> HashMap<String, HashMap<String, String>> {
    let mut result: HashMap<String, HashMap<String, String>> = HashMap::new();
    let mut current_pd: Option<String> = None;

    for raw_line in xml.lines() {
        let line = raw_line.trim();
        if line.starts_with("<protection_domain ") {
            let name = extract_attr(line, "name").expect("pd name");
            current_pd = Some(name.clone());
            result.entry(name).or_default();
        } else if line.starts_with("</protection_domain>") {
            current_pd = None;
        } else if line.starts_with("<map ") {
            if let Some(pd) = &current_pd {
                let mr = extract_attr(line, "mr").expect("map mr");
                let perms = extract_attr(line, "perms").expect("map perms");
                result.get_mut(pd).unwrap().insert(mr, perms);
            }
        }
    }
    result
}

fn extract_attr(line: &str, key: &str) -> Option<String> {
    let needle = format!("{key}=\"");
    let start = line.find(&needle)? + needle.len();
    let end = line[start..].find('"')? + start;
    Some(line[start..end].to_string())
}

#[test]
fn microkit_system_descriptions_enforce_least_privilege_single_writer_shm() {
    let root = repo_root();
    for sys_file in [
        "system/microkit/reflex.system",
        "system/microkit/reflex-hw.system",
    ] {
        let xml = fs::read_to_string(root.join(sys_file))
            .unwrap_or_else(|e| panic!("failed to read {sys_file}: {e}"));
        let pds = parse_pd_maps(&xml);

        let cog = pds.get("cognitive").expect("cognitive PD present");
        let grd = pds.get("guard").expect("guard PD present");
        let act = pds.get("actuation").expect("actuation PD present");

        // Formal Assumption (A2): cognitive PD MUST NOT map approved_shm at all, and reads sensor_shm RO.
        assert!(
            !cog.contains_key("approved_shm"),
            "{sys_file}: untrusted cognitive PD must never map approved_shm"
        );
        assert_eq!(cog.get("sensor_shm").map(String::as_str), Some("r"));
        assert_eq!(cog.get("proposal_shm").map(String::as_str), Some("rw"));

        // Guard PD is the sole writer of approved_shm and reads both inputs RO.
        assert_eq!(grd.get("sensor_shm").map(String::as_str), Some("r"));
        assert_eq!(grd.get("proposal_shm").map(String::as_str), Some("r"));
        assert_eq!(grd.get("approved_shm").map(String::as_str), Some("rw"));

        // Actuation PD reads approved_shm RO, writes sensor_shm RW, and never sees proposal_shm.
        assert!(
            !act.contains_key("proposal_shm"),
            "{sys_file}: actuation PD must never map unapproved proposal_shm"
        );
        assert_eq!(act.get("sensor_shm").map(String::as_str), Some("rw"));
        assert_eq!(act.get("approved_shm").map(String::as_str), Some("r"));

        // Single-writer invariant across all three IPC regions.
        for shm in ["sensor_shm", "proposal_shm", "approved_shm"] {
            let writers = pds
                .values()
                .filter(|m| m.get(shm).is_some_and(|p| p.contains('w')))
                .count();
            assert_eq!(
                writers, 1,
                "{sys_file}: IPC region {shm} must have exactly 1 writer, found {writers}"
            );
        }
    }
}

#[test]
fn static_ram_and_ipc_page_budgets_hold() {
    // Paper / reference C-sil-experiments static RAM invariant:
    assert_eq!(core::mem::size_of::<SafetyMemory<128, 2>>(), 2080);
    assert!(core::mem::size_of::<SensorFrame>() <= PAGE_SIZE);
    assert!(core::mem::size_of::<ProposalFrame>() <= PAGE_SIZE);
    assert!(core::mem::size_of::<ApprovalFrame>() <= PAGE_SIZE);
    const {
        assert!(SensorFrame::WIRE_LEN <= PAGE_SIZE);
        assert!(ProposalFrame::WIRE_LEN <= PAGE_SIZE);
        assert!(ApprovalFrame::WIRE_LEN <= PAGE_SIZE);
    }
}

#[test]
fn forbid_unsafe_code_is_enforced_outside_mmio_and_sel4_entrypoints() {
    let root = repo_root();
    let required_safe_libs = [
        "abi/governor-abi/src/lib.rs",
        "governor/safety-memory/src/lib.rs",
        "governor/clearance-guard/src/lib.rs",
        "governor/safety-model/src/lib.rs",
        "governor/ood-detector/src/lib.rs",
        "governor/reactive-evasion/src/lib.rs",
        "governor/contextual-guard/src/lib.rs",
        "cognition/neural-memory/src/lib.rs",
        "cognition/world-memory/src/lib.rs",
        "cognition/imu-filter/src/lib.rs",
        "cognition/behavior-fsm/src/lib.rs",
        "cognition/mlp-infer/src/lib.rs",
        "hal/src/lib.rs",
        "drivers/pi4-body/src/lib.rs",
        "policies/cartpole-policy/src/lib.rs",
        "policies/mujoco-pendulum-policy/src/lib.rs",
        "policies/walker-policy/src/lib.rs",
        "policies/nav-policy/src/lib.rs",
        "policies/humanoid-policy/src/lib.rs",
        "sim/cartpole-sim/src/lib.rs",
    ];
    for rel in required_safe_libs {
        let content = fs::read_to_string(root.join(rel))
            .unwrap_or_else(|e| panic!("failed to read {rel}: {e}"));
        assert!(
            content.contains("#![forbid(unsafe_code)]"),
            "{rel} must declare #![forbid(unsafe_code)]"
        );
    }
}
