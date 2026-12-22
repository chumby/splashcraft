//! The Project panel's files (Window ▸ Project), as legacy 5.5's panel keeps them, so a project
//! made by either opens in the other:
//!
//! - The panel's state, `Project/Project Preferences.xml` in the settings folder
//!   ([`PanelPrefs`]): the list of projects (id, name, root folder), the current one, the
//!   class templates, the file filters and the tree options.
//! - A project's own settings, `.settings/com.adobe.flexbuilder.flashbridge.prefs` in its root
//!   folder ([`Settings`]), a Java properties file: the default document, the publish list,
//!   recent files, extra source folders, the class templates and the ActionScript version.
//! - `.project` and `.actionScriptProperties`, written on creation for the vendor's code
//!   editor (which can open the same folder); SplashCraft doesn't read them.
//!
//! Classes are made from templates with `%PACKAGE_NAME%`-style placeholders ([`class_source`]),
//! the user's own (`ActionScript 3.0/Templates/` in the settings folder) or the built-in ones.
#![cfg_attr(target_arch = "wasm32", allow(dead_code))]

use std::path::{Path, PathBuf};

use ide_xfl::xml::{self, Element};

/// The project settings file, relative to the root folder.
pub const SETTINGS_FILE: &str = ".settings/com.adobe.flexbuilder.flashbridge.prefs";

/// The shared-assets document a new project gets beside its default document.
pub const SHARED_ASSETS: &str = "AuthortimeSharedAssets.fla";

/// `${FLASHPRO_USERCONFIG}`: the settings folder, in template paths.
pub const USER_CONFIG: &str = "${FLASHPRO_USERCONFIG}";

/// The class templates, relative to the settings folder: standard and symbol (bound) class, for
/// ActionScript 3.0 and 2.0.
pub const AS3_CLASS: &str = "ActionScript 3.0/Templates/standardClass_as3.as";
pub const AS3_BOUND: &str = "ActionScript 3.0/Templates/boundClass_as3.as";
pub const AS2_CLASS: &str = "ActionScript 3.0/Templates/standardClass_as2.as";
pub const AS2_BOUND: &str = "ActionScript 3.0/Templates/boundClass_as2.as";

/// The built-in templates, used when the settings folder has none (same placeholders as legacy
/// 5.5's).
const BUILT_IN_TEMPLATES: [(&str, &str); 4] = [
    (
        AS3_CLASS,
        "package %PACKAGE_NAME% {\n\t\n\tpublic class %CLASS_NAME% {\n\n\t\tpublic function \
         %CLASS_NAME%() {\n\t\t\t// constructor code\n\t\t}\n\n\t}\n\t\n}\n",
    ),
    (
        AS3_BOUND,
        "package %PACKAGE_NAME% {\n\t\n\timport %BASE_CLASS_PATH%;\n\t%AUTO_IMPORTS%\n\t\n\t\
         public class %CLASS_NAME% extends %BASE_CLASS_NAME% {\n\t\t%AUTO_ELEMENTS%\n\t\t\n\t\t\
         public function %CLASS_NAME%() {\n\t\t\t// constructor code\n\t\t}\n\t}\n\t\n}\n",
    ),
    (
        AS2_CLASS,
        "class %PACKAGE_NAME%.%CLASS_NAME% {\n\t\n\t// Constants:\n\tpublic static var CLASS_REF \
         = %PACKAGE_NAME%.%CLASS_NAME%;\n\t\n\tpublic function %CLASS_NAME%() {\n\t\t// \
         constructor code\n\t}\n\n}\n",
    ),
    (
        AS2_BOUND,
        "%AUTO_IMPORTS%\n\nclass %PACKAGE_NAME%.%CLASS_NAME% extends MovieClip {\n\t\n\t// \
         Constants:\t\n\tpublic static var CLASS_REF = %PACKAGE_NAME%.%CLASS_NAME%;\n\tpublic \
         static var LINKAGE_ID:String = \"%LINKAGE_ID%\";\n\n\t// UI Elements:\n\t\
         %AUTO_ELEMENTS%\n\n\t// Initialization:\n\tprivate function %CLASS_NAME%() {\n\t\t// \
         constructor code\n\t}\n\t\n\tprivate function onLoad():Void { \n\t}\n\n}\n",
    ),
];

/// The file types the tree shows by default (legacy 5.5's `defaultFilters`).
pub const DEFAULT_FILTERS: [&str; 13] = [
    "as", "asc", "fla", "flv", "f4v", "html", "jsfl", "mxml", "swc", "swf", "txt", "xfl", "xml",
];

/// Names the tree hides by default (`hideFilters`: names beginning with these).
pub const HIDE_FILTERS: [&str; 2] = [".settings", ".svn"];

/// A project in the panel's list.
#[derive(Debug, Clone, PartialEq)]
pub struct ProjectRef {
    /// Its id: milliseconds since 1970 when it was made (also `flashProID` in its settings).
    pub id: String,
    pub name: String,
    pub root: PathBuf,
}

