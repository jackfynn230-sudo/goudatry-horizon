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
    /// Where a thrown potion will land (a witch's mark), 0 when none.
    pub mark_x: f64,
    pub mark_y: f64,
    pub mark_z: f64,
    /// The timeline waits at this tick (a player's heavy charging, a plunge in the air); 0 for
    /// none.
    pub hold: f32,
    /// A player's worn and held items (`ragdoll::gear::encode`), "" for a mob: a client reads no
    /// other player's equipment, and their body is redrawn mid-move.
    pub gear: String,
    /// A player's swing that follows straight on from the last hit of its combo.
    pub chain: bool,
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
/// A witch's harming splash, and a slowness splash, on its mark.
pub const FLASH_SPLASH_HARM: u8 = 7;
pub const FLASH_SPLASH_SLOW: u8 = 8;
/// The brute's slam meeting the ground: the shockwave.
pub const FLASH_QUAKE: u8 = 9;
/// Pass 4: an enderman blinking out of (or into) a place.
pub const FLASH_BLINK: u8 = 10;
/// Pass 4: a shot charging at a shooter's muzzle (held there for its telegraph).
pub const FLASH_CHARGE: u8 = 11;
/// Pass 4: a warden charging its sonic boom (vanilla's: the boom comes 34 ticks after).
pub const FLASH_SONIC: u8 = 12;
/// Pass 5: a goat lowering its head to ram.
pub const FLASH_RAM: u8 = 13;
/// How long a flash is drawn (ticks).
pub fn flash_life(kind: u8) -> i64 {
    if kind == FLASH_SONIC { 36 } else { 20 }
}

#[derive(PayloadCodec)]
pub struct Flashes {
    pub flashes: Vec<Flash>,
}

/// One evoker fang about to rise: where, the way its line runs (its yaw, degrees: the fang's
/// own `yRot`, which the evoker sets from the angle of the line), and when it bites (game time).
#[derive(PayloadCodec, Clone, Debug, PartialEq)]
pub struct Fang {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub yaw: f32,
    pub bite: i64,
}

/// Server -> nearby players: fangs that just joined, for the glowing cracks ahead of them.
#[derive(PayloadCodec)]
pub struct Fangs {
    pub fangs: Vec<Fang>,
}

/// Client -> server: roll this way (a horizontal world direction).
#[derive(PayloadCodec)]
pub struct Roll {
    pub dx: f32,
    pub dz: f32,
}

/// Client -> server: the attack key (pass 3): `pswing::LIGHT`, `HEAVY` or `RELEASE`, with the
/// living thing under the crosshair (-1 for none) and the view pitch.
#[derive(PayloadCodec)]
pub struct AttackInput {
    pub phase: u8,
    pub target: i32,
    pub pitch: f32,
}

/// Client -> server: the guard went up or down.
#[derive(PayloadCodec)]
pub struct GuardInput {
    pub up: bool,
    pub shield: bool,
}

/// Client -> server: combat mode on or off (sent when toggled, and again every 2 s).
#[derive(PayloadCodec)]
pub struct ModeInput {
    pub on: bool,
}

/// Client -> server: a movement key tapped while grabbed.
#[derive(PayloadCodec)]
pub struct Struggle {
    pub taps: u8,
}

pub static SELF_STATE: OnceLock<ToClient<SelfState>> = OnceLock::new();
pub static MOB_MOVES: OnceLock<ToClient<MobMoves>> = OnceLock::new();
pub static FLASHES: OnceLock<ToClient<Flashes>> = OnceLock::new();
pub static FANGS: OnceLock<ToClient<Fangs>> = OnceLock::new();
pub static ROLL: OnceLock<ToServer<Roll>> = OnceLock::new();
pub static GUARD: OnceLock<ToServer<GuardInput>> = OnceLock::new();
pub static STRUGGLE: OnceLock<ToServer<Struggle>> = OnceLock::new();
pub static ATTACK: OnceLock<ToServer<AttackInput>> = OnceLock::new();
pub static MODE: OnceLock<ToServer<ModeInput>> = OnceLock::new();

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
    let fangs = view.play_to_client_typed::<Fangs>(PayloadId("goudatry:combat_fangs".into()), |value, _cx| {
        super::client::on_fangs(value.fangs);
        Ok(())
    });
    let _ = FANGS.set(fangs);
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
    let mode = view.play_to_server_typed::<ModeInput>(PayloadId("goudatry:combat_mode".into()), |value, cx: &mut dyn IPayloadContext| {
        let player = cx.player().map_err(|e| format!("{e:?}"))?;
        super::server::on_mode(player, value.on);
        Ok(())
    });
    let _ = MODE.set(mode);
    let struggle = view.play_to_server_typed::<Struggle>(PayloadId("goudatry:combat_struggle".into()), |value, cx: &mut dyn IPayloadContext| {
        let player = cx.player().map_err(|e| format!("{e:?}"))?;
        super::server::on_struggle(player, value.taps);
        Ok(())
    });
    let _ = STRUGGLE.set(struggle);
    let attack = view.play_to_server_typed::<AttackInput>(PayloadId("goudatry:combat_attack".into()), |value, cx: &mut dyn IPayloadContext| {
        let player = cx.player().map_err(|e| format!("{e:?}"))?;
        super::server::pswing::on_attack(player, value.phase, value.target, value.pitch);
        Ok(())
    });
    let _ = ATTACK.set(attack);
}
