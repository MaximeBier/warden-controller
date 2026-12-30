# 1. What a controller is

## Role

The dedicated server runs races: it accepts players, loads tracks, times runs, ranks people and shows a podium. It has no records, no menus, no `/commands`, no memory of who came yesterday. A **controller** is a separate program that connects to the server's XML-RPC port and adds all of that. XAseco, PyXaseco and Trakman are controllers. ([xaseco], [trakman], [pyxaseco])

```
 players ──game protocol──> dedicated server ──XML-RPC, local──> controller ──> database
                                                                     │
                                                                     └──HTTP──> Dedimania, ManiaKarma, TMX
```

The players never talk to the controller. Everything goes through the server:

| Direction | How |
|---|---|
| Player to controller | a chat line (callback `PlayerChat`), a click (callback `PlayerManialinkPageAnswer`) |
| Controller to player | a chat message, a ManiaLink page drawn over the race |
| Race to controller | callbacks: checkpoint, finish, track change |
| Controller to race | methods: next track, kick, limits, options |

([methods], [callbacks])

## What it cannot do

- See the car. No callback gives position, speed or inputs. The only way is a replay, see [chapter 9](09-trajectories.md). ([callbacks])
- Run code on the player's computer. ManiaLinks in TMF have no script. **V** 2026-12-29
- Know what a motionless player does: the server stays silent, 42 minutes in one case. **V** 2026-12-29
- Tell which checkpoint was crossed. It gets an order number only, see [checkpoints](04-callbacks-players.md#checkpoints). ([callbacks]) **V** 2026-12-29

## A minimal controller

1. Connect, read the greeting, authenticate as SuperAdmin, enable callbacks. See [chapter 3](03-xmlrpc.md).
2. Wait until the server reports status 4, running.
3. Read the state: version, options, track list, current track, players, current ranking.
4. Loop: read callbacks, update the state, send what changed.
5. On every start, rebuild the state from the server. Never assume the controller saw everything.

## Design advice

These come from running a controller on live servers and from reading older ones.

- **One owner for the state.** One task receives callbacks and holds the state. Web requests and disk writes run elsewhere and send their result back. XAseco does it all in one loop with a pause of up to 0.2 s, so a slow web site stalls the game messages. ([xaseco])
- **Write a time the moment it is made**, before announcing or sending it anywhere. Sending at the end of the track is fine, keeping it only in memory until then loses it. **V** 2026-12-27
- **Survive a restart in the middle of a race.** Keep the checkpoints of the current run on disk too, or recover the time from `GetCurrentRanking`, see [chapter 4](04-callbacks-players.md#recovering-after-a-restart).
- **Group calls** with `system.multicall`. Thirty pages sent one by one took up to 1,231 ms. **V** 2026-12-29
- **Send a page only when it changed.** Keep the last page sent for each player and each slot.
- **Remove what you took over when you stop.** Manual chat routing and manual flow control leave the server silent or stuck if the controller dies. See [chapter 13](13-pitfalls.md).
- **Identify players by login**, never by nickname, which changes and can hold broken text.
- **Identify tracks by UId**, never by name or file name.
- **Expect services to be down.** They are run by volunteers. A dead service must cost nothing but its own panel.

## Existing controllers

| Name | Language | Licence | Note |
|---|---|---|---|
| [XAseco][xaseco] | PHP, MySQL | GPL 2 | the reference for a decade, its habits are what players expect |
| [PyXaseco][pyxaseco] | Python | GPL 3 | a rewrite in the spirit of XAseco |
| [Trakman][trakman] | TypeScript, PostgreSQL | MIT | modern, readable, the easiest code to learn from |

The licence matters: code taken from a GPL project makes yours GPL. Reading it to learn how the server behaves does not. **A**, this is not legal advice.

<!-- links -->
[methods]: https://www.gamers.org/tmf/docs/ListMethods.html
[callbacks]: https://www.gamers.org/tmf/docs/ListCallbacks.html
[xaseco]: https://github.com/esfomeado/xaseco-php8
[pyxaseco]: https://github.com/nilakite2/PyXaseco
[trakman]: https://github.com/lythx/trakman
