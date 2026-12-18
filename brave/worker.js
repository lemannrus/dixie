"use strict";
importScripts("actions.js");

// The install key lives only on this Deck. Authenticate BOTH parties before
// accepting a command or returning page content. No externally exposed handlers.
const bytes = (s) => new TextEncoder().encode(s);
const decode = (s) => Uint8Array.from(atob(s), (c) => c.charCodeAt(0));
let socket;
function connect() {
  if (socket && socket.readyState < 2) return;
  const ws = (socket = new WebSocket("ws://127.0.0.1:7777/brave"));
  const nonce = Array.from(crypto.getRandomValues(new Uint8Array(32)), (b) =>
    b.toString(16).padStart(2, "0"),
  ).join("");
  let ready = false;
  const deadline = setTimeout(() => {
    if (!ready) ws.close();
  }, 5000);
  ws.onopen = () => ws.send(JSON.stringify({ hello: nonce }));
  ws.onclose = () => {
    clearTimeout(deadline);
    setTimeout(connect, 3500);
  };
  ws.onmessage = async ({ data }) => {
    try {
      const msg = JSON.parse(data);
      if (!ready) {
        const { challenge, proof } = msg;
        if (!challenge.startsWith(nonce + ":")) throw Error();
        const { key } = await (await fetch(chrome.runtime.getURL("pair.json"))).json();
        const mac = await crypto.subtle.importKey(
          "raw",
          bytes(key),
          { name: "HMAC", hash: "SHA-256" },
          false,
          ["sign", "verify"],
        );
        if (!(await crypto.subtle.verify("HMAC", mac, decode(proof), bytes("core:" + challenge))))
          throw Error();
        const signature = await crypto.subtle.sign("HMAC", mac, bytes("brave:" + challenge));
        ws.send(JSON.stringify({ proof: btoa(String.fromCharCode(...new Uint8Array(signature))) }));
        ready = true;
        clearTimeout(deadline);
        return;
      }
      if (msg.keepalive || !Number.isSafeInteger(msg.id)) return;
      const result = await execute(msg.args).catch(() => ({
        error: "Brave could not perform this action on this page.",
      }));
      if (ws.readyState === WebSocket.OPEN) ws.send(JSON.stringify({ id: msg.id, result }));
    } catch {
      ws.close();
    }
  };
}
chrome.alarms.onAlarm.addListener(({ name }) => {
  if (name === "connect") connect();
});
chrome.alarms.create("connect", { periodInMinutes: 1 });
chrome.runtime.onStartup.addListener(connect);
chrome.runtime.onInstalled.addListener(connect);
connect();
