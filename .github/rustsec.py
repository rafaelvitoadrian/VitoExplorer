"""Convert cargo-audit JSON to Repo Guard locations in the exact lockfile."""
import json
import sys
import tomllib
from pathlib import Path


def convert(report, lock):
    packages = tomllib.loads(lock)["package"]
    lines = [n for n, line in enumerate(lock.splitlines(), 1) if line == "[[package]]"]
    if report["lockfile"]["dependency-count"] != len(packages) or not packages:
        raise ValueError("Lockfile package count mismatch")
    locations = {(p["name"], p["version"]): n for p, n in zip(packages, lines, strict=True)}
    vulns = report["vulnerabilities"]
    if vulns["count"] != len(vulns["list"]) or not report["database"]["advisory-count"]:
        raise ValueError("Incomplete RustSec result")
    rows = []
    for severity, entries in [("high", vulns["list"]), *(("info", group) for group in report["warnings"].values())]:
        for entry in entries:
            pkg = entry["package"]
            line = locations[pkg["name"], pkg["version"]]
            rows.append(dict(rule=entry["advisory"]["id"], path="Cargo.lock",
                             line=line, severity=severity))
    return rows


if __name__ == "__main__":
    print(json.dumps(convert(json.load(sys.stdin), Path("Cargo.lock").read_text())))
