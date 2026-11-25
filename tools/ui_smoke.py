#!/usr/bin/env python3
"""UI smoke test on mocked backend data, in en-US / ru-RU / es-US.

Checks, per language: welcome and workspace render without page errors or error boxes, the instrument
picker opens and filters, the price-step selector calls the backend, and no visible control or label
has clipped text (scrollWidth > clientWidth). Needs esbuild and Playwright with Chrome (sandbox tooling).
Usage: python tools/ui_smoke.py [--screens out_dir]
"""
import sys, http.server, json, os, shutil, socketserver, subprocess, sys, tempfile, threading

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
        # quote filter: USDC shows only the -USDC pairs, «all» everything again
        pg.click(".quote-filter .q-USDC"); pg.wait_for_timeout(60)
        usdc_txt = pg.locator(".picker-meta .count").inner_text()
        sort_ok = sort_ok and first().endswith("-USDC")
        pg.click(".quote-filter .q-USD"); pg.wait_for_timeout(60)
        sort_ok = sort_ok and pg.locator(".picker-row .sym").filter(has_text="USDC").count() == 0
        pg.click(".quote-filter .q-all"); pg.wait_for_timeout(60)
        sort_ok = sort_ok and pg.locator(".picker-meta .count").inner_text() != usdc_txt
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
        book_ok = book_ok and pg.locator(".book-stats").count() == 1 and "±0" in pg.locator(".book-stats").inner_text()
        if not book_ok: print("book stats debug", loc, pg.locator(".book-stats").count(), file=sys.stderr)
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
        # (Alt + click waits ~280 ms: Alt + double click is bound too)
        pg.locator(".bids .book-row").nth(9).click(modifiers=["Alt"]); pg.wait_for_timeout(450)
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
        # alerts: two signals; «Clear alerts» hides them (kept in the log)
        tab("alerts"); pg.wait_for_timeout(30)
        alerts_ok = pg.locator(".tbl.alerts tbody tr").count() == 2
        pg.click(".clear-alerts"); pg.wait_for_timeout(60)
        alerts_ok = alerts_ok and pg.locator(".tbl.alerts").count() == 0
        demo_ok = demo_ok and alerts_ok
        if not alerts_ok: print("alerts debug", loc, file=sys.stderr)
        tab("balance"); pg.wait_for_timeout(60)
        if screens: pg.screenshot(path=f"{screens}/demo-balance-{loc}.png")
        pg.select_option(".tradebar select", "limit")
        pg.keyboard.press("Control+Shift+Slash"); pg.wait_for_timeout(60); demo_ok = demo_ok and pg.locator(".hints").count() == 1
        if screens: pg.screenshot(path=f"{screens}/hints-{loc}.png")
        pg.keyboard.press("Control+Shift+Slash"); pg.wait_for_timeout(60); demo_ok = demo_ok and pg.locator(".hints").count() == 0
        # settings: rebind "cancel all" to Alt+X
        pg.click(".menu-btn"); pg.wait_for_timeout(60)
        pg.click(".modal-tabs button >> nth=3"); pg.wait_for_timeout(60)
        pg.click(".hk tbody tr >> nth=12 >> button"); pg.keyboard.press("Alt+KeyX"); pg.wait_for_timeout(80)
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
        # Alt + double click on the chart below the price: a long (buy limit)
        pg.locator(".chart-panel .chart-canvas").first.dblclick(modifiers=["Alt"], position={"x": 300, "y": int(cbox["height"]) - 32}); pg.wait_for_timeout(200)
        side_ok = pg.locator(".tabbody .tbl tbody tr").count() == 1
        if not side_ok: print("side:", cbox, pg.locator(".tradebar [role=status]").all_inner_texts(), file=sys.stderr)
        pg.keyboard.press("Alt+KeyX"); pg.wait_for_timeout(150)
        demo_ok = demo_ok and side_ok
        # a chart action on a plain key: rebind "buy" to B, point at the chart, press B
        pg.click(".menu-btn"); pg.click(".modal-tabs button >> nth=3")
        pg.click(".hk tbody tr >> nth=1 >> button"); pg.keyboard.press("KeyB"); pg.wait_for_timeout(60); pg.keyboard.press("Escape"); pg.wait_for_timeout(80)
        pg.mouse.move(cbox["x"] + 300, cbox["y"] + 140); pg.wait_for_timeout(40); pg.keyboard.press("KeyB"); pg.wait_for_timeout(150)
        key_ok = pg.locator(".tabbody .tbl tbody tr").count() == 1
        pg.keyboard.press("Alt+KeyX"); pg.wait_for_timeout(120)
        # a buy on a plain double click: «no key» + «double click» picked from the two lists
        pg.click(".menu-btn"); pg.click(".modal-tabs button >> nth=3")
        pg.locator(".hk tbody tr >> nth=1 >> .hk-pick select >> nth=0").select_option("")
        pg.locator(".hk tbody tr >> nth=1 >> .hk-pick select >> nth=1").select_option("dblclick"); pg.wait_for_timeout(60)
        if screens: pg.screenshot(path=f"{screens}/settings-hotkeys-plain-{loc}.png")
        pg.keyboard.press("Escape"); pg.wait_for_timeout(80)
        pg.locator(".chart-panel .chart-canvas").first.dblclick(position={"x": 300, "y": 140}); pg.wait_for_timeout(200)
        plain_ok = pg.locator(".tabbody .tbl tbody tr").count() == 1
        if not plain_ok: print("plain dblclick debug", loc, pg.locator(".tradebar [role=status]").all_inner_texts(), file=sys.stderr)
        key_ok = key_ok and plain_ok
        pg.keyboard.press("Alt+KeyX"); pg.wait_for_timeout(120)
        pg.click(".menu-btn"); pg.click(".modal-tabs button >> nth=3"); pg.click(".hk > button"); pg.keyboard.press("Escape"); pg.wait_for_timeout(80)
        # chart type is kept per pair
        # (a pair without a saved choice opens with the tick chart, the main one)
        pg.select_option(".chart-head select", "candles:300"); pg.wait_for_timeout(80)
        pg.click(".pairtabs .picker-btn"); pg.fill("#instrument-search", "eth"); pg.keyboard.press("Enter"); pg.wait_for_timeout(150)
        eth_mode = pg.input_value(".chart-head select")
        pg.click(".pairtab >> nth=0 >> .pairtab-name"); pg.wait_for_timeout(150)
        mode_ok = eth_mode == "ticks" and pg.input_value(".chart-head select") == "candles:300"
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
        sel_ok = pg.locator(".topbar select.mode-select").count() == 2 and pg.locator(".topbar select.mode-trading").count() == 0 \
            and pg.locator(".topbar select.mode-select option:disabled").count() == 1 and pg.locator(".topbar .strategies-open .mode-badge").count() >= 1
        # futures: the busiest perp opens, tab and title say "ETH PERP", contract chip, leverage slider; orders carry leverage;
        # back to spot → BTC-USD
        pg.select_option(".topbar select.mode-market", "futures"); pg.wait_for_timeout(400)
        fut_ok = pg.locator(".chart-head h2").inner_text() == "ETH PERP" and pg.locator(".chart-head .fut-chip").count() == 1 \
            and pg.locator(".pairtab.on .pairtab-name").inner_text().replace("\n", " ").strip() == "ETH PERP"
        fut_ok = fut_ok and "USD" in pg.locator(".tradebar").inner_text() and "20DEC30" not in pg.locator(".tradebar").inner_text()
        # leverage slider (venue maximum 10×), set 3×; a buy from the book sends contracts with that leverage
        fut_ok = fut_ok and pg.locator(".lev-slider input").get_attribute("max") == "10"
        pg.locator(".lev-slider input").fill("3"); pg.wait_for_timeout(60)
        fut_ok = fut_ok and "3×" in pg.locator(".lev-slider").inner_text()
        pg.fill(".tradebar .size-input", "3000"); pg.keyboard.press("Enter"); pg.wait_for_timeout(60)
        pg.locator(".chart-panel .chart-canvas").first.dblclick(modifiers=["Control"], position={"x": 300, "y": 60}); pg.wait_for_timeout(200)
        fp = pg.evaluate("window.__futPlace || null")
        fut_ok = fut_ok and fp is not None and fp.get("leverage") == 3 and fp.get("contract") == "0.1"
        if not fut_ok: print("futures place debug", loc, fp, pg.locator(".tradebar [role=status]").all_inner_texts(), file=sys.stderr)
        if screens: pg.screenshot(path=f"{screens}/futures-{loc}.png")
        pg.click(".tradebar .presets button >> nth=0"); pg.wait_for_timeout(40)
        # grid on futures with small amounts: orders below one contract go in as 1 contract (not skipped)
        pg.evaluate("window.__futPlace = null")
        pg.keyboard.down("KeyG"); pg.locator(".chart-panel .chart-canvas").first.click(position={"x": 300, "y": 90}); pg.keyboard.up("KeyG"); pg.wait_for_timeout(400)
        gp = pg.evaluate("window.__futPlace || null")
        fut_ok = fut_ok and gp is not None and gp.get("size") == "1"
        if gp is None: print("futures grid debug", loc, pg.locator(".tradebar [role=status]").all_inner_texts(), file=sys.stderr)
        pg.select_option(".topbar select.mode-market", "spot"); pg.wait_for_timeout(400)
        fut_ok = fut_ok and pg.locator(".chart-head h2").inner_text() == "BTC-USD"
        if not fut_ok: print("futures debug", loc, pg.locator(".chart-head h2").inner_text(), pg.locator(".pairtab.on").inner_text(), flush=True)
        sel_ok = sel_ok and fut_ok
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
        # settings → storage: sizes, two-step "delete all" for recordings
        pg.click(".menu-btn"); pg.click(".modal-tabs button >> nth=5"); pg.wait_for_selector(".storage-area", timeout=2000)
        st_ok = pg.locator(".storage-area").count() == 4 and ("5,03" in pg.inner_text(".modal") or "5.03" in pg.inner_text(".modal")) and "51" in pg.inner_text(".storage-area[data-area=journal]")
        if screens: pg.screenshot(path=f"{screens}/settings-storage-{loc}.png")
        btn = pg.locator(".storage-area[data-area=recordings] button >> nth=1")
        btn.click(); st_ok = st_ok and pg.locator(".storage-area[data-area=recordings] button.danger").count() == 1 and not pg.evaluate("!!window.__recCleaned")
        btn.click(); pg.wait_for_selector(".storage-result", timeout=2000)
        st_ok = st_ok and pg.evaluate("!!window.__recCleaned")
        pg.keyboard.press("Escape"); pg.wait_for_timeout(60)
        # market analysis: rows of the scanner, trends "short | -49°", sorting, USDC, click a pair → it opens
        pg.click(".topbar .market-open"); pg.wait_for_selector(".scan-table tbody tr", timeout=2000)
        mk_ok = pg.locator(".scan-table tbody tr").count() == 3 and "short | -49°" in pg.locator(".scan-table tbody tr >> nth=0").inner_text()
        if screens: pg.screenshot(path=f"{screens}/market-analysis-{loc}.png")
        pg.click(".market-analysis .q-USDC"); pg.wait_for_timeout(300)
        mk_ok = mk_ok and "ETH-USDC" in pg.locator(".scan-table").inner_text()
        pg.click(".market-analysis .q-USD"); pg.wait_for_timeout(300)
        # a filter: 24h volume above 500m → only BTC passes; then back to all pairs
        pg.select_option(".market-analysis select[name=scan-filter]", "+"); pg.wait_for_timeout(100)
        pg.fill(".scan-filter-editor .scan-cond-v", "500m")
        pg.click(".scan-filter-save"); pg.wait_for_timeout(400)
        mk_ok = mk_ok and pg.locator(".scan-table tbody tr").count() == 1 and "BTC-USD" in pg.locator(".scan-table tbody").inner_text()
        if screens: pg.screenshot(path=f"{screens}/market-filter-{loc}.png")
        if not mk_ok: print("market filter debug", loc, pg.locator(".scan-table tbody tr").count(), file=sys.stderr)
        # futures: the table of US futures, and a futures filter (market «Фьючерсы») shows the futures table
        pg.click(".market-analysis .q-FUT"); pg.wait_for_timeout(300)
        fut_ok = "BIP-20DEC30-CDE" in pg.locator(".scan-table").inner_text()
        pg.click(".market-analysis .q-USD"); pg.wait_for_timeout(300)
        pg.select_option(".market-analysis select[name=scan-filter]", "+"); pg.wait_for_timeout(100)
        pg.select_option(".scan-filter-editor select[name=scan-filter-market]", "futures")
        pg.fill(".scan-filter-editor .scan-cond-v", "500m")
        pg.click(".scan-filter-save"); pg.wait_for_timeout(500)
        fut_ok = fut_ok and pg.locator(".scan-table tbody tr").count() == 1 and "BIP-20DEC30-CDE" in pg.locator(".scan-table tbody").inner_text()
        fut_ok = fut_ok and any(f.get("market") == "futures" for f in pg.evaluate("window.__scanFilters || []"))
        if screens: pg.screenshot(path=f"{screens}/market-futures-filter-{loc}.png")
        if not fut_ok: print("market futures debug", loc, pg.locator(".scan-table tbody tr").count(), pg.evaluate("JSON.stringify(window.__scanFilters)"), file=sys.stderr)
        mk_ok = mk_ok and fut_ok
        pg.select_option(".market-analysis select[name=scan-filter]", ""); pg.wait_for_timeout(200)
        pg.click(".market-analysis .q-USD"); pg.wait_for_timeout(300)
        # new metrics: the «order flow» columns, an absorption filter (abs5m > 30 → only BTC), market breadth
        pg.select_option(".market-analysis select[name=scan-cols]", "flow"); pg.wait_for_timeout(200)
        x_ok = pg.locator(".scan-table td.ext-abs5m").first.inner_text().startswith("+48") and pg.locator(".scan-status").inner_text().count("35") >= 1
        if screens: pg.screenshot(path=f"{screens}/market-flow-{loc}.png")
        pg.select_option(".market-analysis select[name=scan-filter]", "+"); pg.wait_for_timeout(100)
        pg.select_option(".scan-filter-editor .scan-cond select >> nth=0", "abs5m")
        pg.fill(".scan-filter-editor .scan-cond-v", "30")
        pg.click(".scan-filter-save"); pg.wait_for_timeout(500)
        x_ok = x_ok and pg.locator(".scan-table tbody tr").count() == 1 and "BTC-USD" in pg.locator(".scan-table tbody").inner_text()
        pg.select_option(".market-analysis select[name=scan-cols]", "fut"); pg.click(".market-analysis .q-FUT"); pg.wait_for_timeout(300)
        x_ok = x_ok and "0.0012%" in pg.locator(".scan-table").inner_text()
        if screens: pg.screenshot(path=f"{screens}/market-fut-cols-{loc}.png")
        if not x_ok: print("market extra debug", loc, pg.locator(".scan-table").inner_text()[:300], file=sys.stderr)
        mk_ok = mk_ok and x_ok
        pg.select_option(".market-analysis select[name=scan-cols]", "base")
        pg.select_option(".market-analysis select[name=scan-filter]", ""); pg.wait_for_timeout(200)
        pg.click(".market-analysis .q-USD"); pg.wait_for_timeout(300)
        pg.locator(".scan-table .pair-link").filter(has_text="ETH-USD").click(); pg.wait_for_timeout(300)
        mk_ok = mk_ok and pg.locator(".market-analysis").count() == 0 and pg.locator(".chart-head h2").inner_text() == "ETH-USD"
        if not mk_ok: print("market debug", loc, flush=True)
        pg.click(".pairtab.on .pairtab-x"); pg.wait_for_timeout(200)
        pg.locator(".pairtab").filter(has_text="BTC").first.click(); pg.wait_for_timeout(300)
        # strategies window: the tree (empty, delete / select-all locked), then the indicators tab
        pg.click(".topbar .strategies-open"); pg.wait_for_selector(".modal.strategies .tree-pane", timeout=2000)
        sg_ok = pg.locator(".modal.strategies .tree-row.strategy").count() == 0 and pg.locator(".tree-manage .tm-del").is_disabled() and pg.locator(".tree-manage .tm-all").is_disabled()
        hint0 = pg.locator(".tree-hint").inner_text()
        # Indicators tab: MACD example → check on candles (chart + last values); a bad formula marks its line; save
        pg.click(".modal.strategies .strat-tabs button >> nth=2"); pg.wait_for_selector(".ind-edit", timeout=1000)
        sg_ok = sg_ok and pg.locator(".modal.strategies .strat-item.tpl").count() == 4
        pg.click(".modal.strategies .strat-item.tpl >> nth=3"); pg.wait_for_timeout(50)
        sg_ok = sg_ok and pg.input_value(".ind-edit input[name=ind-id]") == "my_macd" and pg.locator(".ind-edit .ind-line").count() == 3
        pg.click(".ind-edit .ind-check"); pg.wait_for_selector(".ind-chart", timeout=2000)
        sg_ok = sg_ok and pg.locator(".ind-last b").count() == 3
        if screens: pg.screenshot(path=f"{screens}/indicator-check-{loc}.png")
        f1 = pg.input_value(".ind-edit input[name=formula-1]")
        pg.fill(".ind-edit input[name=formula-1]", "foo(close)"); pg.click(".ind-edit .ind-check"); pg.wait_for_timeout(150)
        sg_ok = sg_ok and pg.locator(".ind-edit .ind-line.bad").count() == 1 and pg.locator(".ind-error").count() == 1
        if screens: pg.screenshot(path=f"{screens}/indicator-error-{loc}.png")
        pg.fill(".ind-edit input[name=formula-1]", f1)
        pg.click(".ind-edit .ind-save"); pg.wait_for_timeout(150)
        ind_saved = [d["id"] for d in pg.evaluate("window.__inds || []")]
        sg_ok = sg_ok and ind_saved == ["my_macd"] and pg.locator(".ind-edit .ind-error").count() == 0
        # back to strategies: + Add → indicator (candle) strategy; its condition uses the own indicator; saving embeds a copy
        pg.click(".modal.strategies .strat-tabs button >> nth=1"); pg.wait_for_selector(".tree-pane", timeout=1000)
        pg.click(".tree-manage .tm-add"); pg.click(".tree-types .tt-candle"); pg.wait_for_selector(".modal.strategies .cond-row", timeout=1000)
        sg_ok = sg_ok and pg.locator(".tree-types button").count() == 0 and pg.locator(".tree-row.strategy").count() == 1
        pg.select_option(".modal.strategies .cond-f >> nth=0", "i:my_macd"); pg.wait_for_timeout(30)
        sg_ok = sg_ok and pg.locator(".modal.strategies .cond-out").count() >= 1 and pg.locator(".modal.strategies .cond-help").count() == 1
        if screens: pg.screenshot(path=f"{screens}/strategy-own-ind-{loc}.png")
        pg.click(".modal.strategies .add-cond >> nth=0"); sg_ok = sg_ok and pg.locator(".modal.strategies .cond-row").count() == 2
        pg.click(".tree-manage .tm-save"); pg.wait_for_timeout(200)
        strats = pg.evaluate("window.__strats || []")
        sg_ok = sg_ok and len(strats) == 1 and [d["id"] for d in (strats[0].get("indicators") or [])] == ["my_macd"]
        pg.click(".modal.strategies .run-test"); pg.wait_for_selector(".bt-tiles", timeout=2000)
        sg_ok = sg_ok and pg.locator(".bt-trades tbody tr").count() == 12 and pg.locator(".modal.strategies svg.equity path").count() == 1 and pg.locator(".modal.strategies .warn-text").count() >= 1
        if screens: pg.screenshot(path=f"{screens}/strategies-{loc}.png")
        # results come with the simulation chart (candles + ▲▼ markers)
        sg_ok = sg_ok and pg.locator(".bt-result .sim-chart").count() == 1 and len(pg.evaluate("window.__markers || []")) == 24
        # entry order: cloud with a 5-minute minimum life
        pg.select_option(".modal.strategies select[name=order-type]", "cloud"); pg.wait_for_timeout(30)
        pg.fill(".modal.strategies input[name=order-ttl]", "2"); pg.locator(".modal.strategies input[name=order-ttl]").blur(); pg.wait_for_timeout(30)
        sg_ok = sg_ok and pg.input_value(".modal.strategies input[name=order-ttl]") == "5" and pg.locator(".modal.strategies .strat-summary li").filter(has_text="5").count() >= 1
        pg.click(".tree-manage .tm-save"); pg.wait_for_timeout(200)
        sg_ok = sg_ok and any((x.get("order") or {}).get("type") == "cloud" for x in pg.evaluate("window.__strats"))
        # role «trades», algorithms on, Start → the bulb lights up; the picked strategy shows its simulation
        pg.select_option(".modal.strategies .strat-role", "trade"); pg.check(".modal.strategies input[name=sw-algo]"); pg.wait_for_timeout(80)
        pg.click(".modal.strategies .strat-switches .algo-btn"); pg.wait_for_timeout(2300)
        sg_ok = sg_ok and pg.locator(".tree-row.strategy .bulb.lit").count() == 1 and pg.locator(".tradebar .algo-btn.on").count() == 1
        sg_ok = sg_ok and pg.locator(".modal.strategies .sim-box .sim-chart").count() == 1
        if screens: pg.screenshot(path=f"{screens}/strategies-run-{loc}.png")
        # tick strategy: + Add → Drop; 7 settings tabs; a change is marked ** until saved; the hint line explains it
        pg.click(".tree-manage .tm-add"); pg.click(".tree-types .tt-drop"); pg.wait_for_selector(".tick-editor", timeout=1000)
        sg_ok = sg_ok and pg.locator(".tick-tabs button").count() == 5 and pg.locator(".tree-title").inner_text().endswith(")")
        pg.click(".tick-tabs button >> nth=4"); pg.wait_for_timeout(30)
        pg.hover("label[for=tp-drop_pct]"); pg.wait_for_timeout(30)
        sg_ok = sg_ok and pg.locator(".tree-hint").inner_text() != hint0
        pg.fill("#tp-drop_pct", "3"); pg.locator("#tp-drop_pct").blur(); pg.wait_for_timeout(50)
        sg_ok = sg_ok and "**" in pg.locator(".tree-row.strategy.sel").inner_text() and "**" in pg.locator(".tree-manage .tm-save").inner_text()
        if screens: pg.screenshot(path=f"{screens}/strategies-tick-{loc}.png")
        pg.click(".tree-manage .tm-save"); pg.wait_for_timeout(250)
        ticks = [x for x in pg.evaluate("window.__strats") if x.get("kind") == "tick"]
        tick_ok = len(ticks) == 1 and ticks[0]["type"] == "drop" and ticks[0]["p"]["drop_pct"] == 3 and len(pg.evaluate("window.__changes || []")) >= 1
        tid = ticks[0]["id"] if ticks else ""
        # enable it: the app gets it; the editor shows what it waits for on its pairs
        pg.check(f"input[name=on-{tid}]"); pg.wait_for_timeout(2300)
        tick_ok = tick_ok and (pg.evaluate("window.__ticksOn") or {}).get("ids") == [tid] and pg.locator(".tick-live li").count() >= 1
        # folders: right click on the tree → new folder «Longs»; move the tick strategy into it
        box = pg.locator(".tree-pane").bounding_box()
        pg.mouse.click(box["x"] + 60, box["y"] + box["height"] - 20, button="right"); pg.wait_for_timeout(50)
        pg.click(".tree-menu .tmn-new"); pg.wait_for_selector(".tree-rename", timeout=1000)
        pg.fill(".tree-rename", "Longs"); pg.keyboard.press("Enter"); pg.wait_for_timeout(50)
        tick_ok = tick_ok and pg.locator(".tree-row.folder").count() == 1
        row = pg.locator(".tree-row.strategy").filter(has=pg.locator(f"input[name=on-{tid}]"))
        row.click(); row.click(button="right"); pg.wait_for_timeout(30)
        pg.click(".tree-menu .tmn-to >> nth=0"); pg.wait_for_timeout(50)
        tick_ok = tick_ok and "/1]" in pg.locator(".tree-row.folder").inner_text()
        # copy / paste into the folder, save; the copy can be deleted only after the lock is opened
        row = pg.locator(".tree-row.strategy").filter(has=pg.locator(f"input[name=on-{tid}]"))
        row.click(); pg.click(".tree-manage .tm-copy"); pg.click(".tree-manage .tm-paste"); pg.wait_for_timeout(50)
        tick_ok = tick_ok and pg.locator(".tree-row.strategy").count() == 3
        pg.click(".tree-manage .tm-save"); pg.wait_for_timeout(250)
        tick_ok = tick_ok and len([x for x in pg.evaluate("window.__strats") if x.get("kind") == "tick"]) == 2
        # Ctrl + click both drops: one editor for both («multiple selection»)
        rows_t = pg.locator(".tree-row.strategy").filter(has_text=("Падение" if loc == "ru-RU" else "Drop" if loc == "en-US" else "Caída"))
        rows_t.nth(0).click(); rows_t.nth(1).click(modifiers=["Control"]); pg.wait_for_timeout(50)
        tick_ok = tick_ok and "2" in pg.locator(".tree-title").inner_text() and pg.locator(".tick-editor").count() == 1
        copy_row = pg.locator(".tree-row.strategy").filter(has_text=("копия" if loc == "ru-RU" else "copy" if loc == "en-US" else "copia"))
        copy_row.click(); pg.wait_for_timeout(30)
        tick_ok = tick_ok and pg.locator(".tree-manage .tm-del").is_disabled()
        pg.click(".tree-manage .row >> nth=2 >> .lock"); pg.click(".tree-manage .tm-del"); pg.wait_for_timeout(250)
        tick_ok = tick_ok and pg.locator(".tree-row.strategy").count() == 2 and len([x for x in pg.evaluate("window.__strats") if x.get("kind") == "tick"]) == 1
        # arrows move inside the folder; the change log lists the saved change
        pg.click(".tree-arrows button >> nth=0"); pg.wait_for_timeout(30)
        pg.click(".tree-top .tree-changes"); pg.wait_for_selector(".changes-log pre", timeout=1000)
        tick_ok = tick_ok and "(drop)" in pg.locator(".changes-log pre").inner_text()
        pg.click(".changes-log .modal-head button"); pg.wait_for_timeout(30)
        if screens: pg.screenshot(path=f"{screens}/strategies-tree-{loc}.png")
        # reports: one row per strategy, its trades with the entry reason
        pg.click(".modal.strategies .strat-tabs button >> nth=3"); pg.wait_for_selector(".report-sum tbody tr", timeout=2000)
        pg.click(".report-sum tbody tr >> nth=0"); pg.wait_for_timeout(50)
        tick_ok = tick_ok and pg.locator(".report-trades tbody tr").count() == 1 and "2.31" in pg.locator(".report-trades .report-why").inner_text()
        if screens: pg.screenshot(path=f"{screens}/strategies-report-{loc}.png")
        # AI: without a key the settings open; save a key, send an example task → a tool line and an answer
        pg.click(".modal.strategies .strat-tabs button >> nth=4"); pg.wait_for_selector(".ai-settings", timeout=2000)
        # Strata: preset, start (local server) → address set and the model taken from /v1/models
        pg.locator(".ai-settings .row >> nth=0").locator("button", has_text="Strata").click(); pg.wait_for_timeout(80)
        pg.click(".strata-launch"); pg.wait_for_timeout(2200)
        strata_ok = pg.input_value(".ai-settings input[name=ai-url]") == "http://127.0.0.1:8080/v1" and pg.input_value(".ai-settings input[name=ai-model]") == "qwen3.8-flash-next"
        strata_ok = strata_ok and any(a.get("action") == "launch" and a.get("model") == "q2_0" for a in pg.evaluate("window.__strata || []"))
        if screens: pg.screenshot(path=f"{screens}/strategies-ai-strata-{loc}.png")
        if not strata_ok: print("strata debug", loc, pg.input_value(".ai-settings input[name=ai-model]"), pg.evaluate("window.__strata || []"), file=sys.stderr)
        pg.locator(".ai-settings .row >> nth=0").locator("button", has_text="Claude").click(); pg.wait_for_timeout(50)
        pg.fill(".ai-settings input[name=ai-key]", "sk-test"); pg.click(".ai-save"); pg.wait_for_timeout(1200)
        ai_ok = pg.locator(".ai-settings").count() == 0 and pg.locator(".ai-example").count() == 4
        pg.click(".ai-example >> nth=0"); pg.wait_for_timeout(2600)
        ai_ok = ai_ok and pg.locator(".ai-tool").count() == 1 and pg.locator(".ai-assistant").count() == 1 and pg.locator(".ai-user").count() == 1
        if screens: pg.screenshot(path=f"{screens}/strategies-ai-{loc}.png")
        # a change waits for the owner: the request with buttons, «Allow» → the tool runs, the buttons go
        pg.fill(".ai-input textarea[name=ai-text]", "make a drop strategy"); pg.click(".ai-send"); pg.wait_for_timeout(1500)
        ask_ok = pg.locator(".ai-ask.open .ai-ask-yes").count() == 1
        if screens: pg.screenshot(path=f"{screens}/strategies-ai-ask-{loc}.png")
        pg.click(".ai-ask-yes"); pg.wait_for_timeout(1500)
        ask_ok = ask_ok and pg.locator(".ai-ask.open").count() == 0 and pg.locator(".ai-tool").count() == 2 and pg.locator(".ai-assistant").count() == 2
        if not ask_ok: print("ai ask debug", loc, pg.locator(".ai-ask.open").count(), pg.locator(".ai-tool").count(), pg.locator(".ai-assistant").count(), pg.locator(".ai-list").inner_text()[-300:], file=sys.stderr)
        ai_ok = ai_ok and ask_ok
        if not ai_ok: print("ai debug", loc, pg.locator(".ai-pane").inner_text()[:400], file=sys.stderr)
        tick_ok = tick_ok and ai_ok and strata_ok
        pg.click(".modal.strategies .strat-tabs button >> nth=1"); pg.wait_for_timeout(50)
        if not tick_ok: print("tick debug", loc, ticks, pg.evaluate("window.__ticksOn"), pg.locator(".tree-pane").inner_text(), flush=True)
        sg_ok = sg_ok and tick_ok and mk_ok
        # the running strategy on the main chart: indicator line + conditions met / missing
        pg.keyboard.press("Escape"); pg.wait_for_timeout(80)
        opt = pg.locator(".chart-head select.strat-on-chart option").nth(1).get_attribute("value")
        pg.select_option(".chart-head select.strat-on-chart", opt); pg.wait_for_timeout(400)
        sg_ok = sg_ok and pg.locator(".strat-view .sv-conds li").count() >= 2 and pg.locator(".strat-view li.miss").count() >= 1 and pg.locator(".strat-view .sv-legend span").count() == 1
        if screens: pg.screenshot(path=f"{screens}/chart-strategy-{loc}.png")
        # a tick strategy in the same list: its pairs and latest signals
        pg.wait_for_timeout(3200)
        tick_opt = pg.locator(".chart-head select.strat-on-chart option[value^='t:']")
        tv_ok = tick_opt.count() == 1
        if tv_ok:
            pg.select_option(".chart-head select.strat-on-chart", tick_opt.get_attribute("value")); pg.wait_for_timeout(200)
            tv_ok = pg.locator(".strat-view.tick-view li").count() == 1
            if screens: pg.screenshot(path=f"{screens}/chart-tick-strategy-{loc}.png")
            pg.select_option(".chart-head select.strat-on-chart", opt); pg.wait_for_timeout(200)
        if not tv_ok: print("tick view debug", loc, pg.locator(".chart-head select.strat-on-chart").inner_text(), flush=True)
        sg_ok = sg_ok and tv_ok
        pg.click(".topbar .strategies-open"); pg.wait_for_selector(".modal.strategies", timeout=2000)
        pg.click(".modal.strategies .strat-switches .algo-btn.on"); pg.wait_for_timeout(100)
        sg_ok = sg_ok and pg.locator(".modal.strategies .strat-switches .algo-btn.on").count() == 0
        # manual tab: grids editor; turning manual off blocks the bar
        pg.click(".modal.strategies .strat-tabs button >> nth=0"); pg.wait_for_selector(".manual-pane", timeout=1000)
        n0 = pg.locator(".grid-card").count(); pg.click(".manual-pane .add-grid"); pg.wait_for_timeout(30)
        sg_ok = sg_ok and pg.locator(".grid-card").count() == n0 + 1
        pg.select_option(".grid-card >> nth=-1 >> select >> nth=0", "cascade"); pg.wait_for_timeout(30)
        sg_ok = sg_ok and pg.locator(".grid-card >> nth=-1 >> .grid-preview").count() == 1
        pg.check(".grid-card >> nth=0 >> input[name=grid-cloud]"); pg.wait_for_timeout(30)
        if screens: pg.screenshot(path=f"{screens}/strategies-manual-{loc}.png")
        pg.uncheck(".manual-pane input[name=manual-on]"); pg.wait_for_timeout(50)
        sg_ok = sg_ok and pg.locator(".tradebar .manual-off").count() >= 1
        pg.check(".manual-pane input[name=manual-on]"); pg.wait_for_timeout(30)
        pg.click(".modal.strategies .strat-tabs button >> nth=1"); pg.wait_for_timeout(30)
        pg.keyboard.press("Escape"); pg.wait_for_timeout(60)
        # cloud grid: hold G, click a bid in the book → 5 cloud orders wait in the app (Active orders tab)
        pg.keyboard.down("KeyG"); pg.locator(".bids .book-row.bid").first.click(); pg.keyboard.up("KeyG"); pg.wait_for_timeout(400)
        tab("orders"); pg.wait_for_timeout(80)
        cloud_rows = pg.locator(".tbl.clouds tbody tr").count()
        if screens: pg.screenshot(path=f"{screens}/cloud-orders-{loc}.png")
        if cloud_rows != 5: print("cloud debug", loc, cloud_rows, pg.evaluate("JSON.stringify(window.__invokes.slice(-4))"), flush=True)
        sg_ok = sg_ok and cloud_rows == 5
        # the pair in an order row opens that pair
        pg.locator(".tbl.clouds .pair-link").first.click(); pg.wait_for_timeout(200)
        sg_ok = sg_ok and pg.locator(".tbl.clouds .pair-link").count() == 5
        pg.click(".tabbody .tbl-actions button"); pg.wait_for_timeout(100)
        demo_ok = demo_ok and sel_ok and replay_ok and st_ok and sg_ok
        tab("trades")
        clipped += pg.evaluate(CLIP_JS)
        invokes = pg.evaluate("window.__invokes")
        if screens: pg.screenshot(path=f"{screens}/workspace-{loc}.png")
        crash = pg.locator(".crash").count()
        r = {"page_errors": errs, "crash_boxes": crash, "clipped": sorted(set(clipped)), "eth_results": found, "dom_rows_of_804": dom_rows, "last_pair_reachable": last_visible == 1, "meta": meta, "sort_ok": sort_ok, "sorted_first": [by_change, by_change_asc, by_volume, by_price],
             "step_call": ["set_book_step", {"step": "10"}] in invokes, "chart_modes": modes_ok, "resize_ok": resize_ok, "book_ok": book_ok, "demo_ok": demo_ok, "drag_ok": drag_ok, "pos_ok": pos_ok, "risk_ok": risk_ok, "rec_ok": rec_ok, "sel_ok": sel_ok, "replay_ok": replay_ok, "st_ok": st_ok, "sg_ok": sg_ok, "key_ok": key_ok, "mode_ok": mode_ok,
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
