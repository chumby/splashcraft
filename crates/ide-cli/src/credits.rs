//! `splashcraft-cli credits`: the third-party crates SplashCraft ships, for Help ▸ About SplashCraft
//! (`crates/splashcraft/src/credits.tsv`). From `cargo metadata`: every package the
//! `splashcraft` crate reaches through normal (not dev or build) dependencies on the targets
//! SplashCraft ships (`deny.toml`'s: Linux, Windows and macOS on x86-64 and ARM, and wasm),
//! less SplashCraft's own (the workspace, the CFL player crates, the compilers). One line
//! each: name, version, licence (SPDX, as the crate declares it) and a link (its repository,
//! else homepage, else its crates.io page), tab-separated, by name.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;

/// The workspace root (this crate's grandparent).
fn root() -> &'static Path {
    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."))
}

/// SplashCraft's own crates (not third-party): the workspace's, the CFL player's, the
/// compilers'.
fn own(name: &str) -> bool {
    ["splashcraft", "playerglobal", "aslibs", "manuals"].contains(&name)
        || ["ide-", "fl-", "as2c", "as3c"]
            .iter()
            .any(|p| name.starts_with(p))
}

/// The targets SplashCraft ships (as `deny.toml` lists them).
const TARGETS: [&str; 7] = [
    "x86_64-unknown-linux-gnu",
    "aarch64-unknown-linux-gnu",
    "x86_64-pc-windows-msvc",
    "aarch64-pc-windows-msvc",
    "x86_64-apple-darwin",
    "aarch64-apple-darwin",
    "wasm32-unknown-unknown",
];

/// Licences crates leave out of their manifests, as `deny.toml` clarifies them: the NihAV
/// VP6 decoder's, whose COPYING is MIT (relicensed by its author for Ruffle).
fn clarified(name: &str) -> Option<(&'static str, &'static str)> {
    name.starts_with("nihav_")
        .then_some(("MIT", "https://github.com/ruffle-rs/nihav-vp6"))
}

fn metadata(target: &str) -> Result<serde_json::Value, String> {
    let out = std::process::Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".into()))
        .args([
            "metadata",
            "--format-version",
            "1",
            "--locked",
            "--filter-platform",
            target,
        ])
        .current_dir(root())
        .output()
        .map_err(|e| format!("cargo metadata: {e}"))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).into_owned());
    }
    serde_json::from_slice(&out.stdout).map_err(|e| format!("cargo metadata: {e}"))
}

/// The credits text.
pub fn generate() -> Result<String, String> {
    let mut lines = BTreeMap::new();
    for t in TARGETS {
        add(&metadata(t)?, &mut lines)?;
    }
    Ok(lines.into_values().map(|l| l + "\n").collect())
}

/// Adds the third-party packages `splashcraft` uses in metadata `m` to `lines`.
fn add(
    m: &serde_json::Value,
    lines: &mut BTreeMap<(String, String), String>,
) -> Result<(), String> {
    let packages: HashMap<&str, &serde_json::Value> = m["packages"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|p| Some((p["id"].as_str()?, p)))
        .collect();
    let nodes: HashMap<&str, &serde_json::Value> = m["resolve"]["nodes"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|n| Some((n["id"].as_str()?, n)))
        .collect();
    let start = packages
        .values()
        .find(|p| p["name"] == "splashcraft")
        .and_then(|p| p["id"].as_str())
        .ok_or("no splashcraft package")?;
    // Normal dependencies, on any platform.
    let mut seen = BTreeSet::new();
    let mut todo = vec![start];
    while let Some(id) = todo.pop() {
        if !seen.insert(id) {
            continue;
        }
        let Some(n) = nodes.get(id) else { continue };
        for d in n["deps"].as_array().into_iter().flatten() {
            let normal = d["dep_kinds"]
                .as_array()
                .into_iter()
                .flatten()
                .any(|k| k["kind"].is_null());
            if normal && let Some(p) = d["pkg"].as_str() {
                todo.push(p);
            }
        }
    }
    for id in seen {
        let Some(p) = packages.get(id) else { continue };
        let name = p["name"].as_str().unwrap_or("");
        if own(name) {
            continue;
        }
        let version = p["version"].as_str().unwrap_or("");
        let fixed = clarified(name);
        let license = p["license"]
            .as_str()
            .map(str::to_owned)
            .or_else(|| fixed.map(|f| f.0.to_owned()))
            .or_else(|| {
                p["license_file"]
                    .as_str()
                    .map(|_| "see its licence file".to_owned())
            })
            .unwrap_or_else(|| "unstated".into());
        // A git source's repository (without the revision).
        let git = p["source"]
            .as_str()
            .and_then(|s| s.strip_prefix("git+"))
            .map(|s| s.split(['?', '#']).next().unwrap_or(s).to_owned());
        let url = p["repository"]
            .as_str()
            .or_else(|| p["homepage"].as_str())
            .map(str::to_owned)
            .or_else(|| fixed.map(|f| f.1.to_owned()))
            .or(git)
            .unwrap_or_else(|| format!("https://crates.io/crates/{name}"));
        lines.insert(
            (name.to_owned(), version.to_owned()),
            format!("{name}\t{version}\t{license}\t{url}"),
        );
    }
    Ok(())
}

/// The file the app embeds.
pub fn path() -> std::path::PathBuf {
    root().join("crates/splashcraft/src/credits.tsv")
}

pub fn run(check: bool) -> Result<(), String> {
    let text = generate()?;
    if check {
        let now = std::fs::read_to_string(path()).unwrap_or_default();
        if now != text {
            return Err(
                "crates/splashcraft/src/credits.tsv is out of date: run `splashcraft-cli credits`"
                    .into(),
            );
        }
        return Ok(());
    }
    std::fs::write(path(), &text).map_err(|e| e.to_string())?;
    println!("{} crates -> {}", text.lines().count(), path().display());
    Ok(())
}

#[cfg(test)]
mod tests {
    /// The About box's list is the dependencies as they are (regenerate with `splashcraft-cli credits`).
    #[test]
    fn credits_are_current() {
        super::run(true).unwrap();
    }
}
