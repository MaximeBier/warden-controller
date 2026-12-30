# 0. Creating a server

From nothing to a server your friends can join. For someone who never ran one, with or without a controller. Each step says what to do, why, and how to know that it worked.

We did it on Linux, on a rented machine, three times. **V** 2026-12-27 to 2026-12-28. We have not tried Windows, nor a server at home: what is said about them was read, and carries its source.

## What makes a server

| Piece | What it is | Step |
|---|---|---|
| A machine | a computer that stays on, reachable from the Internet | [1](#1-choose-the-machine) |
| A server account | a login and a password, only for the server | [2](#2-create-the-server-account) |
| The program | the *dedicated server* of Nadeo, free. The game itself is not needed | [3](#3-install-the-program) |
| A configuration | name, passwords, ports | [5](#5-fill-in-the-configuration) |
| A track list | the *match settings*: game mode, time limit, tracks | [6](#6-choose-the-tracks) |
| Open ports | two doors in the firewall | [7](#7-open-the-ports) |
| A controller, optional | a second program: records, menus, commands | [10](#10-add-a-controller) |

Follow the order. Most failures come from doing everything at once: here the program first runs alone (step 4), and goes online only when that works (step 8).

## 1. Choose the machine

| | Rented machine (VPS) | Your computer at home |
|---|---|---|
| Always on | yes | only when the computer is |
| Reachable | at once | the router must forward the ports |
| Your home address | stays private | is the address of the server |
| Cost | a few euros a month | nothing |

**A** for this table. For a server open to everyone, take the VPS. To play one evening with friends, home is enough.

- **The smallest offer is enough.** With 1,127 tracks in its list, the game server started in 8 s. **V** 2026-12-27. It uses about 20 MB of memory and less than 1 % of one core, measured with one player at most. **V** 2026-12-30
- **System**: Linux, 64 bits, with an Intel or AMD processor. The program dates from 2011 and still runs on Ubuntu 26.04. **V** 2026-12-27. An ARM machine cannot run it directly. **A**
- Windows works too, with `TrackmaniaServer.exe` in the same archive. ([readme], [informatiweb])

**Check**: you can open a terminal on the machine, for a VPS with `ssh`.

## 2. Create the server account

The server logs in to Nadeo's *master server* like a player does, so it needs an account. **Do not give it yours**: an account is used once at a time, and you could no longer play online while the server runs. ([readme]) The game then says "You are already connected". ([informatiweb])

There are two kinds, and this is where most people get lost:

| | Nations account | Server account of United |
|---|---|---|
| You need | the free game | the key of a United copy |
| Created | in the game | on the player page |
| Coppers | none | yes |
| Number | one new player account for each server | up to 10 logins for one key ([informatiweb]) |

Both can run a server for Nations players. Without United, take the first: you only lose [coppers](12-coppers.md). ([quickstart])

**Nations**, in the game: ([kcode], not tried by us)

1. In the launcher of the game: Configure, Profiles, allow several profiles.
2. Start the game, create a new profile, then a new online account with it.
3. Note its login and its password. This is the account of the server: never play with it.

**United**, on the [player page][playerpage]: **V** 2026-12-27

1. Log in with your **player** account.
2. Open "Dedicated servers". The page asks for your full United key, in capital letters.
3. Choose a login, a password and a place, then "Save this Server". The place is the zone where the server shows in the game, visible to everyone.

The old addresses `official.trackmania.com/tmf-playerpage` and `player.trackmania.com` are found in every tutorial. The first one leads to the page above. **V** 2026-12-30

- **Login**: short, in small letters. Players see it in the link that joins the server, and records sites know the server by it. Choose it for good. **A**
- **Password**: a new one, used nowhere else. It stays readable in a file of the server, and the records service Dedimania receives it without encryption, see [chapter 10](10-dedimania.md).

**Check**: the login is in the list of the player page, or the new account can go online in the game.

## 3. Install the program

The last version is `TrackmaniaServer_2011-02-21.zip`, the same for Windows and Linux. ([versions]) Nadeo's address still gives it: `http://files2.trackmaniaforever.com/TrackmaniaServer_2011-02-21.zip`. **V** 2026-12-27

Other downloads named "Trackmania server" are for the games of 2011 (ManiaPlanet) and 2020. They do not work with Forever.

On Ubuntu or Debian, as an administrator:

```sh
sudo apt update
sudo apt install unzip wget
sudo adduser --disabled-password --gecos "" tmnf
sudo -iu tmnf
```

Then, as the new user `tmnf`:

```sh
mkdir server && cd server
wget http://files2.trackmaniaforever.com/TrackmaniaServer_2011-02-21.zip
sha256sum TrackmaniaServer_2011-02-21.zip
unzip TrackmaniaServer_2011-02-21.zip
chmod +x TrackmaniaServer
```

**V** 2026-12-27 on Ubuntu 26.04.

- `sha256sum` prints the fingerprint of the file. Ours was `dd021f49c3d58d45ee09f333015bdb35b19243a38fa65f202ca8a88fb6550c0b`. **V** 2026-12-30. Another one means a broken or changed download.
- **No 32-bit library is needed**, whatever the tutorials say: the program is a 32-bit one, but carries all it needs. **V** 2026-12-30
- The user `tmnf` has no rights on the rest of the machine. **Never run the server as root.** `sudo -iu tmnf` makes you this user, `exit` brings you back.
- The archive has no folder of its own: unzip it in an empty one. **V** 2026-12-30

On Windows, unzip it in a simple folder such as `C:\tmserver`. ([informatiweb])

**Check**: `ls` shows `TrackmaniaServer` and a folder `GameData`. [Chapter 2](02-server.md#files) says what is where.

## 4. Start it alone

Before any account or port, see if the program runs, with the tracks of Nadeo. It only needs a name. Work on a copy of the configuration, so that the original stays there to compare:

```sh
cp GameData/Config/dedicated_cfg.txt GameData/Config/my_server.txt
chmod 600 GameData/Config/my_server.txt
nano GameData/Config/my_server.txt
```

Under `<server_options>`, write a name between `<name>` and `</name>`, then save (Ctrl+O, Enter) and leave (Ctrl+X). `chmod 600` keeps the other users of the machine from reading the passwords that will come. Then start:

```sh
./TrackmaniaServer /nodaemon /lan /dedicated_cfg=my_server.txt /game_settings=MatchSettings/Nations/NationsBlue.txt
```

**V** 2026-12-27. With the file as delivered, the server stops after 3 s and says `Server not started: no ServerName specified.` **V** 2026-12-27

`/lan` means "no Internet, no account". `/nodaemon` keeps it in front of you instead of leaving for the background. On Windows, put the same line, with `TrackmaniaServer.exe` and without `/nodaemon`, in a file `start.bat`. ([informatiweb])

**Check**: the text goes from `Starting TmForever` to `Play`, after the name of a track. Stop it with Ctrl+C. If it does not get there, see [when it does not work](#when-it-does-not-work): nothing that follows will repair it.

## 5. Fill in the configuration

Open `my_server.txt` again. Change these lines, and leave the rest:

| Where | What to write |
|---|---|
| `authorization_levels` | three **new passwords**. Keep the names `SuperAdmin`, `Admin` and `User`. As delivered, each password is the name of its level, and everybody knows it |
| `masterserver_account` | the login and password of step 2 |
| `validation_key` | United only: the last three characters of the key, needed for coppers. Otherwise empty ([quickstart], [informatiweb]) |
| `name` | the name in the server list, colour codes allowed: [chapter 7](07-text.md). 75 bytes at most, see [the server list](02-server.md#the-server-list) |
| `password`, `password_spectator`, under `server_options` | empty for a public server. This is the password players type to come in, not the one of the account |
| `max_players`, `max_spectators` | 32 and 32 as delivered |
| `hide_server` | 0 shows it in the list, 1 hides it, 2 hides it from Nations players (the file itself) |
| `packmask` | `stadium`, as delivered: tracks that Nations players can drive ([quickstart]) |
| `xmlrpc_allowremote` | `False`. Leave it |

- There are **three kinds of passwords** here, and mixing them up is common: the levels (for a controller), the account (for Nadeo), the entrance (for players).
- `openssl rand -hex 16` makes a good password for the levels. Nobody has to remember it.
- The file is XML: in a password, `&` is written `&amp;` and `<` is written `&lt;`. A password of letters and digits avoids the question.
- Do not use `/login=` and `/password=` on the command line: what is typed there stays in the history of the terminal, and shows in the list of programs.

[Chapter 2](02-server.md#dedicated_cfgtxt) explains the other settings.

**Check**: start it as in step 4. It must still reach `Play`: a mistake in the file shows here.

## 6. Choose the tracks

Skip this step to begin with the tracks of Nadeo, and keep `MatchSettings/Nations/NationsBlue.txt` in the commands that follow. For your own:

1. Take the files `.Challenge.Gbx` from [TMNF-X](https://tmnf.exchange), or from `GameData/Tracks` of your game.
2. Put them in a folder under `GameData/Tracks/Challenges/`. Outside of `Tracks`, the server does not find them. ([readme]) Simple file names, without accents or symbols, avoid trouble.
3. Copy `MatchSettings/Nations/NationsBlue.txt` to `MatchSettings/my_tracks.txt`, and replace its tracks with yours, one block each:

```xml
<challenge>
  <file>Challenges/my_folder/my_track.Challenge.Gbx</file>
  <ident>UID_OF_THE_TRACK</ident>
</challenge>
```

- `file` starts from `GameData/Tracks`. Nadeo writes `\` between folders, `/` works as well, under Linux too. **V** 2026-12-30
- `ident` is the identity of the track, written near the start of its file, after `ident uid=`: see [chapter 8](08-gbx.md). Nadeo's lists and ours all have it. The readme shows lists without it, and we did not try.

For many tracks, this writes the blocks. Save it as `list.py` in the folder `server`, run `python3 list.py`, and paste what it prints: (tried on files of TMNF-X, **F** 2026-12-30)

```python
import html, pathlib, re

tracks = pathlib.Path("GameData/Tracks")
for file in sorted(tracks.glob("Challenges/**/*.Gbx")):
    uid = re.search(rb'<ident uid="([^"]+)"', file.read_bytes())
    if uid:
        name = html.escape(file.relative_to(tracks).as_posix(), quote=False)
        print(f"<challenge><file>{name}</file><ident>{uid[1].decode()}</ident></challenge>")
```

**Change the mode too**: `NationsBlue.txt` plays Rounds, not Time Attack. **V** 2026-12-30

| Setting | Value |
|---|---|
| `game_mode` | 1 for Time Attack, everyone alone against the clock. The others are in [chapter 5](05-tracks-modes.md#game-modes) |
| `timeattack_limit` | the time on each track in **milliseconds**: `300000` is 5 minutes. `0` is no limit. **V** 2026-12-27 |
| `random_map_order` | 1 shuffles the list at each start |

The game can also write the whole file for you: create a server from its menu, choose the tracks, then "save match settings". The file is then in `GameData/Tracks/MatchSettings` of the game. ([readme]) Copy the tracks too, in the same folders.

With no limit and no controller, a track changes only when the players vote for the next one (`callvote_ratio`, half of them as delivered), or [after 4 hours when nobody drives](05-tracks-modes.md#the-4-hour-limit).

**Check**: start it as in step 4 with `/game_settings=MatchSettings/my_tracks.txt`. One of your tracks loads.

## 7. Open the ports

A port is a numbered door. All are closed but those you open:

| Port | For | Open |
|---|---|---|
| 2350, TCP **and** UDP | the game | yes |
| 3450, TCP **and** UDP | skins and tracks between players | yes |
| 5000, TCP | XML-RPC, the remote control of the server | **never** |

Whoever reaches port 5000 can try passwords until one opens your server. A controller runs on the same machine and does not need it open.

Under Linux, the program listens on 2350 in TCP and UDP, on 3450 in TCP only, and on 5000 for the machine itself only, as long as `xmlrpc_allowremote` is `False`. **V** 2026-12-30. The guides ask for UDP on 3450 as well, and opening it costs nothing. ([quickstart])

**On a VPS**, as the administrator again (`exit` leaves the user `tmnf`), with `ufw`: **V** 2026-12-27

```sh
sudo ufw allow OpenSSH
sudo ufw allow 2350
sudo ufw allow 3450
sudo ufw enable
sudo ufw status
```

**OpenSSH first**: without it, `enable` locks you out of your own machine. Then open a second terminal and connect, before closing the first one. Some hosts have one more firewall on their web site, with the same doors to open. **A**

**At home**, the router needs a *port forwarding* rule for 2350 and 3450, both protocols, to the computer of the server. Give this computer a fixed local address. ([quickstart]) If you play on the same computer, the game wants the same ports: give the server 2352 and 3452, and forward these. ([informatiweb])

**Check**: after step 8, from another machine. In PowerShell, `Test-NetConnection ADDRESS -Port 2350` must answer `True`, and the same with 5000 must answer `False`. It tests TCP only: for UDP, joining the server is the test. **V** 2026-12-27

## 8. Go online

Use `/internet` in place of `/lan`:

```sh
cd ~/server
./TrackmaniaServer /nodaemon /internet /dedicated_cfg=my_server.txt /game_settings=MatchSettings/my_tracks.txt
```

**Check**, in this order:

1. The text goes as below, in about 7 seconds. **V** 2026-12-30. No `OK` after `Identifying` means a wrong login or password. **A**
2. Type `tmtp://#join=LOGIN` in the address bar of your web browser, with the login of the **server**. The game starts and joins. **V** 2026-12-27. Use your player account.
3. Look for its name in the server list of the game, in the zone chosen in step 2. It can take a few minutes.
4. Ask a friend to join from another home. You alone prove nothing: at home, you may get in while the others cannot.

```
Autostart server on internet
Connecting to master server...
...OK
Identifying on master server...
...OK
URL: tmtp://#join=LOGIN
Starting server...
Loading challenge my_track.Challenge.Gbx (UID)...
...Load succeeds
Starting Match...
...Synchronization
...Play
```

The warning `You seem to be on a private network` appears behind any router, and stays when the ports are right. ([informatiweb], [quickstart])

The screen is empty, with no records and no menu: this is normal, a controller adds them. **V** 2026-12-27

## 9. Keep it running

Started by hand, the server stops when the terminal closes or when the machine restarts. Let the system do it. As the administrator, `sudo nano /etc/systemd/system/tmnf.service`, and write:

```ini
[Unit]
Description=TrackMania Nations Forever server
After=network-online.target
Wants=network-online.target

[Service]
User=tmnf
WorkingDirectory=/home/tmnf/server
ExecStart=/home/tmnf/server/TrackmaniaServer /nodaemon /internet /dedicated_cfg=my_server.txt /game_settings=MatchSettings/my_tracks.txt
Restart=on-failure
RestartSec=30

[Install]
WantedBy=multi-user.target
```

```sh
sudo systemctl daemon-reload
sudo systemctl enable --now tmnf
systemctl status tmnf
```

**V** 2026-12-27. `/nodaemon` is required here: without it, the system believes that the server has stopped. Stop the one of step 8 before.

| To | Command |
|---|---|
| see if it runs | `systemctl status tmnf` |
| read its last lines | `sudo journalctl -u tmnf -n 50`, or the files in the folder `Logs` next to the program. The times of the players are only there, in `GameLog`. **V** 2026-12-30 |
| restart it, after a change of configuration | `sudo systemctl restart tmnf` |

A restart sends everybody away: look who is there first.

On Windows, a shortcut to `start.bat` in the startup folder does part of it, once somebody has opened the session. **A**

**Check**: restart the machine, wait two minutes, and join. **V** 2026-12-27

Then **save two files elsewhere**: `my_server.txt` and `my_tracks.txt`, with your tracks. With them, the whole server can be made again on another machine. The first one holds passwords: keep it private.

## 10. Add a controller

Records, rankings, `/commands` and windows all come from another program, see [chapter 1](01-controller.md). [Existing ones](01-controller.md#existing-controllers) each have their own manual. What they all need:

- to run on the same machine, and to connect to `localhost`, port 5000;
- the name `SuperAdmin` and **its** password from step 5, not the one of the account;
- **your player login** as the administrator, not the one of the server;
- for most of them, a database (MySQL or MariaDB), never open to the Internet either;
- to be alone: two controllers on one server draw over each other. **A**

Start it after the server, and check that the server still works when it stops.

## Several servers on one machine

Each needs its own: **V** 2026-12-28

- **account**: one login for each running server;
- **folder**: a full copy, about 50 MB without many tracks. No symbolic links inside `GameData`, the server crashes on them without a message ([quickstart]);
- **ports**: for example 2360, 3460 and 5100 for the second one, all three changed in its configuration, the first two opened in the firewall;
- **name** and service file.

## Coppers and ladder

**Coppers** only exist on a United account. A new account has none, and some payments cost the server a little: send it a few with the messages of the game, see [chapter 12](12-coppers.md).

**Ladder points**: `ladder_serverlimit_min` and `ladder_serverlimit_max` say which players can win points. Everybody may use 0 to 50000. Higher values are brought back to 50000: tried with 60000, 70000, 80000 and 90000. **V** 2026-12-27

To go higher, the server must be registered on the player page, under "Ladder servers", with a deposit in coppers:

| Range | Deposit | Conditions |
|---|---|---|
| 0 to 60000 | 10,000 | public |
| 20000 to 70000 | 20,000 | public, 20 players at most, tracks of 20 s or more |
| 40000 to 80000 | 40,000 | public, 16 players at most, tracks of 30 s or more |
| 60000 to 90000 | 80,000 | public, 12 players at most, Rounds, tracks of 45 s or more |

Read on that page on 2026-12-27, we did not register. The last three also refuse "lol tracks". A server that breaks a rule goes back to 0 to 50000. The page does not say whether the deposit is returned.

## When it does not work

Always look at two things first: is the program running (`systemctl status tmnf`), and what are its last lines (`sudo journalctl -u tmnf -n 50`)?

| What you see | Likely cause | Evidence |
|---|---|---|
| `Server not started: no ServerName specified.` | the name of the server is empty | **V** 2026-12-27 |
| `Exec format error` | an ARM machine, or a system without support for 32-bit programs | **A** |
| `Permission denied` at start | `chmod +x` forgotten | **A** |
| `Segmentation fault` at start | the server cannot write in its folder: files made by root | [quickstart] |
| It stops with no message | a symbolic link in `GameData` | [quickstart] |
| It runs, but no track loads | wrong path in the match settings, or a track outside of `GameData/Tracks` | [readme] |
| Stops at `Identifying on master server` | wrong login or password, or the login already runs elsewhere, such as an old server | **A** |
| "can't join server" in the game | the server is off, or has never logged in | **V** 2026-12-27 |
| "You are already connected" | the server uses your player account | [informatiweb] |
| You get in, your friends do not | port forwarding: one protocol forgotten, or the wrong computer | **A** |
| Friends get in, but nobody finds it in the list | `hide_server`, another zone, or a pale name on the light list | **A** |
| The controller does not connect | wrong port, or the password of the account in place of the one of `SuperAdmin` | **A** |
| A setting came back after a restart | it was changed in the running server only: write it in the file too | **A** |
| The ladder limit is 50000 again | the server is not registered for more | **V** 2026-12-27 |
| A pasted password is refused in a terminal | Ctrl+V sent a hidden character: paste with a right click | **A** |

## Before you tell everyone

- The three passwords of the levels are changed.
- Port 5000 is closed, seen from another machine.
- The server does not run as root, and its configuration is readable by its user only.
- Its account is not yours, and its password is used nowhere else.
- Someone else got in from another home.
- It comes back by itself after a restart of the machine.
- The configuration and the track list are saved elsewhere.

<!-- links -->
[readme]: https://www.gamers.org/tmf/docs/readme_dedicated.html
[quickstart]: https://www.gamers.org/tmf/quickstart.html
[informatiweb]: https://us.informatiweb.net/tutorials/gaming/trackmania/trackmania-forever-create-a-server-with-xaseco.html
[kcode]: https://kcode.de/blog/615-hosting-a-dedicated-trackmania-nations-forever-server/
[playerpage]: https://players.trackmaniaforever.com/
[versions]: https://server.xaseco.org/versions.php
