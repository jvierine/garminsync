"""Build compact original sound effects once. The browser sequences AAC packets."""

import math
import random
import subprocess
from array import array
from pathlib import Path

bank = bytearray()
for cue in range(9):
    rng = random.Random(cue)
    samples = array("h")
    for j in range(16000):
        t = j / 48000
        length = 0.06 if cue == 1 else 0.31 if cue >= 7 else 0.16
        hz = 300 + cue * 85
        phase = t * (hz + 1400 * t)
        signal = 4 * abs(phase % 1 - 0.5) - 1
        if cue == 0:
            signal = 0
        if cue == 1:
            signal = rng.uniform(-0.22, 0.22)
        if cue >= 7:
            signal += 0.5 * math.sin(6.283 * t * (1900 - 1300 * t))
        samples.append(
            int(10500 * signal * min(1, t * 500) * max(0, 1 - t / length) ** 2)
        )
    data = subprocess.check_output(
        [
            "ffmpeg",
            "-loglevel",
            "error",
            "-f",
            "s16le",
            "-ar",
            "48000",
            "-ac",
            "1",
            "-i",
            "pipe:0",
            "-c:a",
            "aac",
            "-b:a",
            "96k",
            "-f",
            "adts",
            "pipe:1",
        ],
        input=samples.tobytes(),
    )
    bank.append(cue)
    while data:
        n = int.from_bytes(data[3:6], "big") >> 5 & 8191
        bank.extend((n - 7).to_bytes(2, "little"))
        bank.extend(data[7:n])
        data = data[n:]
    bank.extend(b"\0\0")
Path(__file__).resolve().parents[1].joinpath("assets/effects.bin").write_bytes(bank)
