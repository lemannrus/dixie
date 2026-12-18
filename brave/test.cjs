const test = require("node:test");
const assert = require("node:assert/strict");
const vm = require("node:vm");
const fs = require("node:fs");
const path = require("node:path");
const env = { URL };
vm.runInNewContext(fs.readFileSync(path.join(__dirname, "actions.js"), "utf8"), env);
test("public sites and Unicode", () => {
  assert.equal(env.webAddress("example.org").href, "https://example.org/");
  assert.equal(
    env.webAddress("https://en.wikipedia.org/wiki/Steam_Deck").hostname,
    "en.wikipedia.org",
  );
  const q = "Дикси & Steam #1? i=12";
  const google = env.addressFor("search", q);
  assert.equal(google.origin, "https://www.google.com");
  assert.equal(google.searchParams.get("q"), q);
  assert.equal(google.searchParams.size, 1);
  assert.equal(env.addressFor("youtube", q).searchParams.get("search_query"), q);
});
test("unsupported addresses are not navigated", () => {
  for (const u of [
    "javascript:alert(1)",
    "file:///etc",
    "brave://settings",
    "http://localhost",
    "127.0.0.1",
    "http://[::1]",
    "https://127.1/",
    "http://0x7f000001",
    "http://printer.local/",
    "https://user:pw@example.com",
    "https://example.com:8080",
    "https://example.com/a.exe",
    "https://example.com/logout",
    "https://example.com/?access_token=x",
  ])
    assert.equal(env.webAddress(u), null, u);
  for (const u of ["accounts.google.com", "example.net/payment", "mail.google.com"]) {
    assert.equal(env.sensitive(env.webAddress(u)), true);
  }
});
test("private windows and last tab are protected", async () => {
  env.chrome = { windows: { getLastFocused: async () => ({ id: 1, incognito: true }) } };
  assert.ok((await env.execute({ action: "tabs" })).error);
  env.chrome.windows.getLastFocused = async () => ({ id: 1 });
  env.chrome.tabs = { query: async () => [{ id: 7, index: 0, active: true }] };
  assert.ok((await env.execute({ action: "close" })).error);
  assert.ok((await env.execute({ action: "switch", index: 88 })).error);
});
test("search opens exactly one Google tab and leaves the current page alone", async () => {
  const opened = [];
  env.chrome = {
    windows: { getLastFocused: async () => ({ id: 3 }) },
    tabs: {
      query: async () => [{ id: 8, index: 0, active: true }],
      create: async (opts) => opened.push(opts),
    },
  };
  const result = await env.execute({ action: "search", text: "Steam Deck Valve" });
  assert.equal(result.ok, true);
  assert.equal(opened.length, 1);
  assert.equal(opened[0].url, "https://www.google.com/search?q=Steam+Deck+Valve");
  assert.equal(opened[0].active, true);
  assert.equal(opened[0].windowId, 3);
});
test("Google checks cannot become numbered results", async () => {
  for (const url of [
    "https://www.google.com/sorry/index?continue=abc",
    "https://consent.google.com/m",
  ]) {
    env.chrome.tabs.query = async () => [{ id: 12, index: 0, active: true, url }];
    for (const action of ["links", "follow", "read"]) {
      assert.match((await env.execute({ action, index: 1 })).error, /manual check/);
    }
  }
});
