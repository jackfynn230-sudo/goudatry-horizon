//! The body attachment: saved with the player and synced to everyone who sees them, so other
//! clients can show their state too. Floats travel as their bit patterns in int arrays.

use super::body::{Body, Mark, MarkKind, RegionState, Wound};
use mod_api::{AttachmentCodec, AttachmentError, AttachmentType, Compound, Tag};

const VERSION: i32 = 1;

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
    let mut c = Compound::new();
    c.insert("v".into(), Tag::Int(VERSION));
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
            wound.marks.push(Mark { kind: MarkKind::from_u8((k & 0xFF) as u8), bleeding: k & 0x100 != 0, severity: ffrom(s) });
        }
        *r = RegionState { integrity: r.integrity, wound };
    }
    Ok(b)
}
