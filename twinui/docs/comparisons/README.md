# Comparisons: nijii on twinui vs the Kotlin Multiplatform app

Moved here from the twinui repo (twinui commit 27b6a34) on 2026-11-09, when twinui dropped
everything specific to nijii. Paths in these reports such as `scripts/ui-diff` or
`examples/nijii-home` refer to the twinui repo as it was at that commit.

- `nijii/` — the full app: startup, iOS, benchmark journeys (`bench/`) and results.
- `nijii-home/` — the Home screen comparison across devices; `sketch.rs` is the original
  DSL sketch (was `docs/sketches/nijii_home.rs`).
