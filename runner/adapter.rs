//! Minimal TOML-configured External Adapter SPI loader and subprocess runner.
//!
//! Strictly impartial: knows nothing about any specific analyzer binary or CLI
//! beyond the versioned Process SPI defined in `spec/adapter-spi.md`.
use crate::{
    report::ToolInfo,
    toml_lite::{self, TomlValue},
};
use std::{
    collections::{BTreeMap, BTreeSet},
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

pub const SPI_VERSION: &str = "1";
pub const VALID_TRACKS: &[&str] = &["cpg", "reachability", "witness"];

const ALLOWED_ADAPTER_KEYS: &[&str] = &[
    "name",
    "version",
    "binary",
    "args",
    "tracks",
    "languages",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdapterConfig {
    pub spi_version: String,
    pub name: String,
    pub version: Option<String>,
    pub binary: String,
    pub args: Vec<String>,
    pub tracks: Vec<String>,
    pub languages: Option<Vec<String>>,
    pub env: BTreeMap<String, String>,
    pub config_dir: PathBuf,
}

fn require_non_empty_str(
    table: &BTreeMap<String, TomlValue>,
    key: &str,
    ctx: &str,
) -> Result<String, String> {
    let val = table
        .get(key)
        .and_then(TomlValue::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| format!("{ctx}: missing or empty string key {key:?}"))?;
    Ok(val.to_string())
}

fn optional_non_empty_str(
    table: &BTreeMap<String, TomlValue>,
    key: &str,
    ctx: &str,
) -> Result<Option<String>, String> {
    let Some(raw) = table.get(key) else {
        return Ok(None);
    };
    let val = raw
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| format!("{ctx}: key {key:?} must be a non-empty string"))?;
    Ok(Some(val.to_string()))
}

fn optional_string_array(
    table: &BTreeMap<String, TomlValue>,
    key: &str,
    ctx: &str,
) -> Result<Option<Vec<String>>, String> {
    let Some(raw) = table.get(key) else {
        return Ok(None);
    };
    let items = raw
        .as_array()
        .ok_or_else(|| format!("{ctx}: key {key:?} must be an array of strings"))?;
    Ok(Some(items.to_vec()))
}

fn is_executable_file(path: &Path) -> bool {
    let Ok(meta) = fs::metadata(path) else {
        return false;
    };
    if !meta.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        meta.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        true
    }
}

