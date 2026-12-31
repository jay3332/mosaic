# Signing in with OAuth: a package, `random.secret` and `arrivals.listen`

Status: ready
Updated: 2026-12-31 00:05 UTC
Paths: packages/sign-in, std/core/services.mos, crates/mosaic_socket/src/door.rs, crates/mosaic_secrets/src/fresh.rs, crates/mosaic_rt/src/services, crates/mosaic_c/runtime, docs/design/sign-in.md

## Done

1. **[The design](../../design/sign-in.md)**: the rules, where tokens stand, the way back on each system, and what isn't built with what it costs.
2. **The package [`sign_in`](../../../packages/sign-in/README.md)**, all in Mosaic: an authorization code with PKCE in the browser of the system, `state` and `iss` checked, tokens in `secrets`, one renewal at a time with a new renewal token each time, signing out, `TestAccount` for tests, and errors for people.
3. **`random.secret(bytes: 32)`**: a text for addresses from the random numbers of the system. If the system gives none, the program stops. In tests it is made up from the seed, like all of `random`.
4. **`arrivals.listen(path, work)`**: a port on 127.0.0.1 as long as `work` runs, for `mosaic run`, the command line, and services that take no scheme. `none` on pages and phones. The browser shows one sentence that says that people can go back. Since `local/comes-to-front`, the window comes to the front then, or asks for attention.

`MOS_INTERFACE` is 67 for both additions. Programs that exist have nothing to change.

## Read as somebody who wants to break in

| What was tried | What happens | Test |
| --- | --- | --- |
| Another program on this computer connects first | It gets a 404 or the page, and the listener goes on. It can hold all 16 connections for 10 seconds again and again, and then nobody can sign in that way; it learns nothing | `who_says_nothing_holds_nobody_up`, `more_than_there_is_room_for` in `mosaic_socket` |
| Another program opens the same port | The system refuses it. That is so on Windows, too, [also with `SO_REUSEADDR`](https://learn.microsoft.com/en-us/windows/win32/winsock/using-so-reuseaddr-and-so-exclusiveaddruse), for a socket at one address | `nobody_else_is_there`, which also looks whether another address of this computer has the port |
| **Another program reads the address that the browser was opened with** | **Open, and no program can close it.** On Linux everybody on the computer sees it for a moment in the list of processes. With `state` and the challenge from there, it could sign itself in and send its own answer: the person would then be in the account of somebody else. It never gets the person's own tokens, because the secret of PKCE isn't in the address | None |
| A page of somebody else sends the browser to the listener, or opens the scheme | The `state` is wrong, so it is passed over, and the attempt goes on. The page in the browser has nothing of the address in it | `only_the_right_path_is_an_answer`, "somebody signs in through an address of this computer" |
| Two `state`s | No answer to our question, passed over | "takes only an answer to its own question" |
| Two `code`s, or an empty one | The attempt ends with an error | The same |
| `iss` is missing, wrong or there twice though the program gives an `issuer` | `.wrong_sender`, also for an answer that is an error | The same |
| The address for tokens answers with a redirect | It isn't followed. **Found:** tokens in the text of the redirect itself would have been taken. Now only 200 is a yes | "reads what comes back for a code" |
| `authorize`, `token` or `revoke` without `https` | `sign_in` gives `.setup` and opens nothing. A server on the same computer is allowed | "says what is wrong with a service" |
| `more` replaces `redirect_uri`, `state` or the challenge | `.setup` | The same |
| A token in what a program prints, in the message of a stop, in `mosaic tree` or a recording | **Found:** what was kept was hidden as a whole, but it is JSON with two tokens in it, and each by itself was shown. `secrets` now hides the texts in JSON one by one, for every program | `what_is_in_json_is_hidden_by_itself` in `mosaic_secrets` |
| A token in an error | `SignInError.message` has only the word of the service, such as `invalid_scope` | "says why nobody was signed in" |

What is left on pages: while a page is developed, `mosaic run` puts its states into `sessionStorage` for a moment when a file has changed, and the tokens are in them. A page that was built has none of that.

## How it was tested

With the command of run 52803292635, on 71a9646f7, before the merge of `local/all-next`:

- The 15 tests of the package, the program in its README with its test, and the programs of the guide.
- `arrivals.listen` in `mosaic run` with real connections: one that says nothing, `/favicon.ico`, a wrong `state` and then the right one, and a task that is cancelled. After both ends the port is closed. This is the test `listening::runs` in `mosaic_cli`, done by hand.
- `random.secret` and `print` of two tokens that were kept as JSON: both are `•••`.

The same again with the command of run 52850836138, on 8c3cb88ef of `local/batch-2`, where every program needs its imports: nothing to report.

On GitHub, in `local/batch-1`:

- Run 52846813113: all of `mosaic_interp`, with the tests "secrets" and "a browser comes to an address of this computer".
- Run 52848409350: `listening::runs` in `mosaic_cli`. The four tests that fail in that run have nothing to do with this branch.
- Run 52851064306: `mosaic_js`, but for one test of web components that isn't about this branch.
- Run 52849492728: all of `mosaic_ir`, `mosaic_c`, `mosaic_secrets` and `mosaic_socket`, with the six tests of the listener, and `mosaic_rt` but for one test in `layout.rs` that isn't about this branch. No expected text has changed because of it.

In `local/sign-in`, on 2202566f3, `mosaic_socket` passed on Windows (run 52864269114) and on macOS (run 52867170412), with all six tests of the listener.

Not run yet: the same in a program that was built, which `listening::builds` does in the workflow Build, and signing in on a page.

## For others

- Nobody has signed in with a real service yet. That needs an account and somebody who looks at it.
