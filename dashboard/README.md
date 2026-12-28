# Warden dashboard

A private web page for one person: the logs and the chat of every server of Warden, who is there, on which track, and what comes next.

It is a program of its own. It reads the database of Warden and never writes there, so it can neither slow down nor stop the game. It works when Warden is stopped too, and with a Warden that does not keep the chat or the live state yet: these parts then say so.

## Try it

```sh
cargo run --example demo -- /tmp/demo.db          # invented players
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
| `src/web.rs` | Addresses, headers, cookies |
| `src/auth.rs` | Password, sessions, wait after wrong passwords |
| `assets` | Style, script and font. Nothing comes from another site |

## Protection

- Only addresses of the same machine are listened to. A web server in front adds HTTPS.
- The password is kept as an Argon2id hash, sessions as hashes. A new password ends every session.
- After three wrong passwords, each visitor waits 5 s, then twice as long each time, up to 15 minutes.
- Forms of other sites are refused. The page may load nothing from elsewhere and runs no script written in it.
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

   The folders above `DATA` must let the group through (`setfacl -m g:warden-read:x FOLDER`). `warden.toml` holds passwords: it stays unreadable for the group.
3. The program in `/opt/warden-dashboard`, its configuration in `/etc/warden-dashboard/dashboard.toml`, and `deploy/warden-dashboard.service` in `/etc/systemd/system`.
4. The password, typed by its owner:

   ```sh
   systemd-run --pty --wait --collect --uid=warden-dashboard --property=StateDirectory=warden-dashboard \
     /opt/warden-dashboard/warden-dashboard --config /etc/warden-dashboard/dashboard.toml password
   ```

5. [Caddy](https://caddyserver.com) 2.11.9 or later, with `deploy/Caddyfile`. It gets a certificate of Let's Encrypt for the address of the machine and renews it by itself. These certificates last six days: Caddy must keep running, and port 80 or 443 must stay open.

## Later: actions

The page will be able to ask for a few things, such as adding a track or lifting a ban. The dashboard will not do them itself: it will send the request to Warden through a local socket, and Warden will check the rights and write the result in its logs, exactly as for a command typed in the game. The database stays read-only here.
