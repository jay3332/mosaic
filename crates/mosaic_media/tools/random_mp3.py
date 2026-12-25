#!/usr/bin/env python3
"""Writes MP3 files with random contents that use everything the format has, also what encoders never write: mixed blocks, all
tables, and tones that are only a place between left and right. Compare what two decoders make of them.

    random_mp3.py <seed> <output> [<frames>]
"""

import os
import random
import re
import sys

TABLES = os.path.join(os.path.dirname(__file__), "../src/decode/mp3/tables.rs")


def tables():
    text = open(TABLES).read()

    def numbers(name):
        body = text.split(f"const {name}: ")[1].split("= [", 1)[1].split("];")[0]
        return body

    flat = lambda name: [int(x) for x in re.findall(r"-?\d+", numbers(name))]
    rows = lambda name: [
        [int(x) for x in re.findall(r"\d+", row)] for row in re.findall(r"\[([^\[\]]*)\]", numbers(name))
    ]
    return {n: flat(n) for n in ("PAIRS", "PAIR_TABLES", "MORE_BITS", "FOURS_A", "FOURS_B")} | {
        n: rows(n) for n in ("LONG", "SHORT", "MIXED")
    }


T = tables()


def pair_codes(table):
    """The bits of each pair of numbers."""
    codes = T["PAIRS"][T["PAIR_TABLES"][table] :]
    found = {}

    def walk(prefix, offset, size):
        for index in range(1 << size):
            code = codes[offset + index]
            bits = prefix + format(index, f"0{size}b")
            if code < 0:
                walk(bits, -(code >> 3), code & 7)
            else:
                found[code & 15, code >> 4 & 15] = bits[: len(prefix) + (code >> 8)]

    walk("", 0, 5)
    return found


def four_codes(name):
    codes, found = T[name], {}
    for index in range(16):
        code = codes[index]
        first = format(index, "04b")
        if code & 8:
            found[code >> 4] = first[: code & 7]
        else:
            size = code & 3
            for more in range(1 << size):
                code2 = codes[(code >> 3) + more]
                found[code2 >> 4] = (first + format(more, f"0{size}b"))[: code2 & 7]
    return found


PAIRS = {t: pair_codes(t) for t in range(32) if t not in (0, 4, 14)}
FOURS = [four_codes("FOURS_A"), four_codes("FOURS_B")]
FIRST_SIZES = [(0, 0), (0, 1), (0, 2), (0, 3), (3, 0), (1, 1), (1, 2), (1, 3), (2, 1), (2, 2), (2, 3), (3, 1), (3, 2), (3, 3), (4, 2), (4, 3)]
COUNTS = [
    [[6, 5, 5, 5], [6, 5, 5, 5], [6, 5, 7, 3], [11, 10, 0, 0], [7, 7, 7, 0], [6, 6, 6, 3], [8, 8, 5, 0]],
    [[8, 9, 6, 12], [6, 9, 9, 9], [6, 9, 12, 6], [15, 18, 0, 0], [6, 15, 12, 0], [6, 12, 9, 6], [6, 18, 9, 0]],
    [[9, 9, 6, 12], [9, 9, 9, 9], [9, 9, 12, 6], [18, 18, 0, 0], [12, 12, 12, 0], [12, 9, 9, 6], [15, 12, 9, 0]],
]


def field(value, size):
    return format(value, f"0{size}b") if size else ""


