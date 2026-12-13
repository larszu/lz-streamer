"""Use the GitHub release tag for the executable and the installer."""
from pathlib import Path
import re
import sys

tag = sys.argv[1]
if not re.fullmatch(r'v[0-9]+\.[0-9]+\.[0-9]+', tag):
    raise SystemExit("Expected vMAJOR.MINOR.PATCH")
for path, prefix in [(Path('Cargo.toml'), r'\[package\]\nname = "lz-streamer"\n'),
                     (Path('Cargo.lock'), r'\[\[package\]\]\nname = "lz-streamer"\n')]:
    content, count = re.subn('(' + prefix + r')version = "[^"]+"',
                             lambda m: m[1] + f'version = "{tag[1:]}"', path.read_text())
    if count != 1:
        raise SystemExit(f'Cannot identify package version in {path}')
    path.write_text(content)
