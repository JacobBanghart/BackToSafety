# Emergency Protocol

This document describes the 15-minute guided search protocol: the emergency screen
(`app/src/emergency.rs`), with the shared rules in
`core/src/emergency.rs`, held to `spec/vectors/emergency.json`.

---

## 1. Purpose

When a vulnerable adult goes missing, the app guides the caregiver through a structured search and escalation process. The protocol is designed to:

- Keep the caregiver focused and moving.
- Capture time-critical information (clothing, when the search started).
- Notify emergency contacts quickly.
- Surface likely destinations and high-risk areas.
- Provide a pre-built 911 readout and one-tap dial.

---

## 2. Protocol Duration

```rust
pub const SEARCH_WINDOW_SECONDS: i64 = 15 * 60; // core/src/emergency.rs
pub const WARNING_AT_SECONDS: i64 = 5 * 60;
```

- A new emergency starts a 15-minute countdown.
- The caregiver can resume an active emergency if the app is reopened within the window.
- After 15 minutes the timer expires; the screen still shows the checklist but the emergency is visually marked as expired.

---

## 3. Steps

Steps are created by `buildInitialSteps()` and rendered sequentially. Steps marked `urgent: true` are highlighted specially.

| #   | ID                  | Title                           | Urgent |
| --- | ------------------- | ------------------------------- | ------ |
| 1   | `home_search`       | Search home thoroughly          |        |
| 2   | `outside_immediate` | Check outside areas             |        |
| 3   | `neighbors`         | Alert neighbors                 |        |
| 4   | `radius_search`     | Search 1–1.5 mile radius        |        |
| 5   | `high_risk`         | Check high-risk areas first     | ✅     |
| 6   | `familiar_places`   | Search familiar places          |        |
| 7   | `call_911`          | Call 911                        | ✅     |
| 8   | `silver_alert`      | Request Silver/Feather Alert    |        |
| 9   | `share_info`        | Share relevant personal details |        |
| 10  | `coordinate`        | Coordinate search efforts       |        |
| 11  | `document`          | Document everything             |        |

The `call_911` title interpolates the local emergency number (`{{emergencyNumber}}`), which is `911` in the English locale.

---

## 4. Persisted State

Active emergencies are persisted to the `settings` table under key `active_emergency`:

```json
{
  "startedAt": "2026-10-06T16:00:00.000Z",
  "wearing": "Blue jacket",
  "checkedSteps": ["home_search", "neighbors"],
  "isActive": true,
  "incidentId": 1
}
```

`ActiveEmergency` in the Rust core reads and writes it; `spec/storage.md` has the contract.

This lets the protocol survive app termination, phone calls, and when the user briefly leaves the screen.

### State lifecycle

1. **Start**: tapping "Start Emergency Search" creates a new active emergency with `startedAt = now`, empty `checkedSteps`, and `isActive = true`.
2. **Resume**: returning to the emergency screen within `SEARCH_WINDOW_SECONDS` reloads the state and recalculates remaining time.
3. **Completion**: tapping "Found — Safe" sets `isActive = false`, clears the active emergency setting, and creates an incident with outcome `found`.
4. **Cancellation/timeout**: the timer can expire with the protocol still active; the screen continues to display the checklist but marks expiration.

---

## 5. Timer Behavior

- Counts down from 15:00.
- Derived from `startedAt` each time the screen mounts, so it stays accurate across app restarts.
- Provides visual progress indication.

### Threshold feedback

| Condition            | Feedback                                                |
| -------------------- | ------------------------------------------------------- |
| New emergency starts | `Warning` haptic                                        |
| Step checked         | `Medium` impact haptic                                  |
| Step unchecked       | `Light` impact haptic                                   |
| 911 button pressed   | `Heavy` impact haptic                                   |
| Timer reaches ≤ 0    | `Error` haptic + vibration pattern `[0, 500, 200, 500]` |
| 5 minutes remaining  | `Warning` haptic                                        |

---

## 6. clothing / Appearance Input

A "What are they wearing?" card, right after the action buttons and before the checklist, captures clothing details, with "You'll need this for 911" always under it. While it's empty it can be hidden (Hide); once something is written it stays. The value is persisted to the active emergency's `wearing` and surfaced in the 911 readout.

---

## 7. Dominant-Hand Direction Hint

If the profile's `dominantHand` is `left` or `right`, the app shows a directional hint indicating the tendency to veer (e.g., may veer left or right). This is based on the common observation that wandering individuals may drift toward their dominant side.

---

## 8. Familiar Destinations

When the caregiver reaches the `familiar_places` step, saved destinations are surfaced:

- Destinations are shown with name, category, and risk level.
- High-risk destinations are visually emphasized.
- Water-category destinations show a special warning.
- Tapping a destination opens it in the platform maps app.

---

## 9. Emergency Actions

### 911 call

- One-tap button opens the dialer with `tel:911`.
- Once the dialer has opened (on iOS, once the system's open result says so), it marks the `call_911` step complete, records an incident with outcome `911_called` and sends `emergency_911_called`. On a device that can't place calls (a tablet) it shows the number to call and records none of that.
- Heavy haptic feedback confirms the tap.

### Alert emergency contacts (SMS)

- Composes an SMS to contacts with `notifyOnEmergency = true`.
- Opens the system message composer (`ferrotwin_links::compose_text`: the messages app on Android, the message sheet on iOS, which also says whether it was sent).
- Includes the missing person's name, the time the search started, and a request to help search.

### Emergency Info

- The "Emergency Info" button opens the Emergency Info screen (`readout`): a pre-written 911 script and full details.

### Found — Safe

- Resolves the emergency:
  - Sets `isActive = false`.
  - Clears `active_emergency` from settings.
  - Creates an incident with outcome `found`.
  - Returns the user to the home screen with the emergency cleared.

---

## 10. Incidents Created from the Protocol

The emergency screen writes incident records into the `incidents` table:

| Trigger           | Outcome      | Notes                                        |
| ----------------- | ------------ | -------------------------------------------- |
| "Call 911" button | `911_called` | Records that professional help was requested |
| "Found — Safe"    | `found`      | Marks the incident resolved                  |

Fields captured include `startedAt`, `wearing`, `areasChecked` (completed step IDs), and any available last-seen coordinates.

The app has no incident-history or insights screen.

---

## 11. Search Started

The 911 call script, the full details and the Emergency Info screen give the time the search started: when the active emergency started (the caregiver pressed Start), not when the person was last seen. The text to contacts gives it too ("Search started at ..."). Where the person was last seen is left to the caregiver to say on the call: on screen the script shows "Last known location:" followed by a highlighted "fill in location" blank, and the copied text has "[fill in location]" in its place.

---

## 12. Accessibility & Safety Notes

- The dialer and SMS composer are the system's own; the app requests no phone or SMS permission.
- The protocol does **not** use or request GPS location; neither app declares a location permission. Location is entered manually by the caregiver.
