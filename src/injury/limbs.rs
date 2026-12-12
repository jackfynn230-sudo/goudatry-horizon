//! Severed limbs and heads in the world (`SeveredLimbItem`, `SeveredLimbEntity`, `SeverLaunch`,
//! `BeheadingService`): building the items, throwing them from the joint, keeping track of the
//! ones lying around (right-click pickup, no despawn while the owner could still get the limb
//! back), and the owner's skin for the item models and stumps.

use super::body::Region;
use super::net::{self, CarrierSync, CarrierView};
use crate::math::*;
use mod_api::{Compound, EntityRef, Host, PlayerRef, ServerHost, SoundSource, Tag, Text};
use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, OnceLock};

pub const SEVERED_LIMB: &str = "goudatry:severed_limb";
/// A beheaded player's head. Before Dec 11 heads were vanilla `minecraft:player_head`s, which
/// Horizon draws as Steve; this one is drawn in the owner's skin like a limb.
pub const SEVERED_HEAD: &str = "goudatry:severed_head";
/// What a shell is: a vanilla mob, because `render_living_pre` is asked for mobs (a mannequin or
/// invisible entity drew nothing in play). Nothing hunts frogs, and with no AI it never moves.
pub const SHELL_KIND: &str = "minecraft:frog";

/// A player's skin as their login profile names it.
#[derive(Clone, Debug, Default)]
pub struct Skin {
    pub name: String,
    /// The texture hash: the file name of the skin URL. Empty with no `textures` property.
    pub hash: String,
    pub slim: bool,
    pub value: String,
    pub signature: Option<String>,
}

/// One cut to make real in the world, from a damage hook or a command.
pub struct SeverFx {
    pub uuid: u128,
    pub root: Region,
    pub token: u64,
    pub epoch: u64,
    pub crushed: bool,
    pub primary: bool,
    /// Commands cut without leaving a limb.
    pub drop_item: bool,
    pub source: Option<V3>,
    pub verb: &'static str,
}

struct Carrier {
    dimension: String,
    owner: u128,
    epoch: u64,
    label: String,
    thrown: i64,
    head: bool,
    /// Whether it gets a shell: limbs and `goudatry:severed_head`s, not old vanilla heads.
    shelled: bool,
    retired_at: Option<u64>,
    /// The invisible stand-in that follows a limb and draws it in its owner's skin (`render.rs`
    /// `living_pre`). Heads need none: a vanilla player head is already in the skin.
    shell: Option<u32>,
}

/// For `/injury diagnostics`: how the shells are doing.
#[derive(Clone, Copy, Default, Debug)]
pub struct ShellStats {
    pub made: u32,
    pub failed: u32,
    /// Old mannequin or armour-stand shells cleared away.
    pub cleared: u32,
}

#[derive(Default)]
struct Limbs {
    carriers: HashMap<u32, Carrier>,
    joins: Vec<u32>,
    /// Every shell entity seen (summoned or loaded with a chunk), to adopt or clear away.
    shells: std::collections::HashSet<u32>,
    pub stats: ShellStats,
    skins: HashMap<u128, Skin>,
    tick: u64,
    rng: Option<Rng>,
}

fn limbs() -> MutexGuard<'static, Limbs> {
    static L: OnceLock<Mutex<Limbs>> = OnceLock::new();
    L.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner())
}

// ---- skins ----------------------------------------------------------------------------------

/// Read and keep a player's skin from their login profile.
pub fn remember_skin(host: &dyn Host, player: PlayerRef) {
    let Some(profile) = player.profile(host) else { return };
    let mut skin = Skin { name: profile.name.clone(), ..Skin::default() };
    if let Some(p) = profile.properties.iter().find(|p| p.name == "textures") {
        skin.value = p.value.clone();
        skin.signature = p.signature.clone();
        (skin.hash, skin.slim) = parse_textures(&p.value);
    }
    limbs().skins.insert(player.uuid(), skin);
}

/// The skin's texture hash (the file name of its URL) and slim arms, from a `textures` property.
fn parse_textures(value: &str) -> (String, bool) {
    let Some(json) = base64_decode(value).and_then(|b| String::from_utf8(b).ok()) else {
        return (String::new(), false);
    };
    let Some(at) = json.find("\"SKIN\"") else { return (String::new(), false) };
    let rest = &json[at..];
    let hash = json_string_after(rest, "\"url\"").map(|u| u.rsplit('/').next().unwrap_or("").to_string());
    // Only the SKIN object's metadata: stop at the CAPE object if there is one.
    let skin_obj = rest.find("\"CAPE\"").map_or(rest, |c| &rest[..c]);
    let slim = json_string_after(skin_obj, "\"model\"").is_some_and(|m| m == "slim");
    (hash.unwrap_or_default(), slim)
}

