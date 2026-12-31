# Standalone educational no_std virtual interface diagnostic

This candidate uses the separately reviewed exact V2 no_std registry source unchanged; the
standalone protection domain only exercises in-memory mock console/log byte
transport, metadata and lifecycle, and a manually stepped read-only clock.
The only real guest output is Microkit's existing debug console. The provided
single-PD `diagnostic.system` declares no MMIO device regions or channels. It is
not connected to CROS, any controller, physical device, real timer or motion.

The V2 version gate accepts version 1 and rejects unsupported 0, 2 and 65535
at readiness and publication without publishing or advancing state. This is a
fixed supported-version check, not negotiation or interoperability proof;
readiness is sampled, not live; identifier/class/capability metadata is not
authentication. A published descriptor does not grant transport access or bind
an implementation. Offline console errors take precedence even for empty
buffers. The synthetic clock is not a real clock or scheduling source.

A successful bounded boot must independently observe the kernel userspace line,
exact V2 diagnostic ONLINE line, each of the eight named PASS lines once, and the
exact `RESULT 8/8` after checks, with no failure or fault marker. This is evidence
of these mock operations executing in a standalone Microkit guest, not device
or full-system validation.

V1 raw evidence cannot satisfy this V2 observer. The version-specific marker
replaces the prior V1 metadata-presence check; guest execution remains pending.
