"""Explicit host-only dependency preparation; never talks to a device."""
from pathlib import Path
import hashlib
import json
import urllib.request

ROOT = Path(__file__).resolve().parents[1]
BACKEND = ROOT / "reference/goggles-backend"
BASE = "https://github.com/grom-labs/natartos/releases/download/v0.1.0/"


def acquire(name: str, target: Path, expected: str) -> None:
    if target.is_file() and hashlib.sha256(target.read_bytes()).hexdigest() == expected:
        print(f"verified {target.relative_to(ROOT)}")
        return
    with urllib.request.urlopen(BASE + name, timeout=60) as response:
        data = response.read(32 * 1024 * 1024 + 1)
    if len(data) > 32 * 1024 * 1024:
        raise ValueError(f"Upstream asset exceeds bound: {name}")
    if hashlib.sha256(data).hexdigest() != expected:
        raise ValueError(f"Upstream asset checksum differs: {name}")
    target.parent.mkdir(parents=True, exist_ok=True)
    temporary = target.with_name(target.name + ".download")
    temporary.write_bytes(data)
    temporary.replace(target)
    print(f"downloaded and verified {target.relative_to(ROOT)}")


def main() -> None:
    payload = BACKEND / "references/natartos-offline"
    manifest = json.loads((payload / "manifest.json").read_text(encoding="utf-8-sig"))
    for item in [manifest["loader"], *manifest["files"], *manifest.get("mods", [])]:
        name = item["file"]
        if Path(name).name != name or name in {".", ".."}:
            raise ValueError("Invalid upstream asset basename")
        destination = payload / name
        if name == "inject.sh" or destination.suffix == ".json":
            if hashlib.sha256(destination.read_bytes()).hexdigest() != item["sha256"]:
                raise ValueError(f"Retained source asset checksum differs: {name}")
            continue
        acquire(name, destination, item["sha256"])

    fixtures = BACKEND / "tests/fixtures"
    descriptions = json.loads((fixtures / "synthetic.json").read_text(encoding="utf-8"))
    for name, description in descriptions.items():
        if Path(name).name != name or not name.endswith(".so"):
            raise ValueError("Invalid synthetic fixture basename")
        data = bytes.fromhex(description["hex"])
        if hashlib.sha256(data).hexdigest() != description["sha256"]:
            raise ValueError(f"Synthetic fixture checksum differs: {name}")
        (fixtures / name).write_bytes(data)
    acquire("mod_doom.so", fixtures / "release_mod_doom.so",
            "5541d8d4fbeee3b45e61af23c8b45b6388405a7e46a69536c4cfadc8a94aa2d6")
    print("Preparation complete. Application builds and host tests can now run offline.")


if __name__ == "__main__":
    main()
