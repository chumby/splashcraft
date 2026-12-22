//! The publish settings of a document, as publishing uses them.

use crate::*;

/// The document's Publish Settings that matter here.
#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
    /// Publish Settings ▸ SWF ▸ JPEG quality (bitmaps at the document's quality) and
    /// "Enable JPEG deblocking".
    pub jpeg_quality: u8,
    pub jpeg_deblocking: bool,
    pub version: u8,
    pub as_version: u32,
    pub compress: bool,
    pub omit_trace: bool,
    /// Local playback security: access network only.
    pub use_network: bool,
    /// 1-based.
    pub export_frame: u32,
    /// AS2 class paths, relative to the FLA's folder.
    pub package_paths: Vec<String>,
    /// Formats ▸ SWF (.swf) is ticked.
    pub swf_format: bool,
    /// The SWF's file name, relative to the FLA's folder; `None` for the default name (the
    /// document's, with `.swf`).
    pub swf_file: Option<String>,
    /// Formats ▸ SWC is ticked (ActionScript 3.0 only).
    pub swc_format: bool,
    /// The SWC's file name, like `swf_file`.
    pub swc_file: Option<String>,
    /// Audio event and audio stream settings.
    pub audio: Audio,
    /// ActionScript 3.0 settings.
    pub as3: As3Settings,
    /// The target player (`FlashPlayer10.2`, `FlashLite40`, `AdobeAIR2_6`, …).
    pub external_player: String,
    /// Permit debugging.
    pub debugging: bool,
    /// Protect from import.
    pub protect: bool,
    /// The password for Protect and Permit debugging (empty for none).
    pub password: String,
    /// Script time limit, in seconds (legacy 5.5's default 15 writes no ScriptLimits).
    pub script_limit: u16,
    /// Hardware acceleration: 0 none, 1 Level 1 (Direct), 2 Level 2 (GPU).
    pub hardware: u8,
    /// Generate size report.
    pub report: bool,
    /// Include XMP metadata (on by default).
    pub include_xmp: bool,
    /// Include hidden layers (`InvisibleLayer`): when off, hidden layers are left out of every
    /// timeline, as if they weren't there.
    pub include_hidden: bool,
    /// Export device sounds (`DeviceSound`): a sound with a device sound file is published as that
    /// file.
    pub device_sounds: bool,
}

/// Publish Settings ▸ ActionScript 3.0 settings.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct As3Settings {
    /// The document class (empty for none).
    pub document_class: String,
    /// Source paths (`AS3PackagePaths`), relative to the FLA's folder.
    pub source_paths: Vec<String>,
    /// Library path entries (`swc-path`, `$(AppConfig)` unexpanded).
    pub library_paths: Vec<String>,
    /// The same entries with their linkage and RSL URLs.
    pub libraries: Vec<Library>,
    /// Runtime shared library preloading: `wrap` (a preloader SWF wrapping the movie, legacy 5.5's
    /// default) or `loop` (a loop on frame 1 of the movie itself).
    pub rsl_preloader_method: String,
    /// The loading animation the wrapping preloader shows (`$(AppConfig)` unexpanded).
    pub rsl_preloader_swf: String,
    pub strict: bool,
    pub warnings: bool,
    /// Automatically declare stage instances.
    pub auto_declare: bool,
    /// Export classes in frame (1-based).
    pub export_frame: u32,
    /// Config constants (`AS3ConfigConst`): `(NAMESPACE::NAME, value as source text)`. `None` when
    /// the settings have none: legacy 5.5's default (`CONFIG::FLASH_AUTHORING`).
    pub config: Option<Vec<(String, String)>>,
    /// The ECMAScript dialect (`AS3Dialect` `ES`) instead of ActionScript 3.0.
    pub ecmascript: bool,
}

/// How a library path entry is linked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Linkage {
    /// Merged into code: the classes used are compiled into the movie.
    Merge,
    /// Runtime shared library: loaded from its URLs before the movie runs.
    Rsl,
    /// External: compiled against, never linked.
    External,
}

