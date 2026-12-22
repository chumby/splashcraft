//! Runtime shared libraries (Publish Settings ▸ ActionScript 3.0 ▸ Library path, linkage "Runtime
//! shared library"), as legacy 5.5 publishes them with its default preloader method, "wrap":
//!
//! - the movie is compiled with the RSL's SWC as an external library, so its classes are not
//!   linked; when the movie uses any of them, its root class gets an `__rslLoaders:Object`
//!   variable and the movie is wrapped;
//! - the wrapper is a two-frame SWF: frame 1 a transparent stage-sized shape, the preloader
//!   (legacy 5.5's generated `<Root>__Preloader__` class and its `fl.rsl` classes, from its
//!   `flash.swc`, merged into one DoABC) and the loading animation (`<Root>__LoadingAnimation__`,
//!   a ByteArray class on DefineBinaryData); frame 2 the movie itself, as it would be published,
//!   on DefineBinaryData for `<Root>__Content__` (its DoABC not merged, as legacy 5.5 writes it);
//! - the RSL files named by relative URLs are copied next to the movie.
//!
//! The generated classes are AuthBatchCompiler's templates (`generateRSLPreloaderPlugs`). This
//! needs legacy 5.5's own
//! "ActionScript 3.0" folder (its `flash.swc` and loading animation); without it SplashCraft links
//! RSL libraries into the movie.

use std::collections::HashSet;

/// Legacy 5.5's warning that preloading runtime shared libraries stops a movie streaming
/// (`LibraryPath/RSL/PreloadWrapWarning`): each library as its RSL's file name, "for" its feature's
/// name when it has one.
pub fn preloading_warning(libs: &[(String, Option<String>)]) -> String {
    let mut list = String::new();
    for (name, feature) in libs {
        match feature {
            Some(f) => list.push_str(&format!("{name} for {f}\n")),
            None => list.push_str(&format!("{name}\n")),
        }
    }
    format!(
        "Your content will not stream. Runtime Shared Library (RSL) preloading will require \
         all of your content to download before the first frame will play.\n\nTo prevent \
         this you can change the Runtime Shared Library Library Settings in the Advanced \
         ActionScript 3.0 Settings dialog which can be raised from the Publish Settings \
         dialog.\n\nThe Runtime Shared Libraries being preloaded are:\n\n{list}"
    )
}

/// The name a library's RSL goes by in [`preloading_warning`]: its first RSL URL's file name
/// (the SWC's when it has none).
pub(crate) fn rsl_file_name(swc: &str, urls: &[(String, String)]) -> String {
    let url = urls.first().map_or(swc, |u| u.0.as_str());
    let url = url.split(['?', '#']).next().unwrap_or(url);
    url.rsplit(['/', '\\']).next().unwrap_or(url).to_owned()
}

/// A feature's name as legacy 5.5 shows it ("TLF Text").
pub(crate) fn feature_label(name: &str) -> String {
    match name {
        "tlfText" => "TLF Text".into(),
        _ => name.into(),
    }
}

/// A library linked as an RSL.
#[derive(Debug, Clone)]
pub(crate) struct RslLibrary {
    /// The SWC (expanded path).
    pub swc: String,
    /// RSL URLs in order, each with its policy file URL.
    pub urls: Vec<(String, String)>,
    /// The library's signed SHA-256 digest (a signed `.swz`).
    pub signed_digest: Option<String>,
    /// The definitions it holds (`pkg:Name`).
    pub defs: HashSet<String>,
}

impl RslLibrary {
    pub fn read(swc: &str, data: &[u8], urls: Vec<(String, String)>) -> Result<RslLibrary, String> {
        let zip = as3c::swc::Zip::open(data).map_err(|e| format!("{swc}: {}", e.0))?;
        let cat = zip
            .read("catalog.xml")
            .map_err(|e| format!("{swc}: {}", e.0))?;
        let text = String::from_utf8_lossy(&cat);
        let catalog = as3c::swc::parse_catalog(&text).map_err(|e| format!("{swc}: {}", e.0))?;
        let defs = catalog
            .libraries
            .iter()
            .flat_map(|l| l.scripts.iter())
            .flat_map(|s| s.defs.iter().cloned())
            .collect();
        Ok(RslLibrary {
            swc: swc.to_owned(),
            urls,
            signed_digest: signed_digest(&text),
            defs,
        })
    }

