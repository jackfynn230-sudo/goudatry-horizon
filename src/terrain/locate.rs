//! `/wildlocate <biome> [radius]`: find the nearest biome of the Wild Overworld,
//! tens of thousands of blocks out.
//!
//! Vanilla's `/locate biome` gives up after 6,400 blocks, and Wild Overworld biomes
//! are huge and its regions rare. Every biome here is a pure function of the seed and
//! position (the same functions the biome source uses), so this searches the terrain
//! model directly: no chunks are loaded or generated, whatever the distance.
//!
//! - `<biome>` is a biome name without its namespace, as the chat box completes it:
//!   `grand_canyon_strata`, `redwood_valley`, `deep_dark`. Its ground variants count
//!   too: `plains` also finds `plains_cliffs`. A region's name alone (`grand_canyon`)
//!   finds any of its biomes.
//! - `[radius]` is in blocks, 60,000 by default, at most 100,000.
//! - The search runs on its own thread and answers in chat, so the server never
//!   stalls; one search runs at a time.
//! - It samples a grid that is 32 blocks apart near you and widens with distance (to
//!   192 blocks from about 37,000 out), so a biome much smaller than the spacing far
//!   away can be missed. Cave biomes (lush caves, dripstone caves, deep dark) are
//!   searched at depths down the column.
//!
//! `/wildlocate city [landmark] [radius]` finds the nearest GoudaTry city instead (or
//! the nearest with that landmark: `airport`, `zoo`, `casino`, `stadium`, ...), with
//! the same radius and thread; see `city::locate`. It answers with the centre, the
//! distance, the city's landmarks and a `/tp` to a street.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::Instant;

use mod_api::{Command, CommandArgumentValue, CommandSource, PlayerRef, RunModCommandEvent, ServerHost, Text};

use crate::city::locate::{self as city, Target};

use super::biomes::{biome_ids, quart_biome, DEEP_DARK, DRIPSTONE_CAVES, LUSH_CAVES};
use super::caves::{cave_biome, CAVE_BOTTOM};
use super::density::floor_top;
use super::horizon::world;
use super::spawn::is_wild;
use super::World;

const NAME: &str = "wildlocate";
const DEFAULT_RADIUS: i32 = 60_000;
const MAX_RADIUS: i32 = 100_000;

/// One search at a time.
static BUSY: AtomicBool = AtomicBool::new(false);
/// Finished searches waiting to be told: (player, line).
static DONE: Mutex<Vec<(PlayerRef, String)>> = Mutex::new(Vec::new());

/// Biome names the command offers: each id without its namespace.
fn names() -> Vec<String> {
    biome_ids().iter().map(|id| id.trim_start_matches("goudatry:").to_string()).collect()
}

pub fn register(commands: &mut Vec<Command>) {
    // One literal per biome, so the chat box completes them; the word form takes
    // a region's name alone (`grand_canyon`) or anything else.
    for n in names() {
        commands.push(Command::op(&format!("{NAME} {n} [radius:integer]"), 2));
    }
    commands.push(Command::op(&format!("{NAME} <biome:word> [radius:integer]"), 2));
    commands.push(Command::op(&format!("{NAME} city [radius:integer]"), 2));
    for (n, _) in city::TARGETS {
        commands.push(Command::op(&format!("{NAME} city {n} [radius:integer]"), 2));
    }
}

