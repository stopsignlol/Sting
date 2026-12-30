# Tracks

Date: 2026-12-21

Sting work is split so production engineering and experimental research can
proceed without blocking each other. Verification is a third function. It
challenges claims. It does not implement.

This note is operational. The architectural amendment is in PLAN.md under
"Amendment 2026-12-21: tracks and open architecture".

## Track A — production engineering

Track A owns the working compiler, the language, the standard library, tooling,
and tests.

Current owner files:

- `compiler/`
- `examples/`
- compiler tests

Current milestone in flight: native hello/return path.

That milestone is not claimed as passed. The compiler agent has not reported
yet.

## Track B — experimental research

Track B owns compilation techniques, execution strategies, mathematical
computing, memory, AI-native engineering, and verification research.

Existing experiments, not production:

- `experiments/d2`
- `experiments/d11`

New Track B work must live under `experiments/<id>/`.

Track B must not edit `compiler/`.

Track B must not block Track A.

## Verification

Verification challenges claims from both tracks.

Current home: `docs/audit/`. Independent review comes later.

Verification does not implement.

## Graduation

An experiment enters `compiler/` only after:

1. a written result, and
2. a passing production test.