    /// Whether ABC `blocks` use any of the library's definitions.
    pub fn used_by(&self, blocks: &[as3c::AbcBlock]) -> bool {
        blocks.iter().any(|b| {
            let Ok(f) = as3c_abc::read(&b.bytes) else {
                return false;
            };
            let p = &f.cpool;
            let s = |i: u32| p.string(i).map(|b| String::from_utf8_lossy(b).into_owned());
            let ns_name = |i: u32| {
                p.namespace(i)
                    .filter(|n| n.kind == 0x16)
                    .and_then(|n| s(n.name))
            };
            p.multinames.iter().any(|m| match m {
                as3c_abc::Multiname::QName { ns, name, .. } => match (ns_name(*ns), s(*name)) {
                    (Some(ns), Some(n)) => self.defs.contains(&format!("{ns}:{n}")),
                    _ => false,
                },
                as3c_abc::Multiname::Multiname { name, ns_set, .. } => {
                    let Some(n) = s(*name) else { return false };
                    p.ns_set(*ns_set).is_some_and(|set| {
                        set.iter().any(|&i| {
                            ns_name(i).is_some_and(|ns| self.defs.contains(&format!("{ns}:{n}")))
                        })
                    })
                }
                _ => false,
            })
        })
    }
}

/// The signed SHA-256 digest of a catalog's library (`<digest type="SHA-256" signed="true"
/// value="…"/>`).
fn signed_digest(catalog: &str) -> Option<String> {
    catalog.split("<digest ").skip(1).find_map(|d| {
        let tag = &d[..d.find('>')?];
        let attr = |k: &str| {
            let at = tag.find(&format!("{k}=\""))? + k.len() + 2;
            Some(&tag[at..at + tag[at..].find('"')?])
        };
        (attr("signed") == Some("true") && attr("type") == Some("SHA-256"))
            .then(|| attr("value").map(str::to_owned))
            .flatten()
    })
}

/// `String.format` with `%s` arguments in order.
fn format(f: &str, args: &[&str]) -> String {
    let mut out = String::new();
    let mut parts = f.split("%s");
    out.push_str(parts.next().unwrap_or(""));
    for (p, a) in parts.zip(args.iter().chain(std::iter::repeat(&""))) {
        out.push_str(a);
        out.push_str(p);
    }
    out
}

const BYTEARRAY: &str = "package %s {\n\timport flash.utils.ByteArray;\n\tpublic class %s extends ByteArray {\n\t}\n}\n";
const WRAPPING_PRELOADER: &str = "package %s {\n\timport flash.display.MovieClip;\n\timport fl.rsl.RSLPreloader;\n\timport fl.rsl.RSLInfo;\n\timport fl.rsl.SWZInfo;\n\tpublic class %s extends MovieClip {\n\t\tpublic var __rslPreloader:RSLPreloader;\n\t\tpublic function %s():void\n\t\t{\n\t\t    super()\n\t\t\taddFrameScript(0, frame1, 1, frame2);\n\t\t}\n\t\tpublic function frame1():void\n\t\t{\n\t\t\tstop();\n\t\t\t__rslPreloader = new RSLPreloader(this);\n\t\t\tvar si:RSLInfo;\n%s\t\t\t__rslPreloader.start(%s, \"%s\");\n\t\t}\n\t\tpublic function frame2():void\n\t\t{\n\t\t\tstop();\n\t\t\t__rslPreloader.loadContent();\n\t\t}\n\t}\n}\n";
const IN_CLASS_PRELOADER: &str = "import fl.rsl.RSLPreloader;\nimport flash.events.Event;\nvar __rslPreloader:RSLPreloader;\n__rslPreloader = new RSLPreloader();\n__initRSLPreloader();\nfunction __initRSLPreloader() {\n\timport fl.rsl.RSLInfo;\n\timport fl.rsl.SWZInfo;\n\timport fl.events.RSLEvent;\n\timport fl.events.RSLErrorEvent;\n\tvar si:RSLInfo;\n%s\ttry {\n\t\tif (this.hasOwnProperty(\"setRSLPreloader\")) {\n\t\t\tvar fn:Function = this[\"setRSLPreloader\"] as Function;\n\t\t\tif (fn != null) {\n\t\t\t\tfn(__rslPreloader);\n\t\t\t}\n\t\t}\n\t} catch (e:Error) {\n\t}\n\t__rslPreloader.addEventListener(RSLEvent.RSL_LOAD_COMPLETE, __handleRSLEvent);\n\t__rslPreloader.addEventListener(RSLEvent.RSL_PROGRESS, __handleRSLEvent);\n\t__rslPreloader.addEventListener(RSLErrorEvent.RSL_LOAD_FAILED, __handleRSLEvent);\n\t__rslPreloader.start();\n}\nfunction __handleRSLEvent(e:Event) {\n\tdispatchEvent(e);\n}\n";
const ADD_ENTRY: &str = "\t\t\tsi.addEntry(\"%s\", \"%s\");\n";
const ADD_SWZ_INFO: &str =
    "\t\t\tsi = new SWZInfo(\"%s\");\n%s\t\t\t__rslPreloader.addRSLInfo(si);\n";
