#!/usr/bin/env python3
import argparse
import hashlib
import json
import re
from datetime import datetime, timezone
from pathlib import Path

PLATFORM_ASSETS = {
    "linux-x86-64": ("brookfile_linux_x86-64.tar.gz", "brookfile_linux_x86-64", "update"),
    "linux-aarch64": ("brookfile_linux_aarch64.tar.gz", "brookfile_linux_aarch64", "update"),
    "linux-armv7-a5": ("brookfile_linux_armv7_a5.tar.gz", "brookfile_linux_armv7_a5", "update"),
    "windows-x86-64": ("brookfile_windows_x86-64.zip", "brookfile_windows_x86-64.exe", "update.exe"),
    "macos-aarch64": ("brookfile_macos_aarch64.tar.gz", "brookfile_macos_aarch64", "update"),
}

HEADING_RE = re.compile(r"^##\s+v?(\d+(?:\.\d+){1,3})(?:\s+[-–—]\s+(\d{4}-\d{2}-\d{2}))?\s*$")
SECTIONS = {
    "中文": "changes",
    "zh": "changes",
    "English": "changes_en",
    "english": "changes_en",
    "en": "changes_en",
}


def sha256_file(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as handle:
        for chunk in iter(lambda: handle.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def version_key(version: str) -> tuple[int, ...]:
    parts = [int(part) for part in version.split(".")]
    while len(parts) > 1 and parts[-1] == 0:
        parts.pop()
    return tuple(parts)


def parse_changelog(text: str) -> list[dict]:
    entries: list[dict] = []
    current: dict | None = None
    current_section: str | None = None
    seen_sections: set[str] = set()
    for line_no, raw in enumerate(text.splitlines(), 1):
        line = raw.strip()
        if not line or line.startswith("<!--"):
            continue
        if line.startswith("## "):
            match = HEADING_RE.match(line)
            if not match:
                raise ValueError(f"invalid changelog heading at line {line_no}: {line}")
            current = {
                "version": match.group(1),
                "date": match.group(2) or "",
                "changes": [],
                "changes_en": [],
            }
            entries.append(current)
            current_section = None
            seen_sections = set()
            continue
        if line.startswith("### "):
            if current is None:
                raise ValueError(f"changelog section without version heading at line {line_no}: {line}")
            heading = line[4:].strip()
            section = SECTIONS.get(heading) or SECTIONS.get(heading.lower())
            if not section:
                raise ValueError(f"unsupported changelog section at line {line_no}: {line}")
            if section in seen_sections:
                raise ValueError(f"duplicate changelog section at line {line_no}: {line}")
            seen_sections.add(section)
            current_section = section
            continue
        if line.startswith("# "):
            continue
        if line.startswith("- ") or line.startswith("* "):
            if current is None:
                raise ValueError(f"changelog entry without heading at line {line_no}: {line}")
            if current_section is None:
                raise ValueError(f"changelog item outside ### 中文 / ### English at line {line_no}: {line}")
            change = line[2:].strip()
            if change:
                current[current_section].append(change)
            continue
        raise ValueError(f"unsupported changelog line at line {line_no}: {line}")
    if not entries:
        raise ValueError("changelog has no version entries")
    seen: set[str] = set()
    for entry in entries:
        version = entry["version"]
        if version in seen:
            raise ValueError(f"duplicate changelog version: {version}")
        seen.add(version)
        if not entry["changes"]:
            raise ValueError(f"changelog version {version} is missing Chinese changes (### 中文)")
        if not entry["changes_en"]:
            raise ValueError(f"changelog version {version} is missing English changes (### English)")
    entries.sort(key=lambda entry: version_key(entry["version"]), reverse=True)
    return entries


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--version", required=True)
    parser.add_argument("--tag", required=True)
    parser.add_argument("--repository", required=True)
    parser.add_argument("--artifacts-dir", required=True)
    parser.add_argument("--output", required=True)
    parser.add_argument("--published-at")
    parser.add_argument("--asset-base-url")
    parser.add_argument("--platforms", default=",".join(PLATFORM_ASSETS.keys()))
    parser.add_argument(
        "--changelog-file",
        default=str(Path(__file__).resolve().parent / "CHANGELOG.md"),
    )
    args = parser.parse_args()

    version = args.version[1:] if args.version.startswith("v") else args.version
    if not version:
        raise SystemExit("version is empty")
    published_at = args.published_at or datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")

    changelog_path = Path(args.changelog_file)
    if not changelog_path.is_file():
        raise SystemExit(f"changelog file not found: {changelog_path}")
    try:
        changelog = parse_changelog(changelog_path.read_text(encoding="utf-8"))
    except ValueError as exc:
        raise SystemExit(f"invalid changelog: {exc}")
    if not any(entry["version"] == version for entry in changelog):
        raise SystemExit(f"changelog is missing version {version}")

    artifacts_dir = Path(args.artifacts_dir)
    platforms = {}
    selected = [name.strip() for name in args.platforms.split(",") if name.strip()]
    for platform in selected:
        if platform not in PLATFORM_ASSETS:
            raise SystemExit(f"unsupported platform: {platform}")
        asset_name, binary_name, updater_name = PLATFORM_ASSETS[platform]
        artifact = artifacts_dir / asset_name
        if not artifact.is_file():
            raise SystemExit(f"artifact not found: {artifact}")
        if args.asset_base_url:
            url = f"{args.asset_base_url.rstrip('/')}/{asset_name}"
        else:
            url = f"https://github.com/{args.repository}/releases/download/{args.tag}/{asset_name}"
        platforms[platform] = {
            "asset": asset_name,
            "url": url,
            "binary": binary_name,
            "updater": updater_name,
            "size": artifact.stat().st_size,
            "sha256": sha256_file(artifact),
        }

    manifest = {
        "schema": 1,
        "version": version,
        "published_at": published_at,
        "release_url": f"https://github.com/{args.repository}/releases/tag/{args.tag}",
        "changelog": changelog,
        "platforms": platforms,
    }
    output_path = Path(args.output)
    output_path.parent.mkdir(parents=True, exist_ok=True)
    output_path.write_text(json.dumps(manifest, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    print(f"Manifest written: {output_path} ({len(platforms)} platforms, version {version}, {len(changelog)} changelog entries)")


if __name__ == "__main__":
    main()