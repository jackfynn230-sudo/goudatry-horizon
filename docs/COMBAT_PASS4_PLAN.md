# Combat pass 4: build plan (other hostiles)

Decisions are in [COMBAT_DESIGN.md](COMBAT_DESIGN.md#pass-4-decisions-jack-dec-12). Everything
ships in one install for one play-test. Internally it is built in stages, each committed and
tested.

## Limits that shape it (Dec 6 SDK)
- `render_living_pre` can hide at most **8** named parts per mob (`MAX_HIDDEN_PARTS`). Hiding a
  part hides its children too, but layers drawn on the model itself stay where vanilla put them
  (a spider's eyes, an enderman's eyes). Cancelling the draw loses every layer, emissive eyes
  included.
- Brain-driven mobs (hoglins, zoglins, the warden, breezes, the creaking) still tick goal
  selectors. An `Attack` goal stops their navigation each tick, as with piglins, and
  `on_damage_pre` still cancels vanilla's melee.
- A ghast's fireball goal holds no flags, so it can't be blocked by a goal. Its vanilla shots are
  cancelled as they spawn, and ours are fired after a telegraph.

## Hits from bodies: `Side::Body`
- **The window type.** Non-humanoids strike with their body: a bite, a ram, a tusk toss, a crush.
  A `Side::Body` window sweeps a thick capsule from the chest forward to the move's reach.
- **Where the numbers live.** `Move::body: (height, reach)`, in blocks for a scale-1 body. The
  frame's scale grows them, so a big slime reaches further.
- **Where it plugs in.** `anim::striker` gives the capsule's line, and `anim::sweep` adds side
  offsets for thickness. The existing pipeline (arcs, guard, parry, poise, injuries) is
  unchanged.

## Per mob

**Melee**
| Mob | Moves | Drawing |
| --- | --- | --- |
| Spider, cave spider | Bite. Pounce (rears up, then leaps; `hop`). A cave spider's bite poisons. | Front legs raise and the head dips (hide `head` and the 4 front legs, redraw them posed). |
| Creeper | **Lunge, then blow:** it crouches, then lunges at you; vanilla's swell follows once it is close. | Body crouches back, then forward (all 6 parts redrawn). |
| Slime, magma cube | Hop-crush: a quake where it lands, sized by the slime. A magma cube's is a high leap. | Vanilla (its squish). |
| Silverfish, endermite | Quick nips, fast and weak. | Vanilla. |
| Enderman | **Blink strike:** a short telegraph (a 3D purple flicker and the teleport sound), then it teleports behind or beside you and throws a fast two-hit long-arm combo. A plain swipe too. | The humanoid path with its long arms: no elbow bend, reach as a 16-texel "blade" along the arm. |
| Hoglin, zoglin | Tusk toss (a heavy upward shove), and a charge (a dash). | Head swings down then up (all 6 parts). |
| Ravager | Bite, and a ram charge (a long dash with a heavy shove). The roar stays vanilla's. | Head and neck rear and bite (all 7 parts). |
| Phantom | Swoop as a telegraphed dash (screech, glow), like the vex. Parry staggers it. | Vanilla. |
| Warden | A heavy two-handed slam (unblockable, red flash), and a swipe. The sonic boom stays vanilla's, with a 3D charge glow added. | Vanilla's attack animation, plus a glow. |
| Creaking | Its swing, telegraphed. | Vanilla's. |

**Ranged** (blaze, ghast, guardian, elder guardian, breeze)
- **Telegraph.** Every shot gets a 3D charge-up glow at the muzzle and a sound, so it can be read.
- **Who fires.**
  - Blazes, ghasts and breezes: our goal fires the projectile after the telegraph. Vanilla's
    shots are cancelled as they spawn.
  - Guardians: the beam keeps vanilla's timing; we draw the 3D glow for it.

**Counters to shots**
| Counter | How |
| --- | --- |
| Parry | A guard raised within the parry window, when a fireball, small fireball, wind charge or shulker bullet meets the player, reverses it toward its shooter and makes the player its owner. |
| Roll | The roll's invulnerability frames already cover projectile damage. A blast's area damage still applies. |
| Shield | A raised shield stops a shot fully and costs guard stamina, through the same path as a melee block. |

## Stages
- **A.** `Side::Body`, the families and movesets, and the server behaviour (pounce, creeper
  lunge, blink teleport, charges, hop-crush, phantom dash). Hit tests use the same reach style as
  pass 3.
- **B.** Ranged: telegraphed shots, cancelling vanilla's, and the parry deflect and shield block.
- **C.** Drawing: posed part redraws (spider, creeper, hoglin, zoglin, ravager), enderman arms,
  and 3D telegraph glows.
- **D.** Docs and the play-test checklist, then one install.
