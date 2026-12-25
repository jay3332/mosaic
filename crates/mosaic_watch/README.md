# mosaic_watch

The system tells when files change, so that nobody has to look at them again and again.

```rust
use mosaic_watch::{Heard, Listener, Place};

let mut listener = Listener::new();
listener.follow(vec![Place { path: "src".into(), counts: |path| path.extension().is_some_and(|e| e == "mos") }]);
// Now look at everything once: what happened before this line may never be told.
match listener.wait(None) {
    Heard::At(paths) => {}   // Look at these files, and at everything below those that are folders.
    Heard::Anywhere => {}    // Look at everything.
    Heard::Nothing => {}     // The time was over, or a `Waker` ended it.
}
```

What is told is only a reason to look. A message too much does no harm, and what somebody finds when he looks is the truth.

| | It is told by |
|---|---|
| Linux, Android | inotify, with a watch for each folder |
| macOS | FSEvents, with one stream for all places |
| Windows | `ReadDirectoryChangesW`, once for each folder that was named |
| others | nothing |

`Listener::hears_all` is `false` where not every change is told: on network disks, where the system allows fewer watches than there are folders,
and on systems that tell nothing. Then whoever listens has to look again and again as well.

Two things aren't told anywhere. A program can write to a file through memory after it has closed it. And a file can have a second name in a
folder that nobody follows (a hard link), and be written by that one: `mosaic_tools` finds those files on Unix, and goes on looking at them.

`MOSAIC_RANDOM=200 cargo test -p mosaic_watch random` does random things with files 200 times, and compares each time what is known from the
messages with what is there.
