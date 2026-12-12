//! The body attachment: saved with the player and synced to everyone who sees them, so other
//! clients can show their state too. Floats travel as their bit patterns in int arrays.

use super::body::{Body, Mark, MarkKind, REGIONS, RegionState, Scar, Splat, SplatKind, Wound};
use super::site::{Face, Site};
use mod_api::{AttachmentCodec, AttachmentError, AttachmentType, Compound, Tag};

/// 2 (Dec 11): marks' sites, seeds and peaks, scars, blood stains (the body visuals pass).
const VERSION: i32 = 2;

fn site_bits(s: Site) -> i32 {
    (s.face as i32) << 16 | i32::from(s.u) << 8 | i32::from(s.v)
}
fn site_from(v: i32) -> Site {
    Site { face: Face::from_u8(((v >> 16) & 0xFF) as u8), u: ((v >> 8) & 0xFF) as u8, v: (v & 0xFF) as u8 }
}

pub static BODY: AttachmentType<Body> = AttachmentType {
    namespace: "goudatry",
    name: "body",
    default: Body::default,
    codec: Some(AttachmentCodec { encode, decode }),
    // A respawn always starts a fresh body, so nothing is copied.
    copy_on_death: false,
    sync: true,
};

fn fbits(v: f32) -> i32 {
    v.to_bits() as i32
}
fn ffrom(v: i32) -> f32 {
    let f = f32::from_bits(v as u32);
    if f.is_finite() { f } else { 0.0 }
}

fn encode(b: &Body) -> Result<Compound, AttachmentError> {
    let integ: Vec<i32> = b.regions.iter().map(|r| fbits(r.integrity)).collect();
    let mut wounds = Vec::with_capacity(80);
    for r in &b.regions {
        let w = &r.wound;
        let flags = i32::from(w.fractured)
            | i32::from(w.concussed) << 1
            | i32::from(w.bandaged) << 2
            | i32::from(w.splinted) << 3
            | i32::from(w.open) << 4;
        wounds.extend([fbits(w.severity), fbits(w.bleed_seconds), fbits(w.recovery_seconds), flags, w.marks.len() as i32]);
        for m in &w.marks {
            wounds.push(m.kind as i32 | i32::from(m.bleeding) << 8);
            wounds.push(fbits(m.severity));
        }
    }
    // Version 2's additions, kept apart so version 1 readers' arrays stay as they were.
    let mut marks2 = Vec::new();
    let mut scars = Vec::new();
    let mut vseed = Vec::with_capacity(10);
    for r in &b.regions {
        vseed.push(r.wound.visual_seed);
        for m in &r.wound.marks {
            marks2.extend([site_bits(m.site), m.seed, fbits(m.peak)]);
        }
        scars.push(r.scars.len() as i32);
        for sc in &r.scars {
            scars.extend([sc.kind as i32 | site_bits(sc.site) << 4, fbits(sc.severity), fbits(sc.peak), sc.seed]);
        }
    }
    let mut splats = Vec::new();
    let mut born = Vec::new();
    for sp in &b.stains.splats {
        splats.extend([
            sp.region.idx() as i32 | (sp.kind as i32) << 4 | i32::from(sp.size) << 8 | i32::from(sp.foreign) << 16,
            site_bits(sp.site),
            sp.seed,
            sp.rgb as i32,
        ]);
        born.push(sp.born);
    }
    let mut c = Compound::new();
    c.insert("v".into(), Tag::Int(VERSION));
    c.insert("marks2".into(), Tag::IntArray(marks2));
    c.insert("vseed".into(), Tag::IntArray(vseed));
    c.insert("scars".into(), Tag::IntArray(scars));
    c.insert("stain".into(), Tag::IntArray(b.stains.levels.iter().map(|&l| i32::from(l)).collect()));
    c.insert("splats".into(), Tag::IntArray(splats));
    c.insert("splat_born".into(), Tag::LongArray(born));
    c.insert("epoch".into(), Tag::Long(b.epoch as i64));
    c.insert("rev".into(), Tag::Int(b.revision as i32));
    c.insert("blood".into(), Tag::Int(fbits(b.blood)));
    c.insert("faint".into(), Tag::Long(b.faint_ready));
    c.insert("broken".into(), Tag::Int(i32::from(b.broken)));
    c.insert("last".into(), Tag::String(b.last_hit.as_str().into()));
    c.insert("integ".into(), Tag::IntArray(integ));
    c.insert("wound".into(), Tag::IntArray(wounds));
    c.insert("sever".into(), Tag::LongArray(b.severed.iter().map(|&t| t as i64).collect()));
    c.insert("beheaded".into(), Tag::Byte(i8::from(b.beheaded)));
    Ok(c)
}

