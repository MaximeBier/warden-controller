# 14. Open questions

Remove a line when the answer is written, with its evidence, in the right chapter.

## To check in the game

| # | Question | How | Chapter |
|---|---|---|---|
| 1 | Do the 4 hours pass if only **spectators** are there? Does one motionless driver always prevent the change? | leave a spectator alone for 4 h | [5](05-tracks-modes.md#the-4-hour-limit) |
| 2 | Is the trace of `SaveCurrentReplay` still there during the **podium**? | save at `EndRace` | [9](09-trajectories.md#what-savecurrentreplay-keeps) |
| 3 | Does a player who leaves and **comes back** keep one trace? | drive, reconnect, drive, save | [9](09-trajectories.md#what-savecurrentreplay-keeps) |
| 4 | Do players **feel** the freeze of 60 to 140 ms? | ask while saving | [9](09-trajectories.md#cost) |
| 5 | Does `VehicleNetQuality` decide between 61 and 17 bytes? | same server, both values | [9](09-trajectories.md#two-sample-formats) |
| 6 | Which parts of `<custom_ui>` act in **Rounds** and on the score table? What does `global` do? | each one off, one screenshot | [6](06-manialinks.md#the-games-own-interface) |
| 7 | **Rounds, Team, Laps, Cup** and warm-up: order of callbacks, checkpoints over several laps, points | a full match with two players | [5](05-tracks-modes.md#game-modes) |
| 8 | When does the fee of **`Pay`** leave the account of the server, and how much is it for larger amounts? Can a server without coppers send a bill? What fee does it pay for larger bills than 20? | `GetServerCoppers` before, right after, then every minute, with nothing else paid | [12](12-coppers.md) |
| 9 | Does a player who unchecked **Download** in the launcher see the pictures of ManiaLinks? | never loaded picture | [6](06-manialinks.md#quad) |
| 10 | What makes the short **freezes when somebody joins**? The server is not the cause: custom cars are suspected | same player with and without a heavy car | [2](02-server.md#bandwidth-and-appearance) |
| 11 | Trigger of `StadiumCheckpointRingHRoad`, and of the dirt and grass checkpoints | a replay on a track that has one | [9](09-trajectories.md#from-points-to-checkpoints) |
| 12 | Does `Ignore` always keep the chat lines from the controller? | mute, type, read the log | [4](04-callbacks-players.md#chat) |
| 13 | Do `$l[https://…]` links open? | one in the chat, one in a label | [7](07-text.md#links) |
| 14 | What does `#join=` do when the server is **full**? Does the player come in as a spectator, or go back to the menu? | a server with one place, two players | [6](06-manialinks.md#links) |
| 15 | Do the pages of a server stay on **every** way to the next one: a link, the favourites, the list of servers? Does one `<manialinks>` with 25 empty `<manialink>` clear them all? What about `<custom_ui>`? | leave a clock on the screen, change server each way | [6](06-manialinks.md#pages-and-slots) |
| 16 | Does `SetChatTime(0)` take the whole **podium** away, or do 9 s stay? | change the track, nobody presses ready | [5](05-tracks-modes.md#life-of-a-track) |

## To check with documents or people

- [Chapter 0](00-create-a-server.md) on **Windows** and **at home**: nobody has followed it there from end to end. The creation of a Nations account in the game was read too, not tried.
- What does the server write when the master server **refuses its login**? Never seen.
- Does a track list work without `<ident>`?
- Is there a maximum length for the password of a server account?
- Is the deposit of a ladder server returned when it is unregistered?
- Dedimania: may times be sent in the middle of a track, and how often? Ask its author.
- A complete list of the styles and substyles of **Nations** Forever.
- The maximum size of a request and of a page as the server sees it, not as clients limit it.
- `AutoSaveValidationReplays`, `GetValidationReplay`: content and cost, never tried here.
- Two track files out of about 820 refer to a block name we cannot resolve.

## Not covered yet

- Referee mode, relay servers, tunnel data.
- Ladder: how points are given, and what the [server limits](00-create-a-server.md#coppers-and-ladder) change for each player.
- Forced mods, music and skins in practice.
- MediaTracker, track editing.
