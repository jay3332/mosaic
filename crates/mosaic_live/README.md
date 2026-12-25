# mosaic_live

A program that is running, and a tool that looks at it and uses it: the words between the two, how they find each other, and who may. What people and agents see of it is in
[`docs/design/tools.md`](../../docs/design/tools.md#a-program-that-is-running). How far it is built is in [`docs/work/local/live.md`](../../docs/work/local/live.md).

```rust
// In a tool. The stage of `mosaic_tools` is a `Program` too, without a connection.
let mut program = apps()?[0].open("mosaic try")?;
let look = Some(Look::default());
let before = program.ask(&Question { find: vec![Named::Role(Role::Button, "Save".into())], look, ..Question::default() })?;
let act = Some(Act::Click { view: before.found[0][0], times: 1 });
let after = program.ask(&Question { act, look, ..Question::default() })?;

// In a program, on its own thread and between two turns. `wake` rouses that thread.
let door = Door::open(hello, wake)?;
while let Some(asked) = door.next() {
    let moment = answer(&asked.question);
    asked.answer(moment);
}
```

## What was chosen

- **One question, and one answer that is of one moment.** A question says what to do, how long to wait and what to look at, in this order. With a call for each of these, the program would go on between
  them, and nobody could say what an action did.
- **The program says what is there, the tool says what it means.** A program finds views by the rules of [chapter 19](../../spec/src/chapters/19-tests.typ), acts on one of them by its number, and writes values as they are
  written in Mosaic, because nobody else can. Which view is meant, why something can't be done, what is different, PNG and every sentence are made in the tool, once for all targets.
- **Numbers for views, never names.** A number never means another view later (`NodeId`), so a click on something that is gone hits nothing else.
- **Nothing is sent unasked.** So at most one answer waits for a slow reader, and a program that nobody asks does nothing.
- **JSON, with pixels after it.** Every target reads JSON already. Fields are only added: what is missing has a default, and what is unknown is skipped. The first thing that both say is the number of the
  words, and a tool knows all older ones.

What was left out, and why: a port (every user of the computer and every page in a browser reaches it), a service in the background (one more thing that hangs), files with process numbers (they are used
again), one call for each small question as Slint has it (five calls for a click and what it changed), and running a whole command in the program (each target would need the reader of actions and all
sentences).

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
| An answer | 64 MB. A picture of 3840x2160 pixels has 33 |
| Views in an answer | 2,000, unless the question says something else: those that can be seen, and then those near them. The others are counted, and finding by name reaches all |
| Tools at the same time | 8 |
| Until a program counts as busy | 3 s. Then a question that hasn't begun is taken back, so that nothing happens late |

## Depends on

`mosaic_base` for JSON and `mosaic_abi` for roles and events; `libc` or `windows-sys` for asking who somebody is. Nothing of the interpreter or the scene, because native programs with `--inspect` get this too.
In a browser there are only the words.
