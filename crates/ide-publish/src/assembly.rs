//! Compile to Assembly: a script compiled as it is published, shown as `.avm1` or `.avm2`
//! text with its source lines as comments (crate `ide-asm`).
//!
//! The document is published in memory with [`Options::assembly`] set: ActionScript 1.0 and
//! 2.0 note where each line's code starts (as2c's `lines`, which changes no code) and hand
//! back each script's compiled pieces; ActionScript 3.0 compiles with `debugfile`/`debugline`
//! and hands back each timeline's class and frame scripts. The code shown is the published
//! movie's; for ActionScript 3.0 the debug instructions are left out of the listing (their
//! lines stay as comments).

use crate::*;
use ide_asm::avm1;
use std::fmt::Write as _;

/// What [`Options::assembly`] asks for besides the document's own scripts.
#[derive(Debug, Clone, Default)]
pub struct AsmRequest {
    /// A script file to compile too, as edited (it needn't be saved).
    pub file: Option<AsmFile>,
    /// For a listing: ActionScript 1.0/2.0 notes where lines start (no code changes),
    /// 3.0 compiles with debug instructions. Else the movie is the one published.
    pub listing: bool,
}

/// A script file for [`AsmRequest::file`].
#[derive(Debug, Clone)]
pub struct AsmFile {
    /// Its full path.
    pub path: String,
    pub text: String,
    /// A class file: its class (dotted) and the folder its package starts in. `None`: an
    /// ActionScript 1.0/2.0 script compiled as a frame's is.
    pub class: Option<(String, String)>,
}

/// One compiled piece of an ActionScript 1.0/2.0 script.
#[derive(Debug, Clone)]
pub struct As2Piece {
    /// Its `.avm1` directive and settings: `doaction`, `initaction order=1`,
    /// `button condition=0x0008`, `clipevent events=0x00000001`.
    pub head: String,
    pub actions: Vec<u8>,
    /// (line, offset in `actions`) where each line's code starts.
    pub lines: Vec<(u32, u32)>,
}

/// An ActionScript 1.0/2.0 script as compiled.
#[derive(Debug, Clone)]
pub struct As2Script {
    /// The script it is; a class file's path for a class.
    pub source: Source,
    /// Its name, as the debugger's.
    pub name: String,
    pub text: String,
    pub pieces: Vec<As2Piece>,
}

/// An ActionScript 3.0 timeline's class.
#[derive(Debug, Clone)]
pub struct As3Timeline {
    /// The symbol whose timeline it is; `None` for the main timeline.
    pub symbol: Option<String>,
    pub class: String,
    /// Frame scripts: (frame index, text), top layer first.
    pub frames: Vec<(u32, String)>,
}

/// What a publish with [`Options::assembly`] hands back.
#[derive(Debug, Clone, Default)]
pub struct AsmInfo {
    pub as2: Vec<As2Script>,
    pub as3: Vec<As3Timeline>,
}

/// Compile to Assembly's result.
#[derive(Debug, Clone)]
pub struct Assembled {
    pub kind: ide_asm::Kind,
    pub text: String,
}

impl As2Script {
    /// From as2c's output for a unit.
    pub(crate) fn of_unit(
        source: Source,
        name: String,
        text: String,
        u: &as2c::UnitOutput,
        kind: u32,
    ) -> Self {
        let mut pieces = Vec::new();
        if kind == 1 {
            pieces.push(As2Piece {
                head: "doaction".into(),
                actions: u.actions.clone(),
                lines: u.lines.clone(),
            });
        }
        for c in &u.init_clips {
            let order = c.order.map(|o| format!(" order={o}")).unwrap_or_default();
            pieces.push(As2Piece {
                head: format!("initaction{order}"),
                actions: c.actions.clone(),
                lines: c.lines.clone(),
            });
        }
        for h in &u.handlers {
            let key = h.key.map(|k| format!(" key={k}")).unwrap_or_default();
            let head = if kind == 2 {
                format!("button condition=0x{:04x}", h.button_condition())
            } else {
                format!("clipevent events=0x{:08x}{key}", h.events)
            };
            pieces.push(As2Piece {
                head,
                actions: h.actions.clone(),
                lines: h.lines.clone(),
            });
        }
        As2Script {
            source,
            name,
            text,
            pieces,
        }
    }

