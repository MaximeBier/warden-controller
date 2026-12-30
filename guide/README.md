# TrackMania Nations Forever: a guide to servers and controllers

How to create a TMNF server, how it works from the outside, and how to write a program that drives it. First version, 29 December 2026. Not published.

**You only want a server of your own?** [Chapter 0](00-create-a-server.md) is enough, and needs no programming. The others are for controller developers.

TMNF is a 2008 game. Its official documentation is a handful of pages, and most of the practical knowledge lives in the source code of old controllers and in people's memory. This guide puts it in one place and says, for each point, how we know it.

## Contents

| Chapter | Read it to |
|---|---|
| [0. Creating a server](00-create-a-server.md) | go from nothing to a server that others can join |
| [1. What a controller is](01-controller.md) | understand what a controller is, and design one |
| [2. The dedicated server](02-server.md) | install, configure and start the dedicated server |
| [3. XML-RPC](03-xmlrpc.md) | talk to the server: protocol, limits, errors, methods by subject |
| [4. Callbacks and players](04-callbacks-players.md) | know what the server tells you, player states, chat, validating a time |
| [5. Tracks and game modes](05-tracks-modes.md) | change tracks, time limits, the 4-hour limit, game modes |
| [6. ManiaLinks](06-manialinks.md) | draw panels, windows and buttons in the game |
| [7. Text, colours and characters](07-text.md) | use colour codes, and know which characters the game can show |
| [8. Gbx files](08-gbx.md) | read track and replay files |
| [9. Trajectories](09-trajectories.md) | record and read what a car did, find checkpoints on a trajectory |
| [10. Dedimania](10-dedimania.md) | read and send worldwide records |
| [11. Other services](11-services.md) | use ManiaKarma, TMX and other services |
| [12. Coppers](12-coppers.md) | handle payments and donations |
| [13. Pitfalls](13-pitfalls.md) | avoid the traps, one line each |
| [14. Open questions](14-open-questions.md) | see what nobody has checked yet |
| [15. Sources](15-sources.md) | find the original documents, with their licences |

### Quick lookup

- *My server does not start, or nobody can join it*: [when it does not work](00-create-a-server.md#when-it-does-not-work)
- *The server refuses my call*: [errors](03-xmlrpc.md#errors) and [change in progress](05-tracks-modes.md#change-in-progress)
- *Where is the car?* No callback says it: [trajectories](09-trajectories.md)
- *Is this time valid?* [Validating a time](04-callbacks-players.md#validating-a-time)
- *The track changed by itself*: [the 4-hour limit](05-tracks-modes.md#the-4-hour-limit)
- *My text shows through a background*: [depth](06-manialinks.md#depth)
- *My message was refused*: [characters](07-text.md#characters)
- *The server froze for a moment*: [cost of a replay](09-trajectories.md#cost)

## How to read the evidence

Every claim ends with one of these marks. A mark at the end of a paragraph, a list introduction or a table covers all of it.

| Mark | Meaning |
|---|---|
| **V** 2026-12-29 | Verified by us on that date, on a live server or in the game (dedicated server 2.11.26). |
| **F** 2026-12-29 | Verified by us on files: real tracks and replays were read and compared. |
| [methods] | Read in the linked source. Not necessarily tried. |
| **A** | Assumed. Reasonable, but nobody checked. |

When a source and a test disagree, the test wins and the text says so.

## Rules for editing

1. Every new claim carries a mark. Add a link to the [sources](15-sources.md) for a new source.
2. When an open question gets an answer, write it in the right chapter, then remove it from the [open questions](14-open-questions.md).
3. No player name, login, IP address, password or key. No information about a particular private server.
4. Describe behaviour in your own words. Never paste code from a GPL project.
5. This guide covers documented interfaces and observed behaviour. No reverse engineering of the server program, and no game fonts or assets.

<!-- links -->
[methods]: https://www.gamers.org/tmf/docs/ListMethods.html
