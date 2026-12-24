#!/usr/bin/env python3
"""Writes a speech-like test signal (48 kHz mono WAV) for Chrome's fake microphone.

Talk spurts of voiced "syllables" (a glottal pulse train with a moving pitch through three
vowel formants, about 4 syllables a second) separated by pauses, the way a person talks:
the Opus encoder sees real voice activity, DTX switches on in the pauses, and the
listener's jitter buffer sees talk-spurt starts. No speech synthesiser needed.

    python3 speech.py out.wav [seconds]
"""
import sys
import wave

import numpy as np

RATE = 48000


def formant_filter(x, freqs, bws):
    # Cascade of two-pole resonators.
    from scipy.signal import lfilter

    y = x
    for f, bw in zip(freqs, bws):
        r = np.exp(-np.pi * bw / RATE)
        th = 2 * np.pi * f / RATE
        a = [1, -2 * r * np.cos(th), r * r]
        b = [1 - r]
        y = lfilter(b, a, y)
    return y


VOWELS = [
    ((730, 1090, 2440), (80, 90, 120)),  # a
    ((270, 2290, 3010), (60, 90, 100)),  # i
    ((300, 870, 2240), (60, 80, 100)),  # u
    ((530, 1840, 2480), (70, 90, 110)),  # e
    ((570, 840, 2410), (70, 80, 110)),  # o
]


def syllable(rng, dur):
    n = int(dur * RATE)
    f0 = rng.uniform(100, 220)
    contour = f0 * (1 + 0.15 * np.sin(np.linspace(0, np.pi * rng.uniform(0.5, 1.5), n)))
    phase = np.cumsum(contour / RATE)
    pulses = (np.diff(np.floor(phase), prepend=0) > 0).astype(float)
    src = pulses + 0.02 * rng.standard_normal(n)
    fr, bw = VOWELS[rng.integers(len(VOWELS))]
    y = formant_filter(src, fr, bw)
    env = np.sin(np.linspace(0, np.pi, n)) ** 0.6
    # A short noisy consonant at the start.
    c = int(0.03 * RATE)
    y[:c] += 0.3 * rng.standard_normal(c) * np.linspace(1, 0, c)
    return y * env


def main():
    out = sys.argv[1] if len(sys.argv) > 1 else "speech.wav"
    secs = float(sys.argv[2]) if len(sys.argv) > 2 else 60
    rng = np.random.default_rng(7)
    parts = []
    total = 0
    while total < secs * RATE:
        # A talk spurt of 1–3 s, then a pause of 0.4–1.2 s.
        spurt = rng.uniform(1.0, 3.0)
        t = 0.0
        while t < spurt:
            d = rng.uniform(0.15, 0.3)
            parts.append(syllable(rng, d))
            gap = int(rng.uniform(0.01, 0.05) * RATE)
            parts.append(np.zeros(gap))
            t += d + gap / RATE
        pause = int(rng.uniform(0.4, 1.2) * RATE)
        parts.append(0.0005 * rng.standard_normal(pause))
        total = sum(len(p) for p in parts)
    sig = np.concatenate(parts)[: int(secs * RATE)]
    sig = sig / np.max(np.abs(sig)) * 0.5
    pcm = (sig * 32767).astype(np.int16)
    with wave.open(out, "wb") as w:
        w.setnchannels(1)
        w.setsampwidth(2)
        w.setframerate(RATE)
        w.writeframes(pcm.tobytes())
    print(out)


if __name__ == "__main__":
    main()
