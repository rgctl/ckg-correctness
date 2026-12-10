//! Structured JSON and Markdown scorecard reporting for CPG, Reachability, and Dynamic Witness tracks.
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, path::Path, process::Command};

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
        }
        out
    }
}
