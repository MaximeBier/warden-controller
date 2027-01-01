# 9. Trajectories

The server never announces positions. It records them, though, and a controller can ask for the recording.

## How to get one

| | `SaveBestGhostsReplay(login, file)` | `SaveCurrentReplay(file)` |
|---|---|---|
| Content | the best **finished** run of a player | **everything** each player drove since the track began |
| Final time | yes | no |
| Checkpoint times | not always, see below | no |
| Players | one, or all with `''` | all |
| Where | `Replays/<file>` | `Replays/<server name without colours>/Autosaves/<file>` |

([methods]) for the first line, **V** 2026-12-29 for the rest.

- `SaveCurrentReplay` does not write where you ask: look in `Autosaves`. **V** 2026-12-29
- The file of `SaveBestGhostsReplay` names the right player and has the exact final time and the way of the car, but the list of checkpoint times was not where the replays of players have it (part `0x0309200B` of the ghost): 30 files of 30, all asked for once, right after the finish. The part is there, with a count of 0. One file had the times: it was the second of two calls for the same player in the same millisecond. Keep the times of the callbacks. **F** 2027-01-01
- `SaveBestGhostsReplay` may answer the fault -1000, "No new replay.", right after a finish which is the best run of the player. Seen once, for both of two calls in the same millisecond, for a run of 7 minutes and a half. Whether the run was not ready or the two calls disturbed each other is not known: make one call, and ask again a moment later. **F** 2027-01-01
- `SaveCurrentReplay` may answer the fault -1000, "No replay to save". Seen once, at the end of a track. **F** 2027-01-01
- The call may return before the file is complete: wait until its size stops growing. **V** 2026-12-27
- `GetValidationReplay(login)` returns the replay as base64, with what is needed to validate the best time. ([methods]) Not tried.
- `AutoSaveReplays` and `AutoSaveValidationReplays` write files without being asked. ([methods]) Not tried.

## What SaveCurrentReplay keeps

One trace per login, on one clock that starts with the track. **V** 2026-12-29

- A restart does not cut it: it appears as a jump back to the start.
- Time as a spectator is a gap: no points, then the same trace goes on.
- A player who left is still there, 15 minutes later in our test.
- In the detailed format (61 bytes, see below), it stops at 71 997 points for a player, which is 36 minutes there at one point every 30 ms, and gets nothing more while the player drives on. What came before stays. Four traces ended at this exact number. **F** 2026-12-30
- The short format (17 bytes) goes on after that: two traces of 72 868 and 78 185 points, 43 minutes of driving, were whole up to the moment of the call. Whether it stops later is not known. **F** 2026-12-30
- So in the detailed format the last point may be long ago. A run that began after it must not be compared with the trace: older runs on the same track look alike.
- When a player leaves and comes back, their trace goes on after a gap, on the same clock. **F** 2026-12-30
- It is lost when the track changes. **A**
- At the end of the track, before the podium, everything is still there. **F** 2026-12-30

So the runs that were never finished can be studied too. The file has no checkpoint times: cut it with the hours at which your controller received the callbacks.

## Cost

**The whole server freezes while it writes**, for everybody. **V** 2026-12-29

| Since the start | Players | File | Length of the call |
|---|---|---|---|
| 2 min | 1 | 0.12 MB | 27 ms |
| 4 min | 1 | 0.31 MB | 60 ms |
| 33 min | 4 | 1.34 MB | 138 ms |
| 48 min, detailed format | 5 | 9.4 MB, 234 385 points | 1 804 ms (2026-12-30) |
| 43 min of driving for each of the first two, short format | several | 151 053 points for these two | 297 ms (2026-12-30) |
| 60 min, short format | 6 traces | 327 643 points | 517 ms (2026-12-30) |
| 60 min, short format | 7 traces | 342 077 points | 555 ms (2026-12-30) |

**The length follows the number of points, and nothing else we saw**: in the short format, 3 ms and 1.6 ms more for each 1 000 points, on 118 calls over three tracks of one server. Now and then a call took 40 ms more than that. So one slow answer says little about the next one. **F** 2026-12-30