const ADD_RSL_INFO: &str = "\t\t\tsi = new RSLInfo();\n%s\t\t\t__rslPreloader.addRSLInfo(si);\n";

/// The preloader's RSL entries (`formatRSLAddEntries`): per library, an `SWZInfo` with its
/// signed digest (else an `RSLInfo`) and its URLs.
fn entries(libs: &[&RslLibrary]) -> String {
    let mut out = String::new();
    for l in libs {
        let urls: String = l
            .urls
            .iter()
            .map(|(u, p)| format(ADD_ENTRY, &[u, p]))
            .collect();
        out.push_str(&match &l.signed_digest {
            Some(d) => format(ADD_SWZ_INFO, &[d, &urls]),
            None => format(ADD_RSL_INFO, &[&urls]),
        });
    }
    out
}

/// The "event" preloader method's code, added to the root class's constructor
/// (`inClassSWFPreloaderFormat`): it loads the RSLs and dispatches their events from the root.
pub(crate) fn in_class_preloader(libs: &[&RslLibrary]) -> String {
    format(IN_CLASS_PRELOADER, &[&entries(libs)])
}

/// The generated classes' names for a root class (`rsl_fla.MainTimeline`): (package, short name
/// prefix), digits prefixed with `_` as legacy 5.5 does.
fn names(root: &str) -> (String, String) {
    let fix = |s: &str| {
        if s.starts_with(|c: char| c.is_ascii_digit()) {
            format!("_{s}")
        } else {
            s.to_owned()
        }
    };
    match root.rsplit_once('.') {
        Some((p, c)) => (fix(p), fix(c)),
        None => (String::new(), root.to_owned()),
    }
}

fn qualified(pkg: &str, name: &str) -> String {
    if pkg.is_empty() {
        name.to_owned()
    } else {
        format!("{pkg}.{name}")
    }
}

/// The wrapper's compiled classes.
pub(crate) struct Preloader {
    /// Frame 1's DoABC (merged): the preloader and the loading animation class.
    pub frame1: as3c::AbcBlock,
    /// Frame 2's DoABC (not merged): the content class.
    pub frame2: as3c::AbcBlock,
    pub preloader_class: String,
    pub animation_class: String,
    pub content_class: String,
}