/// `Project Preferences.xml`: the panel's own state.
#[derive(Debug, Clone, PartialEq)]
pub struct PanelPrefs {
    /// Template paths (file URIs or `${FLASHPRO_USERCONFIG}/…`; empty: the default).
    pub as3_bound: String,
    pub as3_class: String,
    pub as3_classpath: String,
    pub as2_bound: String,
    pub as2_class: String,
    pub as2_classpath: String,
    pub show_classes_folder: bool,
    pub show_hidden_files: bool,
    pub show_recent_files: bool,
    pub recent_file_limit: usize,
    pub hide_filters: Vec<String>,
    pub default_filters: Vec<String>,
    pub projects: Vec<ProjectRef>,
    /// The current project's id (`"0"`: none; kept after its project is removed, as legacy 5.5
    /// does).
    pub current: String,
}

impl Default for PanelPrefs {
    fn default() -> Self {
        Self {
            as3_bound: String::new(),
            as3_class: String::new(),
            as3_classpath: String::new(),
            as2_bound: String::new(),
            as2_class: String::new(),
            as2_classpath: String::new(),
            show_classes_folder: true,
            show_hidden_files: true,
            show_recent_files: true,
            recent_file_limit: 15,
            hide_filters: HIDE_FILTERS.iter().map(|s| (*s).to_owned()).collect(),
            default_filters: DEFAULT_FILTERS.iter().map(|s| (*s).to_owned()).collect(),
            projects: Vec::new(),
            current: "0".into(),
        }
    }
}

impl PanelPrefs {
    /// Reads the file's text (missing values keep their defaults).
    pub fn parse(bytes: &[u8]) -> Result<Self, String> {
        let root = xml::parse(bytes)?;
        let mut p = Self::default();
        let s = |n: &str| root.attr(n).map(str::to_owned);
        let b = |n: &str, d: bool| root.attr(n).map_or(d, |v| v == "true");
        p.as3_bound = s("as3boundTemplate").unwrap_or_default();
        p.as3_class = s("as3classTemplate").unwrap_or_default();
        p.as3_classpath = s("as3defaultClasspath").unwrap_or_default();
        p.as2_bound = s("as2boundTemplate").unwrap_or_default();
        p.as2_class = s("as2classTemplate").unwrap_or_default();
        p.as2_classpath = s("as2defaultClasspath").unwrap_or_default();
        p.show_classes_folder = b("showClassesFolder", true);
        p.show_hidden_files = b("showHiddenFiles", true);
        p.show_recent_files = b("showRecentFiles", true);
        p.recent_file_limit = root
            .attr("recentFileLimit")
            .and_then(|v| v.parse().ok())
            .unwrap_or(15);
        let list = |e: Option<&Element>| -> Option<Vec<String>> {
            e.map(|e| {
                e.children_named("s")
                    .map(|s| s.text().trim().to_owned())
                    .collect()
            })
        };
        if let Some(v) = list(root.child("hideFilters")) {
            p.hide_filters = v;
        }
        if let Some(v) = list(root.child("defaultFilters")) {
            p.default_filters = v;
        }
        if let Some(ps) = root.child("projects") {
            p.current = ps.attr("currentProject").unwrap_or("0").to_owned();
            p.projects = ps
                .children_named("project")
                .filter_map(|e| {
                    Some(ProjectRef {
                        id: e.attr("id")?.to_owned(),
                        name: e.attr("name").unwrap_or_default().to_owned(),
                        root: uri_to_path(e.attr("rootURI")?),
                    })
                })
                .collect();
        }
        Ok(p)
    }

    /// The file as legacy 5.5 writes it (two-space indent, no declaration).
    pub fn to_xml(&self) -> String {
        let mut o = String::new();
        o.push_str(&format!(
            "<panelProperties as3boundTemplate=\"{}\" as3classTemplate=\"{}\" \
             as3defaultClasspath=\"{}\" as2boundTemplate=\"{}\" as2classTemplate=\"{}\" \
             as2defaultClasspath=\"{}\" showClassesFolder=\"{}\" showHiddenFiles=\"{}\" \
             showRecentFiles=\"{}\" recentFileLimit=\"{}\">\n",
            esc(&self.as3_bound),
            esc(&self.as3_class),
            esc(&self.as3_classpath),
            esc(&self.as2_bound),
            esc(&self.as2_class),
            esc(&self.as2_classpath),
            self.show_classes_folder,
            self.show_hidden_files,
            self.show_recent_files,
            self.recent_file_limit
        ));
        for (tag, list) in [
            ("hideFilters", &self.hide_filters),
            ("defaultFilters", &self.default_filters),
        ] {
            o.push_str(&format!("  <{tag} editable=\"true\">\n"));
            for s in list {
                o.push_str(&format!("    <s>{}</s>\n", esc(s)));
            }
            o.push_str(&format!("  </{tag}>\n"));
        }
        o.push_str("  <locations editable=\"false\"/>\n");
        if self.projects.is_empty() {
            o.push_str(&format!(
                "  <projects currentProject=\"{}\"/>\n",
                esc(&self.current)
            ));
        } else {
            o.push_str(&format!(
                "  <projects currentProject=\"{}\">\n",
                esc(&self.current)
            ));
            for p in &self.projects {
                o.push_str(&format!(
                    "    <project id=\"{}\" name=\"{}\" rootURI=\"{}\"/>\n",
                    esc(&p.id),
                    esc(&p.name),
                    esc(&path_to_uri(&p.root, true))
                ));
            }
            o.push_str("  </projects>\n");
        }
        o.push_str("</panelProperties>\n");
        o
    }

