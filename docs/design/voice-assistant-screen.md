# Voice assistant screen

Design of the native screen `wallview-ui` shows while someone talks to the panel's voice assistant ([`voice-assistant.md`](../voice-assistant.md)): it appears over the dashboard, visibly listens, thinks and speaks, and goes back to rest. Part of the [on-panel UI](../panel-ui.md) (#63) and of the voice work (#28); issue #191.

Status: design and prototype, not implemented. Prototype with every state, scripted runs and a simulated audio level, at the panel's 480×480 px: [`panel-ui/voice-assistant.html`](panel-ui/voice-assistant.html) ([running it](#prototype)). Brought up to date on 2026-12-14 with the thinking sound and the filler words (#367), the screensaver (#308, #309, #328), the control centre (#299), the Chromium-only kiosk, the dark-room fact and the voice modes with the microphone mute.

## Direction

Jakub's direction (2026-12-06): a character made of two glowing eyes on a dark background, glowing from cyan to violet, that appears when someone talks to the assistant and reacts to what is happening. His mood board showed four takes on it: rounded eyes with dark pupils and a white catch light; two bare vertical capsules with a cyan top and a violet bottom; glossy eyes looking sideways; and a large dim circle of a head around the eyes.

Reconciled with the WallView design system:

- **Bare capsules, no pupils.** The capsule is the logo's band shape (flat strokes with round ends, [`README.md`](README.md#logo)), it reads at 2 m, and it stays calm and premium rather than cartoonish. Without pupils the eyes never stare at someone in the room; gaze is shown by moving and squashing the whole pair.
- **Colours from the tokens.** The eye body is a vertical gradient from a light tint of `accent` `#22D3EE` at the top to a light tint of `media` `#8B5CF6` at the bottom (each mixed 40 % with `text` `#F8FAFC`: `#78E3F4` to `#B79BF8`, with a near-white `#E8F6FF` band at 45 % of the height), the mood board's cyan-to-violet. The band moves to 60 % while listening (more cyan) and to 30 % while speaking (more violet), 300 ms Move, so the two also differ in where the eyes are brightest, which a grey-scale render shows. The glow around the eyes carries the state: `accent` cyan while the microphone is open for a run, `primary` `#0A84FF` while the panel thinks (its thinking sound and filler word included), `media` violet while it plays the answer, an announcement or a timer, `neutral` `#94A3B8` grey for errors and refusals. Shape and words carry the same meaning, so no state depends on colour alone.
- **No head outline.** The mood board's dim circle becomes the halo: a soft light behind the eyes that only exists while there is sound.
- **Background** is the tokens' base gradient (`background.base`) without its corner glows, so the halo is the only light on the screen. It is the same pre-rendered picture as the other native screens, minus the glows.

## Layout

