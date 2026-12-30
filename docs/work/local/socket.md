# Sockets

Status: working
Updated: 2026-12-29 20:45 UTC
Paths: std/core/sockets.mos, crates/mosaic_socket, crates/mosaic_rt/src/services/socket.rs, crates/mosaic_tools/src/run/system/socket.rs, crates/mosaic_js/runtime/src/socket.js, crates/mosaic_interp/src/{platform/socket.rs,intrinsics/sockets.rs}

Step 9 of [cores](../../design/cores.md#19-order-of-building), with all nine rules of section 11.

## What is there

- `std/core/sockets.mos` has the whole behaviour, once, in Mosaic: `Socket`, `TestSocket`, `SocketError` and the service `socket`. Programs import them from `std.sockets`, and `TestSocket` from `std.test`. Below it is `service wire`, which isn't exported and is one connection: open, receive, send, close, and wait for the network.
- `crates/mosaic_socket` is one connection natively: RFC 6455 in Rust over a stream of bytes, and the streams of the systems. The interpreter, `mosaic run`, previews and built programs all use it.
- `runtime/src/socket.js` is one connection in a page.
- `MOS_INTERFACE` is 35.

| System | Connection | Tried |
|---|---|---|
| Linux, BSD | libcurl with `CONNECT_ONLY`, one thread each | On Linux, with `ws://` |
| Web | `WebSocket` | In Chromium, with `ws://` |
| Windows | WinHTTP | Its own tests pass, with `ws://` (Try 52670166656). `sockets::runs` of the command line failed there: see *Open* |
| macOS, iOS | `NSURLSessionWebSocketTask` | It compiles for macOS. **Nobody has run it** |
| Android, and C compiled to WebAssembly | None: `.failed("Sockets don't work on this system yet")` | |

## How it was tested

- **Rules**: 15 tests with a connection that the test plays (`tests/library/sockets/rules.mos` of `mosaic_interp`), and 11 with `TestSocket` (`sockets.mos` beside it). They run in the interpreter, as JavaScript in Node, and as C with `gcc -O2`. All pass. Tests in modules of the library don't run by themselves, and a program can't declare intrinsics. So `joined.rs` puts the text of the module and the tests into one file.
- **Protocol**: 17 tests in `mosaic_socket`, and 4 with its own server on 127.0.0.1 and the real libcurl, one with 100,000 messages.
- **Round trips of programs** with that server: `mosaic run`, and the program that `mosaic build` makes on Linux (`crates/mosaic_cli/tests/program/sockets.rs`; the second is `ignored` in a usual run, as the one for command lines is, because it compiles the library). Texts, bytes, 500 kB in one message, fragments, a ping, 100,000 messages, a break with a new connection after 0.5 to 1 s, code 4000 from the server, and code 1000 when the program ends.
- **Page**: 5 tests of `socket.js` in Chromium with a server of the test (`runtime/tests/socket.page.js`). They test the connection and not a whole program with `Socket`.

## Sizes

`mosaic build` of one small program in three forms: it adds a line to a list, or gets it with `http`, or from a socket.

| | Plain | `http` | Socket |
|---|---|---|---|
| `app.js` | 8,346 B | 12,640 B | 18,007 B |
| `app.js`, brotli 11 | 3,693 B | 5,500 B | 7,423 B |
| Linux, the program | 2,987,520 B | 3,024,464 B | 3,081,808 B |

So a page grows by 3.7 kB, or by 1.9 kB if it has tasks already. Cores guessed 0.7 kB. Pages without a socket are the same, byte for byte, as before. Native programs without one have 0.9 kB more code and constants: 0.5 kB in what all operations share, and 0.45 kB of texts that the linker doesn't remove. The file on Linux is 24 B longer.

## Decisions to look at

1. **`TestSocket` connects again at `accept`**, and not by the `TestClock`, as section 11 said. An instance made with `let server = TestSocket()` gets its services before the `with` of a `render`, so it never sees that clock. `accept` counts as "the network is back". The pauses of `Socket` do go by `TestClock` and `TestRandom`. Section 11 says so now.
2. `TestSocket` has `refuse(status)` too, for a server that refuses.
3. A server that refuses with 4xx gives `.closed(status, "")`, so `code` is a status of HTTP then.
4. The members that do the work are `private` in `service socket`, so `Socket` and `TestSocket` share them.
5. A component that contains `provide socket = Socket(…)` itself can't be tested with another socket from outside, as with every service. The guide shows it with a component for the inside.
6. Where nobody chooses what plays a service (`mosaic diff`, the playground), implementations that need no values come first now, and services that aren't used aren't asked for. Without this, `mosaic diff` stopped for every program, because `Socket` needs an address.
7. A type with the name `Socket` in a package for JavaScript or C gets another name from `mosaic bind`, such as `XSocket`, as for all names of the library.

## Open

- Running it on macOS and iOS. Android.
- Windows: after a message of 500 kB and many small ones, a program noticed only after about 5 s that the server was gone (error 12030). So the new connection came after 5.8 s, and not after 0.5 to 1 s. The test gives it 20 s now, and has to pass there once more.
- `wss://` is untested everywhere. On Linux, libcurl does it with the same settings as for `https://`.
- Natively, nothing says that the network is back, so the next try comes after the pause, at most 30 s.
- `mosaic_socket` loads libcurl itself, because `http` is being changed elsewhere. With a libcurl older than 7.84, starting both at the same moment from two threads isn't safe. One loader for both would be better.
- The address, memory and race sanitizers can't start on the computer that this was made on, and valgrind isn't there. CI should run them.
- A program that ends while a connection is still being opened leaves its thread inside of libcurl, while the exit handlers of the libraries that it uses run. `finish` only waits for connections that were open. Nothing has gone wrong with it so far, but drivers of graphics cards did in the same situation, see [card-lists.md](card-lists.md).

## Read again

The protocol, the session, what threads share, the connection of libcurl and the functions of `mosaic_rt` were read once more after merging: nothing to repair. The parts for Windows and Apple were not. Passed after the merge with `joined`: `mosaic_socket`, the library tests of `mosaic_interp`, both programs of `mosaic_cli` with a server, `layout` of `mosaic_rt`, and the cases `services` and `std_modules` of the checker. *Whole* on GitHub has the rest.
