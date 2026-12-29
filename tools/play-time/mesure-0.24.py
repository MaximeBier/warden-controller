#!/usr/bin/env python3
"""Règle de la 0.24 : effet mesuré en lecture seule dans les journaux de Warden (niveau debug).
Usage : python3 -I mesure-0.24.py journal1 [journal2 ...]   (du plus ancien au plus récent, .gz accepté)
Ne sort que des totaux : aucun login, aucune adresse."""
import collections, datetime, gzip, re, sys

LINE = re.compile(r"^(\S+Z?)\s+(?:DEBUG|WARN|INFO)\s+(.*)$")
SERVER = re.compile(r"\{[^}]*?\"?(\w*rpg\w*)\"?[^}]*\}")
WHAT = [
    ("cp", re.compile(r"checkpoint (\d+) of (\S+) at (\d+)")),
    ("start", re.compile(r"(\S+) is at the start")),
    ("finish", re.compile(r"finish of (\S+) in (\d+)")),
    ("join", re.compile(r"(\S+) joined: ")),
    ("left", re.compile(r"(\S+) left: ")),
    ("spec", re.compile(r"(\S+) changed: spectator (true|false)")),
    ("other", re.compile(r"(?:chat|click) of (\S+) ")),
    ("map", re.compile(r"map \S+ \(.*\) began")),
    ("boot", re.compile(r"start on \S+ with \d+ players")),
]
AWAY, TWICE = 15 * 60, 2


def lines():
    for name in sys.argv[1:]:
        opened = gzip.open(name, "rt", errors="replace") if name.endswith(".gz") else open(name, errors="replace")
        with opened as f:
            yield from f


def events():
    for line in lines():
        m = LINE.match(line)
        if not m:
            continue
        rest = m[2]
        if " calls in " not in rest and " took " not in rest:
            continue
        for kind, pattern in WHAT:
            found = pattern.search(rest)
            if found:
                at = datetime.datetime.fromisoformat(m[1].replace("Z", "+00:00")).timestamp()
                server = SERVER.search(rest)
                yield at, server[1] if server else "?", kind, found.groups()
                break


class Player:
    def __init__(self, at):
        self.on_track = at      # hors spectateur depuis, None sinon
        self.until = at         # compté jusque-là
        self.sign = at          # dernier signe de vie
        self.running = False    # au moins un checkpoint dans la course
        self.placed = None      # le jeu vient de le poser au départ


OLD, NEW, COUNT, SAVED = (collections.defaultdict(float) for _ in range(4))
players = {}


def count(key, at):
    """Ajoute le temps jusqu'à maintenant."""
    p = players.get(key)
    if not p or p.on_track is None:
        return
    end = at if p.running else min(at, p.sign + AWAY)
    OLD[key[0]] += at - p.until
    NEW[key[0]] += max(0, end - p.until)
    if at > end:
        COUNT[key[0]] += 1
        SAVED[key[0]] = max(SAVED[key[0]], at - max(end, p.until))
    p.until = at


for at, s, kind, g in events():
    if kind in ("map", "boot"):
        for key in [k for k in players if k[0] == s]:
            count(key, at)
            p = players[key]
            p.running, p.placed = False, None
            if kind == "map":
                p.sign = at
        if kind == "boot":
            for key in [k for k in players if k[0] == s]:
                del players[key]
        continue
    key = (s, g[1] if kind == "cp" else g[0])
    if kind == "join":
        players[key] = Player(at)
        continue
    if kind == "left":
        count(key, at)
        players.pop(key, None)
        continue
    if kind == "spec":
        p = players.get(key)
        if p is None:
            continue
        if g[1] == "true":
            count(key, at)
            p.on_track, p.running = None, False
        elif p.on_track is None:
            p.on_track = p.until = p.sign = at
            p.running, p.placed = False, None
        continue
    p = players.setdefault(key, Player(at))
    count(key, at)
    if kind == "start":
        p.running = False
        if p.placed is None:
            p.placed = at
        if at - p.placed <= TWICE:
            continue            # posé par le jeu : pas un signe
    elif kind == "cp":
        p.running = True
    elif kind == "finish":
        p.running = False
    p.sign = at

for s in sorted(OLD):
    print(f"{s}: en piste {OLD[s] / 3600:.2f} h, règle 0.24 {NEW[s] / 3600:.2f} h, "
          f"{int(COUNT[s])} absences, la plus longue {SAVED[s] / 60:.0f} min non comptées")