/// Runs `/wildlocate`; false for any other command.
pub fn run(host: &mut dyn ServerHost, event: &RunModCommandEvent<'_>) -> bool {
    if event.command.literals.first().map(String::as_str) != Some(NAME) {
        return false;
    }
    let say = |host: &mut dyn ServerHost, s: String| {
        let _ = host.commands().feedback(Text::literal(&s));
    };
    let CommandSource::Player { player, .. } = event.source else {
        say(host, "Run it as a player in the Overworld.".into());
        return true;
    };
    let player = *player;
    let name = match (event.command.literals.get(1), event.command.argument("biome")) {
        (Some(lit), _) => lit.clone(),
        (None, Some(CommandArgumentValue::String(w))) => w.clone(),
        _ => {
            say(host, "Give a biome, for example /wildlocate grand_canyon_strata".into());
            return true;
        }
    };
    let radius = match event.command.argument("radius") {
        Some(CommandArgumentValue::Integer(r)) => (*r).clamp(16, MAX_RADIUS),
        _ => DEFAULT_RADIUS,
    };
    let Some(level) = host.level("minecraft:overworld") else { return true };
    let Some(seed) = level.seed(&*host) else { return true };
    if !is_wild(host, level) {
        say(host, "This world isn't a Wild Overworld.".into());
        return true;
    }
    if player.dimension(&*host).map(|d| d.to_string()).as_deref()
        != Some("minecraft:overworld")
    {
        say(host, "Run it in the Overworld.".into());
        return true;
    }
    let Some(pos) = player.entity().position(&*host) else { return true };
    if name == "city" {
        let what = event.command.literals.get(2).cloned();
        run_city(host, player, seed, pos, radius, what);
        return true;
    }

    let short = name.trim_start_matches("goudatry:").trim_start_matches("minecraft:").to_lowercase();
    let ids = biome_ids();
    let targets: Vec<u16> = ids
        .iter()
        .enumerate()
        .filter(|(_, id)| {
            let n = id.trim_start_matches("goudatry:");
            n == short || n.starts_with(&format!("{short}_"))
        })
        .map(|(i, _)| i as u16)
        .collect();
    if targets.is_empty() {
        let close: Vec<String> = names().into_iter().filter(|n| n.contains(&short)).take(8).collect();
        say(
            host,
            if close.is_empty() {
                format!("No Wild Overworld biome is called {short}.")
            } else {
                format!("No biome {short}. Did you mean: {}?", close.join(", "))
            },
        );
        return true;
    }
    if BUSY.swap(true, Ordering::AcqRel) {
        say(host, "A search is already running; try again when it answers.".into());
        return true;
    }
    say(host, format!("Searching up to {radius} blocks for {short}. The answer comes in chat."));
    let (x0, z0) = (pos[0].floor() as i32, pos[2].floor() as i32);
    std::thread::spawn(move || {
        let started = Instant::now();
        let w = world(seed);
        let line = match search(&w, x0, z0, radius, &targets) {
            Some((x, y, z, b)) => {
                let d = (((x - x0) as f64).powi(2) + ((z - z0) as f64).powi(2)).sqrt();
                let secs = started.elapsed().as_secs_f64();
                let id = &ids[b as usize];
                if [LUSH_CAVES, DRIPSTONE_CAVES, DEEP_DARK].contains(&b) {
                    format!("Nearest {id}: under {x} {z}, about Y {y}, {d:.0} blocks away (searched in {secs:.1} s).")
                } else {
                    format!("Nearest {id}: {x} {y} {z}, {d:.0} blocks away (searched in {secs:.1} s). /tp @s {x} {y} {z}")
                }
            }
            None => format!(
                "No {short} within {radius} blocks (searched in {:.1} s).",
                started.elapsed().as_secs_f64()
            ),
        };
        if let Ok(mut done) = DONE.lock() {
            done.push((player, line));
        }
        BUSY.store(false, Ordering::Release);
    });
    true
}

