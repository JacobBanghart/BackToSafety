# Store compliance answers

The answers both stores' forms take, from what the app does (`app/`, `docs/privacy-policy.md`,
`docs/ANALYTICS_EVENTS.md`). When the app changes what it collects or the permissions it asks,
change this file, the privacy policy (`docs/privacy-policy.md`, `site/privacy.html`), the iOS
privacy manifest (`app/ferrotwin.toml` `[ios.privacy]`) and the store forms together.

## What leaves the phone

Only analytics, sent to PostHog (`t.backtosafety.app`, PostHog's US cloud behind it):

| Data | Why | Linked to a person? |
|---|---|---|
| A random device id (the `device_id` setting, the PostHog identity) | Analytics | No |
| Events and screen names (`spec/analytics-events.json`) | Analytics | No |
| Crash and error reports (`error_tracking: true`) | Analytics, app stability | No |
| Device model, OS and app version (PostHog's SDK) | Analytics | No |
| The IP address PostHog's servers see, which they turn into an approximate (city-level) location unless the project discards it | Analytics | No |

Nothing the user types (profile, health notes, contacts, places, photos) is sent. Session replay is
off. No ads, no ad id, no tracking across apps. No account. Calls and texts go through the phone's
own dialer and Messages app, which the user sends.

## Google Play: App content

- **Privacy policy:** https://backtosafety.app/privacy.html
- **Ads:** No, the app has no ads.
- **App access:** All functionality is available without special access. Instructions: the review
  notes in `store/listing/en-US.toml` (`[review]`).
- **Content rating (IARC):** category **"All Other App Types"**. Every question: No (no violence, sexual content, language, controlled substances,
  gambling, user-to-user interaction or sharing of user content, no location sharing, no digital
  purchases). Expected: Everyone / PEGI 3 / USK 0.
- **Target audience:** 18 and over only. Not designed for children; it doesn't appeal to them.
- **News app:** No.
- **Government app:** No.
- **Financial features:** None.
- **Health apps:** The app is not a medical device and gives no diagnosis or treatment. It stores
  caregiver-entered notes about a person's health and medications for responders. If the form asks
  for features, pick the one about health information the user enters for their own records
  (e.g., "Medical/health records management" / "Caregiving"), and none of the clinical ones.
- **Foreground service permissions:** `FOREGROUND_SERVICE_SPECIAL_USE`. Task: "Emergency search
  countdown". Description: the `[notifications] ongoing-reason` in `app/ferrotwin.toml`: while a
  search the user started runs, the service shows its 15-minute countdown and alerts them when
  it's time to call 911; it runs only until the search ends, and a user who leaves it can't be
  deferred or interrupted (a missed alert delays a 911 call for a missing person). Video: the
  emergency countdown on the lock screen (`store/README.md`).
- **Exact alarms:** `SCHEDULE_EXACT_ALARM` (asked at run time on Android 14+), not
  `USE_EXACT_ALARM`, so there is no declaration.
- **Data safety:**
  - Collects data: **Yes**. Shares data: **No** (PostHog is a service provider processing on our
    behalf, which Play doesn't count as sharing).
  - Encrypted in transit: **Yes** (HTTPS).
  - Users can request deletion: **No** (there's no account; Delete Account in Settings erases
    everything on the phone and resets the analytics id). Say Yes only if support handles
    deletion requests by device id.
  - Data types, each **collected, not shared, processed ephemerally: No, required (users can't
    turn it off), purpose: Analytics**:
    - Location → **Approximate location** (from the IP address; drop it if the PostHog project
      discards IPs)
    - App activity → **App interactions**
    - App info and performance → **Crash logs**, **Diagnostics**
    - Device or other IDs → **Device or other IDs**

## Apple: App Store Connect

- **App Privacy** ("Data Not Linked to You", **no tracking**), each purpose **Analytics**:
  - Identifiers → **Device ID**
  - Usage Data → **Product Interaction**
  - Diagnostics → **Crash Data**, **Performance Data**, **Other Diagnostic Data**
  - Location → **Coarse Location** (same IP caveat as Play)
- **Privacy manifest** (`[ios.privacy] collected` in `app/ferrotwin.toml`): the same types, not
  linked, not tracking, purpose Analytics.
- **Age rating:** every content question None / No; no unrestricted web access; no user-generated
  content; no gambling or contests; Medical/Treatment Information: **None** (the app holds notes the
  user writes, it gives no medical information). Expected: 4+.
- **Category:** Lifestyle, secondary Utilities. Not Medical: App Review treats medical as a regulated
  field that must be published by a legal entity providing the service (guideline 5.1.1(ix)).
- **Export compliance:** uses only exempt encryption (HTTPS); `ITSAppUsesNonExemptEncryption =
  false` is in the Info.plist.
- **Content rights:** no third-party content.
- **Sign-in required:** No.
- **Review notes:** `store/listing/en-US.toml` `[review]`.
