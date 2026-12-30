# 3. XML-RPC

## Transport

Nadeo uses its own framing, named GBXRemote 2, instead of HTTP. All numbers are 32-bit little endian. ([gbxremote]) **V** 2026-12-27

1. Open a TCP connection to port 5000.
2. The server sends a size (11) then the text `GBXRemote 2`.
3. From then on, both sides send packets: `[size][handle][XML]`. The size counts the XML only.

| Handle | Meaning |
|---|---|
| high bit set, `0x80000000` and up | a request, chosen by you. The answer carries the same handle |
| high bit clear | a **callback** from the server |

Answers and callbacks arrive mixed on the same connection. While waiting for an answer, queue the callbacks you receive. **V** 2026-12-27

Limits:

- A request over 512 KiB minus 8 bytes is refused by the known clients. ([gbxremote])
- XAseco refuses answers above 4 MiB. ([gbxremote]) Allow at least 8 MiB if you read whole lists. **A**

## Start sequence

```
Authenticate("SuperAdmin", password)
EnableCallbacks(true)
GetStatus()            again until Code is 4
system.multicall([GetVersion, GetServerOptions, GetCurrentChallengeInfo, GetPlayerList, GetCurrentRanking, …])
```

Status codes: 3 `Running - Synchronization`, 4 `Running - Play`, 5 the end of a race. ([xaseco]) **V** 2026-12-27. Only 4 accepts everything. If you start in the middle of a podium, wait.

## Values

- Types: `int` or `i4`, `boolean`, `double`, `string`, `base64`, `array`, `struct`. A value with no type is a string. Arrays may be empty. **V** 2026-12-27
- Text is UTF-8, but **nicknames may hold broken UTF-8**. Decode with replacement, never fail. **V** 2026-12-27
- Optional parameters can be left out, but not skipped in the middle. **A**
- Many methods come in pairs, `X(login)` and `XId(playerId)`. Prefer the login: ids are reused. **A**
- Methods "ToLogin" accept several logins separated by commas. ([methods])

## system.multicall

One request, many calls: an array of `{methodName, params}`. Each item of the answer is either an array holding one value, or a fault struct. One failed call does not stop the others. ([methods]) **V** 2026-12-27

- A full batch answers in about 40 to 50 ms. **V** 2026-12-29
- Split a batch before the 512 KiB limit. The size that counts is the XML after escaping.
- The calls run in order. **A**

## Errors

A fault is a struct `{faultCode, faultString}`.

| Code | Text | Meaning |
|---|---|---|
| -1000 | `Change in progress.` | the track is changing. Wait for status 4. **V** 2026-12-29 |
| -1000 | `Login unknown.` and others | the player left between two messages. Normal, log it quietly. **V** 2026-12-27 |
| -506 | unknown method | this server does not have it. **V** 2026-12-29 |

`GetConnectionRates` and `ConnectFakePlayer`, found in documentation for other versions, do not exist on 2.11.26. **V** 2026-12-29. Call `system.listMethods()` to see the 232 methods that do, and `system.methodHelp(name)` for the text of each. ([methodscompare])

