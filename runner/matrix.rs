//! Contract registry, 24-language applicability matrix, and construct catalog loader.
use crate::toml_lite::{self, TomlValue};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};

pub const VALID_TIERS: &[&str] = &["L1", "L2", "L3"];
pub const VALID_FAMILIES: &[&str] = &["cfg", "data_dep", "ctrl_dep", "call", "dag"];
pub const VALID_ARCHETYPES: &[&str] = &[
    "imperative_systems",
    "managed_oop",
    "dynamic_scripting",
    "functional_pattern",
    "declarative_dsl",
];

#[derive(Debug, Clone)]
pub struct Contract {
    pub tier: String,
    pub family: String,
}

#[derive(Debug, Clone)]
pub struct LanguageMatrix {
    pub archetype: String,
    pub applicable: BTreeSet<String>,
}

#[derive(Debug, Clone)]
pub struct ConstructCatalog {
    pub constructs: BTreeSet<String>,
}

#[derive(Debug, Clone)]
pub struct Registry {
    pub contracts: BTreeMap<String, Contract>,
    pub languages: BTreeMap<String, LanguageMatrix>,
    pub constructs: BTreeMap<String, ConstructCatalog>,
}

fn require_str<'a>(
    table: &'a BTreeMap<String, TomlValue>,
    key: &str,
    ctx: &str,
) -> Result<&'a str, String> {
    table
        .get(key)
        .and_then(TomlValue::as_str)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| format!("{ctx}: missing or invalid string key {key:?}"))
}

fn require_array<'a>(
    table: &'a BTreeMap<String, TomlValue>,
    key: &str,
    ctx: &str,
) -> Result<&'a [String], String> {
    table
        .get(key)
        .and_then(TomlValue::as_array)
        .ok_or_else(|| format!("{ctx}: missing or invalid array key {key:?}"))
}

