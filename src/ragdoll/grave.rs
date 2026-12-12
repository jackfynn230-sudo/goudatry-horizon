//! Player graves (`docs/PHASE3.md`, Jack's picks Dec 12): a player who dies leaves their body
//! where they fell, holding everything they dropped. Anyone can open it like a chest (right-click
//! the body) and take the items; it stays until it is emptied (no timeout, through logouts and
//! restarts), then sinks away. Experience still drops as vanilla orbs.
//!
//! The body is a corpse shell (`server::summon_corpse`) whose tag says it is a grave; its items
//! are an attachment on the shell, saved with it. The menu is a native mod menu, which moves
//! nothing itself: the server holds the items and gives a clicked stack to the clicker, then shows
//! every viewer the new contents, so several players can loot one body at once without copies.

use super::server::{self, CorpseTag, CORPSE_TICKS, EMPTIED, GRAVE, SINK};
use crate::math::*;
use mod_api::{AttachmentCodec, AttachmentError, AttachmentType, Compound, Holder, ItemStack, MenuReplace, ServerHost, Tag, Text};
use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, OnceLock};

/// Slots a menu shows (6 rows); more items wait and fill the slots emptied.
pub const SHOWN: usize = 54;
/// How far from the body a player may open it, and keep it open.
const REACH: f64 = 6.0;
const KEEP_OPEN: f64 = 8.0;

/// What a grave saves: whose it is (the menu's title) and its items, as item NBT.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Saved {
    pub name: String,
    pub items: Vec<Option<Compound>>,
}

pub static ITEMS: AttachmentType<Saved> = AttachmentType {
    namespace: "goudatry",
    name: "grave",
    default: Saved::default,
    codec: Some(AttachmentCodec { encode, decode }),
    copy_on_death: false,
    sync: false,
};

fn encode(s: &Saved) -> Result<Compound, AttachmentError> {
    let mut c = Compound::new();
    c.insert("name".into(), Tag::String(s.name.as_str().into()));
    let items = s.items.iter().map(|i| Tag::Compound(i.clone().unwrap_or_default())).collect();
    c.insert("items".into(), Tag::List(items));
    Ok(c)
}

fn decode(c: &Compound) -> Result<Saved, AttachmentError> {
    let name = match c.get(&"name".into()) {
        Some(Tag::String(s)) => s.to_string_lossy().to_string(),
        _ => String::new(),
    };
    let Some(Tag::List(list)) = c.get(&"items".into()) else { return Err(AttachmentError::Decode) };
    let items = list
        .iter()
        .map(|t| match t {
            Tag::Compound(c) if !c.is_empty() => Some(c.clone()),
            _ => None,
        })
        .collect();
    Ok(Saved { name, items })
}

/// A player who just died: where, what they wore, and (once `living_drops` hands them over)
/// their items.
struct Death {
    uuid: u128,
    name: String,
    gear: String,
    at: V3,
    yaw: f32,
    kick: V3,
    dimension: String,
    items: Vec<Compound>,
    /// Fell out of the world: no body (vanilla loses the items too).
    void: bool,
}

/// A grave someone has open: its items and who is looking.
struct Open {
    name: String,
    items: Vec<Option<ItemStack>>,
    viewers: Vec<(u128, i32)>,
}

#[derive(Default)]
struct State {
    deaths: HashMap<u32, Death>,
    open: HashMap<u32, Open>,
    /// Players asking to open a grave (by its shell), from a right-click.
    asks: Vec<(u128, u32)>,
    clicks: Vec<(u128, i32, i32)>,
    seed: u64,
}

fn state() -> MutexGuard<'static, State> {
    static S: OnceLock<Mutex<State>> = OnceLock::new();
    S.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner())
}

// ---- hooks --------------------------------------------------------------------------------------

