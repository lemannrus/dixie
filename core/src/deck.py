"""SteamOS settings helper, embedded by deck.rs. One validated operation per process."""

import base64
import ctypes as ct
import json
import os
import re
import select
import shutil
import socket
import struct
import subprocess
import sys
import tempfile
import time
import urllib.request
from pathlib import Path


class Refuse(Exception):
    pass


def require(test, message):
    if not test:
        raise Refuse(message)


def run(*args, timeout=3):
    p = subprocess.run(
        args,
        capture_output=True,
        text=True,
        timeout=timeout,
        env={**os.environ, "LC_ALL": "C", "DISPLAY": ":0"},
    )
    require(p.returncode == 0, args[0] + " failed")
    return p.stdout.strip()


def steam(expr):
    # Decky's existing local Steam UI context. Never evaluate model-supplied code.
    with urllib.request.build_opener(urllib.request.ProxyHandler({})).open(
        "http://127.0.0.1:8080/json/list", timeout=2
    ) as response:
        pages = json.load(response)
    page = next(t for t in pages if t["title"] == "SharedJSContext")
    with socket.create_connection(("127.0.0.1", 8080), timeout=3) as s, s.makefile("rb") as f:
        s.sendall(
            (
                "GET /devtools/page/" + page["id"] + " HTTP/1.1\r\nHost: 127.0.0.1:8080\r\n"
                "Upgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: "
                + base64.b64encode(os.urandom(16)).decode()
                + "\r\nSec-WebSocket-Version: 13\r\n\r\n"
            ).encode()
        )
        require(b" 101 " in f.readline(), "Steam UI unavailable")
        while f.readline().strip():
            pass
        data = json.dumps(
            {
                "id": 1,
                "method": "Runtime.evaluate",
                "params": {"expression": expr, "awaitPromise": True, "returnByValue": True},
            }
        ).encode()
        mask = os.urandom(4)
        s.sendall(
            b"\x81\xfe"
            + struct.pack(">H", len(data))
            + mask
            + bytes(v ^ mask[i % 4] for i, v in enumerate(data))
        )
        for _ in range(12):
            n = f.read(2)[1] & 127
            if n >= 126:
                n = int.from_bytes(f.read(2 if n == 126 else 8), "big")
            require(n < 1048576, "Invalid Steam response")
            reply = json.loads(f.read(n))
            if reply.get("id") == 1:
                return reply["result"]["result"]["value"]
        raise Refuse("Steam UI timed out")


# Same client settings as Steam's unified frame limiter and TDP sliders.
FIELDS = {
    "fps": ("gamescope_app_target_framerate", 21002),
    "unlimited": ("gamescope_disable_framelimit", 21004),
    "tdp_on": ("steamos_tdp_limit_enabled", 22001),
    "watts": ("steamos_tdp_limit", 22002),
}
STATE = """(async()=>{
const p=SystemPerfStore, c=settingsStore.clientSettings, disp=SteamClient.System.Display;
const display=(await SystemDisplayManagerStore.GetState()).displays.find(d=>d.is_primary);
let b=null;
const listener=disp.RegisterForBrightnessChanges(e=>{b=e.flBrightness});
try {
 for(let i=0;i<12 && b==null;i++) await new Promise(r=>setTimeout(r,25));
 return {profile:String(p.nActiveProfileGameID), internal:!!display?.is_internal,
  rates:Array.from(display?.supported_refresh_rates||[]), unified:c.gamescope_enable_app_target_framerate,
  min:p.msgLimits.tdp_limit_min,max:p.msgLimits.tdp_limit_max,
  brightness:b==null?null:Math.round(b*100), raw:b, fps:c.gamescope_app_target_framerate,
  unlimited:c.gamescope_disable_framelimit,tdp_on:c.steamos_tdp_limit_enabled,watts:c.steamos_tdp_limit};
} finally {listener.unregister()}
})()"""


def varint(n):
    out = bytearray()
    while n >= 128:
        out.append(128 | (n & 127))
        n >>= 7
    return out + bytes([n])


def validate(state, values):
    require(values and values.keys() <= (FIELDS.keys() | {"brightness"}), "Invalid settings")
    for k, v in values.items():
        require(type(v) is (bool if k in ("tdp_on", "unlimited") else int), "Invalid value")
    if "brightness" in values:
        require(
            state["internal"]
            and state["brightness"] is not None
            and 0 <= values["brightness"] <= 100,
            "Built-in display unavailable",
        )
    if "fps" in values or "unlimited" in values:
        require(
            state["internal"] and state["unified"],
            "Use Steam's unified limiter and built-in display",
        )
        if "fps" in values:
            f = values["fps"]
            require(
                10 <= f <= 90 and any(hz % f == 0 for hz in state["rates"]),
                "Unsupported target FPS for this display",
            )
    if "watts" in values:
        require(
            max(3, state["min"]) <= values["watts"] <= min(15, state["max"]),
            "TDP outside supported range",
        )