    /// The current project, if it is in the list.
    pub fn current(&self) -> Option<&ProjectRef> {
        self.projects.iter().find(|p| p.id == self.current)
    }

    /// The project whose root is `root`, if listed.
    pub fn find_root(&self, root: &Path) -> Option<&ProjectRef> {
        self.projects.iter().find(|p| same_path(&p.root, root))
    }

    /// Whether the tree shows a file named `name` (by type and the hide filters).
    pub fn shows_file(&self, name: &str) -> bool {
        if self.hides(name) {
            return false;
        }
        let ext = name
            .rsplit_once('.')
            .map(|(_, e)| e.to_ascii_lowercase())
            .unwrap_or_default();
        self.default_filters
            .iter()
            .any(|f| f.eq_ignore_ascii_case(&ext))
    }

    /// Whether the hide filters or Show Hidden Files hide `name` (file or folder).
    pub fn hides(&self, name: &str) -> bool {
        if !self.show_hidden_files && name.starts_with('.') {
            return true;
        }
        self.hide_filters
            .iter()
            .any(|f| !f.is_empty() && name.starts_with(f.as_str()))
    }
}

/// The path of `Project Preferences.xml` in the settings folder.
pub fn prefs_path() -> Option<PathBuf> {
    crate::extlib::settings_dir("Project").map(|d| d.join("Project Preferences.xml"))
}

/// The panel's state from the settings folder (defaults when it has none).
pub fn load_prefs() -> PanelPrefs {
    prefs_path()
        .and_then(|p| std::fs::read(p).ok())
        .and_then(|b| PanelPrefs::parse(&b).ok())
        .unwrap_or_default()
}

/// Writes the panel's state to the settings folder.
pub fn save_prefs(p: &PanelPrefs) -> Result<(), String> {
    let path = prefs_path().ok_or("no settings folder")?;
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    crate::write_file(&path, p.to_xml()).map_err(|e| format!("{}: {e}", path.display()))
}

/// A project's settings file: its keys (without the `flashProFiles/` prefix) in file order.
#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
    pub entries: Vec<(String, String)>,
}

const PREFIX: &str = "flashProFiles/";

/// The order legacy 5.5 writes the keys in.
const KEYS: [&str; 9] = [
    "defaultIndex",
    "defaultPath",
    "paths",
    "flashProID",
    "asVersion",
    "boundTemplate",
    "classTemplate",
    "recentFiles",
    "locations",
];

/// Project Properties ▸ Paths' Flex SDK and External Library, which legacy 5.5 keeps only while its
/// panel is open: kept in the settings under these keys.
pub const FLEX_SDK_KEY: &str = "flexSDK";
pub const EXTERNAL_LIBRARY_KEY: &str = "externalLibraryPaths";

/// The separator of the file's lists (publish list, recent files, locations).
const LIST_SEP: char = ';';

impl Settings {
    /// New settings for project `id` (ActionScript 3.0 unless `as2`).
    pub fn new(id: &str, as2: bool) -> Self {
        let mut s = Self {
            entries: KEYS
                .iter()
                .map(|k| ((*k).to_owned(), String::new()))
                .collect(),
        };
        s.set("defaultIndex", "0");
        s.set("flashProID", id);
        s.set_as2(as2);
        s
    }

    /// Reads a Java properties file (`key=value` lines; `#` comments and other keys skipped).
    pub fn parse(text: &str) -> Self {
        let mut entries = Vec::new();
        for line in text.lines() {
            let line = line.trim_start();
            if line.starts_with('#') || line.starts_with('!') {
                continue;
            }
            let Some((k, v)) = line.split_once('=') else {
                continue;
            };
            if let Some(k) = k.trim().strip_prefix(PREFIX) {
                entries.push((k.to_owned(), unescape_prop(v)));
            }
        }
        Self { entries }
    }

    /// The file's text.
    pub fn to_text(&self) -> String {
        let mut o = String::from("eclipse.preferences.version=1\n");
        for (k, v) in &self.entries {
            o.push_str(&format!("{PREFIX}{k}={}\n", escape_prop(v)));
        }
        o
    }

    pub fn get(&self, key: &str) -> &str {
        self.entries
            .iter()
            .find(|(k, _)| k == key)
            .map_or("", |(_, v)| v.as_str())
    }

    pub fn set(&mut self, key: &str, value: &str) {
        match self.entries.iter_mut().find(|(k, _)| k == key) {
            Some((_, v)) => *v = value.to_owned(),
            None => self.entries.push((key.to_owned(), value.to_owned())),
        }
    }

    /// Sets `key`, or leaves it out of the file when `value` is empty (keys legacy 5.5 doesn't
    /// write itself).
    pub fn set_extra(&mut self, key: &str, value: &str) {
        if value.is_empty() {
            self.entries.retain(|(k, _)| k != key);
        } else {
            self.set(key, value);
        }
    }

    fn list(&self, key: &str) -> Vec<String> {
        self.get(key)
            .split(LIST_SEP)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .collect()
    }

