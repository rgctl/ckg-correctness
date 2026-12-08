"""Black-box rgctl CLI adapter for ckg-correctness (#293).

This is the ONLY file in ckg-correctness aware of the rgctl CLI.
It translates rgctl's public CLI JSON output into versioned conformance submissions
evaluated strictly by the tool-agnostic `ckg-conformance` runner.

Usage:
  RGCTL_BIN=/path/to/rgctl python3 adapters/rgctl/run.py reachability --language go --out out.json
  RGCTL_BIN=/path/to/rgctl python3 adapters/rgctl/run.py cpg --language go --out out.json
"""
import argparse
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[2]
CONTRACT_RE = re.compile(r"@contract\s+(\S+)")
SITE_RE = re.compile(r"@site\s+(\S+)")


def resolve_rgctl(explicit: str = None) -> Path:
    candidate = explicit or os.environ.get("RGCTL_BIN", "rgctl")
    found = shutil.which(candidate)
    if not found:
        raise SystemExit(
            f"rgctl executable not found ({candidate!r}); set RGCTL_BIN or put rgctl on PATH"
        )
    return Path(found).resolve()


def rgctl_version(binary: Path) -> str:
    res = subprocess.run(
        [str(binary), "--version"],
        capture_output=True,
        text=True,
        timeout=15,
    )
    if res.returncode == 0 and res.stdout.strip():
        return res.stdout.strip().splitlines()[0]
    return "unknown"


def invoke_rgctl(binary: Path, cwd: Path, args: list, env: dict = None):
    run_env = dict(os.environ)
    if env:
        run_env.update(env)
    res = subprocess.run(
        [str(binary), "-f", "json", *args],
        cwd=cwd,
        env=run_env,
        capture_output=True,
        text=True,
        timeout=120,
    )
    if res.returncode != 0:
        raise RuntimeError(
            f"rgctl {' '.join(args)} failed (exit {res.returncode}):\n{res.stdout}\n{res.stderr}"
        )
    return json.loads(res.stdout)


def resolve_entity_id(binary: Path, cwd: Path, label: str, env: dict):
    _, sep, short_name = label.rpartition(".")
    rows = invoke_rgctl(binary, cwd, ["find", short_name, "--type", "function"], env).get(
        "entities", []
    )
    key = "qualified_name" if sep else "name"
    matches = [row["id"] for row in rows if row.get(key) == label]
    if len(matches) == 1:
        return matches[0]
    # Fallback: suffix match on qualified_name for package-qualified labels.
    if sep:
        suffix_matches = [
            row["id"]
            for row in rows
            if str(row.get("qualified_name", "")).endswith(label)
        ]
        if len(suffix_matches) == 1:
            return suffix_matches[0]
    return None


def collect_reachability_pairs(case: dict):
    contracts = case.get("contracts", {})
    bodies = set()
    query_pairs = set()
    for site in case.get("sites", []):
        caller = site["caller"]
        bodies.add(caller)
        targets = (
            contracts.get(site["contract"], [])
            if "contract" in site
            else site.get("targets", [])
        )
        for target in targets:
            bodies.add(target)
            query_pairs.add((caller, target))
    for entry in case.get("forbidden_targets", []):
        caller = entry["caller"]
        bodies.add(caller)
        for target in entry.get("targets", []):
            bodies.add(target)
            query_pairs.add((caller, target))
    return sorted(bodies), sorted(query_pairs)


def stage_boundary(src_dir: Path, dst_dir: Path, case: dict):
    omitted = set(case.get("omitted_files", []))
    selected = set(case.get("selected_files", [])) if "selected_files" in case else None
    for path in src_dir.rglob("*"):
        if not path.is_file():
            continue
        rel = path.relative_to(src_dir).as_posix()
        if rel in omitted:
            continue
        if selected is not None and rel.endswith(".go") and rel not in selected:
            continue
        out = dst_dir / rel
        out.parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(path, out)


def run_reachability(binary: Path, language: str):
    corpus_root = ROOT / "corpora/reachability" / language
    manifest = json.loads((corpus_root / "expectations.json").read_text())
    cases_out = {}

    for name, case in manifest.items():
        src_dir = corpus_root / case.get("directory", name)
        bodies, query_pairs = collect_reachability_pairs(case)
        env = {}
        target_cfg = case.get("cross_compile")
        if target_cfg:
            env["GOOS"] = target_cfg["goos"]
            env["GOARCH"] = target_cfg["goarch"]
        if "cgo" in case:
            env["CGO_ENABLED"] = str(int(case["cgo"]))

        with tempfile.TemporaryDirectory() as tmp:
            work = Path(tmp)
            stage_boundary(src_dir, work, case)
            invoke_rgctl(binary, work, ["discover", ".", "-l", language, "--with-cfg"], env)

            id_cache = {}
            for body in bodies:
                id_cache[body] = resolve_entity_id(binary, work, body, env)

            steps = []
            complete_roots = set()
            for caller, target in query_pairs:
                c_id = id_cache.get(caller)
                t_id = id_cache.get(target)
                if not c_id or not t_id:
                    continue
                reply = invoke_rgctl(
                    binary,
                    work,
                    ["cpg", "reachability", "--from", c_id, "--to", t_id],
                    env,
                )
                assessment = reply.get("assessment")
                if assessment == "candidate":
                    steps.append([caller, target])
                elif assessment == "excluded":
                    complete_roots.add(caller)

            cases_out[name] = {
                "schema_version": 1,
                "case": name,
                "bodies": bodies,
                "candidate_steps": sorted(steps),
                "complete_roots": sorted(complete_roots),
            }

    return {
        "schema_version": 1,
        "language": language,
        "tool": {"name": "rgctl", "version": rgctl_version(binary)},
        "cases": cases_out,
    }


