# twinui spike write-ups about this app

Moved here from the twinui repo on 2026-11-09, unredacted (as of twinui 27b6a34), when twinui
dropped everything specific to nijii. They are the research behind twinui's docs/decisions.md
(D9–D13, C1, M1–M5): theming, the view language, lifecycle and codegen, view expressions, the
box model, translations and the maintainer story, measured on nijii's screens. Paths such as
`examples/nijii-home` or `scripts/...` refer to the twinui repo at that commit. twinui keeps only
its own networking, lists and async write-ups.

- **uniffi-jni.md** (2026-11-25): UniFFI 0.33 and its JNI Kotlin bindings, measured on nijii: KMP
  against twinui with JNA and with JNI (startup, journeys, memory, size), with raw runs in
  uniffi-jni-runs/.
