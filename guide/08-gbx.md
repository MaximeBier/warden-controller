# 8. Gbx files

Tracks (`.Challenge.Gbx`), replays (`.Replay.Gbx`) and most data of the game share one container. The best description is the [GBX.NET][gbxnet] project, whose class files name every chunk and the games that use it. What follows is what a controller needs, checked on real files. **F** 2026-12-29 unless marked.

## Container

Little endian.

| Field | Size | Value |
|---|---|---|
| magic | 3 | `GBX` |
| version | u16 | 6 |
| format | 4 letters | usually `BUCR`: binary, header not compressed, body **C**ompressed or **U**ncompressed, R |
| class id | u32 | track `0x03043000`, replay `0x2407E000` in Forever files, `0x03093000` in others |
| header size | u32 | |
| header | | table of chunks (id, size), then their data |
| node count | u32 | |
| external references | u32 | 0 in the files we met |
| body | | if compressed: u32 size after, u32 size before, then **LZO1X** data |

In the header table, the high bit of a size marks a "heavy" chunk: clear it to get the size. ([gbxnet])

In a replay, header chunk `0x03093000`, from version 6, holds: version, track identity (3 identifiers after a u32), time, nickname, **login**. No need to decompress anything to know who drove, on which track, and the time.

**You rarely need the body.** A header chunk contains plain XML:

```xml
<header type="challenge" version="…" exever="…">
  <ident uid="…" name="…" author="…"/>
  <desc envir="Stadium" mood="Day" type="Race" nblaps="0" price="…"/>
  <times bronze="…" silver="…" gold="…" authortime="…" authorscore="…"/>
</header>

<header type="replay" version="TMr.7" exever="2.11.26">
  <challenge uid="…"/>
  <times best="…" respawns="…" stuntscore="…" validable="1"/>
</header>
```

To identify a track or read the time of a replay, find `<header` in the first kilobytes, up to `</header>`. Check the uid with this before adding a file. Real files contain unescaped oddities in names: read it with a tolerant parser.

## Chunks of the body

- A chunk is a u32 id, then its data. The id is class + number: `0x0304301F` is chunk `01F` of class `0x03043000`.
- **Skippable** chunks have the letters `PIKS` (`0x534B4950`) and a u32 size after the id, so you can jump over them. The others must be understood to be passed. ([gbxnet])
- `0xFACADE01` ends a node.

**Strings and identifiers.** A string is a u32 length then UTF-8. An identifier, or "lookback string", is a u32: its two high bits say it is a name, and the low 30 bits are 0 for a new string that follows, or the number of a string already read. A u32 `3` precedes the first one of the whole body or of an isolated chunk. ([gbxnet]) Getting this table wrong is the usual reason a parser derails.

## Tracks

| Chunk | Content |
|---|---|
| `0x0304301F` | 3 identifiers, name, 3 identifiers of the decoration, 3 × u32 size, u32, u32 version, u32 number of blocks, then the **blocks** |
| `0x03043017` | cells of the checkpoints |

A block: name (identifier), direction (byte, 0 to 3), x, y, z (bytes), flags (u32). Flags `0xFFFFFFFF`: an empty entry which **does not count** in the announced number. Flag `0x8000`: an author and a skin follow.

Position in metres: a cell is 32 × 8 × 32. The centre of cell (cx, cy, cz) is `x = 32·cx + 16`, `z = 32·cz + 16`, and its height starts from `8·cy`, with a constant offset by block type.

Track sizes announced in the file can go over 255 cells on modified tracks, while coordinates are bytes.

### Counting checkpoints

Blocks that count as checkpoints on Stadium:

- `StadiumPlatformCheckpoint`, and `…Up`, `…Down`, `…Left`, `…Right`
- `StadiumRoadMainCheckpoint`, and `…Up`, `…Down`, `…Left`, `…Right`
- `StadiumCheckpointRingV`, `StadiumCheckpointRingHRoad`
- `StadiumGrassCheckpoint`, `StadiumRoadDirtCheckpoint`, `StadiumRoadDirtHighCheckpoint`

Their number + 1 for the finish was equal to the server's `NbCheckpoints` on 50 tracks of 50. The list of chunk `0x03043017` has the same count on 817 tracks of 817, with the same cells on 813.

## Replays

A replay contains the whole track, then one or more **ghosts** (class `0x03092000`), one per driver.

| Ghost chunk | Content |
|---|---|
| `0x03092005` | race time, ms |
| `0x03092008` | number of respawns ([gbxnet]) |
| `0x0309200A` | stunt score |
| `0x0309200B` | **checkpoints**: u32 count, then for each: u32 time, u32 stunt score. Times since the start, the last is the finish |
| `0x0309200E` | ghost uid ([gbxnet]) |
| `0x0309200F` | **login** (not skippable: a plain string) |
| `0x03092015`, `0x03092017` | nickname ([gbxnet]) |
| `0x03092019` | data for validation: inputs ([gbxnet]) |
| `0x0303F005` | trajectory, see [chapter 9](09-trajectories.md) |

**Shortcut that works**: decompress the body, then search the bytes `0B 20 09 03` followed by `PIKS`, and read the list there. No need to understand the rest. Check the result: times must rise, and the last must equal the time in the header. Same method for the login with `0F 20 09 03`, with stricter checks since it has no marker.

## Libraries

[GBX.NET][gbxnet] (C#) is by far the most complete. LZO1X decoders exist in all languages; mind their licence, the original library is GPL. **A**

<!-- links -->
[gbxnet]: https://github.com/BigBang1112/gbx-net
