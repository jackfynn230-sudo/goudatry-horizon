//! `/injury diagnostics [player]` and `/injury reset [player]`.

use super::body::{Body, REGIONS};
use super::server::{fresh_body, server};
use mod_api::{Command, CommandArgumentValue, CommandSource, PlayerRef, RunModCommandEvent, ServerHost, Text};

pub fn register(commands: &mut Vec<Command>) {
    commands.push(Command::new("injury diagnostics"));
    commands.push(Command::op("injury diagnostics <player:player>", 2));
    commands.push(Command::op("injury reset [player:player]", 2));
}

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
            let s = server();
            match s.bodies.get(&uuid) {
                Some(b) => diagnostics(b, max_hp),
                None => vec!["No body loaded for that player.".into()],
            }
        }
        Some("reset") => {
            fresh_body(uuid);
            if let Some(l) = host.living(target.entity()) {
                l.set_health(host, max_hp);
            }
            vec!["Body health reset; vital health mirror restored.".into()]
        }
        _ => return false,
    };
    for line in lines {
        let _ = host.commands().feedback(Text::literal(line));
    }
    true
}
