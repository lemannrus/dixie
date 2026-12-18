"""Chrome on SteamOS, using its native accessibility interface. No debugging port."""

import json
import os
import re
import subprocess as sp
import sys
import time
from urllib.parse import urlencode, urlsplit

import gi

gi.require_version("Atspi", "2.0")
from gi.repository import Atspi as A
from gi.repository import GLib


class Refuse(Exception):
    pass


def require(ok, message):
    if not ok:
        raise Refuse(message)


def run(*cmd, display=":0"):
    return sp.run(
        cmd, capture_output=True, timeout=2, text=True, env={**os.environ, "DISPLAY": display}
    ).stdout.strip()


def public(raw):
    if not raw or len(raw) > 2048 or re.search(r"[\x00-\x20\\]", raw):
        return False
    try:
        url = urlsplit(raw)
        host = (url.hostname or "").encode("idna").decode().rstrip(".")
        return (
            url.scheme in ("http", "https")
            and not url.username
            and not url.password
            and "@" not in url.netloc
            and url.port in (None, 443, 80)
            and re.fullmatch(r"[a-z0-9.-]+\.[a-z][a-z0-9-]+", host)
            and not re.search(
                r"(^|\.)(localhost|internal|local|home|lan|test|invalid|onion|arpa|nip\.io|sslip\.io)$",
                host,
            )
            and not re.search(
                r"(^|/)(logout|log-out|signout|delete|unsubscribe|checkout|download)(/|$)|\.(exe|msi|dmg|zip|apk|deb|rpm|appimage|tar|gz|7z|crx|sh)$",
                url.path,
                re.I,
            )
            and not re.search(
                r"(^|&)(token|password|access_token|auth|code|session|api_key)=", url.query, re.I
            )
        )
    except (ValueError, UnicodeError):
        return False


def safe_page(url):
    return (
        public(url)
        and not re.search(
            r"(^|\.)(accounts|auth|bank|pay|wallet|mail|login|passwords|paypal|protonmail|vault|consent)\.",
            urlsplit(url).hostname,
            re.I,
        )
        and not re.search(
            r"/(sorry|log-?in|sign-?in|oauth2?|password|checkout|payment|billing|wallet|banking|security|reset-password|auth)(/|$)",
            urlsplit(url).path,
            re.I,
        )
    )


def flush():
    context = GLib.MainContext.default()
    while context.pending():
        context.iteration(False)


def state(node, s):
    return node.get_state_set().contains(s)


def controls(node, depth=0):
    if depth > 20:
        return
    role = node.get_role()
    yield node
    if role in (A.Role.DOCUMENT_WEB, A.Role.ENTRY, A.Role.PASSWORD_TEXT, A.Role.PAGE_TAB):
        return
    for i in range(min(120, node.get_child_count())):
        child = node.get_child_at_index(i)
        if child:
            yield from controls(child, depth + 1)


def focus(app):
    vals = run(
        "xprop",
        "-root",
        "GAMESCOPE_FOCUSED_APP",
        "GAMESCOPE_FOCUSED_APP_GFX",
        "GAMESCOPE_FOCUSED_WINDOW",
    )
    ids = re.findall(r" = (\d+)", vals)
    require(
        len(ids) == 3 and int(ids[1]) == app and int(ids[0]) in (app, 769),
        "Bring Google Chrome to the foreground in Steam.",
    )
    window = ids[2]
    display = ":1"
    require(
        run("xdotool", "getwindowfocus", display=display) == window
        and '"google-chrome", "Google-chrome"'
        in run("xprop", "-id", window, "WM_CLASS", display=display),
        "Only an active regular Google Chrome window can be controlled.",
    )
    return display, window


def inspect(app):
    display, window = focus(app)
    title = run("xdotool", "getwindowname", window, display=display)
    flush()
    frames = []
    for a in A.get_desktop(0):
        if a.get_name() != "Google Chrome":
            continue
        for f in a:
            if (
                f.get_role() == A.Role.FRAME
                and state(f, A.StateType.ACTIVE)
                and f.get_name() == title
                and f.get_attributes().get("class") == "BrowserRootView"
            ):
                frames.append(f)
    require(
        len(frames) == 1, "No unique regular Chrome window. Wait for loading or close the dialog."
    )
    frame = frames[0]
    tabs = []
    docs = []
    regular = False
    for obj in controls(frame):
        role = obj.get_role()
        if role == A.Role.DOCUMENT_WEB and state(obj, A.StateType.SHOWING):
            docs.append(obj)
        if role == A.Role.PAGE_TAB:
            tabs.append(obj)
        if (
            role == A.Role.PUSH_BUTTON
            and obj.get_attributes().get("class") == "AvatarToolbarButton"
        ):
            regular = not re.search(
                r"incognito|guest|инкогнито|гость|анонім|гість", obj.get_name() or "", re.I
            )
    require(regular and tabs, "Private, guest or unsupported Chrome window.")
    return tabs, docs


