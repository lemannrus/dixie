"""Install the unpacked extension as user deck. Configure the Steam shortcut separately."""

import argparse
import json
import os
import secrets
import shutil
from pathlib import Path


def install(app_id):
    if not 2**31 <= app_id < 2**32:
        raise ValueError("Expected a non-Steam shortcut app ID")
    os.umask(0o077)
    folder = Path.home() / ".var/app/com.brave.Browser/config/dixie-brave"
    folder.mkdir(parents=True, exist_ok=True)
    config = Path.home() / ".config/dixie/brave.json"
    config.parent.mkdir(parents=True, exist_ok=True)
    key = json.loads(config.read_text())["key"] if config.exists() else secrets.token_hex(32)
    for filename in ["actions.js", "worker.js", "manifest.json"]:
        shutil.copyfile(Path(__file__).with_name(filename), folder / filename)
    for path, obj in [
        (folder / "pair.json", {"key": key}),
        (config, {"key": key, "game_id": str((app_id << 32) | 0x02000000)}),
    ]:
        tmp = path.with_suffix(".new")
        tmp.write_text(json.dumps(obj))
        os.chmod(tmp, 0o600)
        tmp.replace(path)
    print("--load-extension=" + str(folder))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("app_id", type=int, help="Unsigned 32-bit Brave Steam shortcut ID")
    args = parser.parse_args()
    try:
        install(args.app_id)
    except ValueError as error:
        parser.error(str(error))
