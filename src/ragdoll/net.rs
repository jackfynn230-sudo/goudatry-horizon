//! Phase 3's packets: who is down (to everyone near), their escape (to them), and escape keys.

use mod_api::{IPayloadContext, PayloadCodec, PayloadId, Registrar, ToClient, ToServer};
use std::sync::OnceLock;

/// Server -> players near a body: it went down, changed, or got up (`kind` 0).
#[derive(PayloadCodec, Clone, Debug, PartialEq, Default)]
pub struct KnockState {
    pub entity: i32,
    /// 0 up, 1 medical knockout, 2 knockdown.
    pub kind: u8,
    pub since: i64,
    pub wake_at: i64,
    /// When the get-up began, -1 while lying.
    pub rising: i64,
    /// The push that put it down (blocks a tick), for the ragdoll's first step.
    pub kick_x: f32,
    pub kick_y: f32,
    pub kick_z: f32,
    pub seed: i32,
    /// The escape, for its owner only (zeros for everyone else): the keys (0 W, 1 A, 2 S,
    /// 3 D), how many are done, and the tick the next key counts from.
    pub keys: Vec<u8>,
    pub step: u8,
    pub ready: i64,
    /// A mob (its rig and its own drawing) rather than a player.
    pub mob: bool,
    /// What it wears and holds (`gear::SLOTS` slots, or none).
    pub gear: Vec<super::gear::Gear>,
    /// Its variant as best the server can tell (`server::variant`), "" for the default.
    pub variant: String,
}

pub const UP: u8 = 0;
pub const MEDICAL: u8 = 1;
pub const KNOCKDOWN: u8 = 2;

/// Client -> server: an escape key (0 W, 1 A, 2 S, 3 D).
#[derive(PayloadCodec)]
pub struct EscapeKey {
    pub key: u8,
}

/// Client -> server: open the player's body whose corpse shell is `shell` (a right-click on it).
#[derive(PayloadCodec)]
pub struct OpenGrave {
    pub shell: i32,
}

pub static OPEN_GRAVE: OnceLock<ToServer<OpenGrave>> = OnceLock::new();
pub static KNOCK_STATE: OnceLock<ToClient<KnockState>> = OnceLock::new();
pub static ESCAPE_KEY: OnceLock<ToServer<EscapeKey>> = OnceLock::new();

pub fn register(r: &mut dyn Registrar) {
    let mut payloads = r.payload_handlers();
    let mut view = payloads.registrar("1");
    let s = view.play_to_client_typed::<KnockState>(PayloadId("goudatry:knock_state".into()), |value, _cx| {
        super::client::on_state(value);
        Ok(())
    });
    let _ = KNOCK_STATE.set(s);
    let k = view.play_to_server_typed::<EscapeKey>(PayloadId("goudatry:escape_key".into()), |value, cx: &mut dyn IPayloadContext| {
        let player = cx.player().map_err(|e| format!("{e:?}"))?;
        super::server::on_key(player, value.key);
        Ok(())
    });
    let _ = ESCAPE_KEY.set(k);
    let g = view.play_to_server_typed::<OpenGrave>(PayloadId("goudatry:open_grave".into()), |value, cx: &mut dyn IPayloadContext| {
        let player = cx.player().map_err(|e| format!("{e:?}"))?;
        super::grave::ask(player.uuid(), value.shell as u32);
        Ok(())
    });
    let _ = OPEN_GRAVE.set(g);
}
