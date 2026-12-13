import argparse
import pathlib

import numpy as np

FRAME = 256
HOP = FRAME // 2
BINS = FRAME // 2 + 1
SOURCES = 2
NOISE_RISE = 0.0005
NOISE_FALL = 0.02
NOISE_MARGIN = 3.0
SMOOTHING = 0.98
GAIN_FLOOR = 0.1
POWER_FLOOR = 1e-9
SILENCE_POWER = POWER_FLOOR * BINS

LENGTH = 2048
LEADING_SILENCE = 300
BURST = (640, 1100)
SECOND_SOURCE = (900, 1200)
TRAILING_SILENCE = 1536

DEFAULT_OUTPUT = pathlib.Path(__file__).resolve().parent.parent / "agent" / "tests" / "data" / "suppressor" / "golden.txt"


def golden_input():
    state = 12345
    values = []
    for index in range(LENGTH):
        state = (state * 1664525 + 1013904223) & 0xFFFFFFFF
        high = (state >> 16) & 0xFFFF
        value = (high - 65536 if high >= 32768 else high) / 32768.0 * 0.01
        if BURST[0] <= index < BURST[1]:
            value += 0.2 * ((index % 37) - 18) / 18.0
        if index < LEADING_SILENCE or index >= TRAILING_SILENCE:
            value = 0.0
        values.append(float(np.float32(value)))
    return np.array(values)


def source_at(index):
    return 1 if SECOND_SOURCE[0] <= index < SECOND_SOURCE[1] else 0


def suppress(x):
    window = np.sqrt(np.hanning(FRAME + 1)[:FRAME])
    noise = [np.zeros(BINS) for _ in range(SOURCES)]
    started = [False] * SOURCES
    gain = np.ones(BINS)
    overlap = np.zeros(HOP)
    blocks = []
    for start in range(0, len(x) - FRAME + 1, HOP):
        source = source_at(start + FRAME - 1)
        frame = x[start:start + FRAME]
        spectrum = np.fft.rfft(frame * window)
        power = np.abs(spectrum) ** 2
        silent = power.sum() < SILENCE_POWER
        seeding = not started[source]
        if not (silent and seeding):
            if seeding:
                noise[source] = np.maximum(power, POWER_FLOOR)
            elif not silent:
                rate = np.where(power < NOISE_MARGIN * noise[source], NOISE_FALL, NOISE_RISE)
                noise[source] = np.maximum(noise[source] + rate * (power - noise[source]), POWER_FLOOR)
            ratio = power / noise[source]
            prior = SMOOTHING * gain ** 2 * ratio + (1 - SMOOTHING) * np.maximum(ratio - 1, 0)
            gain = np.maximum(prior / (1 + prior), GAIN_FLOOR)
            spectrum = spectrum * gain
            started[source] = True
        restored = np.fft.irfft(spectrum, FRAME) * window
        block = overlap + restored[:HOP]
        overlap = restored[HOP:]
        if start == 0:
            block = block + (1 - window[:HOP] ** 2) * frame[:HOP]
        blocks.append(block)
    return np.concatenate(blocks)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("output", nargs="?", type=pathlib.Path, default=DEFAULT_OUTPUT)
    arguments = parser.parse_args()
    output = suppress(golden_input())
    arguments.output.parent.mkdir(parents=True, exist_ok=True)
    arguments.output.write_text("".join(f"{value:.9e}\n" for value in output))
    print(f"{len(output)} samples written to {arguments.output}")


if __name__ == "__main__":
    main()
