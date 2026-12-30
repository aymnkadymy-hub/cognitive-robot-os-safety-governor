# HAL contract and simulator feature

The existing RobotBody trait is the shared interface. By default the crate keeps its existing simulated bodies and cart-pole dependency (feature sim). Existing callers retain all names, method signatures, array ordering and behavior.

A contract-only consumer can disable default features to avoid the simulation dependency. The two simulator types are then intentionally absent, while RobotBody remains available. This is an opt-in dependency boundary, not a change to existing hardware or simulator consumers.

The dependency-inversion idea was proposed by Jorgegbeltre in PR #3; this narrower version preserves the current untyped trait and simulator API. No driver, protection-domain, control, coordinate or hardware behavior changes are part of the candidate.