A character above U+FFFF, such as an emoji, makes the server refuse the **whole call**. Clean every text, see [chapter 7](07-text.md#characters). **V** 2026-12-29

## Current and next values

Many settings only apply when a track starts. Their getter returns `{CurrentValue, NextValue}`. ([methods]) The setter answers `true` at once and changes `NextValue` only. **V** 2026-12-29

## Methods by subject

The full reference is on [xaseco.org][methodscompare] and [gamers.org][methods]. This is a map of it. **S** = SuperAdmin only.

### Chat and notices

| Method | Use |
|---|---|
| `ChatSendServerMessage(text)` | to everybody, with no sender name |
| `ChatSendServerMessageToLogin(text, logins)` | to some |
| `ChatSendServerMessageToLanguage([{Lang, Text}], logins)` | the text of each player's language, the last one by default |
| `ChatSend…` | same family, with the server's name in front |
| `ChatEnableManualRouting(on, forwardServerMessages)` | the controller decides who reads what, see [chapter 4](04-callbacks-players.md#taking-over-the-chat) |
| `ChatForwardToLogin(text, sender, logins)` | speak for a player, under manual routing |
| `GetChatLines()` | the last 40 lines |
| `SendNotice…(text, avatarLogin, seconds)` | a bubble at the top of the screen |

### ManiaLinks

`SendDisplayManialinkPage(xml, timeout, hideOnClick)`, `…ToLogin(login, …)`, `…ToId(id, …)`, and `SendHideManialinkPage…`. A timeout of 0 keeps the page. See [chapter 6](06-manialinks.md).

### Players

| Method | Use |
|---|---|
| `GetPlayerList(max, from, 1)` | everybody. The third parameter asks for the Forever structure |
| `GetPlayerInfo(login, 1)` | one player |
| `GetDetailedPlayerInfo(login)` | zone, ladder, skins, account type, and the IP address |
| `Kick`, `Ban`, `BlackList` (**S**), `BanAndBlackList`, `Ignore`, `AddGuest` | each with its `Un…`, `Clean…`, `Get…List` |
| `ForceSpectator(login, 0/1/2)` | 0 free choice, 1 spectator, 2 player |
| `ForceSpectatorTarget(login, target, camera)` | camera -1 unchanged, 0 replay, 1 follow, 2 free |
| `SpectatorReleasePlayerSlot(login)` | a former player who watches still holds a player slot: free it |
| `ForcePlayerTeam(login, 0/1)` | team mode |

### Tracks

`GetChallengeList(max, from)`, `GetCurrentChallengeInfo()`, `GetNextChallengeInfo()`, `GetChallengeInfo(file)`, `AddChallenge(file)`, `InsertChallenge(file)`, `RemoveChallenge(file)`, `ChooseNextChallenge(file)`, `NextChallenge()`, `ChallengeRestart()`, `WriteFile(file, base64)`, `CheckChallengeForCurrentServerParams(file)`, and the `…List` and `…MatchSettings` variants. See [chapter 5](05-tracks-modes.md).

### Ranking and replays

`GetCurrentRanking(max, from)`, `GetCurrentRankingForLogin(login)`, `ForceScores([{PlayerId, Score}], silent)`, `SaveCurrentReplay(file)`, `SaveBestGhostsReplay(login, file)`, `GetValidationReplay(login)`, `AutoSaveReplays(on)` (**S**), `AutoSaveValidationReplays(on)` (**S**).

### Votes

`CallVote(xmlRequest)`, `CallVoteEx(xmlRequest, ratio, timeout, voters)`, `CancelVote()`, `SetCallVoteTimeOut(ms)`, `SetCallVoteRatios([{Command, Ratio}])`. A ratio of -1 disables one command. A timeout of 0 disables all built-in votes, from the next track on. Most controllers do that and run their own votes with buttons.

### Server

`GetServerOptions(1)` / `SetServerOptions(struct)`, `GetStatus()`, `GetVersion()`, `GetSystemInfo()`, `GetNetworkStats()` (**S**: traffic, uptime, loss per player), `SetMaxPlayers`, `SetMaxSpectators`, `GameDataDirectory()`, `GetTracksDirectory()`, `StopServer()` (**S**), `QuitGame()` (**S**).

### Between programs

- `Echo(a, b)` triggers the callback `Echo` for every XML-RPC client: a way for two controllers to talk, or to make a custom vote.
- `TunnelSendDataToLogin(login, base64)` and its callback carry data between relay servers. **A** for the use.

All of this section: ([methods]).

<!-- links -->
[methods]: https://www.gamers.org/tmf/docs/ListMethods.html
[methodscompare]: https://methods.xaseco.org/methodstmf.php
[xaseco]: https://github.com/esfomeado/xaseco-php8
[gbxremote]: https://github.com/esfomeado/xaseco-php8/blob/HEAD/includes/GbxRemote.inc.php
