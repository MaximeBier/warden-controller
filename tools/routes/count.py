"""Whether the checkpoints read in the tracks are as many as the game says.

    python3 count.py WARDEN.DB FOLDER...

Opens the database to read only, and prints a summary without any player.
"""

import collections
import os
import sqlite3
import sys
import time

import gbx

db = sqlite3.connect(f"file:{sys.argv[1]}?mode=ro", uri=True)
known = dict(db.execute("SELECT uid, checkpoints FROM maps WHERE checkpoints IS NOT NULL"))
gap, others, names, wrong, slow = collections.Counter(), 0, collections.Counter(), [], 0
seen = set()
for folder in sys.argv[2:]:
    for d, _, files in os.walk(folder):
        for f in sorted(files):
            if not f.lower().endswith(".challenge.gbx"):
                continue
            began = time.time()
            try:
                name, _, blocks, (uid, _) = gbx.blocks(gbx.body(open(os.path.join(d, f), "rb").read()))
            except Exception as e:
                wrong.append(f"{f}: {type(e).__name__} {e}")
                continue
            slow = max(slow, time.time() - began)
            time.sleep(0.02)
            if uid in seen:
                continue
            seen.add(uid)
            there = [b for b in blocks if "Checkpoint" in str(b[0])]
            names.update(b[0] for b in there)
            loop = any("StartFinish" in str(b[0]) for b in blocks)
            if uid not in known:
                others += 1
                continue
            # The game counts the finish line too.
            difference = len(there) + 1 - known[uid]
            gap[(difference, loop)] += 1
            if difference:
                places = [b[2:5] for b in there]
                side = sum(
                    max(abs(p - q) for p, q in zip(a, b)) <= 1 for i, a in enumerate(places) for b in places[:i]
                )
                wrong.append(f"{f}: {len(there)} blocks, the game says {known[uid]}, {side} side by side, loop {loop}")
print(f"{len(seen)} tracks, {others} unknown to Warden, slowest read {slow:.2f} s")
print("blocks more than the game says (loop or not), tracks:", dict(gap))
print("names:", dict(names))
print("\n".join(wrong[:60]))
print(len(wrong), "in all")
