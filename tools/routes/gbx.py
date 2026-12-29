"""Reads what the study of the routes needs of TrackMania Forever files: the
blocks of a track, and the way driven in a replay. Python alone, no package."""

import struct
import zlib

STRINGS = 0x3FFFFFFF


def unlzo(src, size):
    """LZO1X, as every compressed file of the game."""
    out, i, state = bytearray(), 0, 0

    def more(n, base):
        nonlocal i
        if n:
            return n + 2
        while src[i] == 0:
            n += 255
            i += 1
        n += base + src[i] + 2
        i += 1
        return n

    def back(distance, length):
        start = len(out) - distance
        assert start >= 0
        if distance >= length:
            out.extend(out[start : start + length])
        else:
            for k in range(length):
                out.append(out[start + k])

    if src[0] > 17:
        n = src[0] - 17
        i = 1
        out += src[i : i + n]
        i += n
        state = min(n, 4)
    while True:
        c = src[i]
        i += 1
        if c < 16:
            if state == 0:
                n = c
                if n == 0:
                    while src[i] == 0:
                        n += 255
                        i += 1
                    n += 15 + src[i]
                    i += 1
                n += 3
                out += src[i : i + n]
                i += n
                state = 4
                continue
            high = src[i]
            i += 1
            if state == 4:
                back((high << 2) + (c >> 2) + 2049, 3)
            else:
                back((high << 2) + (c >> 2) + 1, 2)
            state = c & 3
        elif c >= 64:
            high = src[i]
            i += 1
            back((high << 3) + ((c >> 2) & 7) + 1, (c >> 5) + 1)
            state = c & 3
        else:
            if c >= 32:
                length, extra = more(c & 31, 31), 1
            else:
                length, extra = more(c & 7, 7), 16384 + ((c & 8) << 11)
            low = src[i] | src[i + 1] << 8
            i += 2
            if c < 32 and extra == 16384 and low >> 2 == 0:
                break
            back(extra + (low >> 2), length)
            state = low & 3
        out += src[i : i + state]
        i += state
    assert len(out) == size, (len(out), size)
    return bytes(out)


def body(file):
    assert file[:3] == b"GBX" and file[5:6] == b"B"
    kind = file[7:8]
    header = struct.unpack_from("<I", file, 13)[0]
    at = 17 + header + 4
    outside = struct.unpack_from("<I", file, at)[0]
    assert outside == 0, "other files are needed"
    at += 4
    if kind == b"U":
        return file[at:]
    size, packed = struct.unpack_from("<II", file, at)
    return unlzo(file[at + 8 : at + 8 + packed], size)


class Reader:
    def __init__(self, data, at=0):
        self.data, self.at = data, at

    def u8(self):
        self.at += 1
        return self.data[self.at - 1]

    def u32(self):
        self.at += 4
        return struct.unpack_from("<I", self.data, self.at - 4)[0]

    def peek(self):
        return struct.unpack_from("<I", self.data, self.at)[0]

    def text(self):
        n = self.u32()
        assert n < 100_000, "not a text"
        self.at += n
        return self.data[self.at - n : self.at].decode("utf8", "replace")

    def id(self, seen):
        """A new text, or the place of one that came before."""
        n = self.u32()
        if n >> 30 in (0, 3):
            return "" if n >> 30 else n
        if n & STRINGS == 0:
            seen.append(self.text())
            return seen[-1]
        return (n & STRINGS, len(seen))


def blocks(data):
    """Name, direction, place and flags of each block, and the name of the track."""
    mark = struct.pack("<I", 0x0304301F)
    at = data.find(mark)
    while at >= 0:
        try:
            return _blocks(Reader(data, at + 4))
        except (AssertionError, struct.error, IndexError):
            at = data.find(mark, at + 1)
    raise ValueError("no blocks")


