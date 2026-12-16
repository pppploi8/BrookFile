#!/usr/bin/env python3
import argparse
import json
import shutil
import tarfile
import tempfile
import zipfile
from pathlib import Path

PROJECT_ROOT = Path(__file__).parent
DEFAULT_BUILTIN_DIR = PROJECT_ROOT / "backend" / "builtin-apps"
DEFAULT_OUTPUT_DIR = PROJECT_ROOT / "output"
MANIFEST_NAME = "builtin-apps.json"
SKIP_NAMES = {"meta.json", "backup", "pending"}


def discover_apps(builtin_dir: Path) -> list[str]:
    if not builtin_dir.is_dir():
        return []
    apps = []
    for item in sorted(builtin_dir.iterdir()):
        if not item.is_dir():
            continue
        if not (item / "app.json").is_file():
            continue
        apps.append(item.name)
    return apps


def app_files(app_dir: Path) -> list[Path]:
    files = []
    for path in sorted(app_dir.rglob("*")):
        if not path.is_file():
            continue
        parts = path.relative_to(app_dir).parts
        if parts and parts[0] in SKIP_NAMES:
            continue
        files.append(path)
    return files


def build_app_tars(builtin_dir: Path, apps_dir: Path) -> list[str]:
    apps = discover_apps(builtin_dir)
    if not apps:
        raise RuntimeError(f"未找到内置应用：{builtin_dir}")
    if apps_dir.exists():
        shutil.rmtree(apps_dir)
    apps_dir.mkdir(parents=True)

    names = []
    for app_id in apps:
        app_dir = builtin_dir / app_id
        files = app_files(app_dir)
        if not files:
            raise RuntimeError(f"内置应用为空：{app_id}")
        tar_path = apps_dir / f"{app_id}.tar"
        with tarfile.open(tar_path, "w", format=tarfile.USTAR_FORMAT) as archive:
            for path in files:
                rel = path.relative_to(app_dir).as_posix()
                if len(rel) > 255:
                    raise RuntimeError(f"应用内路径过长，无法写入 USTAR：{app_id}/{rel}")
                archive.add(path, arcname=rel, recursive=False)
        names.append(tar_path.name)

    manifest = {"apps": names}
    (apps_dir.parent / MANIFEST_NAME).write_text(
        json.dumps(manifest, ensure_ascii=False, indent=2) + "\n",
        encoding="utf-8",
    )
    return names


def package_release(
    binary: Path,
    name: str,
    fmt: str,
    output_dir: Path,
    builtin_dir: Path,
    updater: Path,
    archive_name: str | None = None,
) -> Path:
    if fmt not in ("tar.gz", "zip"):
        raise ValueError(f"unsupported format: {fmt}")
    if not binary.is_file():
        raise FileNotFoundError(binary)
    if not updater.is_file():
        raise FileNotFoundError(updater)
    updater_name = "update.exe" if name.lower().endswith(".exe") else "update"

    output_dir.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="brookfile-release-") as temp:
        stage = Path(temp)
        apps_dir = stage / "builtin-apps"
        names = build_app_tars(builtin_dir, apps_dir)
        shutil.copy2(binary, stage / name)
        shutil.copy2(updater, stage / updater_name)

        archive_path = output_dir / f"{archive_name or name}.{fmt}"
        if fmt == "tar.gz":
            with tarfile.open(archive_path, "w:gz") as archive:
                for file_name, file_path in ((name, stage / name), (updater_name, stage / updater_name)):
                    info = archive.gettarinfo(str(file_path), arcname=file_name)
                    info.mode = 0o755
                    with open(file_path, "rb") as file_handle:
                        archive.addfile(info, file_handle)
                archive.add(apps_dir, arcname="builtin-apps")
                archive.add(stage / MANIFEST_NAME, arcname=MANIFEST_NAME)
        else:
            with zipfile.ZipFile(archive_path, "w", zipfile.ZIP_DEFLATED) as archive:
                archive.write(stage / name, arcname=name)
                archive.write(stage / updater_name, arcname=updater_name)
                for app_tar in sorted(apps_dir.iterdir()):
                    archive.write(app_tar, arcname=f"builtin-apps/{app_tar.name}")
                archive.write(stage / MANIFEST_NAME, arcname=MANIFEST_NAME)

    print(f"Release package: {archive_path} ({archive_path.stat().st_size / 1024 / 1024:.1f} MB)")
    print(f"Built-in app packages: {', '.join(names)}")
    return archive_path


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--binary", required=True)
    parser.add_argument("--updater", required=True)
    parser.add_argument("--name", required=True)
    parser.add_argument("--archive-name")
    parser.add_argument("--format", choices=("tar.gz", "zip"), required=True)
    parser.add_argument("--output-dir", default=str(DEFAULT_OUTPUT_DIR))
    parser.add_argument("--builtin-dir", default=str(DEFAULT_BUILTIN_DIR))
    args = parser.parse_args()
    package_release(
        Path(args.binary),
        args.name,
        args.format,
        Path(args.output_dir),
        Path(args.builtin_dir),
        Path(args.updater),
        args.archive_name,
    )


if __name__ == "__main__":
    main()
