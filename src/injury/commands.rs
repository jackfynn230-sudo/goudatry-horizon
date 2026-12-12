//! `/injury diagnostics [player]`, `/injury reset [player]`, and the test commands: `sever`,
//! `behead`, `wound <part> <kind> [damage]` and `break <part>`.

use super::body::{Body, MarkKind, REGIONS, Region};
use super::server::{command_behead, command_sever, command_wound, fresh_body, server};
use mod_api::{Command, CommandArgumentValue, CommandSource, PlayerRef, RunModCommandEvent, ServerHost, Text};

pub fn register(commands: &mut Vec<Command>) {
    commands.push(Command::new("injury diagnostics"));
    commands.push(Command::op("injury diagnostics <player:player>", 2));
    commands.push(Command::op("injury reset [player:player]", 2));
    for (name, _) in SEVER_PARTS {
        commands.push(Command::op(&format!("injury sever {name}"), 2));
    }
    commands.push(Command::op("injury behead [player:player]", 2));
    commands.push(Command::op("injury wound <part:word> <kind:word> [damage:number]", 2));
    commands.push(Command::op("injury break <part:word>", 2));
}

/// The region names `/injury wound` and `/injury break` take.
const WOUND_PARTS: [(&str, Region); 10] = [
    ("head", Region::Head),
    ("torso", Region::Torso),
    ("right_upper_arm", Region::RightUpperArm),
    ("right_forearm", Region::RightForearm),
    ("left_upper_arm", Region::LeftUpperArm),
    ("left_forearm", Region::LeftForearm),
    ("right_thigh", Region::RightThigh),
    ("right_shin", Region::RightShin),
    ("left_thigh", Region::LeftThigh),
    ("left_shin", Region::LeftShin),
];

const WOUND_KINDS: [(&str, MarkKind); 5] = [
    ("bruise", MarkKind::Bruise),
    ("slash", MarkKind::Slash),
    ("puncture", MarkKind::Puncture),
    ("blast", MarkKind::Blast),
    ("burn", MarkKind::Burn),
];

fn word(event: &RunModCommandEvent<'_>, name: &str) -> String {
    match event.command.argument(name) {
        Some(CommandArgumentValue::String(s)) => s.clone(),
        _ => String::new(),
    }
}

/// `/injury sever <part>`: the names the Java command takes, self only.
const SEVER_PARTS: [(&str, Region); 8] = [
    ("left_arm", Region::LeftUpperArm),
    ("right_arm", Region::RightUpperArm),
    ("left_hand", Region::LeftForearm),
    ("right_hand", Region::RightForearm),
    ("left_leg", Region::LeftThigh),
    ("right_leg", Region::RightThigh),
    ("left_foot", Region::LeftShin),
    ("right_foot", Region::RightShin),
];

fn diagnostics(body: &Body, max_hp: f32) -> Vec<String> {
    let mut lines = vec![format!("SERVER body {:016x} rev {} | {}", body.epoch, body.revision, body.last_hit)];
    lines.push(format!(
        "Blood {:.0}% | bleeding {:.2} HP/s | vital {:.0}%",
        body.blood * 100.0,
        body.bleed_rate(),
        body.vital() * 100.0
    ));
    for r in REGIONS {
        let rs = body.r(r);
        let w = &rs.wound;
        let cap = r.capacity(max_hp);
        lines.push(format!(
            "{}: {:.2} / {:.2} ({:.1}%) | wound {:.0}% bleed {}s{}{}{}{}{}",
            r.label(),
            rs.integrity * cap,
            cap,
            rs.integrity * 100.0,
            w.severity * 100.0,
            w.bleed_seconds as i32,
            if w.fractured { " fracture" } else { "" },
            if body.is_broken(r) { " broken" } else { "" },
            if w.splinted { " splinted" } else { "" },
            if w.bandaged { " bandaged" } else { "" },
            if w.concussed { " concussion" } else { "" },
        ));
        if body.missing(r) {
            if let Some(last) = lines.last_mut() {
                last.push_str(&format!(" MISSING token={:016x}", body.severed[r.idx()]));
            }
        }
    }
    lines
}

