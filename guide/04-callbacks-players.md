# 4. Callbacks and players

Callbacks arrive once `EnableCallbacks(true)` was called. All names start with `TrackMania.`. ([callbacks])

## List

| Callback | Arguments |
|---|---|
| `PlayerConnect` | Login, IsSpectator |
| `PlayerDisconnect` | Login |
| `PlayerChat` | PlayerUid, Login, Text, IsRegistredCmd |
| `PlayerManialinkPageAnswer` | PlayerUid, Login, Answer (integer) |
| `PlayerInfoChanged` | PlayerInfo: Login, NickName, PlayerId, TeamId, SpectatorStatus, LadderRanking, Flags |
| `PlayerCheckpoint` | PlayerUid, Login, TimeOrScore, CurLap, CheckpointIndex |
| `PlayerFinish` | PlayerUid, Login, TimeOrScore |
| `PlayerIncoherence` | PlayerUid, Login: the server found the time and the race inconsistent |
| `BeginRace`, `EndRace` | Challenge; Rankings, Challenge |
| `BeginChallenge` | Challenge, WarmUp, MatchContinuation |
| `EndChallenge` | Rankings, Challenge, WasWarmUp, MatchContinuesOnNextChallenge, RestartChallenge |
| `BeginRound`, `EndRound` | none |
| `StatusChanged` | StatusCode, StatusName |
| `ChallengeListModified` | CurChallengeIndex, NextChallengeIndex, IsListModified |
| `BillUpdated` | BillId, State, StateName, TransactionId |
| `VoteUpdated` | StateName (`NewVote`, `VoteCancelled`, `VotePassed`, `VoteFailed`), Login, CmdName, CmdParam |
| `ManualFlowControlTransition` | Transition |
| `ServerStart`, `ServerStop`, `Echo`, `TunnelDataReceived` | |

([callbacks]) The spelling `IsRegistredCmd` and `Environnement` are the real field names.

`BeginRace`/`EndRace` are the older pair and `BeginChallenge`/`EndChallenge` the Forever pair. Listen to one pair only. XAseco uses the second on TMF. ([xaseco])

PlayerUid 0 is the server itself: ignore its chat lines and its finishes. ([xaseco]) **V** 2026-12-27

## Player state

`SpectatorStatus` and `Flags` pack several digits in one integer. ([methods])

```
SpectatorStatus = Spectator + 10 × TemporarySpectator + 100 × PureSpectator + 1000 × AutoTarget + 10000 × CurrentTargetId
Flags           = ForceSpectator(0,1,2) + 10 × IsReferee + 100 × IsPodiumReady + 1000 × IsUsingStereoscopy
                + 10000 × IsManagedByAnOtherServer + 100000 × IsServer + 1000000 × HasPlayerSlot
```

- Spectator: `SpectatorStatus % 10 != 0`. ([xaseco]) **V** 2026-12-27
- Watched player: `SpectatorStatus / 10000`, a PlayerId, 255 for nobody. **V** 2026-12-29. `PlayerInfoChanged` is not enough to follow the target: read `GetPlayerList` again from time to time. **V** 2026-12-29
- The server appears in some lists as a player: skip the entries where `Flags / 100000 % 10 != 0`. **V** 2026-12-27
- `OnlineRights` in `GetDetailedPlayerInfo`: 0 for a Nations account, 3 for a United account. ([methods])
- Zone: `Path`, such as `World|France|…`. Skins: `Skins[]`. Ladder: `LadderStats`. ([methods]) **V** 2026-12-27
- `GetDetailedPlayerInfo` gives the **IP address**. Do not store or show it without a reason. ([methods])

`PlayerInfoChanged` can arrive **after** `PlayerDisconnect`: creating a player on that message leaves ghosts in your list. Only `PlayerConnect` and the first `GetPlayerList` create players. **V** 2026-12-29 (77 such messages in the logs)

### Spectator and back

`ForceSpectator(login, 1)` then `ForceSpectator(login, 0)` moves somebody to the spectators and leaves them free to return. Released one second later, some stayed on the track. Wait for the `PlayerInfoChanged` that says "spectator", then release. **V** 2026-12-29

