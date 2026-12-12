//! The combat system's packets. Stamina and poise go only to their owner; mob moves and hit
//! effects go to the players near them.

use mod_api::{IPayloadContext, PayloadCodec, PayloadId, Registrar, ToClient, ToServer};
use std::sync::OnceLock;

/// Server -> owner: their own combat state, sent when it changes.
#[derive(PayloadCodec, Clone, Debug, PartialEq, Default)]
pub struct SelfState {
    pub stamina: f32,
    pub cap: f32,
    pub poise: f32,
    pub poise_max: f32,
    /// Bits: 1 winded, 2 staggered, 4 grabbed, 8 rolling.
    pub flags: u8,
    /// The mob holding them, while grabbed.
    pub grabbed_by: i32,
}

pub const WINDED: u8 = 1;
pub const STAGGERED: u8 = 2;
pub const GRABBED: u8 = 4;
pub const ROLLING: u8 = 8;

/// One mob's current move, for drawing it: which move, when it started (game time), the way it
/// faces, and how far its strikes reach.
#[derive(PayloadCodec, Clone, Debug, PartialEq, Default)]
pub struct MobMove {
    pub entity: i32,
    /// `MoveId` as u8; 0 when it stopped.
    pub id: u8,
    pub started: i64,
    pub facing: f32,
    /// Weapon length in texels (0 bare-handed).
    pub blade: f32,
    /// The move's timeline stretch (a husk is slower, a drowned in water faster).
    pub stretch: f32,
    /// The item id in its main hand, "" for none: a client can't read another mob's hands, and
    /// the redrawn arm hides vanilla's held item.
    pub held: String,
    /// How much lower its arms are aimed at its target (radians, `moves::arm_drop`).
    pub drop: f32,
}

/// Server -> nearby players: moves that started or stopped.
#[derive(PayloadCodec)]
pub struct MobMoves {
    pub moves: Vec<MobMove>,
}

/// A hit effect to draw: a parry's sparks, a block, a broken guard, a stagger, a critical.
#[derive(PayloadCodec, Clone, Debug, PartialEq)]
pub struct Flash {
    pub kind: u8,
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

pub const FLASH_PARRY: u8 = 1;
pub const FLASH_BLOCK: u8 = 2;
pub const FLASH_GUARD_BREAK: u8 = 3;
pub const FLASH_STAGGER: u8 = 4;
pub const FLASH_CRIT: u8 = 5;
pub const FLASH_BITE: u8 = 6;

#[derive(PayloadCodec)]
pub struct Flashes {
    pub flashes: Vec<Flash>,
}

/// Client -> server: roll this way (a horizontal world direction).
#[derive(PayloadCodec)]
pub struct Roll {
    pub dx: f32,
    pub dz: f32,
}

/// Client -> server: the guard went up or down.
#[derive(PayloadCodec)]
pub struct GuardInput {
    pub up: bool,
    pub shield: bool,
}

/// Client -> server: a movement key tapped while grabbed.
#[derive(PayloadCodec)]
pub struct Struggle {
    pub taps: u8,
}

pub static SELF_STATE: OnceLock<ToClient<SelfState>> = OnceLock::new();
pub static MOB_MOVES: OnceLock<ToClient<MobMoves>> = OnceLock::new();
pub static FLASHES: OnceLock<ToClient<Flashes>> = OnceLock::new();
pub static ROLL: OnceLock<ToServer<Roll>> = OnceLock::new();
pub static GUARD: OnceLock<ToServer<GuardInput>> = OnceLock::new();
pub static STRUGGLE: OnceLock<ToServer<Struggle>> = OnceLock::new();

pub fn register(r: &mut dyn Registrar) {
    let mut payloads = r.payload_handlers();
    let mut view = payloads.registrar("1");
    let s = view.play_to_client_typed::<SelfState>(PayloadId("goudatry:combat_self".into()), |value, _cx| {
        super::client::on_self(value);
        Ok(())
    });
    let _ = SELF_STATE.set(s);
    let m = view.play_to_client_typed::<MobMoves>(PayloadId("goudatry:combat_moves".into()), |value, _cx| {
        super::client::on_moves(value.moves);
        Ok(())
    });
    let _ = MOB_MOVES.set(m);
    let f = view.play_to_client_typed::<Flashes>(PayloadId("goudatry:combat_flashes".into()), |value, _cx| {
        super::client::on_flashes(value.flashes);
        Ok(())
    });
    let _ = FLASHES.set(f);
    let roll = view.play_to_server_typed::<Roll>(PayloadId("goudatry:combat_roll".into()), |value, cx: &mut dyn IPayloadContext| {
        let player = cx.player().map_err(|e| format!("{e:?}"))?;
        super::server::on_roll(player, value.dx, value.dz);
        Ok(())
    });
    let _ = ROLL.set(roll);
    let guard = view.play_to_server_typed::<GuardInput>(PayloadId("goudatry:combat_guard".into()), |value, cx: &mut dyn IPayloadContext| {
        let player = cx.player().map_err(|e| format!("{e:?}"))?;
        super::server::on_guard(player, value.up, value.shield);
        Ok(())
    });
    let _ = GUARD.set(guard);
    let struggle = view.play_to_server_typed::<Struggle>(PayloadId("goudatry:combat_struggle".into()), |value, cx: &mut dyn IPayloadContext| {
        let player = cx.player().map_err(|e| format!("{e:?}"))?;
        super::server::on_struggle(player, value.taps);
        Ok(())
    });
    let _ = STRUGGLE.set(struggle);
}