impl AdapterConfig {
    pub fn load(path: &Path) -> Result<Self, String> {
        let raw = fs::read_to_string(path)
            .map_err(|e| format!("reading adapter config {}: {e}", path.display()))?;
        let config_dir = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from("."));
        Self::parse(&raw, &config_dir, &path.display().to_string())
    }

    pub fn parse(raw: &str, config_dir: &Path, label: &str) -> Result<Self, String> {
        let doc = toml_lite::parse(raw).map_err(|e| format!("{label}: {e}"))?;

        for section in doc.keys() {
            if !matches!(section.as_str(), "" | "adapter" | "env") {
                return Err(format!(
                    "{label}: unexpected section [{section}] (allowed: [adapter], [env])"
                ));
            }
        }

        let root_table = doc
            .get("")
            .ok_or_else(|| format!("{label}: missing top-level spi_version = \"{SPI_VERSION}\""))?;
        for key in root_table.keys() {
            if key != "spi_version" {
                return Err(format!(
                    "{label}: unexpected top-level key {key:?} (only \"spi_version\" is allowed)"
                ));
            }
        }
        let spi_version = require_non_empty_str(root_table, "spi_version", label)?;
        if spi_version != SPI_VERSION {
            return Err(format!(
                "{label}: unsupported spi_version {spi_version:?} (expected {SPI_VERSION:?})"
            ));
        }

        let adapter_table = doc
            .get("adapter")
            .ok_or_else(|| format!("{label}: missing required [adapter] section"))?;
        for key in adapter_table.keys() {
            if !ALLOWED_ADAPTER_KEYS.contains(&key.as_str()) {
                return Err(format!(
                    "{label}: unexpected key {key:?} in [adapter] (allowed: {ALLOWED_ADAPTER_KEYS:?})"
                ));
            }
        }

        let name = require_non_empty_str(adapter_table, "name", &format!("{label} [adapter]"))?;
        let version =
            optional_non_empty_str(adapter_table, "version", &format!("{label} [adapter]"))?;
        let binary = require_non_empty_str(adapter_table, "binary", &format!("{label} [adapter]"))?;
        let args =
            optional_string_array(adapter_table, "args", &format!("{label} [adapter]"))?
                .unwrap_or_default();

        let tracks = match optional_string_array(
            adapter_table,
            "tracks",
            &format!("{label} [adapter]"),
        )? {
            Some(list) => {
                if list.is_empty() {
                    return Err(format!("{label} [adapter]: tracks cannot be empty"));
                }
                let mut seen = BTreeSet::new();
                for t in &list {
                    if !VALID_TRACKS.contains(&t.as_str()) {
                        return Err(format!(
                            "{label} [adapter]: invalid track {t:?} (expected one of {VALID_TRACKS:?})"
                        ));
                    }
                    if !seen.insert(t.as_str()) {
                        return Err(format!("{label} [adapter]: duplicate track {t:?}"));
                    }
                }
                list
            }
            None => VALID_TRACKS.iter().map(|s| (*s).to_string()).collect(),
        };

        let languages = match optional_string_array(
            adapter_table,
            "languages",
            &format!("{label} [adapter]"),
        )? {
            Some(list) => {
                if list.is_empty() {
                    return Err(format!("{label} [adapter]: languages cannot be empty"));
                }
                let mut seen = BTreeSet::new();
                for lang in &list {
                    if lang.trim().is_empty() || !seen.insert(lang.as_str()) {
                        return Err(format!(
                            "{label} [adapter]: empty or duplicate language {lang:?}"
                        ));
                    }
                }
                Some(list)
            }
            None => None,
        };

        let mut env_map = BTreeMap::new();
        if let Some(env_table) = doc.get("env") {
            for (k, v) in env_table {
                let s = v
                    .as_str()
                    .ok_or_else(|| format!("{label} [env]: key {k:?} must be a string"))?;
                env_map.insert(k.clone(), s.to_string());
            }
        }

        Ok(Self {
            spi_version,
            name,
            version,
            binary,
            args,
            tracks,
            languages,
            env: env_map,
            config_dir: config_dir.to_path_buf(),
        })
    }

    pub fn resolve_binary(&self) -> Result<PathBuf, String> {
        let has_sep = self.binary.contains('/') || self.binary.contains('\\');
        if has_sep {
            let raw = PathBuf::from(&self.binary);
            let candidate = if raw.is_absolute() {
                raw
            } else {
                self.config_dir.join(raw)
            };
            if !candidate.exists() {
                return Err(format!(
                    "adapter {:?}: binary not found at {}",
                    self.name,
                    candidate.display()
                ));
            }
            if !is_executable_file(&candidate) {
                return Err(format!(
                    "adapter {:?}: binary {} is not an executable file",
                    self.name,
                    candidate.display()
                ));
            }
            return fs::canonicalize(&candidate)
                .map_err(|e| format!("canonicalizing {}: {e}", candidate.display()));
        }

        if let Some(path_var) = env::var_os("PATH") {
            for dir in env::split_paths(&path_var) {
                let full = dir.join(&self.binary);
                if is_executable_file(&full) {
                    return fs::canonicalize(&full)
                        .map_err(|e| format!("canonicalizing {}: {e}", full.display()));
                }
            }
        }

        Err(format!(
            "adapter {:?}: executable {:?} not found on PATH",
            self.name, self.binary
        ))
    }

    pub fn supports_track(&self, track: &str) -> bool {
        self.tracks.iter().any(|t| t == track)
    }

    pub fn validate_language(&self, language: &str) -> Result<(), String> {
        if let Some(allowed) = &self.languages {
            if !allowed.iter().any(|l| l == language) {
                return Err(format!(
                    "adapter {:?} does not list language {language:?} (supported: {allowed:?})",
                    self.name
                ));
            }
        }
        Ok(())
    }

    /// Verify and reconcile submission `(name, version)` against `.adapter.toml` provenance.
    pub fn reconcile_tool_info(&self, tool: &mut ToolInfo) -> Result<(), String> {
        if tool.name != self.name {
            return Err(format!(
                "adapter provenance mismatch: config declares name {:?}, but submission reported {:?}",
                self.name, tool.name
            ));
        }
        if let Some(cfg_version) = &self.version {
            if tool.version.is_empty() || tool.version == "unknown" {
                tool.version = cfg_version.clone();
            } else if tool.version != *cfg_version {
                return Err(format!(
                    "adapter provenance mismatch for {:?}: config pins version {:?}, but submission reported {:?}",
                    self.name, cfg_version, tool.version
                ));
            }
        }
        Ok(())
    }

    /// Invoke the external adapter binary for a single track via the black-box Process SPI.
    pub fn invoke_track(
        &self,
        track: &str,
        root: &Path,
        language: &str,
        out_path: &Path,
    ) -> Result<(), String> {
        if !VALID_TRACKS.contains(&track) {
            return Err(format!(
                "unknown track {track:?} (expected one of {VALID_TRACKS:?})"
            ));
        }
        if !self.supports_track(track) {
            return Err(format!(
                "adapter {:?} does not declare support for track {track:?} (declared: {:?})",
                self.name, self.tracks
            ));
        }
        self.validate_language(language)?;

        let binary_path = self.resolve_binary()?;
        if let Some(parent) = out_path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)
                    .map_err(|e| format!("creating {}: {e}", parent.display()))?;
            }
        }

        let mut cmd = Command::new(&binary_path);
        cmd.args(&self.args)
            .arg(track)
            .arg("--root")
            .arg(root)
            .arg("--language")
            .arg(language)
            .arg("--out")
            .arg(out_path)
            .envs(&self.env);

        let output = cmd.output().map_err(|e| {
            format!(
                "invoking adapter {:?} ({}) for track {track}: {e}",
                self.name,
                binary_path.display()
            )
        })?;
        if !output.status.success() {
            return Err(format!(
                "adapter {:?} failed on track {track} ({}):\nstdout:\n{}\nstderr:\n{}",
                self.name,
                output.status,
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr),
            ));
        }
        if !out_path.is_file() {
            return Err(format!(
                "adapter {:?} exited 0 on track {track} but did not write {}",
                self.name,
                out_path.display()
            ));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static TMP_SEQ: AtomicU64 = AtomicU64::new(0);

    fn make_tmp(prefix: &str) -> PathBuf {
        let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = env::temp_dir().join(format!("{prefix}-{}-{seq}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[cfg(unix)]
    fn write_executable(path: &Path, contents: &str) {
        use std::os::unix::fs::PermissionsExt;
        fs::write(path, contents).unwrap();
        let mut perms = fs::metadata(path).unwrap().permissions();
        perms.set_mode(0o755);
        fs::set_permissions(path, perms).unwrap();
    }

    #[test]
    fn parses_minimal_valid_adapter_toml_and_defaults_tracks() {
        let raw = r#"
spi_version = "1"

[adapter]
name = "sample_tool"
version = "0.2.0"
binary = "./bin/sample-adapter"
args = ["--mode", "fast"]
languages = ["go"]

[env]
SAMPLE_BIN = "/opt/sample/bin/tool"
"#;
        let cfg = AdapterConfig::parse(raw, Path::new("/tmp/cfg"), "sample.adapter.toml").unwrap();
        assert_eq!(cfg.spi_version, "1");
        assert_eq!(cfg.name, "sample_tool");
        assert_eq!(cfg.version.as_deref(), Some("0.2.0"));
        assert_eq!(cfg.binary, "./bin/sample-adapter");
        assert_eq!(cfg.args, vec!["--mode", "fast"]);
        assert_eq!(cfg.tracks, vec!["cpg", "reachability", "witness"]);
        assert_eq!(cfg.languages, Some(vec!["go".into()]));
        assert_eq!(
            cfg.env.get("SAMPLE_BIN").map(String::as_str),
            Some("/opt/sample/bin/tool")
        );
    }

    #[test]
    fn rejects_unknown_keys_sections_invalid_spi_version_and_tracks() {
        let bad_ver = "spi_version = \"2\"\n[adapter]\nname = \"x\"\nbinary = \"x\"\n";
        assert!(AdapterConfig::parse(bad_ver, Path::new("."), "t").is_err());

        let bad_key =
            "spi_version = \"1\"\n[adapter]\nname = \"x\"\nbinary = \"x\"\nxfail = [\"CFG-01\"]\n";
        let err = AdapterConfig::parse(bad_key, Path::new("."), "t").unwrap_err();
        assert!(err.contains("unexpected key \"xfail\""));

        let bad_section =
            "spi_version = \"1\"\n[adapter]\nname = \"x\"\nbinary = \"x\"\n[extra]\nk = \"v\"\n";
        assert!(AdapterConfig::parse(bad_section, Path::new("."), "t").is_err());

        let bad_track =
            "spi_version = \"1\"\n[adapter]\nname = \"x\"\nbinary = \"x\"\ntracks = [\"bogus\"]\n";
        assert!(AdapterConfig::parse(bad_track, Path::new("."), "t").is_err());
    }

    #[test]
    fn reconciles_tool_name_and_version_provenance() {
        let raw = "spi_version = \"1\"\n[adapter]\nname = \"alpha\"\nversion = \"1.2.3\"\nbinary = \"a\"\n";
        let cfg = AdapterConfig::parse(raw, Path::new("."), "a.toml").unwrap();

        let mut fill_unknown = ToolInfo {
            name: "alpha".into(),
            version: "unknown".into(),
        };
        cfg.reconcile_tool_info(&mut fill_unknown).unwrap();
        assert_eq!(fill_unknown.version, "1.2.3");

        let mut conflict = ToolInfo {
            name: "alpha".into(),
            version: "9.9.9".into(),
        };
        assert!(cfg.reconcile_tool_info(&mut conflict).is_err());

        let mut wrong_name = ToolInfo {
            name: "beta".into(),
            version: "1.2.3".into(),
        };
        assert!(cfg.reconcile_tool_info(&mut wrong_name).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn resolves_relative_binary_passes_args_and_env_and_surfaces_stderr() {
        let dir = make_tmp("ckg-adapter-spi-test");
        let script = dir.join("mock-adapter.sh");
        write_executable(
            &script,
            r#"#!/bin/sh
if [ "$1" = "--fail" ]; then
  echo "boom-stderr" >&2
  exit 3
fi
prefix="$1"; shift
track="$1"; shift
out=""
while [ $# -gt 0 ]; do
  if [ "$1" = "--out" ]; then shift; out="$1"; fi
  shift
done
printf '{"prefix":"%s","track":"%s","env":"%s"}\n' "$prefix" "$track" "$TEST_TOKEN" > "$out"
"#,
        );

        let toml_path = dir.join("mock.adapter.toml");
        fs::write(
            &toml_path,
            r#"spi_version = "1"
[adapter]
name = "mock"
version = "0.1.0"
binary = "./mock-adapter.sh"
args = ["hello"]
tracks = ["cpg"]
languages = ["go"]

[env]
TEST_TOKEN = "secret-42"
"#,
        )
        .unwrap();

        let cfg = AdapterConfig::load(&toml_path).unwrap();
        let resolved = cfg.resolve_binary().unwrap();
        assert_eq!(resolved, fs::canonicalize(&script).unwrap());

        let out_file = dir.join("sub/out.json");
        cfg.invoke_track("cpg", Path::new("."), "go", &out_file)
            .unwrap();
        let written: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(&out_file).unwrap()).unwrap();
        assert_eq!(written["prefix"], "hello");
        assert_eq!(written["track"], "cpg");
        assert_eq!(written["env"], "secret-42");

        // Undeclared track or language fails fast.
        assert!(cfg.invoke_track("witness", Path::new("."), "go", &out_file).is_err());
        assert!(cfg.invoke_track("cpg", Path::new("."), "rust", &out_file).is_err());

        // Non-zero exit surfaces stderr.
        let mut failing = cfg.clone();
        failing.args = vec!["--fail".into()];
        let err = failing
            .invoke_track("cpg", Path::new("."), "go", &out_file)
            .unwrap_err();
        assert!(err.contains("boom-stderr"));

        let _ = fs::remove_dir_all(&dir);
    }
}
