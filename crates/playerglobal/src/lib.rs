//! SplashCraft's own `playerglobal.swc` files: the SWF Player API as declarations the AS3 compiler
//! (as3c) checks scripts against, so AS3 movies compile without legacy 5.5's "ActionScript 3.0"
//! configuration folder.
//!
//! The SWCs are generated, and the generator is meant to be run again whenever its inputs
//! improve (a newer Ruffle, better knowledge of which player has what):
//!
//! - `as3/`: Ruffle's AVM2 globals (MIT OR Apache-2.0), unchanged
//!   (`playerglobal import RUFFLE_CHECKOUT`).
//! - `edits.txt`: SplashCraft's changes to them, as asserted text replacements
//!   ([`source::parse_edits`]).
//! - `api-tags.tsv`: the version tag of each declaration whose tag differs from Ruffle's
//!   (`playerglobal tag REFERENCE_DIR` writes it from reference SWCs, [`reference::tag_table`]).
//! - `deps.tsv`: the catalog dependencies of the reference SWCs' scripts, per target, with
//!   their definitions (`tag` writes it too). Each of our scripts takes the dependencies of the
//!   reference scripts that define its definitions; the compiler loads a script's dependencies
//!   with it, which decides numbers in the code it generates. Scripts the reference lacks get
//!   computed dependencies (base classes, interfaces, signature types).
//! - `signatures.tsv`: the API lines (as `as3c api-dump` prints them) of each definition per
//!   target, as the reference SWCs have them (`tag` writes it too). Players without a
//!   reference (11.0 to 11.4, 11.8, 11.9) get theirs from the nearest ones and the version tags. After compiling, each
//!   script's declarations are made to match ([`reconcile`]): Ruffle gives the definitions and
//!   their structure, the table the exact signatures of legacy 5.5's.
//! - `scripts.txt`: how definitions are grouped into scripts.
//!
//! `playerglobal build` (or `PLAYERGLOBAL_REGEN=1 cargo test -p playerglobal`) writes `swc/`;
//! `tests/swc.rs` fails while `swc/` is stale. `playerglobal compare REFERENCE_DIR` lists the
//! differences from the reference API. The `playerglobal` binary is in `src/bin`.
//!
//! In the sources, definitions marked `[API("n")]` (Ruffle's API versions: 660 plus its
//! `ApiVersion` index, such as 667 for SWF Player 10.1) belong to the targets that include version
//! `n` ([`Target::has_api`]); the generator gives them the attribute `CONFIG::API_n`, true or false
//! per target. Line directives (`//#if FP9|Fl40`, `//#else`, `//#endif`) cover what attributes
//! cannot (a base class that depends on the target).

pub mod build;
pub mod reconcile;
pub mod reference;
pub mod source;

pub use build::{Built, Inputs, build};

/// An SWF Player target with its own `playerglobal.swc` (legacy 5.5 folders).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Target {
    /// `FP9`: SWF Player 9.
    Fp9,
    /// `FP10`: SWF Player 10 and 10.1.
    Fp10,
    /// `FP10.2`: SWF Player 10.2.
    Fp10_2,
    /// `Fl40`: SWF Lite 4.
    SwfLite4,
    /// `AIR2.5`: AIR 2.5 (`airglobal.swc`).
    Air2_5,
    /// `AIR2.6`: AIR 2.6 (`airglobal.swc`).
    Air2_6,
    /// `FP10.3`: SWF Player 10.3 (SWF 12).
    Fp10_3,
    /// `FP11.0`: SWF Player 11.0 (SWF 13).
    Fp11_0,
    /// `FP11.1`: SWF Player 11.1 (SWF 14).
    Fp11_1,
    /// `FP11.2`: SWF Player 11.2 (SWF 15).
    Fp11_2,
    /// `FP11.3`: SWF Player 11.3 (SWF 16).
    Fp11_3,
    /// `FP11.4`: SWF Player 11.4 (SWF 17).
    Fp11_4,
    /// `FP11.5`: SWF Player 11.5 (SWF 18).
    Fp11_5,
    /// `FP11.6`: SWF Player 11.6 (SWF 19).
    Fp11_6,
    /// `FP11.7`: SWF Player 11.7 (SWF 20).
    Fp11_7,
    /// `FP11.8`: SWF Player 11.8 (SWF 21).
    Fp11_8,
    /// `FP11.9`: SWF Player 11.9 (SWF 22).
    Fp11_9,
    /// `AIR3.0`: AIR 3.0 (SWF 13, `airglobal.swc`).
    Air3_0,
    /// `AIR3.1`: AIR 3.1 (SWF 14, `airglobal.swc`).
    Air3_1,
    /// `AIR3.2`: AIR 3.2 (SWF 15, `airglobal.swc`).
    Air3_2,
    /// `AIR3.3`: AIR 3.3 (SWF 16, `airglobal.swc`).
    Air3_3,
    /// `AIR3.4`: AIR 3.4 (SWF 17, `airglobal.swc`).
    Air3_4,
    /// `AIR3.5`: AIR 3.5 (SWF 18, `airglobal.swc`).
    Air3_5,
    /// `AIR3.6`: AIR 3.6 (SWF 19, `airglobal.swc`).
    Air3_6,
    /// `AIR3.7`: AIR 3.7 (SWF 20, `airglobal.swc`).
    Air3_7,
    /// `AIR3.8`: AIR 3.8 (SWF 21, `airglobal.swc`).
    Air3_8,
    /// `AIR3.9`: AIR 3.9 (SWF 22, `airglobal.swc`).
    Air3_9,
}

