// Run with Node 22.18+ (built-in TypeScript stripping).
import assert from "node:assert/strict";
import test from "node:test";
import { setImmediate as nextTurn } from "node:timers/promises";
import { displayName, formatEndpoint } from "../src/lib/format.ts";
import { serverMatcher } from "../src/lib/serverSearch.ts";
import { visiblePoll } from "../src/lib/visiblePoll.ts";
import { getStatsSnapshot, resetTraffic, setLiveStats } from "../src/store/liveStore.ts";

function storage() {
  const entries = new Map();
  return {
    getItem: (key) => entries.get(key) ?? null,
    setItem: (key, value) => entries.set(key, value),
    removeItem: (key) => entries.delete(key),
  };
}

async function dashboard(t) {
  globalThis.window = { localStorage: storage(), sessionStorage: storage() };
  const streams = [];
  globalThis.EventSource = class extends EventTarget {
    constructor(url) {
      super();
      this.url = url;
      streams.push(this);
    }
    close() {
      this.closed = true;
    }
  };
  const status = { authRequired: true, authenticated: true };
  t.mock.method(globalThis, "fetch", async () => Response.json({ ok: true, data: status }));
  t.after(() => {
    delete globalThis.window;
    delete globalThis.EventSource;
  });
  const client = await import(`../src/lib/tauri.ts?${encodeURIComponent(t.name)}`);
  return { client, streams, status };
}

test("a service switch isolates tokens and ignores late responses from the old host", async (t) => {
  const { client } = await dashboard(t);
  window.localStorage.setItem("lumina.authToken", "old");
  const oldUrl = client.getServerUrl();
  const old = client.api.getBootstrapState();
  client.setServerUrl("https://second.example/");
  assert.equal(client.getAuthToken(), null);
  client.setAuthToken("new", false);
  await assert.rejects(old, /Service changed/);
  assert.equal(client.getAuthToken(), "new");
  client.setServerUrl(oldUrl);
  assert.equal(client.getAuthToken(), "old");
  assert.throws(() => client.setServerUrl("file:///example"));
});

test("one shared stream resyncs after a gap and ignores events from the old stream", async (t) => {
  t.mock.timers.enable({ apis: ["setTimeout"] });
  const { client, streams } = await dashboard(t);
  const events = [];
  const stop = client.onStatusEvent(() => events.push("status"));
  const unlisten = client.onResyncEvent((data) => events.push(data));
  assert.equal(streams.length, 0);
  await client.authApi.status();
  assert.equal(streams.length, 1);
  streams[0].onopen();
  streams[0].onerror();
  t.mock.timers.tick(1500);
  assert.equal(streams.length, 2);
  streams[1].onopen();
  streams[0].dispatchEvent(new MessageEvent("status", { data: '{"payload":{}}' }));
  streams[1].dispatchEvent(new MessageEvent("resync", { data: '{"skipped":12}' }));
  assert.deepEqual(events, [{}, { skipped: 12 }]);
  stop();
  unlisten();
  assert.ok(streams[1].closed);
});

test("manual retry cancels backoff and waits for a real connection before resync", async (t) => {
  t.mock.timers.enable({ apis: ["setTimeout"] });
  const { client, streams } = await dashboard(t);
  await client.authApi.status();
  let refreshes = 0;
  const stop = client.onResyncEvent(() => refreshes++);
  streams[0].onerror();
  assert.equal(client.isStreamReconnecting(), true);
  client.retryEventStream();
  assert.equal(streams.length, 2);
  assert.equal(refreshes, 0);
  streams[1].onopen();
  assert.equal(client.isStreamReconnecting(), false);
  t.mock.timers.tick(30_000);
  assert.equal(streams.length, 2);
  assert.equal(refreshes, 1);
  stop();
});

test("expired authorization stops retries even when auth status returns HTTP 200", async (t) => {
  t.mock.timers.enable({ apis: ["setTimeout"] });
  const { client, streams, status } = await dashboard(t);
  client.setAuthToken("expired", true);
  let expired = 0;
  client.onUnauthorized(() => expired++);
  const stop = client.onStatsEvent(() => {});
  status.authenticated = false;
  streams[0].onerror();
  t.mock.timers.tick(1500);
  streams[1].onerror();
  t.mock.timers.tick(3000);
  await nextTurn();
  t.mock.timers.tick(60_000);
  assert.equal(expired, 1);
  assert.equal(client.getAuthToken(), null);
  assert.equal(streams.length, 2);
  stop();
});

test("slow polls coalesce wakeups, pause while hidden and stop cleanly", async (t) => {
  t.mock.timers.enable({ apis: ["setTimeout"] });
  globalThis.document = new EventTarget();
  t.after(() => {
    delete globalThis.document;
  });
  let requests = 0;
  let release;
  const poll = visiblePoll(
    async () => {
      requests++;
      await new Promise((resolve) => {
        release = resolve;
      });
    },
    () => 100,
  );
  t.mock.timers.tick(1);
  poll.wake();
  poll.wake();
  t.mock.timers.tick(500);
  assert.equal(requests, 1);
  release();
  await nextTurn();
  t.mock.timers.tick(1);
  assert.equal(requests, 2);
  document.hidden = true;
  document.dispatchEvent(new Event("visibilitychange"));
  release();
  await nextTurn();
  t.mock.timers.tick(500);
  assert.equal(requests, 2);
  document.hidden = false;
  document.dispatchEvent(new Event("visibilitychange"));
  t.mock.timers.tick(1);
  assert.equal(requests, 3);
  poll.stop();
  release();
  await nextTurn();
  t.mock.timers.tick(500);
  assert.equal(requests, 3);
});

test("disconnect clears rates, totals and setup identity", () => {
  setLiveStats({ setupId: "old", downSpeed: 5, upSpeed: 3, totalDown: 40, totalUp: 20, uptimeSecs: 30 });
  resetTraffic();
  assert.deepEqual(getStatsSnapshot(), { downSpeed: 0, upSpeed: 0, totalDown: 0, totalUp: 0, uptimeSecs: 0 });
});

test("formatted names retain styled letters and IPv6 addresses are usable with ports", () => {
  assert.equal(displayName("𝐒𝐏𝐄𝐄𝐃 𝟏"), "SPEED 1");
  assert.equal(formatEndpoint("::1", 12334), "[::1]:12334");
  assert.equal(formatEndpoint("127.0.0.1", 12334), "127.0.0.1:12334");
});

test("server search matches decorated names, transport and address across the subscription", () => {
  const nodes = Array.from({ length: 2500 }, (_, i) => ({
    name: "𝐒𝐏𝐄𝐄𝐃 " + (i + 1),
    countryCode: "NL",
    server: `edge-${i}.example.net`,
    port: 443,
    transport: { network: "ws" },
    protocol: "vless",
  }));
  assert.deepEqual(nodes.filter(serverMatcher("speed 2500 NL ws vless")), [nodes[2499]]);
  assert.deepEqual(nodes.filter(serverMatcher("edge-185.example.net:443")), [nodes[185]]);
  assert.equal(nodes.filter(serverMatcher("")).length, 2500);
});
