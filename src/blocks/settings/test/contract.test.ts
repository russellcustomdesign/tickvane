import { test } from "node:test";
import assert from "node:assert/strict";
import { SettingsStore, MemoryBackend, APP_SETTINGS } from "../index.ts";
import { createI18n } from "../../localization/index.ts";

async function fresh(text: string | null = null) {
  const b = new MemoryBackend(text);
  const s = new SettingsStore(b);
  s.register(APP_SETTINGS);
  await s.load();
  return { s, b };
}

test("defaults on first run, and the file is created", async () => {
  const { s, b } = await fresh();
  assert.equal(s.get("app.locale"), "en-US");
  assert.equal(s.get("app.uiScale"), 100);
  assert.equal(s.get("app.emergencyStopHotkey"), "Ctrl+Shift+F12");
  assert.ok(typeof s.get<string>("app.timeZone") === "string");
  assert.equal(JSON.parse(b.text!).format, "ctt-settings");
});

test("set validates, persists and survives a restart", async () => {
  const { s, b } = await fresh();
  assert.deepEqual(await s.set("app.locale", "ru-RU"), { ok: true });
  assert.deepEqual(await s.set("app.timeZone", "America/New_York"), { ok: true });
  const bad = await s.set("app.uiScale", 95);
  assert.deepEqual(bad, { ok: false, errorKey: "settings.error.invalid", params: { setting: "settings.ui_scale" } });
  assert.equal((await s.set("app.nope", 1)).ok, false);
  const again = new SettingsStore(b);
  again.register(APP_SETTINGS);
  await again.load();
  assert.equal(again.get("app.locale"), "ru-RU");
  assert.equal(again.get("app.timeZone"), "America/New_York");
  assert.equal(again.get("app.uiScale"), 100);
});

test("error keys exist in all three languages", async () => {
  const { s } = await fresh();
  const r = await s.set("app.theme", "neon");
  assert.equal(r.ok, false);
  if (!r.ok) for (const l of ["en-US", "ru-RU", "es-US"] as const) {
    const i = createI18n(l);
    assert.ok(i.has(r.errorKey));
    assert.ok(i.has(r.params.setting), `label key ${r.params.setting} in ${l}`);
  }
});

test("migration v0 → v1 maps old language codes", async () => {
  const old = JSON.stringify({ format: "ctt-settings", versions: { app: 0 }, values: { "app.language": "es", "app.theme": "dark" } });
  const { s, b } = await fresh(old);
  assert.equal(s.get("app.locale"), "es-US");
  assert.equal(s.get("app.theme"), "dark");
  const doc = JSON.parse(b.text!);
  assert.equal(doc.versions.app, 1);
  assert.ok(!("app.language" in doc.values));
});

test("damaged file: backup kept, defaults restored, flag raised", async () => {
  const { s, b } = await fresh("{not json");
  assert.equal(s.recoveredFromCorruption, true);
  assert.deepEqual(b.backups, ["{not json"]);
  assert.equal(s.get("app.locale"), "en-US");
});

test("invalid stored values fall back to defaults; unknown keys are preserved", async () => {
  const text = JSON.stringify({ format: "ctt-settings", versions: { app: 1 }, values: { "app.uiScale": 999, "futureBlock.x": 5 } });
  const { s, b } = await fresh(text);
  assert.equal(s.get("app.uiScale"), 100);
  await s.set("app.theme", "light");
  assert.equal(JSON.parse(b.text!).values["futureBlock.x"], 5);
});

test("subscribers are notified; writes stay in order", async () => {
  const { s, b } = await fresh();
  const seen: unknown[] = [];
  const off = s.subscribe("app.locale", (v) => seen.push(v));
  await Promise.all([s.set("app.locale", "ru-RU"), s.set("app.locale", "es-US")]);
  off();
  await s.set("app.locale", "en-US");
  assert.deepEqual(seen, ["ru-RU", "es-US"]);
  assert.equal(JSON.parse(b.text!).values["app.locale"], "en-US");
});

test("secrets cannot be registered as settings", () => {
  const s = new SettingsStore(new MemoryBackend());
  assert.throws(() => s.register({ namespace: "coinbase", version: 1, settings: [{ name: "apiKey", default: "", validate: (v): v is string => typeof v === "string" }] }), /credentials/);
});