    fn set_list(&mut self, key: &str, v: &[String]) {
        self.set(key, &v.join(&LIST_SEP.to_string()));
    }

    /// The default document, relative to the root (`None`: not set).
    pub fn default_doc(&self) -> Option<&str> {
        Some(self.get("defaultPath")).filter(|s| !s.is_empty())
    }

    pub fn set_default_doc(&mut self, rel: Option<&str>) {
        self.set("defaultPath", rel.unwrap_or_default());
    }

    /// The publish list (relative paths).
    pub fn publish_list(&self) -> Vec<String> {
        self.list("paths")
    }

    pub fn set_publish_list(&mut self, v: &[String]) {
        self.set_list("paths", v);
    }

    /// Recent files (relative paths, newest first).
    pub fn recent_files(&self) -> Vec<String> {
        self.list("recentFiles")
    }

    pub fn set_recent_files(&mut self, v: &[String]) {
        self.set_list("recentFiles", v);
    }

    /// Extra source folders outside the root (absolute paths).
    pub fn locations(&self) -> Vec<String> {
        self.list("locations")
    }

    pub fn set_locations(&mut self, v: &[String]) {
        self.set_list("locations", v);
    }

    /// `asVersion`: 0 is ActionScript 3.0, 1 is 2.0.
    pub fn as2(&self) -> bool {
        self.get("asVersion") == "1"
    }

    /// Sets the version and the class templates that go with it.
    pub fn set_as2(&mut self, as2: bool) {
        self.set("asVersion", if as2 { "1" } else { "0" });
        let (bound, class) = if as2 {
            (AS2_BOUND, AS2_CLASS)
        } else {
            (AS3_BOUND, AS3_CLASS)
        };
        self.set("boundTemplate", &format!("{USER_CONFIG}/{bound}"));
        self.set("classTemplate", &format!("{USER_CONFIG}/{class}"));
    }

    /// Adds `rel` at the front of the recent files, at most `limit` kept.
    pub fn touch_recent(&mut self, rel: &str, limit: usize) {
        let mut v = self.recent_files();
        v.retain(|r| r != rel);
        v.insert(0, rel.to_owned());
        v.truncate(limit.max(1));
        self.set_recent_files(&v);
    }
}

/// A project's settings from its root folder (`None`: not a project folder).
pub fn load_settings(root: &Path) -> Option<Settings> {
    std::fs::read_to_string(root.join(SETTINGS_FILE))
        .ok()
        .map(|t| Settings::parse(&t))
}

pub fn save_settings(root: &Path, s: &Settings) -> Result<(), String> {
    let path = root.join(SETTINGS_FILE);
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    // Lines that aren't the panel's stay.
    let others: String = std::fs::read_to_string(&path)
        .unwrap_or_default()
        .lines()
        .filter(|l| {
            let l = l.trim_start();
            !l.is_empty() && !l.starts_with(PREFIX) && !l.starts_with("eclipse.preferences.version")
        })
        .map(|l| format!("{l}\n"))
        .collect();
    let text = s.to_text() + &others;
    crate::write_file(&path, text).map_err(|e| format!("{}: {e}", path.display()))
}

/// Whether `root` holds a project (its settings file or the vendor editor's `.project`).
pub fn is_project_folder(root: &Path) -> bool {
    root.join(SETTINGS_FILE).is_file() || root.join(".project").is_file()
}

/// A new project id: milliseconds since 1970, as legacy 5.5 makes them.
pub fn new_id() -> String {
    web_time::SystemTime::now()
        .duration_since(web_time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis())
        .to_string()
}

/// `.project` for project `name`.
pub fn dot_project(name: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<projectDescription>\n  <name>{}</name>\n  \
         <comment/>\n  <projects/>\n  <buildSpec>\n    <buildCommand>\n      \
         <name>com.adobe.flexbuilder.flashbridge.flashprobuilder</name>\n      <arguments/>\n    \
         </buildCommand>\n  </buildSpec>\n  <natures>\n    \
         <nature>com.adobe.flexbuilder.flashbridge.flashpronature</nature>\n    \
         <nature>com.adobe.flexbuilder.project.actionscriptnature</nature>\n  </natures>\n  \
         <linkedResources/>\n</projectDescription>",
        esc(name)
    )
}

/// `.actionScriptProperties` for project `id`.
pub fn dot_action_script_properties(id: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<actionScriptProperties \
         mainApplicationPath=\"temp.as\" projectUUID=\"{}\" version=\"6\">\n  <compiler \
         additionalCompilerArguments=\"-locale en_US\" autoRSLOrdering=\"true\" \
         copyDependentFiles=\"true\" fteInMXComponents=\"false\" generateAccessible=\"false\" \
         htmlExpressInstall=\"true\" htmlGenerate=\"true\" htmlHistoryManagement=\"true\" \
         htmlPlayerVersionCheck=\"true\" includeNetmonSwc=\"false\" \
         outputFolderPath=\"bin-debug\" sourceFolderPath=\"\" strict=\"true\" \
         targetPlayerVersion=\"10.0.45\" useApolloConfig=\"false\" useDebugRSLSwfs=\"true\" \
         verifyDigests=\"true\" warn=\"true\">\n    <compilerSourcePath/>\n    <libraryPath \
         defaultLinkType=\"0\"/>\n    <sourceAttachmentPath/>\n  </compiler>\n  <applications>\n    \
         <application path=\"temp.as\"/>\n  </applications>\n  <modules/>\n  \
         <buildCSSFiles/>\n</actionScriptProperties>",
        esc(id)
    )
}

