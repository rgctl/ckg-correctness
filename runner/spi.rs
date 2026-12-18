//! Impartial Rust Adapter SDK (`ckg_conformance::spi`).
//!
//! Strictly tool-agnostic: contains zero references to any analyzer binary or CLI.
//! External Rust adapters can implement `AnalyzerProvider` and delegate CLI
//! argument handling, workspace staging, compiler-oracle anchoring, `@site`
//! projection, and versioned JSON emission to this module.
use crate::{
    cpg::{load_language_specs, CpgSubmission, ParsedSpec, SiteLoc, SpecGraph},
    matrix::Registry,
    reachability::{
        load_manifest, Fixture, InvocationSiteCandidates, PairAssessment, PairVerdict,
        ReachabilityBundle, Submission, UnresolvedEntity,
    },
    report::ToolInfo,
    witness::{load_witness_manifest, WitnessSubmission, WitnessSuiteGraph},
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    env, fs,
    path::{Component, Path, PathBuf},
    process::{Command, ExitCode},
    sync::atomic::{AtomicU64, Ordering},
};

static TMP_SEQ: AtomicU64 = AtomicU64::new(0);

/// RAII temporary workspace directory removed automatically on drop.
pub struct TempDir(PathBuf);

impl TempDir {
    pub fn new(prefix: &str) -> Result<Self, String> {
        let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = env::temp_dir().join(format!("{prefix}-{}-{seq}", std::process::id()));
        if dir.exists() {
            let _ = fs::remove_dir_all(&dir);
        }
        fs::create_dir_all(&dir).map_err(|e| format!("creating {}: {e}", dir.display()))?;
        Ok(Self(dir))
    }

    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EdgeFamily {
    Cfg,
    DataDep,
    CtrlDep,
    Call,
    Dag,
}

impl EdgeFamily {
    pub fn from_contract_family(family: &str) -> Option<Self> {
        match family {
            "cfg" => Some(Self::Cfg),
            "data_dep" => Some(Self::DataDep),
            "ctrl_dep" => Some(Self::CtrlDep),
            "call" => Some(Self::Call),
            "dag" => Some(Self::Dag),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CoordinatePrecision {
    /// Analyzer provides byte offsets (`start_byte` / `end_byte`) for exact anchoring.
    Byte,
    /// Analyzer provides line numbers (`line`) without byte offsets.
    Line,
}

/// Descriptive capability metadata declared by an adapter.
///
/// Never used to waive assertions: contracts whose edge family is omitted from
/// `cpg_families` are emitted with `status: "unsupported"` and scored honestly.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Capabilities {
    pub cpg_families: BTreeSet<EdgeFamily>,
    pub reachability: bool,
    pub reachability_exclusions: bool,
    pub dynamic_witness: bool,
    pub coordinate_precision: CoordinatePrecision,
}

/// Staged workspace context provided to an `AnalyzerProvider`.
pub struct AnalysisContext<'a> {
    pub work_dir: &'a Path,
    pub language: &'a str,
    pub build_tags: &'a str,
    pub lang_version: Option<u32>,
    pub env: &'a BTreeMap<String, String>,
    pub repo_root: &'a Path,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntityKind {
    Function,
    Variable,
    Other,
}

/// Analyzer-reported program entity used for compiler-oracle coordinate anchoring.
#[derive(Debug, Clone)]
pub struct AnalyzerEntity {
    pub id: String,
    pub name: String,
    pub kind: EntityKind,
    pub file: Option<String>,
    pub line: Option<usize>,
    pub end_line: Option<usize>,
    pub start_byte: Option<usize>,
    pub end_byte: Option<usize>,
}

/// Compiler-oracle body inventory record (emitted by `toolchains/go/oracle/main.go`).
#[derive(Debug, Clone, Deserialize)]
pub struct OracleBody {
    pub name: String,
    pub file: String,
    pub start: usize,
    #[serde(default)]
    pub end: usize,
    #[serde(default)]
    pub line: usize,
    #[serde(default)]
    pub initializer: bool,
    #[serde(default)]
    pub literal: bool,
}

/// Compiler-oracle call-site anchor (`@call <id>`).
#[derive(Debug, Clone, Deserialize)]
pub struct OracleCallSite {
    pub caller: String,
    pub id: String,
    pub file: String,
    pub start: u32,
    #[serde(default)]
    pub line: usize,
}

#[derive(Debug, Default, Clone, Deserialize)]
pub struct OracleOutput {
    #[serde(default)]
    pub bodies: Vec<OracleBody>,
    #[serde(default)]
    pub call_sites: Vec<OracleCallSite>,
}

/// Raw node emitted by a CPG analyzer before `@site` projection.
#[derive(Debug, Clone)]
pub struct RawNode {
    pub id: String,
    pub file: String,
    pub start_line: usize,
    /// Optional inclusive end line. When `None`, the SDK infers a function body
    /// span from the language oracle when available, or defaults to `start_line`.
    pub end_line: Option<usize>,
}

/// Raw semantic edge emitted by a CPG analyzer before `@site` projection.
#[derive(Debug, Clone)]
pub enum RawEdge {
    Cfg { from: String, to: String },
    DataDep { from: String, to: String, var: String },
    CtrlDep { from: String, to: String },
    Call { from: String, to: String },
    Dag { from: String, to: String },
}

#[derive(Debug, Clone)]
pub struct RawCfgBlock {
    pub id: String,
    pub stmt_lines: Vec<usize>,
}

/// Optional basic-block CFG for analyzers that emit block-level control flow
/// requiring intermediate non-`@site` block contraction.
#[derive(Debug, Clone)]
pub struct RawBlockCfg {
    pub file: String,
    pub blocks: Vec<RawCfgBlock>,
    pub edges: Vec<(String, String)>,
}

#[derive(Debug, Default, Clone)]
pub struct RawCpgOutput {
    pub nodes: Vec<RawNode>,
    pub edges: Vec<RawEdge>,
    pub block_cfgs: Vec<RawBlockCfg>,
}

#[derive(Debug, Clone)]
pub struct RawInvocationSite {
    pub caller_id: String,
    pub call_site: String,
    pub target_ids: Vec<String>,
}

/// Scoped session for analyzers that answer 3-valued pair and call-site queries
/// natively (while the SDK keeps the staged workspace alive).
pub trait PairQuerySession {
    fn assess_pair(&mut self, from_id: &str, to_id: &str) -> Result<PairVerdict, String>;

    fn invocation_site_targets(
        &mut self,
        _caller_id: &str,
        _call_site: &OracleCallSite,
    ) -> Result<Option<Vec<String>>, String> {
        Ok(None)
    }
}

pub enum ReachabilityModel {
    /// Whole-graph call/reachability export. The SDK runs BFS over all raw
    /// analyzer entities so multi-hop paths through unmentioned helpers are preserved.
    Graph {
        edges: Vec<(String, String)>,
        complete_roots: Vec<String>,
        invocation_sites: Vec<RawInvocationSite>,
    },
    /// Native pair-query session (preserving exact `Candidate` / `Excluded` / `Unknown`).
    Query(Box<dyn PairQuerySession>),
}

pub struct BoundaryAnalysis {
    pub entities: Vec<AnalyzerEntity>,
    pub model: ReachabilityModel,
}

/// Core Rust Provider SPI implemented by external Rust adapters.
pub trait AnalyzerProvider {
    fn tool_info(&self) -> Result<ToolInfo, String>;
    fn languages(&self) -> Vec<String>;
    fn capabilities(&self) -> Capabilities;