/// Returns true when the command was ours.
pub fn run(host: &mut dyn ServerHost, event: &RunModCommandEvent<'_>) -> bool {
    let lits: Vec<&str> = event.command.literals.iter().map(String::as_str).collect();
    if lits.first() != Some(&"injury") {
        return false;
    }
    let source_player = match event.source {
        CommandSource::Player { player, .. } => Some(*player),
        _ => None,
    };
    let target: Option<PlayerRef> = match event.command.argument("player") {
        Some(CommandArgumentValue::Player(p)) => Some(*p),
        _ => source_player,
    };
    let Some(target) = target else {
        let _ = host.commands().feedback(Text::literal("Give a player."));
        return true;
    };
    let uuid = target.uuid();
    let max_hp = host.living(target.entity()).and_then(|l| l.max_health(&*host)).unwrap_or(20.0);
    let lines = match lits.get(1).copied() {
        Some("diagnostics") => {
            let mut lines = {
                let s = server();
                match s.bodies.get(&uuid) {
                    Some(b) => {
                        let mut l = diagnostics(b, max_hp);
                        l.push(format!("Stance drop {:.3} blocks", b.stance_drop()));
                        l
                    }
                    None => vec!["No body loaded for that player.".into()],
                }
            };
            if let Some(bb) = target.entity().bounding_box(&*host) {
                lines.push(format!("Server box {:.2} x {:.2}", bb[1][0] - bb[0][0], bb[1][1] - bb[0][1]));
            }
            let (limbs, shelled, st) = super::limbs::stats();
            // In single player the client shares this mod's state; on a server this stays 0.
            let draws = super::client::client().shell_draws;
            lines.push(format!(
                "Limb shells: {shelled}/{limbs} shelled | made {} frogs, {} failed, {} old cleared | drawn {draws} frames here",
                st.made, st.failed, st.cleared
            ));
            lines.push(super::visuals::stats());
            lines.push(crate::ragdoll::draw::stats());
            lines
        }
        Some("reset") => {
            // The body (limbs, wounds, blood, bandages) and with it, from the next tick, the
            // penalties, stance and box, stumps, hidden armour and the HUD; plus our daze effects
            // and full health. Limbs already lying around belong to the old body and are retired.
            fresh_body(uuid);
            super::server::clear_daze(host, target.entity());
            if let Some(l) = host.living(target.entity()) {
                l.set_health(host, max_hp);
            }
            vec!["Body health reset; vital health mirror restored.".into()]
        }
        Some("sever") => {
            if source_player.map(|p| p.uuid()) != Some(uuid) {
                vec!["Test amputation only works on yourself.".into()]
            } else {
                let part = lits.get(2).copied().unwrap_or("");
                match SEVER_PARTS.iter().find(|(n, _)| *n == part) {
                    Some(&(_, region)) => match command_sever(uuid, region) {
                        Ok(()) => Vec::new(),
                        Err(e) => vec![e],
                    },
                    None => vec![format!("Unknown part {part}.")],
                }
            }
        }
        Some(verb @ ("wound" | "break")) => {
            let part = word(event, "part");
            let Some(&(_, region)) = WOUND_PARTS.iter().find(|(n, _)| *n == part) else {
                let names: Vec<&str> = WOUND_PARTS.iter().map(|(n, _)| *n).collect();
                let _ = host.commands().feedback(Text::literal(format!("Unknown part {part}; try {}.", names.join(", "))));
                return true;
            };
            let (kind, damage) = if verb == "break" {
                (Some(MarkKind::Bruise), region.capacity(max_hp) * 1.2)
            } else {
                let k = word(event, "kind");
                let Some(&(_, kind)) = WOUND_KINDS.iter().find(|(n, _)| *n == k) else {
                    let _ = host.commands().feedback(Text::literal(format!("Unknown kind {k}; try bruise, slash, puncture, blast or burn.")));
                    return true;
                };
                let damage = match event.command.argument("damage") {
                    Some(CommandArgumentValue::Number(d)) => *d as f32,
                    Some(CommandArgumentValue::Integer(d)) => *d as f32,
                    _ => 4.0,
                };
                (Some(kind), damage.clamp(0.1, 200.0))
            };
            match command_wound(uuid, region, kind, damage, max_hp) {
                Ok(m) | Err(m) => vec![m],
            }
        }
        Some("behead") => {
            let alive = host.living(target.entity()).and_then(|l| l.health(&*host)).is_some_and(|h| h > 0.0);
            let vulnerable = matches!(target.game_mode(&*host), Some(mod_api::GameMode::Survival | mod_api::GameMode::Adventure));
            let msg = if !alive || !vulnerable {
                "Beheading requires a living, vulnerable player.".to_string()
            } else {
                match command_behead(uuid) {
                    Ok(()) => return true,
                    Err(e) => e,
                }
            };
            let _ = target.tell(host, Text::literal(msg));
            return true;
        }
        _ => return false,
    };
    for line in lines {
        let _ = host.commands().feedback(Text::literal(line));
    }
    true
}