    /// Its listing. Each piece is named by its place in the movie (`places`, the published
    /// movie's), found by its bytes; `movie` is the `.movie` line's.
    /// `scenes`: the document's (name, first frame), written as `.scene` lines for Decompile
    /// (the movie doesn't keep scene names).
    fn assembly(
        &self,
        places: &[ide_asm::swf::Place],
        movie: &str,
        scenes: &[(String, u32)],
    ) -> String {
        let mut o = format!("; AVM1 assembly of {} (SplashCraft)\n", self.name);
        o.push_str("; as published; source lines are comments\n");
        let _ = writeln!(
            o,
            "; Test Movie puts the code back into the movie\n.movie {movie}"
        );
        if scenes.len() > 1 {
            o.push_str("; the scenes (where gotoAndPlay(\"Scene 2\", 1) goes)\n");
            for (name, start) in scenes {
                let _ = writeln!(
                    o,
                    ".scene name={} frame={}",
                    ide_asm::text::quote(name.as_bytes()),
                    start + 1
                );
            }
        }
        let mut used = vec![false; places.len()];
        // A frame's script: its own frame first among places of the same bytes.
        let frame = match &self.source {
            Source::Frame { frame, .. } => Some((frame + 1).to_string()),
            _ => None,
        };
        for p in &self.pieces {
            let kind = p.head.split(' ').next().unwrap_or("");
            let fits =
                |i: usize| !used[i] && places[i].kind == kind && places[i].bytes == p.actions;
            let own_frame = |i: &usize| {
                frame.is_some()
                    && (places[*i].attrs.iter())
                        .any(|(k, v)| k == "frame" && Some(v) == frame.as_ref())
            };
            let found = (0..places.len())
                .filter(|&i| fits(i))
                .find(own_frame)
                .or_else(|| (0..places.len()).find(|&i| fits(i)));
            let head = match found {
                Some(i) => {
                    used[i] = true;
                    places[i].head()
                }
                None => p.head.clone(),
            };
            let mut notes = avm1::Notes::new();
            for &(line, at) in &p.lines {
                let t = ide_asm::swd::nth_line(&self.text, line)
                    .map(str::trim)
                    .unwrap_or("");
                let n = if t.is_empty() {
                    format!("line {line}")
                } else {
                    format!("{line}: {t}")
                };
                let v = notes.entry(at as usize).or_default();
                // A line noted twice at one place (a statement's parts) is shown once.
                if !v.contains(&n) {
                    v.push(n);
                }
            }
            let _ = write!(
                o,
                "\n.{}\n{}.end\n",
                head,
                avm1::disassemble(&p.actions, &notes)
            );
        }
        o
    }
}

fn publish_for_assembly(doc: Arc<Document>, opts: &Options, req: AsmRequest) -> Published {
    let mut o = opts.clone();
    o.assembly = Some(AsmRequest {
        listing: true,
        ..req
    });
    // Nothing random needs to differ.
    o.seed = Some(1);
    publish(doc, &o)
}

/// The errors, as Compile to Assembly reports them.
fn errors(p: &Published) -> Vec<Message> {
    p.messages.iter().filter(|m| m.error).cloned().collect()
}

fn no_code(what: &str) -> Vec<Message> {
    vec![Message {
        error: true,
        text: format!("{what} has no compiled code to show."),
        ..Default::default()
    }]
}

