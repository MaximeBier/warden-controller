# 10. Dedimania

Dedimania is the worldwide record database for TrackMania, independent of Nadeo, still running. For each track it keeps the best times made on all servers that report to it, 30 on an ordinary server. ([dedidoc]) **V** 2026-12-27

## Before you start

- **Ask first.** The documentation requires new controllers to contact its author, Slig, who gives the address and port to use. Do not use the port of another controller without telling him. ([dedidoc]) XAseco's configuration uses `http://dedimania.net:8002/Dedimania`. ([xaseco])
- The account is the game server's: its login, and its password **or** its community code. Prefer the community code: the traffic is plain HTTP, so whatever you send can be read on the way. ([dedidoc])
- Never test with invented times. There is no sandbox. **A**

## Protocol

XML-RPC over HTTP POST, `text/xml`, compressed with gzip in both directions, long keep-alive wanted. ([dedidoc]) Every request is one `system.multicall`:

```
[ dedimania.Authenticate({…}),
  the call or calls you need,
  dedimania.WarningsAndTTR() ]
```

- `Authenticate` in every request. ([dedidoc]) Fields: `Game` (`TMF`), `Login`, `Password`, `Tool` and `Version` (your controller), `Nation`, `Packmask` (`Stadium`), `PlayersGame` (true gives more fields). **V** 2026-12-27
- `WarningsAndTTR` last: this is where refusals of times are explained, the call itself may look fine. Log it. ([dedidoc]) **V** 2026-12-27
- A wrong account returns a **text**, not a fault. ([dedidoc])

## When to call what

| Moment | Call |
|---|---|
| A track begins | `CurrentChallenge(uid, name, environment, author, game, mode, serverInfo, maxRecords, players)`: announces it and returns the records |
| Every 4 minutes without another call | `UpdateServerPlayers(game, mode, serverInfo, players)`: stay listed as online |
| A player joins | `PlayerArrive(game, login, nickname, nation, team, ladder, isSpec, isOff)`: optional. Without it, nobody was listed among the players of a server that sent all the rest, on the public pages (**V** 2026-12-30). Its answer says the player's own `MaxRank`, and whether they are banned |
| A player leaves | `PlayerLeave(game, login)`: optional |
| A track ends | `ChallengeRaceTimes(uid, name, environment, author, game, mode, checkpoints, maxRecords, times)`: sends the best times and returns the new list |

([dedidoc])

- `mode`: the server's number, 1 for Time Attack.
- A record: `Login`, `NickName`, `Best`, `Rank`, `Checks` (all checkpoint times, finish included), `Vote`, and with `PlayersGame`: `Game`, `MaxRank`. ([dedidoc]) Some nicknames contain a line break. **V** 2026-12-27
- A time to send: `{Login, Best, Checks}`, sorted by `Best`. `Checks` may be an array, or a text with commas, which is far smaller. For equal times, the order in the list decides. ([dedidoc])

## Rules on times

Refused or not wanted: ([dedidoc])

- times under 6 s, and tracks with an author time under 8 s
- Rounds on a track with laps, when the number of laps was forced
- more than one lap in Laps mode; Stunts entirely

And in practice: send the complete list of checkpoints, the last equal to the time. No replay is needed for TMF. ([xaseco])

**Time Attack and Rounds are two rankings.** Laps goes with Time Attack, Cup with Rounds. ([dedidoc]) The answer of `CurrentChallenge` holds the ranking of the mode you announce. A server in Time Attack never sees the times made in Rounds. Dedimania agreed that any controller announces Rounds only to read these records, which its help page does not say. Announce Time Attack again in the same request.

## Reliability

- XAseco sends at the end of the track only. On a server with no time limit, that can be hours, and a restart loses everything. Put each new best time in a queue on disk, then send the queue at the end of the track, and again after a failure. A track played again has the same uid: compare the time of the run with the start of the race, not only the uid. **V** 2026-12-27
- The service may be slow or down. Give it a timeout, wait longer after each failure, show the last list you know. **V** 2026-12-27
- Whether times may be sent in the middle of a track is not documented: ask.

<!-- links -->
[dedidoc]: https://www.gamers.org/tmf/docs/ListDedimania.html
[xaseco]: https://github.com/esfomeado/xaseco-php8