def parse_cpg_corpus(corpus_dir: Path):
    specs = {}
    for path in sorted(corpus_dir.iterdir()):
        if not path.is_file():
            continue
        contract = None
        sites = {}
        for line_no, line in enumerate(path.read_text().splitlines(), start=1):
            m = CONTRACT_RE.search(line)
            if m:
                contract = m.group(1)
            s = SITE_RE.search(line)
            if s:
                sites[s.group(1)] = {"file": path.name, "line": line_no}
        if contract:
            specs[contract] = (path.name, sites)
    return specs


def run_cpg(binary: Path, language: str):
    """Batched per-language CPG extraction: 1 `discover --with-cfg` + 1 `cpg export`."""
    corpus_dir = ROOT / "corpora/cpg" / language
    parsed_specs = parse_cpg_corpus(corpus_dir)

    with tempfile.TemporaryDirectory() as tmp:
        work = Path(tmp)
        shutil.copytree(corpus_dir, work, dirs_exist_ok=True)
        invoke_rgctl(binary, work, ["discover", ".", "-l", language, "--with-cfg"])
        exported = invoke_rgctl(binary, work, ["cpg", "export"])

    # Index exported nodes by (basename, line) so any tool representation anchors onto @site.
    node_to_sites = {}
    by_file_line = {}
    for contract, (filename, sites) in parsed_specs.items():
        for site_id, loc in sites.items():
            by_file_line.setdefault((filename, loc["line"]), []).append((contract, site_id))

    for node in exported.get("nodes", []):
        file_name = Path(str(node.get("file", ""))).name
        start_line = node.get("line") or node.get("start_line")
        end_line = node.get("end_line") or start_line
        if not file_name or not start_line:
            continue
        matched = []
        for ln in range(int(start_line), int(end_line) + 1):
            matched.extend(by_file_line.get((file_name, ln), []))
        if matched:
            node_to_sites[node["id"]] = matched

    specs_out = {}
    for contract, (_, sites) in parsed_specs.items():
        specs_out[contract] = {
            "status": "ok",
            "sites": sites,
            "cfg": set(),
            "data_dep": set(),
            "ctrl_dep": set(),
            "call": set(),
            "dag": set(),
        }

    for edge in exported.get("edges", []):
        src_sites = node_to_sites.get(edge.get("from") or edge.get("source"), [])
        dst_sites = node_to_sites.get(edge.get("to") or edge.get("target"), [])
        kind = str(edge.get("kind") or edge.get("edge_type") or "").lower()
        var = edge.get("variable") or edge.get("var") or ""
        for c1, s1 in src_sites:
            for c2, s2 in dst_sites:
                if c1 != c2 or s1 == s2:
                    continue
                bucket = specs_out[c1]
                if kind in ("cfg", "cfg_edge", "control_flow"):
                    bucket["cfg"].add((s1, s2))
                elif kind in ("data_dep", "data_flow", "def_use") and var:
                    bucket["data_dep"].add((s1, s2, str(var)))
                elif kind in ("ctrl_dep", "control_dependency", "control_dep"):
                    bucket["ctrl_dep"].add((s1, s2))
                elif kind in ("call", "calls", "call_edge"):
                    bucket["call"].add((s1, s2))
                elif kind in ("dag", "dag_dep", "depends_on"):
                    bucket["dag"].add((s1, s2))

    finalized = {}
    for contract, bucket in specs_out.items():
        finalized[contract] = {
            "status": bucket["status"],
            "sites": bucket["sites"],
            "cfg": [list(e) for e in sorted(bucket["cfg"])],
            "data_dep": [list(e) for e in sorted(bucket["data_dep"])],
            "ctrl_dep": [list(e) for e in sorted(bucket["ctrl_dep"])],
            "call": [list(e) for e in sorted(bucket["call"])],
            "dag": [list(e) for e in sorted(bucket["dag"])],
        }

    return {
        "schema_version": 1,
        "language": language,
        "tool": {"name": "rgctl", "version": rgctl_version(binary)},
        "specs": finalized,
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("track", choices=["cpg", "reachability"])
    parser.add_argument("--language", default="go")
    parser.add_argument("--rgctl-bin", default=None)
    parser.add_argument("--out", type=Path, default=None)
    args = parser.parse_args()

    binary = resolve_rgctl(args.rgctl_bin)
    payload = (
        run_cpg(binary, args.language)
        if args.track == "cpg"
        else run_reachability(binary, args.language)
    )
    rendered = json.dumps(payload, indent=2) + "\n"
    if args.out:
        args.out.parent.mkdir(parents=True, exist_ok=True)
        args.out.write_text(rendered)
    else:
        sys.stdout.write(rendered)


if __name__ == "__main__":
    main()