/// The texture hash inside a stored `minecraft:profile`.
fn profile_hash(profile: &Tag) -> String {
    let Tag::Compound(c) = profile else { return String::new() };
    let Some(Tag::List(props)) = c.get(&"properties".into()) else { return String::new() };
    props
        .iter()
        .find_map(|p| match p {
            Tag::Compound(p) if string(p, "name") == "textures" => Some(parse_textures(&string(p, "value")).0),
            _ => None,
        })
        .unwrap_or_default()
}

pub fn skin(uuid: u128) -> Skin {
    limbs().skins.get(&uuid).cloned().unwrap_or_default()
}

fn json_string_after(s: &str, key: &str) -> Option<String> {
    let at = s.find(key)? + key.len();
    let rest = s[at..].trim_start().strip_prefix(':')?.trim_start().strip_prefix('"')?;
    Some(rest[..rest.find('"')?].replace("\\/", "/"))
}

fn base64_decode(s: &str) -> Option<Vec<u8>> {
    let val = |c: u8| -> Option<u32> {
        Some(match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            _ => return None,
        } as u32)
    };
    let mut out = Vec::with_capacity(s.len() * 3 / 4);
    let (mut acc, mut bits) = (0u32, 0u32);
    for &c in s.as_bytes() {
        if c == b'=' || c.is_ascii_whitespace() {
            continue;
        }
        acc = (acc << 6) | val(c)?;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    Some(out)
}

pub fn uuid_string(u: u128) -> String {
    let h = format!("{u:032x}");
    format!("{}-{}-{}-{}-{}", &h[0..8], &h[8..12], &h[12..16], &h[16..20], &h[20..32])
}

fn s(v: &str) -> Tag {
    Tag::String(v.into())
}

/// `minecraft:profile` as the item codec stores it, so heads and limbs keep the owner's skin
/// after they log out.
fn profile_nbt(uuid: u128, skin: &Skin) -> Tag {
    let mut c = Compound::new();
    let id = [(uuid >> 96) as i32, (uuid >> 64) as i32, (uuid >> 32) as i32, uuid as i32];
    c.insert("id".into(), Tag::IntArray(id.to_vec()));
    if !skin.name.is_empty() {
        c.insert("name".into(), s(&skin.name));
    }
    if !skin.value.is_empty() {
        let mut p = Compound::new();
        p.insert("name".into(), s("textures"));
        p.insert("value".into(), s(&skin.value));
        if let Some(sig) = &skin.signature {
            p.insert("signature".into(), s(sig));
        }
        c.insert("properties".into(), Tag::List(vec![Tag::Compound(p)]));
    }
    Tag::Compound(c)
}

fn item_nbt(id: &str, components: Compound) -> Tag {
    let mut c = Compound::new();
    c.insert("id".into(), s(id));
    c.insert("count".into(), Tag::Int(1));
    c.insert("components".into(), Tag::Compound(components));
    Tag::Compound(c)
}

// ---- throwing --------------------------------------------------------------------------------

/// Where a part leaves the body (`SeverLaunch`): sideways along the body's right, height a
/// share of the box.
fn joint(r: Region) -> (f64, f64) {
    match r {
        Region::LeftUpperArm | Region::RightUpperArm => (0.62, 0.68),
        Region::LeftForearm | Region::RightForearm => (0.62, 0.50),
        Region::LeftThigh | Region::RightThigh => (0.20, 0.38),
        Region::LeftShin | Region::RightShin => (0.20, 0.20),
        Region::Head => (0.0, 0.82),
        Region::Torso => (0.0, 0.60),
    }
}

struct Pose {
    feet: V3,
    right: V3,
    width: f64,
    height: f64,
    velocity: V3,
    dimension: String,
    game_time: i64,
}

