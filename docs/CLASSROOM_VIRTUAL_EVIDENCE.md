# Classroom virtual evidence: separate observational services

## Scope

These are aggregate observations from bounded educational experiments in QEMU on seL4/Microkit, not from the normal main-branch CI pipeline. They do not establish physical-robot operation, controller correctness, production readiness, hard real-time behaviour, or formal isolation and safety guarantees. The original research prototype remains unchanged.

The existing archived [classroom evidence checker](../tools/classroom-evidence/README.md) covers a different, pinned historical CI artifact. Its acceptance profile has not been expanded to accept the new runs. This page is a result summary, not a public reproduction package: the new raw logs, source snapshots, and executable images are not included in this repository.

## Recorded observations

| Experiment | Result observed | Interpretation |
|---|---|---|
| Standalone educational producer and read-only observer | Two executions of one virtual image; each reported 300/300 ordered synthetic diagnostic records, accepted by a separate serial checker. | Same-image repeat of a finite, synthetic diagnostic workload; not independent image-build replication. |
| Separate malformed-record image | The observer accepted records 0–136, refused slot 137, and emitted no successful completion result. | One actual rejection case for the synthetic record protocol, not a complete robustness or security assessment. |
| Classroom baseline and co-residence | One fresh three-domain baseline and one five-domain image with unchanged original application ELFs and two disjoint diagnostic domains. All 49 selected application report lines matched between the new baseline, co-resident run, and historical CI baseline. | Observable report equivalence for these runs, not correctness of the underlying simulation or governor. |
| Independent synthetic diagnostics in co-resident image | 300/300 ordered records accepted by the serial checker; four altered copies of its evidence were rejected. | Evidence consistency and scoped diagnostic execution. The four rejected copies were offline checks, not additional guest runs. |

The original application report appeared before the separate diagnostic producer started. Thus the observed services were co-resident but not shown to operate concurrently. There was no application-to-diagnostic data flow. These tests did not change the original application code, policy, priorities, or hardware interface; no real peripheral was attached. Both baseline and co-resident process exits were bounded host timeouts after the reported results (code 124), not normal guest shutdowns. No performance or hardware measurement follows from these observations.

The educational baseline came from the frozen public source history at commit [362acbd](https://github.com/aymnkadymy-hub/cognitive-robot-os-safety-governor/commit/362acbd716c41ee3ccab13e7e1c1088110bc7116), with the previously reviewed lockfile metadata compatibility corrections and a restricted build workspace containing only its classroom dependency closure. The historical comparator is the [classroom CI run](https://github.com/aymnkadymy-hub/cognitive-robot-os-safety-governor/actions/runs/53007171856). The new images are separately built artifacts, not asserted byte-identical to the historical CI image. These aggregate observations do not replace the existing reference logs or their original limitations.

## Reporting boundary and next research question

The frozen classroom configuration does not have an independently owned reporting component. Its existing report is emitted by an application component participating in the original control path. A new guest reporting event was therefore not introduced: the next integration attempt stopped at this source-boundary finding.

A legitimate next classroom research question is whether an independent reporting component in a **separate harmless, non-actuating text/data example** can expose an opaque completion event to a read-only observer, while the original application's report remains unchanged. This is proposed work only. It does not require changing the existing control program, adding a real device interface, or changing scheduling priorities.

Acceptance would require an actual virtual run, evidence that the receipt corresponds to an observed event, exact comparison with an unmodified baseline report, and rejection of missing, duplicate, malformed or premature evidence. The eventual report should distinguish what was observed from any timing, provenance or isolation guarantees it cannot establish.

These results are separate experimental observations, not newly counted production-readiness KPIs or a change to historical evaluation totals.