## Chat

- A line starting with `/` is not shown to the other players. It still reaches the controller: this is how `/commands` work. **V** 2026-12-27
- `Ignore(login)` mutes a player. The controller no longer receives their normal lines either, so it cannot answer "you are muted" to each message. Seen on one case, 2026-12-27: **V**, to confirm.
- A private message is `ChatSendServerMessageToLogin`. The game has no concept of private chat.

### Taking over the chat

`ChatEnableManualRouting(true, true)` stops the server from sending chat lines to anybody. The controller receives them, then calls `ChatForwardToLogin(text, sender, logins)`; an empty login list means everybody. Use it to add a rank before a name, or to let each player hide somebody. ([methods]) **V** 2026-12-28

**If the controller dies, the chat stays silent**: nobody forwards the lines any more. Call `ChatEnableManualRouting(false, false)` when stopping, also after a crash, from the supervisor if needed. **A**, it follows from the description of the method.

## Checkpoints

`PlayerCheckpoint` gives the time since the start, the lap, and `CheckpointIndex`.

- The index counts the checkpoints **in the order the player crossed them**, from 0. It does not name a block. On a track where checkpoints can be taken in any order, index 3 may be a different place for each player. ([callbacks]) **V** 2026-12-29
- The finish is the last checkpoint: `PlayerCheckpoint` for it, then `PlayerFinish` with the same time. ([xaseco]) **V** 2026-12-27
- A track with *n* checkpoint blocks to cross has `NbCheckpoints = n + 1`, finish included. **F** 2026-12-29 (50 tracks of 50)
- Two real checkpoints can be 11 minutes apart on long tracks: silence does not mean the player left. **V** 2026-12-29

## PlayerFinish with time 0

`PlayerFinish` with 0 does not mean "gave up". The server sends it each time it puts a car on the start line. **V** 2026-12-29, measured in logs:

| After | First message | Doubled within 2 s |
|---|---|---|
| joining | 6.6 s (median) | 20 of 69 |
| a new track | 3.7 s (median) | 28 of 65 |
| a restart by the player | at once, one | |
| a real finish | 1.1 to 1.8 s | |

So it is a good "this player is now at the start" signal. To count attempts, ignore one that comes less than 2 s after the previous.

### When the car leaves the start

No callback tells it, nor a return to a checkpoint. Reading the positions costs a freeze, see [chapter 9](09-trajectories.md#cost), so count from the `PlayerFinish` with 0 instead. After three restarts of one player on one track, the car moved 2.7 to 3.5 s later and was out of the start block 4.1 to 4.9 s later. **V** 2026-12-29, positions read every 0.3 s; the border of the block is worked out from the grid of 32 m.

This does not tell a player who drives from one who stays on the line.

## Validating a time

The server is trusted for the time, not for the list of checkpoints your controller holds: you may have missed the start of the run. What XAseco checks, and what works: ([xaseco]) **V** 2026-12-27

1. Index 0 opens a new run and clears the old one.
2. Each next index must be the previous plus one, with a time that does not go down.
3. At the finish: time above 0, last checkpoint equal to the final time, number of checkpoints equal to `NbCheckpoints`.
4. If the list is incomplete, keep the time but look for its checkpoints in the ranking, below.

In Laps, and in Rounds with several laps, count per lap. **A**

The game is deterministic: the same inputs give the same run, which is how a replay is validated. It says nothing about how the inputs were made, nor whether the game ran slowly. ([donadigo])

### Recovering after a restart

`GetCurrentRanking` holds, for every player since the track began, `BestTime` and `BestCheckpoints`. A controller that was down can read there the best time it missed. ([methods]) **V** 2026-12-29. It only has the best run, and a record you deleted on purpose is still in it: do not import it again.

<!-- links -->
[methods]: https://www.gamers.org/tmf/docs/ListMethods.html
[callbacks]: https://www.gamers.org/tmf/docs/ListCallbacks.html
[xaseco]: https://github.com/esfomeado/xaseco-php8
[donadigo]: https://donadigo.com/tmx1
