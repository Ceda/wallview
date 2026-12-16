# Door intercom

The generated WallView kiosk accepts one explicit doorbell per dashboard. Put the following in the dashboard's raw configuration, using entity IDs from Home Assistant. The same fields work inside a wrapped `strategy.options` object.

```yaml
strategy:
  type: custom:wallview
  allow_locks: true
  doorbell:
    camera: camera.front_door
    ring: event.front_door
    event_type: pressed
    lock: lock.front_door
```

Only `camera` is required. With that alone the Home shortcut opens the camera manually. No device discovery or name matching opens cameras or chooses locks. The panel adds `doorbell: true` to the generated Home card and listens for its bubbling, composed `wallview-doorbell` event. The event carries no entity selection.

For a binary sensor use `ring: binary_sensor.front_door_visitor` and omit `event_type`. A ring is an off-to-on transition. For an event entity, use the actual `event_type` attribute reported by the integration. Omitting that filter accepts every new event timestamp. Use a doorbell-only source or filter out other events such as motion.

The panel compares successive connected Home Assistant states. Initial values, repeated timestamps, reconnect snapshots and rings older than 15 seconds are ignored. Keep the panel and Home Assistant clocks synchronized. If the panel display is controlled by a light entity, use a Home Assistant automation on the same ring to wake it. Streaming pauses while the tracked display is off. WallView does not change display power or play a chime.

## Answering

Both the Home shortcut and a fresh ring open the same dialog. On the current WPE build there is no HTML video playback API. WallView skips player setup and immediately requests one labeled snapshot from the Home Assistant camera proxy. If the picture is missing or fails to load, the dialog reports that the camera is unavailable.

On dev142 Chromium, camera video may work. Browser policy denies microphone capture and the kiosk sandbox supplies no sound device or audio server. A nonempty `?panel=` or a dashboard strategy with a `panel` selects visual-only operation even if the browser exposes media APIs and the camera advertises two-way audio. This also applies when opening that panel configuration on a desktop. The dashboard has no trusted panel audio route signal.

The full-screen dialog starts muted, with the microphone off. Close and audio controls arm 600 ms after the dialog’s first animation frame. Listen toggles playback when the active WebRTC or HLS stream reports audio and the browser lists an audio output. Talk toggles the stock Home Assistant WebRTC microphone. Stop cancels a pending microphone request or ends transmission. A press keeps its original action and player even if the microphone state changes before release. A second ring does not restart an open session. Close returns to the previous screen. Swipe up anywhere in the dialog to close it and go Home. Idle navigation and dashboard rebuilds wait for the dialog to close.

For dashboards without a panel identifier, WallView checks the current browser's device list and watches for device changes. It never requests capture to test availability. Missing or failed enumeration leaves audio actions unavailable. Browsers can hide usable devices for privacy. Listing a device cannot verify audible playback. Talk needs a listed input and checks microphone permission where supported. Denial or a failed permission query prevents starting capture. A browser prompt can still appear after tapping Talk. Loss of the output mutes playback. Loss of the input or microphone permission stops the current track.

The kiosk loads Home Assistant's `ha-camera-stream` through the camera more-info helper. Home Assistant selects the live stream and handles signaling, permissions and cleanup of outstanding microphone requests. Talk requires a compatible frontend, a secure browser context (normally HTTPS), browser microphone access, an active WebRTC stream and the camera's reported `two_way_audio` capability. Enable the Home Assistant two-way camera audio Labs feature where applicable. HLS and MJPEG cannot send microphone audio. Test the camera in Home Assistant and verify echo cancellation in the browser or panel audio stack before using full duplex. WallView cannot guarantee echo cancellation or add WebRTC to a browser that lacks it.

Unavailable actions stay disabled and hidden. If the component fails to load, reports a terminal stream error or spends 12 seconds waiting for initial or resumed playback, the panel removes the player and tries one labeled snapshot. It uses the Home Assistant camera proxy URL available at failure and does not refresh the image when the token rotates. A snapshot can be old. Camera failure, microphone denial and playback failure are shown in the dialog. Close and reopen to retry. Closing, hiding the page, losing the connection or turning off the tracked display stops the current microphone track and removes the player. Reopening starts muted again.

## Unlocking

Omit both `lock` and `allow_locks` for camera-only use. Setting `allow_locks: true` also enables locks on generated room pages. The intercom additionally requires a single explicit lock in a visible, known area, a visible registry entry, no code requirement and a current state of locked. Home Assistant enforces the signed-in user's service permissions.

Unlock requires WebRTC or HLS playback and an accessible video element with an advancing frame count. WallView checks the browser’s total video frames minus dropped frames every 100 ms. It waits for 600 ms of advancing playback before showing the Unlock hold instruction and requires frame progress at or after the one-second hold deadline. A pause, stall, seek, stream change, return to connecting, or 350 ms without observed progress cancels the hold. Slow streams can therefore leave unlock unavailable. The counter shows local playback progress and cannot establish the age of the camera feed.

MJPEG, snapshots and players without usable frame counters remain viewable with unlock disabled. Frame checks do not gate Listen or Talk.

Hold for one second with one finger. Moving more than 10 CSS pixels, leaving the button, adding a contact, losing connectivity or closing cancels the hold. A dashboard update, connection loss or connection replacement permanently restricts an open call to camera viewing. After those changes or panel reattachment, new calls and rings wait for a successful dashboard subscription, a fresh configuration response and the dashboard rebuild. Initial connection and reconnect force a dashboard read. Matching dashboard updates immediately invalidate permissions and trigger an unforced read on the existing subscription, including updates emitted by a cached YAML read. Older responses cannot restore permissions. A failed subscription is retried. The panel remembers the latest observed timestamp for each ring source across these changes. Only the configured lock receives `lock.unlock`. The control waits up to five seconds for Home Assistant to report unlocked. A timeout does not establish whether the physical lock moved. Verify its state before trying again.
