# Texts that are read aloud

Status: working
Updated: 2026-12-30 03:58 UTC
Paths: std/core/speech.mos, crates/mosaic_speech, crates/mosaic_rt/src/services/{speech,android}.rs, crates/mosaic_rt/android/java/dev/mosaic/Services.java, crates/mosaic_js/runtime/src/service.js, docs/design/speech.md

The service `speech` in `std.speech`: `await speech.say(text, language: "fr")` reads a text aloud and gives `.ok`, or `.error` with `.unsupported`, `.refused`, `.no_voice` or `.failed`. The design is in [speech.md](../../design/speech.md). This branch is on top of `local/haptics`.

## Done

- macOS and iOS with `AVSpeechSynthesizer`, Windows with `ISpVoice` and both of its lists of voices, the newer one first, Linux and BSD with speech-dispatcher over its socket, Android with `TextToSpeech`, pages with `speechSynthesis`, also those that are painted by the native library. The interpreter uses the same crate as native programs, `mosaic_speech`.
- One text at a time. The queue is written in Mosaic. A voice stops when its task is cancelled, and at the end of the program.
- Android's manifest says that the program looks for voices, only if it uses them.
- `TestSpeech` in `std.test`, with `said`, `languages`, `now`, `finish()`, `waits` and `problem`.
- Specification, guide, and what agents read. `MOS_INTERFACE` is 51.

## How it was tested

Nothing is compiled yet. The service was tried as a copy in a finished command, with a function in place of the one of the system and `view.settle()` behind each `finish()`: the seven tests of `spoken.mos` and the one of the guide.

## Not confirmed

- That a voice is heard on any system.
- Windows: that `ISpVoice` takes the voices of `Speech_OneCore`. Microsoft documents how a list is opened, but not that this one may be. An accepted answer in its forum does it like this. A test writes the languages of both lists into the log. If the newer voices aren't taken, the older ones speak.
- iOS: what happens with other sound, and with the switch for silence.
- speech-dispatcher itself. The tests speak with a stand-in that answers as its documentation says.

## Questions

- None. Decided: `ISpVoice` on Windows, and no `speed` (*Left out on purpose* in the design).

## For others

- Nothing.