fn pose_of(host: &dyn Host, player: PlayerRef) -> Option<Pose> {
    let e = player.entity();
    let feet = e.position(host)?;
    let yaw = f64::from(e.body_yaw(host).unwrap_or(0.0)).to_radians();
    let bb = e.bounding_box(host)?;
    let level = player.level(host)?;
    Some(Pose {
        feet,
        right: [-yaw.cos(), 0.0, -yaw.sin()],
        width: bb[1][0] - bb[0][0],
        height: bb[1][1] - bb[0][1],
        velocity: e.velocity(host).unwrap_or([0.0; 3]),
        dimension: player.dimension(host)?.to_string(),
        game_time: level.game_time(host).unwrap_or(0),
    })
}

fn launch(pose: &Pose, r: Region, source: Option<V3>, rng: &mut Rng) -> (V3, V3) {
    let side = if r.is_left() { -1.0 } else if r.is_limb() { 1.0 } else { 0.0 };
    let (off, h) = joint(r);
    let origin = add(
        add(pose.feet, scale(pose.right, side * off * pose.width)),
        [0.0, (h * pose.height).max(0.3), 0.0],
    );
    let away = source
        .map(|s| {
            let d = [pose.feet[0] - s[0], 0.0, pose.feet[2] - s[2]];
            if len(d) > 1e-6 { norm(d) } else { [0.0; 3] }
        })
        .unwrap_or([0.0; 3]);
    let mut push = add(
        add(scale(away, 0.20), scale(pose.right, side * 0.12)),
        [rng.range(-0.04, 0.04), 0.26 + rng.range(0.0, 0.05), rng.range(-0.04, 0.04)],
    );
    push = add(push, scale(pose.velocity, 0.5));
    if len(push) > 0.6 {
        push = scale(norm(push), 0.6);
    }
    if !push.iter().all(|v| v.is_finite()) {
        push = [0.0, 0.2, 0.0];
    }
    (origin, push)
}

fn summon_carrier(host: &mut dyn ServerHost, dimension: &str, at: V3, motion: V3, item: Tag, despawns: bool) -> Option<u32> {
    let mut nbt = Compound::new();
    nbt.insert("Item".into(), item);
    nbt.insert("Motion".into(), Tag::List(motion.iter().map(|v| Tag::Double(v.to_bits())).collect()));
    // Never picked up by walking over it: a right-click takes it (`playerTouch` is empty).
    nbt.insert("PickupDelay".into(), Tag::Short(32767));
    // -32768 is vanilla's "never despawn"; a retired limb is removed by `tick`.
    nbt.insert("Age".into(), Tag::Short(if despawns { 0 } else { -32768 }));
    host.summon(dimension, "minecraft:item", at, nbt)
}

// ---- skin shells -----------------------------------------------------------------------------
//
// An item can only draw a model from the resource packs, never a player's downloaded skin, so a
// limb on the ground or in flight is drawn by an invisible stand-in that follows its item: a
// mannequin (it carries the owner's profile, so the client downloads that skin), or an invisible
// marker armour stand if this build of Horizon can't make mannequins. `render_living_pre` hands us
// a draw at the stand-in's feet; `render.rs` cancels it and draws the limb in the owner's skin at
// the item. The item stays the authority (physics, saving, pickup); its ground model is empty.
// Horizon only lets entities ride mobs, vehicles and seats, not items, so the shell is moved to
// its item every tick instead of riding it.

pub const SHELL_PREFIX: &str = "goudatry_limb|";

/// What a shell's custom name tells the client: which limb, when it came off (its decay), whose
/// it is (the local player's own skin needs no lookup) and the skin's hash (anyone else's).
#[derive(Clone, Debug, PartialEq)]
pub struct ShellTag {
    pub region: Region,
    pub severed_at: i64,
    pub owner: u128,
    pub hash: String,
    pub slim: bool,
}

