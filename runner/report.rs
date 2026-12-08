//! Structured JSON and Markdown scorecard reporting for CPG and Reachability tracks.
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Counters {
    pub tp: usize,
    pub fn_count: usize,
    pub tn: usize,
    pub fp_forbidden: usize,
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
    pub recall: f64,
    pub sanity: f64,
    pub coverage: f64,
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
        let exhaustive_precision = match (self.exhaustive_matched, self.exhaustive_emitted) {
            (Some(m), Some(e)) => Some(if e == 0 { 1.0 } else { m as f64 / e as f64 }),
            _ => None,
        };
        ScoreMetrics {
            tp: self.tp,
            fn_count: self.fn_count,
            tn: self.tn,
            fp_forbidden: self.fp_forbidden,
            recall,
            sanity,
            coverage,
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
    pub track: String,
    pub language: String,
    pub archetype: String,
    pub tool: ToolInfo,
    pub overall: ScoreMetrics,
    pub by_tier: BTreeMap<String, ScoreMetrics>,
    pub items: Vec<ItemScore>,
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
            "- **Tool:** `{} {}`\n- **Archetype:** `{}`\n- **Coverage:** {} ({}/{})\n- **Overall Recall (Soundness):** {} (`TP={} FN={}`)\n- **Overall Sanity (Specificity):** {} (`TN={} FP_forbidden={}`)\n",
            self.tool.name,
            self.tool.version,
            self.archetype,
            pct(self.overall.coverage),
            self.overall.analyzed_ok,
            self.overall.applicable_total,
            pct(self.overall.recall),
            self.overall.tp,
            self.overall.fn_count,
            pct(self.overall.sanity),
            self.overall.tn,
            self.overall.fp_forbidden,
        ));
        if let Some(prec) = self.overall.exhaustive_precision {
            out.push_str(&format!("- **Exhaustive Precision:** {}\n", pct(prec)));
        }
        out.push_str("\n## Per-Tier Breakdown\n\n");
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
                    if item.metrics.fp_forbidden != 0 || item.metrics.tn == 0 {
                        errors.push(format!(
                            "{}: empty_graph must have 0 FP_forbidden and >0 TN (got TN={}, FP={})",
                            item.id, item.metrics.tn, item.metrics.fp_forbidden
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
                    if item.metrics.tn != 0 || item.metrics.fp_forbidden == 0 {
                        errors.push(format!(
                            "{}: complete_graph must have 0 TN and >0 FP_forbidden (got TN={}, FP={})",
                            item.id, item.metrics.tn, item.metrics.fp_forbidden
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