    /// Analyze the staged CPG corpus directory (`corpora/cpg/<lang>/`) in one pass.
    fn analyze_cpg(
        &self,
        ctx: &AnalysisContext<'_>,
        specs: &BTreeMap<String, ParsedSpec>,
    ) -> Result<RawCpgOutput, String>;

    /// Analyze one staged build boundary (shared by both `reachability` and `witness`).
    fn analyze_boundary(&self, ctx: &AnalysisContext<'_>) -> Result<BoundaryAnalysis, String>;
}

pub fn byte_offset_to_line(source: &[u8], offset: usize) -> usize {
    let end = offset.min(source.len());
    source[..end].iter().filter(|&&b| b == b'\n').count() + 1
}

fn language_source_exts(language: &str) -> &'static [&'static str] {
    match language {
        "go" => &[".go"],
        "java" => &[".java"],
        _ => &[],
    }
}

pub fn copy_tree_filtered_for_language(
    root: &Path,
    cur: &Path,
    dst: &Path,
    language: &str,
    omitted: &BTreeSet<String>,
    selected: Option<&BTreeSet<String>>,
) -> Result<(), String> {
    let source_exts = language_source_exts(language);
    for entry in fs::read_dir(cur).map_err(|e| format!("reading {}: {e}", cur.display()))? {
        let path = entry.map_err(|e| e.to_string())?.path();
        if path.is_dir() {
            copy_tree_filtered_for_language(root, &path, dst, language, omitted, selected)?;
        } else if path.is_file() {
            let rel = path
                .strip_prefix(root)
                .map_err(|e| e.to_string())?
                .to_string_lossy()
                .replace('\\', "/");
            if omitted.contains(&rel) {
                continue;
            }
            if let Some(sel) = selected {
                let is_source = source_exts.is_empty()
                    || source_exts.iter().any(|ext| rel.ends_with(ext));
                if is_source && !sel.contains(&rel) {
                    continue;
                }
            }
            let target = dst.join(&rel);
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            fs::copy(&path, &target).map_err(|e| format!("copying {rel}: {e}"))?;
        }
    }
    Ok(())
}

pub fn copy_tree_filtered(
    root: &Path,
    cur: &Path,
    dst: &Path,
    omitted: &BTreeSet<String>,
    selected: Option<&BTreeSet<String>>,
) -> Result<(), String> {
    copy_tree_filtered_for_language(root, cur, dst, "go", omitted, selected)
}

pub fn stage_boundary_for_language(
    src: &Path,
    dst: &Path,
    language: &str,
    case: &Fixture,
) -> Result<(), String> {
    let omitted: BTreeSet<String> = case.omitted_files.iter().cloned().collect();
    let selected: Option<BTreeSet<String>> = case
        .selected_files
        .as_ref()
        .map(|s| s.iter().cloned().collect());
    copy_tree_filtered_for_language(src, src, dst, language, &omitted, selected.as_ref())
}

pub fn stage_boundary(src: &Path, dst: &Path, case: &Fixture) -> Result<(), String> {
    stage_boundary_for_language(src, dst, "go", case)
}

pub fn build_go_oracle(root: &Path, tmp: &Path) -> Result<PathBuf, String> {
    let oracle_src = root.join("toolchains/go/oracle/main.go");
    if !oracle_src.is_file() {
        return Err(format!(
            "Go oracle source not found at {}",
            oracle_src.display()
        ));
    }
    let oracle_bin = tmp.join("go-oracle");
    let mut cmd = Command::new("go");
    cmd.args([
        "build",
        "-o",
        &oracle_bin.to_string_lossy(),
        &oracle_src.to_string_lossy(),
    ])
    .current_dir(root)
    .env("GOFLAGS", "")
    .env("GOWORK", "off")
    .env("GOPROXY", "off")
    .env("GOSUMDB", "off")
    .env("GOTOOLCHAIN", "local")
    .env("GOENV", "off");
    let out = cmd.output().map_err(|e| format!("building Go oracle: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "building Go oracle failed ({}):\n{}\n{}",
            out.status,
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr),
        ));
    }
    Ok(oracle_bin)
}

pub fn run_go_oracle(
    oracle_bin: &Path,
    src_dir: &Path,
    build_tags: &str,
    extra_env: &BTreeMap<String, String>,
) -> Result<OracleOutput, String> {
    let mut cmd = Command::new(oracle_bin);
    cmd.arg(src_dir)
        .arg(build_tags)
        .current_dir(src_dir)
        .env("GOFLAGS", "")
        .env("GOWORK", "off")
        .env("GOPROXY", "off")
        .env("GOSUMDB", "off")
        .env("GOTOOLCHAIN", "local")
        .env("GOENV", "off")
        .env(
            "GO111MODULE",
            if src_dir.join("go.mod").exists() {
                "on"
            } else {
                "off"
            },
        );
    for key in ["GOOS", "GOARCH", "CGO_ENABLED"] {
        cmd.env_remove(key);
    }
    cmd.envs(extra_env);
    let out = cmd
        .output()
        .map_err(|e| format!("running Go oracle in {}: {e}", src_dir.display()))?;
    if !out.status.success() {
        return Err(format!(
            "Go oracle failed in {} ({}):\n{}\n{}",
            src_dir.display(),
            out.status,
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr),
        ));
    }
    serde_json::from_slice(&out.stdout)
        .map_err(|e| format!("parsing Go oracle JSON for {}: {e}", src_dir.display()))
}

fn find_java_tool(tool: &str) -> PathBuf {
    if let Ok(java_home) = env::var("JAVA_HOME") {
        let candidate = Path::new(&java_home).join("bin").join(tool);
        if candidate.is_file() {
            return candidate;
        }
    }
    PathBuf::from(tool)
}

pub enum LanguageOracle {
    Go(PathBuf),
    Java { classes_dir: PathBuf, java_bin: PathBuf },
}

pub fn build_java_oracle(root: &Path, tmp: &Path) -> Result<LanguageOracle, String> {
    let oracle_src = root.join("toolchains/java/oracle/JavaOracle.java");
    if !oracle_src.is_file() {
        return Err(format!(
            "Java oracle source not found at {}",
            oracle_src.display()
        ));
    }
    let classes_dir = tmp.join("java-oracle-classes");
    fs::create_dir_all(&classes_dir).map_err(|e| format!("creating {}: {e}", classes_dir.display()))?;
    let javac_bin = find_java_tool("javac");
    let out = Command::new(&javac_bin)
        .args(["-d"])
        .arg(&classes_dir)
        .arg(&oracle_src)
        .current_dir(root)
        .output()
        .map_err(|e| format!("building Java oracle with {}: {e}", javac_bin.display()))?;
    if !out.status.success() {
        return Err(format!(
            "building Java oracle failed ({}):\n{}\n{}",
            out.status,
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr),
        ));
    }
    Ok(LanguageOracle::Java {
        classes_dir,
        java_bin: find_java_tool("java"),
    })
}

pub fn build_language_oracle(
    language: &str,
    root: &Path,
    tmp: &Path,
) -> Result<LanguageOracle, String> {
    match language {
        "go" => Ok(LanguageOracle::Go(build_go_oracle(root, tmp)?)),
        "java" => build_java_oracle(root, tmp),
        other => Err(format!("no compiler oracle configured for language {other:?}")),
    }
}

