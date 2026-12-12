//! Client side of being down: who is down near us (from the server), our own escape, and (in
//! the next milestones) the ragdolls we draw, the screen and the input lock.

use super::net::{self, KnockState};
use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, OnceLock};

#[derive(Default)]
pub struct Client {
    /// Bodies down near us, by entity id.
    pub downed: HashMap<u32, KnockState>,
}

pub fn client() -> MutexGuard<'static, Client> {
    static C: OnceLock<Mutex<Client>> = OnceLock::new();
    C.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner())
}

pub fn on_state(s: KnockState) {
    let mut c = client();
    if s.kind == net::UP {
        c.downed.remove(&(s.entity as u32));
    } else {
        c.downed.insert(s.entity as u32, s);
    }
}

/// Whether this client knows `entity` is down (for its box, on a remote server).
pub fn lying(entity: u32) -> bool {
    client().downed.get(&entity).is_some_and(|s| s.rising < 0)
}
