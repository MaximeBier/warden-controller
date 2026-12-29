"""Where the checkpoints of a track are, and when each run went through them.

    python3 study.py FOLDER...

Reads every .Gbx under these folders and only prints text. Runs of the same
track are compared with each other, section by section.
"""

import math
import os
import struct
import sys
import time

import gbx

FAR = 12  # metres from one point to the next: not driven, the car was put back


def gates(blocks):
    """The blocks to drive through: their place in metres, and the way they face."""
    found = []
    for name, turn, x, y, z, _ in blocks:
        kind = next((k for k in ("Checkpoint", "StartFinish", "Finish", "StartLine") if k in name), None)
        if kind:
            found.append((kind, name, turn, (x + 0.5) * 32, y * 8, (z + 0.5) * 32, (x, y, z)))
    return found


def crossed(way, gates):
    """Each time the car went through one: milliseconds, which, metres from its middle."""
    passed = []
    for i, g in enumerate(gates):
        near = None
        for t, x, y, z in way:
            aside = math.hypot(x - g[3], z - g[5])
            inside = abs(x - g[3]) < 16 and abs(z - g[5]) < 16 and -6 < y - g[4] < 24
            if inside:
                if near is None or t - near[2] > 1000:
                    if near:
                        passed.append((near[0], i, near[1]))
                    near = (t, aside, t)
                near = (t, aside, t) if aside < near[1] else (near[0], near[1], t)
        if near:
            passed.append((near[0], i, near[1]))
    return sorted(passed)


def every(way, step=2.0):
    """The way without the time, a point every two metres."""
    out = []
    for a, b in zip(way, way[1:]):
        long = math.dist(a[1:], b[1:])
        if long > FAR:
            continue
        n = max(1, math.ceil(long / step))
        out += [tuple(a[j] + (b[j] - a[j]) * k / n for j in (1, 2, 3)) for k in range(n)]
    return out


def apart(a, b):
    """How far the way a goes from the way b: middle, nine in ten, most."""
    cells = {}
    for p in b:
        cells.setdefault(tuple(int(v // 16) for v in p), []).append(p)

    def nearest(p):
        c = [int(v // 16) for v in p]
        for ring in range(1, 9):
            r = range(-ring, ring + 1)
            near = [q for i in r for j in r for k in r for q in cells.get((c[0] + i, c[1] + j, c[2] + k), ())]
            best = min((math.dist(p, q) for q in near), default=None)
            if best is not None and best <= (ring) * 16:
                return best
        return 999.0

    all_ = sorted(nearest(p) for p in a[::2]) or [0]
    return [round(all_[int((len(all_) - 1) * f)], 1) for f in (0.5, 0.9, 1)]


def show(path, runs):
    data = open(path, "rb").read()
    began = time.time()
    whole = gbx.body(data)
    replay = struct.unpack_from("<I", data, 9)[0] in (0x2407E000, 0x03093000)
    name, size, blocks, check = gbx.blocks(gbx.tracks(whole) if replay else whole)
    there = gates(blocks)
    count = lambda k: sum(g[0] == k for g in there)
    print(f"\n== {os.path.basename(path)}: {name}")
    print(
        f"{len(data)} bytes, {len(blocks)} blocks, {count('Checkpoint')} checkpoints, {count('Finish')} finishes, "
        f"{count('StartLine')} starts, {count('StartFinish')} start and finish, next part {check[1]:x}, "
        f"read in {time.time() - began:.2f} s"
    )
    unknown = {b[0] for b in blocks if str(b[0]).startswith("?")}
    if unknown:
        print("unread names:", len(unknown))
    targets = [g for g in there if g[0] != "StartLine"]
    side = [
        (i, j)
        for i, a in enumerate(targets)
        for j, b in enumerate(targets[:i])
        if max(abs(p - q) for p, q in zip(a[6], b[6])) <= 1
    ]
    print("side by side:", [(targets[i][6], targets[j][6]) for i, j in side] or "none")
    if not replay:
        for i, g in enumerate(targets):
            print(f"  {i}: {g[1]} {g[6]} turn {g[2]}")
        return
    for way in gbx.ways(whole):
        if len(way) < 2:
            continue
        times = gbx.checkpoints(whole)
        print(f"way: {len(way)} points, {way[0][0]} to {way[-1][0]} ms, times in the file: {times}")
        backs = [
            (b[0], [round(v) for v in b[1:]]) for a, b in zip(way, way[1:]) if math.dist(a[1:], b[1:]) > FAR
        ]
        print("put back at:", backs or "never")
        passed = crossed(way, targets)
        for t, i, aside in passed:
            print(f"  {t} ms: {i} {targets[i][1]} {targets[i][6]}, {aside:.1f} m from its middle")
        print(f"through {len({p[1] for p in passed})} of {len(targets)}")
        for a, b in zip(passed, passed[1:]):
            part = [p for p in way if a[0] <= p[0] <= b[0]]
            runs.setdefault((name, a[1], b[1]), []).append((os.path.basename(path), b[0] - a[0], every(part)))


def main():
    runs = {}
    for folder in sys.argv[1:]:
        files = [folder] if os.path.isfile(folder) else sorted(
            os.path.join(d, f) for d, _, fs in os.walk(folder) for f in fs if f.lower().endswith(".gbx")
        )
        for path in files:
            try:
                show(path, runs)
            except Exception as e:  # The next file may be fine.
                print(f"\n== {os.path.basename(path)}: {type(e).__name__} {e}")
    print("\n== The same section, driven more than once: metres apart (middle, nine in ten, most)")
    for (name, a, b), ways in runs.items():
        for i, one in enumerate(ways):
            for two in ways[:i]:
                if len(one[2]) < 2 or len(two[2]) < 2:
                    continue
                print(
                    f"{name} {a} to {b}: {one[0]} {one[1]} ms, {two[0]} {two[1]} ms: "
                    f"{apart(one[2], two[2])} {apart(two[2], one[2])}"
                )


main()