pub fn run_language_oracle(
    oracle: &LanguageOracle,
    src_dir: &Path,
    build_tags: &str,
    source_release: Option<u32>,
    multi_release_version: Option<u32>,
    extra_env: &BTreeMap<String, String>,
) -> Result<OracleOutput, String> {
    match oracle {
        LanguageOracle::Go(bin) => run_go_oracle(bin, src_dir, build_tags, extra_env),
        LanguageOracle::Java {
            classes_dir,
            java_bin,
        } => {
            let release = source_release.unwrap_or(25).to_string();
            let mut cmd = Command::new(java_bin);
            cmd.arg("-cp")
                .arg(classes_dir)
                .arg("JavaOracle")
                .arg(src_dir)
                .arg(&release)
                .current_dir(src_dir)
                .envs(extra_env);
            if let Some(mr) = multi_release_version {
                cmd.arg(mr.to_string());
            }
            let out = cmd
                .output()
                .map_err(|e| format!("running Java oracle in {}: {e}", src_dir.display()))?;
            if !out.status.success() {
                return Err(format!(
                    "Java oracle failed in {} ({}):\n{}\n{}",
                    src_dir.display(),
                    out.status,
                    String::from_utf8_lossy(&out.stdout),
                    String::from_utf8_lossy(&out.stderr),
                ));
            }
            serde_json::from_slice(&out.stdout)
                .map_err(|e| format!("parsing Java oracle JSON for {}: {e}", src_dir.display()))
        }
    }
}

pub fn path_matches_rel(
    root: &Path,
    canonical_root: &Path,
    entity_file: &str,
    oracle_rel: &str,
) -> bool {
    let entity_file = entity_file.replace('\\', "/");
    let oracle_rel = oracle_rel.replace('\\', "/");
    let entity_path = Path::new(&entity_file);
    let relative = if entity_path.is_absolute() {
        entity_path
            .strip_prefix(root)
            .or_else(|_| entity_path.strip_prefix(canonical_root))
            .ok()
    } else {
        Some(entity_path)
    };
    relative.is_some_and(|relative| {
        !relative
            .components()
            .any(|part| matches!(part, Component::ParentDir))
            && relative == Path::new(&oracle_rel)
    })
}

enum AnchorResult {
    Resolved(String),
    Unresolved(UnresolvedEntity),
}

fn anchor_body(
    case_name: &str,
    root: &Path,
    canonical_root: &Path,
    body: &OracleBody,
    entities: &[AnalyzerEntity],
    precision: CoordinatePrecision,
) -> Result<AnchorResult, String> {
    let base_name = body.name.split('(').next().unwrap_or(&body.name);
    let leaf = base_name.rsplit('.').next().unwrap_or(base_name);
    let leaf_no_hash = leaf.split('#').next().unwrap_or(leaf);
    let ctor_owner = (leaf_no_hash == "<init>")
        .then(|| {
            base_name
                .rsplit('.')
                .nth(1)
                .map(|o| o.rsplit('$').next().unwrap_or(o))
        })
        .flatten();
    let name_matches = |row_name: &str| {
        row_name == leaf_no_hash || ctor_owner.is_some_and(|owner| row_name == owner)
    };

    let matches: Vec<&AnalyzerEntity> = entities
        .iter()
        .filter(|row| {
            let Some(file) = row.file.as_deref() else {
                return false;
            };
            if !path_matches_rel(root, canonical_root, file, &body.file) {
                return false;
            }
            match precision {
                CoordinatePrecision::Byte => {
                    let Some(start) = row.start_byte else {
                        return false;
                    };
                    if body.initializer {
                        let var_match = row.kind == EntityKind::Variable
                            && name_matches(&row.name)
                            && start <= body.start
                            && row.end_byte.is_some_and(|end| body.start < end);
                        let fn_match = row.kind == EntityKind::Function && start == body.start;
                        return var_match || fn_match;
                    }
                    if row.kind != EntityKind::Function || start != body.start {
                        return false;
                    }
                    if body.literal {
                        return true;
                    }
                    name_matches(&row.name)
                }
                CoordinatePrecision::Line => {
                    if body.line == 0 {
                        return false;
                    }
                    let Some(line) = row.line else {
                        return false;
                    };
                    if body.initializer {
                        let var_match = row.kind == EntityKind::Variable
                            && name_matches(&row.name)
                            && line <= body.line
                            && row.end_line.unwrap_or(line) >= body.line;
                        let fn_match = row.kind == EntityKind::Function && line == body.line;
                        return var_match || fn_match;
                    }
                    if row.kind != EntityKind::Function || line != body.line {
                        return false;
                    }
                    if body.literal {
                        return true;
                    }
                    name_matches(&row.name)
                }
            }
        })
        .collect();

    match matches.as_slice() {
        [only] => Ok(AnchorResult::Resolved(only.id.clone())),
        [] => Ok(AnchorResult::Unresolved(UnresolvedEntity {
            label: body.name.clone(),
            file: Some(body.file.clone()),
            start: Some(body.start),
            line: (body.line > 0).then_some(body.line),
            reason: "not_found_in_analyzer".into(),
        })),
        many => {
            let ids: Vec<&str> = many.iter().map(|r| r.id.as_str()).collect();
            Err(format!(
                "adapter error: {case_name}: ambiguous coordinate anchor for {:?} at {}:{} (byte {}): matched {} entities {:?}",
                body.name, body.file, body.line, body.start, many.len(), ids
            ))
        }
    }
}

pub fn anchor_all_bodies(
    case_name: &str,
    root: &Path,
    labels: &[String],
    oracle: &OracleOutput,
    omitted_files: &BTreeSet<String>,
    entities: &[AnalyzerEntity],
    precision: CoordinatePrecision,
) -> Result<(BTreeMap<String, String>, Vec<String>, Vec<UnresolvedEntity>), String> {
    let mut oracle_by_name: BTreeMap<&str, &OracleBody> = BTreeMap::new();
    for b in &oracle.bodies {
        if omitted_files.contains(&b.file) {
            continue;
        }
        oracle_by_name.insert(b.name.as_str(), b);
    }

    let canonical_root = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
    let mut resolved_ids = BTreeMap::new();
    let mut resolved_bodies = Vec::new();
    let mut assigned_ids = BTreeSet::new();
    let mut unresolved = Vec::new();
    for label in labels {
        let Some(&oracle_body) = oracle_by_name.get(label.as_str()) else {
            return Err(format!(
                "adapter error: {case_name}: body label {label:?} not found in Go oracle"
            ));
        };
        match anchor_body(
            case_name,
            root,
            &canonical_root,
            oracle_body,
            entities,
            precision,
        )? {
            AnchorResult::Resolved(id) => {
                if !assigned_ids.insert(id.clone()) {
                    return Err(format!(
                        "adapter error: {case_name}: public body ID {id:?} was reused for {label:?}"
                    ));
                }
                resolved_ids.insert(label.clone(), id);
                resolved_bodies.push(label.clone());
            }
            AnchorResult::Unresolved(miss) => {
                eprintln!(
                    "unresolved entity in {case_name}: {} ({}:{} byte {}) — {}",
                    miss.label,
                    miss.file.as_deref().unwrap_or("?"),
                    miss.line.unwrap_or(0),
                    miss.start.unwrap_or(0),
                    miss.reason
                );
                unresolved.push(miss);
            }
        }
    }
    Ok((resolved_ids, resolved_bodies, unresolved))
}

#[derive(Default)]
struct EdgeBuckets {
    cfg: BTreeSet<[String; 2]>,
    data_dep: BTreeSet<[String; 3]>,
    ctrl_dep: BTreeSet<[String; 2]>,
    call: BTreeSet<[String; 2]>,
    dag: BTreeSet<[String; 2]>,
}

