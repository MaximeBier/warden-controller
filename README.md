# Warden Controller

A server controller for TrackMania Nations Forever, built for RPG maps and designed to work with tmrpg.com.

Status: in service on several servers, and still changing often.

The full documentation, in French, is in [`docs/`](docs/README.md), with an index for AI tools in [`docs/llms.txt`](docs/llms.txt). A test fails when a command, a setting, a statistic or a version is missing there.

## What it does

- Records with all their checkpoints, the local ranking, and the records of tmrpg.com and Dedimania. One chat message covers all rankings.
- Nothing is lost when Warden restarts: runs in progress go on, and times waiting for tmrpg.com or Dedimania stay on disk until they are delivered.
- No time limit by default: the map changes only by a vote, or when somebody with the right to do so asks for it. With `time_limit`, a track lasts that many minutes, and `/extend` asks for more: at once for friends and admins, with a vote for others.
- `/compare` (`/c`, `/ztrack`): the run against any record, at each checkpoint. `/c 1` takes the first one on tmrpg.com, or on Dedimania when only that one has checkpoint times. The checkpoints of an RPG record come from the same run on Dedimania or in a TMX replay, also when the player drove it with another account. By default, the record just ahead of the player's own.
- `/gap`: six ways to show how far ahead or behind the run is, from a line above the race time to a table of the last checkpoints.
- `/cplive`: shows or hides Checkpoints Live, where everybody is on the map.
- `/cptms`: all records with all their checkpoints in one table, as times, sections or gaps.
- `/secrecs` or `/s`: the best time of each section, unfinished runs included. Only the route of the fastest run counts: sections far too fast for it are hidden once enough players agree on what is fast, never deleted, and moderators decide the rest.
- `/stats`: a menu of more than 40 statistics about you, the players, the tracks and the server. `/stats bob`, `/active`, `/topsums`, `/toprecs`, `/topplayed` and `/played` go straight to one of them. They count the tracks of this server, or of all.
- `/donate`, when the server allows it: gives coppers to its account. `/topdons` shows who gave the most.
- `/afk`: tells everybody you are away and makes you a spectator, free to come back.
- `/chatlog`: the last lines of the public chat.
- `/logs`, for the master admin: commands, votes, arrivals, changes of map and problems of the last 30 days, with filters. Private messages and passwords are never kept.
- `/help` lists every command in sub-menus. A click runs it, after asking for the player, the track or the text it needs.
- Checkpoints Live: where everybody is, and spectators click a driver to watch them. `/w` takes it away, or adds the numbers of the server and its name. F7 hides every panel.
- A map list and a queue open to everybody (`/list`, `/juke`), and a vote to skip for everybody (`/skip`, F5, F6; `/next` skips at once for friends and admins).
- Three ranks: master admin, moderator and friend. The word `/admin` is not needed: `/kick` is the same as `/admin kick`. `/admin help` shows each player what they may do.
- Players see the panels and windows they know from XAseco. Looks are separate from the rules, so players will be able to choose others.
- Several game servers in one process, with the same players and records.
- A private web page with the logs, the chat and the players of every server, which can also add a track or lift a ban from afar: see `dashboard/`.
- A Discord bot, off by default: arrivals, personal bests and the chat in channels of their own for each server, everything else in a hidden one, and `/thisweek` and `/nextweek` for its owner, who also writes in the game from the channel of its chat. The game never waits for it.
- Import of an existing XAseco or PyXaseco database.
- A copy of the database every day, and a script that brings it to a Windows computer: see `deploy/`.

## Use

You need a recent stable [Rust](https://rustup.rs) to build it.

```sh
cargo build --release
cp warden.example.toml warden.toml   # then edit it
target/release/warden check
target/release/warden import backup.sql   # optional, MySQL dump of XAseco; a newer one can follow
target/release/warden
```

Run it under a service manager that starts it again when it ends: `/w relaunch` relies on it. `deploy/warden.service` is an example for systemd; it also gives the chat back to the game server after a crash. Only one controller at a time should look after a game server.

To send replays to tmrpg.com, Warden must run on the machine of the game server and be able to read its `Tracks` folder. Sending is off by default. Dedimania is off too. Reading its records needs an account; sending times is a separate setting, because a new controller needs the consent of Dedimania first.

## Code

| Folder | Role |
|---|---|
| `src/rpc` | Protocol of the dedicated server (GBXRemote 2) |
| `src/game` | All the rules, without any input or output |
| `src/ui` | What players see, one file per look |
| `src/store` | SQLite database, import |
| `src/services` | tmrpg.com, Dedimania, TMX |
| `src/discord` | The Discord bot |
| `docs` | What Warden does, for players and admins |
| `guide` | How the game server and its services behave, for who writes a controller. Nothing in it is about Warden |
| `src/server.rs` | Connects these parts for one game server |

`cargo test` plays the rules alone (`tests/rules.rs`), then the whole program against a stand-in for the game server, the sites (`tests/server.rs`) and Discord (`tests/discord.rs`).

## Versions

| Name | What it is |
|---|---|
| `main` | The version in service |
| `next` | The version being prepared |
| `v0.31` | The branch from which this version was built, kept as it was |

1. A change goes to `next` in a pull request, merged once its checks are green: format, clippy and all tests, and those of the dashboard when it is concerned.
2. A version starts with its number in `Cargo.toml` and its part in `docs/versions.md`, then a branch `v0.x` from `next`. GitHub tests and builds the programs there. A failed test gives no program.
3. The new program is tried on a copy of the database, then installed after a copy of the real one.
4. Once it is in service, `main` moves forward to it. Nothing is ever pushed there by force.

To go back, put the program of the version before in place. When the number of the database changed, `docs/versions.md` says how to bring it back.

## Discord

1. Make an application on https://discord.com/developers/applications. On its page "Bot", take the token with "Reset Token". Nobody else can use the bot, even if they add it to their server. Warden switches on by itself the right to read messages; if Discord refuses, it says so in its log: switch on "Message Content Intent" on the same page, then restart Warden.
2. Add `[discord]` to the configuration, see `warden.example.toml`, and restart Warden.
3. Run `deploy/warden-discord-token FILE` with the `token_file` of the configuration, then open the page it shows to add the bot to a server you own. Within a minute, Warden makes its channels there. It may see, write in and make channels, nothing more.

Each server that shows its chat has its own category, with channels for the arrivals, the personal bests and the chat, named after its key. They may be renamed and moved. What the owner writes in the one of the chat goes to the game after `[Discord]` and their name, always as words and never as a command. Nobody else can write there, and messages of others are not looked at.

Who sees the channels is up to the Discord server: without "View Channels" for @everyone there, only the roles that have it do, and Warden goes on. Members-only servers stay hidden from everybody but the owner of the bot. A channel that was deleted comes back at the next start of Warden.

## Logs

The main events go to the standard output. Everything else goes to `logs/warden.log`, next to the database: commands, records, votes, map changes, the panels sent, and how long each step took. Lines that start with `slow:` are steps that took too long. Old files are deleted. Passwords, private messages and the text of the chat are never written.

Change `level` under `[log]` (`info`, `debug` or `trace`), then `kill -HUP` the process: no restart is needed.
