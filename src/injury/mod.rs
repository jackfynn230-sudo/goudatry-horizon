//! The injury system (Phase 1: body core). See docs/PHASE1.md.

pub mod anatomy;
pub mod body;
pub mod client;
pub mod codec;
pub mod commands;
pub mod hud_rows;
pub mod items;
pub mod rules;
pub mod server;

use body::Body;
use mod_api::{Hand, HostSide};

/// The body a gating check should read on this side: the server's live one, or the client's
/// synced copy of its own player.
pub fn with_body<R>(host: &HostSide<'_>, uuid: u128, f: impl FnOnce(&Body) -> R) -> Option<R> {
    match host {
        HostSide::Server(_) => server::server().bodies.get(&uuid).map(f),
        HostSide::Client(_) => client::client().body.as_ref().map(f),
    }
}

pub fn hand_blocked(host: &HostSide<'_>, uuid: u128, hand: Hand) -> bool {
    with_body(host, uuid, |b| !server::hand_available(b, hand)).unwrap_or(false)
}
