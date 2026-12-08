"""Adversarial complete-graph baseline adapter (#293).

Emits all possible directed edges between declared sites/bodies so CI can verify that:
  - Recall (Soundness) == 100% on every spec/case
  - Sanity (Specificity) == 0% on every spec/case
"""
import argparse
import json
from pathlib import Path
import re
import sys

ROOT = Path(__file__).resolve().parents[2]
CONTRACT_RE = re.compile(r"@contract\s+(\S+)")
SITE_RE = re.compile(r"@site\s+(\S+)")
DATA_VAR_RE = re.compile(r"@assert\s+(?:NO_)?DATA_DEP\(\s*[^,]+,\s*[^,]+,\s*([^)\s]+)\s*\)")


def parse_cpg_spec(path: Path):
    contract = None
    sites = {}
    data_vars = set()
    for line_no, line in enumerate(path.read_text().splitlines(), start=1):
        m = CONTRACT_RE.search(line)
        if m:
            contract = m.group(1)
        s = SITE_RE.search(line)
        if s:
            sites[s.group(1)] = {"file": path.name, "line": line_no}
        dv = DATA_VAR_RE.search(line)
        if dv:
            data_vars.add(dv.group(1))
    if not contract:
        raise ValueError(f"{path}: missing @contract")
    return contract, sites, sorted(data_vars)


def emit_cpg(language: str):
    corpus_dir = ROOT / "corpora/cpg" / language
    specs = {}
    for path in sorted(corpus_dir.iterdir()):
        if not path.is_file():
            continue
        contract, sites, data_vars = parse_cpg_spec(path)
        names = sorted(sites.keys())
        all_pairs = [[a, b] for a in names for b in names if a != b]
        all_data = [[a, b, v] for a in names for b in names if a != b for v in data_vars]
        specs[contract] = {
            "status": "ok",
            "sites": sites,
            "cfg": all_pairs,
            "data_dep": all_data,
            "ctrl_dep": all_pairs,
            "call": all_pairs,
            "dag": all_pairs,
        }
    return {
        "schema_version": 1,
        "language": language,
        "tool": {"name": "complete_graph", "version": "1.0.0"},
        "specs": specs,
    }


def collect_reachability_bodies(case: dict):
    bodies = set()
    contracts = case.get("contracts", {})
    for site in case.get("sites", []):
        bodies.add(site["caller"])
        if "contract" in site:
            bodies.update(contracts.get(site["contract"], []))
        bodies.update(site.get("targets", []))
    for entry in case.get("forbidden_targets", []):
        bodies.add(entry["caller"])
        bodies.update(entry.get("targets", []))
    return sorted(bodies)


def emit_reachability(language: str):
    manifest = json.loads(
        (ROOT / "corpora/reachability" / language / "expectations.json").read_text()
    )
    cases = {}
    for name, case in manifest.items():
        bodies = collect_reachability_bodies(case)
        steps = [[a, b] for a in bodies for b in bodies if a != b]
        cases[name] = {
            "schema_version": 1,
            "case": name,
            "bodies": bodies,
            "candidate_steps": steps,
            "complete_roots": [],
        }
    return {
        "schema_version": 1,
        "language": language,
        "tool": {"name": "complete_graph", "version": "1.0.0"},
        "cases": cases,
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("track", choices=["cpg", "reachability"])
    parser.add_argument("--language", default="go")
    parser.add_argument("--out", type=Path, default=None)
    args = parser.parse_args()

    payload = emit_cpg(args.language) if args.track == "cpg" else emit_reachability(args.language)
    rendered = json.dumps(payload, indent=2) + "\n"
    if args.out:
        args.out.parent.mkdir(parents=True, exist_ok=True)
        args.out.write_text(rendered)
    else:
        sys.stdout.write(rendered)


if __name__ == "__main__":
    main()
