# Working on Warden

Read `README.md` first: what Warden does, where the code is, and how a version is made ("Versions").

## A change

- One subject, one branch from `next`, one pull request to `next`. Never push to `main`, `next` or a `v0.x` branch by hand.
- Leave the version number in `Cargo.toml` alone. Add a line to the part of the coming version in `docs/versions.md`, which has the number of `Cargo.toml`.
- `docs/` is in French and tells everything a player or an admin can see. Tests fail when a command, a setting, a statistic or a panel is missing there. Changes of behaviour are up to you: note the version, as in *(0.34)*.
- `guide/` is in English and tells how the game server, the ManiaLinks, the files and the services behave, whoever drives them. Read its chapter before working on one of these, and add there what a test in the game has shown, with its mark and its date. Nothing about Warden, its servers or tmrpg.com: a test looks.
- Code, comments, commits and the texts of the game are in English. Commits: `type(scope): description`.
- Nothing private in the repository, its history included: no player data, database, password, address, login or invitation. No code from XAseco or PyXaseco, which are under the GPL: only what they do and their values. No font or picture of the game.

## Checks

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
(cd dashboard && cargo test --locked)   # when dashboard/, docs/, guide/ or src/store/*.sql change
```

`tests/rules.rs` plays the rules without a network: most changes are tested there, next to the tests of the same subject rather than at the end of the file. `tests/server.rs` runs the whole program against a stand-in for the game server and the sites.

## Rules of the code

- `src/game` has no input or output. It gets an `Input` and answers with `Action`s, and never waits: files, sites and Discord are done elsewhere.
- `Session` is one game server. Its methods are in the file of their subject, not in `session.rs`: `people.rs` for who comes and leaves, `driving.rs` for checkpoints and finishes, `rotation.rs` for changes of track, `panels.rs` for the lists on the screen, and so on. The first line of each file says what it is for.
- Something just saved cannot be read back at once, the database writes on its own. Keep in memory what is needed right away.
- `/help` and the choice of buttons come from the tables of `src/game/commands.rs`.
- The database only changes with a new `src/store/upgrade-N.sql`, and its `back-N.sql` that undoes it. Never edit one that has been installed. Two open pull requests must not take the same number.
- An unknown setting stops Warden at its start. A new one is optional, and has its line in `warden.example.toml` and `docs/reglages.md`.
- No real request to tmrpg.com, Dedimania or TMX from a test. Never a false time, and never a way around a refusal.

## Texts in the game

Short, in the words of XAseco, one thing for each message, with a full stop. No technical error in the chat: it goes to the log. The game says "sector" where the code says `section`.
