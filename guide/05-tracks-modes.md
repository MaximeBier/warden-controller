# 5. Tracks and game modes

## Life of a track

```
EndRace, EndChallenge   podium, ChatTime ms        status 5
BeginChallenge          loading, synchronization   status 3
StatusChanged 4         the race runs              status 4
PlayerFinish 0          each car is placed on the start line
```

**V** 2026-12-27.

How long a change takes, on three servers with players: **V** 2026-12-30

| Step | Time |
|---|---|
| `NextChallenge` to the end of the race | under 0.05 s |
| Podium | **`ChatTime` + 9 s**: 19.0 to 19.1 s with 10000, 12.1 to 12.2 s with 3000. With 0, the 9 s go too: 1.3 s at most, one change |
| Loading on the server | 1.0 to 1.6 s |
| Synchronization, until status 4 | 13 to 29 s, probably the loading on the side of the players |

- `SetChatTime(ms)` acts at once, without a restart. The match settings have it too, as `<chat_time>`. By the help of the method, 0 means no podium ([methods]), and the next track then loads at once. **V** 2026-12-31, one change.
- Some podiums end early, after 0.6 to 4.2 s, right after the state of a player changed. The likely reason is that everybody there pressed ready (`IsPodiumReady`, [chapter 4](04-callbacks-players.md)). Not proven.

### Change in progress

`NextChallenge` and `ChallengeRestart` are refused with fault -1000, `Change in progress.`, from the end of a race until status 4. Do not retry in a loop: remember the request and send it on `StatusChanged 4`. **V** 2026-12-27, 2026-12-29

### Which track is next

- `ChooseNextChallenge(file)` puts a track of the list right after the current one, then `NextChallenge()` goes there. **V** 2026-12-27
- The server **moves** the track inside its list when you choose or insert it. Never keep an index as an identity. **V** 2026-12-28
- `ChooseNextChallengeList([files])` does the same for many tracks at once: they go right after the current one, in the order of the array, and the first of them is the next track. With all the others in the array, it gives the whole list a new order while the race goes on: same tracks, none twice, and the current one comes first. 13 ms for 816 tracks, 17 ms for 1125. A file that is not in the list is skipped without a fault, and the answer is the number of tracks found. Not tested during a change of track. **V** 2026-12-31
- `SaveMatchSettings` writes the tracks in the order of the moment, and the place of the current one in `<startindex>`. **V** 2026-12-31
- `ChallengeRestart()` plays the current one again. In Cup, a parameter `true` keeps the scores. ([methods])
- A controller with its own queue should choose the next track at the end of the current one, not before, so that votes and changes still count. **A**

## Track information

`GetCurrentChallengeInfo` returns Name, UId, FileName, Author, Environnement, Mood, the four medal times, CopperPrice, LapRace, NbLaps, NbCheckpoints. ([methods])

- `NbLaps` and `NbCheckpoints` are **-1 for any track that is not loaded**, in `GetNextChallengeInfo` and `GetChallengeInfo`. ([methods]) For the current track, they are right only once it is loaded: read them at status 4, not in `BeginChallenge`. **V** 2026-12-27
- `GetChallengeList` has fewer fields: Name, UId, FileName, Environnement, Author, GoldTime, CopperPrice. ([methods]) Ask 500 at a time. **V** 2026-12-27
- The list may change between two parts: a track removed at that moment shifts the others, and one of them is in neither part, while the total looks right. **V** 2026-12-30 Start each part with the last track of the one before, and begin again when it is another track. After `RemoveChallenge`, wait for its answer before reading the list.
- For author times, call `GetChallengeInfo(file)` once per track and keep the answer. On a large list, pause about 50 ms between calls. **V** 2026-12-28
- `Name` has colour codes. `Author` is a login.

## Adding and removing tracks

1. `WriteFile("Challenges/…/name.Challenge.Gbx", base64)`: the path is relative to Tracks. The file must fit in one request, about 380 KB once encoded. ([methods], [gbxremote]) For a bigger file, write it on disk yourself.
2. `CheckChallengeForCurrentServerParams(file)`, then `AddChallenge` (end of the list) or `InsertChallenge` (just after the current one). ([methods])
3. `SaveMatchSettings("MatchSettings/….txt")`.

