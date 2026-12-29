# mosaic_live

A program that is running, and a tool that looks at it and uses it: the words between the two, how they find each other, and who may. What people and agents see of it is in
[`docs/design/tools.md`](../../docs/design/tools.md#a-program-that-is-running). How far it is built is in [`docs/work/local/live.md`](../../docs/work/local/live.md).

```rust
let places = Places::usual().ok_or("MOSAIC_LIVE is off")?;

// In a tool. The stage of `mosaic_tools` is a `Program` too, without a connection. `apps(&places)` finds all that run.
let mut program = Connection::open(&places, 1)?;
let find = vec![Named::Role(Role::Button, "Save".into())];
let before = program.ask(&Question { find, look: Some(Look::default()), ..Question::default() })?;
let act = Some(Act::Click { view: before.found[0][0], times: 1 });
let after = program.ask(&Question { act, look: Some(Look::default()), ..Question::default() })?;

// In a program, on its own thread and between two turns. `wake` rouses that thread.
let door = Door::open(&places, hello, wake)?;
while let Some(asked) = door.next() {
    let moment = answer(asked.question());
    asked.answer(Ok(moment));
}
```

## What was chosen

- **One question, and one answer that is of one moment.** A question says what to do, how long to wait and what to look at, in this order. With a call for each of these, the program would go on between
  them, and nobody could say what an action did.
- **The program says what is there, the tool says what it means.** A program finds views by the rules of [chapter 19](../../spec/src/chapters/19-tests.typ), acts on one of them by its number, and writes values as they are
  written in Mosaic, because nobody else can. Which view is meant, why something can't be done, what is different, PNG and every sentence are made in the tool, once for all targets.
- **Numbers for views, never names.** A number never means another view later (`NodeId`), so a click on something that is gone hits nothing else.
- **Views at rest.** A program that moves something says where it will be, and not where it is in this moment, and leaves out what is on its way out. Otherwise each answer after a click would have a motion
  in it, and be another one each time.
- **Nothing is sent unasked.** So at most one answer waits for a slow reader, and a program that nobody asks does nothing.
- **JSON, with pixels after it.** Every target reads JSON already. What is missing has its usual value, so small answers are short. A field that somebody doesn't know is an error and isn't skipped: a
  question that is only half understood could do something else than the tool wants. The first thing that both say is the number of the words, so a tool can say when a program is newer than it.

What was left out, and why: a port (every user of the computer and every page in a browser reaches it), a service in the background (one more thing that hangs), files with process numbers (they are used
again), one call for each small question as Slint has it (five calls for a click and what it changed), and running a whole command in the program (each target would need the reader of actions and all
sentences).

- **Passwords never leave the program.** The one who answers takes them out of all words before they are sent, so no tool has to be trusted with that. `is_secret` says that what was typed or set
  is one, so the tool doesn't write it either.

## Finding each other

Each program has a socket that is called like its number, and a table next to the sockets says which program has which number. The same program from the same folder gets its number again when that is
free, and no other program ever does. So `mosaic try 1` can't click in a program that came later.

| | Where |
|---|---|
| Linux | `/run/user/<user>/mosaic/1`, or `/tmp/mosaic-<user>/1` if there is no such folder. Tools look into both. No variable of the shell is asked, because it is missing in some |
| macOS | `mosaic/1` in the folder for temporary files that the system gives each user |
| Windows | The pipe `mosaic-<user>-1` |

`MOSAIC_LIVE` names another folder, for tests and containers, and `MOSAIC_LIVE=off` closes the door. A socket that nobody answers at is left from a crash, and is removed.

## Who may

Only programs of the same user, and nobody over the network.

- The folder belongs to the user, nobody else may enter it, and it isn't a link. Otherwise there is no door.
- Both ends ask the system who the other one is before they read anything: `SO_PEERCRED`, `getpeereid`, and on Windows the user of the other process.
- A pipe has rights for this user only, takes nobody from the network, must be the first with its name, and a tool opens it so that the other side can't act in its name.

A process of the same user is let in. It could read the program's memory as well.

## Sizes and times

| | At most |
|---|---|
| A question | 1 MB |
| An answer | 256 MB of views, and 256 MB of pixels. A picture of 3840x2160 has 33. Memory is only taken as they come |
| Views in an answer | 2,000, unless the question says something else: those that can be seen, and then those near them. The others are counted, and finding by name reaches all |
| Tools at the same time | 8 |
| Until a program counts as busy | 3 s, or as many seconds as `MOSAIC_PATIENCE` says. Then a question that hasn't begun is taken back, so that nothing happens late. For the answer there are five times as many |

## Depends on

`mosaic_base` for JSON and `mosaic_abi` for roles and events; `libc` or `windows-sys` for asking who somebody is. Nothing of the interpreter or the scene, because native programs with `--inspect` get this too.
In a browser there are only the words.
