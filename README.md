# Warden Controller

A server controller for TrackMania Nations Forever, built for RPG maps and designed to work with tmrpg.com.

Status: in service on several servers, and still changing often.

The full documentation, in French, is in [`docs/`](docs/README.md), with an index for AI tools in [`docs/llms.txt`](docs/llms.txt). A test fails when a command, a setting, a statistic or a version is missing there.

## What it does

**Times**

- Local records with all their checkpoints, next to those of tmrpg.com, Dedimania and TMX. One chat message covers all rankings.
- `/compare` (`/c`): the run against any record, at each checkpoint. By default, the record just ahead of the player's own. The checkpoints of an RPG record come from its replay on tmrpg.com or TMX, or from the same run on Dedimania.
- `/cptms`: all records with their checkpoints in one table, as times, sectors or gaps.
- `/secrecs` (`/s`): the best time of each sector, unfinished runs included, for each route of the track. A player hides their own times, a moderator those of anybody, and nothing is deleted.
- `/best-cps` (`/bcp`): how soon each player reached each checkpoint, unfinished runs included, for each route of the track.
- `/leaderboard` (`/lb`): the players by points, average rank, top 3, tracks finished or tracks cleared, on tmrpg.com or on the server.
- `/cleared`: the tracks where a player is close enough to the world record of tmrpg.com, a goal for the long run. `/list notcleared` shows those that are left.
- `/stats`: more than 40 statistics about you, the players, the tracks and the server.

**Tracks**

- No time limit by default: the track changes only by a vote, or when somebody with the right to do so asks for it. With `time_limit`, it lasts that many minutes, and `/extend` asks for more.
- `/list` and `/juke`: the tracks and the queue, open to everybody. `/skip` starts a vote, answered with F5 and F6.
- `/week`: a track of the week, with its own ranking and winners.
- `/karma`: votes for the track, shared with ManiaKarma if you want.

**On the screen**

- The panels and windows players know from XAseco, in the theme they choose with `/w theme`. `/w edit` moves, resizes or hides each of them, for good or only while driving, and F7 hides them all.
- Checkpoints Live shows where everybody is on the track, and Gap History the last gaps of the driver you watch. Server switch leads to the other open servers.
- `/help` lists every command in sub-menus. Click one to run it: it asks for the player, the track or the text it needs.

**For the admins**

- Three ranks: master admin, moderator and friend. `/kick` is the same as `/admin kick`, and `/admin help` shows each of them what they may do.
- `/link`: several accounts of one player count as one in the records and statistics. Nothing is merged, and `/unlink` takes it back.
- `/logs`: commands, votes, arrivals, changes of track and problems of the last 30 days, or as many days as you set. Private messages and passwords are never kept.
- Several game servers in one process, with the same players and records.
- Nothing is lost when Warden restarts: runs in progress go on, and times waiting for a site stay on disk until they are delivered.
- A private web page to follow the servers and look after them from afar: see [`dashboard/`](dashboard/README.md).
- `/shuffle` puts the tracks in a new random order.
- A Discord bot, off by default.
- Donations in coppers with `/donate`, off by default. Payments with `/pay`, which asks before it sends anything.
- Import of an XAseco or PyXaseco database, and a copy of the database every day.

## Use

