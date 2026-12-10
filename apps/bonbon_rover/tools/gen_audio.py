#!/usr/bin/env python3
"""Synthesise Bonbon Rover's sound effects (procedural, CC0 — ours).

Run: python3 -I apps/bonbon_rover/tools/gen_audio.py apps/bonbon_rover/assets/audio
Writes 16-bit mono WAV files at 22050 Hz. Deterministic (fixed noise seed).
"""
import math
import random
import struct
import sys
import wave
from pathlib import Path

RATE = 22050
rng = random.Random(7)


def env(t, dur, attack=0.005, release=0.08):
    a = min(1.0, t / attack) if attack > 0 else 1.0
    r = min(1.0, max(0.0, (dur - t) / release)) if release > 0 else 1.0
    return a * r


def tone(freq, dur, vol=0.5, shape="sine", attack=0.005, release=0.08, slide=0.0):
    out = []
    phase = 0.0
    for i in range(int(dur * RATE)):
        t = i / RATE
        f = freq * (1.0 + slide * t / dur)
        phase += 2 * math.pi * f / RATE
        if shape == "sine":
            s = math.sin(phase)
        elif shape == "tri":
            s = 2 / math.pi * math.asin(math.sin(phase))
        else:  # soft square
            s = math.tanh(3 * math.sin(phase)) * 0.8
        # A little second harmonic for a bell-ish tone.
        s = 0.85 * s + 0.15 * math.sin(2 * phase)
        out.append(s * vol * env(t, dur, attack, release))
    return out


def noise(dur, vol=0.5, lowpass=0.1, attack=0.002, release=0.2, sweep=0.0):
    out, y = [], 0.0
    for i in range(int(dur * RATE)):
        t = i / RATE
        a = min(1.0, lowpass * (1.0 + sweep * t / dur))
        y += a * (rng.uniform(-1, 1) - y)
        out.append(y * vol * env(t, dur, attack, release) * 3.0)
    return out


def seq(*parts, gap=0.0):
    out = []
    for p in parts:
        out += p + [0.0] * int(gap * RATE)
    return out


def mix(*tracks):
    n = max(len(t) for t in tracks)
    return [sum(t[i] for t in tracks if i < len(t)) for i in range(n)]


def write(path, samples):
    peak = max(1e-6, max(abs(s) for s in samples))
    gain = min(1.0, 0.89 / peak)
    with wave.open(str(path), "wb") as w:
        w.setnchannels(1)
        w.setsampwidth(2)
        w.setframerate(RATE)
        w.writeframes(b"".join(struct.pack("<h", int(max(-1, min(1, s * gain)) * 32767)) for s in samples))


def main(out_dir):
    out = Path(out_dir)
    out.mkdir(parents=True, exist_ok=True)
    sounds = {
        "pickup.wav": seq(tone(988, 0.07, 0.5, "tri"), tone(1319, 0.16, 0.5, "tri", release=0.12)),
        "golden.wav": seq(*[tone(f, 0.08, 0.45, "tri") for f in (784, 988, 1175, 1568)], tone(1976, 0.3, 0.4, "tri", release=0.25)),
        "bump.wav": mix(tone(110, 0.22, 0.7, "sine", release=0.18, slide=-0.5), noise(0.18, 0.35, 0.08, release=0.15)),
        "drop.wav": seq(tone(660, 0.08, 0.4, "tri"), tone(440, 0.18, 0.4, "tri", release=0.14, slide=-0.2)),
        "boost.wav": noise(0.45, 0.5, 0.05, attack=0.03, release=0.3, sweep=4.0),
        "beep.wav": tone(660, 0.16, 0.5, "square", release=0.06),
        "go.wav": tone(990, 0.45, 0.5, "square", release=0.25),
        "round_end.wav": seq(tone(784, 0.16, 0.45, "tri"), tone(659, 0.16, 0.45, "tri"), tone(523, 0.5, 0.45, "tri", release=0.35)),
        "select.wav": tone(1200, 0.05, 0.35, "sine", release=0.04),
    }
    for name, samples in sounds.items():
        write(out / name, samples)
        print(f"{name}: {len(samples) / RATE:.2f} s")


if __name__ == "__main__":
    main(sys.argv[1] if len(sys.argv) > 1 else "assets/audio")