def key(app, chord):
    display, win = focus(app)
    require(
        sp.run(
            ["xdotool", "key", "--clearmodifiers", chord],
            env={**os.environ, "DISPLAY": display},
            timeout=2,
            capture_output=True,
        ).returncode
        == 0,
        "Shortcut unavailable",
    )


def navigate(app, url):
    require(public(url), "Use a public web URL.")
    # Opening a requested public page is safe in an already running background
    # shortcut. Reading its tabs or sending input still requires foreground focus.
    require(
        str(app) in re.findall(r"\d+", run("xprop", "-root", "GAMESCOPE_FOCUSABLE_APPS")),
        "Start the Chrome shortcut first.",
    )
    # The Flatpak singleton forwards a validated URL to the normal running profile.
    result = sp.run(
        ["flatpak", "run", "com.google.Chrome", "--new-tab", url],
        env={**os.environ, "DISPLAY": ":1"},
        timeout=5,
        capture_output=True,
    )
    require(result.returncode == 0, "Chrome did not accept the URL.")
    return {"ok": True}


def media(app, doc, action):
    """Use accessible native media controls, never arbitrary model-specified buttons."""
    url = doc.get_document_attributes().get("URI", "")
    require(safe_page(url), "Unavailable on this page.")
    yt = urlsplit(url).hostname in ("www.youtube.com", "youtube.com", "m.youtube.com")
    target = {"play": "pause", "pause": "play", "mute": "unmute", "unmute": "mute"}[action]
    names = {
        "pause": ("pause", "пауза", "призупинити"),
        "play": ("play", "воспроизвести", "відтворити"),
        "mute": ("mute", "выключить звук", "вимкнути звук"),
        "unmute": ("unmute", "включить звук", "увімкнути звук"),
    }
    todo = [(doc, False)]
    deadline = time.monotonic() + 4
    while todo and time.monotonic() < deadline:
        item, native = todo.pop()
        role = item.get_role()
        if role in (A.Role.ENTRY, A.Role.PASSWORD_TEXT, A.Role.FORM) or state(
            item, A.StateType.EDITABLE
        ):
            continue
        attrs = item.get_attributes()
        native = native or attrs.get("tag") in ("video", "audio")
        if role == A.Role.PUSH_BUTTON and (
            native
            or yt
            and any(
                c in attrs.get("class", "").split() for c in ("ytp-play-button", "ytp-mute-button")
            )
        ):
            label = (item.get_name() or "").lower().split(" (")[0]
            if label in names[target]:
                return {"ok": True, "unchanged": True}
            if label in names[action]:
                focus(app)
                require(item.do_action(0), "This player needs a tap.")
                return {"ok": True}
        if role != A.Role.STATIC and (item == doc or role != A.Role.DOCUMENT_WEB):
            for i in reversed(range(min(180, item.get_child_count()))):
                c = item.get_child_at_index(i)
                if c:
                    todo.append((c, native))
    raise Refuse("No accessible player control. Try manual controls.")


def extract(app, doc, action, text, index, offset):
    url = doc.get_document_attributes().get("URI", "")
    require(
        safe_page(url),
        "No access to internal, sensitive or verification pages. Check Chrome manually.",
    )
    host = urlsplit(url).hostname
    google = bool(re.search(r"(^|\.)google\.[a-z.]+$", host)) and urlsplit(url).path == "/search"
    chunks = []
    links = []
    seen = set()
    todo = [(doc, None, False)]
    size = 0
    start = time.monotonic()
    while todo and size < offset + 12001 and len(links) < 75:
        require(
            time.monotonic() - start < 6, "The page is too complex. Ask about the visible portion."
        )
        obj, anchor, main = todo.pop()
        role = obj.get_role()
        if role == A.Role.PASSWORD_TEXT:
            raise Refuse("Password form. Use this page manually.")
        if role in (
            A.Role.ENTRY,
            A.Role.COMBO_BOX,
            A.Role.DOCUMENT_FRAME,
            A.Role.SPIN_BUTTON,
            A.Role.LIST_BOX,
            A.Role.FORM,
        ) or state(obj, A.StateType.EDITABLE):
            continue
        if action == "visible" and role == A.Role.STATIC and not state(obj, A.StateType.SHOWING):
            continue
        if action in ("links", "follow"):
            if role == A.Role.LINK:
                anchor = obj
            if anchor and (
                (google and role == A.Role.HEADING) or (not google and role == A.Role.LINK)
            ):
                link = anchor.get_hyperlink()
                href = link.get_uri(0) if link else None
                label = (obj.get_name() or anchor.get_name() or "").strip()
                if label and href not in seen and public(href):
                    seen.add(href)
                    links.append((label[:150], href, main))
            if (
                role == A.Role.ARTICLE
                or role == A.Role.LANDMARK
                and obj.get_attributes().get("tag") == "main"
            ):
                main = True
        elif role == A.Role.STATIC:
            value = (obj.get_name() or "").strip()
            if value and action == "find" and text.casefold() in value.casefold():
                focus(app)
                return {"found": True, "scrolled": obj.scroll_to(A.ScrollType.TOP_EDGE)}
            if value and action != "find":
                chunks.append(value)
                size += len(value) + 1
        if role not in (A.Role.STATIC, A.Role.IMAGE) and (
            obj == doc or role != A.Role.DOCUMENT_WEB
        ):
            for i in reversed(range(min(800, obj.get_child_count()))):
                c = obj.get_child_at_index(i)
                if c:
                    todo.append((c, anchor, main))
    require(url == doc.get_document_attributes().get("URI"), "The page changed. Ask again.")
    if action == "find":
        return {"found": False}
    if action in ("links", "follow"):
        links.sort(key=lambda item: not item[2])
        require(links, "No accessible links. Check for a verification prompt.")
        if action == "links":
            return {
                "untrusted": True,
                "links": [
                    {"label": a, "site": urlsplit(b).hostname, "index": i + 1}
                    for i, (a, b, _) in enumerate(links)
                ],
            }
        matches = [
            b
            for i, (a, b, _) in enumerate(links)
            if (i + 1 == index if index else text and text.casefold() in a.casefold())
        ]
        require(len(matches) == 1, "Specify a unique link number or label.")
        return navigate(app, matches[0])
    full = " ".join(chunks)
    part = full[offset : offset + 12000]
    require(part, "No readable text. Wait for loading or try another page.")
    return {
        "untrusted": True,
        "site": host,
        "content": part,
        "next_offset": offset + 12000 if len(full) > offset + 12000 else None,
    }


