#!/usr/bin/env python3
"""Makes the files in `tests/files`, with what ffmpeg decodes from them as fingerprints. Needs ffmpeg with LAME and libvorbis.

The sound has tones, clicks, noise and different sides, so that encoders use both long and short blocks."""

import array
import math
import os
import random
import subprocess
import wave

import random_mp3

FILES = os.path.join(os.path.dirname(os.path.abspath(__file__)), "../tests/files")
RATE = 22050
SOURCE = os.path.join(FILES, "source.wav")


def source():
    rng = random.Random(7)
    count = RATE * 4 // 10
    samples = array.array("h")
    for i in range(count):
        t = i / RATE
        tone = math.sin(2 * math.pi * 300 * t * (1 + t)) * 0.3
        since = i % (RATE // 8)
        noise = rng.gauss(0, 1) * math.exp(-since / 200) * 0.25
        other = math.sin(2 * math.pi * 2500 * t) * 0.1
        for value in (tone + noise + other, tone * 0.5 - other + noise * (1 if since > 150 else 0)):
            samples.append(round(max(-1, min(1, value)) * 32767))
    with wave.open(SOURCE, "wb") as file:
        file.setparams((2, 2, RATE, count, "NONE", ""))
        file.writeframes(samples.tobytes())


def ffmpeg(*arguments):
    return subprocess.run(["ffmpeg", "-v", "error", "-y", "-bitexact", *arguments], check=True, capture_output=True).stdout


def fingerprint(name):
    """One number for each channel of each 256 samples, to which every sample adds something else."""
    path = os.path.join(FILES, name)
    channels = 1 if "mono" in name else 2
    if name.startswith("random"):
        channels = 1 if open(path, "rb").read(4)[3] >> 6 == 3 else 2
    samples = array.array("f", ffmpeg("-i", path, "-f", "f32le", "-"))
    if name.endswith(".ogg"):
        # It leaves the silence that fills the last block, if the file is short.
        samples = samples[: RATE * 4 // 10 * channels]
    lines = [f"{channels} {len(samples) // channels}"]
    for start in range(0, len(samples), 256 * channels):
        sums = [0.0] * channels
        for i, sample in enumerate(samples[start : start + 256 * channels]):
            at = i // channels
            sums[i % channels] += sample * ((at * at * 7 + at * 3) % 17 - 8)
        lines.append(" ".join(f"{value:.4f}" for value in sums))
    with open(path + ".txt", "w") as file:
        file.write("\n".join(lines) + "\n")


os.makedirs(FILES, exist_ok=True)
source()
made = {
    "16.flac": ["-c:a", "flac", "-compression_level", "8"],
    "24-mono.flac": ["-c:a", "flac", "-ac", "1", "-sample_fmt", "s32", "-bits_per_raw_sample", "24", "-ar", "48000", "-t", "0.2"],
    "even.mp3": ["-b:a", "56k"],
    "uneven.mp3": ["-q:a", "3", "-ar", "44100"],
    "no-tag-mono.mp3": ["-q:a", "5", "-ac", "1", "-write_xing", "0", "-id3v2_version", "0"],
    "good.ogg": ["-c:a", "libvorbis", "-q:a", "5"],
    "small-mono.ogg": ["-c:a", "libvorbis", "-q:a", "0", "-ac", "1"],
}
for name, arguments in made.items():
    ffmpeg("-i", SOURCE, "-map_metadata", "-1", *arguments, os.path.join(FILES, name))
for name, seed in (("random-1.mp3", 6), ("random-2.mp3", 17), ("random-3.mp3", 26), ("random-4.mp3", 30)):
    random_mp3.write(seed, os.path.join(FILES, name), 10)
for name in [*made, "random-1.mp3", "random-2.mp3", "random-3.mp3", "random-4.mp3"]:
    fingerprint(name)
os.remove(SOURCE)
