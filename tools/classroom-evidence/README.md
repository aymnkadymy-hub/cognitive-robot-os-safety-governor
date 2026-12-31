# Archived classroom virtual evidence consistency check

Microkit virtual device/resource assignments here are **static** in the existing
`kernel/reflex.system`. That file is a classroom-only virtual configuration;
there is no runtime device-discovery interface declared by this example. A
separate generic device sidecar would not test CROS's current interface. This
fixture checks the actual archived virtual startup/configuration evidence instead
of introducing a new peripheral, driver or control path.

The profile is deliberately frozen to the two independent CI attempts of
[run 53007171856](https://github.com/aymnkadymy-hub/cognitive-robot-os-safety-governor/actions/runs/53007171856), workflow/source SHA recorded in `check.py`, and the exact virtual configuration/compatible lock inputs. The two attempts have identical receipt bytes and different raw serial hashes; selecting the wrong attempt is rejected. The checker requires complete, uniquely observed startup/result marker lines and the supported partial order (the brain may start after loop-start), confirms the observed timeout record, checks the pinned exact raw and receipt SHA256 values, and rejects malformed, contradictory, missing or stale evidence. It independently checks recorded image/PD digest names and values, recorded architecture, source revisions, expected input hash-check lines, SDK/archive check records, historical signer status and compiler/QEMU version. These are archived records, not a new cryptographic signature verification or a new emulator run.

The SDK signing key had an expiry event recorded in the original GPG output.
The historical signature timestamp preceded the recorded expiry and the archived
`VALIDSIG` names the pinned primary. This checker reports expiry separately; it
does not claim the signer is currently unexpired or trust fresh signatures.

Run the synthetic negative controls (no emulator, SDK, drivers or hardware):

```sh
python3 -B -m unittest discover -s tools/classroom-evidence -v
```

Check the **separately downloaded original evidence directory** for attempt 1 or 2:

```sh
python3 -B tools/classroom-evidence/check.py /path/to/attempt-1 --attempt 1
python3 -B tools/classroom-evidence/check.py /path/to/attempt-2 --attempt 2
```

Optionally supply `--source /path/to/checkout` to compare the actual bytes of the
four expected virtual input files. These are the exact three compatible locks
and `kernel/reflex.system`, not a validation of the entire checkout. Optionally
supply `--image /path/to/exact-CI-loader.img` to compare actual loader bytes. The
archived CI artifact contains digests, **not ELF or loader bytes**. The default
report explicitly sets `optional_image_bytes_checked=false`; do not equate a
recorded digest with independent verification of executable bytes. The local
cloud-built image differed from the independent CI build, so it correctly fails
that optional exact CI image check. No binary is bundled here.

This is a read-only archive checker. Fixed SHA256 fingerprints pin these two
historical artifacts only; an independently observed future run needs a separate
reviewed profile and evidence provenance, not arbitrary acceptance by changing
receipt flags. `reported_outcome` is the program's own result, not a universal
correctness, physical-device, or independent safety claim. No new runtime device
discovery, driver, controller, actuation or hardware paths are introduced.