You need Linux and a recent stable [Rust](https://rustup.rs) to build it.

```sh
cargo build --release
cp warden.example.toml warden.toml   # then edit it
target/release/warden check
target/release/warden import backup.sql   # optional, MySQL dump of XAseco; a newer one can follow
target/release/warden
```

`warden help` lists the other commands. Every setting is explained in [`docs/reglages.md`](docs/reglages.md).

Run it under a service manager that starts it again when it ends: `/w relaunch` relies on it. `deploy/warden.service` is an example for systemd; it also gives the chat back to the game server after a crash. Only one controller at a time should look after a game server. Its XML-RPC port and the database must never be open to the Internet.

To send replays to tmrpg.com, Warden must run on the machine of the game server and be able to read its `Tracks` folder. Sending is off by default. Dedimania is off too. Reading its records needs an account; sending times is a separate setting, because a new controller needs the consent of Dedimania first.

## Code

| Folder | Role |
|---|---|
| `src/rpc` | Protocol of the dedicated server (GBXRemote 2) |
| `src/game` | All the rules, without any input or output |
| `src/ui` | What players see: panels, windows and themes |
| `src/store` | SQLite database, import |
| `src/services` | tmrpg.com, Dedimania, TMX, ManiaKarma |
| `src/discord` | The Discord bot |
| `src/server.rs` | Connects these parts for one game server |
| `dashboard` | The web page, a program of its own that only reads the database |
| `deploy` | systemd service, daily copy to a Windows computer, token of the bot |
| `tools` | Scripts for studies made beside the game, not needed to run Warden |
| `docs` | What Warden does, for players and admins, in French |
| `guide` | How to create a game server, and how it and its services behave, for anyone who writes a controller, in English. Nothing in it is about Warden |

`cargo test` plays the rules alone (`tests/rules.rs`), then the whole program against a stand-in for the game server, the sites (`tests/server.rs`) and Discord (`tests/discord.rs`).

## Versions

| Name | What it is |
|---|---|
| `main` | The version in service |
| `next` | The version being prepared |
| `v0.x` | One branch for each version, from which it was built, kept as it was |

1. A change goes to `next` in a pull request, merged once its checks are green: format, clippy and all tests, and those of the dashboard when it is concerned.
2. A version starts with its number in `Cargo.toml` and its part in `docs/versions.md`, then a branch `v0.x` from `next`. GitHub tests and builds the programs there. A failed test gives no program.
3. The new program is tried on a copy of the database, then installed after a copy of the real one.
4. Once it is in service, `main` moves forward to it. Nothing is ever pushed there by force.

To go back, put the program of the version before in place. When the number of the database changed, `src/store/back-N.sql` brings it back by one, and a test makes sure of it.

## Discord

The bot posts the arrivals, the personal bests and the chat of each server in their own channels, and everything else in a hidden one. Its owner can write in the game from the chat channel, and with `members_write` so can everybody who sees it. What they write is always a message, never a command. The bot also has commands, for its owner alone, to change the track, restart it, kick a player or relaunch Warden. The game never waits for it.

1. Make an application on https://discord.com/developers/applications. On its page "Bot", take the token with "Reset Token".
2. Add `[discord]` to the configuration, see `warden.example.toml`, and restart Warden.
3. Run `deploy/warden-discord-token FILE` with the `token_file` of the configuration, then open the page it shows to add the bot to a server you own. Warden makes its channels there.

The bot may see, write in and make channels. With `roles`, which lets members choose the servers they see, or `members_write`, it also needs "Manage Roles". Nothing more. If the log says that Discord refuses the right to read messages, switch on "Message Content Intent" on the page "Bot", then restart Warden.

The rest is in [`docs/discord.md`](docs/discord.md).

## Logs

The main events go to the standard output. Everything else goes to `logs/warden.log`, next to the database: commands, records, votes, map changes, the panels sent, and how long each step took. Lines that start with `slow:` are steps that took too long. Old files are deleted. Passwords, private messages and the text of the chat are never written.

Change `level` under `[log]` (`info`, `debug` or `trace`), then `kill -HUP` the process: no restart is needed.

## Taking part

Bugs and ideas are welcome as issues, in English or French. [`CLAUDE.md`](CLAUDE.md) has the rules for a change, whoever writes it: much of Warden is written with Claude Code.

Please keep player data, logins and passwords out of issues, logs included. Ask the sites before you turn on the settings that need their agreement: `docs/reglages.md` says which.

## License

Copyright (C) 2026 MaximeBier.

Warden is free software under the [GNU General Public License](LICENSE), version 3 or any later one, without any warranty. The font of the dashboard, in `dashboard/assets`, has [its own licence](dashboard/assets/FONT-LICENSE).

Warden has nothing to do with Nadeo or Ubisoft. No code of XAseco or PyXaseco is in it, only their behaviour and the places and colours players know.
