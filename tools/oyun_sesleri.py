#!/usr/bin/env python3
"""Magnup oyun sesleri (karar 0044): hepsi burada sentezlenir, kayıt ya da lisans yok.

    python3 tools/oyun_sesleri.py   ->  app/assets/sounds/game_*.wav
"""
import os
import wave

import numpy as np

SR = 44100
OUT = os.path.join(os.path.dirname(__file__), "..", "app", "assets", "sounds")
rng = np.random.default_rng(7)


def t(sec):
    return np.arange(int(SR * sec)) / SR


def env(n, attack=0.002, decay=0.05):
    x = np.arange(n) / SR
    a = np.clip(x / attack, 0, 1)
    return a * np.exp(-x / decay)


def lowpass(x, cutoff):
    # One-pole low-pass, run twice.
    a = np.exp(-2 * np.pi * cutoff / SR)
    for _ in range(2):
        y = np.empty_like(x)
        acc = 0.0
        for i, v in enumerate(x):
            acc = (1 - a) * v + a * acc
            y[i] = acc
        x = y
    return x


def highpass(x, cutoff):
    return x - lowpass(x, cutoff)


def knock(freqs, decay=0.04, noise=0.35, dur=0.12, noise_cut=3000):
    """A struck object: decaying resonances plus a short noise burst."""
    n = int(SR * dur)
    x = np.zeros(n)
    tt = np.arange(n) / SR
    for i, f in enumerate(freqs):
        x += np.sin(2 * np.pi * f * tt + rng.uniform(0, 6)) * np.exp(-tt / (decay / (1 + i * 0.6))) / (1 + i)
    burst = lowpass(rng.standard_normal(n), noise_cut) * env(n, 0.0005, 0.006) * noise * 4
    return x + burst


def place(x, at, y):
    i = int(at * SR)
    end = min(len(x), i + len(y))
    x[i:end] += y[: end - i]


def bell(f, dur=0.8, decay=0.35):
    tt = t(dur)
    x = np.zeros_like(tt)
    for k, a in [(1, 1.0), (2.0, 0.45), (2.76, 0.25), (5.4, 0.08)]:
        x += a * np.sin(2 * np.pi * f * k * tt) * np.exp(-tt / (decay / k ** 0.5))
    return x * np.clip(tt / 0.004, 0, 1)


def save(name, x, gain=0.8):
    x = x / (np.max(np.abs(x)) + 1e-9) * gain
    # Fade the tail, no clicks.
    fade = min(len(x), int(0.01 * SR))
    x[-fade:] *= np.linspace(1, 0, fade)
    data = (x * 32767).astype("<i2")
    with wave.open(os.path.join(OUT, f"{name}.wav"), "wb") as w:
        w.setnchannels(1)
        w.setsampwidth(2)
        w.setframerate(SR)
        w.writeframes(data.tobytes())
    print(name, f"{len(x) / SR:.2f}s")


