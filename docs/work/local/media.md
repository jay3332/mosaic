# Sound for native programs

Status: working
Updated: 2026-12-24 21:49 UTC
Paths: `crates/mosaic_media`

On [the third machine](machine-3.md): a container with x86-64 Linux, without a sound card. `ffmpeg` 6.1 is there to make files and to compare with.

## Done

Nothing yet. The order: decoders (WAV, FLAC, MP3, Vorbis) with tests against `ffmpeg`, then the mixer and the player with output into memory, then PipeWire, PulseAudio and ALSA with servers that run here, then what can only be written here: CoreAudio, WASAPI, AAudio, media keys, and what each system decodes itself.