/// Project a block + statement CFG onto `@site` lines by contracting non-`@site`
/// intermediate blocks/statements (including empty synthetic entry/exit/merge blocks).
fn project_block_cfg_to_sites(
    block_cfg: &RawBlockCfg,
    site_lines: &BTreeMap<usize, Vec<(String, String)>>,
    out: &mut BTreeMap<String, EdgeBuckets>,
) {
    let mut adj: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut node_line: BTreeMap<String, usize> = BTreeMap::new();
    let mut site_nodes: Vec<(String, usize)> = Vec::new();

    for blk in &block_cfg.blocks {
        let entry_key = format!("in:{}", blk.id);
        let exit_key = format!("out:{}", blk.id);
        let mut stmt_lines: Vec<usize> = blk.stmt_lines.iter().copied().filter(|&l| l > 0).collect();
        stmt_lines.dedup();
        if stmt_lines.is_empty() {
            adj.entry(entry_key).or_default().insert(exit_key);
        } else {
            let mut prev = entry_key;
            for (idx, ln) in stmt_lines.into_iter().enumerate() {
                let key = format!("s:{}:{idx}", blk.id);
                adj.entry(prev).or_default().insert(key.clone());
                node_line.insert(key.clone(), ln);
                if site_lines.contains_key(&ln) {
                    site_nodes.push((key.clone(), ln));
                }
                prev = key;
            }
            adj.entry(prev).or_default().insert(exit_key);
        }
    }

    for (src, dst) in &block_cfg.edges {
        adj.entry(format!("out:{src}"))
            .or_default()
            .insert(format!("in:{dst}"));
    }

    for (start_key, start_line) in &site_nodes {
        let Some(src_sites) = site_lines.get(start_line) else {
            continue;
        };
        let Some(first_hops) = adj.get(start_key) else {
            continue;
        };
        let mut visited: BTreeSet<&str> = BTreeSet::new();
        let mut queue: VecDeque<&str> = VecDeque::new();
        for next in first_hops {
            if visited.insert(next.as_str()) {
                queue.push_back(next.as_str());
            }
        }
        while let Some(cur) = queue.pop_front() {
            if let Some(&ln) = node_line.get(cur) {
                if let Some(dst_sites) = site_lines.get(&ln) {
                    for (c1, s1) in src_sites {
                        for (c2, s2) in dst_sites {
                            if c1 == c2 && s1 != s2 {
                                if let Some(b) = out.get_mut(c1) {
                                    b.cfg.insert([s1.clone(), s2.clone()]);
                                }
                            }
                        }
                    }
                    if cur != start_key.as_str() {
                        continue;
                    }
                }
            }
            if let Some(nexts) = adj.get(cur) {
                for n in nexts {
                    if visited.insert(n.as_str()) {
                        queue.push_back(n.as_str());
                    }
                }
            }
        }
    }
}

fn build_raw_adj(edges: &[(String, String)]) -> BTreeMap<&str, Vec<&str>> {
    let mut adj: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for (from, to) in edges {
        adj.entry(from.as_str()).or_default().push(to.as_str());
    }
    adj
}

fn raw_reachable(adj: &BTreeMap<&str, Vec<&str>>, from: &str, to: &str) -> bool {
    if from == to {
        return true;
    }
    let mut seen: BTreeSet<&str> = BTreeSet::from([from]);
    let mut queue: VecDeque<&str> = VecDeque::from([from]);
    while let Some(cur) = queue.pop_front() {
        if let Some(neighbors) = adj.get(cur) {
            for &next in neighbors {
                if next == to {
                    return true;
                }
                if seen.insert(next) {
                    queue.push_back(next);
                }
            }
        }
    }
    false
}

fn infer_body_end_lines(
    language: &str,
    root: &Path,
    work_dir: &Path,
) -> Result<BTreeMap<(String, usize), usize>, String> {
    let oracle_tmp = TempDir::new("ckg-spi-cpg-oracle")?;
    let oracle_handle = build_language_oracle(language, root, oracle_tmp.path())?;
    let oracle = run_language_oracle(&oracle_handle, work_dir, "", None, None, &BTreeMap::new())?;
    let mut file_bytes: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    let mut out = BTreeMap::new();
    for body in oracle.bodies {
        if body.line == 0 || body.end == 0 {
            continue;
        }
        let file_name = Path::new(&body.file)
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or(&body.file)
            .to_string();
        let bytes = file_bytes
            .entry(file_name.clone())
            .or_insert_with(|| fs::read(work_dir.join(&body.file)).unwrap_or_default());
        if bytes.is_empty() {
            continue;
        }
        let end_line = byte_offset_to_line(bytes, body.end.saturating_sub(1)).max(body.line);
        out.entry((file_name, body.line))
            .and_modify(|prev: &mut usize| *prev = (*prev).max(end_line))
            .or_insert(end_line);
    }
    Ok(out)
}

