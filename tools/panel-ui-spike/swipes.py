import random
import sys

STEP_MS = 8.0
BLOCKS = ("edge50", "edgemiss", "pulls100", "flicks", "catches", "closes", "sliders", "rests", "two", "scroll", "holds")


class Trace:
    def __init__(self, seed):
        self.rng = random.Random(seed)
        self.now = 0.0
        self.lines = []
        self.swipes = 0

    def note(self, text):
        self.lines.append(f"# {text}")

    def wait(self, ms):
        self.now += ms

    def event(self, slot, kind, x, y):
        self.lines.append(f"{self.now:.1f} {slot} {kind} {round(x)} {round(y)}")

    def stroke(self, slot, x0, y0, x1, y1, ms, wobble=2.0, hold_after=0.0):
        steps = max(1, round(ms / STEP_MS))
        drift = 0.0
        self.event(slot, "d", x0, y0)
        for step in range(1, steps + 1):
            self.now += STEP_MS
            drift = max(-wobble, min(wobble, drift + self.rng.uniform(-1.0, 1.0)))
            self.event(slot, "m", x0 + (x1 - x0) * step / steps + drift, y0 + (y1 - y0) * step / steps)
        self.now += hold_after
        self.event(slot, "u", x1, y1)

    def swipe(self, kind, expect, y0, *args, **kwargs):
        self.swipes += 1
        self.note(f"swipe {self.swipes} {kind} y0={y0} expect={expect}")
        self.stroke(*args, **kwargs)


def pull_and_close(trace, y0, expect="pull", pull_ms=260, to_y=330, open_ms=700):
    x = trace.rng.uniform(40, 440)
    trace.swipe("pull", expect, y0, 0, x, y0, x + trace.rng.uniform(-12, 12), to_y, pull_ms)
    if expect != "pull":
        trace.wait(500)
        return
    trace.wait(open_ms)
    x = trace.rng.uniform(60, 420)
    trace.swipe("close", "close", 440, 0, x, 440, x + trace.rng.uniform(-10, 10), 250, 120)
    trace.wait(450)


def build(block, seed):
    trace = Trace(seed)
    trace.wait(500)
    if block == "edge50":
        for _ in range(50):
            pull_and_close(trace, trace.rng.choice([0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11]), pull_ms=trace.rng.choice([180, 260, 380]))
    elif block == "edgemiss":
        for _ in range(30):
            y0 = trace.rng.randint(12, 40)
            x = trace.rng.uniform(40, 440)
            trace.swipe("scroll-down", "none", y0, 0, x, y0, x, y0 + 200, 250)
            trace.wait(900)
    elif block == "pulls100":
        for _ in range(100):
            pull_and_close(trace, 3, pull_ms=200, open_ms=400)
    elif block == "flicks":
        for _ in range(20):
            x = trace.rng.uniform(40, 440)
            trace.swipe("flick", "pull", 3, 0, x, 3, x, 90, 70)
            trace.wait(600)
            trace.swipe("close", "close", 440, 0, x, 440, x, 250, 120)
            trace.wait(450)
    elif block == "catches":
        for _ in range(10):
            x = trace.rng.uniform(80, 400)
            trace.swipe("pull", "pull", 3, 0, x, 3, x, 220, 200)
            trace.wait(trace.rng.choice([60, 90, 120]))
            trace.swipe("catch", "catch", 300, 0, x, 300, x, 250, 100)
            trace.wait(900)
            trace.swipe("close", "close", 440, 0, x, 440, x, 250, 120)
            trace.wait(450)
    elif block == "closes":
        for _ in range(10):
            pull_and_close(trace, 3, open_ms=500)
        for _ in range(10):
            x = trace.rng.uniform(80, 400)
            trace.swipe("pull", "pull", 3, 0, x, 3, x, 330, 220)
            trace.wait(600)
            trace.swipe("slow-close", "close", 440, 0, x, 440, x, 330, 600)
            trace.wait(700)
    elif block == "sliders":
        for _ in range(5):
            x = trace.rng.uniform(80, 400)
            trace.swipe("pull", "pull", 3, 0, x, 3, x, 330, 220)
            trace.wait(600)
            for slider_y in (120, 210):
                trace.swipe("slider", "slider", slider_y, 0, 100, slider_y, 400, slider_y + 2, 600)
                trace.wait(200)
                trace.swipe("slider", "slider", slider_y, 0, 400, slider_y, 60, slider_y, 400)
                trace.wait(200)
            trace.swipe("close", "close", 440, 0, x, 440, x, 250, 120)
            trace.wait(600)
    elif block == "rests":
        for _ in range(3):
            trace.swipe("rest", "none", 4, 0, 200, 4, 200, 4, 2600)
            trace.wait(800)
        trace.swipe("sideways", "none", 4, 0, 100, 4, 300, 6, 200)
        trace.wait(600)
    elif block == "holds":
        for _ in range(4):
            pull_and_close(trace, 3, open_ms=12000)
    elif block == "two":
        trace.note("swipe 1 two-fingers y0=4 expect=none")
        trace.swipes = 1
        trace.event(0, "d", 120, 4)
        trace.wait(60)
        trace.event(1, "d", 360, 6)
        trace.wait(60)
        trace.event(0, "u", 120, 4)
        trace.event(1, "u", 360, 6)
        trace.wait(800)
    elif block == "scroll":
        for y0 in (40, 100, 240):
            for _ in range(5):
                x = trace.rng.uniform(60, 420)
                trace.swipe("scroll", "none", y0, 0, x, y0, x, y0 + 200, 250)
                trace.wait(900)
                trace.swipe("scroll", "none", y0 + 200, 0, x, y0 + 200, x, y0, 250)
                trace.wait(900)
    trace.wait(800)
    return trace


def main(arguments):
    if len(arguments) not in (2, 3) or arguments[1] not in BLOCKS:
        sys.exit(f"usage: swipes.py <seed> {'|'.join(BLOCKS)}")
    print("\n".join(build(arguments[1], int(arguments[0])).lines))


if __name__ == "__main__":
    main(sys.argv[1:])