/// The script `source` of `doc` (a frame's or an instance's) as compiled into the movie.
/// `Err`: why there is nothing to show (compile errors, as Compiler Errors lists them).
pub fn script_assembly(
    doc: Arc<Document>,
    opts: &Options,
    source: &Source,
) -> Result<Assembled, Vec<Message>> {
    let settings = Settings::of(&doc);
    let as3 = settings.as_version >= 3;
    let scenes = crate::as2::scene_starts(&doc);
    let p = publish_for_assembly(doc, opts, AsmRequest::default());
    let errs = errors(&p);
    if !errs.is_empty() {
        return Err(errs);
    }
    let info = p.assembly.unwrap_or_default();
    if !as3 {
        let s = info
            .as2
            .iter()
            .find(|s| &s.source == source)
            .ok_or_else(|| no_code("This script"))?;
        let places = ide_asm::swf::places(&p.swf).unwrap_or_default();
        return Ok(Assembled {
            kind: ide_asm::Kind::Avm1,
            text: s.assembly(&places, "document", &scenes),
        });
    }
    let Source::Frame {
        timeline, frame, ..
    } = source
    else {
        return Err(no_code("This script"));
    };
    let symbol = match timeline {
        TimelineRef::Scene(_) => None,
        TimelineRef::Symbol(n) => Some(n.clone()),
    };
    let t = info
        .as3
        .iter()
        .find(|t| t.symbol == symbol)
        .ok_or_else(|| no_code("This timeline"))?;
    let text = as3_class(&p.swf, &t.class, settings.debugging, "document", &|name| {
        // `pkg.Class::frame3`: frame 3's scripts, top layer first.
        let n: u32 = name
            .strip_prefix(&format!("{}::frame", t.class))?
            .parse()
            .ok()?;
        let v: Vec<&str> = t
            .frames
            .iter()
            .filter(|(f, _)| f + 1 == n)
            .map(|(_, s)| s.as_str())
            .collect();
        (!v.is_empty()).then(|| v.join("\n"))
    })
    .ok_or_else(|| no_code("This timeline's class"))?;
    let head = format!(
        "; AVM2 assembly of {} (SplashCraft), frame {} is frame{}\n; as published; source lines are comments\n",
        t.class,
        frame + 1,
        frame + 1
    );
    Ok(Assembled {
        kind: ide_asm::Kind::Avm2,
        text: head + &text,
    })
}

/// The script file `path` (its text as edited) as compiled: a class with `doc`'s settings
/// (else a new document's), or an ActionScript 1.0/2.0 script as a frame's is compiled.
pub fn file_assembly(
    doc: Option<Arc<Document>>,
    opts: &Options,
    path: &str,
    text: &str,
) -> Result<Assembled, Vec<Message>> {
    let as3 = text_is_as3(text);
    let (doc, req, class) = file_request(doc, path, text)?;
    let debugging = Settings::of(&doc).debugging;
    let scenes = crate::as2::scene_starts(&doc);
    let p = publish_for_assembly(doc, opts, req);
    // Only this file's errors matter (the document's own scripts aren't asked about).
    let file_errs = file_errors(&p, path);
    if !file_errs.is_empty() {
        return Err(file_errs);
    }
    let movie = format!("document file={}", ide_asm::text::quote(path.as_bytes()));
    let info = p.assembly.clone().unwrap_or_default();
    let name = std::path::Path::new(path)
        .file_name()
        .map_or(path.into(), |n| n.to_string_lossy().into_owned());
    if !as3 {
        let s = (info.as2.iter())
            .find(|s| s.source == Source::File(path.to_owned()))
            .ok_or_else(|| {
                if errors(&p).is_empty() {
                    no_code(&name)
                } else {
                    errors(&p)
                }
            })?;
        let places = ide_asm::swf::places(&p.swf).unwrap_or_default();
        return Ok(Assembled {
            kind: ide_asm::Kind::Avm1,
            text: s.assembly(&places, &movie, &scenes),
        });
    }
    let (class, _) = class.expect("an AS3 class");
    let text_of = |n: &str| -> Option<String> {
        let f = ide_asm::swf::debug_file_path(n);
        if same_file(&f, path) {
            return Some(text.to_owned());
        }
        std::fs::read(&f)
            .ok()
            .map(|b| String::from_utf8_lossy(&b).into_owned())
    };
    let body = as3_class(&p.swf, &class, debugging, &movie, &text_of).ok_or_else(|| {
        if errors(&p).is_empty() {
            no_code(&name)
        } else {
            errors(&p)
        }
    })?;
    let head = format!(
        "; AVM2 assembly of {class} (SplashCraft)\n; as published; source lines are comments\n"
    );
    Ok(Assembled {
        kind: ide_asm::Kind::Avm2,
        text: head + &body,
    })
}