/// A player died (`living_death`, before their drops): note where and what they wore.
pub fn on_death(host: &dyn ServerHost, entity: u32) {
    let Some(p) = host.players().server_players().into_iter().find(|p| p.entity().id() == entity) else { return };
    let e = p.entity();
    let Some(at) = e.position(host) else { return };
    let Some(dimension) = p.dimension(host) else { return };
    let uuid = p.uuid();
    let skin = crate::injury::limbs::skin(uuid);
    let name = if skin.name.is_empty() { "Someone".to_string() } else { skin.name };
    let death = Death {
        uuid,
        name,
        gear: super::gear::encode(&super::gear::read(host, e)),
        at,
        yaw: e.rotation(host).map_or(0.0, |r| r[0]),
        kick: e.velocity(host).unwrap_or([0.0; 3]),
        dimension: dimension.to_string(),
        items: Vec::new(),
        void: false,
    };
    state().deaths.insert(entity, death);
}

/// A dying player's drops (`living_drops`): their items go into the body instead. Experience
/// isn't in the list (it drops as orbs). Out of the world, nothing changes.
pub fn on_drops(host: &dyn mod_api::Host, entity: u32, damage_type: &str, drops: &mut Vec<mod_api::ItemDrop>) {
    let mut s = state();
    let Some(d) = s.deaths.get_mut(&entity) else { return };
    if damage_type.ends_with("out_of_world") {
        d.void = true;
        return;
    }
    let mut keep = Vec::new();
    for drop in drops.drain(..) {
        match (drop.stack.count() > 0).then(|| drop.stack.to_nbt(host)).flatten() {
            Some(nbt) => d.items.push(nbt),
            None => keep.push(drop),
        }
    }
    *drops = keep;
}

/// A player asks to open the body with shell `shell` (a right-click on it, or on its shell).
pub fn ask(uuid: u128, shell: u32) {
    state().asks.push((uuid, shell));
}

/// A click in a menu a mod opened.
pub fn on_click(uuid: u128, window: i32, slot: i32) {
    state().clicks.push((uuid, window, slot));
}

/// A menu a mod opened closed.
pub fn on_closed(uuid: u128, window: i32) {
    for g in state().open.values_mut() {
        g.viewers.retain(|v| *v != (uuid, window));
    }
}

// ---- the tick -------------------------------------------------------------------------------------

pub fn tick(host: &mut dyn ServerHost, now: i64) {
    let (deaths, asks, clicks) = {
        let mut s = state();
        (std::mem::take(&mut s.deaths), std::mem::take(&mut s.asks), std::mem::take(&mut s.clicks))
    };
    for (entity, d) in deaths {
        // Only a death that happened (another mod may have cancelled it): still at 0 health.
        let dead = host.entity(entity).and_then(|e| host.living(e)).and_then(|l| l.health(&*host)).is_none_or(|h| h <= 0.0);
        if !d.void && dead {
            lay(host, now, entity, d);
        } else if !d.void {
            // Not dead after all: give back what was taken.
            for nbt in &d.items {
                if let (Some(stack), Some(p)) = (ItemStack::from_nbt(&*host, nbt), host.player(d.uuid)) {
                    let _ = p.give_stack(host, stack);
                }
            }
        }
    }
    for (uuid, shell) in asks {
        open(host, now, uuid, shell);
    }
    for (uuid, window, slot) in clicks {
        click(host, now, uuid, window, slot);
    }
    keep_open(host);
}

/// Lay a dead player's body: a grave if they had items, else a corpse that sinks away.
fn lay(host: &mut dyn ServerHost, now: i64, entity: u32, d: Death) {
    let skin = crate::injury::limbs::skin(d.uuid);
    let seed = {
        let mut s = state();
        s.seed = s.seed.wrapping_mul(6364136223846793005).wrapping_add(now as u64 ^ u64::from(entity));
        (s.seed >> 32) as u32
    };
    let grave = !d.items.is_empty();
    let tag = CorpseTag {
        kind: "minecraft:player".into(),
        entity,
        died: now,
        kick: d.kick,
        seed,
        yaw: d.yaw,
        gear: d.gear,
        variant: String::new(),
        grave: if grave { GRAVE } else { 0 },
        owner: d.uuid,
        hash: skin.hash,
        slim: skin.slim,
    };
    let Some(shell) = server::summon_corpse(host, &d.dimension, d.at, &tag) else {
        // No body: the items drop where they died after all.
        for nbt in &d.items {
            if let Some(stack) = ItemStack::from_nbt(&*host, nbt) {
                drop_at(host, &d.dimension, d.at, &stack);
            }
        }
        return;
    };
    if !grave {
        server::expire(shell, now + CORPSE_TICKS);
        return;
    }
    let saved = Saved { name: d.name, items: d.items.into_iter().map(Some).collect() };
    if ITEMS.set(host, Holder::Entity(shell), saved).is_err() {
        // Nowhere to keep them: back on the ground, and the body goes as a corpse does.
        if let Some(e) = host.entity(shell) {
            e.discard(host);
        }
    }
}

