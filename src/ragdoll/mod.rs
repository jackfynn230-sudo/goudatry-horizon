//! Ragdolls and being down (injury Phase 3, `docs/PHASE3.md`): the Verlet solver and the bodies
//! it steps, the knockout rules, and their server and client sides.

pub mod client;
pub mod draw;
pub mod gear;
pub mod grave;
pub mod knock;
pub mod net;
pub mod push;
pub mod rig;
pub mod server;
pub mod verlet;

use mod_api::HostSide;

/// Whether the player `uuid` is down: the server's registry, or on a client its own state.
pub fn player_down(host: &HostSide<'_>, uuid: u128) -> bool {
    match host {
        HostSide::Server(_) => server::state().downed.values().any(|d| d.player == Some(uuid)),
        HostSide::Client(h) => h.local_player().is_some_and(|p| client::client().downed.contains_key(&p.entity().id())),
    }
}
