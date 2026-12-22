//! [`crate::compile`]: a [`Request`] through the batch compiler (`crate::batch`), with sources
//! and SWCs read through the [`SourceProvider`].

use std::collections::HashMap;
use std::sync::Arc;

use crate::batch::{BatchOptions, ClassPath, SourceFile, SwcGroupKind, SwcGroups};
use crate::vfs::normalize;
use crate::{AbcBlock, DefinedClass, Diagnostic, Dialect, EmbedKind, EmbeddedAsset, MetadataTag, Reply, Request, Severity, SourceProvider};

/// The source paths on a provider, with the request's units in front.
struct VfsClassPath<'a> {
    fs: &'a dyn SourceProvider,
    roots: Vec<String>,
    units: HashMap<String, (String, Vec<u8>)>,
}

fn join(dir: &str, rel: &str) -> String {
    if dir.is_empty() { normalize(rel) } else { normalize(&format!("{dir}/{rel}")) }
}

impl ClassPath for VfsClassPath<'_> {
    fn find(&self, dotted: &str) -> Option<SourceFile> {
        if dotted.contains('$') {
            return None;
        }
        if let Some((id, text)) = self.units.get(dotted) {
            return Some(SourceFile { path: id.clone(), root: String::new(), text: text.clone() });
        }
        let rel = format!("{}.as", dotted.replace('.', "/"));
        for r in &self.roots {
            let path = join(r, &rel);
            if let Some(text) = self.fs.read(&path) {
                return Some(SourceFile { path, root: r.clone(), text });
            }
        }
        None
    }

    fn has_package(&self, pkg: &str) -> bool {
        let prefix = format!("{pkg}.");
        if self.units.keys().any(|k| k.starts_with(&prefix)) {
            return true;
        }
        let rel = pkg.replace('.', "/");
        self.roots.iter().any(|r| self.fs.list_dir(&join(r, &rel)).is_some())
    }

    fn asset(&self, path: &str) -> Option<Vec<u8>> {
        self.fs.read(path)
    }

    /// ASC resolves an include relative to the including file's directory.
    fn include(&self, from: &str, filespec: &str) -> Result<(String, Vec<u8>), String> {
        let spec = filespec.replace('\\', "/");
        let path = if spec.starts_with('/') {
            normalize(&spec)
        } else {
            let from = from.replace('\\', "/");
            let dir = from.rfind('/').map(|i| &from[..i]).unwrap_or("");
            fold_dots(&join(dir, &spec))
        };
        match self.fs.read(&path) {
            Some(b) => Ok((path, b)),
            None => Err(path),
        }
    }
}

/// Fold `..` segments (Java's getCanonicalPath does this even for missing files).
fn fold_dots(p: &str) -> String {
    let abs = p.starts_with('/');
    let mut out: Vec<&str> = Vec::new();
    for seg in p.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                out.pop();
            }
            s => out.push(s),
        }
    }
    let j = out.join("/");
    if abs { format!("/{j}") } else { j }
}

fn swc_files(fs: &dyn SourceProvider, path: &str) -> Vec<String> {
    if path.to_ascii_lowercase().ends_with(".swc") {
        return vec![path.to_string()];
    }
    let mut names: Vec<String> = fs.list_dir(path).unwrap_or_default().into_iter().filter(|n| n.to_ascii_lowercase().ends_with(".swc")).collect();
    names.sort();
    names.into_iter().map(|n| join(path, &n)).collect()
}

fn error(unit_id: &str, message: String) -> Diagnostic {
    Diagnostic { unit_id: unit_id.to_string(), line: 0, column: 0, severity: Severity::Error, code: 0, message }
}