/// The errors in the file `path`.
fn file_errors(p: &Published, path: &str) -> Vec<Message> {
    errors(p)
        .into_iter()
        .filter(|m| {
            m.source
                .as_ref()
                .is_some_and(|s| *s == Source::File(path.to_owned()))
                || m.location.contains(path)
        })
        .collect()
}

/// The movie a listing's code goes back into (its `.movie document`): `doc` published,
/// with the script file `file` (path, text as edited) when the listing was of one, as
/// [`file_assembly`] compiled it. `Err`: the errors that stop it.
pub fn movie_for(
    doc: Option<Arc<Document>>,
    opts: &Options,
    file: Option<(&str, &str)>,
) -> Result<Vec<u8>, Vec<Message>> {
    let mut o = opts.clone();
    o.seed = Some(1);
    let p = match file {
        Some((path, text)) => {
            let (doc, req, _) = file_request(doc, path, text)?;
            o.assembly = Some(req);
            let p = publish(doc, &o);
            let errs = file_errors(&p, path);
            if !errs.is_empty() {
                return Err(errs);
            }
            p
        }
        None => {
            let Some(doc) = doc else {
                return Err(vec![Message {
                    error: true,
                    text: "This assembly goes into the open document (.movie document): open it first."
                        .into(),
                    ..Default::default()
                }]);
            };
            o.assembly = None;
            let p = publish(doc, &o);
            let errs = errors(&p);
            if !errs.is_empty() {
                return Err(errs);
            }
            p
        }
    };
    Ok(p.swf)
}

/// The document a script file is compiled in, and the request: `doc` when its
/// ActionScript version is the file's, else a new document. The class it defines, with the
/// folder its package starts in.
#[allow(clippy::type_complexity)]
fn file_request(
    doc: Option<Arc<Document>>,
    path: &str,
    text: &str,
) -> Result<(Arc<Document>, AsmRequest, Option<(String, String)>), Vec<Message>> {
    let as3 = text_is_as3(text);
    let class = class_of(text, as3);
    if as3 && class.is_none() {
        return Err(vec![Message {
            error: true,
            text: "Compile to Assembly takes an ActionScript 3.0 class file (package … { public class … })."
                .into(),
            ..Default::default()
        }]);
    }
    let class = class.map(|c| {
        // The folder the package starts in: the file's, up one for each part of the package.
        let mut root = std::path::Path::new(path)
            .parent()
            .map(|p| p.to_path_buf())
            .unwrap_or_default();
        for _ in c.split('.').skip(1) {
            root = root.parent().map(|p| p.to_path_buf()).unwrap_or_default();
        }
        (c, root.to_string_lossy().into_owned())
    });
    let doc = match doc {
        Some(d) if (Settings::of(&d).as_version >= 3) == as3 => d,
        _ => Arc::new(scratch_document(as3)),
    };
    let req = AsmRequest {
        file: Some(AsmFile {
            path: path.to_owned(),
            text: text.to_owned(),
            class: class.clone(),
        }),
        listing: false,
    };
    Ok((doc, req, class))
}

pub(crate) fn same_file(a: &str, b: &str) -> bool {
    let n = |s: &str| {
        std::path::Path::new(s)
            .components()
            .collect::<std::path::PathBuf>()
    };
    n(a) == n(b)
}

/// Whether a script file's text is ActionScript 3.0: its first statement is `package`.
fn text_is_as3(text: &str) -> bool {
    first_words(text).first().is_some_and(|w| w == "package")
}

