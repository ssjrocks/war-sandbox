#!/usr/bin/env python3
# SPDX-License-Identifier: AGPL-3.0-or-later
"""Synthesises the battle sounds (CC0, our own work) into game/assets/sounds/ as 16-bit mono WAVs.

Stand-ins until recorded sounds: shaped noise and tones, no samples from anywhere else. Fixed seed,
so the files only change when this script does.

    tools/mapforge/.venv/bin/python -I tools/make_sounds.py
"""
import wave
from pathlib import Path

import numpy as np

RATE = 44100
OUT = Path(__file__).resolve().parent.parent / "game" / "assets" / "sounds"
rng = np.random.default_rng(1945)


def t_axis(seconds: float) -> np.ndarray:
    return np.arange(int(seconds * RATE)) / RATE


def _one_pole(x: np.ndarray, hz: float) -> np.ndarray:
    a = np.exp(-2.0 * np.pi * hz / RATE)
    y = np.empty_like(x)
    acc = 0.0
    for i, v in enumerate(x):
        acc = (1.0 - a) * v + a * acc
        y[i] = acc
    return y


def lowpass(x: np.ndarray, hz: float, poles: int = 4) -> np.ndarray:
    """Cascaded one-pole low-pass, 6 dB/octave per pole."""
    for _ in range(poles):
        x = _one_pole(x, hz)
    return x


def highpass(x: np.ndarray, hz: float) -> np.ndarray:
    return x - _one_pole(x, hz)


def env(t: np.ndarray, attack: float, decay: float) -> np.ndarray:
    return np.minimum(t / max(attack, 1e-6), 1.0) * np.exp(-t / decay)


def noise(n: int) -> np.ndarray:
    return rng.standard_normal(n)


def save(name: str, x: np.ndarray, peak_db: float = -1.0) -> None:
    x = x / np.max(np.abs(x)) * 10 ** (peak_db / 20.0)
    fade = min(len(x), int(0.02 * RATE))
    x[-fade:] *= np.linspace(1.0, 0.0, fade)
    OUT.mkdir(parents=True, exist_ok=True)
    with wave.open(str(OUT / name), "wb") as w:
        w.setnchannels(1)
        w.setsampwidth(2)
        w.setframerate(RATE)
        w.writeframes((x * 32767).astype("<i2").tobytes())
    print(f"{name}: {len(x) / RATE:.2f} s")


def gunshot(seconds: float, crack_ms: float, body_hz: float, body_decay: float, tail: float) -> np.ndarray:
    t = t_axis(seconds)
    n = noise(len(t))
    crack = lowpass(highpass(n, 1500.0), 7000.0, 2) * env(t, 0.0002, crack_ms / 1000.0) * 2.5
    body = lowpass(n, body_hz * 8) * env(t, 0.0008, body_decay) * 3.0
    thump = np.sin(2 * np.pi * body_hz * t) * env(t, 0.001, body_decay * 0.8) * 0.8
    echo = lowpass(noise(len(t)), 900.0) * env(t, 0.03, tail) * 0.5
    return crack + body + thump + echo


def main() -> None:
    save("rifle_shot.wav", gunshot(0.9, 4.0, 140.0, 0.05, 0.3))
    save("mg_shot.wav", gunshot(0.9, 5.0, 110.0, 0.07, 0.32))
    t = t_axis(3.5)
    boom = (np.sin(2 * np.pi * 42 * t) * env(t, 0.002, 0.3)
            + lowpass(noise(len(t)), 260.0) * env(t, 0.002, 0.7) * 6.0
            + lowpass(highpass(noise(len(t)), 1000.0), 5000.0, 2) * env(t, 0.0002, 0.006) * 0.8
            + lowpass(noise(len(t)), 400.0) * env(t, 0.15, 1.1) * 3.0)
    save("tank_gun.wav", boom)
    t = t_axis(1.0)
    partials = [(830, 0.22), (1310, 0.18), (2170, 0.12), (3390, 0.08), (520, 0.3)]
    ring = sum(np.sin(2 * np.pi * f * t + rng.uniform(0, 6.28)) * env(t, 0.0005, d) for f, d in partials)
    clang = ring + lowpass(highpass(noise(len(t)), 2000.0), 8000.0, 2) * env(t, 0.0002, 0.01) * 1.0
    save("armour_hit.wav", clang)
    t = t_axis(4.0)
    blast = (lowpass(noise(len(t)), 180.0) * env(t, 0.004, 1.3) * 8.0
             + np.sin(2 * np.pi * 31 * t) * env(t, 0.003, 0.5)
             + lowpass(noise(len(t)), 1200.0) * env(t, 0.001, 0.25) * 1.5
             + lowpass(noise(len(t)), 90.0) * env(t, 0.3, 1.6) * 8.0)
    save("vehicle_explosion.wav", blast)


if __name__ == "__main__":
    main()
