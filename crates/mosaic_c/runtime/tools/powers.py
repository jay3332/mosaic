#!/usr/bin/env python3
"""Prints the table of powers of ten in src/num.c, and checks that every power made from it is close enough.

Schubfach needs, for every k from -292 to 324, a 126-bit number above 10^k (scaled) by at most one unit; with 128 bits that is a
distance above 0 and up to 4. src/num.c makes each power from a stored one and a power of five.
"""
STEP, LEAST, GREATEST = 27, -292, 324


def scaled(k):
    """10^k * 2^s as a fraction, with s chosen so that it has 128 bits before the point."""
    top, bottom = 10 ** max(k, 0), 10 ** max(-k, 0)
    s = 128 - (top.bit_length() - bottom.bit_length())
    while True:
        a, b = (top << s, bottom) if s >= 0 else (top, bottom << -s)
        whole = a // b
        if whole.bit_length() == 128:
            return a, b
        s += 1 if whole.bit_length() < 128 else -1


stored = []
for k in range(LEAST, GREATEST + 1, STEP):
    a, b = scaled(k)
    stored.append(-(-a // b))

worst = 0
for k in range(LEAST, GREATEST + 1):
    base, power = divmod(k - LEAST, STEP)
    value = stored[base] * 5**power
    value >>= value.bit_length() - 128
    if power:
        value += 1
    a, b = scaled(k)
    distance = value * b - a
    exact = a % b == 0 and power == 0
    assert distance > 0 or exact, k
    worst = max(worst, distance / b)
assert worst <= 4, worst

print(f"// {len(stored)} entries; the farthest power is {worst:.2f} units away")
for value in stored:
    print(f"    {{UINT64_C(0x{value >> 64:016X}), UINT64_C(0x{value & 2**64 - 1:016X})}},")
