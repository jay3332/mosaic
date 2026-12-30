# `live`, design A: from the program's side

Nothing of this is built. "Tried" means that I ran it (see the end). The code is that of `04d0241c`.

**What a program does itself:** it answers four questions between two turns, and keeps a log. The tool finds the view that is meant, and makes refusals, differences, PNG and tests.

| | is there | missing |
|---|---|---|
| stage, `mosaic run` | nearly everything, in `Session` | a place where questions wait for the end of a turn; setting any state |
| native, `--inspect` | views, input, painting, what is still open | from `mosaic_c`: places of views; names of states, a function that writes each as text |
| page | roles, labels, input, what covers what (`hands.js`) | from `mosaic_js`: the same; pictures |
| any other program | | not a byte of this gets in |

```rust
/// What a program does itself, on its own thread, between two turns.
pub trait Views {
    fn look(&mut self, at: &Look) -> Result<Sight, Lost>;
    fn act(&mut self, window: u32, act: &Act) -> Result<Done, Lost>;
    fn cells(&mut self, ask: &Cells) -> Result<Vec<Instance>, Lost>;
    fn pixels(&mut self, window: u32, scale: f32) -> Result<Pixels, Lost>;
}
/// What tools work with: the stage or a connection. These are answered beside the program (for a page by `mosaic run`), also when it hangs.
pub trait Live: Views {
    fn about(&mut self) -> Result<About, Lost>;
    /// What happened after entry `after`, once there is something or the program is at rest. On the stage, time passes only here.
    fn news(&mut self, after: u64, until: Until, within_ms: f64) -> Result<News, Lost>;
    fn refresh(&mut self) -> Result<Refreshed, Lost>; // looks at the files now
}
pub struct About { words: u32, name: String, folder: String, target: Target, windows: Vec<String>, version: u32, since: f64 }
/// `only`: views with this role, text or `#id`. It may give too many, never too few.
pub struct Look { window: u32, inside: Option<ViewId>, only: Option<Called>, unseen: bool, most: u32, problems: bool }
/// `entry`: the last one of the log that this shows already.
pub struct Sight { entry: u64, views: Vec<View>, left_out: u32, focus: Option<ViewId>, problems: Vec<Problem> }
/// `dump::Line` with its place in the source, and with strings that can go to another thread.
pub struct View { id: ViewId, depth: u16, role: Role, label: String /* … */ }
pub enum Act { Click(ViewId, u8), Hover(ViewId), Focus(ViewId), Type(Option<ViewId>, String), Press(Keys),
    Drag(ViewId, Point), Scroll(ViewId, Point), Resize(Size), Back }