impl ShellTag {
    pub fn name(&self) -> String {
        let slim = if self.slim { "s" } else { "w" };
        format!("{SHELL_PREFIX}{}|{}|{:032x}|{}|{slim}", self.region.key(), self.severed_at, self.owner, self.hash)
    }
    pub fn parse(name: &str) -> Option<ShellTag> {
        let mut it = name.strip_prefix(SHELL_PREFIX)?.split('|');
        let region = Region::from_key(it.next()?)?;
        let severed_at = it.next()?.parse().ok()?;
        let owner = u128::from_str_radix(it.next()?, 16).ok()?;
        let hash = it.next().unwrap_or("").to_string();
        let slim = it.next() == Some("s");
        Some(ShellTag { region, severed_at, owner, hash, slim })
    }
    /// The same, read from a severed limb or head stack (for drawing it in a hand).
    pub fn of_stack(stack: &mod_api::ItemStack) -> Option<ShellTag> {
        let nbt = stack.components()?.as_nbt();
        let Some(Tag::Compound(c)) = nbt.get(&"minecraft:custom_data".into()) else { return None };
        let region = Region::from_key(&string(c, "region"))?;
        let hash = nbt.get(&"minecraft:profile".into()).map(profile_hash).unwrap_or_default();
        Some(ShellTag {
            region,
            severed_at: long(c, "severed_at"),
            owner: parse_uuid(&string(c, "owner")).unwrap_or(0),
            hash,
            slim: matches!(c.get(&"slim".into()), Some(Tag::Byte(1))),
        })
    }
}

fn summon_shell(host: &mut dyn ServerHost, dimension: &str, at: V3, tag: &ShellTag) -> Option<u32> {
    let mut nbt = Compound::new();
    nbt.insert("CustomName".into(), s(&tag.name()));
    nbt.insert("CustomNameVisible".into(), Tag::Byte(0));
    nbt.insert("Invulnerable".into(), Tag::Byte(1));
    nbt.insert("Silent".into(), Tag::Byte(1));
    nbt.insert("NoGravity".into(), Tag::Byte(1));
    nbt.insert("NoAI".into(), Tag::Byte(1));
    nbt.insert("PersistenceRequired".into(), Tag::Byte(1));
    // Not invisible: `render.rs` cancels its drawing, and if a client ever didn't ask
    // `render_living_pre` a visible frog says so at once.
    let id = host.summon(dimension, SHELL_KIND, at, nbt);
    let mut l = limbs();
    match id {
        Some(id) => {
            l.stats.made += 1;
            l.shells.insert(id);
        }
        None => l.stats.failed += 1,
    }
    id
}

fn is_shell(host: &dyn Host, e: EntityRef) -> bool {
    e.name(host).is_some_and(|n| n.starts_with(SHELL_PREFIX))
}

/// Give a limb that has lost its shell (or never had one: limbs from before shells) a new one,
/// from what its stack stores.
fn respawn_shell(host: &mut dyn ServerHost, id: u32, dimension: &str) -> Option<u32> {
    let e = host.entity(id)?;
    let at = e.position(&*host)?;
    let stack = host.item_entity(e)?.stack(&*host)?;
    let nbt = stack.components()?.as_nbt();
    let Some(Tag::Compound(data)) = nbt.get(&"minecraft:custom_data".into()) else { return None };
    let hash = nbt.get(&"minecraft:profile".into()).map(profile_hash).unwrap_or_default();
    let tag = ShellTag {
        region: Region::from_key(&string(data, "region"))?,
        severed_at: long(data, "severed_at"),
        owner: parse_uuid(&string(data, "owner")).unwrap_or(0),
        hash,
        slim: matches!(data.get(&"slim".into()), Some(Tag::Byte(1))),
    };
    summon_shell(host, dimension, at, &tag)
}

/// Every tick: each shell to its limb's position.
fn follow(host: &mut dyn ServerHost) {
    let pairs: Vec<(u32, u32)> =
        limbs().carriers.iter().filter_map(|(&id, c)| c.shell.map(|sh| (id, sh))).collect();
    for (item, shell) in pairs {
        let (Some(i), Some(sh)) = (host.entity(item), host.entity(shell)) else { continue };
        let (Some(to), Some(at)) = (i.position(&*host), sh.position(&*host)) else { continue };
        if len(sub(to, at)) > 1e-4 {
            sh.teleport_to(host, to, None);
        }
    }
}

pub fn stats() -> (usize, usize, ShellStats) {
    let l = limbs();
    let limbs_n = l.carriers.values().filter(|c| c.shelled).count();
    let shelled = l.carriers.values().filter(|c| c.shell.is_some()).count();
    (limbs_n, shelled, l.stats)
}