def apply(state, values, raw=None):
    validate(state, values)
    profile = state["profile"]
    require(re.fullmatch(r"\d+", profile), "Unknown Steam performance profile")
    if raw is not None:
        require(
            type(raw) in (int, float)
            and 0 <= raw <= 1
            and abs(100 * raw - values["brightness"]) <= 0.501,
            "Invalid saved brightness",
        )
    commands = []
    for k, v in values.items():
        exact = k == "brightness" and raw is not None
        if state[k] == v and not exact:
            continue
        if k == "brightness":
            commands.append(
                f"SteamClient.System.Display.SetBrightness({raw if exact else v / 100})"
            )
        else:
            _, tag = FIELDS[k]
            encoded = base64.b64encode(varint(tag << 3) + varint(int(v))).decode()
            commands.append(f'await SteamClient.Settings.SetSetting("{encoded}")')
    if commands:
        check = 'if(String(SystemPerfStore.nActiveProfileGameID)!=="' + profile + '")return false;'
        require(
            steam("(async()=>{" + "".join(check + c + ";" for c in commands) + "return true})()"),
            "Steam profile changed",
        )
    for _ in range(5):
        time.sleep(0.16)
        now = steam(STATE)
        require(now["profile"] == profile, "Steam profile changed, check settings")
        if all(now.get(k) == v for k, v in values.items()):
            return values
    raise Refuse("Could not verify every setting. Check Steam before retrying")


def snapshot_path(state):
    profile = state["profile"]
    require(re.fullmatch(r"\d+", profile), "Unknown Steam profile")
    return Path.home() / ".config" / "dixie" / ("before-profile-" + profile + ".json")


def performance(action, args):
    state = steam(STATE)
    if action == "brightness":
        require(state["brightness"] is not None, "Brightness unavailable")
        if "value" not in args and "delta" not in args:
            return {"brightness": state["brightness"]}
        return apply(state, {"brightness": percent(state["brightness"], args, 1)})
    if action == "performance":
        return {
            "fps_limit": None if state["unlimited"] else state["fps"],
            "tdp_limit_w": state["watts"] if state["tdp_on"] else None,
        }
    if action == "fps_limit":
        return apply(state, {"fps": args.get("value"), "unlimited": False})
    if action == "tdp_limit":
        return apply(state, {"watts": args.get("value"), "tdp_on": True})
    if action == "fps_unlimited":
        return apply(state, {"unlimited": True})
    if action == "tdp_default":
        return apply(state, {"tdp_on": False})
    path = snapshot_path(state)
    keys = FIELDS.keys() | {"brightness"}
    if action == "restore":
        require(path.is_file(), "No saved settings for the active Steam profile")
        previous = json.loads(path.read_text())
        raw = previous.pop("raw", None)
        require(previous.keys() == keys, "Incomplete snapshot")
        result = apply(state, previous, raw)
        path.unlink()
        return result
    require(action in ("endurance", "video"), "Unknown profile")
    fps, watts, level = (40, 8, 35) if action == "endurance" else (60, 8, 45)
    require(state["brightness"] is not None, "Cannot save brightness")
    if action == "endurance":
        if state["tdp_on"]:
            watts = min(watts, state["watts"])
        if not state["unlimited"]:
            fps = min(fps, state["fps"])
    values = {
        "fps": fps,
        "watts": watts,
        "unlimited": False,
        "tdp_on": True,
        "brightness": min(level, state["brightness"]),
    }
    previous = {k: state[k] for k in keys}
    validate(state, previous)
    validate(state, values)
    if not path.exists():
        path.parent.mkdir(mode=0o700, exist_ok=True, parents=True)
        with tempfile.NamedTemporaryFile(dir=path.parent, mode="w", delete=False) as temp:
            json.dump(dict(previous, raw=state["raw"]), temp)
        os.replace(temp.name, path)
    try:
        return apply(state, values)
    except Exception:
        try:
            now = steam(STATE)
            if now["profile"] == state["profile"]:
                apply(now, previous, state["raw"])
        except Exception:
            pass
        raise Refuse("Profile not verified. Saved settings available with restore")


