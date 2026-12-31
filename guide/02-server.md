# 2. The dedicated server

This chapter says what each option does. To make a server from nothing, step by step, begin with [chapter 0](00-create-a-server.md).

The last version is 2.11.26, built 2011-02-21, for Windows and Linux. ([methodscompare]) It serves both Nations Forever and United Forever players on Stadium tracks. ([hub])

## Files

| Path | Content |
|---|---|
| `GameData/Config/dedicated_cfg.txt` | server configuration, XML |
| `GameData/Tracks/` | root of every track path. All names given to methods are relative to it |
| `GameData/Tracks/MatchSettings/*.txt` | playlist and game settings, XML |
| `GameData/Tracks/Replays/` | replays the server writes |
| `GameData/guestlist.txt`, `blacklist.txt` | loaded at start |
| `GameLog…txt`, `ConsoleLog…txt` | logs, in the folder `Logs` next to the program: one console log for each start, one game log for each login. **V** 2026-12-30 |

Challenges and match settings must stay under `GameData/Tracks`. ([readme]) On Linux the server expects UTF-8 file names. ([readme]) The place of replays is in [chapter 9](09-trajectories.md#how-to-get-one).

## Command line

| Option | Effect |
|---|---|
| `/dedicated_cfg=FILE` | configuration, relative to `GameData/Config` |
| `/game_settings=FILE` | match settings, relative to `GameData/Tracks` |
| `/internet` | connect to the master server and appear in the server list |
| `/lan` | local server, no account needed. **V** 2026-12-29 |
| `/nodaemon` | Linux: stay in the foreground, which a service manager needs |
| `/login=`, `/password=`, `/servername=`, `/serverpassword=` | override the configuration |
| `/forceip=`, `/bindip=` | public address, and address to listen on |
| `/autoquit` | exit instead of waiting when no track could be loaded |
| `/verbose_rpc`, `/verbose_rpc_full` | print the XML-RPC requests received: the best debugging tool |
| `/nologs` | no log files |
| `/loadcache` | reuse `checksum.txt`. Not with several servers in one folder |

Options are split on spaces, with no way to escape them: put names with spaces in the configuration file. ([readme])

## dedicated_cfg.txt

- `authorization_levels`: three accounts, `SuperAdmin`, `Admin` and `User`. **The default passwords are the level names**: change them. User only reads. Admin manages a running server. SuperAdmin also starts, stops and blacklists. ([readme])
- `masterserver_account`: the server's own login and password. One login per running server. A player's account works, but the player then cannot go online at the same time. ([readme]) How to create one: [chapter 0](00-create-a-server.md#2-create-the-server-account).
- `server_options`: name (**required**: without one the server stops at once, **V** 2026-12-27), comment, passwords, `max_players`, `max_spectators`, `ladder_mode`, vote timeout and ratio, `allow_challenge_download`, `autosave_replays`. ([readme])
- `system_config`: rates, ports, addresses. ([readme]) The rates are in **kilobits per second**: the file delivered with 2.11.26 says so (**F** 2026-12-30), and so does the description of `GetSystemInfo`. ([methods]) The readme says KBps, but it is older.

| Port | Default | Open to the Internet |
|---|---|---|
| `server_port` | 2350, TCP and UDP | yes |
| `server_p2p_port` | 3450, TCP | yes, for skins and tracks between players |
| `xmlrpc_port` | 5000, TCP | **never** |

Port numbers: ([readme]). The program listens on 2350 in TCP and UDP, and on 3450 in TCP only. With `xmlrpc_allowremote` at `False`, it listens on 5000 for the machine itself only. **V** 2026-12-30. The readme itself says security on the XML-RPC channel is weak and barely tested. Keep `xmlrpc_allowremote` to `False` and run the controller on the same machine, or through an SSH tunnel. ([readme])

The sample in the readme spells the download rate tag `connection_donwloadrate`. ([readme]) The file delivered with 2.11.26 has it right, `connection_downloadrate`. **F** 2026-12-30

## Match settings

A `<playlist>` with `<gameinfos>` (mode and limits), `<filter>` (`random_map_order`) and one `<challenge><file>…</file></challenge>` per track. ([readme]) Nadeo's own lists add the UId of the track, `<ident>…</ident>`, after the file. **F** 2026-12-30 `SaveMatchSettings(file)` writes it from the running server, and `LoadMatchSettings(file)` reads it back. ([methods]) Save it after each change to the track list, otherwise the change dies with the server. **A**

## The server list

- The name is cut at **75 bytes of UTF-8, colour codes included**. A Chinese character is 3 bytes. **V** 2026-12-29
- `SetServerName` works at once, no restart needed. **V** 2026-12-29
- Servers are sorted by number of players. The background is light grey, so white or pale names disappear. Names too long for the column are squeezed first, then cut. **V** 2026-12-29
- `SetServerComment` sets the description, at once. It takes line breaks, and 427 bytes were read back whole. The limit is not known. **V** 2026-12-31
- In the description, a `$l[tmtp://#join=LOGIN]` or `$l[tmtp://#addfavourite=LOGIN]` link does nothing. **V** 2026-12-31. The same address works from a [ManiaLink](06-manialinks.md#links).
- `SetHideServer(0|1|2)`: visible, hidden, or hidden from Nations players. ([methods])

## Who can come in

- `SetServerPassword` and `SetServerPasswordForSpectator`. ([methods])
- The **guest list** lets a player in even with no free slot and without the password. The **black list** refuses forever. The **ban list** is lost when the server stops (**A**). ([readme])
- `blacklist_url` loads a list from the web at start. ([readme]) A long-standing community list exists on gamers.org. ([xaseco])
- Nothing asks the controller before a player enters. To filter, read the login in `PlayerConnect` and kick. **V** 2026-12-27

## Bandwidth and appearance

- `SetVehicleNetQuality(0|1)`: fast or high. ([methods]) It seems to decide how detailed the recorded positions are, see [chapter 9](09-trajectories.md#two-sample-formats).
- `AllowChallengeDownload`: players may save the current track. ([methods])
- `EnableP2PUpload` and `EnableP2PDownload`: skins, avatars and horns travel between players through the server. ([methods]) Some players carry skins of 94 MB once unpacked, with 4096 × 4096 textures. **F** 2026-12-29. They are suspected, not proven, to cause short freezes when someone joins.
- `SetForcedMods`, `SetForcedMusic`, `SetForcedSkins`: replace what the players see and hear. A forced skin only touches players who connect afterwards. ([methods])

<!-- links -->
[methods]: https://www.gamers.org/tmf/docs/ListMethods.html
[methodscompare]: https://methods.xaseco.org/methodstmf.php
[readme]: https://www.gamers.org/tmf/docs/readme_dedicated.html
[hub]: https://www.gamers.org/tmf/
[xaseco]: https://github.com/esfomeado/xaseco-php8
