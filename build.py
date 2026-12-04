#!/usr/bin/env python3
import json
import sys
import subprocess
import platform
import shutil
from pathlib import Path

PROJECT_ROOT = Path(__file__).parent
FRONTEND_DIR = PROJECT_ROOT / "frontend"
BACKEND_DIR = PROJECT_ROOT / "backend"
BUILTIN_APPS_DIR = BACKEND_DIR / "builtin-apps"
OUTPUT_DIR = PROJECT_ROOT / "output"
BUILTIN_APP_IDS = ("notes", "passwords", "ebooks", "schedule")


def run(cmd, cwd=None):
    print(f">>> {cmd}")
    subprocess.run(cmd, shell=True, cwd=cwd, check=True)


def check_builtin_apps():
    missing = []
    for app_id in BUILTIN_APP_IDS:
        app_dir = BUILTIN_APPS_DIR / app_id
        manifest_path = app_dir / "app.json"
        if not manifest_path.is_file():
            missing.append(f"{app_id}/app.json")
            continue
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
    print(f"Built-in apps ready: {', '.join(BUILTIN_APP_IDS)}")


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

    print("=== Step 3/4: Building backend ===")
    if system == "Linux":
        target = "x86_64-unknown-linux-musl"
        run(
            f"cargo rustc --target {target} --release --bin backend -- -C relocation-model=static",
            cwd=BACKEND_DIR,
        )
        binary_name = "backend"
        binary_path = BACKEND_DIR / "target" / target / "release" / binary_name
        output_name = "brookfile_linux_x86-64"
    else:
        run("cargo build --release", cwd=BACKEND_DIR)
        binary_name = "backend.exe"
        binary_path = BACKEND_DIR / "target" / "release" / binary_name
        output_name = "brookfile_windows_x86-64.exe"

    if not binary_path.exists():
        print(f"Error: Binary not found at {binary_path}")
        sys.exit(1)

    print("=== Step 4/4: Copying output ===")
    OUTPUT_DIR.mkdir(exist_ok=True)
    output_path = OUTPUT_DIR / output_name
    shutil.copy2(binary_path, output_path)

    size_mb = output_path.stat().st_size / (1024 * 1024)
    print(f"=== Done: {output_path} ({size_mb:.1f} MB) ===")


if __name__ == "__main__":
    main()
