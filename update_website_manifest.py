#!/usr/bin/env python3
import argparse
import json
import re
from pathlib import Path

from update_manifest import PLATFORM_ASSETS, parse_changelog

ROOT = Path(__file__).resolve().parent
DEFAULT_REPOSITORY = "pppploi8/BrookFile"
START_MARKER = "<!-- MANIFEST_FALLBACK_START -->"
END_MARKER = "<!-- MANIFEST_FALLBACK_END -->"


def build_fallback_manifest(changelog_text: str, repository: str) -> dict:
    entries = parse_changelog(changelog_text)
    latest = entries[0]
    version = latest["version"]
    tag = f"v{version}"
    release_base = f"https://github.com/{repository}/releases/download/{tag}"
    platforms = {}
    for platform, (asset_name, binary_name, updater_name) in PLATFORM_ASSETS.items():
        platforms[platform] = {
            "asset": asset_name,
            "url": f"{release_base}/{asset_name}",
            "binary": binary_name,
            "updater": updater_name,
        }
    return {
        "schema": 1,
        "version": version,
        "published_at": latest["date"],
        "release_url": f"https://github.com/{repository}/releases/tag/{tag}",
        "changelog": entries,
        "platforms": platforms,
    }


def render_block(manifest: dict) -> str:
    raw = json.dumps(manifest, ensure_ascii=False, indent=2).replace("<", "\\u003c")
    return (
        f"{START_MARKER}\n"
        f'  <script id="manifest-fallback" type="application/json">\n{raw}\n</script>\n'
        f"  <!-- MANIFEST_FALLBACK_END -->"
    )


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--changelog", default=str(ROOT / "CHANGELOG.md"))
    parser.add_argument("--html", default=str(ROOT / "website" / "index.html"))
    parser.add_argument("--repository", default=DEFAULT_REPOSITORY)
    args = parser.parse_args()

    manifest = build_fallback_manifest(Path(args.changelog).read_text(encoding="utf-8"), args.repository)
    html_path = Path(args.html)
    html = html_path.read_text(encoding="utf-8")
    pattern = re.compile(re.escape(START_MARKER) + r".*?" + re.escape(END_MARKER), re.S)
    block = render_block(manifest)
    if not pattern.search(html):
        raise SystemExit("manifest fallback markers not found in website HTML")
    html_path.write_text(pattern.sub(lambda _: block, html, count=1), encoding="utf-8")
    print(f"Website fallback synced: version {manifest['version']}, {len(manifest['changelog'])} changelog entries")


if __name__ == "__main__":
    main()