/// The words of `text` outside comments and strings, up to the first `{` after a class.
fn first_words(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let b = text.as_bytes();
    let mut i = 0;
    while i < b.len() && out.len() < 64 {
        let c = b[i];
        if text[i..].starts_with("//") {
            i = text[i..].find('\n').map_or(b.len(), |n| i + n);
        } else if text[i..].starts_with("/*") {
            i = text[i + 2..].find("*/").map_or(b.len(), |n| i + n + 4);
        } else if c == b'"' || c == b'\'' {
            i += 1;
            while i < b.len() && b[i] != c {
                i += if b[i] == b'\\' { 2 } else { 1 };
            }
            i += 1;
        } else if c.is_ascii_alphabetic() || c == b'_' || c == b'$' {
            let s = i;
            while i < b.len()
                && (b[i].is_ascii_alphanumeric() || matches!(b[i], b'_' | b'$' | b'.'))
            {
                i += 1;
            }
            out.push(text[s..i].to_owned());
        } else {
            if c == b'{' {
                out.push("{".into());
            }
            i += 1;
        }
    }
    out
}

/// The class (or interface) a class file defines, dotted: AS3's `package a.b { … class C`,
/// AS2's `class a.b.C`.
fn class_of(text: &str, as3: bool) -> Option<String> {
    let w = first_words(text);
    let at = w.iter().position(|x| x == "class" || x == "interface")?;
    let name = w.get(at + 1)?;
    if !as3 {
        return Some(name.clone());
    }
    let pkg = match w.get(1) {
        Some(p) if p != "{" => p.clone(),
        _ => String::new(),
    };
    Some(if pkg.is_empty() {
        name.clone()
    } else {
        format!("{pkg}.{name}")
    })
}

/// A new document for compiling a file when none fits: ActionScript 3.0 or 2.0.
fn scratch_document(as3: bool) -> Document {
    use ide_model::document::{DocKind, NewDocument};
    let kind = if as3 {
        DocKind::ActionScript3
    } else {
        DocKind::ActionScript2
    };
    Document::new_document("Untitled-1", &NewDocument::of(kind))
}

/// The class `class` in the movie's ABC, as `.avm2` text (its script alone).
/// `debugging`: the document's own Permit debugging; without it the method names a debug
/// build keeps are left out, as the movie has none.
/// `movie`: the `.movie` line's (where Test Movie puts the code back).
fn as3_class(
    swf: &[u8],
    class: &str,
    debugging: bool,
    movie: &str,
    sources: &dyn Fn(&str) -> Option<String>,
) -> Option<String> {
    let buf = swf::decompress_swf(swf).ok()?;
    let m = swf::parse_swf(&buf).ok()?;
    let (pkg, name) = class.rsplit_once('.').unwrap_or(("", class));
    let mut block = 0usize;
    for t in &m.tags {
        let data = match t {
            swf::Tag::DoAbc(d) => *d,
            swf::Tag::DoAbc2(d) => d.data,
            _ => continue,
        };
        block += 1;
        let Ok(mut f) = as3c_abc::read(data) else {
            continue;
        };
        let p = &f.cpool;
        let defines = |s: &as3c_abc::Script| {
            s.traits.iter().any(|t| {
                matches!(t.data, as3c_abc::TraitData::Class { .. })
                    && match p.multiname(t.name) {
                        Some(as3c_abc::Multiname::QName { ns, name: n, .. }) => {
                            p.string(*n) == Some(name.as_bytes())
                                && p.namespace(*ns)
                                    .and_then(|ns| p.string(ns.name))
                                    .unwrap_or(b"")
                                    == pkg.as_bytes()
                        }
                        _ => false,
                    }
            })
        };
        if let Some(k) = f.scripts.iter().position(defines) {
            if !debugging {
                f.methods.iter_mut().for_each(|m| m.name = 0);
            }
            let opts = ide_asm::avm2::Options {
                pool: false,
                strip_debug: !debugging,
            };
            let listing = ide_asm::avm2::disassemble_scripts(
                &f,
                &format!(" block={}", block - 1),
                opts,
                Some(sources),
                &[k],
            );
            return Some(format!(
                "; Test Movie puts the code back into the movie\n.movie {movie}\n{listing}"
            ));
        }
    }
    None
}
