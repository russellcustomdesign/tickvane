#!/usr/bin/env python3
"""UI smoke test on mocked backend data, in en-US / ru-RU / es-US.

Checks, per language: welcome and workspace render without page errors or error boxes, the instrument
picker opens and filters, the price-step selector calls the backend, and no visible control or label
has clipped text (scrollWidth > clientWidth). Needs esbuild and Playwright with Chrome (sandbox tooling).
Usage: python tools/ui_smoke.py [--screens out_dir]
"""
import http.server, json, os, shutil, socketserver, subprocess, sys, tempfile, threading

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
MOCK = os.path.join(ROOT, "tools", "ui-mock")
ESBUILD = shutil.which("esbuild") or "/opt/npm-tools/node_modules/.bin/esbuild"
out = tempfile.mkdtemp(prefix="tv-ui-")
subprocess.run([ESBUILD, os.path.join(ROOT, "src/app/main.tsx"), "--bundle", "--format=esm", "--jsx=automatic", "--loader:.css=css",
    f"--outdir={out}", "--log-level=warning",
    f"--alias:lightweight-charts={MOCK}/lightweight-charts/index.js",
    f"--alias:@tauri-apps/api/core={MOCK}/@tauri-apps/api/core.js",
    f"--alias:@tauri-apps/api/event={MOCK}/@tauri-apps/api/event.js"], check=True)
open(os.path.join(out, "index.html"), "w").write('<!doctype html><html><head><meta charset="utf-8"><link rel="stylesheet" href="main.css"></head><body><div id="root"></div><script type="module" src="main.js"></script></body></html>')

class Q(http.server.SimpleHTTPRequestHandler):
    def __init__(self, *a, **k): super().__init__(*a, directory=out, **k)
    def log_message(self, *a): pass
srv = socketserver.TCPServer(("127.0.0.1", 0), Q); port = srv.server_address[1]
threading.Thread(target=srv.serve_forever, daemon=True).start()

CLIP_JS = """() => [...document.querySelectorAll('button, .chip, .meta, h1, h2, label, .book-mid span, .picker-meta, .disclaimer, .notice span, .venue-card p')]
  .filter(e => e.offsetParent !== null && !e.classList.contains('sr') && getComputedStyle(e).textOverflow !== 'ellipsis' && e.scrollWidth > e.clientWidth + 1)
  .map(e => (e.className || e.tagName) + ': ' + e.textContent.trim().slice(0, 60))"""

from playwright.sync_api import sync_playwright
screens = sys.argv[sys.argv.index("--screens") + 1] if "--screens" in sys.argv else None
problems, results = [], {}
def set_theme(pg, v):
    pg.click(".menu-btn"); pg.wait_for_timeout(60)
    pg.select_option(".modal .theme-select", v); pg.wait_for_timeout(60)
    pg.keyboard.press("Escape"); pg.wait_for_timeout(80)