/// Compiles the wrapper's classes for root class `root`, `base` the movie's request (target,
/// player global, library path), `file` the main plug's path (the FLA's folder, with `/`).
pub(crate) fn compile_preloader(
    base: &as3c::Request,
    root: &str,
    libs: &[&RslLibrary],
    file: &str,
    fs: std::sync::Arc<dyn as3c::SourceProvider>,
) -> Result<Preloader, Vec<as3c::Diagnostic>> {
    let (pkg, cls) = names(root);
    let anim = format!("{cls}__LoadingAnimation__");
    let content = format!("{cls}__Content__");
    let pre = format!("{cls}__Preloader__");
    let (anim_q, content_q, pre_q) = (
        qualified(&pkg, &anim),
        qualified(&pkg, &content),
        qualified(&pkg, &pre),
    );
    let unit = |q: &str, text: String| as3c::SourceUnit {
        unit_id: file.to_owned(),
        qualified_name: q.to_owned(),
        text,
    };
    let anim_u = unit(&anim_q, format(BYTEARRAY, &[&pkg, &anim]));
    let content_u = unit(&content_q, format(BYTEARRAY, &[&pkg, &content]));
    let pre_u = unit(
        &pre_q,
        format(
            WRAPPING_PRELOADER,
            &[&pkg, &pre, &pre, &entries(libs), &anim, &content_q],
        ),
    );
    let request = |roots: Vec<String>, units: Vec<as3c::SourceUnit>, merge: bool| as3c::Request {
        roots,
        units,
        merge_abc: merge,
        timeline_classes: Vec::new(),
        source_paths: Vec::new(),
        ..base.clone()
    };
    let one = |r: as3c::Request| -> Result<as3c::AbcBlock, Vec<as3c::Diagnostic>> {
        let mut reply = as3c::compile(&r, fs.clone());
        if reply.has_errors() || reply.abc_blocks.len() != 1 {
            return Err(reply.diagnostics);
        }
        Ok(reply.abc_blocks.remove(0))
    };
    let frame1 = one(request(
        vec![pre_q.clone()],
        vec![anim_u, content_u.clone(), pre_u],
        true,
    ))?;
    let mut frame2 = one(request(vec![content_q.clone()], vec![content_u], false))?;
    // Written as the other blocks are: lazily initialized, no name.
    frame2.name = String::new();
    frame2.lazy_init = true;
    Ok(Preloader {
        frame1,
        frame2,
        preloader_class: pre_q,
        animation_class: anim_q,
        content_class: content_q,
    })
}

/// A signed integer's bit count in a SWF bit field.
fn sbits(v: i32) -> u32 {
    if v == 0 {
        1
    } else if v < 0 {
        33 - (!v).leading_zeros()
    } else {
        33 - v.leading_zeros()
    }
}

#[derive(Default)]
struct Bits {
    out: Vec<u8>,
    acc: u32,
    n: u32,
}

impl Bits {
    fn put(&mut self, v: i64, n: u32) {
        for i in (0..n).rev() {
            self.acc = (self.acc << 1) | ((v >> i) & 1) as u32;
            self.n += 1;
            if self.n == 8 {
                self.out.push(self.acc as u8);
                self.acc = 0;
                self.n = 0;
            }
        }
    }
    fn flush(&mut self) {
        if self.n > 0 {
            self.out.push((self.acc << (8 - self.n)) as u8);
            self.acc = 0;
            self.n = 0;
        }
    }
}

/// Frame 1's shape: the stage's rectangle, filled and stroked with transparent red, drawn
/// with fill 1 from the bottom right corner (`w`, `h` in twips).
fn stage_shape(w: i32, h: i32) -> Vec<u8> {
    let mut b = Bits::default();
    let n = sbits(w).max(sbits(h));
    b.put(i64::from(n), 5);
    for v in [0, w, 0, h] {
        b.put(i64::from(v), n);
    }
    b.flush();
    let mut body = 1u16.to_le_bytes().to_vec();
    body.extend(b.out);
    body.extend([1, 0, 0xff, 0, 0, 0]); // a solid fill
    body.extend([1, 20, 0, 0xff, 0, 0, 0]); // a 1-pixel line
    body.push(0x11);
    let mut b = Bits::default();
    // Move to (w, h), fill 1.
    b.put(0, 1);
    b.put(0b00101, 5);
    let n = sbits(w).max(sbits(h));
    b.put(i64::from(n), 5);
    b.put(i64::from(w), n);
    b.put(i64::from(h), n);
    b.put(1, 1);
    for (horizontal, v) in [(true, -w), (false, -h), (true, w), (false, h)] {
        let n = sbits(v).max(2);
        b.put(0b11, 2);
        b.put(i64::from(n - 2), 4);
        b.put(0, 1);
        b.put(i64::from(!horizontal), 1);
        b.put(i64::from(v), n);
    }
    b.put(0, 6);
    b.flush();
    body.extend(b.out);
    body
}