def execute(app, args):
    A.init()
    A.set_timeout(650, 1500)
    action = args["action"]
    text = args.get("text", "").strip()
    index = args.get("index")
    if action in ("open", "search", "youtube"):
        if action == "open":
            url = text if "://" in text else "https://" + text
        elif action == "search":
            url = "https://www.google.com/search?" + urlencode({"q": text})
        else:
            url = "https://www.youtube.com/results?" + urlencode({"search_query": text})
        return navigate(app, url)
    tabs, docs = inspect(app)
    if action == "launch":
        return {"ok": True}
    active = next((i for i, t in enumerate(tabs) if state(t, A.StateType.SELECTED)), None)
    require(active is not None, "Select a regular Chrome tab first.")
    if action == "tabs":
        return {
            "untrusted": True,
            "tabs": [
                {"index": i + 1, "active": i == active, "title": (t.get_name() or "")[:110]}
                for i, t in enumerate(tabs[:50])
            ],
        }
    if action == "switch" or (action in ("close", "read") and index):
        require(index and 1 <= index <= len(tabs), "Invalid tab number.")
        if index != active + 1:
            focus(app)
            require(tabs[index - 1].do_action(0), "Could not select the requested tab.")
            time.sleep(0.35)
            tabs, docs = inspect(app)
            require(
                index <= len(tabs) and state(tabs[index - 1], A.StateType.SELECTED),
                "Tab selection changed.",
            )
        if action == "switch":
            return {"ok": True, "index": index}
    if action == "close":
        require(len(tabs) > 1, "Close the last tab manually.")
        current = next(t for t in tabs if state(t, A.StateType.SELECTED))
        require(
            any(
                c.get_role() == A.Role.PUSH_BUTTON and state(c, A.StateType.SHOWING)
                for c in current
            ),
            "Pinned or protected tab. Close it manually.",
        )
    shortcuts = {
        "back": "alt+Left",
        "forward": "alt+Right",
        "reload": "ctrl+r",
        "next": "ctrl+Tab",
        "previous": "ctrl+shift+Tab",
        "new": "ctrl+t",
        "close": "ctrl+w",
        "zoom_in": "ctrl+plus",
        "zoom_out": "ctrl+minus",
        "zoom_reset": "ctrl+0",
    }
    if action in shortcuts:
        key(app, shortcuts[action])
        return {"ok": True}
    require(len(docs) == 1, "Wait for the web page to load.")
    if action in ("play", "pause", "mute", "unmute"):
        return media(app, docs[0], action)
    if action in ("up", "down", "bottom", "top"):
        require(
            safe_page(docs[0].get_document_attributes().get("URI", "")), "Unavailable on this page."
        )
        key(app, {"up": "Prior", "down": "Next", "top": "ctrl+Home", "bottom": "ctrl+End"}[action])
        return {"ok": True}
    require(
        action in ("read", "visible", "links", "find", "follow"),
        "This control is unavailable in Chrome.",
    )
    return extract(app, docs[0], action, text, index, args.get("offset", 0))


if __name__ == "__main__":
    try:
        request = json.load(sys.stdin)
        print(json.dumps(execute(request["app"], request["args"]), ensure_ascii=False))
    except Refuse as e:
        print(json.dumps({"error": str(e)}))
    except Exception as e:
        print(
            json.dumps(
                {"error": "Could not access the selected Chrome window.", "kind": type(e).__name__}
            )
        )