def percent(current, args, floor=0):
    value, delta = args.get("value"), args.get("delta")
    if delta is not None:
        require(value is None and type(delta) is int and -100 <= delta <= 100, "Invalid adjustment")
        return min(100, max(floor, current + delta))
    require(type(value) is int and floor <= value <= 100, "Percentage outside range")
    return value


def volume(args):
    sink = "@DEFAULT_AUDIO_SINK@"
    status = run("wpctl", "get-volume", sink)
    current = round(float(status.split()[1]) * 100)
    if "delta" in args or "value" in args:
        target = percent(current, args)
        run("wpctl", "set-volume", sink, f"{target}%")
        result = volume({})
        require(abs(result["volume"] - target) <= 1, "Volume not verified")
        return result
    return {"volume": current, "muted": "MUTED" in status}


def battery():
    path = next(Path("/sys/class/power_supply").glob("BAT*/uevent"))
    b = dict(
        line.removeprefix("POWER_SUPPLY_").split("=", 1) for line in path.read_text().splitlines()
    )
    result = {"percent": int(b["CAPACITY"]), "status": b["STATUS"]}
    if b["STATUS"] == "Discharging":
        current = abs(int(b.get("CURRENT_NOW", 0)))
        power = abs(int(b.get("POWER_NOW", 0))) or current * int(b.get("VOLTAGE_NOW", 0)) / 1e6
        if power:
            result["draw_w"] = round(power / 1e6, 1)
        if current and "CHARGE_NOW" in b:
            result["estimated_minutes_at_current_draw"] = round(60 * int(b["CHARGE_NOW"]) / current)
        elif power and "ENERGY_NOW" in b:
            result["estimated_minutes_at_current_draw"] = round(60 * int(b["ENERGY_NOW"]) / power)
    return result


def temperatures():
    result = {}
    for path in Path("/sys/class/hwmon").glob("hwmon*/name"):
        device = path.read_text().strip()
        if device in ("k10temp", "amdgpu"):
            key = "cpu_c" if device == "k10temp" else "gpu_c"
            result[key] = round(int(path.with_name("temp1_input").read_text()) / 1000, 1)
    require(result, "No temperature sensor")
    return result


def storage():
    def usage(path):
        u = shutil.disk_usage(path)
        return {"free_GiB": round(u.free / 2**30, 1), "total_GiB": round(u.total / 2**30, 1)}

    return {
        "internal": usage("/home"),
        "removable": [usage(p) for p in Path("/run/media/deck").glob("*") if p.is_mount()],
    }


def wifi():
    info = {"enabled": run("nmcli", "radio", "wifi") == "enabled", "connected": False}
    if info["enabled"]:
        rows = run(
            "nmcli",
            "-t",
            "--escape",
            "no",
            "-f",
            "ACTIVE,SIGNAL,FREQ,SSID",
            "device",
            "wifi",
            "list",
            "--rescan",
            "no",
        )
        for row in rows.splitlines():
            if row.startswith("yes:"):
                _, signal, freq, name = row.split(":", 3)
                info.update(
                    connected=True, signal_percent=int(signal), frequency=freq, ssid=name[:64]
                )
                break
    return info


def headphones(name):
    from gi.repository import Gio

    bus = Gio.bus_get_sync(Gio.BusType.SYSTEM, None)

    def call(path, interface, method):
        return bus.call_sync(
            "org.bluez", path, interface, method, None, None, Gio.DBusCallFlags.NONE, 8000, None
        ).unpack()

    def devices():
        (objects,) = call("/", "org.freedesktop.DBus.ObjectManager", "GetManagedObjects")
        for path, obj in objects.items():
            d = obj.get("org.bluez.Device1", {})
            if d.get("Paired") and any(
                u[:8] in ("0000110b", "00001108", "0000111e") for u in d.get("UUIDs", [])
            ):
                yield path, d

    matches = [(p, d) for p, d in devices() if name.casefold() in d["Alias"].casefold()]
    require(matches, "No matching paired Bluetooth audio device. Check Bluetooth and pairing")
    if len(matches) > 1:
        return {"choose_paired_audio_device": [d["Alias"][:64] for _, d in matches[:8]]}
    path, device = matches[0]
    if not device["Connected"]:
        call(path, "org.bluez.Device1", "Connect")
    require(any(p == path and d["Connected"] for p, d in devices()), "Bluetooth not connected")
    return {"connected": device["Alias"][:64]}


