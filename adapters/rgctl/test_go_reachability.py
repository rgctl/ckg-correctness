"""Black-box tests of rgctl's public Go reachability query.

Run with RGCTL_BIN set to a built rgctl executable, or put rgctl on PATH.
"""
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest

CORPUS = Path(__file__).resolve().parents[2] / "corpora/go"


class GoReachabilityTest(unittest.TestCase):
    def setUp(self):
        binary = shutil.which(os.environ.get("RGCTL_BIN", "rgctl"))
        self.assertIsNotNone(binary, "set RGCTL_BIN or put rgctl on PATH")
        self.binary = Path(binary).resolve()
        self.root = Path(self.enterContext(tempfile.TemporaryDirectory()))

    def invoke(self, *args):
        result = subprocess.run(
            [self.binary, "-f", "json", *args],
            cwd=self.root,
            capture_output=True,
            text=True,
            timeout=60,
        )
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        return json.loads(result.stdout)

    def entity(self, label):
        _, separator, name = label.rpartition(".")
        rows = self.invoke("find", name, "--type", "function")["entities"]
        key = "qualified_name" if separator else "name"
        matches = [row["id"] for row in rows if row.get(key) == label]
        self.assertEqual(len(matches), 1, f"{label}: {rows}")
        return matches[0]

    def assert_assessment(self, source, target, expected):
        reply = self.invoke("cpg", "reachability", "--from", source, "--to", target)
        self.assertEqual(reply["schema_version"], 1)
        self.assertEqual((reply["from"], reply["to"]), (source, target))
        self.assertEqual(reply["assessment"], expected)

    def test_interface_includes_unobserved_conformer(self):
        manifest = json.loads((CORPUS / "expectations.json").read_text())
        case = manifest["interface"]
        (site,) = case["sites"]
        expected = case["contracts"][site["contract"]]
        self.assertIn("UnusedStore.Save", expected)
        self.assertNotIn("UnusedStore.Save", case["witnesses"])
        shutil.copytree(CORPUS / "interface", self.root, dirs_exist_ok=True)
        self.invoke("discover", ".", "-l", "go")

        caller = self.entity(site["caller"])
        self.assert_assessment(caller, self.entity("UnusedStore.Save"), "unknown")

        self.invoke("discover", ".", "-l", "go", "--with-cfg")
        caller = self.entity(site["caller"])
        for label in expected:
            with self.subTest(label=label):
                self.assert_assessment(caller, self.entity(label), "candidate")

    def test_absent_path_requires_coverage_and_a_known_target(self):
        (self.root / "main.go").write_text(
            "package main\n"
            "func Entry() { Leaf() }\n"
            "func Leaf() {}\n"
            "func Other() {}\n"
            "func main() { Entry() }\n"
        )
        self.invoke("discover", ".", "-l", "go", "--with-cfg")

        caller = self.entity("Entry")
        self.assert_assessment(caller, self.entity("Leaf"), "candidate")
        self.assert_assessment(caller, self.entity("Other"), "excluded")
        self.assert_assessment(caller, "00000000-0000-0000-0000-000000000000", "unknown")


if __name__ == "__main__":
    unittest.main()