/// Make a cut real: the limb flies off the joint, the crush or cut sounds, the owner is told.
pub fn run_sever(host: &mut dyn ServerHost, fx: SeverFx) {
    let Some(player) = host.player(fx.uuid) else { return };
    let Some(pose) = pose_of(&*host, player) else { return };
    let (origin, motion) = {
        let mut l = limbs();
        let tick = l.tick;
        let rng = l.rng.get_or_insert_with(|| Rng::new(0x11B5 ^ tick));
        launch(&pose, fx.root, fx.source, rng)
    };
    let level = player.level(&*host);
    if let Some(level) = level {
        let pitch = 0.9 + 0.2 * (fx.token % 1000) as f32 / 1000.0;
        level.play_sound(host, "goudatry:injury.sever", origin, SoundSource::Players, 1.0, pitch);
        if fx.crushed {
            let volume = if fx.primary { 1.3 } else { 1.1 };
            level.play_sound(host, "goudatry:injury.crush", origin, SoundSource::Players, volume, pitch);
        }
    }
    let label = fx.root.label();
    if fx.drop_item {
        let skin = skin(fx.uuid);
        let mut data = Compound::new();
        data.insert("owner".into(), s(&uuid_string(fx.uuid)));
        data.insert("epoch".into(), Tag::Long(fx.epoch as i64));
        data.insert("region".into(), s(fx.root.key()));
        data.insert("token".into(), Tag::Long(fx.token as i64));
        data.insert("severed_at".into(), Tag::Long(pose.game_time));
        data.insert("slim".into(), Tag::Byte(i8::from(skin.slim)));
        let mut components = Compound::new();
        components.insert("minecraft:custom_data".into(), Tag::Compound(data));
        components.insert("minecraft:item_name".into(), s(label));
        components.insert("minecraft:profile".into(), profile_nbt(fx.uuid, &skin));
        let item = item_nbt(SEVERED_LIMB, components);
        if let Some(id) = summon_carrier(host, &pose.dimension, origin, motion, item, false) {
            let tag = ShellTag {
                region: fx.root,
                severed_at: pose.game_time,
                owner: fx.uuid,
                hash: skin.hash.clone(),
                slim: skin.slim,
            };
            let shell = summon_shell(host, &pose.dimension, origin, &tag);
            limbs().carriers.insert(
                id,
                Carrier {
                    dimension: pose.dimension.clone(),
                    owner: fx.uuid,
                    epoch: fx.epoch,
                    label: label.to_string(),
                    thrown: pose.game_time,
                    head: false,
                    shelled: true,
                    retired_at: None,
                    shell,
                },
            );
        }
    }
    let line = if !fx.primary {
        format!("{label} {}.", fx.verb)
    } else if fx.drop_item {
        format!("{label} {}. Bandage the stump; recover the limb for surgery.", fx.verb)
    } else {
        format!("Test amputation: {label}. The limb is genuinely missing; /injury reset restores all limbs.")
    };
    let _ = player.tell(host, Text::literal(line));
}

/// The beheaded player's head comes off as a vanilla player head in their skin.
pub fn drop_head(host: &mut dyn ServerHost, uuid: u128, epoch: u64) {
    let Some(player) = host.player(uuid) else { return };
    let Some(pose) = pose_of(&*host, player) else { return };
    let skin = skin(uuid);
    let mut data = Compound::new();
    data.insert("goudatry_beheaded".into(), Tag::Byte(1));
    data.insert("death_epoch".into(), Tag::Long(epoch as i64));
    data.insert("owner".into(), s(&uuid_string(uuid)));
    data.insert("region".into(), s(Region::Head.key()));
    data.insert("severed_at".into(), Tag::Long(pose.game_time));
    data.insert("slim".into(), Tag::Byte(i8::from(skin.slim)));
    let mut components = Compound::new();
    components.insert("minecraft:custom_data".into(), Tag::Compound(data));
    let name = if skin.name.is_empty() { "Someone".to_string() } else { skin.name.clone() };
    let label = format!("{name}'s severed head");
    components.insert("minecraft:custom_name".into(), s(&label));
    components.insert("minecraft:profile".into(), profile_nbt(uuid, &skin));
    let at = add(pose.feet, [0.0, 0.82 * pose.height, 0.0]);
    let motion = add(scale(pose.velocity, 0.25), [0.0, 0.12, 0.0]);
    if let Some(id) = summon_carrier(host, &pose.dimension, at, motion, item_nbt(SEVERED_HEAD, components), true) {
        let tag = ShellTag {
            region: Region::Head,
            severed_at: pose.game_time,
            owner: uuid,
            hash: skin.hash.clone(),
            slim: skin.slim,
        };
        let shell = summon_shell(host, &pose.dimension, at, &tag);
        limbs().carriers.insert(
            id,
            Carrier {
                dimension: pose.dimension,
                owner: uuid,
                epoch,
                label,
                thrown: pose.game_time,
                head: true,
                shelled: true,
                retired_at: None,
                shell,
            },
        );
    }
}