/// `/wildlocate city [landmark]`: the search runs on its own thread, like a biome's.
fn run_city(host: &mut dyn ServerHost, player: PlayerRef, seed: i64, pos: [f64; 3], radius: i32, what: Option<String>) {
    let say = |host: &mut dyn ServerHost, s: String| {
        let _ = host.commands().feedback(Text::literal(&s));
    };
    let (label, target) = match what.as_deref() {
        None => ("city", Target::City),
        Some(w) => match city::TARGETS.iter().find(|(n, _)| *n == w) {
            Some(&(n, t)) => (n, t),
            None => {
                say(host, format!("No city landmark is called {w}."));
                return;
            }
        },
    };
    if BUSY.swap(true, Ordering::AcqRel) {
        say(host, "A search is already running; try again when it answers.".into());
        return;
    }
    say(host, format!("Searching up to {radius} blocks for the nearest {label}. The answer comes in chat."));
    let (x0, z0) = (pos[0].floor() as i32, pos[2].floor() as i32);
    std::thread::spawn(move || {
        let started = Instant::now();
        let w = world(seed);
        let found = city::search(&w, x0, z0, radius, target);
        let secs = started.elapsed().as_secs_f64();
        let line = match found {
            Ok(f) => {
                let [x, y, z] = f.spot;
                let (cx, cz) = f.centre;
                let has = if f.has.is_empty() { String::new() } else { format!(" It has: {}.", f.has.join(", ")) };
                if target == Target::City {
                    let d = (((cx - x0) as f64).powi(2) + ((cz - z0) as f64).powi(2)).sqrt();
                    format!("Nearest GoudaTry city: centre {cx} {cz}, {d:.0} blocks away.{has} (Searched in {secs:.1} s.) /tp @s {x} {y} {z}")
                } else {
                    let d = (((x - x0) as f64).powi(2) + ((z - z0) as f64).powi(2)).sqrt();
                    format!("Nearest {label}: {x} {y} {z}, {d:.0} blocks away, in the city centred at {cx} {cz} (searched in {secs:.1} s). /tp @s {x} {y} {z}")
                }
            }
            Err(n) if n >= city::MAX_PLANS => {
                format!("None of the {n} nearest cities has a {label} (searched in {secs:.1} s). Try again from farther away.")
            }
            Err(0) => format!("No GoudaTry city within {radius} blocks (searched in {secs:.1} s)."),
            Err(n) => format!("None of the {n} cities within {radius} blocks has a {label} (searched in {secs:.1} s)."),
        };
        if let Ok(mut done) = DONE.lock() {
            done.push((player, line));
        }
        BUSY.store(false, Ordering::Release);
    });
}

/// Called every server tick: tells finished searches to their players.
pub fn on_server_tick(host: &mut dyn ServerHost) {
    let done = match DONE.lock() {
        Ok(mut d) if !d.is_empty() => std::mem::take(&mut *d),
        _ => return,
    };
    for (player, line) in done {
        let _ = player.tell(host, Text::literal(&line));
    }
}

/// Grid spacing at distance `r`: fine nearby, coarser far out.
fn stride(r: i32) -> i32 {
    (r / 192).clamp(32, 192)
}

/// The nearest sampled column (x, y, z, biome) within `radius` whose biome is one
/// of `targets`. `y` is a safe height to stand: the ground, or the cave floor.
fn search(w: &World, x0: i32, z0: i32, radius: i32, targets: &[u16]) -> Option<(i32, i32, i32, u16)> {
    let caves: Vec<u16> =
        [LUSH_CAVES, DRIPSTONE_CAVES, DEEP_DARK].into_iter().filter(|b| targets.contains(b)).collect();
    let surface: Vec<u16> = targets.iter().copied().filter(|b| !caves.contains(b)).collect();
    let at = |x: i32, z: i32| -> Option<(i32, u16)> {
        let floor = floor_top(&w.sample(x as f64, z as f64));
        if !surface.is_empty() {
            let b = quart_biome(w, x >> 2, z >> 2);
            if surface.contains(&b) {
                return Some((floor, b));
            }
        }
        if !caves.is_empty() {
            let mut y = floor - 24;
            while y >= CAVE_BOTTOM {
                if let Some(b) = cave_biome(w, x, y, z, floor) {
                    if caves.contains(&b) {
                        return Some((y, b));
                    }
                }
                y -= 48;
            }
        }
        None
    };

    let mut best: Option<(i64, (i32, i32, i32, u16))> = None;
    if let Some((y, b)) = at(x0, z0) {
        return Some((x0, y, z0, b));
    }
    let mut r = 0;
    while r < radius {
        let s = stride(r);
        r += s;
        // Every point of a later ring is at least r away: stop once nothing can beat the best.
        if let Some((d2, hit)) = best {
            if (r as i64).pow(2) > d2 {
                return Some(hit);
            }
        }
        let mut i = -r;
        while i < r {
            for (x, z) in [(x0 + i, z0 - r), (x0 + r, z0 + i), (x0 - i, z0 + r), (x0 - r, z0 - i)] {
                if let Some((y, b)) = at(x, z) {
                    let d2 = ((x - x0) as i64).pow(2) + ((z - z0) as i64).pow(2);
                    if best.is_none_or(|(bd, _)| d2 < bd) {
                        best = Some((d2, (x, y, z, b)));
                    }
                }
            }
            i += s;
        }
    }
    best.map(|(_, hit)| hit)
}