fn decode(c: &Compound) -> Result<Body, AttachmentError> {
    let int = |k: &str| match c.get(&k.into()) {
        Some(Tag::Int(v)) => Some(*v),
        _ => None,
    };
    let long = |k: &str| match c.get(&k.into()) {
        Some(Tag::Long(v)) => Some(*v),
        _ => None,
    };
    let arr = |k: &str| match c.get(&k.into()) {
        Some(Tag::IntArray(v)) => Some(v.clone()),
        _ => None,
    };
    if int("v").is_none() {
        return Err(AttachmentError::Decode);
    }
    let mut b = Body::fresh(long("epoch").unwrap_or(0) as u64);
    b.revision = int("rev").unwrap_or(0) as u32;
    b.blood = int("blood").map(ffrom).unwrap_or(1.0).clamp(0.0, 1.0);
    b.faint_ready = long("faint").unwrap_or(0);
    b.broken = int("broken").unwrap_or(0) as u16;
    if let Some(Tag::String(s)) = c.get(&"last".into()) {
        b.last_hit = String::from_utf16_lossy(&s.0);
    }
    let integ = arr("integ").ok_or(AttachmentError::Decode)?;
    for (i, r) in b.regions.iter_mut().enumerate() {
        r.integrity = integ.get(i).copied().map(ffrom).unwrap_or(1.0).clamp(0.0, 1.0);
    }
    if let Some(Tag::LongArray(sev)) = c.get(&"sever".into()) {
        for (i, t) in sev.iter().take(10).enumerate() {
            // Head and torso are never cut off.
            if i >= 2 {
                b.severed[i] = *t as u64;
            }
        }
    }
    b.beheaded = matches!(c.get(&"beheaded".into()), Some(Tag::Byte(1)));
    let w = arr("wound").unwrap_or_default();
    let mut at = 0usize;
    let mut next = || {
        let v = w.get(at).copied();
        at += 1;
        v
    };
    for r in b.regions.iter_mut() {
        let (Some(sev), Some(bleed), Some(rec), Some(flags), Some(n)) = (next(), next(), next(), next(), next()) else {
            break;
        };
        let mut wound = Wound {
            severity: ffrom(sev),
            visual_seed: 0,
            bleed_seconds: ffrom(bleed),
            recovery_seconds: ffrom(rec),
            fractured: flags & 1 != 0,
            concussed: flags & 2 != 0,
            bandaged: flags & 4 != 0,
            splinted: flags & 8 != 0,
            open: flags & 16 != 0,
            marks: Vec::new(),
        };
        for _ in 0..n.clamp(0, 5) {
            let (Some(k), Some(s)) = (next(), next()) else { break };
            let severity = ffrom(s);
            wound.marks.push(Mark {
                kind: MarkKind::from_u8((k & 0xFF) as u8),
                bleeding: k & 0x100 != 0,
                severity,
                site: Site::default(),
                seed: 0,
                peak: severity,
            });
        }
        *r = RegionState { integrity: r.integrity, wound, scars: Vec::new() };
    }
    // Version 2. A version 1 body keeps its marks at a seeded spot on the front.
    let marks2 = arr("marks2").unwrap_or_default();
    let mut k = 0usize;
    for (i, r) in b.regions.iter_mut().enumerate() {
        for (j, m) in r.wound.marks.iter_mut().enumerate() {
            match (marks2.get(k), marks2.get(k + 1), marks2.get(k + 2)) {
                (Some(&site), Some(&seed), Some(&peak)) => {
                    m.site = site_from(site);
                    m.seed = seed;
                    m.peak = ffrom(peak).max(m.severity);
                }
                _ => {
                    m.seed = super::site::mark_seed((i * 977 + j * 131) as i32, REGIONS[i]);
                    m.site = Site::exposed(Face::Front, m.seed);
                }
            }
            k += 3;
        }
    }
    if let Some(vs) = arr("vseed") {
        for (r, v) in b.regions.iter_mut().zip(vs) {
            r.wound.visual_seed = v;
        }
    }
    let scars = arr("scars").unwrap_or_default();
    let mut at = 0usize;
    for r in b.regions.iter_mut() {
        let Some(&n) = scars.get(at) else { break };
        at += 1;
        for _ in 0..n.clamp(0, 3) {
            let (Some(&ks), Some(&sev), Some(&peak), Some(&seed)) = (scars.get(at), scars.get(at + 1), scars.get(at + 2), scars.get(at + 3))
            else {
                break;
            };
            at += 4;
            r.scars.push(Scar {
                kind: MarkKind::from_u8((ks & 0xF) as u8),
                site: site_from(ks >> 4),
                severity: ffrom(sev),
                peak: ffrom(peak),
                seed,
            });
        }
    }
    if let Some(levels) = arr("stain") {
        for (l, v) in b.stains.levels.iter_mut().zip(levels) {
            *l = v.clamp(0, 15) as u8;
        }
    }
    let splats = arr("splats").unwrap_or_default();
    let born = match c.get(&"splat_born".into()) {
        Some(Tag::LongArray(v)) => v.clone(),
        _ => Vec::new(),
    };
    for (n, chunk) in splats.chunks_exact(4).enumerate() {
        let region = REGIONS[(chunk[0] & 0xF).clamp(0, 9) as usize];
        b.stains.splats.push(Splat {
            region,
            kind: SplatKind::from_u8(((chunk[0] >> 4) & 0xF) as u8),
            size: ((chunk[0] >> 8) & 0xFF).max(1) as u8,
            site: site_from(chunk[1]),
            seed: chunk[2],
            rgb: chunk[3] as u32 & 0xFF_FFFF,
            born: born.get(n).copied().unwrap_or(0),
            foreign: (chunk[0] >> 16) & 1 == 1,
        });
    }
    Ok(b)
}
