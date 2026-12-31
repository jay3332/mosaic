# A text that is read aloud

A program for learning words says them, one for cooking reads the next step while both hands are in the dough, and a map says where to turn. Every system has a voice for that.

```mosaic
import std.speech.{speech}
import std.ui.{Button}

component Word {
  consume speech
  property word: string
  state note = ""
  async func listen() {
    note = match await speech.say(word, language: "fr") {
      case ok => ""
      case error(problem) => "${problem.message}"
    }
  }
  Column {
    Button("Listen", on click => listen())
    if note != "" { Text(note) }
  }
}
```

```mosaic
import std.locale.{Words}

export service speech {
  /// Reads a text aloud, and waits until its end.
  async func say(text: Words, language: string = "") -> Result<void, SpeechError>
}

export enum SpeechError {
  case unsupported  // nothing here can speak
  case refused      // a browser only speaks after somebody has pressed something on the page
  case no_voice     // there is no voice for this language
  case failed
}
```

- **It isn't for screen readers.** People who use one hear the program already, in their voice and at their speed, and would hear both at once. What they are to be told goes through `window.announce`. The documentation says so in its first lines.
- **The language is that of the text.** Without one, it is the language of the program, which is right for all of its own texts. A French word in a German program needs `language: "fr"`: a German voice would read it by German rules. A voice of the same language from another region is fine, one of another language never is: that is `.no_voice`.
- **It waits, and ends with its task.** `say` gives its result when the last word was said. When the task is cancelled, such as by `first`, `within` or the end of a component, the voice stops in the middle of the word.
- **It is silent when the program is gone,** however that ends. Most voices are a part of the program. speech-dispatcher isn't, and reads what it has got to the end, so it is told: at the usual end, at a stop, and by a handler for signals that is only there while a text is read. Pages are left with `pagehide`.
- **One after another.** A second `say` waits for the first, and one that is cancelled while it waits is never heard. The queue is written in Mosaic, so it is the same everywhere, and the systems only get one text at a time.
- **Nobody is asked**, and no system has a permission for it.

| | With | `.no_voice` when | Otherwise |
| --- | --- | --- | --- |
| macOS, iOS | `AVSpeechSynthesizer` | `voiceWithLanguage:` has none | |
| Android | `TextToSpeech` | `setLanguage` says so | `.unsupported` without an engine |
| Windows | SAPI's `ISpVoice`, with the voices of `Speech_OneCore` and the older ones | neither list has the language | `.unsupported` without voices |
| Linux, BSD | speech-dispatcher, over its socket | its list has none | `.unsupported` when it isn't installed |
| Pages | `speechSynthesis` | `getVoices` has some, but none for it | `.refused` before the first press, with a line in the log |
| Chips | | | an error when the program is built, as for `http` |

- **Windows** has the newer `Windows.Media.SpeechSynthesis`, which only makes a recording: playing it takes a media player and four kinds of waiting. `ISpVoice` speaks by itself, and can use the same voices. Its usual list only has the older ones, and many languages are only in the newer list, `Speech_OneCore`. So that one is asked first, with the voice in front that the person has chosen there. `SetId` and `EnumTokens` are documented for lists in general, but Microsoft promises nothing about this one. A voice of it that doesn't start is passed over for the next of the same language.
- **Linux** needs no library. speech-dispatcher speaks a protocol of lines, SSIP, on a socket in `$XDG_RUNTIME_DIR`. If nobody listens there, it is started as its own library does it, with `speech-dispatcher --spawn`.
- **Browsers** end long texts early, or never say that they are over. So a page gives them single sentences, and gives up with `.failed` when a voice doesn't begin within ten seconds. Android takes at most 4,000 characters at once, and gets parts as well.

**In a test** nothing is heard, and `say` ends at once. `TestSpeech` writes down what was read, and can take its time:

```mosaic
import std.speech.{speech}
import std.test.{TestSpeech}

test "a second press stops the voice" {
  let speech = TestSpeech(waits: true)
  let view = render Recipe() with { speech }
  view.find(.button, "Read").click()
  expect speech.now == "Peel the onions"
  view.find(.button, "Stop").click()
  expect speech.now == none
}
```

- `said` has all texts, and `languages` the language of each.
- With `waits`, a text goes on until `finish()`.
- `fails` is what `say` gives, such as `.no_voice`.

**What it costs.** Programs without it don't get one byte more. The voices are in a crate of their own, `mosaic_speech`, which the interpreter shares with native programs. It links nothing: Apple's framework is opened with the first word.

**Left out on purpose.** Speed, pitch and the choice of a voice: people set all three in their system, for all programs. That also holds for `speed: 0.7` in a program for those who learn a language, the one good example for it: they can make the voice slower in the system.

**Left out for now.** Which word is being read, to mark it: not all voices tell it. A text with pauses and stresses (SSML). Writing down what somebody says, which needs the microphone and a permission, and gets a service of its own.