impl Target {
    pub const ALL: [Target; 27] = [
        Target::Fp9,
        Target::Fp10,
        Target::Fp10_2,
        Target::SwfLite4,
        Target::Air2_5,
        Target::Air2_6,
        Target::Fp10_3,
        Target::Fp11_0,
        Target::Fp11_1,
        Target::Fp11_2,
        Target::Fp11_3,
        Target::Fp11_4,
        Target::Fp11_5,
        Target::Fp11_6,
        Target::Fp11_7,
        Target::Fp11_8,
        Target::Fp11_9,
        Target::Air3_0,
        Target::Air3_1,
        Target::Air3_2,
        Target::Air3_3,
        Target::Air3_4,
        Target::Air3_5,
        Target::Air3_6,
        Target::Air3_7,
        Target::Air3_8,
        Target::Air3_9,
    ];

    /// The targets legacy 5.5 has.
    pub const REFERENCED: [Target; 6] = [
        Target::Fp9,
        Target::Fp10,
        Target::Fp10_2,
        Target::SwfLite4,
        Target::Air2_5,
        Target::Air2_6,
    ];

    /// A player after legacy 5.5's.
    pub fn is_later(self) -> bool {
        !Target::REFERENCED.contains(&self)
    }

    /// The folder whose entries of `deps.tsv` the target takes.
    pub fn table_folder(self) -> &'static str {
        if self.is_later() {
            (if self.is_air() {
                Target::Air2_6
            } else {
                Target::Fp10_2
            })
            .folder()
        } else {
            self.folder()
        }
    }

    /// The folder name legacy 5.5 uses for the target's SWC.
    pub fn folder(self) -> &'static str {
        match self {
            Target::Fp9 => "FP9",
            Target::Fp10 => "FP10",
            Target::Fp10_2 => "FP10.2",
            Target::SwfLite4 => "Fl40",
            Target::Air2_5 => "AIR2.5",
            Target::Air2_6 => "AIR2.6",
            Target::Fp10_3 => "FP10.3",
            Target::Fp11_0 => "FP11.0",
            Target::Fp11_1 => "FP11.1",
            Target::Fp11_2 => "FP11.2",
            Target::Fp11_3 => "FP11.3",
            Target::Fp11_4 => "FP11.4",
            Target::Fp11_5 => "FP11.5",
            Target::Fp11_6 => "FP11.6",
            Target::Fp11_7 => "FP11.7",
            Target::Fp11_8 => "FP11.8",
            Target::Fp11_9 => "FP11.9",
            Target::Air3_0 => "AIR3.0",
            Target::Air3_1 => "AIR3.1",
            Target::Air3_2 => "AIR3.2",
            Target::Air3_3 => "AIR3.3",
            Target::Air3_4 => "AIR3.4",
            Target::Air3_5 => "AIR3.5",
            Target::Air3_6 => "AIR3.6",
            Target::Air3_7 => "AIR3.7",
            Target::Air3_8 => "AIR3.8",
            Target::Air3_9 => "AIR3.9",
        }
    }

    /// `playerglobal.swc`, or `airglobal.swc` for AIR.
    pub fn file_name(self) -> &'static str {
        as3c::Target::from(self).global_swc_name()
    }

    pub fn is_air(self) -> bool {
        as3c::Target::from(self).is_air()
    }

    pub fn from_folder(name: &str) -> Option<Target> {
        Target::ALL.into_iter().find(|t| t.folder() == name)
    }

    /// Whether definitions marked `[API("n")]` are part of this target.
    pub fn has_api(self, n: u32) -> bool {
        // Ruffle's ApiVersion: 660 all versions, 662 FP 10.0, 665 FP 10.0.32, 667 FP 10.1,
        // 670 FP 10.2, then every other one a player (672 FP 10.3, 674 FP 11.0, 676 FP 11.1, …
        // 692 FP 11.9) and those in between AIR versions.
        let fp: &[u32] = match self {
            Target::Fp9 => &[660],
            Target::Fp10 | Target::SwfLite4 => &[660, 662, 665, 667],
            Target::Fp10_2 => &[660, 662, 665, 667, 670],
            // AIR 2.5 runs SWF Player 10.1's API, AIR 2.6 10.2's, with AIR's own versions. (750 and
            // 751 are the generator's own: in AIR 2.5 or 2.6, and in players from 11.0.)
            Target::Air2_5 => &[660, 661, 662, 663, 664, 665, 666, 667, 668, 669, 750],
            Target::Air2_6 => &[
                660, 661, 662, 663, 664, 665, 666, 667, 668, 669, 670, 671, 750, 751,
            ],
            // AIR 3.x: AIR 2.6's and the player's of its SWF version, with AIR's own up to there.
            air if air.is_air() => {
                let newest = 671 + 2 * (as3c::Target::from(air).swf_version() as u32 - 11);
                return n > 671 && n <= newest || Target::Air2_6.has_api(n);
            }
            later => {
                let newest = 670 + 2 * (as3c::Target::from(later).swf_version() as u32 - 11);
                return n > 670 && n <= newest && n.is_multiple_of(2)
                    || matches!(n, 750 | 751) && newest >= 674
                    || Target::Fp10_2.has_api(n);
            }
        };
        fp.contains(&n)
    }
}