/// A library path entry.
#[derive(Debug, Clone, PartialEq)]
pub struct Library {
    /// `swc-path`, `$(AppConfig)` unexpanded.
    pub path: String,
    pub linkage: Linkage,
    /// RSL URLs in order, each with its policy file URL ("" for none).
    pub rsl_urls: Vec<(String, String)>,
    /// The feature its `<library-version>` names (`tlfText`), if any.
    pub feature: Option<String>,
}

impl Settings {
    pub fn of(doc: &Document) -> Settings {
        let mut s = Settings {
            version: 10,
            as_version: 3,
            compress: true,
            jpeg_quality: 80,
            jpeg_deblocking: false,
            omit_trace: false,
            use_network: false,
            export_frame: 1,
            package_paths: Vec::new(),
            swf_format: true,
            swf_file: None,
            swc_format: false,
            swc_file: None,
            audio: Audio::default(),
            as3: As3Settings {
                source_paths: vec![".".into()],
                strict: true,
                warnings: true,
                auto_declare: true,
                export_frame: 1,
                rsl_preloader_method: "wrap".into(),
                ..Default::default()
            },
            external_player: String::new(),
            debugging: false,
            protect: false,
            password: String::new(),
            script_limit: 15,
            hardware: 0,
            report: false,
            include_xmp: true,
            include_hidden: true,
            device_sounds: false,
        };
        let mut default_name = true;
        let mut default_names = true;
        let mut file_name = String::new();
        let mut swc_default_name = true;
        let mut swc_name = String::new();
        if let Some(x) = &doc.publish_settings {
            // Quality is also a GIF and JPEG setting: the SWF one is the one wanted.
            x.root.walk(&mut |e| {
                if e.name == "PublishFlashProperties" {
                    if let Some(q) = e
                        .child("Quality")
                        .and_then(|q| q.text().trim().parse().ok())
                    {
                        s.jpeg_quality = q;
                    }
                    if let Some(d) = e.child("DeblockingFilter") {
                        s.jpeg_deblocking = d.text().trim() == "1";
                    }
                    let default_linkage = e
                        .child("DefaultLibraryLinkage")
                        .map(|l| l.text().trim().to_owned())
                        .unwrap_or_else(|| "rsl".into());
                    if let Some(m) = e.child("RSLPreloaderMethod") {
                        s.as3.rsl_preloader_method = m.text().trim().to_owned();
                    }
                    if let Some(m) = e.child("RSLPreloaderSWF") {
                        s.as3.rsl_preloader_swf = m.text().trim().to_owned();
                    }
                    if let Some(lp) = e.child("LibraryPath") {
                        for entry in lp.children.iter() {
                            if let ide_xfl::xml::Node::Element(en) = entry
                                && let Some(p) = en.child("swc-path")
                            {
                                let path = slashes(p.text().trim());
                                let linkage = en.child("linkage").map(|l| {
                                    if l.attr("usesDefault") == Some("true") {
                                        default_linkage.clone()
                                    } else {
                                        l.text().trim().to_owned()
                                    }
                                });
                                let linkage = match linkage.as_deref() {
                                    Some("rsl") => Linkage::Rsl,
                                    Some("external") => Linkage::External,
                                    _ => Linkage::Merge,
                                };
                                // Each policy file URL follows its RSL URL.
                                let mut rsl_urls: Vec<(String, String)> = Vec::new();
                                for c in en.elements() {
                                    let v = c.text().trim().to_owned();
                                    match c.name.as_str() {
                                        "rsl-url" => rsl_urls.push((v, String::new())),
                                        "policy-file-url" => {
                                            if let Some(last) = rsl_urls.last_mut() {
                                                last.1 = v;
                                            }
                                        }
                                        _ => {}
                                    }
                                }
                                s.as3.library_paths.push(path.clone());
                                s.as3.libraries.push(Library {
                                    path,
                                    linkage,
                                    rsl_urls,
                                    feature: None,
                                });
                            }
                        }
                    }
                    if let Some(lv) = e.child("LibraryVersions") {
                        for v in lv.children_named("library-version") {
                            let path = v.child("swc-path").map(|p| p.text().trim().to_owned());
                            let feature = v
                                .child("feature")
                                .and_then(|f| f.attr("name"))
                                .map(str::to_owned);
                            for l in s.as3.libraries.iter_mut() {
                                if Some(&l.path) == path.as_ref() {
                                    l.feature = feature.clone();
                                }
                            }
                        }
                    }
                }
            });
            x.root.walk(&mut |e| {
                let t = e.text();
                let t = t.trim();
                match e.name.as_str() {
                    "Version" => {
                        if let Ok(v) = t.parse() {
                            s.version = v;
                        }
                    }
                    "ActionScriptVersion" => {
                        if let Ok(v) = t.parse() {
                            s.as_version = v;
                        }
                    }
                    "flash" => s.swf_format = t != "0",
                    "flashDefaultName" => default_name = t != "0",
                    // Use Default Names: every format's own name is ignored.
                    "defaultNames" => default_names = t != "0",
                    "flashFileName" => file_name = t.to_owned(),
                    "swc" => s.swc_format = t == "1",
                    "swcDefaultName" => swc_default_name = t != "0",
                    "swcFileName" => swc_name = t.to_owned(),
                    "CompressMovie" => s.compress = t == "1",
                    "OmitTraceActions" => s.omit_trace = t == "1",
                    "EventFormat" | "StreamFormat" if t == "-1" => {
                        if e.name == "EventFormat" {
                            s.audio.event_disabled = true;
                        } else {
                            s.audio.stream_disabled = true;
                        }
                    }
                    "EventFormat" | "EventCompress" | "StreamFormat" | "StreamCompress" => {
                        if let Ok(n) = t.parse::<u32>() {
                            match e.name.as_str() {
                                "EventFormat" => s.audio.event.0 = n,
                                "EventCompress" => s.audio.event.1 = n,
                                "StreamFormat" => s.audio.stream.0 = n,
                                _ => s.audio.stream.1 = n,
                            }
                        }
                    }
                    "OverrideSounds" => s.audio.override_sounds = t == "1",
                    "UseNetwork" => s.use_network = t == "1",
                    "IncludeXMP" => s.include_xmp = t != "0",
                    "InvisibleLayer" => s.include_hidden = t != "0",
                    "DeviceSound" => s.device_sounds = t == "1",
                    "PackageExportFrame" => {
                        if let Ok(v) = t.parse::<u32>() {
                            s.export_frame = v.max(1);
                        }
                    }
                    "DocumentClass" => s.as3.document_class = t.to_owned(),
                    "AS3PackagePaths" => {
                        s.as3.source_paths = t
                            .split(';')
                            .map(str::trim)
                            .filter(|p| !p.is_empty())
                            .map(slashes)
                            .collect();
                    }
                    "AS3Strict" => s.as3.strict = t != "0",
                    "AS3Coach" => s.as3.warnings = t != "0",
                    "AS3AutoDeclare" => s.as3.auto_declare = t != "0",
                    "AS3ConfigConst" => s.as3.config = Some(config_constants(t)),
                    "AS3Dialect" => s.as3.ecmascript = t == "ES",
                    "AS3ExportFrame" => {
                        if let Ok(v) = t.parse::<u32>() {
                            s.as3.export_frame = v.max(1);
                        }
                    }
                    "ExternalPlayer" => s.external_player = t.to_owned(),
                    "DebuggingPermitted" => s.debugging = t == "1",
                    "Protect" => s.protect = t == "1",
                    "DebuggingPassword" => s.password = t.to_owned(),
                    "ScriptStuckDelay" => {
                        if let Ok(v) = t.parse() {
                            s.script_limit = v;
                        }
                    }
                    "HardwareAcceleration" => s.hardware = t.parse().unwrap_or(0),
                    "Report" => s.report = t == "1",
                    "PackagePaths" => {
                        s.package_paths = t
                            .split(';')
                            .map(str::trim)
                            .filter(|p| !p.is_empty())
                            .map(slashes)
                            .collect();
                    }
                    _ => {}
                }
            });
        }
        // -1 with an MP3 bit rate is Fast quality, stereo; only with 0 is it Disable.
        let a = &mut s.audio;
        if a.event_disabled && (6..=17).contains(&a.event.1) {
            (a.event_disabled, a.event.0) = (false, 1);
        }
        if a.stream_disabled && (6..=17).contains(&a.stream.1) {
            (a.stream_disabled, a.stream.0) = (false, 1);
        }
        if !default_names && !default_name && !file_name.is_empty() {
            s.swf_file = Some(file_name);
        }
        if !default_names && !swc_default_name && !swc_name.is_empty() {
            s.swc_file = Some(swc_name);
        }
        s
    }