/// Writes a new project's files into `root` (made if missing; files already there kept): `.project`,
/// `.actionScriptProperties` and the settings, with `default_doc` (relative) as the default
/// document and only entry of the publish list. Its documents are made by the caller.
pub fn write_project_files(
    root: &Path,
    name: &str,
    id: &str,
    as2: bool,
    default_doc: Option<&str>,
) -> Result<Settings, String> {
    std::fs::create_dir_all(root).map_err(|e| format!("{}: {e}", root.display()))?;
    // Another editor's files already there stay as they are.
    let w = |n: &str, t: String| {
        let p = root.join(n);
        if p.exists() {
            return Ok(());
        }
        crate::write_file(&p, t).map_err(|e| format!("{}: {e}", p.display()))
    };
    w(".project", dot_project(name))?;
    w(".actionScriptProperties", dot_action_script_properties(id))?;
    let mut s = Settings::new(id, as2);
    if let Some(d) = default_doc {
        s.set_default_doc(Some(d));
        s.set_publish_list(&[d.to_owned()]);
        s.set_recent_files(&[d.to_owned()]);
    }
    save_settings(root, &s)?;
    Ok(s)
}

/// An entry of a folder in the tree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub path: PathBuf,
    pub is_dir: bool,
}

/// The entries of `dir` the tree shows: folders, then files, each by name (case-insensitive),
/// filtered by `prefs`; `skip` (the classes folder, shown on its own) left out.
pub fn list_dir(dir: &Path, prefs: &PanelPrefs, skip: Option<&Path>) -> Vec<Entry> {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out: Vec<Entry> = rd
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let path = e.path();
            let ext = name
                .rsplit_once('.')
                .map(|(_, x)| x.to_ascii_lowercase())
                .unwrap_or_default();
            // Application bundles are files, as in legacy 5.5.
            let is_dir = path.is_dir() && !matches!(ext.as_str(), "exe" | "app" | "pkg");
            if is_dir {
                if prefs.hides(&name) || skip.is_some_and(|s| same_path(s, &path)) {
                    return None;
                }
            } else if !prefs.shows_file(&name) {
                return None;
            }
            Some(Entry { name, path, is_dir })
        })
        .collect();
    out.sort_by(|a, b| {
        b.is_dir
            .cmp(&a.is_dir)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    out
}

/// What Create Class makes.
#[derive(Debug, Clone, PartialEq)]
pub struct NewClass {
    /// The qualified name as typed (`com.example.Ball`); its last part is capitalized.
    pub qualified: String,
    pub as2: bool,
    /// Bound to a library symbol (the symbol-class template).
    pub bound: bool,
    /// The bound symbol's base class (`None`: `flash.display.MovieClip`).
    pub base_class: Option<String>,
    /// Use the qualified class name as the AS2 linkage identifier.
    pub full_linkage: bool,
    /// Declare stage instances.
    pub fill_ui: bool,
    /// `(instance name, its class)` of the symbol's named instances, in timeline order.
    pub instances: Vec<(String, String)>,
}

impl NewClass {
    /// `(package, class name)`: the class name with its first letter capitalized.
    pub fn parts(&self) -> (String, String) {
        let q = self.qualified.trim();
        let (pkg, name) = q.rsplit_once('.').unwrap_or(("", q));
        let mut c = name.chars();
        let name = c
            .next()
            .map(|f| f.to_uppercase().collect::<String>() + c.as_str())
            .unwrap_or_default();
        (pkg.to_owned(), name)
    }

    /// The linkage identifier (AS2) / class: qualified or just the name.
    pub fn linkage_id(&self) -> String {
        let (pkg, name) = self.parts();
        if self.full_linkage && !pkg.is_empty() {
            format!("{pkg}.{name}")
        } else {
            name
        }
    }

    /// The class's qualified name.
    pub fn class_name(&self) -> String {
        let (pkg, name) = self.parts();
        if pkg.is_empty() {
            name
        } else {
            format!("{pkg}.{name}")
        }
    }

    /// The `.as` file, relative to the classes folder.
    pub fn rel_file(&self) -> PathBuf {
        let (pkg, name) = self.parts();
        let mut p = PathBuf::new();
        for part in pkg.split('.').filter(|s| !s.is_empty()) {
            p.push(part);
        }
        p.push(format!("{name}.as"));
        p
    }
}

/// Whether `s` is a valid (possibly qualified) class name.
pub fn valid_class_name(s: &str) -> bool {
    let s = s.trim();
    !s.is_empty()
        && s.split('.').all(|p| {
            let mut c = p.chars();
            c.next()
                .is_some_and(|f| f.is_alphabetic() || f == '_' || f == '$')
                && c.all(|ch| ch.is_alphanumeric() || ch == '_' || ch == '$')
        })
}

/// The built-in template for `rel` (one of the template paths).
pub fn built_in_template(rel: &str) -> Option<&'static str> {
    BUILT_IN_TEMPLATES
        .iter()
        .find(|(r, _)| *r == rel)
        .map(|(_, t)| *t)
}