fn drop_at(host: &mut dyn ServerHost, dimension: &str, at: V3, stack: &ItemStack) {
    let Some(item) = stack.to_nbt(&*host) else { return };
    let mut nbt = Compound::new();
    nbt.insert("Item".into(), Tag::Compound(item));
    let _ = host.summon(dimension, "minecraft:item", at, nbt);
}

/// Open the body with shell `shell` for player `uuid`, if it is a grave in reach.
fn open(host: &mut dyn ServerHost, now: i64, uuid: u128, shell: u32) {
    let Some(e) = host.entity(shell) else { return };
    if !e.name(&*host).and_then(|n| CorpseTag::parse(&n)).is_some_and(|t| t.holds()) {
        return;
    }
    let Some(p) = host.player(uuid) else { return };
    let (Some(at), Some(me)) = (e.position(&*host), p.entity().position(&*host)) else { return };
    if p.entity().level(&*host) != e.level(&*host) || len(sub(at, me)) > REACH {
        return;
    }
    if !state().open.contains_key(&shell) {
        let Some(saved) = ITEMS.get_existing(host, Holder::Entity(shell)).ok().flatten() else { return };
        let items: Vec<Option<ItemStack>> = saved.items.iter().map(|c| c.as_ref().and_then(|c| ItemStack::from_nbt(&*host, c))).collect();
        if items.iter().all(Option::is_none) {
            empty(host, now, shell);
            return;
        }
        state().open.insert(shell, Open { name: saved.name, items, viewers: Vec::new() });
    }
    let (rows, title, shown) = {
        let s = state();
        let g = &s.open[&shell];
        if g.viewers.iter().any(|v| v.0 == uuid) {
            return;
        }
        (rows(g.items.len()), format!("{}'s body", g.name), shown(&g.items, rows(g.items.len())))
    };
    if let Ok(Some(window)) = host.open_menu(uuid, rows as u8, Text::literal(title), shown, MenuReplace::CloseFirst) {
        if let Some(g) = state().open.get_mut(&shell) {
            g.viewers.push((uuid, window));
        }
    }
}

/// A viewer clicked slot `slot`: the stack there goes to them.
fn click(host: &mut dyn ServerHost, now: i64, uuid: u128, window: i32, slot: i32) {
    let Some((shell, at, stack)) = ({
        let mut s = state();
        s.open.iter_mut().find(|(_, g)| g.viewers.contains(&(uuid, window))).and_then(|(shell, g)| {
            let shown = rows(g.items.len()) * 9;
            let at = usize::try_from(slot).ok().filter(|&i| i < shown && i < g.items.len())?;
            Some((*shell, at, g.items[at].take()?))
        })
    }) else {
        return;
    };
    let given = host.player(uuid).is_some_and(|p| p.give_stack(host, stack.clone()).is_ok());
    {
        let mut s = state();
        let Some(g) = s.open.get_mut(&shell) else { return };
        if given {
            refill(&mut g.items, at);
        } else {
            g.items[at] = Some(stack);
        }
    }
    save(host, shell);
    let (viewers, items, done) = {
        let s = state();
        let Some(g) = s.open.get(&shell) else { return };
        (g.viewers.clone(), g.items.clone(), g.items.iter().all(Option::is_none))
    };
    if done {
        empty(host, now, shell);
        return;
    }
    let shown = shown(&items, rows(items.len()));
    for (viewer, w) in viewers {
        let _ = host.menu_set_items(viewer, w, shown.clone());
    }
}