fn long_tag(code: u16, body: &[u8]) -> Vec<u8> {
    let mut t = ((code << 6) | 0x3f).to_le_bytes().to_vec();
    t.extend((body.len() as u32).to_le_bytes());
    t.extend(body);
    t
}

fn do_abc(b: &as3c::AbcBlock) -> Vec<u8> {
    let mut body = u32::from(b.lazy_init).to_le_bytes().to_vec();
    body.extend(b.name.as_bytes());
    body.push(0);
    body.extend(&b.bytes);
    long_tag(82, &body)
}

fn binary_data(id: u16, data: &[u8]) -> Vec<u8> {
    let mut body = id.to_le_bytes().to_vec();
    body.extend([0; 4]);
    body.extend(data);
    long_tag(87, &body)
}

fn symbol_class(entries: &[(u16, &str)]) -> Vec<u8> {
    let mut body = (entries.len() as u16).to_le_bytes().to_vec();
    for (id, c) in entries {
        body.extend(id.to_le_bytes());
        body.extend(c.as_bytes());
        body.push(0);
    }
    crate::short_or_long(76, &body)
}

/// The wrapping SWF around `content` (the movie as published): `head` its FileAttributes,
/// Metadata and SetBackgroundColor tags, `header` its header (two frames here).
pub(crate) fn wrap(
    p: &Preloader,
    animation: &[u8],
    content: &[u8],
    head: &[u8],
    header: &swf::Header,
) -> Result<Vec<u8>, String> {
    let w = header.stage_size.x_max.get();
    let h = header.stage_size.y_max.get();
    let mut tags = head.to_vec();
    tags.extend(long_tag(32, &stage_shape(w, h)));
    tags.extend(crate::short_or_long(4, &[1, 0, 1, 0, 0]));
    tags.extend(do_abc(&p.frame1));
    tags.extend(binary_data(2, animation));
    tags.extend(symbol_class(&[
        (0, &p.preloader_class),
        (2, &p.animation_class),
    ]));
    tags.extend(crate::short_or_long(1, &[]));
    tags.extend(do_abc(&p.frame2));
    tags.extend(binary_data(3, content));
    tags.extend(symbol_class(&[(3, &p.content_class)]));
    tags.extend(crate::short_or_long(1, &[]));
    tags.extend(crate::short_or_long(0, &[]));
    let header = swf::Header {
        num_frames: 2,
        ..header.clone()
    };
    let mut out = Vec::new();
    swf::write::write_swf_raw_tags(&header, &tags, &mut out).map_err(|e| e.to_string())?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    #[test]
    fn stage_shape_as_legacy() {
        // Legacy 5.5's, 550 × 400.
        assert_eq!(
            super::stage_shape(11000, 8000),
            hex(
                "01007800055f00000fa0000100ff000000011400ff0000001115eabe0fa07d2a8478c181e8abe3c5f40000"
            )
        );
    }

    #[test]
    fn digest_and_entries() {
        let cat = r#"<digests>
        <digest type="SHA-256" signed="true" value="8f90"   />
        <digest type="SHA-256" signed="false" value="8b1f"   /></digests>"#;
        assert_eq!(super::signed_digest(cat).as_deref(), Some("8f90"));
        let l = super::RslLibrary {
            swc: String::new(),
            urls: vec![
                ("http://a/t.swz".into(), "http://a/crossdomain.xml".into()),
                ("t.swz".into(), String::new()),
            ],
            signed_digest: Some("8f90".into()),
            defs: Default::default(),
        };
        assert_eq!(
            super::entries(&[&l]),
            "\t\t\tsi = new SWZInfo(\"8f90\");\n\t\t\tsi.addEntry(\"http://a/t.swz\", \"http://a/crossdomain.xml\");\n\t\t\tsi.addEntry(\"t.swz\", \"\");\n\t\t\t__rslPreloader.addRSLInfo(si);\n"
        );
        assert_eq!(
            super::names("rsl_fla.MainTimeline"),
            ("rsl_fla".into(), "MainTimeline".into())
        );
        assert_eq!(super::names("Main"), (String::new(), "Main".into()));
    }

    fn hex(s: &str) -> Vec<u8> {
        (0..s.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
            .collect()
    }
}
