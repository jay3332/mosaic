# Sound for native programs

Status: working
Updated: 2026-12-24 22:41 UTC
Paths: `crates/mosaic_media`

On [the third machine](machine-3.md): a container with x86-64 Linux, without a sound card. `ffmpeg` 6.1 is there to make files and to compare with.

## Done

- **Decoders** for WAV, FLAC, MP3 and Ogg Vorbis, in safe Rust and without dependencies. Each is a feature of the crate.
- **A mixer** for up to 32 short sounds, and **a player** for long ones: queue, places, speed without another pitch, no gap between two tracks. The thread that paints only sends messages and reads numbers.
- **Outputs for Linux:** PulseAudio first (also where PipeWire takes its place), then PipeWire, then ALSA. The libraries are loaded when the first sound plays. Without any of them the time still runs, in silence. When a device goes, the next one is looked for.
- **An output into memory** for tests.

Still to do: CoreAudio, WASAPI, AAudio, media keys and lock screens, what each system decodes itself, the size.

## How it was tested

- WAV and FLAC are equal to `ffmpeg` to the last bit. MP3 differs by at most 5·10⁻⁶, also in 300 files with random settings. Vorbis differs by at most 4.8·10⁻⁷ in 13 files. In one file from `ffmpeg`'s own encoder, `ffmpeg`'s decoder differs from this one, and `libvorbis` agrees with this one within 6·10⁻⁵.
- 220,000 damaged files in release and 82,500 in debug: no panic, no hang.
- The player: 13 tests that compare what was heard with what should be, sample by sample.
- The outputs, with real servers in the container (PulseAudio 16 and PipeWire 1.0 with a device that only records, ALSA through its plugin for PulseAudio): a tone of 300 Hz was recorded while it paused and went on. No step in it was larger than the tone's own. PulseAudio was ended while it played and started again with another rate: the player went on after it.
- PipeWire was tried with a session manager whose part for Bluetooth was switched off, because the container has no `logind`.
