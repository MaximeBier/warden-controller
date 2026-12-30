# 13. Pitfalls

One line each, with the chapter that explains it and its evidence.

**A new server**
- The account of the server is not yours, or you cannot play any more. [0](00-create-a-server.md#2-create-the-server-account)
- Port 2350 needs TCP **and** UDP. [0](00-create-a-server.md#7-open-the-ports)
- `NationsBlue.txt`, the list everyone copies, plays Rounds. [0](00-create-a-server.md#6-choose-the-tracks)
- A ladder limit above 50000 falls back without a registration. [0](00-create-a-server.md#coppers-and-ladder)
- A symbolic link in `GameData` crashes the server without a message. [0](00-create-a-server.md#several-servers-on-one-machine)

**Connection**
- Callbacks arrive between a request and its answer. [3](03-xmlrpc.md#transport)
- One emoji in a text and the server refuses the whole call. [7](07-text.md#characters)
- Nicknames can hold invalid UTF-8 and line breaks. [3](03-xmlrpc.md#values)
- Default passwords are `SuperAdmin`, `Admin`, `User`. The port must never face the Internet. [2](02-server.md#dedicated_cfgtxt)
- Documentation for ManiaPlanet or older versions lists methods that do not exist here. [3](03-xmlrpc.md#errors)
- Calls about a player who just left fail. Normal. [3](03-xmlrpc.md#errors)

**Tracks**
- Changing tracks is refused until status 4. [5](05-tracks-modes.md#change-in-progress)
- The time limit never changes during a race. [5](05-tracks-modes.md#time-limits-in-time-attack)
- Without a limit, an empty server changes track after 4 hours. [5](05-tracks-modes.md#the-4-hour-limit)
- `NbCheckpoints` is -1 until the track is loaded, and counts the finish. [5](05-tracks-modes.md#track-information)
- The server reorders its list when you choose a track. [5](05-tracks-modes.md#which-track-is-next)
- The field is spelled `Environnement`. [4](04-callbacks-players.md#list)

**Players**
- `PlayerFinish` with 0 means "placed at the start", and often comes twice. [4](04-callbacks-players.md#playerfinish-with-time-0)
- `PlayerInfoChanged` can come after the player left. [4](04-callbacks-players.md#player-state)
- The server lists itself among the players. [4](04-callbacks-players.md#player-state)
- `CheckpointIndex` is an order, not a place. [4](04-callbacks-players.md#checkpoints)
- A silent player may just be waiting: nothing is sent. [1](01-controller.md#what-it-cannot-do)
- Releasing a forced spectator too soon puts them back on the track. [4](04-callbacks-players.md#spectator-and-back)

**What you take over, you must give back**
- Manual chat routing with a dead controller: nobody can talk. [4](04-callbacks-players.md#taking-over-the-chat)
- Manual flow control with a dead controller: the server is stuck. [5](05-tracks-modes.md#manual-flow-control)

**Screen**
- The pages of the last server stay on the screen of who arrives. Empty the slots you do not fill. [6](06-manialinks.md#pages-and-slots)
- Layers less than 0.1 apart show through each other. [6](06-manialinks.md#depth)
- `z` is reversed between `pos` and `posn`. [6](06-manialinks.md#coordinates)
- Pictures: `http` only, cached by address, invisible if late. [6](06-manialinks.md#quad)
- `$o` on a style that is bold already makes it thin. [6](06-manialinks.md#label)
- `$z` after every nickname. [7](07-text.md#codes)
- The box of previous and best times cannot be hidden. [6](06-manialinks.md#the-games-own-interface)
- Substyles of ManiaPlanet may not exist: test. [6](06-manialinks.md#styles-that-work)
- A preview made outside the game proves nothing. Only a screenshot does. **V** 2026-12-27

**Files**
- `SaveCurrentReplay` freezes the server and writes in another folder. [9](09-trajectories.md)
- The period announced in a trajectory is wrong. [9](09-trajectories.md#reading-it)
- Empty block entries are not in the block count. [8](08-gbx.md#tracks)

**Services**
- Dedimania: account errors come as a text, refused times as warnings. [10](10-dedimania.md#protocol)
- Dedimania separates Time Attack and Rounds. [10](10-dedimania.md#rules-on-times)
- ManiaKarma: `Auth` registers the server for real. [11](11-services.md#maniakarma)
- A TMX name is not a login. [11](11-services.md#tmx-now-tmnf-x)
- A payment with an unclear result must not be sent again. [12](12-coppers.md#doing-it-safely)
