import argparse
import pathlib

import numpy as np

FRAME = 256
HOP = FRAME // 2
BINS = FRAME // 2 + 1
SOURCES = 2
PLAIN = 0
WARM_UP = 16
SNAPSHOT_EVERY = 8
NOISE_RISE = 0.0005
NOISE_FALL = 0.02
NOISE_MARGIN = 3.0
SMOOTHING = 0.98
GAIN_FLOOR = 0.1
POWER_FLOOR = 1e-9
SILENCE_POWER = POWER_FLOOR * BINS

LENGTH = 10240
LEADING_SILENCE = 300
TRAILING_SILENCE = 9800
BURSTS = [(2900, 3300, 37), (5800, 6300, 37)]
MUSIC = (8500, 9400, 53)
SECOND_SOURCE = (3600, 6400)
PLAYBACK = (8600, 9600)

DEFAULT_OUTPUT = pathlib.Path(__file__).resolve().parent.parent / "agent" / "tests" / "data" / "suppressor" / "golden.txt"


def golden_input():
    state = 12345
    values = []
    for index in range(LENGTH):
        state = (state * 1664525 + 1013904223) & 0xFFFFFFFF
        high = (state >> 16) & 0xFFFF
        value = (high - 65536 if high >= 32768 else high) / 32768.0 * 0.01
        for begin, end, period in BURSTS:
            if begin <= index < end:
                value += 0.2 * ((index % period) - period // 2) / (period // 2)
        if MUSIC[0] <= index < MUSIC[1]:
            value += 0.3 * ((index % MUSIC[2]) - MUSIC[2] // 2) / (MUSIC[2] // 2)
        if index < LEADING_SILENCE or index >= TRAILING_SILENCE:
            value = 0.0
        values.append(float(np.float32(value)))
    return np.array(values)


def source_at(index):
    return 1 if SECOND_SOURCE[0] <= index < SECOND_SOURCE[1] else 0


def playing_at(index):
    return PLAYBACK[0] <= index < PLAYBACK[1]


def suppress(x):
    window = np.sqrt(np.hanning(FRAME + 1)[:FRAME])
    noise = [np.zeros(BINS) for _ in range(SOURCES)]
    learned = [0] * SOURCES
    newer = (np.zeros(BINS), 0)
    older = (np.zeros(BINS), 0)
    since_snapshot = 0
    was_playing = False
    gain = np.ones(BINS)
    overlap = np.zeros(HOP)
    blocks = []
    for start in range(0, len(x) - FRAME + 1, HOP):
        source = source_at(start + FRAME - 1)
        frame = x[start:start + FRAME]
        spectrum = np.fft.rfft(frame * window)
        power = np.abs(spectrum) ** 2
        playing = playing_at(start + FRAME - 1)
        if playing and not was_playing:
            noise[PLAIN] = older[0].copy()
            learned[PLAIN] = older[1]
            newer = (older[0].copy(), older[1])
            since_snapshot = 0
        was_playing = playing
        silent = power.sum() < SILENCE_POWER
        pure = all(source_at(index) == source for index in range(start, start + FRAME))
        learning = not silent and pure and not (playing and source == PLAIN)
        if learning or learned[source] > 0:
            if learning:
                if learned[source] == 0:
                    estimate = power
                elif learned[source] < WARM_UP:
                    estimate = noise[source] + (power - noise[source]) / (learned[source] + 1)
                else:
                    rate = np.where(power < NOISE_MARGIN * noise[source], NOISE_FALL, NOISE_RISE)
                    estimate = noise[source] + rate * (power - noise[source])
                noise[source] = np.maximum(estimate, POWER_FLOOR)
                learned[source] = min(learned[source] + 1, WARM_UP)
            ratio = power / noise[source]
            prior = SMOOTHING * gain ** 2 * ratio + (1 - SMOOTHING) * np.maximum(ratio - 1, 0)
            gain = np.maximum(prior / (1 + prior), GAIN_FLOOR)
            spectrum = spectrum * gain
        if learning and source == PLAIN:
            since_snapshot += 1
            if since_snapshot == SNAPSHOT_EVERY:
                older = newer
                newer = (noise[PLAIN].copy(), learned[PLAIN])
                since_snapshot = 0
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