/// The template text for a class: the project's template path if it can be read
/// (`${FLASHPRO_USERCONFIG}` is the settings folder; `file:` URIs allowed), else the
/// settings folder's file, else the built-in one.
pub fn template_text(path: &str, rel: &str, config: Option<&Path>) -> String {
    let resolved = if let Some(rest) = path.strip_prefix(USER_CONFIG) {
        config.map(|c| c.join(rest.trim_start_matches('/')))
    } else if path.is_empty() {
        None
    } else {
        Some(uri_to_path(path))
    };
    resolved
        .or_else(|| config.map(|c| c.join(rel)))
        .and_then(|p| std::fs::read_to_string(p).ok())
        .or_else(|| config.and_then(|c| std::fs::read_to_string(c.join(rel)).ok()))
        .unwrap_or_else(|| built_in_template(rel).unwrap_or_default().to_owned())
}

/// The class source from `template`, as legacy 5.5's Create Class writes it: placeholders filled,
/// leading whitespace (and a byte order mark) dropped, and for a bound class the `%AUTO_IMPORTS%` /
/// `%AUTO_ELEMENTS%` markers replaced the way legacy 5.5's UI auto-fill does (with its `\r\n` line
/// breaks).
pub fn class_source(template: &str, c: &NewClass) -> String {
    let (pkg, name) = c.parts();
    let mut s = if c.as2 {
        let with_dot = if pkg.is_empty() {
            "%PACKAGE_NAME%."
        } else {
            "%PACKAGE_NAME%"
        };
        template.replace(with_dot, &pkg)
    } else {
        template.replace("%PACKAGE_NAME%", &pkg)
    };
    s = s.replace("%CLASS_NAME%", &name);
    if c.bound {
        s = s.replace("%LINKAGE_ID%", &c.linkage_id());
        if !c.as2 {
            let path = c
                .base_class
                .clone()
                .filter(|b| !b.is_empty())
                .unwrap_or_else(|| "flash.display.MovieClip".into());
            let short = path.rsplit('.').next().unwrap_or(&path).to_owned();
            s = s.replace("%BASE_CLASS_PATH%", &path);
            s = s.replace("%BASE_CLASS_NAME%", &short);
        }
    }
    let s = s.trim_start_matches(|ch: char| ch.is_whitespace() || ch == '\u{feff}');
    if c.bound {
        auto_fill(s, c)
    } else {
        s.to_owned()
    }
}

/// Legacy 5.5's UI auto-fill on a new symbol class (`Project/UIAutoFill.jsfl`).
fn auto_fill(src: &str, c: &NewClass) -> String {
    const IMPORT_TAG: &str = "%AUTO_IMPORTS%";
    const ELEMENT_TAG: &str = "%AUTO_ELEMENTS%";
    const BR: &str = "\r\n";
    if !src.contains(ELEMENT_TAG) {
        return src.to_owned();
    }
    let has_imports = src.contains(IMPORT_TAG);
    let margin = |tag: &str| -> String {
        let Some(at) = src.find(tag) else {
            return String::new();
        };
        src[..at]
            .chars()
            .rev()
            .take_while(|ch| *ch == ' ' || *ch == '\t')
            .collect()
    };
    let (import_margin, element_margin) = (margin(IMPORT_TAG), margin(ELEMENT_TAG));
    let mut imports: Vec<String> = Vec::new();
    let mut vars: Vec<String> = c
        .instances
        .iter()
        .map(|(inst, class)| {
            if c.as2 {
                let ty = class.rsplit('.').next().unwrap_or(class);
                format!("private var {inst}:{ty};")
            } else {
                let mut ty = class.rsplit('.').next().unwrap_or(class).to_owned();
                if !class.is_empty() && has_imports {
                    let imp = format!("import {class};");
                    if class != "flash.display.MovieClip" && !imports.contains(&imp) {
                        imports.push(imp);
                    }
                    ty = class.rsplit('.').next().unwrap_or(class).to_owned();
                }
                format!("public var {inst}:{ty};")
            }
        })
        .collect();
    vars.sort_by_key(|v| v.to_lowercase());
    for v in imports.iter_mut().skip(1) {
        *v = format!("{import_margin}{v}");
    }
    for v in vars.iter_mut().skip(1) {
        *v = format!("{element_margin}{v}");
    }
    // Legacy 5.5 swaps the import marker for a header, a line break and a footer (two more line
    // breaks for AS2), then: with no instances it drops header and footer, keeping the line breaks;
    // otherwise it replaces header to footer by the imports (or nothing).
    let tail = if c.as2 { "\r\n\r\n" } else { "" };
    let import_text = if vars.is_empty() {
        format!("{BR}{tail}")
    } else if imports.is_empty() || !c.fill_ui {
        tail.to_owned()
    } else {
        format!("{}{tail}", imports.join(BR))
    };
    let elements = if vars.is_empty() || !c.fill_ui {
        BR.to_owned()
    } else {
        vars.join(BR)
    };
    src.replace(IMPORT_TAG, &import_text)
        .replace(ELEMENT_TAG, &elements)
}