    /// Where File ▸ Publish writes the SWF of the document saved at `fla` (`None` when the
    /// SWF format is off).
    pub fn swf_path(&self, fla: &std::path::Path) -> Option<PathBuf> {
        self.swf_format
            .then(|| Self::output_path(fla, self.swf_file.as_deref(), "swf"))
    }

    /// Where File ▸ Publish writes the SWC (`None` when the SWC format is off or the
    /// document isn't ActionScript 3.0).
    pub fn swc_path(&self, fla: &std::path::Path) -> Option<PathBuf> {
        (self.swc_format && self.as_version >= 3)
            .then(|| Self::output_path(fla, self.swc_file.as_deref(), "swc"))
    }

    pub(crate) fn output_path(fla: &std::path::Path, name: Option<&str>, ext: &str) -> PathBuf {
        let dir = fla.parent().unwrap_or(std::path::Path::new(""));
        match name {
            // Legacy 5.5 keeps Windows separators in the name.
            Some(name) => dir.join(name.replace('\\', "/")),
            None => {
                let stem = fla.file_stem().unwrap_or_default().to_string_lossy();
                dir.join(format!("{stem}.{ext}"))
            }
        }
    }
}

/// The library's symbols in the order the document lists them.
/// The layout rules scripts compile with: legacy 8's for documents last saved as FLA v8 or FLA v9
/// (binary FLAs, whose converter names the version in `creatorInfo`), else legacy 5.5's.
pub(crate) fn flavor(doc: &Document) -> as2c::Flavor {
    let creator = doc.dom.creator_info.as_deref().unwrap_or("");
    // Both the converter's current names and the older ones it wrote into saved documents.
    if [
        "from a FLA v8",
        "from a FLA v9",
        "from a Flash 8 ",
        "from a CS3 ",
    ]
    .iter()
    .any(|v| creator.contains(v))
    {
        as2c::Flavor::Legacy8
    } else {
        as2c::Flavor::Legacy55
    }
}

