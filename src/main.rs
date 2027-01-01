use anyhow::{Context, Result, bail};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};
use tokio::{
    signal::unix::{SignalKind, signal},
    sync::{mpsc, watch},
    task::JoinSet,
};
use warden::{
    config::Config,
    dashboard, discord,
    game::{News, activity::Kind},
    log::{Logger, take_problems},
    server::{self, Shared},
    services::{self, saved},
    store::{self, Store, Write, import},
};

const USAGE: &str = "\
Usage: warden [--config FILE] [COMMAND]

Commands:
  run               Look after the game servers (default)
  check             Check the configuration file
  free-chat         Give the chat back to the game servers, after Warden stopped for any reason
  import FILE       Import an XAseco or PyXaseco database (MySQL dump), or what is new in it. Stop Warden first
  visits FILE SERVER
                    Import how often everybody came to a server before Warden, from the same dump
  blacklist FILE    Import a shared TrackMania blacklist
  stars FILE        Import the stars of the maps, one \"uid;stars\" per line
  numbers FILE      Import the numbers of the maps on TMX, one \"uid;number\" per line, where they are missing
  routes REPLAY TRACK [save]
                    Show the routes of the runs in a replay made by SaveCurrentReplay. With save, keep them";

fn main() -> Result<()> {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let mut path = PathBuf::from("warden.toml");
    if let Some(i) = args.iter().position(|a| a == "--config") {
        path = args.get(i + 1).context("--config needs a file")?.into();
        args.drain(i..=i + 1);
    }
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    if matches!(args[..], ["help" | "--help" | "-h", ..]) {
        println!("{USAGE}");
        return Ok(());
    }
    let config = Config::load(&path)?;
    match args[..] {
        [] | ["run"] => {
            let log = Logger::start(&config.log, &config.database)?;
            if let Some(address) = &config.theme_pictures {
                warden::ui::find_pictures_at(address);
            }
            if let Some(address) = &config.logo {
                warden::ui::use_logo(address);
            }
            let result = tokio::runtime::Runtime::new()?.block_on(run(config, &path, &log));
            if let Err(e) = &result {
                tracing::error!("{e:#}");
            }
            result
        }
        ["check"] => {
            println!("{} is valid, {} server(s)", path.display(), config.servers.len());
            Ok(())
        }
        ["free-chat"] => tokio::runtime::Runtime::new()?.block_on(async {
            for server in &config.servers {
                match server::free_chat(server).await {
                    Ok(()) => println!("{}: the game server delivers the chat", server.key),
                    Err(e) => eprintln!("{}: {e:#}", server.key),
                }
            }
            Ok(())
        }),
        ["import", file] => {
            let sql = std::fs::read(file).with_context(|| format!("cannot read {file}"))?;
            let mut db = store::open(&config.database)?;
            let sum = import::import_dump(&mut db, &String::from_utf8_lossy(&sql))?;
            println!("Imported: {sum:#?}");
            Ok(())
        }
        ["visits", file, server] => {
            if !config.servers.iter().any(|s| s.key == server) {
                bail!("no server has the key {server} in {}", path.display());
            }
            let sql = std::fs::read(file).with_context(|| format!("cannot read {file}"))?;
            let mut db = store::open(&config.database)?;
            let sum = import::import_visits(&mut db, &String::from_utf8_lossy(&sql), server)?;
            println!("{} visits of {} players counted on {server}.", sum.visits, sum.players);
            if sum.unknown > 0 {
                println!("{} players are not in the database: import the dump first.", sum.unknown);
            }
            Ok(())
        }
        ["blacklist", file] => {
            let text = std::fs::read(file).with_context(|| format!("cannot read {file}"))?;
            let logins = import::blacklist_logins(&String::from_utf8_lossy(&text));
            if logins.is_empty() {
                bail!("no login found in {file}");
            }
            let known = import::import_blacklist(&mut store::open(&config.database)?, &logins)?;
            println!("{} logins imported.", logins.len());
            println!("Players of this server that are now blocked: {}", known.len());
            for login in known {
                println!("  {login}  (let them in with: /admin unban {login})");
            }
            Ok(())
        }
        ["stars", file] => {
            let text = std::fs::read(file).with_context(|| format!("cannot read {file}"))?;
            let mut db = store::open(&config.database)?;
            let (lines, maps) = import::import_stars(&mut db, &String::from_utf8_lossy(&text))?;
            println!("{lines} lines read, stars given to {maps} maps of this server.");
            Ok(())
        }
        ["numbers", file] => {
            let text = std::fs::read(file).with_context(|| format!("cannot read {file}"))?;
            let mut db = store::open(&config.database)?;
            let (lines, maps) = import::import_numbers(&mut db, &String::from_utf8_lossy(&text))?;
            println!("{lines} lines read, {maps} maps of this server got their number.");
            Ok(())
        }
        ["routes", replay, track, ref save @ ..] if matches!(save, [] | ["save"]) => {
            let read = |file: &str| std::fs::read(file).with_context(|| format!("cannot read {file}"));
            let reader = store::read(&config.database)?;
            let (uid, found) = saved::find(&reader, &read(replay)?, &read(track)?)?;
            println!("{} finished runs found on {uid}", found.len());
            for line in saved::describe(&found, &reader.drives(&uid).routes) {
                println!("  {line}");
            }
            if save.is_empty() {
                println!("Nothing is saved. Add \"save\" to keep these routes.");
            } else {
                saved::save(&mut store::open(&config.database)?, &uid, &found)?;
                println!("Saved. A server on this track shows them within five minutes.");
            }
            Ok(())
        }
        _ => bail!("unknown command\n\n{USAGE}"),
    }
}