/// The folder classes are saved in: the project's own setting (relative to the root), else
/// the root.
pub fn classes_folder(root: &Path, classpath: &str) -> PathBuf {
    // (A project from Windows has `\`.)
    let c = classpath.trim().replace('\\', "/");
    if c.is_empty() || c == "." {
        root.to_path_buf()
    } else if Path::new(&c).is_absolute() {
        PathBuf::from(c)
    } else {
        root.join(c)
    }
}

/// `path` relative to `root` with `/` separators (`None`: outside it).
pub fn rel_path(root: &Path, path: &Path) -> Option<String> {
    let r = path.strip_prefix(root).ok()?;
    Some(
        r.components()
            .map(|c| c.as_os_str().to_string_lossy())
            .collect::<Vec<_>>()
            .join("/"),
    )
}

/// `path` as a project's lists keep it: relative to the root, or whole for a file outside it
/// (in one of the project's Locations), which `root.join` gives back as it is.
pub fn stored_path(root: &Path, path: &Path) -> String {
    rel_path(root, path).unwrap_or_else(|| path.to_string_lossy().into_owned())
}

/// Rename Project: the name in the root's `.project`, if it has one, which may be another
/// editor's: the rest of it is left as it is.
pub fn rename_dot_project(root: &Path, name: &str) -> Result<(), String> {
    let path = root.join(".project");
    if !path.is_file() {
        return Ok(());
    }
    let err = |e: std::io::Error| format!("{}: {e}", path.display());
    let text = std::fs::read_to_string(&path).map_err(err)?;
    let Some(new) = with_project_name(&text, name) else {
        return Ok(());
    };
    if new == text {
        return Ok(());
    }
    crate::write_file(&path, new).map_err(err)
}

/// A `.project`'s text with the project's own `<name>` (the one directly in
/// `<projectDescription>`, not a build command's) changed.
fn with_project_name(text: &str, name: &str) -> Option<String> {
    // Only a file whose project name can be told is changed.
    let was = xml::parse(text.as_bytes()).ok()?.child("name")?.text();
    let start = text.find("<projectDescription")?;
    let mut depth = 0i32;
    let mut at = start;
    while let Some(i) = text[at..].find('<').map(|i| i + at) {
        let rest = &text[i..];
        if rest.starts_with("<!--") {
            at = i + rest.find("-->")? + 3;
            continue;
        }
        let end = i + rest.find('>')?;
        let tag = &text[i + 1..end];
        if tag.starts_with('/') {
            depth -= 1;
        } else if !tag.ends_with('/') && !tag.starts_with(['!', '?']) {
            if depth == 1 && tag.trim_end() == "name" {
                let close = end + 1 + text[end + 1..].find("</name")?;
                let inner = &text[end + 1..close];
                // The same one the parser found.
                if xml::parse(format!("<name>{inner}</name>").as_bytes())
                    .ok()?
                    .text()
                    != was
                {
                    return None;
                }
                return Some(format!(
                    "{}{}{}",
                    &text[..end + 1],
                    esc(name),
                    &text[close..]
                ));
            }
            depth += 1;
        }
        at = end + 1;
    }
    None
}

/// A `file://` URI as a path: `file:///Users/x/` is `/Users/x`; `%xx` escapes decoded.
pub fn uri_to_path(uri: &str) -> PathBuf {
    let s = uri.strip_prefix("file://").unwrap_or(uri);
    let mut bytes = Vec::with_capacity(s.len());
    let b = s.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%'
            && i + 2 < b.len()
            && let Ok(v) = u8::from_str_radix(s.get(i + 1..i + 3).unwrap_or_default(), 16)
        {
            bytes.push(v);
            i += 3;
            continue;
        }
        bytes.push(b[i]);
        i += 1;
    }
    let mut s = String::from_utf8_lossy(&bytes).into_owned();
    // Windows: file:///C:/x
    if s.len() > 3 && s.as_bytes()[0] == b'/' && s.as_bytes()[2] == b':' {
        s.remove(0);
    }
    while s.len() > 1 && s.ends_with('/') {
        s.pop();
    }
    PathBuf::from(s)
}

/// A folder (`dir`: with a trailing `/`) or file as the `file:///…` URI legacy 5.5 writes
/// (characters as they are).
pub fn path_to_uri(p: &Path, dir: bool) -> String {
    let mut s = p.to_string_lossy().replace('\\', "/");
    if !s.starts_with('/') {
        s.insert(0, '/');
    }
    if dir && !s.ends_with('/') {
        s.push('/');
    }
    format!("file://{s}")
}

/// Project Properties ▸ Paths' Source and Library folders, as `.actionScriptProperties` keeps them
/// (`compilerSourcePathEntry` and `libraryPathEntry` paths).
pub fn build_paths(text: &str) -> (Vec<String>, Vec<String>) {
    let entries = |tag: &str| -> Vec<String> {
        let open = format!("<{tag} ");
        text.match_indices(&open)
            .filter_map(|(i, _)| {
                let rest = &text[i..];
                let end = rest.find('>')?;
                let attrs = &rest[..end];
                let at = attrs.find(" path=\"")? + 7;
                let v = &attrs[at..];
                Some(unesc(&v[..v.find('"')?]))
            })
            .collect()
    };
    (
        entries("compilerSourcePathEntry"),
        entries("libraryPathEntry"),
    )
}

