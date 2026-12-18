"use strict";
// Only ordinary web navigation. No browser internals, credentials, local service
// URLs, form submission, arbitrary clicks, script parameters or download API.
function webAddress(raw) {
  if (!raw || /[\s\\\u0000-\u001f]/.test(raw)) return null;
  try {
    const u = new URL(raw.includes("://") ? raw : "https://" + raw);
    const h = u.hostname.replace(/\.$/, "");
    if (
      !/^https?:$/.test(u.protocol) ||
      u.username ||
      u.password ||
      u.port ||
      !/^[a-z0-9.-]+\.[a-z][a-z0-9-]+$/i.test(h) ||
      /(^|\.)(localhost|internal|local|home|lan|test|invalid|onion|arpa|nip\.io|sslip\.io)$/i.test(
        h,
      ) ||
      /(^|\/)(logout|log-out|signout|delete|unsubscribe|checkout|download)(\/|$)|\.(exe|msi|dmg|zip|apk|deb|rpm|appimage|tar|gz|7z|crx|sh)$/i.test(
        u.pathname,
      ) ||
      /[?&](token|password|access_token|auth|code|session|api_key)=/i.test(u.search)
    )
      return null;
    return u;
  } catch {
    return null;
  }
}
function challenge(u) {
  if (!u || !/(^|\.)google\.[a-z.]+$/.test(u.hostname)) return false;
  return u.hostname.startsWith("consent.") || /^\/sorry(\/|$)/.test(u.pathname);
}
function sensitive(u) {
  return (
    !u ||
    challenge(u) ||
    /(^|\.)(accounts|auth|bank|pay|wallet|mail|login|passwords|paypal|protonmail|vault)\./i.test(
      u.hostname,
    ) ||
    /\/(log-?in|sign-?in|oauth2?|password|checkout|payment|billing|wallet|banking|security|reset-password|auth)([/?#]|$)/i.test(
      u.pathname,
    )
  );
}
function addressFor(action, text) {
  if (action === "open") return webAddress(text);
  if (!text) return null;
  const yt = action === "youtube";
  const u = new URL(yt ? "https://www.youtube.com/results" : "https://www.google.com/search");
  u.searchParams.set(yt ? "search_query" : "q", text);
  return u;
}

// This function is serialized by chrome.scripting and runs in an isolated world.
async function onPage({ action, text, index, offset }, expected) {
  if (location.href !== expected) return { error: "Page changed. Try again." };
  const clean = (s) => s.replace(/\s+/g, " ").trim();
  const view = (el) => {
    const r = el.getBoundingClientRect();
    return r.bottom > 0 && r.top < innerHeight && r.right > 0 && r.left < innerWidth;
  };
  const hidden =
    "input,textarea,select,option,script,style,noscript,template,form [role=textbox]," +
    "[hidden],[inert],[aria-hidden=true],[contenteditable]:not([contenteditable=false]),[role=textbox],[role=searchbox],[role=combobox],[role=spinbutton]";
  if (
    ["read", "visible", "links", "follow"].includes(action) &&
    [...document.querySelectorAll("input[type=password]")].some((e) => e.getClientRects().length)
  )
    return { error: "Sign-in form. Read it yourself." };
  if (["play", "pause"].includes(action)) {
    const media =
      [...document.querySelectorAll("video,audio")].find((m) => !m.paused) ||
      [...document.querySelectorAll("video")].find(view) ||
      document.querySelector("audio,video");
    if (!media) return { error: "No media found" };
    if (action === "pause") media.pause();
    else
      try {
        await media.play();
      } catch {
        return { error: "Play needs a physical tap." };
      }
    return { ok: true, playing: !media.paused };
  }
  if (["up", "down", "top", "bottom"].includes(action)) {
    let scroller = document.elementFromPoint(innerWidth / 2, innerHeight / 2);
    while (
      scroller &&
      !(
        scroller.scrollHeight > scroller.clientHeight + 16 &&
        /auto|scroll/.test(getComputedStyle(scroller).overflowY)
      )
    )
      scroller = scroller.parentElement;
    scroller ||= document.scrollingElement;
    const y = scroller.scrollTop;
    const pos =
      action === "top"
        ? 0
        : action === "bottom"
          ? scroller.scrollHeight
          : y + scroller.clientHeight * (action === "up" ? -0.8 : 0.8);
    scroller.scrollTo({ top: pos, behavior: "instant" });
    return { ok: true, moved: y !== scroller.scrollTop };
  }
  if (action === "links" || action === "follow") {
    const candidates = [],
      seen = new Set();
    const google =
      /(^|\.)google\.[a-z.]+$/.test(location.hostname) && location.pathname === "/search";
    const anchors = google
      ? [...document.querySelectorAll("a[href] h3")].map((h) => h.closest("a"))
      : [...document.querySelectorAll("a[href]")].sort(
          (a, b) =>
            Number(!!b.closest("article,main,[role=main]")) -
            Number(!!a.closest("article,main,[role=main]")),
        );
    for (const a of anchors) {
      if (candidates.length >= 80) break;
      if (
        !a ||
        a.hasAttribute("download") ||
        a.closest(hidden) ||
        a.querySelector(hidden) ||
        !a.getClientRects().length ||
        getComputedStyle(a).visibility !== "visible" ||
        !/^https?:$/.test(a.protocol) ||
        seen.has(a.href) ||
        a.closest("[data-text-ad],[data-ad-slot]")
      )
        continue;
      const title = clean(
        (a.querySelector("h3") || a).innerText || a.getAttribute("aria-label") || "",
      ).slice(0, 150);
      if (!title || a.href.length > 2048) continue;
      seen.add(a.href);
      candidates.push({ title, url: a.href });
    }
    if (google && !candidates.length)
      return { error: "No search results accessible. Check for consent or verification in Brave." };
    return { candidates };
  }
  if (!["read", "visible", "find"].includes(action)) return { error: "Unsupported action" };
  const article = document.querySelector("article,main,[role=main]");
  const root =
    action === "read" &&
    article &&
    article.getClientRects().length &&
    article.querySelectorAll("p,li").length >= 3
      ? article
      : document.body;
  if (!root) return { error: "Page has not loaded" };
  const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
  let data = "",
    node,
    checked = 0,
    more = false;
  while ((node = walker.nextNode())) {
    if (++checked > 55000) {
      more = true;
      break;
    }
    const el = node.parentElement;
    if (
      !el ||
      el.closest(hidden) ||
      el.isContentEditable ||
      (action === "read" && el.closest("nav,footer,aside,[role=navigation]"))
    )
      continue;
    const str = clean(node.nodeValue);
    if (
      !str ||
      !el.getClientRects().length ||
      (el.checkVisibility &&
        !el.checkVisibility({ visibilityProperty: true, opacityProperty: true })) ||
      getComputedStyle(el).visibility !== "visible" ||
      (action === "visible" && !view(el))
    )
      continue;
    if (action === "find") {
      if (str.toLowerCase().includes(text.toLowerCase())) {
        el.scrollIntoView({ block: "center" });
        el.animate([{ outline: "3px solid #ff8230" }, { outline: "3px solid transparent" }], 2600);
        return { ok: true, found: true };
      }
      continue;
    }
    data += str + " ";
    if (data.length > offset + 12000) {
      more = true;
      break;
    }
  }
  if (action === "find") return { found: false };
  const chunk = data.slice(offset, offset + 12000).trim();
  if (!chunk)
    return { error: "No readable text in this section. Try visible or wait for loading." };
  return {
    untrusted: true,
    title: document.title.slice(0, 180),
    site: location.hostname,
    content: chunk,
    next_offset: more && data.length > offset + 12000 ? offset + 12000 : null,
  };
}
async function execute({ action, text = "", index, offset = 0 }) {
  text = text.trim();
  const tabs = chrome.tabs;
  const current = await chrome.windows.getLastFocused({ windowTypes: ["normal"] });
  if (current.incognito) return { error: "Private browsing is excluded" };
  const windowId = current.id;
  const all = (await tabs.query({ windowId })).filter((t) => !t.incognito);
  const active = all.find((t) => t.active);
  const byNumber = (n) => all.find((t) => t.index === n - 1);
  const success = { ok: true, action };
  if (action === "launch") {
    await chrome.windows.update(windowId, { focused: true });
    return success;
  }
  if (["open", "search", "youtube", "new"].includes(action)) {
    const target = action === "new" ? null : addressFor(action, text);
    if (!target && action !== "new") return { error: "Only public HTTP(S) sites are supported" };
    await tabs.create({ windowId, ...(target ? { url: target.href } : {}), active: true });
    return success;
  }
  if (action === "tabs")
    return {
      untrusted: true,
      tabs: all.slice(0, 50).map((t) => ({
        index: t.index + 1,
        active: t.active,
        title: sensitive(webAddress(t.url))
          ? "Restricted tab"
          : /^https?:/i.test(t.title)
            ? new URL(t.url).hostname
            : t.title?.slice(0, 100),
      })),
    };
  if (!active) return { error: "No active tab" };
  if (["next", "previous", "switch"].includes(action)) {
    const pos = all.indexOf(active);
    const target =
      action === "switch"
        ? byNumber(index)
        : all[(pos + (action === "next" ? 1 : -1) + all.length) % all.length];
    if (!target) return { error: "Choose a valid tab number" };
    await tabs.update(target.id, { active: true });
    return { ...success, index: target.index + 1 };
  }
  const tab = index != null && ["read", "close"].includes(action) ? byNumber(index) : active;
  if (!tab) return { error: "No tab at this index" };
  const id = tab.id;
  if (action === "close") {
    if (tab.pinned || all.length === 1) return { error: "Close the last or pinned tab manually." };
    await tabs.remove(id);
    return success;
  }
  if (action === "back") {
    await tabs.goBack(id);
    return success;
  }
  if (action === "forward") {
    await tabs.goForward(id);
    return success;
  }
  if (action === "reload") {
    await tabs.reload(id);
    return success;
  }
  if (action === "mute" || action === "unmute") {
    await tabs.update(id, { muted: action === "mute" });
    return success;
  }
  if (["zoom_in", "zoom_out", "zoom_reset"].includes(action)) {
    const factor =
      action === "zoom_reset"
        ? 0
        : (await tabs.getZoom(id)) * (action === "zoom_in" ? 1.2 : 1 / 1.2);
    await tabs.setZoom(id, factor ? Math.max(0.4, Math.min(3, factor)) : 0);
    return success;
  }
  let page = tab;
  for (let i = 0; page.status === "loading" && i < 16; i++) {
    await new Promise((resolve) => setTimeout(resolve, 200));
    page = await tabs.get(id);
  }
  const url = webAddress(page.url);
  if (challenge(url))
    return {
      error:
        "Google needs a manual check or consent. Ask the user to complete it in Brave. Do not follow links or solve the challenge.",
    };
  if (sensitive(url))
    return { error: "Local, internal or sensitive page. No reading or interaction." };
  const [{ result }] = await chrome.scripting.executeScript({
    target: { tabId: id },
    func: onPage,
    args: [{ action, text, index: index ?? null, offset }, page.url],
  });
  if (!result) return { error: "Could not access this document" };
  if (!result.candidates) return result;
  const links = result.candidates.filter((c) => webAddress(c.url));
  if (action === "links")
    return {
      untrusted: true,
      links: links.map((c, i) => ({ index: i + 1, label: c.title, site: new URL(c.url).hostname })),
    };
  const matches =
    index != null
      ? [links[index - 1]].filter(Boolean)
      : links.filter((c) => text && c.title.toLowerCase().includes(text.toLowerCase()));
  if (matches.length !== 1)
    return { error: "No unique link. Ask for a link number or list links." };
  await tabs.create({ windowId, url: matches[0].url, active: true });
  return success;
}
