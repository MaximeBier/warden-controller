# Warden Controller

A server controller for TrackMania Nations Forever, built for RPG maps and designed to work with tmrpg.com.

Status: first version under development. It is tested against a stand-in for the dedicated server, not yet on a real one.

## What it does

- Records with all their checkpoints, a local top 100, and the records of tmrpg.com and Dedimania. One chat message covers all rankings.
- Nothing is lost when Warden restarts: runs in progress go on, and times waiting for tmrpg.com or Dedimania stay on disk until they are delivered.
- No time limit. The map changes only by a vote, or when somebody with the right to do so asks for it.
- `/compare` (`/c`, `/ztrack`): the run against any record, at each checkpoint. `/c 1` takes the first one on tmrpg.com, or on Dedimania when only that one has checkpoint times. The checkpoints of an RPG record come from the same run on Dedimania or in a TMX replay, also when the player drove it with another account. By default, the record just ahead of the player's own.
- `/gap`: six ways to show how far ahead or behind the run is, from a line above the race time to a table of the last checkpoints.
- `/cptms`: all records with all their checkpoints in one table, as times, sections or gaps.
- `/secrecs`: the best time of each section, unfinished runs included. Only the route of the fastest run counts: sections far too fast for it are hidden once enough players agree on what is fast, never deleted, and moderators decide the rest.
- `/stats`: a menu of more than 40 statistics about you, the players, the tracks and the server. `/stats bob`, `/active`, `/topsums`, `/toprecs`, `/topplayed` and `/played` go straight to one of them.
- `/donate`, when the server allows it: gives coppers to its account. `/topdons` shows who gave the most.
- `/chatlog`: the last lines of the public chat.
- `/logs`, for the master admin: commands, votes, arrivals, changes of map and problems of the last 30 days, with filters. Private messages and passwords are never kept.
- `/help` lists every command in sub-menus. A click runs it, after asking for the player, the track or the text it needs.
- Checkpoints Live: where everybody is, and spectators click a driver to watch them. `/w` takes it away, or adds the numbers of the server and its name. F7 hides every panel.
- A map list and a queue open to everybody (`/list`, `/juke`), and a vote to skip for everybody (`/skip`, F5, F6; `/next` skips at once for friends and admins).
- Three ranks: master admin, moderator and friend. The word `/admin` is not needed: `/kick` is the same as `/admin kick`. `/admin help` shows each player what they may do.
- Players see the panels and windows they know from XAseco. Looks are separate from the rules, so players will be able to choose others.
- Several game servers in one process, with the same players and records.
- A private web page with the logs, the chat and the players of every server, which can also add a track or lift a ban from afar: see `dashboard/`.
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
| `src/server.rs` | Connects these parts for one game server |

`cargo test` plays the rules alone (`tests/rules.rs`), then the whole program against a stand-in for the game server and the sites (`tests/server.rs`).

## Logs

The main events go to the standard output. Everything else goes to `logs/warden.log`, next to the database: commands, records, votes, map changes, the panels sent, and how long each step took. Lines that start with `slow:` are steps that took too long. Old files are deleted. Passwords, private messages and the text of the chat are never written.

Change `level` under `[log]` (`info`, `debug` or `trace`), then `kill -HUP` the process: no restart is needed.