/// Whether an imported JPEG is published as it is: a baseline one with three components.
/// Legacy 5.5 compresses progressive and grey ones again (`v`).
pub(crate) fn keeps_jpeg(bytes: &[u8]) -> bool {
    let mut i = 2;
    while let Some(&[0xFF, m, hi, lo]) = bytes.get(i..i + 4) {
        match m {
            0xFF => i += 1,
            0xD0..=0xD9 | 0x01 => i += 2,
            0xC0 | 0xC1 => return bytes.get(i + 9) == Some(&3),
            0xC2..=0xCF if !matches!(m, 0xC4 | 0xC8 | 0xCC) => return false,
            _ => i += 2 + usize::from(u16::from_be_bytes([hi, lo])),
        }
    }
    // No frame header to tell by.
    true
}

/// `AS3ConfigConst`'s text (`CONFIG::FLASH_AUTHORING="true";CONFIG::DEBUG="false";`) as
/// `(NAMESPACE::NAME, value)` pairs, the value as AS3 source text without the quotes.
pub fn config_constants(text: &str) -> Vec<(String, String)> {
    text.split(';')
        .filter_map(|c| {
            let (n, v) = c.split_once('=')?;
            let v = v.trim();
            let v = v
                .strip_prefix('"')
                .and_then(|v| v.strip_suffix('"'))
                .unwrap_or(v);
            let n = n.trim();
            (!n.is_empty()).then(|| (n.to_owned(), v.to_owned()))
        })
        .collect()
}

/// A path as documents from Windows write it (`..\\classes`), with `/`.
fn slashes(p: &str) -> String {
    p.replace('\\', "/")
}
