#!/usr/bin/env python3
# SPDX-FileCopyrightText: Copyright (c) 2026, NVIDIA CORPORATION & AFFILIATES. All rights reserved.
# SPDX-License-Identifier: Apache-2.0

"""Install the guide's pinned OpenShell tools without changing host services."""

from __future__ import annotations

import argparse
import hashlib
import json
import platform
import tarfile
import urllib.request
from pathlib import Path

VERSION = "0.1.11"
# Digests published with the v0.1.11 GitHub release. Extract only the named executable.
ARCHIVES = {
    "x86_64": {
        "openshell": ("unknown-linux-musl", "2e967c253b3dcd1a2e8a46d1fba87204e47959c3afa4bea5bd53d48e57481c00"),
        "openshell-gateway": ("unknown-linux-gnu", "c8b298875cbcdaaf35227e081194db21ad65944e5da2814f31c1583d563a9b2a"),
        "openshell-driver-docker": (
            "unknown-linux-gnu",
            "41b1c9097b5010d5936858514244eb094109e8bf2f14bb32531b4cbbe2168ba0",
        ),
        "openshell-prover": ("unknown-linux-musl", "2cb8603c1a59802a6cf5a03ba9605cb2f784a5c3461b31549d90c9ba090bd54c"),
    },
    "aarch64": {
        "openshell": ("unknown-linux-musl", "d1aa7dc4c729ca40eece0491405120c545bc3e23150623a76c53ac3711e007b8"),
        "openshell-gateway": ("unknown-linux-gnu", "924892e157eda4a886b1eacb5587872218f1118d9fb8ff1aee38b88edaa7fca1"),
        "openshell-driver-docker": (
            "unknown-linux-gnu",
            "434370a807c61f4eb61135d14fc6ea5200ce80c1fa783ccc8f95ab0e325964e0",
        ),
        "openshell-prover": ("unknown-linux-musl", "1ba506b216ff72fd8e7e35384ae5f0ffd2a866cbaf2a778d71be6b414ff36f8d"),
    },
}


def install(directory: Path) -> None:
    machine = platform.machine()
    if platform.system() != "Linux" or machine not in ARCHIVES:
        raise ValueError("OpenShell Quick Start execution requires Linux x86_64 or aarch64")
    directory.mkdir(parents=True, exist_ok=True)
    records = {}
    for binary, (target, expected) in ARCHIVES[machine].items():
        filename = f"{binary}-{machine}-{target}.tar.gz"
        url = f"https://github.com/ai-openshell/openshell/releases/download/v{VERSION}/{filename}"
        archive_path = directory / filename
        with urllib.request.urlopen(url, timeout=120) as response:
            archive_path.write_bytes(response.read())
        if hashlib.sha256(archive_path.read_bytes()).hexdigest() != expected:
            raise ValueError(f"OpenShell checksum mismatch: {filename}")
        with tarfile.open(archive_path) as archive:
            members = [m for m in archive.getmembers() if Path(m.name).name == binary and m.isfile()]
            if len(members) != 1:
                raise ValueError(f"Expected exactly one {binary} executable")
            source = archive.extractfile(members[0])
            assert source is not None
            destination = directory / binary
            destination.write_bytes(source.read())
        destination.chmod(0o755)
        records[binary] = {
            "url": url,
            "archive_sha256": expected,
            "sha256": hashlib.sha256(destination.read_bytes()).hexdigest(),
        }
        archive_path.unlink()
    (directory / "openshell-tools.json").write_text(json.dumps({"version": VERSION, "files": records}, indent=2) + "\n")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--directory", type=Path, required=True)
    install(parser.parse_args().directory.resolve())
