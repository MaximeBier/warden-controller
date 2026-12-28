//! The configuration file, see `dashboard.example.toml`.

use anyhow::{Context, Result, ensure};
use serde::Deserialize;
use std::{
    net::SocketAddr,
    path::{Path, PathBuf},
};

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    /// The database of Warden. It is only read.
    pub database: PathBuf,
    /// Where the hash of the password and the sessions are kept.
    pub data: PathBuf,
    /// Only the web server on the same machine talks to this address.
    #[serde(default = "default_listen")]
    pub listen: SocketAddr,
}

fn default_listen() -> SocketAddr {
    SocketAddr::from(([127, 0, 0, 1], 8080))
}

impl Config {
    pub fn load(path: &Path) -> Result<Self> {
        let text = std::fs::read_to_string(path).with_context(|| format!("cannot read {}", path.display()))?;
        Self::parse(&text).with_context(|| format!("in {}", path.display()))
    }

    pub fn parse(text: &str) -> Result<Self> {
        let config: Self = toml::from_str(text)?;
        // Without HTTPS in front, the password would travel in clear.
        ensure!(config.listen.ip().is_loopback(), "listen must be an address of this machine, such as 127.0.0.1:8080");
        Ok(config)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_this_machine_is_listened_to() {
        assert!(Config::parse(include_str!("../dashboard.example.toml")).is_ok());
        assert!(Config::parse("database = \"w.db\"\ndata = \"d\"\nlisten = \"0.0.0.0:80\"").is_err());
    }
}