def _blocks(r):
    seen = []
    uid = [r.id(seen) for _ in range(3)][0]
    name = r.text()
    decoration = [r.id(seen) for _ in range(3)]
    size = [r.u32() for _ in range(3)]
    assert all(0 < n <= 255 for n in size)
    r.u32()
    version, count = r.u32(), r.u32()
    assert version < 10 and count < 200_000
    raw = []
    while len(raw) < count:
        block = r.id(seen)
        turn, x, y, z = r.u8(), r.u8(), r.u8(), r.u8()
        flags = r.u32()
        if flags == 0xFFFFFFFF:
            continue
        if flags & 0x8000:
            r.id(seen)
            skin(r)
        if flags & 0x100000:
            raise AssertionError("a block of another game")
        raw.append((block, turn, x, y, z, flags))
    # Texts of the parts before are not read: how many there are shows by the
    # last places that are used.
    before = max((b[0][0] - b[0][1] for b in raw if isinstance(b[0], tuple)), default=0)
    before = max(before, 0)

    def text(block):
        if not isinstance(block, tuple):
            return block
        place = block[0] - before - 1
        return seen[place] if 0 <= place < len(seen) else f"?{block[0]}"

    return name, size, [(text(b[0]), *b[1:]) for b in raw], (uid, r.peek())


def skin(r):
    index = r.u32()
    if index == 0xFFFFFFFF or r.peek() != 0x03059000:
        return
    r.u32()
    while (chunk := r.u32()) != 0xFACADE01:
        r.text()
        if chunk == 0x03059000:
            r.text()
        elif chunk in (0x03059001, 0x03059002):
            for _ in range(chunk & 0xF):
                version = r.u8()
                if version >= 3:
                    r.at += 32
                if r.text() and version >= 1:
                    r.text()
        else:
            raise AssertionError(f"unknown part {chunk:x}")


def ways(data):
    """For each ghost, (milliseconds, x, y, z) all along."""
    found = []
    for chunk in (0x0303F005, 0x0303F006):
        mark = struct.pack("<I", chunk)
        at = data.find(mark)
        while at >= 0:
            r = Reader(data, at + 4)
            try:
                if chunk == 0x0303F006:
                    r.u32()
                size, packed = r.u32(), r.u32()
                way = zlib.decompress(data[r.at : r.at + packed])
                if len(way) == size:
                    found.append(_way(Reader(way)))
            except (zlib.error, struct.error, AssertionError, IndexError):
                pass
            at = data.find(mark, at + 1)
    return found


def _way(r):
    r.u32()
    fixed, _, period, _ = r.u32(), r.u32(), r.u32(), r.u32()
    size = r.u32()
    states = r.data[r.at : r.at + size]
    r.at += size
    count = r.u32()
    at, places = 0, []
    if count:
        first = r.u32()
        if count > 1:
            step = r.u32()
            if step == 0xFFFFFFFF:
                n = r.u32()
                steps = [r.u32() for _ in range(n)]
            else:
                steps = [step] * (count - 1)
            for step in [0, *steps]:
                at += step
                places.append(at)
        else:
            places.append(0)
    times = [i * period for i in range(count)]
    if not fixed:
        n = r.u32()
        times = [r.u32() for _ in range(n)]
    read = near if count > 1 and places[1] - places[0] == 17 else far
    return [(t, *read(states, at)) for t, at in zip(times, places)]


def far(states, at):
    return struct.unpack_from("<3f", states, at)


def near(states, at):
    """The short form: a fifth of a centimetre, around 0."""
    axes = struct.unpack_from("<BHBHBH", states, at)
    return tuple(((axes[i] << 16 | axes[i + 1]) - 0x800000) / 500 for i in (0, 2, 4))


def checkpoints(data):
    """Times of a finished run: those of its checkpoints, then of the finish."""
    mark = struct.pack("<II", 0x0309200B, 0x534B4950)
    at = data.find(mark)
    if at < 0:
        return []
    r = Reader(data, at + 12)
    return [(r.u32(), r.u32())[0] for _ in range(r.u32())]


def tracks(data):
    """The track that a replay carries with it, unpacked."""
    at = data.find(b"GBX", 0)
    return body(data[at:]) if at >= 0 else None
