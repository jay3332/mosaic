# Answers in parts on macOS and iOS

Status: ready
Updated: 2026-12-30 21:07 UTC
Paths: crates/mosaic_rt/src/services/http/{flow,apple}.rs, std/core/services.mos, docs/design/cores.md

From `local/six-together`. `mosaic_rt` ran on macOS for the first time since [http-parts.md](http-parts.md) (Try 52697827535), and five tests of `flow.rs` failed for two reasons.

## Small answers came late

Four tests sent a few bytes without a `Content-Type`. `NSURLSession` guesses the type of such an answer from its first 512 bytes, and tells nothing before, not even the status.

| | |
| --- | --- |
| Which answers | Those without a type, and with `text/plain`. JSON, `application/octet-stream`, `application/x-ndjson` and `text/event-stream` come at once, and so does `text/plain` with `X-Content-Type-Options: nosniff` |
| Where that is written | Not in Apple's documentation. In [a thread of its forum](https://developer.apple.com/forums/thread/64875), and measured by [others](https://swiftbydeya.com/swift-streaming-responses/) on macOS 26 and in [a change of nsh](https://github.com/longbridge/nsh/pull/8978) on macOS 14, which also names `nosniff` |
| Turning it off | Nothing public does it. [WebKit](https://github.com/WebKit/WebKit/blob/main/Source/WebKit/NetworkProcess/cocoa/NetworkDataTaskCocoa.mm) sets a private property, `_kCFURLConnectionPropertyShouldSniff`, on its requests. We don't, because the App Store refuses programs that use such things |

So the server has to say the type. `http.parts` and `http.lines`, [cores.md](../../design/cores.md#10-http), chapter 11 of the guide and the skill say so. A server that sends less than 512 bytes of `text/plain` and then pauses looks silent on these systems, and the request can end with `.timeout`. Before this, nothing said so.

The tests name a type now. `parts_come_before_the_end` tries each kind that the documentation recommends. `a_short_answer_without_a_type` only asks that all of it arrives in the end, so it holds on every system, whatever it holds back.

## Parts were larger than promised

`NSURLSession` gave 826,716 bytes at once, and at most 256 kB should wait. `Flow::part` cuts what it gets into pieces of at most that size, on all systems, and waits before each one until there is room. Each byte is copied once, as before. While it waits, the system can't hand over more, so the server waits, too. A new test, `more_at_once_than_there_is_room`, gives 768 kB at once and needs no server.

What the system has handed over stays in memory until the program has taken it. How much that is, it decides.

## How it was tested

[Run 52777046516](https://github.com/jay3332/mosaic/actions/runs/52777046516) ran `mosaic_rt` on macOS for `local/video` 27ff85cfd: all tests of `flow.rs` pass there, `a_short_answer_without_a_type`, `more_at_once_than_there_is_room` and `parts_come_before_the_end` among them. The files of `services/http` have not changed since. On Linux they pass in run 52804656702. On an iPhone itself nothing was tried.

## Questions

None.
