# Sync-ups

An app that keeps daily stand-up meetings and runs them: everybody has the same time to speak, a circle fills with every speaker, and what was said is kept. Its point is that everything from outside is a service that tests replace, and that navigation is state.

## Where it comes from

[pointfreeco/syncups](https://github.com/pointfreeco/syncups), commit `170bc1a` of 11 June 2026, written in Swift with SwiftUI. Copyright (c) 2023 Point-Free, under the MIT license, which is in [LICENSE](LICENSE). The original is itself a new version of Apple's tutorial app Scrumdinger.

## Lines

| | Files | Lines | Without blank lines and comments |
| --- | --- | --- | --- |
| Original, app | 11 `.swift` files in `SyncUps/` | 1,738 | 1,567 |
| Original, tests | 5 `.swift` files in `SyncUpsTests/` and `SyncUpsUITests/` | 855 | 726 |
| Mosaic, app | 13 files in `src/`, without the `test` blocks | 1,342 | 1,056 |
| Mosaic, tests | the `test` blocks in the same files | 555 | 554 |

The colors, which are 16 JSON files in the original, aren't counted there. In Mosaic they are in `models.mos`.

## What became what

| Original | Mosaic | Why |
| --- | --- | --- |
| `Tagged<SyncUp, UUID>` | `struct Id<T> { text: string }` in `models.mos` | One line gives identifiers that can't be mixed up |
| `Theme` and the color sets of the asset catalog | `enum SyncUpTheme` with `main` and `accent` | It is data that people choose, and not the theme of the app. `accent` is worked out with `Color.readable()`. For all 16 it is light or dark as in the original, only that dark is nearly black |
| `SyncUpFormModel.deleteAttendees`, `SyncUpsListModel.confirmAddSyncUpButtonTapped` | `remove_attendee` and `tidied` of `SyncUp` | Pure functions, so that they can be tested without a screen |
| `startTimer` and `nextButtonTapped` | `struct MeetingClock` with `tick` and `skip` | The rules of a meeting without any waiting |
| `clock.timer(interval:)` | A loop in `keep_time` that sleeps until a given moment | Mosaic has no timer that repeats, and `sleep(1s)` alone comes a little later each time |
| `SpeechClient`, `SoundEffectClient`, `OpenSettings` | `service speech`, `sounds`, `settings` in `dependencies.mos` | The default does what the original does in previews |
| `AsyncThrowingStream` of results | `transcribe(heard: (string) -> void) -> Result<void, SpeechError>` | Mosaic has no streams. A function that gets each text does the same here |
| `@Shared(.syncUps)` with `.fileStorage` | `service sync_ups` in `store.mos` with `files` | One list for all screens, saved whenever it changes |
| `withDependencies { … }` in tests, and `setUpForUITest` in the app | `render … with { … }` and `fakes.mos` | The app doesn't know about its tests. Files, time and random numbers are fake in every test anyway |
| `Destination` and `AlertState` | `enum Destination` and `enum Question`, shown with `match` | One value says what is in front, so two questions can't be open together |
| `AppModel.Path` | `route` in `app`, in `main.mos` | Every screen has an address |
| `onMeetingStarted`, `isDismissed` | Events of the components: `start_meeting`, `finish`, `discard` | The screens don't know about addresses, so tests look at `view.events` |
| `SpeakerArc: Shape` | `draw SpeakerArcs`, with `arc_of` as a function of its own | The angles can be tested without drawing |
| `duration.formatted(.units())`, `Text(meeting.date, style: .date)` | `duration.text(units: 3)`, `Date.at(meeting.date, offset).text(.long)` | Both write in the language of the person |
| `CardView`, `TrailingIconLabelStyle` | `SyncUpCard` | A row with the icon at its end needs no style |
| `MeetingProgressViewStyle` | Two boxes in `MeetingHeader` | `Progress` of the library is lower and takes the colors of the theme |
| `Picker` with `ThemeView` | `ThemePicker`, a group of radio buttons | When this was written, `Select` could only show words. Today it has `row:` for a view for each choice |

## What was left out, and what is different

Left out:

- **Speech, sound and settings.** Mosaic can't recognize speech, play a sound or open the settings of the system. The default of `speech` "hears" the sample text word by word, as the original does in its previews, `sounds` is silent and counts, and `settings` shows a message. So the transcript of a finished meeting is always the sample text, or its beginning. For a real device, provide your own in `app`.
- `ding.wav` and the icon of the app. The license doesn't speak of them, and the app works without them.
- The texts that explain each preview (`Preview` in `Helpers.swift`). What the previews show is in tests instead: a form with the fourth attendee focused, the record screen opened by a link, and speech that fails after two seconds.
- `DebugSnapshots`, with which the original's tests list every property that changes. The tests here look at the screen, at events and at files.
- Changes to the file from outside. It is read once, when the app starts. The library that the original uses watches it.

Different:

- A wide window shows the cards side by side, and the form at the side. In a narrow one they are as on a phone.
- Meetings and attendees are deleted with a button, not by swiping. The library has no rows that can be swiped.
- Every screen has an address, so a meeting can be opened by a link and Back in a browser works. Back during a meeting ends it and keeps nothing. The original has no way back there. The buttons of the app always lead to the screen above, also after a link.
- "Start Meeting" is a large button above the information, and not a row in it.
- Enter in the name of an attendee adds the next one.
- An attendee without a name is called "Someone" everywhere, and a sync-up without a title "Untitled". The original shows an empty text for both, and says "Someone" only when a sync-up has no attendees.
- A transcript without words says "Nothing was recorded.", and a list without sync-ups says what to do. The original leaves both empty.
- When the sync-ups can't be saved, a message says so.
- The time that has passed and the time that is left have the same hourglass, since there is only one.
- "Your meeting meeting will not be recorded" is "your meeting will not be recorded".
- With less than a second for each speaker, each gets one second. In the original nobody is called up then, and the meeting goes on until somebody ends it.

Kept, although it surprises: only a new sync-up loses the attendees without a name. When a sync-up is changed, they stay.

## How it was tested

- `mosaic check` finds no problems, and `mosaic fmt --check` changes nothing.
- There are 58 tests, and 54 pass. 15 only call functions: the rules of a meeting, themes and their contrast, attendees, reading and writing. The other 43 render a component or the whole app, and move its clock. 23 of them are all tests of the original, with their names: 18 from `SyncUpsTests` and 5 from `SyncUpsUITests`.
- **4 don't pass:** `testDelete`, `testEdit`, `testRecord` and `testRecord_Discard`. They press the card of a sync-up. It is a link, and in a test of Mosaic a press on a link doesn't lead anywhere yet. In a copy where the cards and the past meetings also call `router.push`, all 58 pass.
- The app was painted and used with a small program around Mosaic's own engine, until `mosaic run` and `mosaic render` are there, at 1280 and 390 px, light and dark: the list, a sync-up, the form, a meeting that runs, all questions, a past meeting, and a disk that is full. All of it works, links too.

## Worth reading

- `meeting_clock.mos` and `RecordMeeting` in `record_meeting.mos`: the rules are a struct without time, and the component adds the waiting. The timer and the speech end by themselves when the screen goes away.
- `sync_up_detail.mos`: a screen that only shows what it gets and says what people want. One optional enum holds all dialogs and the form.
- `store.mos`: a shared list that is loaded, saved and changed in one place, with changes that wait until a screen has closed.