// ---- carriers --------------------------------------------------------------------------------

pub fn on_entity_join(entity: u32) {
    limbs().joins.push(entity);
}

/// A mannequin or armour stand joined: if it's one of our shells, adopt it or clear it away.
pub fn on_shell_join(entity: u32) {
    limbs().shells.insert(entity);
}

fn custom_data(host: &dyn Host, entity: EntityRef) -> Option<(String, Compound)> {
    let item = host.item_entity(entity)?;
    let stack = item.stack(host)?;
    let id = stack.item().id(host);
    let nbt = stack.components()?.as_nbt();
    match nbt.get(&"minecraft:custom_data".into()) {
        Some(Tag::Compound(c)) => Some((id, c.clone())),
        _ => None,
    }
}

fn long(c: &Compound, k: &str) -> i64 {
    match c.get(&k.into()) {
        Some(Tag::Long(v)) => *v,
        Some(Tag::Int(v)) => i64::from(*v),
        _ => 0,
    }
}
fn string(c: &Compound, k: &str) -> String {
    match c.get(&k.into()) {
        Some(Tag::String(v)) => v.to_string_lossy(),
        _ => String::new(),
    }
}
fn parse_uuid(s: &str) -> Option<u128> {
    let hex: String = s.chars().filter(|c| *c != '-').collect();
    (hex.len() == 32).then(|| u128::from_str_radix(&hex, 16).ok()).flatten()
}