`SaveBestGhostsReplay(login, file)` costs far less, and **does not grow with what the others drove**: 48 to 53 ms for runs of about a minute, on a track with 116 000 to 157 000 points, where `SaveCurrentReplay` took 183 to 247 ms. It follows the length of the run: 114 ms for 10 minutes, 151 ms for 21. **F** 2026-12-31, 41 calls. It suits the moment a player beats their best time.

During the one of 138 ms, another program's `GetStatus` waited 109 ms instead of 0.6 ms, and a checkpoint 145 ms late, but its race time was exact. Count about 4.7 MB per hour and per driver in the detailed format. The players felt the call of 1 804 ms, and nobody felt the one of 297 ms, though they were told to look for it. **F** 2026-12-30. So during a race, call it while it is short, and space the calls as it grows. The end of a track is the good moment for a long one, if the trace is still there.

## Reading it

Chunk `0x0303F005`, or `0x0303F006` in newer games, which adds one u32: u32 size, u32 compressed size, then **zlib** data. ([gbxnet]) **F** 2026-12-29. Inside:

1. five u32: class of the vehicle, "fixed step" flag, one of unclear use, period in ms, version
2. u32 size, then the samples, one after another
3. u32 number of samples *n*. If *n* > 0, a u32 for the first offset. If *n* > 1, a u32 size of each sample; when that is `0xFFFFFFFF`, sizes differ, and a u32 *n - 1* and the *n - 1* sizes follow
4. if the step is not fixed: a u32 *n*, then the **time of each sample**, u32, ms

The login of the driver (`0x0309200F`) comes **after** the trajectory in each ghost. Some ghosts have none: on two tracks, every recording held at least one, and the file of one of these tracks holds 65 ghosts of its own. Leave these out, and never take the login of the next ghost for them. **F** 2026-12-31, the link with the track is likely, not proven.

**Do not trust the period.** The header says 100 ms while server recordings hold a point about every 30 ms. Read the list of times. A stopped car is recorded less often, every 0.3 s or more. Replays saved by the game itself, such as those on TMX, have one point per 100 ms. **F** 2026-12-29

### Two sample formats

| Size | Position | Other fields |
|---|---|---|
| 61 bytes | three 32-bit floats, in metres | rotation, speed, wheels, gas, brake, steering, engine speed, turbo, dirt ([gbxnet]) |
| 17 bytes | three 3-byte integers: `(b0<<16 \| b2<<8 \| b1) - 0x800000`, divided by 500, in metres | less detail |

**F** 2026-12-29. A server with `VehicleNetQuality` 1 gave 61 bytes, two servers with 0 gave 17. The link is likely, not proven.

## From points to checkpoints

Which checkpoint did the player take? Compare the trajectory with the track file, [chapter 8](08-gbx.md#tracks).

- The trigger fires when the car's position is about **2.9 m before the middle plane** of the block (median, 2.3 to 3.5 m). Measured on 31 platform checkpoints, 8 vertical rings, 1 road. For the finish, 7.0 m, one case. **F** 2026-12-29
- The middle plane is across the z axis when the direction is even, the x axis when odd.
- Height above the base of the cell, windows that worked: platform 7 to 17 m (slopes up to 27), ring -1 to 25, road -1 to 10, slopes and high road -1 to 18. **F** 2026-12-29
- With one point per 100 ms, the moment found this way was between 70 ms early and 130 ms late, compared with the times in the file. **F** 2026-12-29
- Use it to know **where**, and the server's callback to know **when**.

A jump in position is a restart (towards the start), a respawn (towards a checkpoint), or a teleporter of a modified track. At 900 km/h, a car already moves 7.5 m between two points. **V** 2026-12-29

## Uses

Sort section times by route on tracks where checkpoints can be taken in several orders, show where players fall, measure real driving time, draw a line on a map. Tell your players if you keep trajectories.

<!-- links -->
[methods]: https://www.gamers.org/tmf/docs/ListMethods.html
[gbxnet]: https://github.com/BigBang1112/gbx-net