static FP9: &[u8] = include_bytes!("../swc/FP9/playerglobal.swc");
static FP10: &[u8] = include_bytes!("../swc/FP10/playerglobal.swc");
static FP10_2: &[u8] = include_bytes!("../swc/FP10.2/playerglobal.swc");
static FL40: &[u8] = include_bytes!("../swc/Fl40/playerglobal.swc");
static AIR2_5: &[u8] = include_bytes!("../swc/AIR2.5/airglobal.swc");
static AIR2_6: &[u8] = include_bytes!("../swc/AIR2.6/airglobal.swc");
static FP10_3: &[u8] = include_bytes!("../swc/FP10.3/playerglobal.swc");
static FP11_0: &[u8] = include_bytes!("../swc/FP11.0/playerglobal.swc");
static FP11_1: &[u8] = include_bytes!("../swc/FP11.1/playerglobal.swc");
static FP11_2: &[u8] = include_bytes!("../swc/FP11.2/playerglobal.swc");
static FP11_3: &[u8] = include_bytes!("../swc/FP11.3/playerglobal.swc");
static FP11_4: &[u8] = include_bytes!("../swc/FP11.4/playerglobal.swc");
static FP11_5: &[u8] = include_bytes!("../swc/FP11.5/playerglobal.swc");
static FP11_6: &[u8] = include_bytes!("../swc/FP11.6/playerglobal.swc");
static FP11_7: &[u8] = include_bytes!("../swc/FP11.7/playerglobal.swc");
static FP11_8: &[u8] = include_bytes!("../swc/FP11.8/playerglobal.swc");
static FP11_9: &[u8] = include_bytes!("../swc/FP11.9/playerglobal.swc");
static AIR3_0: &[u8] = include_bytes!("../swc/AIR3.0/airglobal.swc");
static AIR3_1: &[u8] = include_bytes!("../swc/AIR3.1/airglobal.swc");
static AIR3_2: &[u8] = include_bytes!("../swc/AIR3.2/airglobal.swc");
static AIR3_3: &[u8] = include_bytes!("../swc/AIR3.3/airglobal.swc");
static AIR3_4: &[u8] = include_bytes!("../swc/AIR3.4/airglobal.swc");
static AIR3_5: &[u8] = include_bytes!("../swc/AIR3.5/airglobal.swc");
static AIR3_6: &[u8] = include_bytes!("../swc/AIR3.6/airglobal.swc");
static AIR3_7: &[u8] = include_bytes!("../swc/AIR3.7/airglobal.swc");
static AIR3_8: &[u8] = include_bytes!("../swc/AIR3.8/airglobal.swc");
static AIR3_9: &[u8] = include_bytes!("../swc/AIR3.9/airglobal.swc");

impl From<Target> for as3c::Target {
    fn from(t: Target) -> as3c::Target {
        as3c::Target::from_folder(t.folder()).expect("as3c has every target")
    }
}

