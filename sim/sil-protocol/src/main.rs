//! Prints the deterministic scenario table of the v2 protocol model (and the v1 rows for contrast).

use sil_protocol::{all_scenarios, DT, FAULT_TICK, N_TICKS};

fn opt_ms(t: Option<u64>) -> String {
    t.map_or("-".into(), |t| format!("{:.0} ms", t as f32 * DT * 1000.0))
}

fn main() {
    println!(
        "sil-protocol: v2 three-PD protocol model; dt = {} s, {} ticks, fault at tick {} (t = {:.2} s)",
        DT,
        N_TICKS,
        FAULT_TICK,
        FAULT_TICK as f32 * DT
    );
    println!(
        "{:<36} {:>8} {:>8} {:>13} {:>10} {:>11} {:>9} {:>9} {:>9} {:>7} {:>8} {:>5}",
        "scenario",
        "cmd-viol",
        "trk-viol",
        "max|approved|",
        "detect",
        "standstill",
        "stop-dist",
        "decisions",
        "act-fallb",
        "exp-rej",
        "late-app",
        "idle"
    );
    for r in all_scenarios() {
        let maxa = if r.max_abs_approved.is_nan() {
            "NaN".to_string()
        } else {
            format!("{:.3}", r.max_abs_approved)
        };
        println!(
            "{:<36} {:>8} {:>8} {:>13} {:>10} {:>11} {:>9} {:>9} {:>9} {:>7} {:>8} {:>5}",
            r.name,
            r.cmd_violations,
            r.track_violations,
            maxa,
            opt_ms(r.detect_ticks),
            opt_ms(r.standstill_ticks),
            r.stop_distance
                .map_or("-".into(), |d| format!("{:.3} m", d)),
            r.guard_decisions,
            r.actuation_fallbacks,
            r.expiry_rejects,
            r.late_applied,
            r.actuation_idle
        );
    }
    println!("cmd-viol: ticks with a non-finite or |cmd| > HARD_LIMIT command at the actuator; trk-viol: ticks with |x| > 2.4 m.");
    println!("detect/standstill/stop-dist are measured from the fault tick. Row f (v2): the brain has no type-level");
    println!("path to the approved region (compile_fail doctests in src/lib.rs); it can only propose 50.0.");
    println!("* Row g needs an actuation timer: declared only in reflex-hw-v2.system and NOT handled by the");
    println!("  actuation PD. Row g' is reflex-v2.system (QEMU) as specified: actuation is woken only by the");
    println!("  guard, so after the guard dies the actuator holds its last command (residual, not contained).");
    println!("i: brain rushes +x, guard dies at the barrier onset. j: actuation descheduled across the guard's");
    println!("death, sees a newer but expired approval. k: two guard->actuation wake-ups coalesced (QEMU wake).");
    println!("'old' = actuation clock = delivered-notification count (earlier PD); v2 = shared counter time base.");
    println!("exp-rej: approvals rejected by expiry; late-app: approvals applied after their expiry; idle: ticks");
    println!("actuation did not run (actuator held its last command).");
}
