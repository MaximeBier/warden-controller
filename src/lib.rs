//! Warden Controller: a server controller for TrackMania Nations Forever.
//!
//! - [`rpc`] speaks the protocol of the dedicated server.
//! - [`game`] holds all the rules. It does no input or output: it receives
//!   inputs and returns actions, one independent [`game::Session`] per server.
//! - [`ui`] turns what the rules want to show into manialinks, one theme per look.
//! - [`store`] keeps everything on disk.
//! - [`services`] talks to Dedimania, tmrpg.com and TMX.
//! - [`discord`] tells a Discord server what happens, and takes a few commands there.
//! - [`log`] tells what happens and how long it takes.
//! - [`server`] connects these parts together.

pub mod config;
pub mod dashboard;
pub mod discord;
pub mod game;
pub mod log;
pub mod rpc;
pub mod server;
pub mod services;
pub mod store;
pub mod ui;