/// Once a tick: adopt limbs that came back with their chunk or were dropped from an inventory,
/// retire the ones whose owner died or was reset, despawn retired ones after 10 minutes, and tell
/// each player about the carriers near them.
pub fn tick(host: &mut dyn ServerHost, epochs: &HashMap<u128, u64>) {
    let joins = {
        let mut l = limbs();
        l.tick += 1;
        std::mem::take(&mut l.joins)
    };
    for id in joins {
        let Some(e) = host.entity(id) else { continue };
        let Some((item_id, data)) = custom_data(&*host, e) else { continue };
        let old_head = item_id == "minecraft:player_head" && matches!(data.get(&"goudatry_beheaded".into()), Some(Tag::Byte(1)));
        let head = old_head || item_id == SEVERED_HEAD;
        if item_id != SEVERED_LIMB && !head {
            continue;
        }
        let Some(item) = host.item_entity(e) else { continue };
        item.set_never_pickup(host);
        let dimension =
            e.level(&*host).and_then(|lv| lv.dimension().id(&*host)).map(|d| d.to_string()).unwrap_or_default();
        let label = if head {
            "Severed head".to_string()
        } else {
            Region::from_key(&string(&data, "region")).map_or("Severed limb", |r| r.label()).to_string()
        };
        let owner = parse_uuid(&string(&data, "owner")).unwrap_or(0);
        let epoch = long(&data, if head { "death_epoch" } else { "epoch" }) as u64;
        let mut l = limbs();
        let c = l.carriers.entry(id).or_insert(Carrier {
            dimension,
            owner,
            epoch,
            label,
            thrown: i64::MIN,
            head,
            shelled: !old_head,
            retired_at: None,
            shell: None,
        });
        let _ = c;
    }
    follow(host);

    let tick = limbs().tick;
    if tick % 10 != 0 {
        return;
    }
    // Gone (picked up, burnt, unloaded) or due to despawn.
    let ids: Vec<u32> = limbs().carriers.keys().copied().collect();
    let mut gone = Vec::new();
    let mut expire = Vec::new();
    let mut reshell = Vec::new();
    for id in ids {
        let Some(e) = host.entity(id) else {
            gone.push(id);
            continue;
        };
        if host.item_entity(e).is_none() {
            gone.push(id);
            continue;
        }
        let mut l = limbs();
        let Some(c) = l.carriers.get_mut(&id) else { continue };
        if c.shelled && c.shell.and_then(|s| host.entity(s)).is_none() {
            reshell.push((id, c.dimension.clone()));
        }
        if !c.head && c.retired_at.is_none() && epochs.get(&c.owner).is_some_and(|&ep| ep != c.epoch) {
            c.retired_at = Some(tick);
        }
        if c.retired_at.is_some_and(|t| tick - t >= 12_000) {
            expire.push(e);
        }
    }
    for e in expire {
        e.discard(host);
        gone.push(e.id());
    }
    // Shells nobody claims: one lying on a shell-less limb (both came back with a chunk) is
    // adopted, any other (its limb was picked up or burnt while unloaded) is cleared away.
    let loose: Vec<u32> = {
        let l = limbs();
        let claimed: std::collections::HashSet<u32> = l.carriers.values().filter_map(|c| c.shell).collect();
        l.shells.iter().copied().filter(|s| !claimed.contains(s)).collect()
    };
    for shell in loose {
        let Some(e) = host.entity(shell) else {
            limbs().shells.remove(&shell);
            continue;
        };
        if !is_shell(&*host, e) {
            limbs().shells.remove(&shell);
            continue;
        }
        // A mannequin or armour stand from the builds before frogs: never drawn, so cleared.
        if e.kind(&*host).map(|k| k.id(&*host)).as_deref() != Some(SHELL_KIND) {
            e.discard(host);
            let mut l = limbs();
            l.shells.remove(&shell);
            l.stats.cleared += 1;
            continue;
        }
        let at = e.position(&*host);
        let near = reshell.iter().position(|(id, _)| {
            let p = host.entity(*id).and_then(|i| i.position(&*host));
            matches!((p, at), (Some(p), Some(a)) if len(sub(p, a)) < 1.5)
        });
        match near {
            Some(k) => {
                let (id, _) = reshell.swap_remove(k);
                if let Some(c) = limbs().carriers.get_mut(&id) {
                    c.shell = Some(shell);
                }
            }
            None => {
                e.discard(host);
                limbs().shells.remove(&shell);
            }
        }
    }
    for (id, dimension) in reshell {
        let shell = respawn_shell(host, id, &dimension);
        if let Some(c) = limbs().carriers.get_mut(&id) {
            c.shell = shell;
        }
    }
    let shells: Vec<u32> = {
        let mut l = limbs();
        let shells: Vec<u32> = gone.iter().filter_map(|id| l.carriers.remove(id).and_then(|c| c.shell)).collect();
        for sh in &shells {
            l.shells.remove(sh);
        }
        shells
    };
    for shell in shells {
        if let Some(e) = host.entity(shell) {
            e.discard(host);
        }
    }
    let Some(sync) = net::CARRIERS.get() else { return };
    let views: Vec<(String, V3, CarrierView)> = {
        let l = limbs();
        l.carriers
            .iter()
            .filter_map(|(&id, c)| {
                let pos = host.entity(id)?.position(&*host)?;
                Some((
                    c.dimension.clone(),
                    pos,
                    CarrierView { entity: id as i32, label: c.label.clone(), thrown: c.thrown },
                ))
            })
            .collect()
    };
    for p in host.players().server_players() {
        let (Some(dim), Some(at)) = (p.dimension(&*host), p.entity().position(&*host)) else { continue };
        let dim = dim.to_string();
        let carriers: Vec<CarrierView> = views
            .iter()
            .filter(|(d, pos, _)| *d == dim && len(sub(*pos, at)) < 64.0)
            .map(|(_, _, v)| v.clone())
            .collect();
        let _ = sync.send(host, p, &CarrierSync { carriers });
    }
}

/// A right-click on a carrier: into the inventory, if it's within reach.
pub fn pickup(host: &mut dyn ServerHost, player: PlayerRef, entity: u32) {
    if !limbs().carriers.contains_key(&entity) {
        return;
    }
    let Some(e) = host.entity(entity) else { return };
    let (Some(eye), Some(bb)) = (player.entity().eye_position(&*host), e.bounding_box(&*host)) else { return };
    let alive = host.living(player.entity()).and_then(|l| l.health(&*host)).is_some_and(|h| h > 0.0);
    if !alive || player.game_mode(&*host) == Some(mod_api::GameMode::Spectator) {
        return;
    }
    // Nearest point of the box (inflated 0.3) within reach + 1.
    let near: V3 = std::array::from_fn(|k| eye[k].clamp(bb[0][k] - 0.3, bb[1][k] + 0.3));
    if len(sub(near, eye)) > 5.5 {
        return;
    }
    let Some(item) = host.item_entity(e) else { return };
    let Some(stack) = item.stack(&*host) else { return };
    if player.give_stack(host, stack).is_ok() {
        e.discard(host);
        let shell = limbs().carriers.remove(&entity).and_then(|c| c.shell);
        if let Some(id) = shell {
            limbs().shells.remove(&id);
            if let Some(e) = host.entity(id) {
                e.discard(host);
            }
        }
        if let Some(level) = player.level(&*host) {
            let at = scale(add(bb[0], bb[1]), 0.5);
            level.play_sound(host, "minecraft:entity.item.pickup", at, SoundSource::Players, 0.2, 1.4);
        }
    }
}

