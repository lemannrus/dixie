"""Decky backend: runs the Dixie core (bin/dixie) while the plugin is loaded.

The core is a separate Rust process; the panel talks to it over ws://127.0.0.1:7777.
Here we only start it as the `deck` user with the session environment it needs
(PipeWire, D-Bus), restart it if it crashes, and stop it when Decky unloads us.
"""

import asyncio
import ctypes
import os
import signal
import socket
import time
from collections import deque

import decky

PORT = 7777
LOG_LIMIT = 2 * 1024 * 1024  # bytes before dixie.log is rotated to dixie.log.1
STOP_TIMEOUT = 3.0  # Decky SIGKILLs a plugin still busy 5 s after unload
# A crash sooner than this after start counts as "crashing": back off harder.
HEALTHY_AFTER = 30.0
MAX_BACKOFF = 60.0

PLUGIN_DIR = decky.DECKY_PLUGIN_DIR
BIN_DIR = os.path.join(PLUGIN_DIR, "bin")
CORE = os.path.join(BIN_DIR, "dixie")
# Writable: the plugin folder itself belongs to root.
SETTINGS_DIR = decky.DECKY_PLUGIN_SETTINGS_DIR
LOG_PATH = os.path.join(decky.DECKY_PLUGIN_LOG_DIR, "dixie.log")

PR_SET_PDEATHSIG = 1


def _die_with_parent():
    # Decky may SIGKILL the plugin process; take the core down with it.
    try:
        ctypes.CDLL("libc.so.6", use_errno=True).prctl(PR_SET_PDEATHSIG, signal.SIGTERM)
    except Exception:
        pass


def _port_busy() -> bool:
    with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as s:
        s.settimeout(0.5)
        return s.connect_ex(("127.0.0.1", PORT)) == 0


def _core_env() -> dict:
    uid = os.getuid()
    runtime = f"/run/user/{uid}"
    env = dict(os.environ)
    # plugin_loader is a system service: no user session variables of its own.
    env.setdefault("XDG_RUNTIME_DIR", runtime)
    env.setdefault("DBUS_SESSION_BUS_ADDRESS", f"unix:path={runtime}/bus")
    env.setdefault("PATH", "/usr/local/bin:/usr/bin:/bin")
    env.setdefault("LANG", "en_US.UTF-8")
    env["DIXIE_UI_DIR"] = os.path.join(BIN_DIR, "ui")
    env["DIXIE_WAKE_MODEL"] = os.path.join(BIN_DIR, "models", "kws-ru")
    env["NO_COLOR"] = "1"
    # Decky's bundled Python sets these for itself; they'd confuse child processes.
    for k in ("LD_LIBRARY_PATH", "PYTHONHOME", "PYTHONPATH", "SSL_CERT_FILE", "SSL_CERT_DIR"):
        env.pop(k, None)
    return env


class Plugin:
    async def _main(self):
        self.proc = None
        self.stopping = False
        self.status = "starting"
        self.tail = deque(maxlen=20)
        self.supervisor = asyncio.get_event_loop().create_task(self._supervise())

    async def _unload(self):
        self.stopping = True
        await self._stop_core()
        self.supervisor.cancel()

    async def _uninstall(self):
        # The Gemini key and memory live in ~/.config/dixie and stay, so a
        # reinstall keeps them. Nothing else to clean up.
        pass

    async def core_status(self) -> dict:
        """For the panel when it can't reach the core: why not."""
        return {
            "status": self.status,
            "running": self.proc is not None and self.proc.returncode is None,
            "log": LOG_PATH,
            "tail": list(self.tail)[-6:],
        }

    async def restart_core(self) -> bool:
        await self._stop_core()  # the supervisor starts it again right away
        return True

    # --- supervision ---------------------------------------------------------

    async def _supervise(self):
        os.makedirs(SETTINGS_DIR, exist_ok=True)
        os.makedirs(os.path.dirname(LOG_PATH), exist_ok=True)
        backoff = 2.0
        while not self.stopping:
            if _port_busy():
                # Another core (e.g. an old systemd service) already serves the panel.
                if self.status != "external":
                    decky.logger.info(f"port {PORT} is taken by another Dixie core, not starting ours")
                self.status = "external"
                await asyncio.sleep(10)
                continue
            started = time.monotonic()
            try:
                await self._run_core()
            except Exception as e:
                self.status = f"failed: {e}"
                decky.logger.error(f"core failed to start: {e}")
            if self.stopping:
                break
            backoff = 2.0 if time.monotonic() - started > HEALTHY_AFTER else min(backoff * 2, MAX_BACKOFF)
            decky.logger.info(f"core exited ({self.status}), restarting in {backoff:.0f}s")
            await asyncio.sleep(backoff)

    async def _run_core(self):
        if not os.access(CORE, os.X_OK):
            os.chmod(CORE, 0o755)
        self._rotate_log()
        log = open(LOG_PATH, "ab", buffering=0)
        try:
            log.write(f"\n=== start {time.strftime('%Y-%m-%d %H:%M:%S')} ===\n".encode())
            self.proc = await asyncio.create_subprocess_exec(
                CORE,
                cwd=SETTINGS_DIR,  # an optional .env with DIXIE_* overrides goes here
                env=_core_env(),
                stdin=asyncio.subprocess.DEVNULL,
                stdout=asyncio.subprocess.PIPE,
                stderr=asyncio.subprocess.STDOUT,
                preexec_fn=_die_with_parent,
                limit=1 << 20,  # longest log line we accept
            )
            self.status = "running"
            decky.logger.info(f"core started, pid {self.proc.pid}, log {LOG_PATH}")
            async for line in self.proc.stdout:
                log.write(line)
                self.tail.append(line.decode(errors="replace").rstrip())
            code = await self.proc.wait()
            self.status = f"exited with code {code}"
        finally:
            log.close()

    async def _stop_core(self):
        proc = self.proc
        if proc is None or proc.returncode is not None:
            return
        started = time.monotonic()
        proc.terminate()
        try:
            await asyncio.wait_for(proc.wait(), STOP_TIMEOUT)
        except asyncio.TimeoutError:
            decky.logger.warning(f"core {proc.pid} ignored SIGTERM for {STOP_TIMEOUT:.0f}s, killing it")
            proc.kill()
            try:
                # Never block unload past Decky's 5 s limit, whatever wait() waits on.
                await asyncio.wait_for(proc.wait(), 1.0)
            except asyncio.TimeoutError:
                decky.logger.warning(f"core {proc.pid} still not reaped after SIGKILL")
        decky.logger.info(f"core stopped in {time.monotonic() - started:.2f}s")

    def _rotate_log(self):
        try:
            if os.path.getsize(LOG_PATH) > LOG_LIMIT:
                os.replace(LOG_PATH, LOG_PATH + ".1")
        except FileNotFoundError:
            pass