impl From<as3c::Target> for Target {
    fn from(t: as3c::Target) -> Target {
        Target::from_folder(t.folder()).expect("every as3c target has a SWC")
    }
}

/// The target's prebuilt `playerglobal.swc`.
pub fn swc(target: Target) -> &'static [u8] {
    match target {
        Target::Fp9 => FP9,
        Target::Fp10 => FP10,
        Target::Fp10_2 => FP10_2,
        Target::SwfLite4 => FL40,
        Target::Air2_5 => AIR2_5,
        Target::Air2_6 => AIR2_6,
        Target::Fp10_3 => FP10_3,
        Target::Fp11_0 => FP11_0,
        Target::Fp11_1 => FP11_1,
        Target::Fp11_2 => FP11_2,
        Target::Fp11_3 => FP11_3,
        Target::Fp11_4 => FP11_4,
        Target::Fp11_5 => FP11_5,
        Target::Fp11_6 => FP11_6,
        Target::Fp11_7 => FP11_7,
        Target::Fp11_8 => FP11_8,
        Target::Fp11_9 => FP11_9,
        Target::Air3_0 => AIR3_0,
        Target::Air3_1 => AIR3_1,
        Target::Air3_2 => AIR3_2,
        Target::Air3_3 => AIR3_3,
        Target::Air3_4 => AIR3_4,
        Target::Air3_5 => AIR3_5,
        Target::Air3_6 => AIR3_6,
        Target::Air3_7 => AIR3_7,
        Target::Air3_8 => AIR3_8,
        Target::Air3_9 => AIR3_9,
    }
}

/// The generator's inputs in a crate checkout (`dir` is `crates/playerglobal`).
#[derive(Debug)]
pub struct InputFiles {
    pub dir: std::path::PathBuf,
    pub edits: String,
    pub scripts: String,
    pub tags: String,
    pub deps: String,
    pub signatures: String,
}

impl InputFiles {
    pub fn load(dir: &std::path::Path) -> Result<InputFiles, String> {
        let r = |n: &str| std::fs::read_to_string(dir.join(n)).map_err(|e| format!("{n}: {e}"));
        Ok(InputFiles {
            dir: dir.to_path_buf(),
            edits: r("edits.txt")?,
            scripts: r("scripts.txt")?,
            tags: r("api-tags.tsv")?,
            deps: r("deps.tsv")?,
            signatures: r("signatures.tsv")?,
        })
    }

    /// Build several targets side by side, in order.
    pub fn build_all(&self, targets: &[Target]) -> Vec<Result<Built, String>> {
        let next = std::sync::atomic::AtomicUsize::new(0);
        let out: Vec<std::sync::Mutex<Option<Result<Built, String>>>> =
            targets.iter().map(|_| Default::default()).collect();
        let threads = std::thread::available_parallelism().map_or(1, |n| n.get().min(8));
        std::thread::scope(|s| {
            for _ in 0..threads.min(targets.len()) {
                s.spawn(|| {
                    loop {
                        let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        let Some(&t) = targets.get(i) else { break };
                        *out[i].lock().unwrap() = Some(self.build(t));
                    }
                });
            }
        });
        out.into_iter()
            .map(|m| m.into_inner().unwrap().expect("every target was built"))
            .collect()
    }

    /// Build a target from these inputs and `as3/` on disk.
    pub fn build(&self, target: Target) -> Result<Built, String> {
        let src = self.dir.join("as3");
        let read = |p: &str| std::fs::read(src.join(p)).ok();
        build(
            target,
            &Inputs {
                read: &read,
                edits: &self.edits,
                scripts: &self.scripts,
                tags: &self.tags,
                deps: &self.deps,
                signatures: &self.signatures,
            },
        )
    }

    /// Every `.as` file of `as3/`: (relative path, text).
    pub fn sources(&self) -> Result<Vec<(String, String)>, String> {
        let root = self.dir.join("as3");
        let mut out = Vec::new();
        let mut stack = vec![root.clone()];
        while let Some(d) = stack.pop() {
            for e in std::fs::read_dir(&d).map_err(|e| format!("{}: {e}", d.display()))? {
                let p = e.map_err(|e| e.to_string())?.path();
                if p.is_dir() {
                    stack.push(p);
                } else if p.extension().is_some_and(|x| x == "as") {
                    let rel = p
                        .strip_prefix(&root)
                        .unwrap()
                        .to_string_lossy()
                        .replace('\\', "/");
                    out.push((
                        rel,
                        std::fs::read_to_string(&p).map_err(|e| format!("{}: {e}", p.display()))?,
                    ));
                }
            }
        }
        out.sort();
        Ok(out)
    }
}