async fn run(config: Config, path: &Path, log: &Logger) -> Result<()> {
    let commit = option_env!("GITHUB_SHA").map_or("local", |c| &c[..c.len().min(7)]);
    tracing::info!("Warden {} ({commit}) starts", env!("CARGO_PKG_VERSION"));
    for server in &config.servers {
        if let Some(old) = &server.old_key {
            store::rename_server(&config.database, old, &server.key)?;
        }
    }
    let (store, writer) = Store::start(&config.database)?;
    let (stop, stopped) = watch::channel(false);
    let (restart, mut restart_asked) = mpsc::channel(1);
    let shared = Arc::new(Shared::new(config, store, warden::services::tmx::URL)?);

    let mut servers = JoinSet::new();
    for server in shared.config.servers.clone() {
        servers.spawn(server::run(shared.clone(), server, stopped.clone(), restart.clone()));
    }
    let config = &shared.config;
    tokio::spawn(dashboard::listen(shared.clone()));
    tokio::spawn(discord::run(shared.clone()));
    tokio::spawn(services::ranking::keep(shared.clone()));
    tokio::spawn(services::activity::keep(shared.clone()));
    tokio::spawn(services::pages::keep(shared.clone()));
    tokio::spawn(forget_old(shared.store.clone(), i64::from(config.activity_days), i64::from(config.chat_days)));
    if config.activity_days > 0 {
        tokio::spawn(keep_problems(shared.clone()));
    }
    if let Some(folder) = shared.config.backups.clone() {
        tokio::spawn(daily_backup(shared.clone(), folder));
    }

    let mut terminate = signal(SignalKind::terminate())?;
    let mut hang_up = signal(SignalKind::hangup())?;
    loop {
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {}
            _ = terminate.recv() => {}
            _ = hang_up.recv() => {
                if let Err(e) = Config::load(path).and_then(|c| log.set_level(&c.log.level)) {
                    tracing::warn!("the log level stays the same: {e:#}");
                }
                continue;
            }
            // The service manager starts Warden again.
            _ = restart_asked.recv() => tracing::info!("restart asked by an admin"),
            end = servers.join_next() => tracing::error!("a server task ended: {end:?}"),
        }
        break;
    }
    tracing::info!("stopping");
    let _ = stop.send(true);
    let _ = tokio::time::timeout(Duration::from_secs(5), async { while servers.join_next().await.is_some() {} }).await;
    shared.desks.finish().await;
    shared.discord.finish().await;
    // Everything queued is written before the process ends.
    shared.store.flush();
    drop(writer);
    Ok(())
}

/// Events and messages are kept for some days only.
async fn forget_old(store: Store, activity_days: i64, chat_days: i64) {
    const DAY: i64 = 24 * 3600;
    loop {
        let now = time::OffsetDateTime::now_utc().unix_timestamp();
        store.write(Write::ForgetActivity { before: now - activity_days * DAY });
        store.write(Write::ForgetChat { before: now - chat_days * DAY });
        tokio::time::sleep(std::time::Duration::from_secs(DAY as u64)).await;
    }
}

/// Shows the problems of Warden in `/logs`, and where Discord has them.
async fn keep_problems(shared: Arc<Shared>) {
    const AGAIN: i64 = 600;
    let mut told: HashMap<String, i64> = HashMap::new();
    loop {
        let now = time::OffsetDateTime::now_utc().unix_timestamp();
        told.retain(|_, at| now - *at < AGAIN);
        for (error, text) in take_problems() {
            // The same problem with other numbers comes once in a while only.
            let same: String = text.chars().filter(|c| !c.is_ascii_digit()).collect();
            if told.insert(same.clone(), now).is_none() {
                let failure = if error { "Error" } else { "Warning" }.to_owned();
                let text: String = text.chars().take(300).collect();
                let (login, name) = (String::new(), String::new());
                let news = News::Log { login, name, text: text.clone(), failure: failure.clone() };
                shared.discord.tell(None, now, news);
                shared.store.write(Write::Activity {
                    server: None,
                    at: now,
                    kind: Kind::Warden,
                    login: String::new(),
                    text,
                    failure,
                });
            }
        }
        tokio::time::sleep(Duration::from_secs(5)).await;
    }
}

async fn daily_backup(shared: Arc<Shared>, folder: PathBuf) {
    loop {
        let format = time::macros::format_description!("warden-[year]-[month]-[day].db");
        if let Ok(name) = time::OffsetDateTime::now_utc().format(format) {
            let file = folder.join(name);
            if !file.exists() {
                shared.store.backup(file);
                let store = shared.store.clone();
                let _ = tokio::task::spawn_blocking(move || store.flush()).await;
                if let Err(e) = prune(&folder, shared.config.backups_kept) {
                    tracing::warn!("old backups were not removed: {e:#}");
                }
            }
        }
        tokio::time::sleep(Duration::from_secs(3600)).await;
    }
}

/// Keeps the newest daily copies. Other files are never touched.
fn prune(folder: &Path, kept: usize) -> Result<()> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(folder)?
        .filter_map(|e| Some(e.ok()?.path()))
        .filter(|p| {
            let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
            name.len() == "warden-2000-01-01.db".len() && name.starts_with("warden-") && name.ends_with(".db")
        })
        .collect();
    files.sort();
    let extra = files.len().saturating_sub(kept.max(1));
    for file in &files[..extra] {
        std::fs::remove_file(file)?;
    }
    Ok(())
}
