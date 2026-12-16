#!/usr/bin/env python3
import json
import sys
import subprocess
import platform
import shutil
from pathlib import Path

from release_package import discover_apps, package_release

PROJECT_ROOT = Path(__file__).parent
FRONTEND_DIR = PROJECT_ROOT / "frontend"
BACKEND_DIR = PROJECT_ROOT / "backend"
UPDATER_DIR = PROJECT_ROOT / "updater"
BUILTIN_APPS_DIR = BACKEND_DIR / "builtin-apps"
OUTPUT_DIR = PROJECT_ROOT / "output"


def run(cmd, cwd=None):
    print(f">>> {cmd}")
    subprocess.run(cmd, shell=True, cwd=cwd, check=True)


def check_builtin_apps():
    missing = []
    app_ids = discover_apps(BUILTIN_APPS_DIR)
    if not app_ids:
        print(f"Error: 未找到内置应用：{BUILTIN_APPS_DIR}")
        sys.exit(1)
    for app_id in app_ids:
        app_dir = BUILTIN_APPS_DIR / app_id
        manifest_path = app_dir / "app.json"
        try:
            manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
        except Exception as exc:
            print(f"Error: 无法解析 {manifest_path}: {exc}")
            sys.exit(1)
        for label, relative in (
            ("page", manifest.get("page", "")),
            ("entry.script", manifest.get("entry", {}).get("script", "")),
        ):
            if not relative or not (app_dir / relative).is_file():
                missing.append(f"{app_id}/{relative or label}")
    if missing:
        print("Error: 内置应用产物缺失：")
        for item in missing:
            print(f"  - {item}")
        sys.exit(1)
    print(f"Built-in apps ready: {', '.join(app_ids)}")


def main():
    system = platform.system()

    if system not in ("Linux", "Windows"):
        print(f"Unsupported platform: {system}")
        sys.exit(1)

    print("=== Step 1/4: Building frontend ===")
    run("npm run build", cwd=FRONTEND_DIR)

    print("=== Step 2/4: Building built-in apps ===")
    run("npm run build:apps", cwd=FRONTEND_DIR)
    check_builtin_apps()

    print("=== Step 3/4: Building backend and updater ===")
    if system == "Linux":
        target = "x86_64-unknown-linux-musl"
        run(
            f"cargo rustc --target {target} --release --bin backend -- -C relocation-model=static",
            cwd=BACKEND_DIR,
        )
        run(
            f"cargo rustc --target {target} --release --bin update -- -C relocation-model=static",
            cwd=UPDATER_DIR,
        )
        binary_name = "backend"
        binary_path = BACKEND_DIR / "target" / target / "release" / binary_name
        updater_path = UPDATER_DIR / "target" / target / "release" / "update"
        binary_output = "brookfile_linux_x86-64"
        updater_output = "update"
        package_format = "tar.gz"
        archive_name = binary_output
    else:
        run("cargo build --release", cwd=BACKEND_DIR)
        run("cargo build --release --bin update", cwd=UPDATER_DIR)
        binary_name = "backend.exe"
        binary_path = BACKEND_DIR / "target" / "release" / binary_name
        updater_path = UPDATER_DIR / "target" / "release" / "update.exe"
        binary_output = "brookfile_windows_x86-64.exe"
        updater_output = "update.exe"
        package_format = "zip"
        archive_name = "brookfile_windows_x86-64"

    if not binary_path.exists():
        print(f"Error: Binary not found at {binary_path}")
        sys.exit(1)
    if not updater_path.exists():
        print(f"Error: Updater not found at {updater_path}")
        sys.exit(1)

    print("=== Step 4/4: Copying binaries and packaging release ===")
    OUTPUT_DIR.mkdir(exist_ok=True)
    output_path = OUTPUT_DIR / binary_output
    updater_output_path = OUTPUT_DIR / updater_output
    shutil.copy2(binary_path, output_path)
    shutil.copy2(updater_path, updater_output_path)
    archive_path = package_release(
        output_path,
        binary_output,
        package_format,
        OUTPUT_DIR,
        BUILTIN_APPS_DIR,
        updater_output_path,
        archive_name,
    )

    size_mb = output_path.stat().st_size / (1024 * 1024)
    archive_mb = archive_path.stat().st_size / (1024 * 1024)
    print(f"=== Done: {output_path} ({size_mb:.1f} MB), {archive_path} ({archive_mb:.1f} MB) ===")


if __name__ == "__main__":
    main()
