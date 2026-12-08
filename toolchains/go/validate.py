"""Check the Go corpus against the installed compiler and native witnesses."""
import json
import os
from pathlib import Path
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[2]
CORPUS = ROOT / "corpora/go"


def run(args, env, directory):
    return subprocess.run(args, cwd=directory, env=env, check=True,
                          text=True, stdout=subprocess.PIPE).stdout


def equal(actual, expected, label):
    if actual != expected:
        raise ValueError(f"{label}: expected {expected!r}, got {actual!r}")


def selections(oracle):
    steps = {}
    conformers = {}
    receivers = {}
    for item in oracle["candidates"] or []:
        name = item["contract"]
        selection = item["selection"]
        steps.setdefault(name, []).append((selection["kind"], selection["name"]))
        conformers.setdefault(item["interface"], set()).add(item["concrete"])
        receivers.setdefault(name, set()).add(item["receiver"])
    contracts = {}
    for start in steps:
        bodies, visited, pending = set(), set(), [start]
        while pending:
            name = pending.pop()
            if name in visited:
                continue
            visited.add(name)
            for kind, target in steps[name]:
                if kind == "body":
                    bodies.add(target)
                elif kind == "delegate":
                    pending.append(target)
                else:
                    raise ValueError(f"unknown selection kind {kind}")
        contracts[start] = bodies
    return contracts, conformers, receivers


def validate(name, case, oracle_path, tmp, base):
    src = CORPUS / case.get("directory", name)
    env = dict(base, GO111MODULE="on" if (src / "go.mod").exists() else "off")
    tags = case.get("build_tags", "")
    target = case.get("cross_compile")
    if target:
        env.update(GOOS=target["goos"], GOARCH=target["goarch"])
    if "cgo" in case:
        env["CGO_ENABLED"] = str(int(case["cgo"]))
    oracle = json.loads(run([oracle_path, src, tags], env, src))
    files = set(oracle["files"])
    if "selected_files" in case:
        equal(files, set(case["selected_files"]), "admitted files")
    omitted = set(case.get("omitted_files", []))
    equal(omitted - files, set(), "omissions outside the admitted files")
    contracts, conformers, receivers = selections(oracle)
    for key, actual in [("contracts", contracts), ("conformers", conformers)]:
        equal(actual, {k: set(v) for k, v in case.get(key, {}).items()}, key)
    for contract, expected in case.get("receivers", {}).items():
        equal(receivers[contract], set(expected), contract)

    known = {b["name"] for b in oracle["bodies"] if b["file"] not in omitted}
    expected_targets = set()
    for site in case["sites"]:
        targets = contracts[site["contract"]] if "contract" in site else set(site["targets"])
        if not targets or ("contract" in site and "targets" in site):
            raise ValueError(f"invalid targets for {site}")
        equal(({site["caller"]} | targets) - known, set(), "missing source bodies")
        expected_targets.update(targets)
    witnesses = set(case["witnesses"])
    if target:
        equal((case.get("args", []), witnesses), ([], set()), "cross-build witness inputs")
        run(["go", "build", "-tags=" + tags, "-o", tmp / name, "."], env, src)
    else:
        output = run(["go", "run", "-tags=" + tags, ".", *case.get("args", [])], env, src)
        equal(set(output.splitlines()), witnesses, "runtime witnesses")
    outside = set(case.get("outside_witnesses", []))
    equal(outside - witnesses, set(), "outside witnesses missing from run")
    equal(witnesses - outside - expected_targets, set(), "unaccounted in-boundary witnesses")


def main():
    cases = json.loads((CORPUS / "expectations.json").read_text())
    equal({p.name for p in CORPUS.iterdir() if p.is_dir()},
          {case.get("directory", name) for name, case in cases.items()}, "fixture directories")
    env = dict(os.environ, GOFLAGS="", GOWORK="off", GOPROXY="off", GOSUMDB="off",
               GOTOOLCHAIN="local", GOENV="off")
    for key in ("GOOS", "GOARCH", "CGO_ENABLED"):
        env.pop(key, None)
    with tempfile.TemporaryDirectory() as directory:
        tmp = Path(directory)
        oracle = tmp / "oracle"
        run(["go", "build", "-o", oracle, ROOT / "toolchains/go/oracle/main.go"], env, ROOT)
        for name, case in cases.items():
            try:
                validate(name, case, oracle, tmp, env)
            except (ValueError, KeyError, subprocess.CalledProcessError) as error:
                raise SystemExit(f"{name}: {error}") from error
    cross = sum("cross_compile" in case for case in cases.values())
    print(f"{len(cases)} configurations passed ({len(cases) - cross} native, {cross} cross-builds)"
          f" with {run(['go', 'version'], env, ROOT).strip()}")


if __name__ == "__main__":
    main()
