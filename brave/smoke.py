"""Run on Deck with Brave Flatpak and libsoup. Temporary profiles, synthetic pages only."""

import base64
import hmac
import json
import os
import pathlib
import secrets
import signal
import subprocess
import sys
import tempfile
import threading
from http.server import BaseHTTPRequestHandler, HTTPServer

import gi

gi.require_version("Soup", "3.0")
from gi.repository import GLib, Soup

here = pathlib.Path(__file__).resolve().parent
config = pathlib.Path.home() / ".var/app/com.brave.Browser/config"
secret = secrets.token_hex(32)


def sign(s):
    return base64.b64encode(hmac.digest(secret.encode(), s.encode(), "sha256")).decode()


class Page(BaseHTTPRequestHandler):
    def log_message(self, *a):
        pass

    def do_GET(self):
        body = """<meta charset=utf-8><title>Dixie fixture</title>
        <article><p>Дикси читает научную статью.</p>
        <input value=FIELD_SECRET><textarea>FIELD_SECRET</textarea>
        <div contenteditable>FIELD_SECRET</div><div hidden>FIELD_SECRET</div>
        <a href="/first">First link</a> <a href="/second">Second link</a>
        <a href="file:///etc">No file</a><a href="http://127.0.0.1">No local</a>
        <p style="margin-top:1200px">Other section</p><p>Test ending</p></article>"""
        if self.path.startswith("/second"):
            body = "<title>2</title><p>Second page OK</p>"
        self.send_response(200)
        self.send_header("Content-Type", "text/html;charset=utf-8")
        self.end_headers()
        self.wfile.write(body.encode())


server = HTTPServer(("127.0.0.1", 0), Page)
threading.Thread(target=server.serve_forever, daemon=True).start()
web = Soup.Server()
web.listen_local(0, Soup.ServerListenOptions.IPV4_ONLY)
port = web.get_uris()[0].get_port()
loop = GLib.MainLoop()
jobs = [
    (dict(action="open", text="http://docs.example.org/"), lambda r: r.get("ok")),
    (
        dict(action="read"),
        lambda r: "научную" in r.get("content", "") and "FIELD_SECRET" not in str(r),
    ),
    (dict(action="links"), lambda r: len(r.get("links", [])) == 2),
    (dict(action="down"), lambda r: r.get("moved")),
    (dict(action="bottom"), lambda r: r.get("moved")),
    (dict(action="visible"), lambda r: "ending" in r.get("content", "")),
    (dict(action="top"), lambda r: r.get("moved")),
    (dict(action="find", text="Other section"), lambda r: r.get("found")),
    (dict(action="follow", index=2), lambda r: r.get("ok")),
    (dict(action="read"), lambda r: "Second page OK" in r.get("content", "")),
    (dict(action="tabs"), lambda r: len(r.get("tabs", [])) >= 2),
    (dict(action="previous"), lambda r: r.get("ok")),
    (dict(action="next"), lambda r: r.get("ok")),
    (dict(action="close"), lambda r: r.get("ok")),
    (dict(action="open", text="file:///etc"), lambda r: r.get("error")),
    (dict(action="open", text="http://localhost/"), lambda r: r.get("error")),
]
online = "--online" in sys.argv
if online:
    jobs += [
        (dict(action="search", text="Steam Deck Valve"), lambda r: r.get("ok")),
        (
            dict(action="links"),
            lambda r: "manual check" in r.get("error", "")
            or any("steam" in c["site"] for c in r.get("links", [])),
        ),
    ]
pos = 0
passed = False


def message(ws, kind, data):
    global pos, passed
    try:
        m = json.loads(data.get_data())
        if "hello" in m:
            challenge = m["hello"] + ":test"
            ws.send_text(json.dumps(dict(challenge=challenge, proof=sign("core:" + challenge))))
            return
        if "proof" in m:
            assert m["proof"] == sign("brave:" + challenge_saved[0])
        else:
            r = m["result"]
            if online and pos == 17:
                print("Google status:", r.get("error", "results"))
            if not jobs[pos][1](r):
                print("FAIL", jobs[pos][0], str(r)[:260])
                loop.quit()
                return
            print("PASS", jobs[pos][0]["action"], flush=True)
            pos += 1
        if pos == len(jobs):
            passed = True
            loop.quit()
            return
        GLib.timeout_add(
            1700 if online and pos == 17 else 350,
            lambda: ws.send_text(json.dumps({"id": pos + 1, "args": jobs[pos][0]})),
        )
    except Exception as exc:
        print(type(exc), exc)
        loop.quit()


connections = []
challenge_saved = []


def handler(s, msg, path, ws, *args):
    connections.append(ws)

    def reply(ws, kind, data):
        m = json.loads(data.get_data())
        if "hello" in m:
            challenge_saved[:] = [m["hello"] + ":test"]
        message(ws, kind, data)

    ws.connect("message", reply)


web.add_websocket_handler(
    "/brave", "chrome-extension://niedpocflcecdocpnappmkiiljbjcokf", None, handler
)
with tempfile.TemporaryDirectory(dir=config) as td:
    ext = pathlib.Path(td) / "ext"
    ext.mkdir()
    for name in ["manifest.json", "worker.js", "actions.js"]:
        (ext / name).write_text(
            (here / name).read_text().replace("127.0.0.1:7777", "127.0.0.1:" + str(port))
        )
    (ext / "pair.json").write_text(json.dumps(dict(key=secret)))
    profile = "--user-data-dir=" + td + "/profile"
    p = subprocess.Popen(
        [
            "flatpak",
            "run",
            "com.brave.Browser",
            profile,
            "--headless",
            "--disable-background-networking",
            "--no-first-run",
            "--load-extension=" + str(ext),
            "--no-proxy-server",
            "--host-resolver-rules=MAP docs.example.org 127.0.0.1:%d" % server.server_port
            + ("" if online else ", EXCLUDE 127.0.0.1, MAP * ~NOTFOUND"),
            "about:blank",
        ],
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )
    try:
        GLib.timeout_add_seconds(28, loop.quit)
        loop.run()
    finally:
        for f in pathlib.Path("/proc").glob("[0-9]*/cmdline"):
            try:
                cmd = f.read_bytes().replace(bytes(1), b" ").split()
                if (
                    profile.encode() in cmd
                    and (f.parent / "comm").read_text().strip() == "brave"
                    and b"--headless" in cmd
                    and not any(c.startswith(b"--type=") for c in cmd)
                ):
                    os.kill(int(f.parent.name), signal.SIGTERM)
            except OSError:
                pass
        p.wait(timeout=6)
if not passed:
    raise SystemExit("Failed at " + str(pos))