def main():
    os.makedirs(OUT, exist_ok=True)
    # Tavla pulu: dolu ahşap tık.
    save("game_place", knock([620, 1480, 2900], decay=0.03, noise=0.5, dur=0.12))
    # Zar: kapta çalkalanıp tahtaya yuvarlanır.
    x = np.zeros(int(SR * 0.7))
    at = 0.0
    for i in range(11):
        gap = 0.018 + 0.05 * (i / 10) ** 1.5 + rng.uniform(0, 0.012)
        at += gap
        f = rng.uniform(1800, 3200)
        place(x, at, knock([f, f * 1.7], decay=0.012, noise=0.6, dur=0.05, noise_cut=6000) * (1.0 - i * 0.05))
    place(x, 0.42, knock([380, 900], decay=0.05, noise=0.3, dur=0.12) * 0.8)
    place(x, 0.52, knock([420, 980], decay=0.04, noise=0.3, dur=0.1) * 0.5)
    save("game_dice", x)
    # Okey taşı: fildişi şak.
    save("game_tile", knock([2300, 3700, 5200], decay=0.018, noise=0.4, dur=0.08, noise_cut=7000))
    # Taş çekme: çuhada kayma + hafif şak.
    n = int(SR * 0.22)
    slide = lowpass(rng.standard_normal(n), 1500) * np.sin(np.linspace(0, np.pi, n)) * 0.25
    place(slide, 0.15, knock([2100, 3400], decay=0.015, noise=0.3, dur=0.06) * 0.7)
    save("game_draw", slide, 0.6)
    # Satranç hamlesi: tahtaya konan ağır taş.
    save("game_move", knock([310, 820, 1650], decay=0.05, noise=0.55, dur=0.14, noise_cut=2500))
    # Taş alma: iki vuruş.
    x = np.zeros(int(SR * 0.22))
    place(x, 0.0, knock([520, 1300], decay=0.03, noise=0.6, dur=0.1))
    place(x, 0.07, knock([300, 780, 1600], decay=0.05, noise=0.6, dur=0.14))
    save("game_capture", x)
    # Şah: vuruş + ince uyarı.
    x = np.zeros(int(SR * 0.45))
    place(x, 0.0, knock([310, 820], decay=0.05, noise=0.5, dur=0.14))
    place(x, 0.06, bell(1568, 0.38, 0.12) * 0.35)
    save("game_check", x)
    # Saat tikliyor (son saniyeler).
    save("game_tick", knock([3200, 5100], decay=0.006, noise=0.2, dur=0.04, noise_cut=8000), 0.45)
    # Sıra sende: yumuşak çan.
    x = np.zeros(int(SR * 0.75))
    place(x, 0.0, bell(880, 0.7, 0.28))
    place(x, 0.09, bell(1318.5, 0.6, 0.22) * 0.5)
    save("game_turn", x, 0.5)
    # Kazandın: çan arpeji.
    x = np.zeros(int(SR * 1.6))
    for i, f in enumerate([523.25, 659.25, 783.99, 1046.5]):
        place(x, i * 0.11, bell(f, 1.2, 0.45) * (0.8 + i * 0.1))
    place(x, 0.44, bell(1318.5, 1.1, 0.5) * 0.5)
    save("game_win", x, 0.75)
    # Kaybettin: alçak iki nota.
    x = np.zeros(int(SR * 1.0))
    place(x, 0.0, bell(392.0, 0.6, 0.3))
    place(x, 0.22, bell(311.1, 0.75, 0.38))
    save("game_lose", lowpass(x, 2500), 0.6)
    # Sohbet ve tepki: küçük pıt.
    tt = t(0.09)
    pop = np.sin(2 * np.pi * (600 + 900 * np.exp(-tt / 0.02)) * tt) * env(len(tt), 0.001, 0.03)
    save("game_chat", pop, 0.45)
    tt = t(0.14)
    bub = np.sin(2 * np.pi * (300 + 1200 * (1 - np.exp(-tt / 0.03))) * tt) * env(len(tt), 0.002, 0.05)
    save("game_react", bub, 0.5)
    # Başlangıç: iki çan.
    x = np.zeros(int(SR * 0.9))
    place(x, 0.0, bell(659.25, 0.7, 0.3))
    place(x, 0.12, bell(987.77, 0.7, 0.3))
    save("game_start", x, 0.55)
    # Kâğıt oyunları (karar 0048). Kart çuhaya konur: kısa kâğıt fiskesi + yumuşak tık.
    n = int(SR * 0.09)
    flick = highpass(rng.standard_normal(n), 1800) * env(n, 0.001, 0.012) * 0.8
    place(flick, 0.004, knock([900, 2100], decay=0.012, noise=0.5, dur=0.05, noise_cut=5000) * 0.5)
    save("game_card", flick, 0.55)
    # Dağıtma: art arda hafif fiskeler.
    x = np.zeros(int(SR * 0.5))
    for i in range(7):
        m = int(SR * 0.05)
        f = highpass(rng.standard_normal(m), 2200) * env(m, 0.001, 0.009) * (0.9 - i * 0.07)
        place(x, i * 0.06 + rng.uniform(0, 0.008), f)
    save("game_deal", x, 0.5)
    # Toplama: kartlar çuhada kayar.
    n = int(SR * 0.28)
    swish = lowpass(rng.standard_normal(n), 2600) * np.sin(np.linspace(0, np.pi, n)) ** 2 * 0.35
    save("game_sweep", swish, 0.5)


if __name__ == "__main__":
    main()