pub enum Done { Yes { after: u64 }, Gone, Unseen, Covered(ViewId), Disabled, NoField, InUse, Stopped }
pub struct Cells { of: String, set: Option<(String, Json)> } // of a component, of `Row[2]`, or all
pub enum Until { Any, Rest }
pub struct News { entries: Vec<Entry>, gone: u64, still_open: Vec<String> }
pub struct Entry { number: u64, at: f64, who: Who, what: What } // the person, tool 2, or the program
pub enum What { Turn(Turn), Request { what: String, end: Option<String> }, Print(String), Late { ms: f64, by: String }, Loaded(u32), Stopped(Stop) }
pub enum Refreshed { Same, Loaded { kept: u32, lost: Vec<String> }, Broken(Json), Fixed }
pub enum Lost { Ended(Option<Stop>), Busy { ms: f64 }, Closed, Words(String) }
```

**1. One interface.** `try` is look, act, news, look; `wait` is news and look; `why` is the source and cells. `impl Views for Session` serves the stage and `mosaic run`; `Attempt` and `Tree` take `&mut dyn Live`. `Hands` and `items` move from `mosaic_interp` to `mosaic_scene`, for `mosaic_rt`.
- The program gives role and label, because each target has the rules of chapter 19. With raw attributes, the tool would need them too.
- `act` takes a view's number and does all at once: scroll, see what covers it, press, release. Not single events: views move between messages. Not names, or each target needs its own refusals.
- Problems of layout only for `tree` and after a `try`: that paints the window about three times.

**2. The words.** 4 bytes of length, 1 of kind, then JSON or pixels; for pages a WebSocket. JSON, because every side reads it already; not a binary form, nor HTTP and MCP in each program, as in Slint. It begins with a version; fields are only added, and the tool knows all versions.
- 99,000 views are 12.6 MB of JSON. So `look` gives what can be seen, up to 2,000 views (about 250 kB), and counts the rest; `only` finds one among all. Questions have up to 1 MB, answers 64 MB.
- **A slow reader** costs memory for one answer: the program's thread only copies records, and a thread for each connection (8 at most) writes them, and then reads the next question. `news` is asked for, never sent, so nothing queues up.
- **Several tools** act one after the other, and each entry says whose it was. No lock: a tool that hangs would keep it. When a tool goes away, or gives up after 5 s, a question that hasn't begun is taken back, so no click comes late.
- **If the program hangs,** the thread says since when, and still gives the log. If it ends, there are last words with code and place, or just the end; the tool says during which action.

**3. Finding each other.** Sockets `mosaic/<number>`, and a counter with a lock.
- Linux: in `/run/user/<uid>`, else `/tmp/mosaic-<uid>` (0700, its owner checked, no links); the tool looks in both, whatever the variables say. macOS: the user's temporary folder. Windows: a named pipe for this user, not for the network, opened so that the other side can't act for the user.
- Before the first byte, both ask the system who the other one is (`SO_PEERCRED`, `getpeereid`, on Windows the user of the other process).
- `apps` connects to each. A socket that refuses is left from a crash, and is removed. Not files with process numbers, which become wrong; not a port with a secret, which others can reach.
- **Unlike tools.md, `tree`, `try`, `render` and `why` take a running program only by its number,** which `mosaic run` prints. `mosaic try board 'click button "Pay"'` runs on the stage today, where nothing gets out; it must not become a real click because `board` happens to run. The answer then ends with "It also runs as 3". So the same name twice is no problem.
- Containers and ssh: the tool runs on the same side, or both share a folder (`MOSAIC_LIVE`). If the folder can't be opened, `apps` says so instead of "nothing runs".

**4. State, log, wait.**
- **`state`:** values leave as Mosaic writes them, cut to 200 letters by the program; they come in as JSON, which every target reads. Not JSON both ways: the tool would need the types to write `.mine`.
- **`log`:** a ring of 1,000 entries or 256 kB, which says how many are gone. Prints, stops and new versions are always in it, because `mosaic run` tells them anyway. Turns, late frames and requests (without headers and bodies) only until 2 minutes after a tool's last question; else it costs one `if` for each turn. `trace.rs` has to learn to stop.
- **`idle`:** no request open, no motion with an end, no timer within 500 ms. (tools.md: no timer at all, but then a clock is never idle.) `try` waits for it 500 ms at most after each action, `wait` 10 s, and the answer names what still goes on. `text` and `gone` look again after each entry.
- **The person comes first:** an action waits until no key or button was used for 500 ms, and is refused after 2 s. Not at once: a click takes the focus from somebody who types.
- **`secure`:** (a) `mosaic_ir` finds, once for all targets, which states can get into such a field, through properties and `bind`, with the constant arguments of each call. They are never read. (b) The text of the field, from 4 letters on, is replaced in everything that leaves. (c) The field is `•••` and blank in pictures until it is emptied, also while its button shows the password. Not only (c): the state has the same text.
- **Title:** `Board (used by a tool, Shift+F12 ends it)`. `act` can't press this key, and nobody gets in until it is pressed again. A page has a line to click, because Firefox uses the key.

**5. After an edit.** `tree`, `try` and `render` on a running program begin with `refresh`. If it doesn't compile, they answer what `mosaic check` says, do nothing, and name the version that still runs. Not the old version with a warning: an agent would judge its edit by the wrong program. A native program can't load anything, so the tool says first if its files are newer.

**6. `record`** writes the log as a `test`. Not a second recorder, and not `Recording`: nobody can read it, and a new layout breaks it. Events are noted with role and label before they are delivered, because the view may be gone afterwards. Typing in one field becomes one `type`; what appeared and stayed becomes `expect view.has(…)`, five at most. The test runs on the stage before it is given, and the answer says which step fails. Tests begin anew, so `mosaic record <folder>` starts a program that is attached from its first turn. Tests have no `http`: the answer says which service needs a stand-in.

**7. For agents.** `tree`, `try`, `render` and `why` also take a number; twins would cost words in each request. New, in at most 150 tokens: `apps`, `state`, `log` (with `test` for `record`). One entry, `mosaic mcp`, shows the programs of its folder and counts others. Calls that wait get a thread, so `check` goes on.

| | Slint 1.19.1 | Mosaic |
|---|---|---|
| in each request | 18 tools, 20,685 bytes, once for each program and port | 6 tools, 2,338 bytes, once; goal with this: 5,000 |
| a click and what it changed | 5 calls, 14,450 bytes | 1 call, 160 bytes (stage) |
| a button that is covered, or scrolled away | `{}` and nothing happens; not in the tree | refused, with what covers it; scrolled to |
| states | those marked `@testable`, only reading | all, also setting |
| wait, log, problems, edits, tests | no; raw events, 1,024 at most | yes |
| a password; who may ask | in clear; all on the computer (`Origin` checked, `Host` not) | `•••`; the same user |
| a program that hangs | silent | says so, with its log |

Slint's side is tried or read in its source; of ours, numbers and buttons are tried on the stage.

**8. Dangers.**
- *Another user* is stopped by the folder and the check. *A process of the same user* isn't: it could read the program's memory as well.
- *A page in a browser* can't open sockets or pipes. The port that `mosaic run` has for pages takes programs, never tools, and checks `Host`, `Origin` and a random word in the page; other devices only if the person says so. `mosaic mcp --http` leaves running programs out until it has its key.
- *Texts like orders* stay in quotes on one line, cut, with invisible signs written out; the instructions call them contents.
- *Somebody else's program* can only lie about itself: its answers have limits, and its paths are opened only inside of the project.

**9. Order.** (1) `mosaic_live` with records, JSON and traits. The stage goes through it, and its tests run directly and through JSON; nothing looks different. (2) Sockets on Linux and `mosaic run`: `apps`, `tree`, `try`, `render`, in windows and terminals. (3) Log, `state`, `wait`, passwords, title, `refresh`: an agent edits, looks and corrects. (4) The tools in `mosaic mcp`; the comparison with Slint, and the attack. (5) macOS and Windows. (6) `record`. (7) Native and pages, when their generators are free.

**Risks.** (1) `look` holds up the window: `dump_lines` works out the roles of the whole tree first (`dump/mod.rs:87`), so it needs a walk over what can be seen; measure this in step 2. (2) The stage's answers change on their way through records. (3) A password gets out in a form that nobody thought of, such as a hash. (4) `mosaic_c` and `mosaic_js` are being rewritten, and need tables for states and places. (5) Windows and macOS can't be tried here.

**What I ran,** in `~/mosaic-work/scratch/live-design/`: `slint.py`, `covered.py`, `password.py` with Slint's viewer on the private display; `mosaic tree` and `try` with `examples/counter.mos`, `covered.mos`, `far.mos`, `tree --json` with `many_33000.mos`, `tools/list` of `mosaic mcp`. **Not tried:** macOS, Windows, the key, pictures of a page, and all limits and times, which are choices and not measurements.
