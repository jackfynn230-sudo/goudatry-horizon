//! The injury system's own packets. Other players' full bodies stay on the server; clients get
//! only what they draw (`LimbVisualState`/`WoundVisualState` in the Java).

use mod_api::{IPayloadContext, PayloadCodec, PayloadId, Registrar, ToClient, ToServer};
use std::sync::OnceLock;

/// How one player looks: what is missing, which stumps are open, the corpse's head.
#[derive(PayloadCodec, Clone, Debug, PartialEq, Default)]
pub struct Appearance {
    pub entity: i32,
    pub uuid_hi: i64,
    pub uuid_lo: i64,
    /// Region bitmask of missing parts.
    pub missing: u16,
    /// Assembly roots, the regions that show a stump.
    pub stumps: u16,
    /// Roots whose stump is undressed and bleeding.
    pub open: u16,
    pub beheaded: bool,
    /// How far the body sits below standing, in thousandths of a block (legless sit, kneel).
    pub drop_milli: u16,
    /// The skin's texture hash (the file name of its URL), empty for a default skin.
    pub skin: String,
}

/// Server -> client: every player in the receiver's dimension, sent when one changes and every
/// few seconds.
#[derive(PayloadCodec)]
pub struct AppearanceSync {
    pub players: Vec<Appearance>,
}

/// A severed limb or head lying in the world, which a right-click picks up.
#[derive(PayloadCodec, Clone, Debug)]
pub struct CarrierView {
    pub entity: i32,
    pub label: String,
    /// The game tick it was thrown, for the blood trail.
    pub thrown: i64,
}

/// Server -> client: the carriers near the receiver.
#[derive(PayloadCodec)]
pub struct CarrierSync {
    pub carriers: Vec<CarrierView>,
}

/// Client -> server: pick up this carrier.
#[derive(PayloadCodec)]
pub struct Pickup {
    pub entity: i32,
}

pub static APPEARANCE: OnceLock<ToClient<AppearanceSync>> = OnceLock::new();
pub static CARRIERS: OnceLock<ToClient<CarrierSync>> = OnceLock::new();
pub static PICKUP: OnceLock<ToServer<Pickup>> = OnceLock::new();

pub fn register(r: &mut dyn Registrar) {
    let mut payloads = r.payload_handlers();
    let mut view = payloads.registrar("1");
    let appearance = view.play_to_client_typed::<AppearanceSync>(
        PayloadId("goudatry:injury_appearance".into()),
        |value, _cx| {
            super::client::on_appearance(value.players);
            Ok(())
        },
    );
    let _ = APPEARANCE.set(appearance);
    let carriers = view.play_to_client_typed::<CarrierSync>(PayloadId("goudatry:injury_carriers".into()), |value, _cx| {
        super::client::on_carriers(value.carriers);
        Ok(())
    });
    let _ = CARRIERS.set(carriers);
    let pickup = view.play_to_server_typed::<Pickup>(
        PayloadId("goudatry:injury_pickup".into()),
        |value, cx: &mut dyn IPayloadContext| {
            let player = cx.player().map_err(|e| format!("{e:?}"))?;
            let host = cx.server_host().map_err(|e| format!("{e:?}"))?;
            super::limbs::pickup(host, player, value.entity.max(0) as u32);
            Ok(())
        },
    );
    let _ = PICKUP.set(pickup);
}

pub fn split_uuid(u: u128) -> (i64, i64) {
    ((u >> 64) as i64, u as i64)
}
#[allow(dead_code)]
pub fn join_uuid(hi: i64, lo: i64) -> u128 {
    (u128::from(hi as u64) << 64) | u128::from(lo as u64)
}
