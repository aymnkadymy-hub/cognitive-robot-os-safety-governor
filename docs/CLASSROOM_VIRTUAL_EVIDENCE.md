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

A legitimate next classroom research question is whether an independent reporting component in a **separate harmless, non-actuating text/data example** can expose an opaque completion event to a read-only observer. The standalone follow-up below addresses this restricted reporting question; it does not integrate the original application's report. No existing control program, real device interface, or scheduling priority was changed.

Acceptance would require an actual virtual run, evidence that the receipt corresponds to an observed event, exact comparison with an unmodified baseline report, and rejection of missing, duplicate, malformed or premature evidence. The eventual report should distinguish what was observed from any timing, provenance or isolation guarantees it cannot establish.

## Separate inert text-reporting follow-up

A new standalone educational fixture used two independent neutral text producers and a read-only observer over disjoint synthetic record regions. The observer reported a receipt only after both records in a round, and successful completion only after two final neutral acknowledgments. It did not include the original CROS application or access its data.

- **Two actual executions of one corrected QEMU image:** 12/12 accepted records, six receipts and two final acknowledgments in each. Source arrival order varied between executions. The receipt barrier deliberately grouped rounds; the observed order is not evidence of scheduler overlap, timing guarantees or independent build replication.
- **One separately built malformed-record fixture:** six valid records and three receipts before refusal of source 1 in zero-based round 3; no final acknowledgments and no success marker. This is one record-validation negative case, not a general security assessment.
- **Retained initial failures:** both initial positive captures and the initial malformed capture were rejected by the strict evidence checker because competing serial writers fragmented report lines. Terminal markers alone were not accepted. A reporting-only revision used a single observer serial writer and final neutral receipt acknowledgments; the educational mappings and priorities remained unchanged. Twelve offline altered copies of corrected evidence were rejected, not twelve additional guest runs.

All six host processes returned bounded timeout 124 after terminal observations; this is not normal guest shutdown. The corrected aggregate and raw-record ordering were independently reviewed within their stated scope.

A separately validated offline, read-only evidence viewer displays the actual corrected neutral report excerpts and derived aggregates, retains the rejected-capture status, and checks locally supplied log/receipt consistency. The viewer passed 24 core checks, including malformed or incomplete evidence rejection and aggregate-only export, and browser checks for desktop/mobile rendering, matching and mismatched imports, invalid data, and export. No HTTP(S) requests or page errors were observed in the browser test. These are viewer/evidence-integrity checks, not additional guest runs or proof of provenance. Neither the private captures nor the viewer package is bundled in this repository.

## Separate bounded neutral diagnostic retention

A standalone, in-memory educational text journal explored an explicit three-record retention limit, refusal without silent overwrite, versioned read-only snapshots, and explicit owner rollover with sequence continuity. It did not include the CROS application, any physical interface, or a persistent storage service.

- **Host software:** nine journal tests passed. An independent byte parser decoded five emitted snapshots and rejected 16 malformed snapshot copies.
- **One actual positive virtual run:** all five observer-captured snapshots matched the independently decoded host bytes exactly. The full-append refusal and invalid-text refusal retained identical snapshot bytes; explicit rollover cleared the retained records, advanced the epoch, and preserved sequence continuity before accepting new text.
- **One separate malformed-snapshot virtual run:** four valid snapshots matched the host bytes, then the unsupported snapshot version was explicitly refused at the final phase, with no success marker. Eleven offline altered serial evidence copies were rejected separately; they were not additional guest executions.

Both virtual processes returned bounded host timeout 124 after terminal observations, not normal guest shutdown. The results were independently reviewed in this restricted scope. They do not establish durable storage, crash recovery, authenticated data, general security, integration with the original application, physical operation, timing guarantees, or production safety. The new raw evidence and executable images are not bundled here.

These results are separate experimental observations, not newly counted production-readiness KPIs or a change to historical evaluation totals.