/// `text` (an `.actionScriptProperties`) with its Source and Library folders replaced, written as
/// legacy 5.5 writes them: `kind="1" linkType="1"`, the lists empty-element tags when empty.
pub fn with_build_paths(text: &str, source: &[String], library: &[String]) -> String {
    fn block(text: &str, tag: &str, attrs: &str, entry: &str, paths: &[String]) -> String {
        let head = format!("<{tag}{attrs}");
        let Some(i) = text.find(&head) else {
            return text.to_owned();
        };
        let after = &text[i + head.len()..];
        let end = if after.starts_with("/>") {
            i + head.len() + 2
        } else {
            let close = format!("</{tag}>");
            match text[i..].find(&close) {
                Some(j) => i + j + close.len(),
                None => return text.to_owned(),
            }
        };
        let new = if paths.is_empty() {
            format!("{head}/>")
        } else {
            let mut b = format!("{head}>\n");
            for p in paths {
                b.push_str(&format!(
                    "      <{entry} kind=\"1\" linkType=\"1\" path=\"{}\"/>\n",
                    esc(p)
                ));
            }
            b.push_str(&format!("    </{tag}>"));
            b
        };
        format!("{}{new}{}", &text[..i], &text[end..])
    }
    let t = block(
        text,
        "compilerSourcePath",
        "",
        "compilerSourcePathEntry",
        source,
    );
    block(
        &t,
        "libraryPath",
        " defaultLinkType=\"0\"",
        "libraryPathEntry",
        library,
    )
}

fn unesc(s: &str) -> String {
    s.replace("&quot;", "\"")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
}

fn same_path(a: &Path, b: &Path) -> bool {
    let c = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    a == b || c(a) == c(b)
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn escape_prop(v: &str) -> String {
    let mut o = String::new();
    for ch in v.chars() {
        match ch {
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '\r' => o.push_str("\\r"),
            '\t' => o.push_str("\\t"),
            c if (c as u32) > 0x7e => o.push_str(&format!("\\u{:04X}", c as u32)),
            c => o.push(c),
        }
    }
    o
}

fn unescape_prop(v: &str) -> String {
    let mut o = String::new();
    let mut it = v.chars();
    while let Some(ch) = it.next() {
        if ch != '\\' {
            o.push(ch);
            continue;
        }
        match it.next() {
            Some('n') => o.push('\n'),
            Some('r') => o.push('\r'),
            Some('t') => o.push('\t'),
            Some('u') => {
                let hex: String = it.by_ref().take(4).collect();
                if let Some(c) = u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32) {
                    o.push(c);
                }
            }
            Some(c) => o.push(c),
            None => {}
        }
    }
    o
}

#[cfg(test)]
mod tests {

    /// Project Properties ▸ Paths: Source `src` and Library `libs` as legacy 5.5 wrote them into a
    /// new project's `.actionScriptProperties`.
    #[test]
    fn build_paths_as_legacy() {
        let fresh = dot_action_script_properties("1796959470684");
        assert_eq!(build_paths(&fresh), (vec![], vec![]));
        let t = with_build_paths(&fresh, &["src".into()], &["libs".into()]);
        assert!(t.contains(
            "    <compilerSourcePath>\n      <compilerSourcePathEntry kind=\"1\" linkType=\"1\" \
             path=\"src\"/>\n    </compilerSourcePath>\n    <libraryPath defaultLinkType=\"0\">\n      \
             <libraryPathEntry kind=\"1\" linkType=\"1\" path=\"libs\"/>\n    </libraryPath>\n    \
             <sourceAttachmentPath/>"
        ), "{t}");
        assert_eq!(build_paths(&t), (vec!["src".into()], vec!["libs".into()]));
        assert_eq!(with_build_paths(&t, &[], &[]), fresh);
    }

    use super::*;

    #[test]
    fn standard_class_and_instances() {
        let c = NewClass {
            qualified: "game.ball".into(),
            as2: false,
            bound: false,
            base_class: None,
            full_linkage: false,
            fill_ui: false,
            instances: Vec::new(),
        };
        let s = class_source(built_in_template(AS3_CLASS).unwrap(), &c);
        assert!(s.starts_with("package game {\n\t\n\tpublic class Ball {"));
        let c = NewClass {
            qualified: "Hero".into(),
            bound: true,
            fill_ui: true,
            instances: vec![
                ("label_txt".into(), "flash.text.TextField".into()),
                ("arm".into(), "flash.display.MovieClip".into()),
            ],
            ..c
        };
        let s = class_source(built_in_template(AS3_BOUND).unwrap(), &c);
        assert!(s.starts_with("package  {"), "{s}");
        assert!(s.contains("\timport flash.text.TextField;"), "{s}");
        assert!(
            s.contains("\t\tpublic var arm:MovieClip;\r\n\t\tpublic var label_txt:TextField;"),
            "{s}"
        );
    }
}
