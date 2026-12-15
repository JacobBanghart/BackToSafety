# Documentation Index

## Getting Started

- [README.md](../README.md): project overview, setup and commands
- [ARCHITECTURE.md](./ARCHITECTURE.md): the Rust core, the app (Rust screens on ferrotwin), contracts and harness
- [decisions/rust-core.md](./decisions/rust-core.md): why the shared core is Rust, with the measurements
- [maestro/README.md](../maestro/README.md): device flows, screenshot fidelity, upgrade tests

## The app

- [app/docs/parity-audit.md](../app/docs/parity-audit.md): how the ferrotwin app was held to the native apps it replaced
- [app/docs/upgrade-android.md](../app/docs/upgrade-android.md): the Play update from the native app, what it keeps
- [app/docs/exact-alarms.md](../app/docs/exact-alarms.md): checking the exact-alarm prompt on a release build
- [app/docs/comparisons/](../app/docs/comparisons/README.md) and [app/docs/spikes/](../app/docs/spikes/): measurements and design spikes from building it

## Product

- [EMERGENCY_PROTOCOL.md](./EMERGENCY_PROTOCOL.md): the 15-minute search protocol
- [ANALYTICS_EVENTS.md](./ANALYTICS_EVENTS.md): PostHog event catalog

## Release and Operations

- [release-step-by-step.md](./release-step-by-step.md): full release process
- [release-versioning.md](./release-versioning.md): version and migration rules
- [android-signing-and-release.md](./android-signing-and-release.md): Android signing setup
- [ios-ci-setup-guide.md](./ios-ci-setup-guide.md): iOS signing and CI secrets for the iOS release
- [repo-hardening.md](./repo-hardening.md): security hardening checklist

## Product and Legal

- [privacy-policy.md](./privacy-policy.md)
- [../store/listing/en-US.toml](../store/listing/en-US.toml) and [../store/compliance.md](../store/compliance.md): the store listings and form answers

## History

- [history/PARITY_PLAN.md](./history/PARITY_PLAN.md): how the native apps (removed after d494e28) were held to the React Native app they replaced
- [history/RUST_CORE_PORT_LOG.md](./history/RUST_CORE_PORT_LOG.md): the full log of the move from Kotlin Multiplatform to Rust

## Planning and Notes

- [Bugs.md](../Bugs.md), [IDEAS.md](../IDEAS.md)
- [app-store-publish-todo.md](./app-store-publish-todo.md)
- [github-pages-setup.md](./github-pages-setup.md)
