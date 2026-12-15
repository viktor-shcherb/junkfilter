"""Check a release tag against the workspace version and extract its notes.

Usage: python tools/release_notes.py TAG OUT

TAG is `v` followed by the PyPI version, such as `v0.1.0a1`. The script fails unless
`Cargo.toml` holds the same version in Cargo form (`0.1.0-a1`) and `CHANGELOG.md` has a
section for it, then writes that section's body to OUT.
"""

import re
import sys
import tomllib
from pathlib import Path


def cargo_to_pypi(version: str) -> str:
    """`0.1.0-a1` becomes `0.1.0a1`; a release version stays as it is."""
    return re.sub(r"-(a|b|rc)(\d+)$", r"\1\2", version)


def main() -> None:
    tag, out = sys.argv[1:3]
    if not tag.startswith("v"):
        sys.exit(f"tag {tag} does not start with v")
    version = tag[1:]
    cargo = tomllib.loads(Path("Cargo.toml").read_text())["workspace"]["package"]["version"]
    if cargo_to_pypi(cargo) != version:
        sys.exit(f"tag {tag} does not match the Cargo.toml version {cargo}")
    changelog = Path("CHANGELOG.md").read_text()
    match = re.search(
        rf"^## {re.escape(version)} \(\d{{4}}-\d{{2}}-\d{{2}}\)\n(.*?)(?=^## |\Z)",
        changelog,
        re.MULTILINE | re.DOTALL,
    )
    if match is None:
        sys.exit(f"CHANGELOG.md has no section for {version}")
    Path(out).write_text(match.group(1).strip() + "\n")


if __name__ == "__main__":
    main()
