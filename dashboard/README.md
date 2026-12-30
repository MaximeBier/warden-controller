# Warden dashboard

A private web page for one person: the logs and the chat of every server of Warden, who is there, on which track, and what comes next. It can also act from afar, when that is turned on.

It is a program of its own. It reads the database of Warden and never writes there, so it can neither slow down nor stop the game. It works when Warden is stopped too, and with an older database without the chat and the live state: these parts then say so.

## Try it

```sh
cargo run --example demo -- /tmp/demo.db          # invented players; add a path to pretend to be Warden too
cp dashboard.example.toml dashboard.toml          # then set `database` and `data`
cargo run -- password
cargo run
```

Open `http://localhost:8080`. `cargo test` builds its databases with the files of `../src/store`, so a change there that breaks the dashboard shows at once.

## Code

| File | Role |
|---|---|
| `src/data.rs` | Everything read from the database |
| `src/nick.rs` | Colours of names and messages |
| `src/page.rs` | The pages |
| `src/manage.rs` | The forms, the tracks and the players |
| `src/docs.rs` | The documentation of `../docs`, at `/docs`, and the guide of `../guide`, at `/guide`. `cargo run --example docs -- FILE` makes one page of the first that needs nothing else |
| `src/characters.rs` | The special characters ticked in `/chars`, by kind, at `/characters`. `cargo run --example characters -- FILE CODES` makes one page of them |
| `src/act.rs` | From a form to the socket of Warden |
| `src/web.rs` | Addresses, headers, cookies |
| `src/auth.rs` | Password, sessions, wait after wrong passwords |
| `assets` | Style, script and font. Nothing comes from another site |

## Protection

- Only addresses of the same machine are listened to. A web server in front adds HTTPS.
- The password is kept as an Argon2id hash, sessions as hashes. A new password ends every session.
- After three wrong passwords, each visitor waits 5 s, then twice as long each time, up to 15 minutes.
- Every form carries a key of its session, and forms of other sites are refused. The page may load nothing from elsewhere and runs no script written in it.
- Names and messages are always text. Only their colours, bold and italic are kept.

## Install

1. Ports 80 and 443 (TCP) open. Nothing else: neither the database, nor XML-RPC, nor port 8080.
2. A user without rights, and a group that may read the database of Warden. The folder gives its group to the files SQLite creates there.

   ```sh
   groupadd --system warden-read
   useradd --system --no-create-home --shell /usr/sbin/nologin warden-dashboard
   chgrp warden-read DATA DATA/warden.db*
   chmod 2750 DATA
   chmod 640 DATA/warden.db*
   ```

   The folders above `DATA` must let the group through (`setfacl -m g:warden-read:x FOLDER`, or without it `chgrp warden-read FOLDER` and `chmod 710 FOLDER`). `warden.toml` holds passwords: it stays unreadable for the group.
3. The program in `/opt/warden-dashboard`, its configuration in `/etc/warden-dashboard/dashboard.toml`, and `deploy/warden-dashboard.service` in `/etc/systemd/system`.
4. `deploy/warden-dashboard-password` in `/usr/local/sbin`, executable. The owner runs `warden-dashboard-password` as root and types the password twice. The dashboard refuses to start before that, then opens by itself within a few seconds.
5. [Caddy](https://caddyserver.com) 2.11.9 or later, with `deploy/Caddyfile`. It gets a certificate of Let's Encrypt for the address of the machine and renews it by itself. These certificates last six days: Caddy must keep running, and port 80 or 443 must stay open.

## Actions

With a `[warden]` part in `dashboard.toml` and the same socket under `[dashboard]` in `warden.toml`, the page can also do a few things: write in the chat, add, queue or remove a track, extend, skip or restart one, run a command, warn, kick, mute or ban a player, give or take a rank, relaunch Warden. Without them, it only shows what happens.

- The dashboard sends one line to the socket. Warden runs it as a command typed in the game by this master admin: same rights, same messages to everybody, same `/logs`, with `(dashboard)` beside it. The database stays read-only here.
- Warden accepts a list of commands from there (`FROM_DASHBOARD` in `src/game/dashboard.rs`), and only in the name of a master admin. Passwords and private messages are not on it. The deletion of a record, and what ends the runs of the players there, is asked first.
- The socket is a file, never an address: nothing of it reaches the network. Its folder gives it the group that reads the database, so **this group can act as the master admin**. Nobody else than the dashboard belongs in it.
- Put the socket in the folder of the database (`DATA/warden.sock`), then restart Warden and the dashboard.