pub fn compile(request: &Request, fs: Arc<dyn SourceProvider>) -> Reply {
    let mut reply = Reply::default();

    // SWCs: the global SWC, then the library path, then the external library path.
    let mut groups = SwcGroups::default();
    let mut load = |kind: SwcGroupKind, path: &str, reply: &mut Reply| match crate::swc::load_swc(fs.as_ref(), path) {
        Ok(swc) => groups.add_swc(kind, path, &swc),
        Err(e) => reply.diagnostics.push(error(path, format!("cannot load SWC: {}", e.0))),
    };
    if request.global_swc.is_empty() {
        reply.diagnostics.push(error("", format!("no {} given", request.target.global_swc_name())));
    } else {
        load(SwcGroupKind::PlayerGlobal, &request.global_swc, &mut reply);
    }
    for p in &request.library_paths {
        for f in swc_files(fs.as_ref(), p) {
            load(SwcGroupKind::Library, &f, &mut reply);
        }
    }
    for p in &request.external_library_paths {
        for f in swc_files(fs.as_ref(), p) {
            load(SwcGroupKind::External, &f, &mut reply);
        }
    }

    let cp = VfsClassPath {
        fs: fs.as_ref(),
        roots: request.source_paths.iter().map(|p| normalize(p)).collect(),
        units: request.units.iter().map(|u| (u.qualified_name.clone(), (u.unit_id.clone(), u.text.clone().into_bytes()))).collect(),
    };
    // Timeline classes: one make_movieclip plug each.
    let mut plugs = Vec::new();
    let mut plug_names = Vec::new();
    let mut maps = Vec::new();
    for t in &request.timeline_classes {
        let source = if t.class_provided {
            match cp.find(&t.qualified_name) {
                Some(f) => Some(f),
                None => {
                    reply.diagnostics.push(error(&t.unit_id, format!("no source for timeline class {}", t.qualified_name)));
                    continue;
                }
            }
        } else {
            None
        };
        let (plug, map) = crate::timeline::timeline_plug(t, &request.timeline_folder, request.declare_stage_instances, source);
        plugs.push(plug);
        plug_names.push(t.qualified_name.clone());
        maps.push(map);
    }
    let provided: Vec<&str> = request.timeline_classes.iter().filter(|t| t.class_provided).map(|t| t.qualified_name.as_str()).collect();
    // A root without source may be a library SWC's class (a compiled clip's).
    let in_swc = |r: &str| groups.lookup(&crate::batch::swc_key(r)).is_some();
    for r in &request.roots {
        if cp.find(r).is_none() && !in_swc(r) {
            reply.diagnostics.push(error("", format!("no source for root class {r}")));
        }
    }
    let vars: Vec<(String, String, String)> = request.config.iter().map(|c| (c.namespace.clone(), c.name.clone(), c.value.clone())).collect();
    let opts = BatchOptions {
        strict: request.strict,
        as3: request.dialect == Dialect::As3,
        warnings: request.warnings,
        debug: request.debug,
        omit_trace: request.omit_trace,
        emit_metadata: false,
        optimize: request.merge_abc && !request.swc_export,
        swf_version: request.swf_version.unwrap_or(request.target.swf_version()),
        config_code: as3c_syntax::config_code(&vars),
        disabled_warnings: request.disabled_warnings.iter().map(|&w| w as i32).collect(),
        java_maps: crate::batch::java_map::JavaMaps::Java5,
        implicit_imports: if plugs.is_empty() { None } else { Some(crate::timeline::implicit_import_script(request.target).into_bytes()) },
        swc_export: request.swc_export,
        expected_bases: request.expected_bases.iter().cloned().collect(),
        loader_frame: request.loader_frame.as_ref().map(|l| (l.root.clone(), l.on_stage.clone())),
    };
    let roots: Vec<String> =
        request.roots.iter().filter(|r| !provided.contains(&r.as_str()) && (cp.find(r).is_some() || in_swc(r))).cloned().collect();
    // The plugs in `plug_order`, then the rest: timelines, then roots.
    let mut order = Vec::new();
    for n in &request.plug_order {
        if let Some(i) = plug_names.iter().position(|p| p == n) {
            order.push(crate::batch::PlugRef::Timeline(i));
        } else if roots.contains(n) {
            order.push(crate::batch::PlugRef::Root(n.clone()));
        }
    }
    for i in 0..plugs.len() {
        if !order.contains(&crate::batch::PlugRef::Timeline(i)) {
            order.push(crate::batch::PlugRef::Timeline(i));
        }
    }
    for r in &roots {
        if !order.iter().any(|o| *o == crate::batch::PlugRef::Root(r.clone())) {
            order.push(crate::batch::PlugRef::Root(r.clone()));
        }
    }
    let run = || crate::batch::compile_in_order(&opts, &cp, &groups, &plugs, &order);
    let result = match std::panic::catch_unwind(std::panic::AssertUnwindSafe(run)) {
        Ok(r) => r,
        Err(_) => {
            reply.diagnostics.push(error("", "internal compiler error".into()));
            return reply;
        }
    };

    for d in &result.diags {
        let timeline = d.owner.and_then(|o| result.timeline_plugs.iter().position(|&p| p == o));
        let (unit_id, line, column) = match timeline {
            Some(i) => maps[i].map(&d.origin, d.line, d.col),
            None => (d.origin.clone(), d.line.max(0) as u32, d.col.max(0) as u32),
        };
        reply.diagnostics.push(Diagnostic {
            unit_id,
            line,
            column,
            severity: if d.warning { Severity::Warning } else { Severity::Error },
            code: d.code,
            message: d.message.clone(),
        });
    }
    if result.aborted && !reply.has_errors() {
        reply.diagnostics.push(error("", "internal compiler error (the reference compiler throws here)".into()));
    }
    let merged = result.merged;
    reply.needs_flex_sdk = result.needs_flex_sdk;
    for u in &result.units {
        for a in &u.assets {
            if reply.embeds.iter().any(|e| e.class_name == a.class_name) {
                continue;
            }
            let kind = match a.tag {
                "bitmap" => EmbedKind::Bitmap,
                "sprite" => EmbedKind::Sprite,
                "movieclip" => EmbedKind::MovieClip,
                "sound" => EmbedKind::Sound,
                "font" => EmbedKind::Font,
                "button" => EmbedKind::Button,
                "text" => EmbedKind::Text,
                "binary" => EmbedKind::BinaryData,
                "swf" => EmbedKind::Swf,
                "xml" => continue, // pure code: nothing to build
                _ => EmbedKind::Other,
            };
            reply.embeds.push(EmbeddedAsset {
                class_name: a.class_name.clone(),
                unit_id: u.key.clone(),
                kind,
                mime_type: a.mime_type.clone(),
                source: a.source.clone(),
                attributes: a.attributes.clone(),
            });
        }
    }
    // Merged: one block per frame group, in the order of the group's first unit.
    let mut group_block: [Option<usize>; 2] = [None, None];
    for u in result.units {
        let g = usize::from(u.loader_frame);
        let index = if merged { group_block[g].unwrap_or(reply.abc_blocks.len()) } else { reply.abc_blocks.len() };
        for (name, base, is_interface) in &u.classes {
            reply.classes.push(DefinedClass {
                qualified_name: name.clone(),
                base_class: base.clone(),
                is_interface: *is_interface,
                abc_block: index,
            });
        }
        for (name, values) in u.metadata {
            reply.metadata.push(MetadataTag { unit_id: u.key.clone(), name, values });
        }
        if merged {
            if index == reply.abc_blocks.len() {
                group_block[g] = Some(index);
                reply.abc_blocks.push(AbcBlock {
                    name: String::new(),
                    unit_id: u.key,
                    class_name: u.classname,
                    from_swc: false,
                    lazy_init: true,
                    bytes: u.abc,
                    catalog_deps: Vec::new(),
                    loader_frame: u.loader_frame,
                });
            }
            continue;
        }
        reply.abc_blocks.push(AbcBlock {
            name: u.classname.replace('.', "/"),
            unit_id: u.key,
            class_name: u.classname,
            from_swc: u.is_swc,
            lazy_init: true,
            bytes: u.abc,
            catalog_deps: u.catalog_deps.into_iter().map(|(n, t)| (n, t.to_owned())).collect(),
            loader_frame: u.loader_frame,
        });
    }
    reply
}
