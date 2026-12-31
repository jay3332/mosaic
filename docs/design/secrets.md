# Secrets

**This is built**, as far as [the report](../work/local/secrets.md) says. What nobody has tried on a real system stands there, too.

A program that signs in gets a token and wants it again at the next start. `storage` is the wrong place: it is a plain file, and every program of the same person can read it. `secrets` puts small texts where the system keeps its own.

```mosaic
import std.secrets.{SecretError, secrets}

service account {
  consume secrets
  state token: string? = none
  state problem: SecretError? = none

  async func start() {
    match await secrets.get("token") {
      case ok(found) => token = found
      case error(why) => problem = why
    }
  }
  async func signed_in(new: string) {
    token = new
    // It works until the program ends, also if it can't be kept.
    if let .error(why) = await secrets.set("token", new) { problem = why }
  }
}
```

| | |
| --- | --- |
| `async get(name: string) -> Result<string?, SecretError>` | The text, or `none` if there is none |
| `async set(name: string, value: string) -> Result<void, SecretError>` | Keeps it in place of the one before |
| `async remove(name: string) -> Result<void, SecretError>` | Forgets it. It is fine if there was none |

| `SecretError` | When | What a program does |
| --- | --- | --- |
| `.unsupported` | There is no such place here: pages, and a Linux system without a Secret Service. For a device, `mosaic build` says it | Asks for the password at each start, and says so |
| `.locked` | There is one, but a person has to unlock it, and can't be asked here | Asks to unlock it, and tries again |
| `.refused` | The person or the system said no | Goes on without it. Asking again at once only annoys |
| `.failed(message)` | Anything else, such as a full disk or a file that can't be read any more. Never has the secret in it | Shows the message |

- **Asynchronous**, because the system may show a dialog and wait for a person. What one program starts is done in its order, so a `get` after a `set` finds the new text.
- **An empty text is a text.** The keychain in a file takes empty data as "[no need to modify the data](https://developer.apple.com/documentation/security/seckeychainitemmodifycontent(_:_:_:_:))" and says that all went well, so the old secret would stay. There, one byte that is in no text stands for the empty one.
- **All or nothing.** A `set` that fails leaves the text before as it was. The keychain and the Secret Service change one item in one step. Where we keep a file, the new one is written beside the old one, and takes its name when it is whole and on the disk.
- **Texts only.** Bytes go in as `data.base64()`, and `Bytes.from_base64` brings them back. A second pair of functions would say nothing new.
- **Names are not secret.** Every system keeps them readable. So no address of a person belongs in one.
- **Whose they are.** They belong to the `id` of the `app`, as the folder of `storage` does. `mosaic run` keeps them under a name of its own, so developing never touches what the installed program has. `mosaic try`, `mosaic test`, `live` and the prover have them in memory only.

## No silent way out

If there is no safe place, all three functions say `.unsupported`, and **nothing is written anywhere**. Many libraries take a file then, some with a key that stands in the program. That looks safe and isn't, and neither the program nor the person hears of it. Whoever wants a file anyway writes `storage.set`, and has decided it.

There is no function that asks beforehand whether it works. The answer could be another one a moment later, and `get` at the start says it anyway.