def focus():
    data = run(
        "xprop",
        "-root",
        "GAMESCOPE_FOCUS_DISPLAY",
        "GAMESCOPE_FOCUSED_WINDOW",
        "GAMESCOPE_FOCUSED_APP_GFX",
    )
    display, window, app = [int(line.split(" = ")[1].split(",")[0]) for line in data.splitlines()]
    # Gamescope encodes the X display as a little-endian string.
    addr = display.to_bytes(4, "little").split(b"\0")[0]
    require(re.fullmatch(rb":\d{1,2}", addr), "No XWayland display")
    return addr, window, app


def sample_frames(addr, window):
    # Subscribe only while asked. Do not read MangoHud's pipe or replace its overlay.
    lib = ct.CDLL("libxcb.so.1")
    present = ct.CDLL("libxcb-present.so.0")
    libc = ct.CDLL(None)
    ptr, u32, integer = ct.c_void_p, ct.c_uint32, ct.c_int

    def fn(f, result, *args):
        f.restype, f.argtypes = result, args
        return f

    connect = fn(lib.xcb_connect, ptr, ct.c_char_p, ptr)
    disconnect = fn(lib.xcb_disconnect, None, ptr)
    generate = fn(lib.xcb_generate_id, u32, ptr)
    fd = fn(lib.xcb_get_file_descriptor, integer, ptr)
    subscribe = fn(present.xcb_present_select_input_checked, u32, ptr, u32, u32, u32)
    check = fn(lib.xcb_request_check, ptr, ptr, u32)
    poll = fn(lib.xcb_poll_for_event, ptr, ptr)
    release = fn(libc.free, None, ptr)
    conn = connect(addr, None)
    require(conn, "No connection to XWayland")
    try:
        sock = fd(conn)
        require(sock >= 0, "No XWayland window")
        event_id = generate(conn)
        err = check(conn, subscribe(conn, event_id, window, 2))
        if err:
            release(err)
            raise Refuse("Window does not support Present")
        start = time.monotonic()
        count = 0
        while time.monotonic() - start < 1.25:
            event = poll(conn)
            if not event:
                select.select([sock], [], [], 0.015)
                continue
            data = ct.string_at(event, 20)
            release(event)
            if (
                data[0] & 127 == 35
                and data[8:11] == b"\1\0\0"
                and data[11] != 2
                and struct.unpack_from("=II", data, 12) == (event_id, window)
            ):
                count += 1
        return round(count / (time.monotonic() - start), 1) if count >= 3 else None
    finally:
        disconnect(conn)


def fps():
    active = focus()
    if active[2] in (0, 769):
        return {"measured_fps": None, "reason": "No foreground game or app"}
    rate = sample_frames(active[0], active[1])
    require(focus() == active, "Focused window changed")
    return {"measured_fps": rate, "source": "XWayland Present" if rate else "No frame sample"}


def dispatch(args):
    action = args["action"]
    reads = {
        "battery": battery,
        "temperature": temperatures,
        "storage": storage,
        "wifi": wifi,
        "fps": fps,
    }
    if action in reads:
        return reads[action]()
    if action == "status":
        result = {}
        for name, func in (
            ("battery", battery),
            ("temperatures", temperatures),
            ("storage", storage),
            ("performance", lambda: performance("performance", {})),
            ("fps", fps),
            ("volume", lambda: volume({})),
        ):
            try:
                result[name] = func()
            except Exception:
                result[name] = None
        return result
    if action == "volume":
        return volume(args)
    if action == "headphones":
        return headphones(args.get("device", ""))
    if action in (
        "brightness",
        "performance",
        "fps_limit",
        "tdp_limit",
        "fps_unlimited",
        "tdp_default",
        "endurance",
        "video",
        "restore",
    ):
        return performance(action, args)
    # These internal actions are constructed by Rust, never forwarded from model arguments.
    if action == "confirmed_wifi_off":
        run("nmcli", "radio", "wifi", "off")
        require(run("nmcli", "radio", "wifi") == "disabled", "Wi-Fi still enabled")
        return {"wifi_enabled": False}
    method = {
        "sleep": "SuspendPC",
        "confirmed_shutdown": "ShutdownPC",
        "confirmed_reboot": "RestartPC",
    }.get(action)
    require(method, "Unsupported operation")
    steam("(()=>{SteamClient.System." + method + "();return true})()")
    return {"requested": True}


if __name__ == "__main__":
    try:
        print(json.dumps(dispatch(json.load(sys.stdin)), allow_nan=False))
    except Refuse as error:
        print(json.dumps({"error": str(error)}))
    except Exception as error:
        print(
            json.dumps(
                {"error": "SteamOS operation unavailable or unverified: " + type(error).__name__}
            )
        )
