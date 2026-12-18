//! Structured JSON and Markdown scorecard reporting for CPG, Reachability, and Dynamic Witness tracks.
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
    process::Command,
};

fn is_zero(v: &usize) -> bool {
    *v == 0
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Counters {
    pub tp: usize,
    pub fn_count: usize,
    pub tn: usize,
    pub fp_forbidden: usize,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub exclusion_met: usize,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub exclusion_missed: usize,
    pub analyzed_ok: usize,
    pub applicable_total: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exhaustive_matched: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exhaustive_emitted: Option<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScoreMetrics {
    pub tp: usize,
    pub fn_count: usize,
    pub tn: usize,
    pub fp_forbidden: usize,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub exclusion_met: usize,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub exclusion_missed: usize,
    pub recall: f64,
    pub sanity: f64,
    pub coverage: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exclusion_rate: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exhaustive_precision: Option<f64>,
    pub analyzed_ok: usize,
    pub applicable_total: usize,
}

impl Counters {
    pub fn merge(&mut self, other: &Counters) {
        self.tp += other.tp;
        self.fn_count += other.fn_count;
        self.tn += other.tn;
        self.fp_forbidden += other.fp_forbidden;
        self.exclusion_met += other.exclusion_met;
        self.exclusion_missed += other.exclusion_missed;
        self.analyzed_ok += other.analyzed_ok;
        self.applicable_total += other.applicable_total;
        match (self.exhaustive_matched, other.exhaustive_matched) {
            (Some(a), Some(b)) => self.exhaustive_matched = Some(a + b),
            (None, Some(b)) => self.exhaustive_matched = Some(b),
            _ => {}
        }
        match (self.exhaustive_emitted, other.exhaustive_emitted) {
            (Some(a), Some(b)) => self.exhaustive_emitted = Some(a + b),
            (None, Some(b)) => self.exhaustive_emitted = Some(b),
            _ => {}
        }
    }

    pub fn metrics(&self) -> ScoreMetrics {
        let recall = ratio(self.tp, self.tp + self.fn_count);
        let sanity = ratio(self.tn, self.tn + self.fp_forbidden);
        let coverage = ratio(self.analyzed_ok, self.applicable_total);
        let exclusion_total = self.exclusion_met + self.exclusion_missed;
        let exclusion_rate = if exclusion_total > 0 {
            Some(ratio(self.exclusion_met, exclusion_total))
        } else {
            None
        };
        let exhaustive_precision = match (self.exhaustive_matched, self.exhaustive_emitted) {
            (Some(m), Some(e)) => Some(if e == 0 { 1.0 } else { m as f64 / e as f64 }),
            _ => None,
        };
        ScoreMetrics {
            tp: self.tp,
            fn_count: self.fn_count,
            tn: self.tn,
            fp_forbidden: self.fp_forbidden,
            exclusion_met: self.exclusion_met,
            exclusion_missed: self.exclusion_missed,
            recall,
            sanity,
            coverage,
            exclusion_rate,
            exhaustive_precision,
            analyzed_ok: self.analyzed_ok,
            applicable_total: self.applicable_total,
        }
    }
}

fn ratio(num: usize, den: usize) -> f64 {
    if den == 0 {
        1.0
    } else {
        num as f64 / den as f64
    }
}

pub fn detect_conformance_version(root: &Path) -> String {
    Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["rev-parse", "--short", "HEAD"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "dev".into())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolInfo {
    pub name: String,
    pub version: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ItemScore {
    pub id: String,
    pub tier: String,
    pub status: String,
    pub metrics: ScoreMetrics,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub failures: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Scorecard {
    pub schema_version: u32,
    #[serde(default = "default_conformance_version")]
    pub conformance_version: String,
    pub track: String,
    pub language: String,
    pub archetype: String,
    pub tool: ToolInfo,
    pub overall: ScoreMetrics,
    pub by_tier: BTreeMap<String, ScoreMetrics>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub by_family: BTreeMap<String, ScoreMetrics>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub by_lang_version: BTreeMap<String, ScoreMetrics>,
    pub items: Vec<ItemScore>,
}

fn default_conformance_version() -> String {
    "dev".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MergedScorecard {
    pub schema_version: u32,
    pub conformance_version: String,
    pub tool: ToolInfo,
    pub tracks: Vec<Scorecard>,
}

fn pct(v: f64) -> String {
    format!("{:.1}%", v * 100.0)
}

impl Scorecard {
    pub fn render_markdown(&self) -> String {
        let mut out = String::new();
        out.push_str(&format!(
            "# CKG Conformance Scorecard — {} ({})\n\n",
            self.track, self.language
        ));
        out.push_str(&format!(
            "- **Conformance Version:** `{}`\n- **Tool:** `{} {}`\n- **Archetype:** `{}`\n- **Coverage:** {} ({}/{})\n- **Overall Recall (Soundness):** {} (`TP={} FN={}`)\n",
            self.conformance_version,
            self.tool.name,
            self.tool.version,
            self.archetype,
            pct(self.overall.coverage),
            self.overall.analyzed_ok,
            self.overall.applicable_total,
            pct(self.overall.recall),
            self.overall.tp,
            self.overall.fn_count,
        ));
        if self.track != "dynamic_witness" {
            out.push_str(&format!(
                "- **Overall Sanity (Specificity):** {} (`TN={} FP_forbidden={}`)\n",
                pct(self.overall.sanity),
                self.overall.tn,
                self.overall.fp_forbidden,
            ));
        }
        if let Some(ex_rate) = self.overall.exclusion_rate {
            out.push_str(&format!(
                "- **Explicit Exclusions:** {} (`met={} missed={}`)\n",
                pct(ex_rate),
                self.overall.exclusion_met,
                self.overall.exclusion_missed,
            ));
        }
        if let Some(prec) = self.overall.exhaustive_precision {
            out.push_str(&format!("- **Exhaustive Precision:** {}\n", pct(prec)));
        }
        out.push_str("\n## Per-Tier Breakdown\n\n");
        if self.track == "dynamic_witness" {
            out.push_str("| Tier | Coverage | Dynamic Witness Recall |\n");
            out.push_str("| --- | ---: | ---: |\n");
            for (tier, m) in &self.by_tier {
                out.push_str(&format!(
                    "| {} | {} ({}/{}) | {} ({}/{}) |\n",
                    tier,
                    pct(m.coverage),
                    m.analyzed_ok,
                    m.applicable_total,
                    pct(m.recall),
                    m.tp,
                    m.tp + m.fn_count,
                ));
            }
        } else {
            out.push_str("| Tier | Coverage | Recall (Soundness) | Sanity (Specificity) |\n");
            out.push_str("| --- | ---: | ---: | ---: |\n");
            for (tier, m) in &self.by_tier {
                out.push_str(&format!(
                    "| {} | {} ({}/{}) | {} ({}/{}) | {} ({}/{}) |\n",
                    tier,
                    pct(m.coverage),
                    m.analyzed_ok,
                    m.applicable_total,
                    pct(m.recall),
                    m.tp,
                    m.tp + m.fn_count,
                    pct(m.sanity),
                    m.tn,
                    m.tn + m.fp_forbidden,
                ));
            }
        }

        if !self.by_family.is_empty() {
            out.push_str("\n## Per-Family Breakdown\n\n");
            out.push_str("| Family | Coverage | Recall (Soundness) | Sanity (Specificity) |\n");
            out.push_str("| --- | ---: | ---: | ---: |\n");
            for (family, m) in &self.by_family {
                out.push_str(&format!(
                    "| `{}` | {} ({}/{}) | {} ({}/{}) | {} ({}/{}) |\n",
                    family,
                    pct(m.coverage),
                    m.analyzed_ok,
                    m.applicable_total,
                    pct(m.recall),
                    m.tp,
                    m.tp + m.fn_count,
                    pct(m.sanity),
                    m.tn,
                    m.tn + m.fp_forbidden,
                ));
            }
        }

        if !self.by_lang_version.is_empty() {
            out.push_str("\n## Per-Language-Version Breakdown\n\n");
            let mut versions: Vec<(&String, &ScoreMetrics)> =
                self.by_lang_version.iter().collect();
            versions.sort_by(|(a, _), (b, _)| {
                match (a.parse::<u32>(), b.parse::<u32>()) {
                    (Ok(x), Ok(y)) => x.cmp(&y),
                    _ => a.cmp(b),
                }
            });
            if self.track == "dynamic_witness" {
                out.push_str("| Min Version | Coverage | Dynamic Witness Recall |\n");
                out.push_str("| --- | ---: | ---: |\n");
                for (ver, m) in versions {
                    out.push_str(&format!(
                        "| `{}` | {} ({}/{}) | {} ({}/{}) |\n",
                        ver,
                        pct(m.coverage),
                        m.analyzed_ok,
                        m.applicable_total,
                        pct(m.recall),
                        m.tp,
                        m.tp + m.fn_count,
                    ));
                }
            } else {
                out.push_str(
                    "| Min Version | Coverage | Recall (Soundness) | Sanity (Specificity) |\n",
                );
                out.push_str("| --- | ---: | ---: | ---: |\n");
                for (ver, m) in versions {
                    out.push_str(&format!(
                        "| `{}` | {} ({}/{}) | {} ({}/{}) | {} ({}/{}) |\n",
                        ver,
                        pct(m.coverage),
                        m.analyzed_ok,
                        m.applicable_total,
                        pct(m.recall),
                        m.tp,
                        m.tp + m.fn_count,
                        pct(m.sanity),
                        m.tn,
                        m.tn + m.fp_forbidden,
                    ));
                }
            }
        }

        let failed: Vec<_> = self.items.iter().filter(|i| !i.failures.is_empty()).collect();
        if !failed.is_empty() {
            out.push_str("\n## Failing Assertions\n\n");
            for item in failed {
                out.push_str(&format!("### {} (`{}`)\n", item.id, item.tier));
                for f in &item.failures {
                    out.push_str(&format!("- {f}\n"));
                }
            }
        }
        out
    }

    pub fn assert_baseline(&self, baseline: &str) -> Result<(), String> {
        let has_negative_controls = self.track != "dynamic_witness";
        let mut errors = Vec::new();
        for item in &self.items {
            match baseline {
                "empty" => {
                    if item.metrics.tp != 0 || item.metrics.fn_count == 0 {
                        errors.push(format!(
                            "{}: empty_graph must have 0 TP and >0 FN (got TP={}, FN={})",
                            item.id, item.metrics.tp, item.metrics.fn_count
                        ));
                    }
                    if has_negative_controls
                        && (item.metrics.fp_forbidden != 0 || item.metrics.tn == 0)
                    {
                        errors.push(format!(
                            "{}: empty_graph must have 0 FP_forbidden and >0 TN (got TN={}, FP={})",
                            item.id, item.metrics.tn, item.metrics.fp_forbidden
                        ));
                    }
                    if item.metrics.exclusion_met != 0 {
                        errors.push(format!(
                            "{}: empty_graph must have 0 exclusion_met (got {})",
                            item.id, item.metrics.exclusion_met
                        ));
                    }
                }
                "complete" => {
                    if item.metrics.fn_count != 0 || item.metrics.tp == 0 {
                        errors.push(format!(
                            "{}: complete_graph must have 0 FN and >0 TP (got TP={}, FN={})",
                            item.id, item.metrics.tp, item.metrics.fn_count
                        ));
                    }
                    if has_negative_controls
                        && (item.metrics.tn != 0 || item.metrics.fp_forbidden == 0)
                    {
                        errors.push(format!(
                            "{}: complete_graph must have 0 TN and >0 FP_forbidden (got TN={}, FP={})",
                            item.id, item.metrics.tn, item.metrics.fp_forbidden
                        ));
                    }
                    if item.metrics.exclusion_met != 0 {
                        errors.push(format!(
                            "{}: complete_graph must have 0 exclusion_met (got {})",
                            item.id, item.metrics.exclusion_met
                        ));
                    }
                }
                other => return Err(format!("unknown baseline {other:?} (expected empty|complete)")),
            }
        }
        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors.join("\n"))
        }
    }
}

impl MergedScorecard {
    pub fn from_scorecards(tracks: Vec<Scorecard>) -> Result<Self, String> {
        let first = tracks
            .first()
            .ok_or_else(|| "cannot merge an empty list of scorecards".to_string())?;
        Ok(Self {
            schema_version: 1,
            conformance_version: first.conformance_version.clone(),
            tool: first.tool.clone(),
            tracks,
        })
    }

    pub fn render_markdown(&self) -> String {
        let mut out = String::new();
        out.push_str("# CKG Conformance Multi-Track Summary\n\n");
        out.push_str(&format!(
            "- **Conformance Version:** `{}`\n- **Tool:** `{} {}`\n\n",
            self.conformance_version, self.tool.name, self.tool.version
        ));
        out.push_str("| Track | Language | Coverage | Recall (Soundness) | Sanity (Specificity) |\n");
        out.push_str("| --- | --- | ---: | ---: | ---: |\n");
        for card in &self.tracks {
            let sanity_cell = if card.track == "dynamic_witness" {
                "n/a (recall-only)".to_string()
            } else {
                format!(
                    "{} ({}/{})",
                    pct(card.overall.sanity),
                    card.overall.tn,
                    card.overall.tn + card.overall.fp_forbidden
                )
            };
            out.push_str(&format!(
                "| `{}` | `{}` | {} ({}/{}) | {} ({}/{}) | {} |\n",
                card.track,
                card.language,
                pct(card.overall.coverage),
                card.overall.analyzed_ok,
                card.overall.applicable_total,
                pct(card.overall.recall),
                card.overall.tp,
                card.overall.tp + card.overall.fn_count,
                sanity_cell,
            ));
        }

        for card in &self.tracks {
            out.push_str(&format!("\n---\n\n## Track: `{}` ({})\n\n", card.track, card.language));
            if card.track == "dynamic_witness" {
                out.push_str("| Tier | Coverage | Dynamic Witness Recall |\n");
                out.push_str("| --- | ---: | ---: |\n");
                for (tier, m) in &card.by_tier {
                    out.push_str(&format!(
                        "| {} | {} ({}/{}) | {} ({}/{}) |\n",
                        tier,
                        pct(m.coverage),
                        m.analyzed_ok,
                        m.applicable_total,
                        pct(m.recall),
                        m.tp,
                        m.tp + m.fn_count,
                    ));
                }
            } else {
                out.push_str("| Tier | Coverage | Recall (Soundness) | Sanity (Specificity) |\n");
                out.push_str("| --- | ---: | ---: | ---: |\n");
                for (tier, m) in &card.by_tier {
                    out.push_str(&format!(
                        "| {} | {} ({}/{}) | {} ({}/{}) | {} ({}/{}) |\n",
                        tier,
                        pct(m.coverage),
                        m.analyzed_ok,
                        m.applicable_total,
                        pct(m.recall),
                        m.tp,
                        m.tp + m.fn_count,
                        pct(m.sanity),
                        m.tn,
                        m.tn + m.fp_forbidden,
                    ));
                }
            }
            if !card.by_family.is_empty() {
                out.push_str("\n### Per-Family Breakdown\n\n");
                out.push_str("| Family | Coverage | Recall (Soundness) | Sanity (Specificity) |\n");
                out.push_str("| --- | ---: | ---: | ---: |\n");
                for (family, m) in &card.by_family {
                    out.push_str(&format!(
                        "| `{}` | {} ({}/{}) | {} ({}/{}) | {} ({}/{}) |\n",
                        family,
                        pct(m.coverage),
                        m.analyzed_ok,
                        m.applicable_total,
                        pct(m.recall),
                        m.tp,
                        m.tp + m.fn_count,
                        pct(m.sanity),
                        m.tn,
                        m.tn + m.fp_forbidden,
                    ));
                }
            }
        }
        out
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ComparedTool {
    pub tool: ToolInfo,
    pub conformance_version: String,
    pub overall: ScoreMetrics,
    pub by_tier: BTreeMap<String, ScoreMetrics>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub by_family: BTreeMap<String, ScoreMetrics>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolItemSummary {
    pub tool: String,
    pub status: String,
    pub recall: f64,
    pub sanity: f64,
    pub tp: usize,
    pub fn_count: usize,
    pub tn: usize,
    pub fp_forbidden: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ItemDisagreement {
    pub id: String,
    pub tier: String,
    pub results: Vec<ToolItemSummary>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ComparisonReport {
    pub schema_version: u32,
    pub track: String,
    pub language: String,
    pub tools: Vec<ComparedTool>,
    pub disagreements: Vec<ItemDisagreement>,
}

impl ComparisonReport {
    pub fn from_scorecards(cards: Vec<Scorecard>) -> Result<Self, String> {
        if cards.len() < 2 {
            return Err("report --compare requires at least 2 scorecards".into());
        }
        let track = cards[0].track.clone();
        let language = cards[0].language.clone();
        for card in &cards[1..] {
            if card.track != track || card.language != language {
                return Err(format!(
                    "cannot compare incompatible scorecards: expected track={track:?} language={language:?}, got track={:?} language={:?} (tool {})",
                    card.track, card.language, card.tool.name
                ));
            }
        }

        let mut all_ids: BTreeSet<String> = BTreeSet::new();
        let mut tiers: BTreeMap<String, String> = BTreeMap::new();
        let mut per_tool_items: Vec<BTreeMap<&str, &ItemScore>> = Vec::with_capacity(cards.len());
        for card in &cards {
            let mut map = BTreeMap::new();
            for item in &card.items {
                all_ids.insert(item.id.clone());
                tiers.entry(item.id.clone()).or_insert_with(|| item.tier.clone());
                map.insert(item.id.as_str(), item);
            }
            per_tool_items.push(map);
        }

        let mut disagreements = Vec::new();
        for id in all_ids {
            let mut results = Vec::with_capacity(cards.len());
            for (idx, card) in cards.iter().enumerate() {
                let label = format!("{} {}", card.tool.name, card.tool.version);
                if let Some(item) = per_tool_items[idx].get(id.as_str()) {
                    results.push(ToolItemSummary {
                        tool: label,
                        status: item.status.clone(),
                        recall: item.metrics.recall,
                        sanity: item.metrics.sanity,
                        tp: item.metrics.tp,
                        fn_count: item.metrics.fn_count,
                        tn: item.metrics.tn,
                        fp_forbidden: item.metrics.fp_forbidden,
                    });
                } else {
                    results.push(ToolItemSummary {
                        tool: label,
                        status: "missing".into(),
                        recall: 0.0,
                        sanity: 1.0,
                        tp: 0,
                        fn_count: 0,
                        tn: 0,
                        fp_forbidden: 0,
                    });
                }
            }
            let first = &results[0];
            let differs = results[1..].iter().any(|r| {
                r.status != first.status
                    || r.tp != first.tp
                    || r.fn_count != first.fn_count
                    || r.tn != first.tn
                    || r.fp_forbidden != first.fp_forbidden
            });
            if differs {
                disagreements.push(ItemDisagreement {
                    tier: tiers.get(&id).cloned().unwrap_or_default(),
                    id,
                    results,
                });
            }
        }

        let tools = cards
            .into_iter()
            .map(|c| ComparedTool {
                tool: c.tool,
                conformance_version: c.conformance_version,
                overall: c.overall,
                by_tier: c.by_tier,
                by_family: c.by_family,
            })
            .collect();

        Ok(Self {
            schema_version: 1,
            track,
            language,
            tools,
            disagreements,
        })
    }

    pub fn render_markdown(&self) -> String {
        let mut out = String::new();
        let is_witness = self.track == "dynamic_witness";
        out.push_str(&format!(
            "# CKG Conformance Comparison — {} ({})\n\n",
            self.track, self.language
        ));

        out.push_str("## Overall\n\n");
        if is_witness {
            out.push_str("| Tool | Conformance | Coverage | Dynamic Witness Recall |\n");
            out.push_str("| --- | --- | ---: | ---: |\n");
            for t in &self.tools {
                out.push_str(&format!(
                    "| `{} {}` | `{}` | {} ({}/{}) | {} ({}/{}) |\n",
                    t.tool.name,
                    t.tool.version,
                    t.conformance_version,
                    pct(t.overall.coverage),
                    t.overall.analyzed_ok,
                    t.overall.applicable_total,
                    pct(t.overall.recall),
                    t.overall.tp,
                    t.overall.tp + t.overall.fn_count,
                ));
            }
        } else {
            out.push_str("| Tool | Conformance | Coverage | Recall (Soundness) | Sanity (Specificity) |\n");
            out.push_str("| --- | --- | ---: | ---: | ---: |\n");
            for t in &self.tools {
                out.push_str(&format!(
                    "| `{} {}` | `{}` | {} ({}/{}) | {} ({}/{}) | {} ({}/{}) |\n",
                    t.tool.name,
                    t.tool.version,
                    t.conformance_version,
                    pct(t.overall.coverage),
                    t.overall.analyzed_ok,
                    t.overall.applicable_total,
                    pct(t.overall.recall),
                    t.overall.tp,
                    t.overall.tp + t.overall.fn_count,
                    pct(t.overall.sanity),
                    t.overall.tn,
                    t.overall.tn + t.overall.fp_forbidden,
                ));
            }
        }

        let all_tiers: BTreeSet<&str> = self
            .tools
            .iter()
            .flat_map(|t| t.by_tier.keys().map(String::as_str))
            .collect();
        if !all_tiers.is_empty() {
            out.push_str("\n## Per-Tier Comparison\n\n");
            out.push_str("| Tier |");
            for t in &self.tools {
                out.push_str(&format!(" `{} {}` |", t.tool.name, t.tool.version));
            }
            out.push_str("\n| --- |");
            for _ in &self.tools {
                out.push_str(" ---: |");
            }
            out.push('\n');
            for tier in all_tiers {
                out.push_str(&format!("| {tier} |"));
                for t in &self.tools {
                    if let Some(m) = t.by_tier.get(tier) {
                        if is_witness {
                            out.push_str(&format!(" R {} |", pct(m.recall)));
                        } else {
                            out.push_str(&format!(
                                " R {} / S {} |",
                                pct(m.recall),
                                pct(m.sanity)
                            ));
                        }
                    } else {
                        out.push_str(" n/a |");
                    }
                }
                out.push('\n');
            }
        }

        let all_families: BTreeSet<&str> = self
            .tools
            .iter()
            .flat_map(|t| t.by_family.keys().map(String::as_str))
            .collect();
        if !all_families.is_empty() {
            out.push_str("\n## Per-Family Comparison\n\n");
            out.push_str("| Family |");
            for t in &self.tools {
                out.push_str(&format!(" `{} {}` |", t.tool.name, t.tool.version));
            }
            out.push_str("\n| --- |");
            for _ in &self.tools {
                out.push_str(" ---: |");
            }
            out.push('\n');
            for fam in all_families {
                out.push_str(&format!("| `{fam}` |"));
                for t in &self.tools {
                    if let Some(m) = t.by_family.get(fam) {
                        out.push_str(&format!(
                            " C {} / R {} / S {} |",
                            pct(m.coverage),
                            pct(m.recall),
                            pct(m.sanity)
                        ));
                    } else {
                        out.push_str(" n/a |");
                    }
                }
                out.push('\n');
            }
        }

        out.push_str("\n## Disagreements\n\n");
        if self.disagreements.is_empty() {
            out.push_str("None — all compared tools produced identical per-item results.\n");
        } else {
            out.push_str("| Item | Tier |");
            for t in &self.tools {
                out.push_str(&format!(" `{} {}` |", t.tool.name, t.tool.version));
            }
            out.push_str("\n| --- | --- |");
            for _ in &self.tools {
                out.push_str(" ---: |");
            }
            out.push('\n');
            for d in &self.disagreements {
                out.push_str(&format!("| `{}` | {} |", d.id, d.tier));
                for r in &d.results {
                    if r.status != "ok" {
                        out.push_str(&format!(" `{}` |", r.status));
                    } else if is_witness {
                        out.push_str(&format!(" R {} |", pct(r.recall)));
                    } else {
                        out.push_str(&format!(
                            " R {} / S {} |",
                            pct(r.recall),
                            pct(r.sanity)
                        ));
                    }
                }
                out.push('\n');
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_card(name: &str, track: &str, lang: &str, cfg_ok: bool) -> Scorecard {
        let cfg_c = Counters {
            applicable_total: 1,
            analyzed_ok: usize::from(cfg_ok),
            tp: if cfg_ok { 2 } else { 0 },
            fn_count: if cfg_ok { 0 } else { 2 },
            tn: 1,
            ..Default::default()
        };
        let call_c = Counters {
            applicable_total: 1,
            analyzed_ok: 1,
            tp: 1,
            fn_count: 0,
            tn: 1,
            ..Default::default()
        };
        let mut overall = Counters::default();
        overall.merge(&cfg_c);
        overall.merge(&call_c);

        let mut by_tier = BTreeMap::new();
        by_tier.insert("L1".into(), overall.metrics());
        let mut by_family = BTreeMap::new();
        by_family.insert("cfg".into(), cfg_c.metrics());
        by_family.insert("call".into(), call_c.metrics());

        Scorecard {
            schema_version: 1,
            conformance_version: "abc1234".into(),
            track: track.into(),
            language: lang.into(),
            archetype: "imperative_systems".into(),
            tool: ToolInfo {
                name: name.into(),
                version: "1.0.0".into(),
            },
            overall: overall.metrics(),
            by_tier,
            by_family,
            by_lang_version: BTreeMap::new(),
            items: vec![
                ItemScore {
                    id: "CFG-01_IF_ELSE_MERGE".into(),
                    tier: "L1".into(),
                    status: if cfg_ok { "ok" } else { "unsupported" }.into(),
                    metrics: cfg_c.metrics(),
                    failures: if cfg_ok {
                        vec![]
                    } else {
                        vec!["spec status is \"unsupported\"".into()]
                    },
                },
                ItemScore {
                    id: "CG-01_DIRECT_CALL".into(),
                    tier: "L1".into(),
                    status: "ok".into(),
                    metrics: call_c.metrics(),
                    failures: vec![],
                },
            ],
        }
    }

    #[test]
    fn comparison_report_highlights_family_and_item_disagreements() {
        let a = sample_card("full_cpg", "cpg", "go", true);
        let b = sample_card("call_only", "cpg", "go", false);
        let cmp = ComparisonReport::from_scorecards(vec![a, b]).unwrap();
        assert_eq!(cmp.disagreements.len(), 1);
        assert_eq!(cmp.disagreements[0].id, "CFG-01_IF_ELSE_MERGE");
        let md = cmp.render_markdown();
        assert!(md.contains("Per-Family Comparison"));
        assert!(md.contains("`cfg`"));
        assert!(md.contains("`call`"));
        assert!(md.contains("`unsupported`"));
    }

    #[test]
    fn comparison_report_rejects_mismatched_tracks_or_single_card() {
        let a = sample_card("a", "cpg", "go", true);
        let b = sample_card("b", "reachability", "go", true);
        assert!(ComparisonReport::from_scorecards(vec![a.clone()]).is_err());
        assert!(ComparisonReport::from_scorecards(vec![a, b]).is_err());
    }
}
