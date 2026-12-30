# Texts that are read aloud

Status: ready, and tested since with all others: [all-next.md](all-next.md)
Updated: 2026-12-30 05:19 UTC
Paths: std/core/speech.mos, crates/mosaic_speech, crates/mosaic_rt/src/services/{speech,android}.rs, crates/mosaic_rt/android/java/dev/mosaic/Services.java, crates/mosaic_js/runtime/src/service.js, crates/mosaic_tools/src/build/uses.rs, docs/design/speech.md

The service `speech` in `std.speech`: `await speech.say(text, language: "fr")` reads a text aloud and gives `.ok`, or `.error` with `.unsupported`, `.refused`, `.no_voice` or `.failed`. The design is in [speech.md](../../design/speech.md). This branch is on top of `local/haptics`.

## Done

- macOS and iOS with `AVSpeechSynthesizer`, Windows with `ISpVoice` and both of its lists of voices, the newer one first, Linux and BSD with speech-dispatcher over its socket, Android with `TextToSpeech`, pages with `speechSynthesis`, also those that are painted by the native library. The interpreter uses the same crate as native programs, `mosaic_speech`.
- One text at a time. The queue is written in Mosaic. A voice stops when its task is cancelled, and at the end of the program (below).
- Android's manifest says that the program looks for voices, only if it uses them.
- Android's permission `INTERNET` is asked for by programs with sockets too, and by those that show pictures whose address is on the web or only known when they run. Before, only requests counted. Pictures are all that loads by itself. `build/uses.rs` looks at the optimized program, so an address made of constants is known, and a program that loads nothing still asks for nothing.
- `TestSpeech` in `std.test`, with `said`, `languages`, `now`, `finish()`, `waits` and `fails`.
- Specification, guide, and what agents read. `MOS_INTERFACE` is 51.

## How a program ends

| | Native | `mosaic run` | Pages |
| --- | --- | --- | --- |
| `window.close`, or the last window | silent before the program ends | the same; before, the command could be gone first | |
| A stop | silent after its message is written | silent, while the window still shows why | silent, painted ones too |
| Ctrl+C, SIGTERM, a terminal that is closed | Linux and BSD: the handler of the signal tells speech-dispatcher | the same | |
| A changed program | | its tasks are cancelled, and with them the voice | as when it is left |
| A page that is left | | | silent with `pagehide` |
| The system ends it | Linux: SIGTERM, as above. Phones and logging out of macOS: when the shell lets go of the program. Android stops the text of a program that died by itself, as its source says | | |

It can't be done where nothing of the program runs any more, and the voice belongs to another one. On Linux and BSD, speech-dispatcher then reads the text to its end:

- after `kill -9`, a crash, or when there is no memory left;
- when a program for the command line hangs and is ended by a second Ctrl+C, or a second after the first. It has a handler of its own for that, which this one leaves alone.

## How it was tested

Nothing is compiled yet. The service was tried as a copy in a finished command, with a function in place of the one of the system and `view.settle()` behind each `finish()`: the seven tests of `spoken.mos` and the one of the guide.

## Not confirmed

- The ends above, on any system. For Linux there is a test that ends a program with each of the three signals while it reads to a stand-in, and one for pages that are left. Neither has run yet.
- macOS: whether a voice ends with a program that a signal has ended. Windows: the same for a program that is ended from outside, though SAPI plays in the program itself.
- `INTERNET` in a real package. There are tests for requests, sockets, pictures with an address, with one that is typed, and without any, not run yet.
- That a voice is heard on any system.
- Windows: that `ISpVoice` takes the voices of `Speech_OneCore`. Microsoft documents how a list is opened, but not that this one may be. An accepted answer in its forum does it like this. A test writes the languages of both lists into the log. If the newer voices aren't taken, the older ones speak.
- iOS: what happens with other sound, and with the switch for silence.
- speech-dispatcher itself. The tests speak with a stand-in that answers as its documentation says.

## Questions

- None. Decided: `ISpVoice` on Windows, and no `speed` (*Left out on purpose* in the design).

## For others

- Nothing.