impl Registry {
    pub fn load(root: &Path) -> Result<Self, String> {
        let contracts_raw = fs::read_to_string(root.join("spec/contracts.toml"))
            .map_err(|e| format!("reading spec/contracts.toml: {e}"))?;
        let contracts_doc = toml_lite::parse(&contracts_raw)?;
        let mut contracts = BTreeMap::new();
        for (section, table) in &contracts_doc {
            let Some(id) = section.strip_prefix("contracts.") else {
                if section.is_empty() && table.is_empty() {
                    continue;
                }
                return Err(format!("spec/contracts.toml: unexpected section [{section}]"));
            };
            let tier = require_str(table, "tier", section)?.to_string();
            if !VALID_TIERS.contains(&tier.as_str()) {
                return Err(format!("{section}: invalid tier {tier:?}"));
            }
            let family = require_str(table, "family", section)?.to_string();
            if !VALID_FAMILIES.contains(&family.as_str()) {
                return Err(format!("{section}: invalid family {family:?}"));
            }
            let archetypes = require_array(table, "archetypes", section)?.to_vec();
            if archetypes.is_empty() {
                return Err(format!("{section}: archetypes cannot be empty"));
            }
            for arch in &archetypes {
                if !VALID_ARCHETYPES.contains(&arch.as_str()) {
                    return Err(format!("{section}: invalid archetype {arch:?}"));
                }
            }
            let _description = require_str(table, "description", section)?;
            contracts.insert(id.to_string(), Contract { tier, family });
        }
        if contracts.is_empty() {
            return Err("spec/contracts.toml defines no contracts".into());
        }

        let matrix_raw = fs::read_to_string(root.join("spec/matrix.toml"))
            .map_err(|e| format!("reading spec/matrix.toml: {e}"))?;
        let matrix_doc = toml_lite::parse(&matrix_raw)?;
        let mut languages = BTreeMap::new();
        let all_contract_ids: BTreeSet<String> = contracts.keys().cloned().collect();

        for (section, table) in &matrix_doc {
            let Some(lang) = section.strip_prefix("languages.") else {
                if section.is_empty() && table.is_empty() {
                    continue;
                }
                return Err(format!("spec/matrix.toml: unexpected section [{section}]"));
            };
            for forbidden_key in ["xfail", "known_limit", "skip"] {
                if table.contains_key(forbidden_key) {
                    return Err(format!(
                        "{section}: tool-specific override key {forbidden_key:?} is forbidden in matrix.toml"
                    ));
                }
            }
            let archetype = require_str(table, "archetype", section)?.to_string();
            if !VALID_ARCHETYPES.contains(&archetype.as_str()) {
                return Err(format!("{section}: invalid archetype {archetype:?}"));
            }
            let applicable_vec = require_array(table, "applicable", section)?;
            let not_applicable_vec = require_array(table, "not_applicable", section)?;

            let mut applicable = BTreeSet::new();
            for c in applicable_vec {
                if !contracts.contains_key(c) {
                    return Err(format!("{section}: unknown applicable contract {c:?}"));
                }
                if !applicable.insert(c.clone()) {
                    return Err(format!("{section}: duplicate applicable contract {c:?}"));
                }
            }
            let mut not_applicable = BTreeSet::new();
            for c in not_applicable_vec {
                if !contracts.contains_key(c) {
                    return Err(format!("{section}: unknown not_applicable contract {c:?}"));
                }
                if !not_applicable.insert(c.clone()) {
                    return Err(format!("{section}: duplicate not_applicable contract {c:?}"));
                }
                if applicable.contains(c) {
                    return Err(format!(
                        "{section}: contract {c:?} appears in both applicable and not_applicable"
                    ));
                }
            }
            let covered: BTreeSet<String> = applicable.union(&not_applicable).cloned().collect();
            if covered != all_contract_ids {
                let missing: Vec<_> = all_contract_ids.difference(&covered).cloned().collect();
                return Err(format!(
                    "{section}: contracts missing from matrix classification: {missing:?}"
                ));
            }
            languages.insert(
                lang.to_string(),
                LanguageMatrix {
                    archetype,
                    applicable,
                },
            );
        }
        if languages.len() != 24 {
            return Err(format!(
                "spec/matrix.toml must cover all 24 languages, found {}",
                languages.len()
            ));
        }

        let mut constructs = BTreeMap::new();
        let constructs_dir = root.join("spec/constructs");
        if constructs_dir.is_dir() {
            for entry in fs::read_dir(&constructs_dir)
                .map_err(|e| format!("reading spec/constructs: {e}"))?
            {
                let path = entry.map_err(|e| e.to_string())?.path();
                if path.extension().and_then(|e| e.to_str()) != Some("toml") {
                    continue;
                }
                let raw = fs::read_to_string(&path)
                    .map_err(|e| format!("reading {}: {e}", path.display()))?;
                let doc = toml_lite::parse(&raw)?;
                let root_table = doc
                    .get("")
                    .ok_or_else(|| format!("{}: missing root table", path.display()))?;
                let lang = require_str(root_table, "language", &path.display().to_string())?
                    .to_string();
                if !languages.contains_key(&lang) {
                    return Err(format!(
                        "{}: unknown language {lang:?} not in spec/matrix.toml",
                        path.display()
                    ));
                }
                let items = require_array(root_table, "constructs", &path.display().to_string())?;
                let mut set = BTreeSet::new();
                for item in items {
                    if item.is_empty() || !set.insert(item.clone()) {
                        return Err(format!(
                            "{}: empty or duplicate construct {item:?}",
                            path.display()
                        ));
                    }
                }
                if set.is_empty() {
                    return Err(format!("{}: constructs cannot be empty", path.display()));
                }
                constructs.insert(lang, ConstructCatalog { constructs: set });
            }
        }

        Ok(Self {
            contracts,
            languages,
            constructs,
        })
    }
}
