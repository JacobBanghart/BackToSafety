# Release Versioning Guide

The app tracks three versions:

- App version (`version` in `version.json`): the public version users see in the stores.
- Build numbers (`android.versionCode`, `ios.buildNumber` in `version.json`): monotonically
  increasing identifiers the stores require.
- Database schema version (`DATABASE_VERSION` in `core/src/store/migrations.rs`, the same `user_version` Room kept): the local data model.

## Rules

1. Releases are cut by pushing a `v*` tag (for example `v1.4.0`). The release workflows
   (`android-release.yml`, `ios-release.yml`) build the app (`app/`) and stamp the
   tag's version and their run number (the build number) into `version.json` and
   `app/ferrotwin.toml` before building (`scripts/stamp-version`), so both files in the repo
   only need to be right for local builds.
   - The run number is the build number, so the workflow files keep their names: a new or
     renamed workflow starts counting at 1 again.
   - `lastStoreBuild` in `version.json` is the highest build each store has had (RN, native and
     ferrotwin builds alike). The stamp refuses a build number at or below it; raise it if a
     store ever gets a build some other way.
2. If the database structure changes:
   - Bump `DATABASE_VERSION` and add a migration (`core/src/store/migrations.rs`).
   - Update `spec/db-schema.json` and keep the upgrade fixture test passing
     (`core/tests/database.rs`, `maestro/upgrade/`).
   - Never edit a migration after it has shipped.

## Quick Release Checklist

- CI green on `main`.
- Tag and push: `git tag v1.4.0 && git push origin v1.4.0`.
- Verify in Settings: the version and build (from `app/ferrotwin.toml`, which the workflows stamp).