pub fn execute_cpg(
    provider: &dyn AnalyzerProvider,
    root: &Path,
    language: &str,
) -> Result<CpgSubmission, String> {
    let registry = Registry::load(root)?;
    let parsed_specs = load_language_specs(root, language)?;
    let corpus_dir = root.join("corpora/cpg").join(language);
    let tmp = TempDir::new("ckg-spi-cpg")?;
    copy_tree_filtered_for_language(&corpus_dir, &corpus_dir, tmp.path(), language, &BTreeSet::new(), None)?;

    let empty_env = BTreeMap::new();
    let ctx = AnalysisContext {
        work_dir: tmp.path(),
        language,
        build_tags: "",
        lang_version: None,
        env: &empty_env,
        repo_root: root,
    };

    let caps = provider.capabilities();
    let raw = if caps.cpg_families.is_empty() {
        RawCpgOutput::default()
    } else {
        provider.analyze_cpg(&ctx, &parsed_specs)?
    };

    let has_oracle = match language {
        "go" => root.join("toolchains/go/oracle/main.go").is_file(),
        "java" => root.join("toolchains/java/oracle/JavaOracle.java").is_file(),
        _ => false,
    };
    let inferred_spans = if has_oracle && raw.nodes.iter().any(|n| n.end_line.is_none()) {
        infer_body_end_lines(language, root, tmp.path()).unwrap_or_default()
    } else {
        BTreeMap::new()
    };

    let mut by_file_line: BTreeMap<(String, usize), Vec<(String, String)>> = BTreeMap::new();
    let mut sites_by_file: BTreeMap<String, BTreeMap<usize, Vec<(String, String)>>> =
        BTreeMap::new();
    for (contract, spec) in &parsed_specs {
        for (site_id, &line) in &spec.sites {
            by_file_line
                .entry((spec.file.clone(), line))
                .or_default()
                .push((contract.clone(), site_id.clone()));
            sites_by_file
                .entry(spec.file.clone())
                .or_default()
                .entry(line)
                .or_default()
                .push((contract.clone(), site_id.clone()));
        }
    }

    let mut node_decl_sites: BTreeMap<String, Vec<(String, String)>> = BTreeMap::new();
    let mut node_span_sites: BTreeMap<String, Vec<(String, String)>> = BTreeMap::new();
    for node in &raw.nodes {
        let Some(file_name) = Path::new(&node.file)
            .file_name()
            .and_then(|s| s.to_str())
            .map(str::to_owned)
        else {
            continue;
        };
        if node.start_line == 0 {
            continue;
        }
        let end_line = node
            .end_line
            .or_else(|| inferred_spans.get(&(file_name.clone(), node.start_line)).copied())
            .unwrap_or(node.start_line)
            .max(node.start_line);

        if let Some(list) = by_file_line.get(&(file_name.clone(), node.start_line)) {
            node_decl_sites.insert(node.id.clone(), list.clone());
        }
        let mut matched = Vec::new();
        for ln in node.start_line..=end_line {
            if let Some(list) = by_file_line.get(&(file_name.clone(), ln)) {
                matched.extend(list.iter().cloned());
            }
        }
        if !matched.is_empty() {
            node_span_sites.insert(node.id.clone(), matched);
        }
    }

    let mut buckets: BTreeMap<String, EdgeBuckets> = parsed_specs
        .keys()
        .map(|k| (k.clone(), EdgeBuckets::default()))
        .collect();

    for edge in &raw.edges {
        let (src_id, dst_id, is_call) = match edge {
            RawEdge::Cfg { from, to }
            | RawEdge::DataDep { from, to, .. }
            | RawEdge::CtrlDep { from, to }
            | RawEdge::Dag { from, to } => (from.as_str(), to.as_str(), false),
            RawEdge::Call { from, to } => (from.as_str(), to.as_str(), true),
        };
        let src_sites = node_span_sites.get(src_id);
        let dst_sites = if is_call {
            node_decl_sites
                .get(dst_id)
                .or_else(|| node_span_sites.get(dst_id))
        } else {
            node_span_sites.get(dst_id)
        };
        let (Some(src_sites), Some(dst_sites)) = (src_sites, dst_sites) else {
            continue;
        };
        for (c1, s1) in src_sites {
            for (c2, s2) in dst_sites {
                if c1 != c2 || s1 == s2 {
                    continue;
                }
                let Some(b) = buckets.get_mut(c1) else {
                    continue;
                };
                match edge {
                    RawEdge::Cfg { .. } => {
                        b.cfg.insert([s1.clone(), s2.clone()]);
                    }
                    RawEdge::DataDep { var, .. } if !var.is_empty() => {
                        b.data_dep.insert([s1.clone(), s2.clone(), var.clone()]);
                    }
                    RawEdge::CtrlDep { .. } => {
                        b.ctrl_dep.insert([s1.clone(), s2.clone()]);
                    }
                    RawEdge::Call { .. } => {
                        b.call.insert([s1.clone(), s2.clone()]);
                    }
                    RawEdge::Dag { .. } => {
                        b.dag.insert([s1.clone(), s2.clone()]);
                    }
                    RawEdge::DataDep { .. } => {}
                }
            }
        }
    }

    for block_cfg in &raw.block_cfgs {
        let Some(file_name) = Path::new(&block_cfg.file)
            .file_name()
            .and_then(|s| s.to_str())
        else {
            continue;
        };
        if let Some(file_site_map) = sites_by_file.get(file_name) {
            project_block_cfg_to_sites(block_cfg, file_site_map, &mut buckets);
        }
    }

    let mut specs_out = BTreeMap::new();
    for (contract_id, spec) in parsed_specs {
        let supported = registry
            .contracts
            .get(&contract_id)
            .and_then(|c| EdgeFamily::from_contract_family(&c.family))
            .is_some_and(|fam| caps.cpg_families.contains(&fam));
        let sites = spec
            .sites
            .into_iter()
            .map(|(id, line)| {
                (
                    id,
                    SiteLoc {
                        file: spec.file.clone(),
                        line,
                    },
                )
            })
            .collect();
        if !supported {
            specs_out.insert(
                contract_id,
                SpecGraph {
                    status: "unsupported".into(),
                    sites,
                    cfg: Vec::new(),
                    data_dep: Vec::new(),
                    ctrl_dep: Vec::new(),
                    call: Vec::new(),
                    dag: Vec::new(),
                },
            );
            continue;
        }
        let b = buckets.remove(&contract_id).unwrap_or_default();
        specs_out.insert(
            contract_id,
            SpecGraph {
                status: "ok".into(),
                sites,
                cfg: b.cfg.into_iter().collect(),
                data_dep: b.data_dep.into_iter().collect(),
                ctrl_dep: b.ctrl_dep.into_iter().collect(),
                call: b.call.into_iter().collect(),
                dag: b.dag.into_iter().collect(),
            },
        );
    }

    Ok(CpgSubmission {
        schema_version: 1,
        language: language.into(),
        tool: provider.tool_info()?,
        specs: specs_out,
    })
}