with sync_playwright() as p:
    b = p.chromium.launch(executable_path="/usr/bin/google-chrome")
    for loc, label in [("en-US", "English"), ("ru-RU", "Русский"), ("es-US", "Español")]:
        pg = b.new_page(viewport={"width": 1366, "height": 768})
        errs = []
        pg.on("pageerror", lambda e: errs.append(str(e)))
        pg.goto(f"http://127.0.0.1:{port}/index.html"); pg.wait_for_timeout(300)
        pg.evaluate("localStorage.clear()"); pg.reload(); pg.wait_for_timeout(300)
        pg.click(f"text={label}"); pg.wait_for_timeout(150)
        clipped = pg.evaluate(CLIP_JS)
        if screens: pg.screenshot(path=f"{screens}/welcome-{loc}.png")
        pg.click("button.primary:not([disabled])"); pg.wait_for_timeout(500)
        clipped += pg.evaluate(CLIP_JS)
        pg.click(".pairtabs .picker-btn"); pg.wait_for_timeout(100)
        dom_rows = pg.locator(".picker-row").count()
        pg.evaluate("document.querySelector('.picker-list').scrollTop = 1e9"); pg.wait_for_timeout(100)
        last_visible = pg.locator(".picker-row", has_text="T799-USDC").count()
        meta = pg.inner_text(".picker-meta .count")
        first = lambda: pg.locator(".picker-row .sym").first.inner_text().replace("\n", "")
        pg.evaluate("document.querySelector('.picker-list').scrollTop = 0"); pg.wait_for_timeout(60)
        pg.click(".sort-change"); pg.wait_for_timeout(60); by_change = first()
        pg.click(".sort-change"); pg.wait_for_timeout(60); by_change_asc = first()
        pg.click(".sort-volume"); pg.wait_for_timeout(60); by_volume = first()
        if screens: pg.screenshot(path=f"{screens}/picker-sorted-{loc}.png")
        pg.click(".sort-price"); pg.wait_for_timeout(60); by_price = first()
        pg.click(".sort-price"); pg.click(".sort-price"); pg.wait_for_timeout(60)
        sort_ok = (by_change, by_change_asc, by_volume, by_price) == ("BTC-USD", "ETH-USD", "BTC-USD", "BTC-USD") and pg.locator(".sort.on").count() == 0
        pg.fill("#instrument-search", "eth"); pg.wait_for_timeout(100)
        found = pg.locator(".picker-row").count()
        if screens: pg.screenshot(path=f"{screens}/picker-{loc}.png")
        clipped += pg.evaluate(CLIP_JS)
        pg.keyboard.press("Escape")
        pg.select_option(".step select", "10"); pg.wait_for_timeout(50)
        modes_ok = True
        for m in ["ticks", "candles:300", "candles:14400", "candles:86400", "candles"]:
            pg.select_option(".chart-head select", m); pg.wait_for_timeout(120)
            if pg.locator(".crash").count(): modes_ok = False
            if screens and m == "candles:14400": pg.screenshot(path=f"{screens}/candles4h-{loc}.png")
            if m == "ticks":
                set_theme(pg, "dark")
                pg.mouse.move(500, 400); pg.wait_for_timeout(80)
                if screens: pg.screenshot(path=f"{screens}/ticks-all-{loc}.png")
                pg.mouse.move(880, 300)
                for _ in range(5): pg.mouse.wheel(0, 120); pg.wait_for_timeout(20)
                pg.wait_for_timeout(60)
                if screens: pg.screenshot(path=f"{screens}/ticks-yzoom-{loc}.png")
                pg.mouse.move(500, 400)
                for _ in range(14): pg.mouse.wheel(0, 120); pg.wait_for_timeout(20)
                pg.wait_for_timeout(80)
                if screens: pg.screenshot(path=f"{screens}/ticks-zoomout-{loc}.png")
                for _ in range(8): pg.mouse.wheel(0, -120); pg.wait_for_timeout(20)
                if pg.locator(".tape-live").count() != 1: modes_ok = False  # zoomed in at the cursor away from the newest trades
                pg.dblclick(".tape canvas"); pg.wait_for_timeout(60)
                if pg.locator(".tape-live").count() != 0: modes_ok = False
                pg.select_option(".tape-filter", "1000"); pg.wait_for_timeout(60)
                pg.mouse.move(500, 400); pg.wait_for_timeout(80)
                if screens: pg.screenshot(path=f"{screens}/ticks-{loc}.png")
                set_theme(pg, "light")
                if pg.evaluate("document.documentElement.dataset.theme") != "light": modes_ok = False
                if screens: pg.screenshot(path=f"{screens}/ticks-light-{loc}.png")
                set_theme(pg, "dark")
        clipped += pg.evaluate(CLIP_JS)
        # drag the book divider 120 px left: the book grows, the size is saved in settings
        box = pg.locator(".split-book").bounding_box()
        before = pg.locator(".book").bounding_box()["width"]
        pg.mouse.move(box["x"] + 3, box["y"] + 200); pg.mouse.down(); pg.mouse.move(box["x"] - 117, box["y"] + 200, steps=6); pg.mouse.up(); pg.wait_for_timeout(80)
        after = pg.locator(".book").bounding_box()["width"]
        saved = pg.evaluate("JSON.parse(localStorage.getItem('ctt.settings') || '{}')")
        resize_ok = 110 <= after - before <= 130 and "layout" in json.dumps(saved)
        tb = pg.locator(".split-trades").bounding_box()
        th = pg.locator(".trades").bounding_box()["height"]
        pg.mouse.move(tb["x"] + 100, tb["y"] + 3); pg.mouse.down(); pg.mouse.move(tb["x"] + 100, tb["y"] - 77, steps=6); pg.mouse.up(); pg.wait_for_timeout(80)
        resize_ok = resize_ok and 70 <= pg.locator(".trades").bounding_box()["height"] - th <= 90
        if screens: pg.screenshot(path=f"{screens}/resized-{loc}.png")
        pg.dblclick(".split-book"); pg.wait_for_timeout(60)
        resize_ok = resize_ok and abs(pg.locator(".book").bounding_box()["width"] - 340) < 3
        # deep book: 100 levels per side, each half scrolls, best ask sits next to the spread
        book_rows = pg.locator(".bids .book-row").count()
        asks_box = pg.locator(".asks").bounding_box(); best_ask = pg.locator(".asks .book-row").first.bounding_box()
        book_ok = book_rows == 100 and abs((asks_box["y"] + asks_box["height"]) - (best_ask["y"] + best_ask["height"])) < 2 and pg.locator(".book-row.big").count() >= 1
        pg.locator(".bids").hover(); pg.mouse.wheel(0, 600); pg.wait_for_timeout(60)
        book_ok = book_ok and pg.evaluate("document.querySelector('.bids').scrollTop") > 0
        # chart / book trading with hotkeys
        pos_ok = False
        tab = lambda name: pg.click(f".tabbar button >> nth={['balance','positions','orders','closed','alerts','reports','log','trades'].index(name)}")
        demo_ok = pg.locator(".tradebar .presets button.on").count() == 1
        pg.locator(".bids .book-row").nth(5).dblclick(modifiers=["Control"]); pg.wait_for_timeout(150)
        tab("orders"); pg.wait_for_timeout(60)
        demo_ok = demo_ok and pg.locator(".tabbody .tbl tbody tr").count() == 1 and pg.locator(".book-row.mine").count() == 1
        demo_ok = demo_ok and pg.locator(".tradebar [role=status].ok").count() == 1
        p0 = pg.locator(".tabbody .tbl tbody tr td").nth(4).inner_text()
        pg.locator(".bids .book-row").nth(9).click(modifiers=["Alt"]); pg.wait_for_timeout(150)
        p1 = pg.locator(".tabbody .tbl tbody tr td").nth(4).inner_text()
        demo_ok = demo_ok and p0 != p1
        if screens: pg.screenshot(path=f"{screens}/hotkey-order-{loc}.png")
        pg.keyboard.press("Alt+KeyC"); pg.wait_for_timeout(150)
        demo_ok = demo_ok and pg.locator(".tabbody .tbl").count() == 0
        pg.select_option(".tradebar select", "market")
        pg.locator(".asks .book-row").nth(3).dblclick(modifiers=["Control"]); pg.wait_for_timeout(150)
        tab("closed"); pg.wait_for_timeout(60)
        demo_ok = demo_ok and pg.locator(".tabbody .tbl tbody tr").count() >= 2
        # separate positions with TP / SL: TP 1 % on, a second market buy → two positions; merge; edit SL; close one
        pg.check(".tradebar .tpsl.tp input[type=checkbox]")
        pg.locator(".asks .book-row").nth(3).dblclick(modifiers=["Control"]); pg.wait_for_timeout(150)
        tab("positions"); pg.wait_for_timeout(60)
        pos_ok = pg.locator(".tbl.positions tbody tr").count() == 2 and pg.input_value(".tbl.positions tbody tr >> nth=1 >> input.stop.tp") != ""
        pg.locator(".asks .book-row").nth(3).dblclick(modifiers=["Control"]); pg.wait_for_timeout(150)
        pos_ok = pos_ok and pg.locator(".tbl.positions tbody tr").count() == 3
        pg.check(".tbl.positions tbody tr >> nth=1 >> input[type=checkbox]"); pg.check(".tbl.positions tbody tr >> nth=2 >> input[type=checkbox]")
        pg.click(".tbl-actions .merge-btn"); pg.wait_for_timeout(150)
        pos_ok = pos_ok and pg.locator(".tbl.positions tbody tr").count() == 2
        pg.fill(".tbl.positions tbody tr >> nth=0 >> input.stop.sl", "60000"); pg.keyboard.press("Enter"); pg.wait_for_timeout(150)
        pos_ok = pos_ok and pg.input_value(".tbl.positions tbody tr >> nth=0 >> input.stop.sl") == "60000"
        pos_ok = pos_ok and pg.evaluate("(window.__priceLines || []).some((l) => String(l.title).startsWith('SL #'))")
        if screens: pg.screenshot(path=f"{screens}/positions-{loc}.png")
        # split position #1 into 3 parts from the table, then by clicking its entry line on the chart
        pg.click(".tbl.positions tbody tr >> nth=0 >> button.split-btn"); pg.wait_for_timeout(60)
        if screens: pg.screenshot(path=f"{screens}/split-{loc}.png")
        pg.click(".split-parts button >> nth=1"); pg.wait_for_timeout(150)
        pos_ok = pos_ok and pg.locator(".tbl.positions tbody tr").count() == 4
        cb2 = pg.locator(".chart-panel .chart-canvas").first.bounding_box()
        pg.mouse.click(cb2["x"] + 300, cb2["y"] + 80); pg.wait_for_timeout(80)
        pos_ok = pos_ok and pg.locator(".split-menu").count() == 1
        pg.keyboard.press("Escape"); pg.wait_for_timeout(60)
        pos_ok = pos_ok and pg.locator(".split-menu").count() == 0
        # many positions: split into 6 → the tab scrolls; header checkbox selects all
        pg.click(".tbl.positions tbody tr >> nth=2 >> button.split-btn"); pg.click(".split-parts button >> nth=4"); pg.wait_for_timeout(150)
        pg.click(".tbl.positions tbody tr >> nth=3 >> button.split-btn"); pg.click(".split-parts button >> nth=4"); pg.wait_for_timeout(150)
        scroll_ok = pg.evaluate("(() => { const b = document.querySelector('.tabbody'); b.scrollTop = 1e6; return b.scrollHeight > b.clientHeight && b.scrollTop > 0; })()")
        pg.check(".tbl.positions thead input[type=checkbox]"); pg.wait_for_timeout(40)
        n_rows = pg.locator(".tbl.positions tbody tr").count()
        sel_ok = pg.locator(".tbl.positions tbody input[type=checkbox]:checked").count() == n_rows
        pg.click(".tbl-actions .merge-btn"); pg.wait_for_timeout(150)  # merge all (one pair)
        merged_rows = pg.locator(".tbl.positions tbody tr").count()
        if not (scroll_ok and sel_ok and merged_rows == 1): print("positions debug", loc, scroll_ok, sel_ok, n_rows, merged_rows, flush=True)
        pos_ok = pos_ok and scroll_ok and sel_ok and merged_rows == 1
        pg.locator(".asks .book-row").nth(3).dblclick(modifiers=["Control"]); pg.wait_for_timeout(150)
        pg.locator(".asks .book-row").nth(3).dblclick(modifiers=["Control"]); pg.wait_for_timeout(150)
        pg.click(".tbl.positions tbody tr >> nth=0 >> button.bad"); pg.wait_for_timeout(150)
        pos_ok = pos_ok and pg.locator(".tbl.positions tbody tr").count() == 2 and pg.locator(".tradebar [role=status].ok").count() == 1
        pg.uncheck(".tradebar .tpsl.tp input[type=checkbox]")
        demo_ok = demo_ok and pos_ok
        pg.keyboard.press("Alt+KeyP"); pg.wait_for_timeout(150)
        demo_ok = demo_ok and "panic" not in (pg.locator(".tradebar [role=status].bad").all_inner_texts() or [""])[0].lower()
        tab("reports"); pg.wait_for_timeout(60); demo_ok = demo_ok and pg.locator(".report-totals").count() == 1 and pg.locator(".tbl.closed-positions tbody tr").count() >= 2
        tab("alerts"); pg.wait_for_timeout(30)
        tab("balance"); pg.wait_for_timeout(60)
        if screens: pg.screenshot(path=f"{screens}/demo-balance-{loc}.png")
        pg.select_option(".tradebar select", "limit")
        pg.keyboard.press("Control+Shift+Slash"); pg.wait_for_timeout(60); demo_ok = demo_ok and pg.locator(".hints").count() == 1
        if screens: pg.screenshot(path=f"{screens}/hints-{loc}.png")
        pg.keyboard.press("Control+Shift+Slash"); pg.wait_for_timeout(60); demo_ok = demo_ok and pg.locator(".hints").count() == 0
        # settings: rebind "cancel all" to Alt+X
        pg.click(".menu-btn"); pg.wait_for_timeout(60)
        pg.click(".modal-tabs button >> nth=3"); pg.wait_for_timeout(60)
        pg.click(".hk tbody tr >> nth=7 >> button"); pg.keyboard.press("Alt+KeyX"); pg.wait_for_timeout(80)
        if screens: pg.screenshot(path=f"{screens}/settings-hotkeys-{loc}.png")
        pg.keyboard.press("Escape"); pg.wait_for_timeout(80)
        saved = pg.evaluate("localStorage.getItem('ctt.settings') || ''")
        demo_ok = demo_ok and "alt+KeyX" in saved and pg.locator(".modal").count() == 0
        # pair tabs: add ETH-USD, then close it
        pg.click(".pairtabs .picker-btn"); pg.fill("#instrument-search", "eth"); pg.keyboard.press("Enter"); pg.wait_for_timeout(150)
        demo_ok = demo_ok and pg.locator(".pairtab").count() == 2 and "ETH" in pg.locator(".pairtab.on").inner_text()
        pg.click(".pairtab.on .pairtab-x"); pg.wait_for_timeout(150)
        demo_ok = demo_ok and pg.locator(".pairtab").count() == 1 and "BTC" in pg.locator(".pairtab.on").inner_text()
        # candle chart: Ctrl + double click places a buy at the clicked price; its line is drawn
        pg.locator(".chart-panel .chart-canvas").first.dblclick(modifiers=["Control"], position={"x": 300, "y": 120}); pg.wait_for_timeout(150)
        tab("orders"); pg.wait_for_timeout(60)
        demo_ok = demo_ok and pg.locator(".tabbody .tbl tbody tr").count() == 1 and pg.evaluate("(window.__priceLines || []).length") >= 1
        # drag the order line 30 px down: the order moves
        cbox = pg.locator(".chart-panel .chart-canvas").first.bounding_box()
        before_px = pg.locator(".tabbody .tbl tbody tr td").nth(4).inner_text()
        pg.mouse.move(cbox["x"] + 300, cbox["y"] + 120); pg.mouse.down(); pg.mouse.move(cbox["x"] + 300, cbox["y"] + 150, steps=5); pg.mouse.up(); pg.wait_for_timeout(150)
        after_px = pg.locator(".tabbody .tbl tbody tr td").nth(4).inner_text()
        drag_ok = before_px != after_px
        pg.keyboard.press("Alt+KeyX"); pg.wait_for_timeout(150)
        demo_ok = demo_ok and drag_ok and pg.locator(".tabbody .tbl").count() == 0
        # a chart action on a plain key: rebind "buy" to B, point at the chart, press B
        pg.click(".menu-btn"); pg.click(".modal-tabs button >> nth=3")
        pg.click(".hk tbody tr >> nth=1 >> button"); pg.keyboard.press("KeyB"); pg.wait_for_timeout(60); pg.keyboard.press("Escape"); pg.wait_for_timeout(80)
        pg.mouse.move(cbox["x"] + 300, cbox["y"] + 140); pg.wait_for_timeout(40); pg.keyboard.press("KeyB"); pg.wait_for_timeout(150)
        key_ok = pg.locator(".tabbody .tbl tbody tr").count() == 1
        pg.keyboard.press("Alt+KeyX"); pg.wait_for_timeout(120)
        pg.click(".menu-btn"); pg.click(".modal-tabs button >> nth=3"); pg.click(".hk > button"); pg.keyboard.press("Escape"); pg.wait_for_timeout(80)
        # chart type is kept per pair
        pg.select_option(".chart-head select", "ticks"); pg.wait_for_timeout(80)
        pg.click(".pairtabs .picker-btn"); pg.fill("#instrument-search", "eth"); pg.keyboard.press("Enter"); pg.wait_for_timeout(150)
        eth_mode = pg.input_value(".chart-head select")
        pg.click(".pairtab >> nth=0 >> .pairtab-name"); pg.wait_for_timeout(150)
        mode_ok = eth_mode == "candles" and pg.input_value(".chart-head select") == "ticks"
        pg.click(".pairtab >> nth=1 >> .pairtab-x"); pg.select_option(".chart-head select", "candles"); pg.wait_for_timeout(80)
        demo_ok = demo_ok and key_ok and mode_ok
        # risk: max order 10 USD → a 25 USD buy is refused with the reason; the log shows it; recording toggle
        pg.click(".menu-btn"); pg.click(".modal-tabs button >> nth=2"); pg.wait_for_timeout(40)
        pg.fill(".modal input[name=max-order]", "10"); pg.click(".modal button.primary"); pg.wait_for_timeout(100)
        pg.click(".modal-tabs button >> nth=4"); pg.check(".modal label.check input"); pg.wait_for_timeout(80)
        if screens: pg.screenshot(path=f"{screens}/settings-data-{loc}.png")
        rec_ok = pg.evaluate("!!window.__recordOn") and ("МБ" in pg.inner_text(".modal") or "MB" in pg.inner_text(".modal")) and pg.locator(".modal .journal-info").count() == 1
        pg.click(".modal-tabs button >> nth=2"); pg.fill(".modal input[name=max-order]", ""); pg.keyboard.press("Escape"); pg.wait_for_timeout(60)
        pg.wait_for_timeout(100)
        pg.locator(".asks .book-row").nth(3).dblclick(modifiers=["Control"])
        try:
            pg.wait_for_selector(".tradebar .tb-refusal", timeout=1500)
            pg.wait_for_timeout(5600)  # a risk refusal stays until dismissed
            risk_ok = pg.locator(".tradebar .tb-refusal").count() == 1 and "10" in pg.inner_text(".tradebar .tb-refusal")
            if screens: pg.screenshot(path=f"{screens}/risk-refusal-{loc}.png")
            pg.click(".tradebar .tb-refusal .link"); pg.wait_for_timeout(80)
            risk_ok = risk_ok and pg.locator(".modal input[name=max-order]").count() == 1 and pg.locator(".tradebar .tb-refusal").count() == 0
            pg.keyboard.press("Escape"); pg.wait_for_timeout(60)
        except Exception:
            risk_ok = False; print("risk debug", loc, pg.evaluate("JSON.stringify(window.__invokes.slice(-6))"), flush=True)
        tab("log")
        try:
            pg.wait_for_selector(".tbl.log tr.log-rejected", timeout=2000)  # state refresh (every 500 ms)
        except Exception:
            risk_ok = False
        if screens: pg.screenshot(path=f"{screens}/log-{loc}.png")
        pg.click(".menu-btn"); pg.click(".modal-tabs button >> nth=2"); pg.fill(".modal input[name=max-order]", ""); pg.click(".modal button.primary"); pg.keyboard.press("Escape"); pg.wait_for_timeout(60)
        demo_ok = demo_ok and risk_ok and rec_ok
        # header: market / account / trading type selectors (only spot, demo, manual available yet)
        sel_ok = pg.locator(".topbar select.mode-select").count() == 3 and pg.locator(".topbar select.mode-trading option").count() == 4 \
            and pg.locator(".topbar select.mode-select option:disabled").count() == 5
        # replay: pick a recorded day, the bar shows, speed changes, leaving starts the live feed again
        pg.click(".topbar .replay-open"); pg.wait_for_selector(".replay-dialog tr.replay-day", timeout=2000)
        replay_ok = pg.locator(".replay-dialog tr.replay-day").count() == 2
        if screens: pg.screenshot(path=f"{screens}/replay-dialog-{loc}.png")
        pg.click(".replay-dialog tr.replay-day >> nth=0 >> button.primary")
        try:
            pg.wait_for_selector(".replay-bar", timeout=2000)
            pg.click(".replay-bar .presets button >> nth=4"); pg.wait_for_timeout(400)
            replay_ok = replay_ok and pg.evaluate("window.__replay && window.__replay.speed") == 100 and pg.locator(".topbar .chip-replay").count() == 1
            if screens: pg.screenshot(path=f"{screens}/replay-bar-{loc}.png")
            pg.click(".replay-bar button.primary"); pg.wait_for_timeout(400)
            calls = [c for c, _ in pg.evaluate("window.__invokes")]
            replay_ok = replay_ok and pg.locator(".replay-bar").count() == 0 and calls[-3:].count("start_feed") >= 1 or (replay_ok and pg.locator(".replay-bar").count() == 0 and "start_feed" in calls[calls.index("replay_stop"):])
        except Exception as ex:
            replay_ok = False; print("replay debug", loc, ex, flush=True)
        demo_ok = demo_ok and sel_ok and replay_ok
        tab("trades")
        clipped += pg.evaluate(CLIP_JS)
        invokes = pg.evaluate("window.__invokes")
        if screens: pg.screenshot(path=f"{screens}/workspace-{loc}.png")
        crash = pg.locator(".crash").count()
        r = {"page_errors": errs, "crash_boxes": crash, "clipped": sorted(set(clipped)), "eth_results": found, "dom_rows_of_804": dom_rows, "last_pair_reachable": last_visible == 1, "meta": meta, "sort_ok": sort_ok, "sorted_first": [by_change, by_change_asc, by_volume, by_price],
             "step_call": ["set_book_step", {"step": "10"}] in invokes, "chart_modes": modes_ok, "resize_ok": resize_ok, "book_ok": book_ok, "demo_ok": demo_ok, "drag_ok": drag_ok, "pos_ok": pos_ok, "risk_ok": risk_ok, "rec_ok": rec_ok, "sel_ok": sel_ok, "replay_ok": replay_ok, "key_ok": key_ok, "mode_ok": mode_ok,
             "mode_calls": [a["mode"] for c, a in pg.evaluate("window.__invokes") if c == "set_chart_mode"]}
        results[loc] = r
        if errs or crash or r["clipped"] or found != 1 or not sort_ok or dom_rows > 60 or last_visible != 1 or "804" not in meta.replace("\u00a0", "").replace(",", "").replace(" ", "") or not r["step_call"] or not modes_ok or not resize_ok or not book_ok or not demo_ok or "ticks" not in r["mode_calls"] or "candles:86400" not in r["mode_calls"]:
            problems.append(loc)
        pg.close()
    b.close()
srv.shutdown()
print(json.dumps(results, ensure_ascii=False, indent=1))
print("FAIL ui smoke:" if problems else "PASS ui smoke: 3 locales", ", ".join(problems))
sys.exit(1 if problems else 0)