`RemoveChallenge(file)` takes a track out of the list, the file stays on disk. ([methods]) Read the track's UId in the file before adding it, to refuse a track already there under another name: see [chapter 8](08-gbx.md).

## Time limits in Time Attack

- `SetTimeAttackLimit(ms)`, 0 for none. **It never changes the race that is running**, only the next one. Changed from 90 to 200 s after 20 s of race, the race still ended at 92.9 s. The game clock shows the old limit too. **V** 2026-12-29
- The race ends about 3 s after the limit. **V** 2026-12-29
- So an "add 10 minutes" command cannot use this setting. Set no limit, keep your own clock in the controller, draw it, and call `NextChallenge` at the end. **V** 2026-12-29

## The 4-hour limit

In Time Attack with no limit, an empty server changes track by itself after **4 h 00**. Seen many times. **V** 2026-12-27 to 2026-12-29

| Tried | Result |
|---|---|
| `SetTimeAttackLimit` of 24 h | no effect |
| `ChallengeRestart` | the count starts again from 0 |
| `ManualFlowControlEnable(true)` | the change is held at the transition `Play -> Podium`, 10 minutes in the test. If the controller dies, the server is stuck |
| one player on the track, even motionless | no change at 4 h, one case |
| only spectators | not tested |

**V** 2026-12-29. Simple cure: when nobody is driving, restart the track at 3 h 50.

## Game modes

`SetGameMode(n)`: 0 Rounds, 1 Time Attack, 2 Team, 3 Laps, 4 Stunts, 5 Cup. It applies from the next track or restart. ([methods]) The settings below too, except the custom points.

| Mode | Settings | Notes |
|---|---|---|
| Time Attack | `SetTimeAttackLimit`, `SetTimeAttackSynchStartPeriod` | everyone drives alone, best time counts |
| Rounds | `SetRoundPointsLimit`, `SetRoundCustomPoints(points, relaxed)`, `SetUseNewRulesRound`, `SetRoundForcedLaps` | everyone starts together, points by place |
| Team | `SetTeamPointsLimit`, `SetMaxPointsTeam`, `SetUseNewRulesTeam` | the ranking returns the two teams |
| Laps | `SetNbLaps`, `SetLapsTimeLimit` | |
| Stunts | | TimeOrScore is a score |
| Cup | `SetCupPointsLimit`, `SetCupRoundsPerChallenge`, `SetCupNbWinners`, `SetCupWarmUpDuration` | Rounds over several tracks, then a final |

Common ones: ([methods])

- `SetFinishTimeout(ms)`: how long the others may drive after the first finish. 0 default, 1 adapts to the track. Important on long tracks.
- `SetAllWarmUpDuration(n)`: rounds in Rounds and Team, otherwise a number of gold medal times.
- `ForceEndRound()`: do not wait for the last ones. Rounds and Laps only.
- `SetDisableRespawn(true)`: no return to the checkpoint.
- `SetForceShowAllOpponents(n)`: override each player's choice.
- `ForceScores`: rewrite the scores in Rounds and Team, silently if SuperAdmin.
- `CheckEndMatchCondition()`: `Playing`, `ChangeMap` or `Finished`.
- `SetWarmUp(bool)`: start or end a warm-up now.

We have only run Time Attack for long. The rest of this section is read, not tried.

**Warm-up**: times made then do not count for the match. `BeginChallenge` has a `WarmUp` argument, and `GetWarmUp()` answers at any time. XAseco asks it at status 3 and 5. ([xaseco])

## Manual flow control

`ManualFlowControlEnable(true)` makes the server stop before each change of state and wait for `ManualFlowControlProceed()`. The callback `ManualFlowControlTransition` and `ManualFlowControlGetCurTransition()` name what is waiting. ([methods]) Works as described for `Play -> Podium`. **V** 2026-12-29. Powerful for matches, dangerous for a server left alone.

<!-- links -->
[methods]: https://www.gamers.org/tmf/docs/ListMethods.html
[xaseco]: https://github.com/esfomeado/xaseco-php8
[gbxremote]: https://github.com/esfomeado/xaseco-php8/blob/HEAD/includes/GbxRemote.inc.php