pub fn execute_reachability(
    provider: &dyn AnalyzerProvider,
    root: &Path,
    language: &str,
) -> Result<ReachabilityBundle, String> {
    let corpus_root = root.join("corpora/reachability").join(language);
    let manifest = load_manifest(&corpus_root.join("expectations.json"))?;
    let oracle_tmp = TempDir::new("ckg-spi-reach-oracle")?;
    let oracle_handle = build_language_oracle(language, root, oracle_tmp.path())?;
    let caps = provider.capabilities();
    let mut cases_out = BTreeMap::new();

    for (name, case) in &manifest {
        let src = corpus_root.join(case.directory.as_deref().unwrap_or(name));
        let all_bodies = case.all_bodies();
        let query_pairs = case.query_pairs();
        let omitted: BTreeSet<String> = case.omitted_files.iter().cloned().collect();
        let mut extra_env = BTreeMap::new();
        if let Some(target) = &case.cross_compile {
            extra_env.insert("GOOS".into(), target.goos.clone());
            extra_env.insert("GOARCH".into(), target.goarch.clone());
        }
        if let Some(cgo) = case.cgo {
            extra_env.insert("CGO_ENABLED".into(), if cgo { "1" } else { "0" }.into());
        }

        let oracle = run_language_oracle(
            &oracle_handle,
            &src,
            &case.build_tags,
            case.source_release,
            case.multi_release_version,
            &extra_env,
        )?;

        let tmp = TempDir::new("ckg-spi-reach")?;
        stage_boundary_for_language(&src, tmp.path(), language, case)?;
        let ctx = AnalysisContext {
            work_dir: tmp.path(),
            language,
            build_tags: &case.build_tags,
            lang_version: case.source_release,
            env: &extra_env,
            repo_root: root,
        };
        let analysis = provider.analyze_boundary(&ctx)?;

        let (resolved_ids, resolved_bodies, unresolved_entities) = anchor_all_bodies(
            name,
            tmp.path(),
            &all_bodies,
            &oracle,
            &omitted,
            &analysis.entities,
            caps.coordinate_precision,
        )?;

        let mut names_by_id: BTreeMap<&str, &str> = BTreeMap::new();
        for (body_name, id) in &resolved_ids {
            names_by_id.insert(id.as_str(), body_name.as_str());
        }

        let mut steps = BTreeSet::new();
        let mut pair_assessments = Vec::new();
        let mut complete_roots = Vec::new();
        let mut invocation_sites = Vec::new();

        match analysis.model {
            ReachabilityModel::Graph {
                edges,
                complete_roots: raw_roots,
                invocation_sites: raw_sites,
            } => {
                let adj = build_raw_adj(&edges);
                let complete_set: BTreeSet<&str> = raw_roots.iter().map(String::as_str).collect();
                for root_id in &raw_roots {
                    if let Some(&label) = names_by_id.get(root_id.as_str()) {
                        complete_roots.push(label.to_string());
                    }
                }
                for (caller, target) in &query_pairs {
                    let (Some(c_id), Some(t_id)) =
                        (resolved_ids.get(caller), resolved_ids.get(target))
                    else {
                        pair_assessments.push(PairAssessment {
                            from: caller.clone(),
                            to: target.clone(),
                            assessment: PairVerdict::Unknown,
                        });
                        continue;
                    };
                    let verdict = if raw_reachable(&adj, c_id, t_id) {
                        steps.insert([caller.clone(), target.clone()]);
                        PairVerdict::Candidate
                    } else if complete_set.contains(c_id.as_str()) {
                        PairVerdict::Excluded
                    } else {
                        PairVerdict::Unknown
                    };
                    pair_assessments.push(PairAssessment {
                        from: caller.clone(),
                        to: target.clone(),
                        assessment: verdict,
                    });
                }
                for site in raw_sites {
                    let Some(&caller) = names_by_id.get(site.caller_id.as_str()) else {
                        continue;
                    };
                    let targets: BTreeSet<String> = site
                        .target_ids
                        .iter()
                        .filter_map(|tid| names_by_id.get(tid.as_str()))
                        .map(|&s| s.to_string())
                        .collect();
                    invocation_sites.push(InvocationSiteCandidates {
                        caller: caller.to_string(),
                        call_site: site.call_site,
                        targets: targets.into_iter().collect(),
                    });
                }
            }
            ReachabilityModel::Query(mut session) => {
                for (caller, target) in &query_pairs {
                    let (Some(c_id), Some(t_id)) =
                        (resolved_ids.get(caller), resolved_ids.get(target))
                    else {
                        pair_assessments.push(PairAssessment {
                            from: caller.clone(),
                            to: target.clone(),
                            assessment: PairVerdict::Unknown,
                        });
                        continue;
                    };
                    let verdict = session.assess_pair(c_id, t_id).map_err(|error| {
                        format!(
                            "adapter error: {name}: invalid reachability reply for {caller} -> {target}: {error}"
                        )
                    })?;
                    if verdict == PairVerdict::Candidate {
                        steps.insert([caller.clone(), target.clone()]);
                    }
                    pair_assessments.push(PairAssessment {
                        from: caller.clone(),
                        to: target.clone(),
                        assessment: verdict,
                    });
                }

                let oracle_sites: BTreeMap<_, _> = oracle
                    .call_sites
                    .iter()
                    .map(|site| ((site.caller.as_str(), site.id.as_str()), site))
                    .collect();
                for (caller, call_site) in case.all_call_sites() {
                    let Some(c_id) = resolved_ids.get(&caller) else {
                        continue;
                    };
                    let anchor = oracle_sites
                        .get(&(caller.as_str(), call_site.as_str()))
                        .ok_or_else(|| {
                            format!(
                                "adapter error: Go oracle did not locate {caller}@{call_site}"
                            )
                        })?;
                    if !tmp.path().join(&anchor.file).is_file() {
                        return Err(format!(
                            "adapter error: {caller}@{call_site} is outside the staged boundary"
                        ));
                    }
                    let Some(target_ids) = session
                        .invocation_site_targets(c_id, anchor)
                        .map_err(|error| {
                            format!(
                                "adapter error: invalid invocation reply for {caller}@{call_site}: {error}"
                            )
                        })?
                    else {
                        continue;
                    };
                    let targets: BTreeSet<String> = target_ids
                        .iter()
                        .filter_map(|tid| names_by_id.get(tid.as_str()))
                        .map(|&s| s.to_string())
                        .collect();
                    invocation_sites.push(InvocationSiteCandidates {
                        caller,
                        call_site,
                        targets: targets.into_iter().collect(),
                    });
                }
            }
        }

        cases_out.insert(
            name.clone(),
            Submission {
                schema_version: 1,
                case: name.clone(),
                status: Some("ok".into()),
                bodies: resolved_bodies,
                candidate_steps: steps.into_iter().collect(),
                complete_roots,
                pair_assessments,
                invocation_sites,
                unresolved_entities,
                adapter_errors: Vec::new(),
            },
        );
    }

    Ok(ReachabilityBundle {
        schema_version: 1,
        language: language.into(),
        tool: provider.tool_info()?,
        cases: cases_out,
    })
}

pub fn execute_witness(
    provider: &dyn AnalyzerProvider,
    root: &Path,
    language: &str,
) -> Result<WitnessSubmission, String> {
    let traces_path = root
        .join("corpora/witnesses")
        .join(language)
        .join("traces.json");
    let manifest = load_witness_manifest(root, &traces_path)?;
    let oracle_tmp = TempDir::new("ckg-spi-wit-oracle")?;
    let oracle_handle = build_language_oracle(language, root, oracle_tmp.path())?;
    let caps = provider.capabilities();
    let mut suites_out = BTreeMap::new();
    let empty_env = BTreeMap::new();
    let empty_omitted = BTreeSet::new();

    for (name, spec) in &manifest {
        let src = root.join(&spec.source_dir);
        let all_bodies = spec.all_bodies();
        let oracle = run_language_oracle(
            &oracle_handle,
            &src,
            "",
            spec.source_release,
            None,
            &empty_env,
        )?;

        let tmp = TempDir::new("ckg-spi-witness")?;
        copy_tree_filtered_for_language(&src, &src, tmp.path(), language, &empty_omitted, None)?;
        let ctx = AnalysisContext {
            work_dir: tmp.path(),
            language,
            build_tags: "",
            lang_version: spec.source_release,
            env: &empty_env,
            repo_root: root,
        };
        let analysis = provider.analyze_boundary(&ctx)?;

        let (resolved_ids, resolved_bodies, unresolved_entities) = anchor_all_bodies(
            name,
            tmp.path(),
            &all_bodies,
            &oracle,
            &empty_omitted,
            &analysis.entities,
            caps.coordinate_precision,
        )?;

        let mut steps = BTreeSet::new();
        match analysis.model {
            ReachabilityModel::Graph { edges, .. } => {
                let adj = build_raw_adj(&edges);
                for [caller, callee] in &spec.observed_paths {
                    let (Some(c_id), Some(t_id)) =
                        (resolved_ids.get(caller), resolved_ids.get(callee))
                    else {
                        continue;
                    };
                    if raw_reachable(&adj, c_id, t_id) {
                        steps.insert([caller.clone(), callee.clone()]);
                    }
                }
            }
            ReachabilityModel::Query(mut session) => {
                for [caller, callee] in &spec.observed_paths {
                    let (Some(c_id), Some(t_id)) =
                        (resolved_ids.get(caller), resolved_ids.get(callee))
                    else {
                        continue;
                    };
                    let verdict = session.assess_pair(c_id, t_id).map_err(|error| {
                        format!(
                            "adapter error: witness/{name}: invalid reply for {caller} -> {callee}: {error}"
                        )
                    })?;
                    if verdict == PairVerdict::Candidate {
                        steps.insert([caller.clone(), callee.clone()]);
                    }
                }
            }
        }

        suites_out.insert(
            name.clone(),
            WitnessSuiteGraph {
                status: "ok".into(),
                bodies: resolved_bodies,
                candidate_steps: steps.into_iter().collect(),
                unresolved_entities,
                adapter_errors: Vec::new(),
            },
        );
    }

    Ok(WitnessSubmission {
        schema_version: 1,
        language: language.into(),
        tool: provider.tool_info()?,
        suites: suites_out,
    })
}

