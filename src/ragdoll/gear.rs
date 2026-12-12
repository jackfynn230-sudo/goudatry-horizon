//! What a downed body wears and holds, for drawing on its ragdoll and corpse. A client reads no
//! other body's equipment, so the server sends it: each slot's item, whether it shines (an
//! enchantment glint) and its dye (leather), in the knock packet and in a corpse's tag.

use mod_api::{EntityRef, EquipmentSlot, Hand, Host, ItemStack, PayloadCodec, Tag};

pub const HEAD: usize = 0;
pub const CHEST: usize = 1;
pub const LEGS: usize = 2;
pub const FEET: usize = 3;
pub const MAIN: usize = 4;
pub const OFF: usize = 5;
pub const SLOTS: usize = 6;

/// One slot: the item id ("" for empty), its glint, and its dye (0xRRGGBB, -1 for none).
#[derive(PayloadCodec, Clone, Debug, PartialEq, Default)]
pub struct Gear {
    pub item: String,
    pub foil: bool,
    pub dye: i32,
}

impl Gear {
    pub fn is_empty(&self) -> bool {
        self.item.is_empty()
    }
}

/// Leather armour's colour when it isn't dyed (`DyedItemColor.LEATHER_COLOR`).
pub const LEATHER: u32 = 0xA0_6540;

/// The six slots of a living body (server side).
pub fn read(host: &dyn Host, e: EntityRef) -> Vec<Gear> {
    let Some(living) = host.living(e) else { return Vec::new() };
    let slots = [EquipmentSlot::Head, EquipmentSlot::Chest, EquipmentSlot::Legs, EquipmentSlot::Feet];
    let mut out: Vec<Gear> = slots.iter().map(|s| of_stack(host, living.equipment(host, *s))).collect();
    out.push(of_stack(host, living.hand_item(host, Hand::Main)));
    out.push(of_stack(host, living.hand_item(host, Hand::Off)));
    if out.iter().all(Gear::is_empty) {
        return Vec::new();
    }
    out
}

fn of_stack(host: &dyn Host, stack: Option<ItemStack>) -> Gear {
    let Some(stack) = stack.filter(|s| s.count() > 0) else { return Gear { dye: -1, ..Gear::default() } };
    let nbt = stack.components().map(|c| c.as_nbt());
    let foil = nbt.is_some_and(|n| {
        match n.get(&"minecraft:enchantment_glint_override".into()) {
            Some(Tag::Byte(b)) => *b != 0,
            _ => match n.get(&"minecraft:enchantments".into()) {
                Some(Tag::Compound(c)) => match c.get(&"levels".into()) {
                    Some(Tag::Compound(l)) => !l.is_empty(),
                    _ => !c.is_empty(),
                },
                _ => false,
            },
        }
    });
    let dye = nbt
        .and_then(|n| match n.get(&"minecraft:dyed_color".into()) {
            Some(Tag::Int(rgb)) => Some(*rgb & 0xFF_FFFF),
            Some(Tag::Compound(c)) => match c.get(&"rgb".into()) {
                Some(Tag::Int(rgb)) => Some(*rgb & 0xFF_FFFF),
                _ => None,
            },
            _ => None,
        })
        .unwrap_or(-1);
    Gear { item: stack.item().id(host).to_string(), foil, dye }
}

/// The equipment asset an armour item is drawn with, and whether it goes on the leggings layer:
/// `minecraft:iron_chestplate` is `minecraft:iron` on the humanoid layer. None for an item that
/// isn't armour (a pumpkin, a skull, an elytra: left off).
pub fn armour(item: &str) -> Option<(String, bool)> {
    let (ns, path) = item.split_once(':').unwrap_or(("minecraft", item));
    if path == "turtle_helmet" {
        return Some((format!("{ns}:turtle_scute"), false));
    }
    let (material, piece) = path.rsplit_once('_')?;
    if !matches!(piece, "helmet" | "chestplate" | "leggings" | "boots") {
        return None;
    }
    let material = match material {
        "golden" => "gold",
        m => m,
    };
    Some((format!("{ns}:{material}"), piece == "leggings"))
}

/// The texture of an equipment asset's humanoid layer (`ns:entity/equipment/humanoid/iron`).
pub fn armour_texture(asset: &str, leggings: bool, overlay: bool) -> String {
    let (ns, name) = asset.split_once(':').unwrap_or(("minecraft", asset));
    let layer = if leggings { "humanoid_leggings" } else { "humanoid" };
    let suffix = if overlay { "_overlay" } else { "" };
    format!("{ns}:entity/equipment/{layer}/{name}{suffix}")
}

/// The ways to name that texture to the draw, best first: vanilla's without its namespace (as
/// the mob textures are given, `entity/zombie/zombie`), then with it.
pub fn armour_textures(asset: &str, leggings: bool, overlay: bool) -> Vec<String> {
    let full = armour_texture(asset, leggings, overlay);
    match full.strip_prefix("minecraft:") {
        Some(bare) => vec![bare.to_string(), full.clone()],
        None => vec![full],
    }
}

/// The slots as a corpse tag field: `item,foil,dye` joined by `;` (no `|` in item ids).
pub fn encode(gear: &[Gear]) -> String {
    gear.iter().map(|g| format!("{},{},{}", g.item, u8::from(g.foil), g.dye)).collect::<Vec<_>>().join(";")
}

pub fn decode(s: &str) -> Vec<Gear> {
    if s.is_empty() {
        return Vec::new();
    }
    s.split(';')
        .map(|slot| {
            let mut it = slot.split(',');
            let item = it.next().unwrap_or("").to_string();
            let foil = it.next() == Some("1");
            let dye = it.next().and_then(|d| d.parse().ok()).unwrap_or(-1);
            Gear { item, foil, dye }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn armour_items_name_their_assets() {
        assert_eq!(armour("minecraft:iron_chestplate"), Some(("minecraft:iron".into(), false)));
        assert_eq!(armour("minecraft:golden_leggings"), Some(("minecraft:gold".into(), true)));
        assert_eq!(armour("minecraft:turtle_helmet"), Some(("minecraft:turtle_scute".into(), false)));
        assert_eq!(armour("minecraft:diamond_sword"), None);
        assert_eq!(armour("minecraft:carved_pumpkin"), None);
        assert_eq!(armour_texture("minecraft:leather", true, true), "minecraft:entity/equipment/humanoid_leggings/leather_overlay");
        assert_eq!(armour_textures("minecraft:iron", false, false)[0], "entity/equipment/humanoid/iron");
    }

    #[test]
    fn gear_round_trips_through_a_tag() {
        let g = vec![
            Gear { item: "minecraft:leather_helmet".into(), foil: true, dye: 0x12_3456 },
            Gear { item: String::new(), foil: false, dye: -1 },
            Gear { item: "minecraft:iron_sword".into(), foil: false, dye: -1 },
        ];
        assert_eq!(decode(&encode(&g)), g);
        assert!(decode("").is_empty());
    }
}