/// What the item model needs from a severed-limb stack: its region, the owner's arm width and
/// the tick it came off.
pub fn limb_data(stack: &mod_api::ItemStack) -> Option<(Region, bool, i64)> {
    let nbt = stack.components()?.as_nbt();
    let Some(Tag::Compound(c)) = nbt.get(&"minecraft:custom_data".into()) else { return None };
    let region = Region::from_key(&string(c, "region"))?;
    let slim = matches!(c.get(&"slim".into()), Some(Tag::Byte(1)));
    Some((region, slim, long(c, "severed_at")))
}

/// The item model `goudatry:limb_kind` case for a limb.
pub fn limb_kind(r: Region, slim: bool) -> &'static str {
    match (r, slim) {
        (Region::LeftUpperArm | Region::RightUpperArm, false) => "arm",
        (Region::LeftUpperArm | Region::RightUpperArm, true) => "arm_slim",
        (Region::LeftForearm | Region::RightForearm, false) => "forearm",
        (Region::LeftForearm | Region::RightForearm, true) => "forearm_slim",
        (Region::LeftThigh | Region::RightThigh, _) => "leg",
        _ => "shin",
    }
}

/// `Hashing.sha1().hashUnencodedChars(hash)`: SHA-1 over the UTF-16LE code units, as vanilla
/// names a downloaded skin's texture.
pub fn sha1_utf16_hex(text: &str) -> String {
    let bytes: Vec<u8> = text.encode_utf16().flat_map(|u| u.to_le_bytes()).collect();
    sha1(&bytes).iter().map(|b| format!("{b:02x}")).collect()
}

fn sha1(data: &[u8]) -> [u8; 20] {
    let mut h: [u32; 5] = [0x67452301, 0xEFCDAB89, 0x98BADCFE, 0x10325476, 0xC3D2E1F0];
    let mut msg = data.to_vec();
    let bit_len = (data.len() as u64).wrapping_mul(8);
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());
    for chunk in msg.chunks(64) {
        let mut w = [0u32; 80];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([chunk[4 * i], chunk[4 * i + 1], chunk[4 * i + 2], chunk[4 * i + 3]]);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }
        let (mut a, mut b, mut c, mut d, mut e) = (h[0], h[1], h[2], h[3], h[4]);
        for (i, wi) in w.iter().enumerate() {
            let (f, k) = match i {
                0..=19 => ((b & c) | (!b & d), 0x5A827999),
                20..=39 => (b ^ c ^ d, 0x6ED9EBA1),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8F1BBCDC),
                _ => (b ^ c ^ d, 0xCA62C1D6),
            };
            let t = a.rotate_left(5).wrapping_add(f).wrapping_add(e).wrapping_add(k).wrapping_add(*wi);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = t;
        }
        for (x, y) in h.iter_mut().zip([a, b, c, d, e]) {
            *x = x.wrapping_add(y);
        }
    }
    let mut out = [0u8; 20];
    for (i, v) in h.iter().enumerate() {
        out[4 * i..4 * i + 4].copy_from_slice(&v.to_be_bytes());
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn shell_name_round_trip() {
        use super::{Region, ShellTag};
        let t = ShellTag {
            region: Region::LeftShin,
            severed_at: 123_456,
            owner: 0xABCD << 64 | 7,
            hash: "f00d".into(),
            slim: true,
        };
        assert_eq!(ShellTag::parse(&t.name()), Some(t.clone()));
        let none = ShellTag { hash: String::new(), slim: false, ..t };
        assert_eq!(ShellTag::parse(&none.name()), Some(none));
        assert_eq!(ShellTag::parse("Steve"), None);
    }

    #[test]
    fn sha1_known() {
        let h: String = super::sha1(b"abc").iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(h, "a9993e364706816aba3e25717850c26c9cd0d89d");
    }
}