/// Uniform CLI entrypoint matching the black-box Process SPI (`spec/adapter-spi.md`).
pub fn run_adapter_cli<F>(
    adapter_name: &str,
    extra_bin_flag: Option<&str>,
    factory: F,
) -> ExitCode
where
    F: FnOnce(Option<&str>) -> Result<Box<dyn AnalyzerProvider>, String>,
{
    match run_adapter_cli_inner(adapter_name, extra_bin_flag, factory) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

fn run_adapter_cli_inner<F>(
    adapter_name: &str,
    extra_bin_flag: Option<&str>,
    factory: F,
) -> Result<(), String>
where
    F: FnOnce(Option<&str>) -> Result<Box<dyn AnalyzerProvider>, String>,
{
    let args: Vec<String> = env::args().skip(1).collect();
    let usage = || {
        let extra = extra_bin_flag
            .map(|f| format!(" [{f} PATH]"))
            .unwrap_or_default();
        format!(
            "usage: {adapter_name} <cpg|reachability|witness> [--root DIR] [--language LANG] [--tool-bin PATH]{extra} [--out FILE]"
        )
    };
    let [track, rest @ ..] = args.as_slice() else {
        return Err(usage());
    };
    let mut root = PathBuf::from(".");
    let mut language = "go".to_string();
    let mut tool_bin: Option<String> = None;
    let mut out: Option<PathBuf> = None;
    let mut i = 0;
    while i < rest.len() {
        let arg = rest[i].as_str();
        if arg == "--root" {
            i += 1;
            root = PathBuf::from(rest.get(i).ok_or("--root requires a path")?);
        } else if arg == "--language" {
            i += 1;
            language = rest.get(i).ok_or("--language requires a value")?.clone();
        } else if arg == "--tool-bin" || extra_bin_flag == Some(arg) {
            i += 1;
            tool_bin = Some(
                rest.get(i)
                    .ok_or_else(|| format!("{arg} requires a path"))?
                    .clone(),
            );
        } else if arg == "--out" {
            i += 1;
            out = Some(PathBuf::from(rest.get(i).ok_or("--out requires a path")?));
        } else {
            return Err(format!("unknown argument {arg:?}\n{}", usage()));
        }
        i += 1;
    }

    let root = root
        .canonicalize()
        .map_err(|error| format!("resolving corpus root {}: {error}", root.display()))?;
    let provider = factory(tool_bin.as_deref())?;
    let rendered = match track.as_str() {
        "cpg" => serde_json::to_string_pretty(&execute_cpg(provider.as_ref(), &root, &language)?)
            .map_err(|e| e.to_string())?,
        "reachability" => serde_json::to_string_pretty(&execute_reachability(
            provider.as_ref(),
            &root,
            &language,
        )?)
        .map_err(|e| e.to_string())?,
        "witness" => serde_json::to_string_pretty(&execute_witness(
            provider.as_ref(),
            &root,
            &language,
        )?)
        .map_err(|e| e.to_string())?,
        other => {
            return Err(format!(
                "unknown track {other:?} (expected cpg|reachability|witness)"
            ))
        }
    };

    if let Some(path) = out {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
        }
        fs::write(&path, format!("{rendered}\n"))
            .map_err(|e| format!("writing {}: {e}", path.display()))?;
    } else {
        println!("{rendered}");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cpg::evaluate_cpg;

    #[test]
    fn line_based_anchoring_resolves_unique_lines_and_rejects_ambiguity() {
        let root = Path::new("/tmp/spi-line-test");
        let oracle = OracleOutput {
            bodies: vec![
                OracleBody {
                    name: "Invoke".into(),
                    file: "main.go".into(),
                    start: 20,
                    end: 60,
                    line: 3,
                    initializer: false,
                    literal: false,
                },
                OracleBody {
                    name: "Invoke.func1".into(),
                    file: "main.go".into(),
                    start: 35,
                    end: 55,
                    line: 4,
                    initializer: false,
                    literal: true,
                },
                OracleBody {
                    name: "Missing".into(),
                    file: "main.go".into(),
                    start: 80,
                    end: 95,
                    line: 8,
                    initializer: false,
                    literal: false,
                },
            ],
            call_sites: vec![],
        };
        let entities = vec![
            AnalyzerEntity {
                id: "n_invoke".into(),
                name: "Invoke".into(),
                kind: EntityKind::Function,
                file: Some("main.go".into()),
                line: Some(3),
                end_line: None,
                start_byte: None,
                end_byte: None,
            },
            AnalyzerEntity {
                id: "n_anon".into(),
                name: "anon".into(),
                kind: EntityKind::Function,
                file: Some("/tmp/spi-line-test/main.go".into()),
                line: Some(4),
                end_line: None,
                start_byte: None,
                end_byte: None,
            },
        ];

        let (ids, resolved, unresolved) = anchor_all_bodies(
            "line_case",
            root,
            &["Invoke".into(), "Invoke.func1".into(), "Missing".into()],
            &oracle,
            &BTreeSet::new(),
            &entities,
            CoordinatePrecision::Line,
        )
        .unwrap();
        assert_eq!(ids["Invoke"], "n_invoke");
        assert_eq!(ids["Invoke.func1"], "n_anon");
        assert_eq!(resolved, vec!["Invoke", "Invoke.func1"]);
        assert_eq!(unresolved.len(), 1);
        assert_eq!(unresolved[0].label, "Missing");

        let dup = vec![
            entities[0].clone(),
            AnalyzerEntity {
                id: "n_invoke_dup".into(),
                ..entities[0].clone()
            },
        ];
        let err = anchor_all_bodies(
            "line_case",
            root,
            &["Invoke".into()],
            &oracle,
            &BTreeSet::new(),
            &dup,
            CoordinatePrecision::Line,
        )
        .unwrap_err();
        assert!(err.contains("ambiguous coordinate anchor"));
    }

    #[test]
    fn raw_graph_bfs_preserves_multihop_paths_through_intermediate_helpers() {
        let edges = vec![
            ("id_main".into(), "id_helper_1".into()),
            ("id_helper_1".into(), "id_helper_2".into()),
            ("id_helper_2".into(), "id_target".into()),
        ];
        let adj = build_raw_adj(&edges);
        assert!(raw_reachable(&adj, "id_main", "id_target"));
        assert!(!raw_reachable(&adj, "id_target", "id_main"));
    }

    #[test]
    fn block_cfg_projection_contracts_intermediate_and_empty_blocks() {
        let block_cfg = RawBlockCfg {
            file: "cfg_01_if_else_merge.go".into(),
            blocks: vec![
                RawCfgBlock {
                    id: "b0".into(),
                    stmt_lines: vec![13],
                },
                RawCfgBlock {
                    id: "b_empty".into(),
                    stmt_lines: vec![],
                },
                RawCfgBlock {
                    id: "b_then".into(),
                    stmt_lines: vec![14, 15],
                },
                RawCfgBlock {
                    id: "b_else".into(),
                    stmt_lines: vec![17],
                },
                RawCfgBlock {
                    id: "b_merge".into(),
                    stmt_lines: vec![19],
                },
            ],
            edges: vec![
                ("b0".into(), "b_empty".into()),
                ("b_empty".into(), "b_then".into()),
                ("b0".into(), "b_else".into()),
                ("b_then".into(), "b_merge".into()),
                ("b_else".into(), "b_merge".into()),
            ],
        };
        let mut site_lines = BTreeMap::new();
        for (line, name) in [(13, "entry"), (15, "then_arm"), (17, "else_arm"), (19, "merge")] {
            site_lines.insert(
                line,
                vec![("CFG-01_IF_ELSE_MERGE".to_string(), name.to_string())],
            );
        }
        let mut buckets = BTreeMap::new();
        buckets.insert("CFG-01_IF_ELSE_MERGE".to_string(), EdgeBuckets::default());
        project_block_cfg_to_sites(&block_cfg, &site_lines, &mut buckets);

        let cfg = &buckets["CFG-01_IF_ELSE_MERGE"].cfg;
        assert!(cfg.contains(&["entry".into(), "then_arm".into()]));
        assert!(cfg.contains(&["entry".into(), "else_arm".into()]));
        assert!(cfg.contains(&["then_arm".into(), "merge".into()]));
        assert!(cfg.contains(&["else_arm".into(), "merge".into()]));
        assert!(!cfg.contains(&["then_arm".into(), "else_arm".into()]));
    }

    struct CallOnlyMockProvider;

    impl AnalyzerProvider for CallOnlyMockProvider {
        fn tool_info(&self) -> Result<ToolInfo, String> {
            Ok(ToolInfo {
                name: "call_only_mock".into(),
                version: "0.1.0".into(),
            })
        }

        fn languages(&self) -> Vec<String> {
            vec!["go".into()]
        }

        fn capabilities(&self) -> Capabilities {
            Capabilities {
                cpg_families: BTreeSet::from([EdgeFamily::Call]),
                reachability: true,
                reachability_exclusions: false,
                dynamic_witness: true,
                coordinate_precision: CoordinatePrecision::Line,
            }
        }

        fn analyze_cpg(
            &self,
            _ctx: &AnalysisContext<'_>,
            _specs: &BTreeMap<String, ParsedSpec>,
        ) -> Result<RawCpgOutput, String> {
            // Deliberately omit `end_line` to exercise Go oracle function span inference.
            Ok(RawCpgOutput {
                nodes: vec![
                    RawNode {
                        id: "fn_caller".into(),
                        file: "cg_01_direct_call.go".into(),
                        start_line: 15,
                        end_line: None,
                    },
                    RawNode {
                        id: "fn_target".into(),
                        file: "cg_01_direct_call.go".into(),
                        start_line: 7,
                        end_line: None,
                    },
                ],
                edges: vec![RawEdge::Call {
                    from: "fn_caller".into(),
                    to: "fn_target".into(),
                }],
                block_cfgs: vec![],
            })
        }

        fn analyze_boundary(&self, _ctx: &AnalysisContext<'_>) -> Result<BoundaryAnalysis, String> {
            Ok(BoundaryAnalysis {
                entities: vec![],
                model: ReachabilityModel::Graph {
                    edges: vec![],
                    complete_roots: vec![],
                    invocation_sites: vec![],
                },
            })
        }
    }

    #[test]
    fn partial_capability_provider_marks_unsupported_families_and_infers_call_spans() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let submission = execute_cpg(&CallOnlyMockProvider, root, "go").unwrap();
        submission.validate().unwrap();

        assert_eq!(submission.specs["CFG-01_IF_ELSE_MERGE"].status, "unsupported");
        assert_eq!(
            submission.specs["PDG-01_STRAIGHT_LINE_DEF_USE"].status,
            "unsupported"
        );
        assert_eq!(submission.specs["CG-01_DIRECT_CALL"].status, "ok");
        assert!(submission.specs["CG-01_DIRECT_CALL"]
            .call
            .contains(&["call_site".into(), "target_decl".into()]));

        let registry = Registry::load(root).unwrap();
        let card = evaluate_cpg(root, &registry, &submission, "test").unwrap();
        assert_eq!(card.by_family["cfg"].coverage, 0.0);
        assert_eq!(card.by_family["cfg"].recall, 0.0);
        assert_eq!(card.by_family["call"].coverage, 1.0);
        assert!(card.by_family["call"].tp >= 1);
    }

    struct BatchedMockProvider {
        cpg_invocations: std::sync::atomic::AtomicUsize,
    }

    impl AnalyzerProvider for BatchedMockProvider {
        fn tool_info(&self) -> Result<ToolInfo, String> {
            Ok(ToolInfo {
                name: "batched_mock".into(),
                version: "1.0.0".into(),
            })
        }

        fn languages(&self) -> Vec<String> {
            vec!["go".into()]
        }

        fn capabilities(&self) -> Capabilities {
            Capabilities {
                cpg_families: BTreeSet::from([EdgeFamily::Cfg, EdgeFamily::Call]),
                reachability: false,
                reachability_exclusions: false,
                dynamic_witness: false,
                coordinate_precision: CoordinatePrecision::Line,
            }
        }

        fn analyze_cpg(
            &self,
            _ctx: &AnalysisContext<'_>,
            specs: &BTreeMap<String, ParsedSpec>,
        ) -> Result<RawCpgOutput, String> {
            self.cpg_invocations.fetch_add(1, Ordering::SeqCst);
            let cfg_spec = &specs["CFG-01_IF_ELSE_MERGE"];
            let cg_spec = &specs["CG-01_DIRECT_CALL"];
            Ok(RawCpgOutput {
                nodes: vec![
                    RawNode {
                        id: "cfg_entry".into(),
                        file: cfg_spec.file.clone(),
                        start_line: cfg_spec.sites["entry"],
                        end_line: Some(cfg_spec.sites["entry"]),
                    },
                    RawNode {
                        id: "cfg_then".into(),
                        file: cfg_spec.file.clone(),
                        start_line: cfg_spec.sites["then_arm"],
                        end_line: Some(cfg_spec.sites["then_arm"]),
                    },
                    RawNode {
                        id: "cg_caller".into(),
                        file: cg_spec.file.clone(),
                        start_line: cg_spec.sites["call_site"],
                        end_line: Some(cg_spec.sites["call_site"]),
                    },
                    RawNode {
                        id: "cg_target".into(),
                        file: cg_spec.file.clone(),
                        start_line: cg_spec.sites["target_decl"],
                        end_line: Some(cg_spec.sites["target_decl"]),
                    },
                ],
                edges: vec![
                    RawEdge::Cfg {
                        from: "cfg_entry".into(),
                        to: "cfg_then".into(),
                    },
                    RawEdge::Call {
                        from: "cg_caller".into(),
                        to: "cg_target".into(),
                    },
                    // Cross-file edge between distinct spec files must be dropped cleanly.
                    RawEdge::Cfg {
                        from: "cfg_entry".into(),
                        to: "cg_target".into(),
                    },
                ],
                block_cfgs: vec![],
            })
        }

        fn analyze_boundary(&self, _ctx: &AnalysisContext<'_>) -> Result<BoundaryAnalysis, String> {
            unreachable!()
        }
    }

    #[test]
    fn batched_cpg_invocation_scores_multiple_specs_in_one_pass_without_cross_file_leakage() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let provider = BatchedMockProvider {
            cpg_invocations: std::sync::atomic::AtomicUsize::new(0),
        };
        let submission = execute_cpg(&provider, root, "go").unwrap();
        assert_eq!(provider.cpg_invocations.load(Ordering::SeqCst), 1);
        submission.validate().unwrap();

        let cfg01 = &submission.specs["CFG-01_IF_ELSE_MERGE"];
        assert_eq!(cfg01.status, "ok");
        assert_eq!(cfg01.cfg, vec![["entry".to_string(), "then_arm".to_string()]]);

        let cg01 = &submission.specs["CG-01_DIRECT_CALL"];
        assert_eq!(cg01.status, "ok");
        assert_eq!(
            cg01.call,
            vec![["call_site".to_string(), "target_decl".to_string()]]
        );
    }
}