/// Write a grave's items back to its shell (so they survive an unload or a restart).
fn save(host: &mut dyn ServerHost, shell: u32) {
    let saved = {
        let s = state();
        let Some(g) = s.open.get(&shell) else { return };
        (g.name.clone(), g.items.clone())
    };
    let items = saved.1.iter().map(|i| i.as_ref().and_then(|st| st.to_nbt(&*host))).collect();
    let _ = ITEMS.set(host, Holder::Entity(shell), Saved { name: saved.0, items });
}

/// The last item is gone: close it for everyone, and the body sinks away.
fn empty(host: &mut dyn ServerHost, now: i64, shell: u32) {
    let viewers = state().open.remove(&shell).map(|g| g.viewers).unwrap_or_default();
    for (viewer, _) in viewers {
        host.close_menu(viewer);
    }
    let _ = ITEMS.remove(host, Holder::Entity(shell));
    let Some(e) = host.entity(shell) else { return };
    if let Some(mut tag) = e.name(&*host).and_then(|n| CorpseTag::parse(&n)) {
        tag.grave = EMPTIED;
        tag.died = now - (CORPSE_TICKS - SINK);
        let _ = e.set_custom_name(host, Some(Text::literal(tag.name())));
    }
    server::expire(shell, now + SINK);
}

/// Close it for players who walked off (or died, or left), and forget graves nobody has open.
fn keep_open(host: &mut dyn ServerHost) {
    let open: Vec<(u32, Vec<(u128, i32)>)> = state().open.iter().map(|(s, g)| (*s, g.viewers.clone())).collect();
    for (shell, viewers) in open {
        let body = host.entity(shell).and_then(|e| Some((e.position(&*host)?, e.level(&*host))));
        for (viewer, window) in viewers {
            let near = host.player(viewer).zip(body).is_some_and(|(p, (at, level))| {
                let e = p.entity();
                e.level(&*host) == level && e.position(&*host).is_some_and(|me| len(sub(me, at)) <= KEEP_OPEN)
            });
            if !near {
                if host.player(viewer).is_some() {
                    host.close_menu(viewer);
                }
                on_closed(viewer, window);
            }
        }
        let mut s = state();
        if body.is_none() || s.open.get(&shell).is_some_and(|g| g.viewers.is_empty()) {
            s.open.remove(&shell);
        }
    }
}

// ---- layout ---------------------------------------------------------------------------------------

/// The rows a menu of `n` items shows (1 to 6).
pub fn rows(n: usize) -> usize {
    n.div_ceil(9).clamp(1, SHOWN / 9)
}

/// What a menu of `rows` shows: the first slots' items.
fn shown<T: Clone>(items: &[Option<T>], rows: usize) -> Vec<Option<T>> {
    (0..rows * 9).map(|i| items.get(i).cloned().flatten()).collect()
}

/// A shown slot was emptied: the first item waiting past the shown ones moves into it.
pub fn refill<T>(items: &mut [Option<T>], at: usize) {
    if at >= SHOWN || items.get(at).is_some_and(Option::is_some) {
        return;
    }
    if let Some(k) = (SHOWN..items.len()).find(|&k| items[k].is_some()) {
        items[at] = items[k].take();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_fit_the_items() {
        assert_eq!(rows(0), 1);
        assert_eq!(rows(9), 1);
        assert_eq!(rows(10), 2);
        assert_eq!(rows(41), 5);
        assert_eq!(rows(80), 6);
    }

    #[test]
    fn waiting_items_fill_emptied_slots() {
        let mut items: Vec<Option<u32>> = (0..60).map(Some).collect();
        items[3] = None;
        refill(&mut items, 3);
        assert_eq!(items[3], Some(54));
        assert_eq!(items[54], None);
        // Nothing waits past the shown slots: the slot stays empty.
        let mut few: Vec<Option<u32>> = vec![Some(1), None];
        refill(&mut few, 1);
        assert_eq!(few, vec![Some(1), None]);
        assert_eq!(shown(&few, 1).len(), 9);
    }

    #[test]
    fn saved_items_round_trip() {
        let mut c = Compound::new();
        c.insert("id".into(), Tag::String("minecraft:diamond".into()));
        c.insert("count".into(), Tag::Int(3));
        let s = Saved { name: "Jace".into(), items: vec![Some(c), None] };
        assert_eq!(decode(&encode(&s).unwrap()).unwrap(), s);
    }
}
