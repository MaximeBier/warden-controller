use anyhow::{Context, Result, bail, ensure};
use std::path::PathBuf;
use tokio::signal::unix::{SignalKind, signal};
use warden_dashboard::{
    auth::{Auth, SHORTEST},
    config::Config,
    web,
};

const USAGE: &str = "\
Usage: warden-dashboard [--config FILE] [COMMAND]

Commands:
  run         Serve the page (default)
  check       Check the configuration file
  password    Choose the password. Every open session ends";

fn main() -> Result<()> {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let mut path = PathBuf::from("dashboard.toml");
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
            tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build()?.block_on(run(config))
        }
        ["check"] => {
            println!("{} is valid", path.display());
            Ok(())
        }
        ["password"] => {
            let auth = Auth::open(&config.data)?;
            println!("Choose the password of the dashboard, at least {SHORTEST} characters.");
            println!("Nothing shows while you type. Press Enter at the end.");
            loop {
                let password = rpassword::prompt_password("Password: ")?;
                if password.chars().count() < SHORTEST {
                    println!("Too short, at least {SHORTEST} characters.\n");
                } else if password != rpassword::prompt_password("The same again: ")? {
                    println!("The two are different.\n");
                } else {
                    auth.set_password(&password)?;
                    println!("Saved.");
                    return Ok(());
                }
            }
        }
        _ => bail!("unknown command\n\n{USAGE}"),
    }
}

async fn run(config: Config) -> Result<()> {
    let auth = Auth::open(&config.data)?;
    // The page never opens before its owner has chosen the password.
    ensure!(auth.has_password(), "no password is set yet: run \"warden-dashboard password\"");
    let listener = tokio::net::TcpListener::bind(config.listen).await.context("cannot listen")?;
    println!("The dashboard listens on {}", config.listen);
    let mut terminate = signal(SignalKind::terminate())?;
    let stop = async move {
        tokio::select! {
            _ = terminate.recv() => {}
            _ = tokio::signal::ctrl_c() => {}
        }
    };
    axum::serve(listener, web::router(&config, auth)).with_graceful_shutdown(stop).await?;
    Ok(())
}