All sizes in dp (1 dp = 1.5 px, [physical frame](../panel-ui.md#physical-frame)); the prototype is in px.

| Element | Geometry |
|---|---|
| Eye | capsule 40 × 72 dp (60 × 108 px), corner radius 20 dp |
| Eyes' centres | x = 120 and 200 dp, y = 140 dp; inner gap 40 dp |
| Eye glow | the eye's shape blurred twice and added: σ 12 dp at the glow alpha, σ 4.7 dp at 0.8 × it; glow alpha 0.7 (cyan, blue, timer violet), 0.75 (speaking violet), 0.5 (error and busy grey), 0.4 (unreachable grey), 0 (microphone off, voice off) |
| Halo | two radial layers centred on (160, 140) dp, multiplied by the halo intensity: core radius 60 dp, alpha 0.18 at the centre, 0.08 at half the radius, 0 at the edge; outer from 27 to 95 dp, alpha 0.09 to 0. It ends at 235 dp, above the chip |
| Status chip | centred, top at 236 dp, height 40 dp (48 dp for the one two-line string), pill radius 20 dp; icon 20 dp and label 16 dp Medium, line height 18.7 dp; `card` `rgba(30, 41, 59, 0.66)` with a 1 dp `card-line` |
| Recognised words | in the chip's place: centred, width 280 dp, one line centred on the chip's centre (256 dp), two lines from 236 dp; 16 dp Regular (line height 22 dp) in `text-2` `#A3B1C6`, in quotation marks |
| Badge | 24 dp circle, 8 dp from the top and right edges, `rgba(15, 23, 42, 0.7)`, microphone icon 14 dp in `accent` at full opacity |
| Free | the top 60 dp and the bottom 36 dp stay empty, so nothing competes with the eyes |

The chip and the words are the only text. Status that has to be read from 2 m is 16 dp Medium with a shaped icon, as everywhere on the panel.

## Motion vocabulary

| Name | Curve | Used for |
|---|---|---|
| Enter | `cubic-bezier(0.2, 0.8, 0.2, 1)` | things appearing, the backdrop |
| Exit | `cubic-bezier(0.4, 0, 1, 1)` | things leaving, eyes closing |
| Move | `cubic-bezier(0.45, 0, 0.55, 1)` | gaze, nods, colour changes |
| Spring | `cubic-bezier(0.34, 1.56, 0.64, 1)` | eyes opening (about 10 % overshoot) |
| Halo follower | one-pole filter, attack 80 ms, release 300 ms | the halo's brightness |
| Eye follower | nearly critically damped spring, ω 20 rad/s, ζ 0.9 (no corner at the 32 ms steps, about 90 ms delay) | the eyes' height, width and bob |

- **Blink:** close 70 ms Exit, open 110 ms Enter, to 8 % of the height; only while listening or speaking. The first blink comes 2–4.5 s after such a state is entered, the next ones every 3.5–6 s at random. A blink that falls due while the eyes move (gaze, nod, lean, squint, raise, tilt, opening) waits until 60 ms after the move and is checked again every 300 ms. A blink that has started always finishes, also when the state changes.
- **Squash:** the eyes get wider as they get shorter: width × (1 + 0.12 × (1 − open × blink × raise)), kept within 0.94–1.12, so a 6 dp line is about 11 % wider than the open eye and a raise narrows it a little. Squints do not widen the eyes; the level-driven width change below comes on top.
- **Level mapping:** the agent sends the block RMS from −70 to −10 dBFS as 0–255. The UI maps the microphone's −54 to −12 dBFS and the panel's speech (answer, filler word, announcement) −46 to −10 dBFS to 0–1 and raises it to the power 1.35, so a room's noise (about −50 dBFS) stays near 0 and syllables reach the top; these are starting values, set in slice 5 from the noise floor in the agent's `voice: run levels` lines and the level of recorded answers. The result drives two followers: the slow halo follower keeps the light calm, the faster eye follower lets the eyes show syllables. The eye follower takes the panel's speech level 50 ms ahead of the sound (its `at` is known before it is heard; the filler word, which the agent writes only 40 ms ahead of the device, comes with its whole envelope in one `voice_filler` event), so the eyes trail the sound by about 40 ms, under the 45 ms at which sound before picture is noticed (ITU-R BT.1359); the microphone's level cannot be had ahead. The bound on brightness changes is set by the halo's strength ([no flashing](#accessibility)), not by the filters.
- **Steps in sequence:** a step that follows another on the same eyes starts when that one ends in the current motion mode, so with Reduce motion (every step 150 ms) the steps neither overlap nor leave a pause. Loops (Thinking's glances, Timer's sway, Listening's breath) are timed from the state's entry, not from the clock, so they start the same way every time.
- Everything is time-based on the presentation clock, so a dropped frame shortens a step instead of slowing it.

## What the pipeline does, and when

The screen follows what the agent does today ([`voice-assistant.md`](../voice-assistant.md)); its sounds are the agent's, unchanged by this design. A run that starts at speech-to-text (a Listen press, a wake word on the panel, a follow-up), with the Sound set's sounds:

| Moment | Agent | Screen |
|---|---|---|
| The run is accepted | display on (the sleep state becomes `none`); in Button only the microphone opens and settles for 0.25 s; zeros until the UI confirms the indicator ([privacy](#privacy-181)) | Wake; the listening chip on the first frame |
| Cue | the wake cue (**Wake sound**, default on) or, for a follow-up, the follow-up cue (always); zeros while it plays and for 150 ms after it | still Wake |
| Listening | the samples go to Home Assistant; the panel's 3.5 s no-speech decision starts at the first kept block | Listening with the input level |
| `speech_end` | Home Assistant's `STT_VAD_END` or `STT_END`, the panel's own end after speech only it heard, or the 30 s cut: the stream stops, and the **thinking sound** starts in the same moment (**Thinking sound**, default on; not after an error, no speech or while a chime holds the speaker) | the chip goes on the next frame; the nod, then Thinking |
| `STT_END` | the recognised text arrives, usually 0.2–0.4 s after `speech_end` | the recognised words for 3 s |
| `STT_END` + 400 ms | a **filler word** ("One moment.") when nothing of the answer has come yet (no `INTENT_END`, `INTENT_PROGRESS`, `TTS_START`, `TTS_END` or answer audio), at most once per run and not in a follow-up after a run that played one (**Filler words**, default on, needs the thinking sound and a set from the integration); the thinking sound ducks to silence in 80 ms under it, stays silent 150 ms after it and returns over 200 ms; `voice_filler` with the phrase's envelope goes to the UI as its first block is written | Thinking aloud: the eyes say it, then go back to thinking |
| The answer | its first block is written into the same `aplay` stream at full level and the thinking sound (or a filler word still playing) fades out under it in 25 ms; heard 10–40 ms later | Speaking with the output level |
| The answer ends | `VoiceAssistantAnnounceFinished`; a follow-up run starts about 200 ms later when Home Assistant asked for one and **Follow-up listening** is on | the 500 ms hold, cancelled by the follow-up's Wake |

A quick local answer (Home Assistant's own intents, `intent_end` about 0.5 s after `speech_end`) never gets a filler word, so the eyes go from Thinking straight to Speaking; a cloud answer of 1–3 s usually gets one. Timer chimes, announcements and refused presses are [below](#states).

## States

The UI picks the pose from the agent's voice facts ([below](#agent-facts-over-uisock)). Timings are measured from the fact arriving.

**How the screen opens** depends on what the run does, so the cyan listening look only ever starts with an open microphone:

- **Wake** (eyes open from 6 dp lines with Spring, cyan glow): only runs that open the microphone, that is `microphone` becoming `speech` (Listen accepted, wake word heard, a follow-up run).
- **Violet opening** (the same Spring, violet glow from the first frame): Timer and Announcement, which never open the microphone.
- **Cut in** (the eyes fade in with the backdrop, 180 ms Enter, already in their pose; no Spring, no cyan): Microphone off, Voice off, Busy, Home Assistant unreachable, any error outcome, and Thinking or Speaking, when one of them is the first thing the UI sees of a run (a UI that reconnects in the middle of it).

When the screen already shows, every change morphs from the current pose. A run that starts while the screen is leaving reopens it from where everything is: the leave stops, its pending steps are dropped, and every value moves on from its current value (the eyes open from their current height, not from a line).

**Refusals while something shows.** A refused Listen press can come while a timer rings, an announcement plays or a hold shows (a press in Home Assistant, an automation). It never replaces what is on screen: only the chip changes to the refusal's for 2 s (the listening chip still wins; recognised words that show are dropped, not brought back), and the pose, outcome, microphone and holds stay. The Microphone off, Voice off, Busy and Home Assistant unreachable poses are used only when the screen was hidden. A press the agent only logs and does not refuse (one during a Listen run or its answer, `Listen ignored`, or during an announcement) sends nothing and changes nothing on screen, since that run ends with an answer or a tone itself. A Listen press while a timer rings is not refused unless the microphone is muted or the mode is Off: it stops the chime and starts a run, which shows as Wake from the timer's pose. **A refusal never wakes the display**: while it is dark or shows the clock, a refused press shows nothing and its tone, where it has one, is the only answer. A person who presses Listen on the panel has woken it with that touch, so the refusal shows; a press from Home Assistant or an automation must not light a dark room to say no.

| State | Trigger | Eyes | Glow and halo | Chip | Sound (agent, today) |
|---|---|---|---|---|---|
| Hidden | no run | not drawn; the dashboard (or the screensaver) shows | – | – | – |
| Wake | `microphone` becomes `speech` (phase `waking`) | the backdrop fades in (180 ms Enter); from 30 ms the eyes open from 6 dp lines to full height (320 ms Spring), centred. When the screen already shows with the eyes open (a follow-up, a wake word during an answer, a Listen press during a timer or an error's hold), an eyebrow raise instead: height up to 1.1 in 100 ms (Enter) and back in 160 ms (Move), while the pose goes back to the centre | eye glow from 0 to cyan 0.7 with the eyes | **microphone icon + "Listening"** at once ([privacy](#privacy-181)) | the wake cue (**Wake sound**); a Listen press during a timer stops the chime with it |
| Listening | phase `listening` | lean in: scale 1.06 (200 ms Move), which also moves each eye 2.4 dp outwards; the light band to 60 %; with the input level (eye follower) height +0–12 % and width −0–5 %; while the level is low a slow breath, height ±2 % over 3.6 s from the state's entry, fading out as the level rises, only while `microphone` is `speech` (it fades out with the level reaction in 200 ms when the microphone closes); blinks | halo cyan, intensity 0.25 + 0.75 × level; the outer layer also × (1 − 0.4 × f × (1 − level)), f being the listening halo's own fade, so it reaches 0.6 + 0.4 × level without a step | "Listening", from `microphone` | – |
| End of speech | `microphone` leaves `speech` (`speech_end`) | a nod: down 6 dp (90 ms Enter) and back (160 ms Move). Thinking starts with it (the agent changes `microphone` and `phase` together); the nod's way back is Thinking's rise | halo decays to 0 (200 ms Exit) | the listening chip is removed **on the next frame**, no fade | the thinking sound starts |
| Thinking | phase `thinking` | gaze up: the pair rises to 14 dp above the centre (240 ms Enter, after the nod's dip when there is one) and squints unevenly, the left eye to 80 % and the right to 68 % (300 ms Move), a pondering look; then it looks from side to side in saccades: 250 ms after the state's entry it darts 14 dp to the right in 160 ms (Enter), holds (900, 800, 1000, 850 ms in turn), darts to 14 dp on the left, and so on; the eye on the side it darts to leads and the other follows 16 ms later; no blink | eye glow crossfades to `primary` blue (400 ms Move); no halo | the recognised words for 3 s when they arrive; "One moment" after 4 s, "Still working on it" after 15 s; a Thinking chip that falls due while the words show waits until they have faded. With Reduce motion "One moment" comes after 1.5 s, and words that arrive after it are not shown, so the text changes at most once | the thinking sound (**Thinking sound**) |
| Thinking aloud | a `voice_filler` event during phase `thinking`: the filler word | on the event's first frame the saccades stop where they are and the gaze comes back to the centre (160 ms Move), the rise halves to 7 dp (160 ms Move) and the squint opens evenly to 86 % (200 ms Move), as if turning to the person to say it; with the phrase's envelope from the event (eye follower, 50 ms ahead) a small bob, up 0–3 dp, height +0–8 %, width −0–3 %; no blink. 150 ms after the event's `until` (when the thinking sound comes back) the rise and the uneven squint return (300 ms Move), and the next dart starts 250 ms after that, to the side it would have gone next; a phase other than `thinking` ends it at once | stays blue 0.7; no halo, so the answer's violet light still marks the answer | unchanged: the words, or the Thinking chip if due | the filler word over the ducked thinking sound |
| Speaking | phase `speaking` (this run's answer: not a cue, the error tone, the thinking sound, a filler word or a chime) | gaze back to the centre (240 ms Move, from wherever Thinking or Thinking aloud left it); the light band to 30 %; with the output level (eye follower, 50 ms ahead of the sound) a bob: up 0–7 dp, height +0–15 %, width −0–6 %; blinks | eye glow and halo violet (glow 0.75), halo 0.15 + 0.6 × output level | none | the answer; the thinking sound fades out under its first 25 ms |
| Follow-up | a new `run` with `follow_up`, after the previous run's outcome `ok` | Wake from the speaking pose (the eyebrow raise, glow back to cyan, 300 ms Move), then as Listening | as Listening | **microphone icon + "Listening again"** at once | the follow-up cue, always, even with **Wake sound** off (#181) |
| Announcement | phase `announcing` (#189) | violet opening, then as Speaking with the output level (chime and message); over a run on screen, the run stops (`interrupted`) and the pose morphs to Speaking's | violet | speaker icon + "Announcement" | the chime, then the message |
| Timer | phase `timer` | violet opening, then a gentle sway of the pair, 4 dp each way, 1 s period from the state's entry | violet glow 0.7, halo at a steady 0.3 | bell icon + "Timer finished" | the Sound set's chime, three times (3.1 s); after an answer when one plays |
| Error | outcome `no-speech`, `not-understood` or `failed` | eyes narrow to 36 % height (240 ms Enter) and from 140 ms tilt 15° (200 ms Enter) so their **outer ends droop** (the left eye turns counter-clockwise, the right one clockwise, as seen on the screen; an apologetic look); no shake. The tilt starts only once the eye is wider than tall (at 140 ms it is at 39 % height): tilted while still upright, the same rotation reads as the inner ends drooping, an angry look. Leaving the pose, the tilt goes back first, in 90 ms (Move), before the eye is taller than wide again; with Reduce motion in 150 ms, and the height starts to grow 100 ms after it | glow to grey 0.5 (300 ms Move), eye bodies to their grey tint; no halo | warning triangle in `warning` `#F59E0B` + "I didn't hear anything" (no speech), "Sorry, I didn't get that" (not understood) or "Something went wrong." / "Try again" on two lines (failed) | the error tone (Sound set); the thinking sound, if it plays, is replaced by it at once |
| Home Assistant unreachable | outcome `unreachable`, or `refused:no-session` while the screen is hidden | cut in or morph: half open (50 % height), dim (60 %) | grey glow 0.4 | cloud with a slash + "Home Assistant is not reachable" | the error tone |
| Microphone off | `refused:muted` (Listen while the microphone is muted) while the screen is hidden, outcome `muted` (muted during a run), or outcome `refused:microphone` | cut in or morph: closed, 6 dp lines | none | microphone with a slash + "Microphone is off" (muted) or "Microphone unavailable" | the error tone for a refused press (after a timer chime that is ringing, as the agent's tones do) and a microphone that fails; none for a mute during a run |
| Voice off | `refused:off` (Listen while the voice mode is Off) while the screen is hidden, or outcome `off` (the mode switched Off during a run) | as Microphone off: closed, 6 dp lines | none | power icon + "Voice assistant is off" | none (the agent only logs `Listen ignored while off`) |
| Busy | `refused:busy` (a wake word run still starting or ending) while the screen is hidden | cut in, then a short squint to 72 % (100 ms Enter) that settles at 82 % (140 ms Move) and holds, a patient look; eye bodies in their grey tint | grey glow 0.5 | clock icon + "Try again in a moment" | the error tone |
| Exit | outcome `ok` or `stopped`, or a hold ran out | eyes close to 6 dp (140 ms Exit), the line fades (100 ms); the hide sequence starts with them ([leave](#over-the-dashboard)) | glow and halo out with the eyes | out with the eyes | – |

The tilt was disputed in review round 1; a render with the tilt raised to 30° settled it: the prototype's earlier `rotate(-side × tilt)` drooped the inner ends (an angry look), `rotate(side × tilt)` droops the outer ends of the narrowed eye.

**Thinking aloud** is the one place the eyes react to sound while they think, and it is driven only by `voice_filler`: other `out` levels during `thinking` are ignored, so nothing else can start it. The filler word is spoken in the answer's voice, so eyes that kept glancing about while it plays would look as if someone else spoke; eyes that turn to the person and nod along say "I heard you, one moment" with the phrase. They stay half raised (fully raised, the gaze would pass over the head of the person they turn to) and blue, and the bob is less than half of Speaking's, so the answer, which brings the violet light and the full bob, is still clearly the answer. A filler word cut by the answer (`filler_cut`) leaves Thinking aloud straight into Speaking, which then lowers the eyes the last 7 dp and changes the colour, the band and the bob, since the gaze is already in the centre.

**Holds** before Exit, counted from the outcome's `ended_at`: after an answer 500 ms, after Error, Microphone off and Voice off 2.5 s, after Busy when it was shown 2.5 s, after Home Assistant unreachable 3 s, after an announcement 500 ms, after a timer 2 s, after `stopped` none. **A new `run`, or any phase other than `idle`, cancels a pending Exit**: the agent ends a run with its outcome and starts a follow-up run about 200 ms later, inside the 500 ms hold, so the screen goes from Speaking straight to the follow-up's Wake without leaving; a timer that finished during the answer rings after it, so the hold goes into Timer. An outcome is shown only while its hold lasts; one that arrives with an `ended_at` older than its hold (a reconnect) is ignored.

### Privacy (#181)

- **The listening chip is the microphone indicator.** It shows exactly while the agent's `voice.microphone` is `speech`, and only then: from the moment the agent accepts a run that will stream speech (a Listen press, a wake word, a follow-up run), through the microphone's settling, the cue and the 150 ms after it, until the speech stage stops (end of speech, the 30 s cut, an abort, a stop, a mute). Its icon is a microphone and its words say "Listening" or "Listening again". Wake shows it; Thinking, Thinking aloud, Speaking, Announcement, Timer and every error pose never do.
- `voice.streaming` is **not** the source: it is true in both stages, always true in "Wake word in Home Assistant", and true during the cue while zeros are sent.
- The chip is drawn at full opacity on the first frame after `microphone` becomes `speech`, and removed on the first frame after it stops being `speech`, without a fade (every other chip fades in over 150 ms Enter and out over 150 ms Exit), in every frame-rate mode. The UI derives it in one place from that fact alone; no phase, level or timer can show or hide it. `in` levels that arrive while `microphone` is not `speech` are ignored.
- **The badge** shows exactly while `microphone` is `wake`: audio goes to Home Assistant's wake word engine ("Wake word in Home Assistant"). It is drawn over the dashboard, the voice screen and the Clock screensaver alike, so it also shows during the holds of that mode, after the wake stream has restarted. **The wake stream runs only while the badge can be seen**: while the display is dark (the sleep states `black` and `off`) the agent stops it, listens for a wake word on the panel when one is installed, and otherwise hears no wake word until the display is on again; Voice status says "Wake word paused while the display is off". **Wake word on the panel** and **Button only** send nothing before a run, so they show nothing between runs. While the microphone is muted nothing is captured in any mode, so neither shows.
- The indicator is a layer above every native screen, not part of the voice screen alone: if a prompt or the update screen wins over the voice screen while `microphone` is `speech`, the chip is drawn over that screen too.
- **The facts arrive at once.** Voice facts are pushed to the UI as their own line and as events, without the state snapshot's 100 ms gap ([delivery](#delivery)).
- **No audio is used before the UI has shown the indicator.** For every run the UI answers with `voice_shown` (the run and `speech`) once `wp_presentation` reports the first frame with the chip `presented` (not `discarded`). Until that arrives for this run, no captured block is sent, analysed or kept, including any pre-roll a wake word engine might hold: in a run a person started (a Listen press, a wake word) the agent may open and settle the microphone at once (Button only, 0.25 s) but drops its blocks, and in both wake word modes it sends zeros. **A follow-up run opens the microphone only after its own `voice_shown`**, nobody having pressed anything; an earlier run's answer never counts. The answer takes the fact's delivery, growing the UI's surface if the voice screen was hidden, one drawn frame at nice 10 and one or two vblanks: 50–150 ms, measured in slice 5. That is inside the 0.25 s of settling plus the cue, so it adds nothing to a Listen press; without the cue in a wake word mode, the first 50–150 ms after the wake word are zeros. The panel's 3.5 s no-speech window (`OPEN_MICROPHONE`) starts at the first block kept after `voice_shown`, so dropped blocks never shorten it.
- **Only the UI's own answer counts.** The agent accepts `voice_shown` and `voice_stop` only on a connection from the `wallview-ui` user (root clients may connect to `ui.sock` too), ties the confirmation to that connection, and starts the backlight sign only when that connection closes. When a fifth client connects, the oldest client other than the UI's is dropped.
- **No answer within 500 ms** (UI not running, UI `off`, a boot that fell back to WebKit on direct DRM after cage failed three times, a stuck UI, a compositor without `wp_presentation` on the monotonic clock, where the UI answers on the frame callback that follows the commit instead): a run that a person started (a Listen press or a wake word) goes on with the **backlight sign**, and a follow-up run is not started: the conversation ends, logged as `voice: follow-up dropped, no indicator`. The same applies when the UI's `ui.sock` connection closes while `microphone` is `speech` (a UI crash): the backlight sign starts with the next 32 ms block. A UI that hangs keeps its last presented frame, which shows the chip; the UI heartbeat ([reliability](../panel-ui.md#reliability-and-updates)) restarts it.
- **The backlight sign**, the fallback that needs no UI: while `microphone` is `speech` without a confirmed chip, the agent first drops the backlight to 40 % of its level in one step (at the lowest step: raises it to 2.5 ×), so the change is seen at once, and only then sends audio; it then breathes between the two levels (1 s each way, Move), and goes back to the level at once when the speech stage ends. It is written below the brightness logic, like Identify's blink: the Display light and Display brightness keep reporting the level, it is no [adjustment](../panel-ui.md#auto-adjustment), and a brightness from Home Assistant or a new Auto goal during it changes the level it returns to. It is the same kind of signal as Identify's pulse, slow (0.5 Hz) and never a flash. With it the wake cue plays for every run, even with **Wake sound** off, and **Follow-up listening** acts as off. Without the UI this is the only sign, so the panel never has the microphone open for a run without either the chip or the breathing backlight.
- **Wake word in Home Assistant without the badge.** The badge is confirmed the same way (`voice_shown` with `wake`, within 2 s of the mode starting, the UI connecting or the display coming on). Without it (UI `off`, UI not running, the WebKit fallback) the agent does not stream to Home Assistant's wake word engine: it listens for a wake word on the panel when one is installed, otherwise it waits for Listen presses, and Voice status says "Wake word in Home Assistant needs the panel's screen". A continuous stream with a continuously breathing backlight would not be usable.
- **The backlight stays on** while `microphone` is `speech`: Home Assistant's Display light off, the screensaver and the idle timer wait until the speech stage ends, so the chip cannot be hidden by a dark display.

### Over the dashboard

- **Appear:** over the dashboard the UI already has a toplevel in cage's top layer, the control centre's 8 dp strip ([gesture](../panel-ui.md#gesture)); the voice screen grows it to the whole display, as the pull does, and attaches its buffer without an opaque region (with the control centre `off` the UI maps a toplevel). An open control centre sheet is put away in the same commit, as every screen does, a dragged slider getting its `end` first. The backdrop fades from 0 to 100 % over 180 ms (Enter), so the dashboard dims away under the eyes instead of cutting; the buffer is translucent with premultiplied alpha during the fade ([pixel format](#pixel-format-and-compositing)). At 100 % the UI sets the opaque region, and the browser is occluded and gets no more frame callbacks ([display sharing](../panel-ui.md#display-sharing)), which keeps the CPU free for audio while the panel listens and speaks. This differs from the other native screens (one frame): a voice run is started by a person who expects a reaction, not by a fault.
- **Leave:** the standard hide sequence ([`panel-ui.md`](../panel-ui.md#display-sharing)) starts with the eyes' Exit: the UI clears its opaque region on the Exit's first frame and keeps drawing, so the browser draws its fresh frame unseen while the eyes close; once that frame is committed, and no earlier than 100 ms into the Exit, the backdrop fades out over 150 ms (Move) and the toplevel shrinks back to the strip (or is destroyed with the control centre `off`). The "below committed" event the hide sequence waits for is not implemented in cage yet; the spike's median of 11–12 ms ([spike](../panel-ui.md#spike-results-cage-side-2026-12-05-pr-141)) is from unmapping to the browser's next frame, so this step is an estimate until slice 3. From the last answer sample to the dashboard: hold 500 ms + about 250 ms; from a tap, about 250 ms.
- **From the screensaver.** The start of a voice run wakes the panel (the agent's wake rules, [display off](../panel-ui.md#display-off-screensaver-and-night)): the sleep state becomes `none`. From the Clock the backlight fades to the brightness it wakes to (400 ms) while the voice backdrop fades in over the clock, which is already the toplevel's content, so the dashboard is not seen in between. From Black and Display off the toplevel already holds a black surface: the backlight comes on at once and the eyes open directly from black, with no backdrop fade.
- **After a run that woke the display**, the screen leaves to the dashboard as after any run, so the result of the command can be seen, at the brightness the panel wakes to (in a dark room with Auto on the Auto minimum, with Auto off the fixed brightness, as when a touch wakes the panel), and the panel goes back to the sleep state the run woke it from (`clock`, `black` or `off`) 10 s after the run ended instead of after the whole Screensaver delay. A touch, a `set` or Presence near (with Wake on presence on, Presence holds the idle timer) in those 10 s brings back the normal idle timer. The agent's idle timer does this: it remembers the sleep state a voice run woke it from, until the next activity. A Display light turned off in Home Assistant comes back as `off`, as a person who had switched the display off expects; the rule that the next timer sleep after a wake from `off` is `black` applies unchanged once the normal timer runs. Runs that follow each other (a follow-up, a second wake word within the 10 s) count from the last one's end. A refused press in those 10 s shows its pose (the display is on) and keeps the return, still counted from the run's end: a refusal is no activity.
- **Screen manager:** a new screen **Voice** at priority 4, below Prompt, Update and Restart and above Identify, Info, Setup, Display off and screensaver, Offline and the rest, shown while a run is in progress or an outcome is holding. Over the Offline screen it shows its pose and hands back to Offline when it leaves; over the screensaver it hands back to the dashboard (above). The UI sends the screen slug `voice`, which holds the agent's idle timer like `prompt` and `info`, and the Screen text sensor says "voice".

### Touch

- **A tap anywhere stops** the run and the screen leaves at once: the eyes' Exit starts on the touch-up frame. Listening and thinking abort the run without the error tone (a thinking sound fades out in 150 ms, as at any end without an answer), speaking stops the answer, an announcement stops and is reported finished, a timer chime stops; error and other holds are dismissed. The UI sends one `voice_stop` per run and ignores further taps until the screen has left.
- During a hold the run has already ended: a tap dismisses the hold on the panel and sends `voice_stop` for the ended run (unless one was already sent for it). The agent uses it only to cancel a follow-up of that run that has not started, so a tap after an answer ends the conversation and the microphone does not reopen; otherwise it ignores it.
- A touch that starts in the first 150 ms after the screen appears is ignored. A touch that began on the dashboard (the Listen tile that started the run) stays with the browser until it lifts (cage's implicit grab), so the guard only has to cover a second touch that lands as the surface appears. After a wake from the screensaver the screensaver's own rule (a touch-down in the first second after a wake by anything but a touch is swallowed) is superseded by this one: the screen that shows is the voice screen, where a tap means stop.
- No other gestures; the control centre does not open over the voice screen. Touches never reach the dashboard while the screen shows (cage routes them to the UI's surface), including during the 180 ms fade-in.

### Night and dark room

In a dark room (the dark-room fact `display.dark_room`: the light sensor at or below 1 lx for 1 min, [Night](../panel-ui.md#night); `null` counts as day) the screen keeps the backlight where it is and uses the night palette (`night` in the tokens):

- backdrop `night.background` black; eye bodies at 40 %, their glow at 30 %, no halo. The tokens' "no glow" holds for every other night screen; the eyes keep a faint one because the glow carries the state's colour;
- chips on `night.control` `#0B1220` with a 1 dp `night.line` border; labels in `night.text` `#8A94A6` (6.1:1 on the chip), the listening chip's label in `night.text-strong` `#C3CDDC` (11.7:1) so the microphone indicator stands out most; icons in `night.icon` `#6B7588`, the warning triangle in `night.warning-icon` `#9A6A16`, the listening microphone and the badge's in `accent` at 60 % over black, `#147F8F` (4.0:1 on the chip, enough for an icon); the recognised words in `night.text` on black;
- the same motion as in daylight (Reduce motion is its own switch): without the halo, the levels show only as the eyes' height, width and bob, and Thinking, Thinking aloud and Speaking keep their shapes and motion, which tell them apart without colour.

A voice run is the one exception to "no motion in a dark room": someone is talking to the panel, so it has to answer visibly. The sounds are the agent's and follow **Speaker volume**; the screen adds none.

### Accessibility

- **Reduced motion:** a new config switch "Reduce motion" on the panel's device page (default off) for every native screen. With it: no Spring, blink, glance, bob, sway, breath, nod, raise or squash; every pose change is a 150 ms Move transition without overshoot, and steps in sequence follow each other ([motion](#motion-vocabulary)). Poses keep their offsets, so Thinking (up 14 dp, 80 and 68 % height, blue) and Speaking (centred, violet) differ by shape as well as colour; Thinking aloud is the same pose change as without it (centred, half raised, 86 %), cut to 150 ms, without the bob; "One moment" shows after 1.5 s of Thinking instead of 4 s. The level shows as halo brightness only; with the night palette as well (no halo), as the eye height, +0–3 %.
- **No flashing:** WCAG 2.3.1 counts a flash only when the relative luminance changes by 0.1 or more. The halo is kept below that: in the prototype, Listening from level 0 to full level changes no pixel outside the eyes by more than 0.064 (at the centre between the eyes; Speaking, violet, 0.023), so the level-driven light cannot flash at any rate. The eyes' level-driven height, width and bob change by 0.1 or more at most 4,700 px (Speaking; Listening 3,400 px; Thinking aloud less than Speaking), 2 % of the screen or about 110 mm²; WCAG counts a flash only where such changes together cover 0.006 sr (a quarter of a 10° field), which 110 mm² reaches only closer than 13 cm. Colour changes are single 300–400 ms transitions. Slice 3 checks the bound in CI from the sprites at full level and fails above 0.08; slice 5 repeats it in the panel's real pixel format with the dither. No state blinks the backlight, inverts or uses red for the eyes; the backlight sign breathes at 0.5 Hz.
- **Colour:** every state has its own shape, icon and words; colour only adds to them. Listening (leaning in, light band low, level in the height), Thinking (raised, unevenly narrowed, darting sideways), Thinking aloud (half raised, evenly narrowed, centred, a small bob) and Speaking (lowered to the centre, bobbing, light band high, no chip) also differ in a grey-scale render, by day and at night. Chip text is `text` on `card`, above 4.5:1.
- **Hearing:** the chip shows every state that has only a sound today (error tone, timer chime), the Thinking chips say what the thinking sound and the filler word say, and the recognised words show what the panel heard. The answer itself is spoken only.

### Recognised words

What speech-to-text heard (Home Assistant's `STT_END` text) shows under the eyes during Thinking, Thinking aloud and Speaking for 3 s (fade in 150 ms Enter, out 300 ms Exit), in the chip's place, in quotation marks (English "…", Czech „…“), at most two lines; a longer text is cut at the start with "…" so its end stays. It helps people who do not hear well and shows at once when the panel misheard. No answer text, and no text for the filler word. An outcome or refusal chip replaces the words at once; only the Thinking chips wait for them. The words are visible to anyone in the room; they never show while the listening chip does, are never logged by the agent or the UI, and are dropped when they have been shown.

### Strings

| Key | English | Czech |
|---|---|---|
| voice.listening | Listening | Poslouchám |
| voice.listening_again | Listening again | Poslouchám dál |
| voice.thinking | One moment | Okamžik |
| voice.thinking_long | Still working on it | Ještě na tom pracuji |
| voice.announcement | Announcement | Oznámení |
| voice.timer | Timer finished | Časovač doběhl |
| voice.no_speech | I didn't hear anything | Nic nebylo slyšet |
| voice.not_understood | Sorry, I didn't get that | Promiňte, tomu nerozumím |
| voice.failed | Something went wrong. / Try again | Něco se pokazilo. / Zkuste to znovu |
| voice.unreachable | Home Assistant is not reachable | Home Assistant není dostupný |
| voice.microphone_off | Microphone is off | Mikrofon je vypnutý |
| voice.microphone_failed | Microphone unavailable | Mikrofon není k dispozici |
| voice.off | Voice assistant is off | Hlasový asistent je vypnutý |
| voice.busy | Try again in a moment | Zkuste to za chvíli |
| voice.badge (accessible name) | Microphone on for the wake word | Mikrofon zapnutý pro probouzecí slovo |

"/" is a line break; `voice.failed` is the one two-line chip. The Czech strings avoid first-person past tense, which would give the assistant a grammatical gender. "Microphone unavailable" is the control centre's voice status line ("Mikrofon není k dispozici"), so the panel names that fault one way; the no-break spaces of [Writing for the screen](../panel-ui.md#writing-for-the-screen) apply ("k dispozici", "Home Assistant"). They go into the UI's string table, and the CI render fails on any clipped one.

## Feasibility on the panel

The voice screen has to hold its frame rate on one Cortex-A35 core, at 816 MHz in the box and lower under the thermal cap, while the agent captures, streams and plays audio and `wallview-touch` reads touch. Approach: everything soft is rendered at build time, and a frame only adds pre-rendered light onto a cached backdrop in one pass over a small rectangle.

### Rendering

[`panel-ui.md`](../panel-ui.md#rendering) gives motion to the GPU presenter (femtovg) and keeps the software presenter to static screens. The GPU presenter does not exist yet (`wallview-ui` draws with tiny-skia into `wl_shm` buffers, [state of `wallview-ui`](../panel-ui.md#state-of-wallview-ui)), and the voice screen is wanted before it. Decided in review (2026-12-06, confirmed 2026-12-14): **this screen animates in software**, with glow sprites pre-rendered at build time and small dirty regions, under the gate below; `panel-ui.md` records the exception. When the femtovg presenter lands, the same layers become GL textures blended additively (`glBlendFunc(GL_ONE, GL_ONE)`) with the same parameters, and the screen moves to the GPU like the rest. To change the decision: keep slice 2 (static poses) and wait for femtovg before slice 3.

### Layers

| Layer | Made | Per frame |
|---|---|---|
| Backdrop | the base gradient (black at night), 480×480 RGBA, at start | read in the fused pass |
| Halo | two 8-bit alpha masks, core 180 px and outer 285 px across, built by a script at build time and installed with the fonts | added in the fused pass: `out = backdrop + core × k1 + outer × k2`, with `k` = colour × intensity × fade; the colour can change continuously without re-rendering anything |
| Eye glow | 8-bit masks of the blurred capsule, 60 px wide plus 48 px of blur each side, built at build time: 12 heights from 9 to 72 px (every 5–6 px, where the shape turns from a line into a capsule and no rows or columns are alike) and 5 more from 84 to 132 px (every 12 px); the outer 8 px of every mask are tapered to 0, so the dither cannot draw its edge. A frame blends the two masks nearest to the eye's height; the tallest eye, Listening at full level, is about 130 px. The glow keeps its 60 px width when the body leans in or is squashed (at most 11 px narrower than the body, a blink while leaning in, under a σ 18 px blur). The Error pose has its own pair, narrowed to 36 % and tilted ±15°, crossfaded in during the tilt | added in the fused pass, once per eye, from two masks |
| Eye body | none: a vertical gradient has one colour per row | a row loop: each row is one colour over a span whose two ends come from the capsule's circle equation with coverage anti-aliasing; at a tilt, the tilted capsule is filled with tiny-skia instead (error poses only, static after 340 ms) |
| Chip, words | text and icon with the existing text layout, on change only | blitted into their own rectangle; redrawn only on change, since nothing that moves reaches them |

No blur runs on the panel; the masks take about 0.6 MB.

### Pixel format and compositing

- **Draw straight into the `wl_shm` buffer** as `ABGR8888` (bytes R, G, B, A in memory, tiny-skia's order), premultiplied, so no conversion pass is needed. Today `copy_pixmap` (`ui/src/wayland.rs`) swizzles the whole buffer into ARGB8888 and forces alpha to 255, which makes a translucent fade impossible; the voice screen does not use it. If cage does not advertise `ABGR8888` in `wl_shm.format`, the screen uses `ARGB8888` with the swizzle folded into the fused pass.
- **One fused pass** over the dirty rectangle per frame: read the backdrop pixel, add the halo, the eye glows and nothing else, write once. Additions saturate at 255 per channel. During the fades the backdrop is scaled by the fade, and the result's alpha is `max(a, r, g, b)` so the premultiplied pixel stays valid where light is added onto a translucent backdrop (light makes the pixel more opaque, which is what it looks like).
- **A 4×4 ordered dither** on the added light against banding in the dark gradients. Slice 5 checks whether the panel's bus format is RGB666 (6 bits per channel), where banding is worse.

### Budget per frame

Estimates for one core at 816 MHz in scalar code, to be measured in [slice 5](#follow-up-slices):

| Work | Pixels | Estimate |
|---|---|---|
| Fused pass over the halo rectangle (backdrop read, two halo masks, two eye glows of two masks each, dither, write) | 285 × 285 = 81 k | 2–3.5 ms |
| Fused pass over the eyes only (Thinking, Thinking aloud, Error, the holds: no halo) | about 280 × 230 = 64 k; during a Thinking saccade about 320 × 200 | 1.5–2.3 ms |
| Eye bodies, row loop | 2 × 60 × 115 | 0.2 ms |
| Chip or words, on change only | up to 420 × 72 | 0.3 ms |
| **Fade frames** (11 at entry, 9 at exit): the whole buffer. Over the dashboard the base gradient is vertical, so the faded backdrop is one colour per row, written without reading anything; the fused pass then runs over the eyes only. Over the Clock the clock picture is read once per frame as well | 480 × 480 = 230 k written, 64 k composited | 2–2.7 ms (2.7–3.7 ms at 600 MHz); over the Clock about 1 ms more |

**Gate**, replacing a wall-clock worst frame: p99 of the UI thread's CPU time per frame (`CLOCK_THREAD_CPUTIME_ID`) at most 6 ms with the CPU at 600 MHz; `wallview-ui` and cage together at most 30 % of one core during a run; zero capture overruns and playback underruns; all measured with **Wake word on the panel and echo cancellation on** and the thinking sound playing, the heaviest audio load. The 30 % includes cage's upload of the whole buffer in fade frames (0.9 MB each) and the browser, which still draws during the fade-in until the surface is opaque. NEON in the fused pass is the first optimisation if the gate fails.

- **Buffers and damage:** two buffers alternate. Damage is relative to the previous commit, so each frame sends `wl_surface.damage_buffer` for this frame's rectangle (the union of the previous and the current bounds of everything that moved), and the buffer being drawn repaints the union of every rectangle damaged since it was last used: this frame's and the previous frame's. wlroots 0.19 uploads only the damaged rectangles of a `wl_shm` buffer.
- **cage's upload:** a Panfrost texture update can stall cage's thread, which also routes touch; slice 5 measures touch latency on the voice screen and right after it leaves.
- **Static poses** (the holds after the motion settles) draw nothing: no frame callback is requested until a fact changes.
- **Pacing:** the UI draws when `wl_surface.frame` fires and stamps the frame with the presentation time; levels are interpolated to that time (the eye follower's speech level to 50 ms after it), so 31.25 level updates per second still give smooth motion. Today's service loop (`ui/src/service.rs`) ignores frame events; slice 3 rewrites it.
- **Priorities:** `wallview-ui` runs at nice 10; the agent's capture and playback and `wallview-touch` keep their priority. The UI never blocks on `ui.sock`: lines are read without waiting, and a missed level line means the follower keeps decaying.

### When frames are missed

| Mode | Enters when | What changes |
|---|---|---|
| 60 fps | default at boot | everything above |
| 30 fps | the p99 CPU time over the last 2 s above 6 ms, or 3 missed vblanks within 2 s, not counting the backdrop's fade frames | draws every second frame callback; all timing stays time-based |
| Static | misses at 30 fps, the agent's `problems.overheating` (the CPU held at its minimum frequency for 60 s, the existing fact), or `audio_trouble` growing during a run | one pre-rendered pose per state (Thinking aloud has its own: centred, half raised, 86 %), changes are cuts, no level reaction |

The mode holds for the rest of the boot and steps back up one level after 10 min without a cause, so it is not decided again from scratch for every run. The fades are left out of the count because they are the heaviest frames (the whole buffer uploaded while the browser still draws and the cue starts) and a transient there would otherwise hold 30 fps for 10 min; slice 5 measures them on their own, and if they miss vblanks they are drawn at 30 fps. Slice 3 checks whether cage offers `wp_alpha_modifier_v1`: with it the compositor fades the surface and the UI uploads no full buffer per fade frame. `audio_trouble` comes from the agent reading `arecord`'s and `aplay`'s stderr for every run (today only with echo cancellation, `voice/echo.rs`) and counting `overrun!!!` and `underrun!!!` lines; the thinking sound's `underruns` in the run record are counted the same way. The listening chip, the badge and their removal are drawn on the state change in every mode, so the microphone indicator never depends on the frame rate.

### Agent facts over `ui.sock`

#### Delivery

Today (`agent/src/ui.rs`) each client thread polls its socket and its own `eventfd`, and the publisher wakes them all when a change is published. The publisher rebuilds the cheap `display` and `voice` parts on every change (`push::notify`, which the voice thread calls when `streaming` changes) and the Wi-Fi part once a second, merges them into one deduplicated "latest" line, and then waits at least 100 ms (`PUSH_GAP`) before the next, so the state goes out at most 10 times a second. Messages from the UI are handled only for `set`, `screen` and `wake`; the limit is 60 lines a second per connection. For the voice screen that leaves three gaps: a phase shorter than 100 ms is merged away, the one slot cannot carry events that must not be merged (levels, outcomes), and nothing from the UI reaches the voice thread. The change:

1. **A `voice` line of its own.** The voice facts leave the state line. The voice thread builds the small `voice` line from its own state when `microphone`, `phase`, `run`, `mode`, `muted` or the outcome changes, at the change itself and not at its 50 ms tick, and publishes it into a second deduplicated "latest" slot next to the state (a lock held only to swap a string; the voice thread never waits on a client). Publishing it signals every client's `eventfd` at once, without `PUSH_GAP`, and a client that connects gets both lines first. Target: at most 10 ms from the change to the line on the socket, checked by a host test. The state line keeps its gap and its 1 s Wi-Fi tick; its `voice` object (`mode`, `wake_word_mode`, `muted`, `status`, `volume`, `media_muted`) stays for the control centre.
2. **Events in a queue.** Lines that must not be merged (`voice_level`, `voice_heard`, `voice_filler`, `voice_outcome`, `voice_refused`) go into a bounded queue per client, 64 lines (about 2 s of levels); every push also writes to that client's `eventfd`, and the client thread writes the queue after the latest lines. There are two producers, the voice thread and the thread that handles the Listen button (`voice::listen()`, for `refused:no-session`, `refused:off` and `refused:muted`); both push under a lock held only for the push, never waiting on a client; a full queue drops its oldest level line, never an outcome or a refusal.
3. **Commands to the voice thread.** The client thread hands `voice_levels`, `voice_shown` and `voice_stop` to the voice thread over a channel (a new path; nothing reaches it today), with the connection's id, and only from a connection of the `wallview-ui` user ([privacy](#privacy-181)). The voice thread learns when that connection closes. The UI sends a few lines per run, far below the limit of 60 lines a second.

#### Facts

The `voice` line, `{"type": "voice", ...}`:

- `mode`: the agent's own keys, `off`, `button`, `wake-word`, `panel-wake-word`; `muted`: the microphone mute;
- `microphone`: `speech`, `wake` or `null`, the only source of the chip and the badge ([privacy](#privacy-181)); in the agent, `speech` while `Pipeline::speech_starting()` or `streaming_stage() == Some("speech")`, `wake` while `streaming_stage() == Some("wake")`;
- `run`: a counter that changes with every run, follow-ups included; `follow_up`: this run is a follow-up;
- `phase`: `idle`, `waking` (the run accepted, until the first unmuted block), `listening`, `thinking` (from `speech_end`, when the thinking sound starts, until the answer's first block is written), `speaking` (from the answer's first block written into `aplay`, heard 10–40 ms later, until the answer has played: this run's answer only, not a cue, the error tone, the thinking sound, a filler word or a chime), `announcing`, `timer`;
- `outcome`: `{run, result, ended_at}` of the last run, also sent as a `voice_outcome` event; `ended_at` in `CLOCK_MONOTONIC` ms;
- `audio_trouble`: the counter of capture overruns and playback underruns.

`result` and where it comes from:

| `result` | Agent |
|---|---|
| `ok` | the run ended with an answer, including Home Assistant's spoken "Sorry, I couldn't understand that", which is an answer and shows as Speaking |
| `stopped` | `voice_stop` from the UI, or **Follow-up listening** switched off during a follow-up run |
| `no-speech` | the panel's own decision, `no-speech` (nobody spoke within 3.5 s of the first kept block) |
| `not-understood` | `stt-no-text-recognized` (sound, but no words) |
| `unreachable` | `disconnected` (the Home Assistant connection or the voice subscription went during the run) |
| `failed` | every other code: `stt-stream-failed`, `timeout`, `start-refused`, `intent-failed`, `tts-failed` and the rest, and an announcement whose media did not play |
| `refused:microphone` | `microphone` (the microphone did not open or stopped) |
| `muted` | the microphone was muted during the run (today `incomplete`) |
| `off` | the voice mode was switched Off during the run (today `incomplete`) |
| `interrupted` | an announcement stopped the run (`announcement`); no pose of its own, the announcement follows at once |

A refused Listen press is not a run's outcome: it comes as a `voice_refused` event, `{"type": "voice_refused", "result": "refused:busy", "at": 812345}`. `refused:busy` (a wake word run still starting or ending) and `refused:muted` come from the voice session where it refuses the press today (`voice/session.rs`, `Listen refused while busy`, `Listen refused while muted`), with the error tone; `refused:off` from where it ignores the press in Off (`Listen ignored while off`, no tone); `refused:no-session` (no Assist subscription) from `voice::listen()` (`voice/mod.rs`), on the thread that handles the Listen button, which also sends `refused:muted` and `refused:off` itself when there is no session to refuse them (today it returns silently in Off). Presses the session only logs (`Listen ignored` during a Listen run or an announcement) send nothing.

In the state line's `display`: `dark_room` (exists, CC1a), `sleep` (exists, #308) and `reduce_motion` (the new switch).

#### Event lines

- **`voice_level`** `{"type": "voice_level", "run": 12, "in": 143, "out": null, "at": 812345}`, one line per 32 ms block (31.25 per second), only while the UI has asked for them and only during a run:
  - `in`: the RMS of the block sent to Home Assistant, after the gain, −70 to −10 dBFS mapped to 0–255; only while `microphone` is `speech`;
  - `out`: the same for the block of the panel's speech that is heard at `at`: the answer, an announcement's chime and message, the timer chime; never a cue, the error tone, the thinking sound or the filler word (which has its own event below). It is sent once `at` is at most 500 ms away, so the UI has it before it is heard (the eyes lead the sound by 50 ms) and keeps it until then. The agent stamps each block with the time it will be heard from the queue it already measures for the thinking sound: the bytes waiting in `aplay`'s input pipe, one period in `aplay` and `delay` from `/proc/asound/Pro/pcm0p/sub0/status` (readable during playback, #371), in the stream with the thinking sound and in the plain answer stream alike; when that file cannot be read, from the first write plus the measured start latency (12 ms with `-R 100000`, #334) and the samples written before the block;
  - `at`: `CLOCK_MONOTONIC` in ms.
  Queued `out` levels are dropped when the phase leaves `speaking`, `announcing` or `timer` or when `run` changes. Levels are an envelope only (no samples), never logged and never leave the panel.
- **`voice_heard`** `{"type": "voice_heard", "run": 12, "text": "…"}`: the `STT_END` text, at most 200 bytes of UTF-8 (cut at a character boundary, the start replaced by "…"), sent once and only while the voice screen shows, never logged or stored.
- **`voice_filler`** `{"type": "voice_filler", "run": 12, "at": 812345, "until": 813145, "levels": [12, 140, …]}`: sent once, when the agent writes the filler word's first block into the stream, and only when it plays. `at` is when its first sample will be heard and `until` when its last will be, both from the measured queue; `levels` is the phrase's envelope, one value per 32 ms block on the scale of `out`, computed from the phrase's samples when the phrase is chosen (at most 47 values for 1.5 s). The agent writes the phrase only 40 ms ahead of the device (the thinking sound's pacing), so per-block `out` lines would arrive too late to lead the eyes; with the whole envelope at the first block the UI leads the sound by 50 ms after its first frame. An answer that cuts the phrase changes the phase to `speaking`, which ends Thinking aloud, so no second event is needed.
- **`voice_outcome`**: the outcome above, once per run.
- **`voice_refused`**: a refused press, above.

#### UI to agent

- `{"type": "voice_levels", "on": true}` when the voice screen shows, `false` when it leaves.
- `{"type": "voice_shown", "run": 12, "microphone": "speech"}` once the first frame with the chip has been `presented` (`wp_presentation`; without it, the frame callback after the commit); `"microphone": "wake"` with `run: null` for the badge. The agent waits for it before using the microphone ([privacy](#privacy-181)).
- `{"type": "voice_stop", "run": 12}` on a tap, once per run: during a hold it only cancels that run's pending follow-up ([touch](#touch)); otherwise the agent aborts the run without the error tone, stops playback, sends `VoiceAssistantAnnounceFinished` where Home Assistant waits for it, and logs `voice: stopped on the panel`.
- `{"type": "screen", "name": "voice"}` while the voice screen shows (the existing message).

## Prototype

[`panel-ui/voice-assistant.html`](panel-ui/voice-assistant.html) is one self-contained page (the Inter font from the repository, Google Fonts as a fallback) that runs in any current browser, also headless. Open it as a file. The left side is the 480×480 px screen; the right side has the scripted runs, a state switcher, the simulated levels, the conditions and the agent facts with what the speaker plays at that moment. Query parameters set everything without clicking, for headless renders and recordings: `run` (`conversation`, `slow`, `cut`, `followup`, `longthink`, `nospeech`, `notunderstood`, `announcement`, `interrupt`, `timer`, `listentimer`, `mutedtimer`, `refusewoken`, `unreachable`, `muted`, `off`, `muterun`, `busy`), `state` (a state of the switcher), `night=1`, `reduced=1`, `lang=cs`, `fps=30` or `fps=static`, `sleep=clock`, `black` or `off`, `badge=1`, `level=speech`, `slider` or `silence`, and `seed` for the random syllables and blinks (default 1, so a load plays the same syllables and blinks for the same frame timing; the 32 ms blocks follow the browser's frames). `window.voiceProto.facts()` returns the facts shown on the page and `window.voiceProto.elapsed()` the time since the query started its run or state, for timed screenshots.

## Follow-up slices

Each slice is its own issue or draft pull request with unit tests; the UI slices are rendered by CI in English and Czech; the coordinator merges.

1. **Agent:** the `voice` line of its own, the event queues and the command path; the `voice` facts and the event lines, `out` stamped from the measured queue; `voice_shown` before the microphone, the backlight sign and the backlight kept on; `voice_stop`; the refusals and the new results (`muted`, `off`, `interrupted`); the wake stream only while the badge can be seen; the overrun and underrun count; the return to the sleep state 10 s after a run that woke the display and the `voice` slug; the "Reduce motion" switch and `reduce_motion`. Host tests, the end-to-end scripts with the Home Assistant simulation (`tools/voice/simulate-home-assistant.py`, `agent/e2e/`), including a run where the UI never answers, a follow-up without `voice_shown`, a filler word's `voice_filler` event against the played audio and the delivery time of a phase change.
2. **UI, static:** the Voice screen in the screen manager (priority 4, table tests against every other screen, the control centre sheet and the sleep states), one static pose per state, the chip, the words and the badge in both languages with `voice_shown`, rendered by CI; this is also the static fallback mode.
3. **UI, motion:** a new service loop driven by frame callbacks (today's ignores them), `ABGR8888` drawn in place, the sprites built at build time, the fused pass, damage per buffer, the halo and eye followers, Thinking aloud, the fallback ladder and a frame-time log; a host benchmark of every state at a fixed level pattern, and the CI check of the halo's luminance bound. One more motion review of the running screen before it is ready.
4. **UI, night and reduced motion:** the night palette from the dark-room fact and the Reduce motion variants of every state, rendered by CI in both languages.
5. **Panel gate**, from RAM under the panel lock, silent: scripted runs only, injected input (`input.raw`, `wake-input.raw`) with **Speaker volume** at 0, so nothing is heard, also at night; nothing installed. It measures the gate (CPU time per frame at 600 MHz, UI and cage CPU, overruns and underruns) with Wake word on the panel, echo cancellation on and the thinking sound playing; touch latency on the voice screen and on the dashboard right after it leaves (injected touches); the panel's bus format (RGB666 or not); the `out` stamps against the codec loopback once; the fade frames on their own; and a visual check of every state from the frame log and screenshots. The level mapping is set from the noise floor of the agent's `voice: run levels` lines and the level of recorded answers, not from a person speaking.
6. **Badge over the dashboard** for Wake word in Home Assistant: a 24 dp subsurface of the control centre's strip toplevel with an empty input region (with the control centre `off`, a small toplevel of the UI's uid placed at 0,0 by 0001), damaging only the badge, so cage blends one small buffer over the browser instead of a transparent full-screen layer; a cage check that touches pass through it.

## Decided in review

Decisions the reviewers took (2026-12-06, revisited 2026-12-14); each is easy to change and touches only the parts named.

| Decision | Choice | To change |
|---|---|---|
| How the screen draws | software, pre-rendered sprites, small dirty regions; GPU later through femtovg | stop after slice 2 and wait for femtovg ([rendering](#rendering)) |
| Text under the eyes | the recognised words for 3 s; no answer text, no filler text | drop `voice_heard` and the words layer, or add the answer the same way |
| A tap during a run | stops it | ignore taps; `voice_stop` stays for Home Assistant |
| After a run that woke the display | the dashboard at the wake brightness, then back to the sleep state it woke from (`clock`, `black` or `off`) 10 s after the run ended | another delay in the agent's idle timer, or straight back to the sleep state |
| The filler word | Thinking aloud: the eyes centre and nod along, blue, without the halo | keep Thinking's glances (drop `voice_filler`), or treat it as Speaking |
| Wake word in Home Assistant | a persistent badge; the mode streams only while the badge can be seen, so not while the display is dark | accept streaming with the display dark as a known gap of #181, or drop the mode's stream without the UI only |
| Without the UI (UI off, UI not running, the WebKit fallback) | the backlight sign, the wake cue forced on, no follow-up runs | the backlight sign is the minimum the #181 rules allow |

## Way back

This is design only. Reverting its pull request removes the document, the prototype and the pointers; nothing on the panel changes.