def part(rng, first, bands, block, mixed, is_right, places, same_allowed, lines_end):
    """The description of one channel of half a frame, and its bits. `lines_end` is the first line that has to be zero."""
    kind = 0 if block != 2 else 1 if mixed else 2
    widths = [T["LONG"], T["MIXED"], T["SHORT"]][kind][bands]
    if first:
        sizes = rng.randrange(16)
        low, high = FIRST_SIZES[sizes]
        counts, bits = COUNTS[kind][0], [low, low, high, high]
    else:
        has_places = places and is_right
        sizes = rng.randrange(512)
        rest, row = sizes >> has_places, 4 if has_places else 1
        mods = [None, [5, 5, 4, 4], [5, 5, 4, 1], [4, 3, 1, 1], [5, 6, 6, 1], [4, 4, 4, 1], [4, 3, 1, 1]]
        while True:
            a, b, c, d = mods[row]
            if rest < a * b * c * d:
                break
            rest -= a * b * c * d
            row += 1
        counts, bits = COUNTS[kind][row], [rest // (b * c * d) % a, rest // (c * d) % b, rest // d % c, rest % d]
    same = rng.randrange(16) if same_allowed else 0
    main = ""
    for index, (count, size) in enumerate(zip(counts, bits)):
        if same >> (3 - index) & 1 == 0:
            # The largest number is no place in MPEG 2, but not every decoder knows that, or more than 16 of them.
            values = min(15, (1 << size) - 1) if size and not first and places and is_right else 1 << size
            main += "".join(field(rng.randrange(values), size) for _ in range(count))

    pairs = rng.randrange(0, min(200, lines_end // 2) + 1)
    if block:
        ranges = [8 if kind == 2 else 5 if kind == 1 and not first else 7, 999, 999]
    else:
        ranges = [rng.randrange(16), rng.randrange(8), 999]
    chosen = [rng.choice([0, *PAIRS]) for _ in range(3)]
    at, band = 0, 0
    for table, count in zip(chosen, ranges):
        for _ in range(count + 1):
            if at >= pairs * 2:
                break
            end = min(at + widths[band], pairs * 2)
            band += 1
            while at < end:
                if table:
                    more = T["MORE_BITS"][table]
                    biggest = max(a for a, _ in PAIRS[table])
                    strong = rng.random() < 0.02
                    pick = lambda: rng.randrange(biggest + 1) if strong else min(biggest, int(rng.expovariate(1.2)))
                    values = [pick(), pick()]
                    main += PAIRS[table][tuple(values)]
                    for value in values:
                        if value == 15 and more:
                            main += field(rng.randrange(1 << min(more, 6)), more)
                        if value:
                            main += rng.choice("01")
                at += 2
    second = rng.randrange(2)
    for _ in range(rng.randrange(0, max(1, (lines_end - at) // 4 + 1))):
        value = rng.randrange(16) & rng.randrange(16)
        main += FOURS[second][value] + "".join(rng.choice("01") for i in range(4) if value & 8 >> i)

    side = field(len(main), 12) + field(pairs, 9) + field(rng.randrange(150, 185), 8) + field(sizes, 4 if first else 9)
    if block:
        side += "1" + field(block, 2) + field(mixed, 1) + field(chosen[0], 5) + field(chosen[1], 5)
        side += "".join(field(rng.randrange(8), 3) for _ in range(3))
    else:
        side += "0" + "".join(field(t, 5) for t in chosen) + field(ranges[0], 4) + field(ranges[1], 3)
    if first:
        side += rng.choice("01")
    side += rng.choice("01") + field(second, 1)
    return side, main, same


def write(seed, path, count=40):
    rng = random.Random(seed)
    version = rng.choice([3, 3, 2, 0])
    rate = rng.randrange(3)
    first = version == 3
    mode = rng.choice([0, 1, 1, 1, 3])
    channels = 1 if mode == 3 else 2
    bands = {0: [0, 0, 1], 2: [2, 3, 4], 3: [5, 6, 7]}[version][rate]
    hertz = [44100, 48000, 32000][rate] // {0: 4, 2: 2, 3: 1}[version]
    check = rng.randrange(2)
    speed = 14 if first else rng.choice([12, 14])
    kilobits = {14: 320 if first else 160, 12: 128}[speed]
    sides = 4 + 2 * check + ((17 if channels == 1 else 32) if first else (9 if channels == 1 else 17))
    # The last block of each channel, and whether it was mixed. That can't change between the one before short blocks and the one
    # after them.
    states = [(0, 0), (0, 0)]
    frames, main, area = [], b"", 0
    for _ in range(count):
        extension = rng.randrange(4) if mode == 1 else 0
        padding = rng.randrange(2)
        length = (144000 if first else 72000) * kilobits // hertz + padding
        room = length - sides
        halves = 2 if first else 1
        while True:
            old = list(states)
            side, bits, sames, blocks = "", "", [0, 0], []
            for half in range(halves):
                both = states[0] == states[1] and rng.random() < 0.7
                for channel in range(channels):
                    if channel and both and extension:
                        blocks.append(blocks[-1])
                    else:
                        # Long, before short, short, after short.
                        last, mixed = states[channel]
                        block = {0: rng.choice([0, 0, 1]), 1: 2, 2: rng.choice([2, 3]), 3: rng.choice([0, 1])}[last]
                        if block < 2:
                            # Nobody knows what these are for 8000 Hz.
                            mixed = int(block == 1 and hertz > 8000 and rng.random() < 0.4)
                        blocks.append((block, mixed))
                    block, mixed = blocks[-1]
                    states[channel] = block, mixed
                    allowed = first and half and block != 2 and blocks[channel][0] != 2
                    # Decoders disagree on the highest band if only the one before it has tones on the right.
                    end = rng.choice([100, 200, 300]) if channel and extension & 1 else 576
                    s, b, same = part(rng, first, bands, block, mixed, channel == 1, extension & 1, allowed, end)
                    side, bits = side + s, bits + b
                    if half:
                        sames[channel] = same
            if len(main) < area - (511 if first else 255):
                main += bytes(area - (511 if first else 255) - len(main))
            if len(main) + (len(bits) + 7) // 8 <= area + room:
                break
            states = old
        before = area - len(main)
        bits += "0" * (-len(bits) % 8)
        main += int("1" + bits, 2).to_bytes(len(bits) // 8 + 1, "big")[1:]
        # A gap of nothing now and then, but never so much that what follows begins after its own frame.
        area += room
        if first:
            head = field(before, 9) + "0" * (5 if channels == 1 else 3) + "".join(field(s, 4) for s in sames[:channels])
        else:
            head = field(before, 8) + "0" * channels
        side = head + side
        assert len(side) == (sides - 4 - 2 * check) * 8, (len(side), sides)
        side = int("1" + side, 2).to_bytes(len(side) // 8 + 1, "big")[1:]
        header = bytes([0xFF, 0xE2 | version << 3 | (1 - check), speed << 4 | rate << 2 | padding << 1, mode << 6 | extension << 4])
        if check:
            crc = 0xFFFF
            for byte in header[2:] + side:
                for bit in range(8):
                    high = (crc >> 15 ^ byte >> (7 - bit)) & 1
                    crc = (crc << 1 ^ (0x8005 if high else 0)) & 0xFFFF
            header += crc.to_bytes(2, "big")
        frames.append((header + side, room))
    main += bytes(area - len(main))
    with open(path, "wb") as out:
        at = 0
        for head, room in frames:
            out.write(head + main[at : at + room])
            at += room


if __name__ == "__main__":
    write(int(sys.argv[1]), sys.argv[2], *map(int, sys.argv[3:4]))