**On pages it is always `.unsupported`.** Whatever a page can read, every script in it can read, so there is nothing to build on. OWASP [says about local storage](https://cheatsheetseries.owasp.org/cheatsheets/HTML5_Security_Cheat_Sheet.html): "Do not store session identifiers in local storage as the data is always accessible by JavaScript." Encrypting it changes nothing, since the script has the key too. A page leaves the secret to its server, which answers the sign-in with a cookie:

```
Set-Cookie: __Host-session=…; Secure; HttpOnly; SameSite=Lax; Path=/
```

A cookie with `HttpOnly` ["can't be accessed by JavaScript"](https://developer.mozilla.org/en-US/docs/Web/HTTP/Guides/Cookies), and `__Host-` keeps other hosts of the domain from setting it. The browser sends it along with each request to the same server, and `http` needs nothing for that. So the program never sees it: it asks the server who is signed in. In development, a page writes one line to the console that says so.

## What each system does

| | Where | What it protects from |
| --- | --- | --- |
| macOS | The login keychain, as a generic password | Other programs: the system asks the person before another one reads it |
| iOS | The keychain, `AfterFirstUnlockThisDeviceOnly` | Other programs never see it |
| Windows | A file in the folder of the app, encrypted with `CryptProtectData` | Other people, and whoever gets the disk or a backup. **Not other programs of the same person** |
| Linux, BSD | The Secret Service (GNOME Keyring, KWallet, KeePassXC) over D-Bus, in the default collection | The same as on Windows, once it is unlocked. A service may be stricter |
| Android | A file in the folder that isn't backed up, encrypted with a key of the Keystore | Other programs, and whoever gets the storage of the device |

The guide says the third column too: on Windows and Linux, `secrets` is better than a file, and no wall against a program that the person has started.

**macOS.** There are two keychains. Apple [recommends](https://developer.apple.com/documentation/technotes/tn3137-on-mac-keychains) the *data protection* one, but it needs entitlements that "must be authorized by a provisioning profile", in "an app-like bundle structure". Programs of the command line, everything that `mosaic run` shows, and our packages have no profile. So it is `SecItem` with the file-based one, which works for all of them, though Apple calls it "on the road to deprecation". Never one or the other by what is there: after an update, a program would look in the wrong one and find nothing. A build with a profile can move over later, once and on purpose. It keeps other programs out with an access control list for each item.

**iOS.** The items are readable after the first unlocking since the start, ["recommended for items that need to be accessed by background applications"](https://developer.apple.com/documentation/security/ksecattraccessibleafterfirstunlockthisdeviceonly), and "do not migrate to a new device". They aren't synchronized.

**Windows.** The Credential Manager would be the obvious place, but a text [can't be larger than 2560 bytes](https://learn.microsoft.com/en-us/windows/win32/api/wincred/ns-wincred-credentialw) there, and tokens are. A program would work until one is longer. `CryptProtectData` has no such limit, and holds as much: ["only a user with the same logon credential"](https://learn.microsoft.com/en-us/windows/win32/api/dpapi/nf-dpapi-cryptprotectdata) can decrypt it, usually only on this computer. It has a checksum against changes, but "in some cases may succeed with corrupted output", so the file has one of its own, as that of `storage`. It gets `CRYPTPROTECT_UI_FORBIDDEN`, never `LOCAL_MACHINE`, with which every user could read it. An additional password in the program would be no secret, so there is none.

**Linux.** The [Secret Service](https://specifications.freedesktop.org/secret-service/latest-single/): `SearchItems` by the `id` and the name, `Unlock`, `GetSecret`, and `CreateItem` with `replace`.

- If the collection is locked and there is a display, the service shows its own dialog. Dismissed is `.refused`.
- **In a terminal over SSH** there is often no session bus, or nobody owns `org.freedesktop.secrets`: `.unsupported`. If there is a service but no display, its dialog would appear nowhere or in front of somebody else: `.locked`, without asking.
- The session is `plain`: "The plain algorithm does no encryption whatsoever." The other one keeps a secret from somebody who listens on the bus of the session. That is a program of the same person, and it can ask the service itself. It would be cryptography of our own, against nobody.
- The attributes of an item "are not part of the secret", hence the rule about names.

**Android.** An AES key in the [Keystore](https://developer.android.com/privacy-and-security/keystore), used by the system's `Cipher` with GCM. "Key material never enters the application process." The key never leaves the device, so the file is in [`getNoBackupFilesDir`](https://developer.android.com/identity/data/autobackup): restored elsewhere, nobody could read it. It is asked for from Rust, so that no package has Java for it that doesn't need it. Android 6 is enough, which is our oldest one. All of it runs on another thread, as Android asks for.

**The file on Windows and Android** has all secrets of the program, with their names, and is encrypted as a whole. It is read for each call and changed under a lock, because a program may run twice. If the system can't decrypt it any more, as after a password that somebody else has set, `get` says `.failed`. The next `set` begins a new file, and the old one stays beside it as `secrets.old`: otherwise the program could never keep anything again. Any other failure leaves the file as it is.

**From far away.** Where the system would have to ask and may not, as for a Mac over SSH, it says [`errSecInteractionNotAllowed`](https://developer.apple.com/documentation/security/errsecinteractionnotallowed), which is `.locked`. On Windows, a file that can't be decrypted there is `.failed`.

Not protected on any system: the memory of the running program, and what the program itself does with the text. The library doesn't promise to wipe it.

## Nobody else hears of it

A secret must not stand in what a program prints, in a recording of `mosaic try` or `live`, in what `mosaic why` tells, or in the message when it stops.

**A type `Secret` that nothing prints** was the first thought. It holds until the program needs the token: `"Bearer ${token.reveal()}"` is a text again, and that one stands in the headers of every request that a tool shows. So the type would need the second way anyway, and every program would pay for it with calls.

**The simpler way is there already.** What is typed into a field for passwords is hidden [by what it is, and not by where it is](../../crates/mosaic_interp/src/runtime/secrets.rs): the runtime remembers the text and takes it out of everything that leaves the program, also as a part of another text, in quotes, in JSON and in an address. `get` and `set` tell it their text, before anybody else has it. So a program writes nothing, and what the token went into is covered too.

- **The interpreter** adds them to the same list, which already goes on when the program changes while it runs.
- **Native programs** use the same code, from `mosaic_secrets`, for `print`, warnings and the message of a stop. It is linked only into programs with `secrets`. The others have one question more there, whether somebody has set something that hides.
- **What a program of the command line writes with `cli`** is its result and not a note, so it is as the program wants it.
- **Recordings** have the word `text` in place of the text, so one that is read from a file goes on with `•••`.
- **Pages** never keep a secret. What a program gives to `set` there is a text like any other, also for `print`. `get` gives none, so none of it can be in the state that a page keeps in `sessionStorage` while it is developed.
- **Files and `storage`** aren't filtered: what a program writes there it has decided to write.

*Short ones.* Who hides by content and is given `a` would replace every `a`. So it depends on the length:

| Characters | Hidden |
| --- | --- |
| 8 and more | Everywhere, also in the middle of a word |
| 4 to 7 | Where no letter or digit is next to it: `it is true`, but not `untrue` |
| 1 to 3 | Only where it is a value by itself: the whole text, in quotes, or after `=`, as in `pin=12` |
| 0 | Nothing is there to hide |

A token is longer than all of these. A pin of four digits is hidden in `code 1234`, and so is another number that happens to be the same.

*JSON.* If the text is JSON, each text of eight or more characters in it is hidden by itself, too. A program that keeps two tokens in one text sends them one by one.

*Limits.* What a program computes from a secret is another text: its Base64, its hash, its halves, its length. After 2000 texts the oldest is forgotten, and typed keys count; those of `secrets` get a list of their own, so that typing never pushes one out.

## In a test

```mosaic
import std.test.{TestSecrets}

test "says that nobody stays signed in" {
  let secrets = TestSecrets(fails: .unsupported)
  let view = render SignIn() with { secrets }
  …
  expect view.has(.alert, "You will have to sign in again next time")
}
```

`TestSecrets(kept: ["token": "abc"], fails: none)` has `values`, and `fail(why)` for later, as `TestStorage` does. A test without it gets a place that is empty and works. What a test puts into a `TestSecrets` is made up, so it isn't hidden: a failure that says `•••` in place of `abc` helps nobody.

## What it costs

A program without `secrets` has no code of it on any system but the question named above, and a page not one byte. On Linux it needs the session bus from the first call on, on Windows one more function of the system, on macOS and iOS the framework `Security`, which is loaded then, so that no other program has its name. `MOS_INTERFACE` 56, together with the other services.

## To be tried

These are what I expect, and no documentation that I found says them:

- whether macOS asks the person again after each build of a program that isn't signed, and whether the login keychain is locked in a session over SSH;
- whether `CryptUnprotectData` works in a session over SSH on Windows;
- whether KWallet and KeePassXC take a `plain` session, as GNOME Keyring should.

## Left out

- **Fingerprint and face.** They need a reason that the system shows, and a profile on macOS. They can come as an argument of `set`.
- **Sharing between programs or devices**, such as iCloud Keychain. What is synchronized is no longer only here, so it must not happen by itself.
- **A list of all names.** A program knows its own.
- **The portal of Flatpak**, which gives a sandboxed program one key for a file. It would need cryptography of our own.
