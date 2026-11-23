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
        pg.click(".hk tbody tr >> nth=11 >> button"); pg.keyboard.press("Alt+KeyX"); pg.wait_for_timeout(80)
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
        sel_ok = pg.locator(".topbar select.mode-select").count() == 2 and pg.locator(".topbar select.mode-trading").count() == 0 \
            and pg.locator(".topbar select.mode-select option:disabled").count() == 1 and pg.locator(".topbar .strategies-open .mode-badge").count() >= 1
        # futures: the busiest perp opens, tab and title say "ETH PERP", contract chip; orders are refused for now;
        # the strategy search lists futures; back to spot → BTC-USD
        pg.select_option(".topbar select.mode-market", "futures"); pg.wait_for_timeout(400)
        fut_ok = pg.locator(".chart-head h2").inner_text() == "ETH PERP" and pg.locator(".chart-head .fut-chip").count() == 1 \
            and pg.locator(".pairtab.on .pairtab-name").inner_text().replace("\n", " ").strip() == "ETH PERP"
        fut_ok = fut_ok and "USD" in pg.locator(".tradebar").inner_text() and "20DEC30" not in pg.locator(".tradebar").inner_text()
        if screens: pg.screenshot(path=f"{screens}/futures-{loc}.png")
        pg.click(".topbar .strategies-open"); pg.wait_for_selector(".modal.strategies", timeout=2000)
        pg.click(".modal.strategies .search-open"); pg.wait_for_selector(".search-pane", timeout=1000)
        fut_ok = fut_ok and pg.locator(".search-pane fieldset.pairs label").count() == 3 and "PERP" in pg.locator(".search-pane fieldset.pairs").inner_text()
        pg.keyboard.press("Escape"); pg.wait_for_timeout(60)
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
        # strategies: template → builder, add a condition, save, test on candles → results
        pg.click(".topbar .strategies-open"); pg.wait_for_selector(".modal.strategies .cond-row", timeout=2000)
        sg_ok = pg.locator(".modal.strategies .strat-item.tpl:not(.soon)").count() == 5 and pg.locator(".modal.strategies .strat-item.tpl.soon").count() == 2 and pg.locator(".modal.strategies .cond-row").count() == 2
        sg_ok = sg_ok and len(pg.input_value(".modal.strategies textarea[name=strat-desc]")) > 200 and pg.locator(".strat-summary li").count() >= 4 and pg.locator(".cond-help").count() == 2
        pg.click(".modal.strategies .strat-item.tpl >> nth=1"); pg.wait_for_timeout(50)
        sg_ok = sg_ok and "RSI" in pg.input_value(".modal.strategies textarea[name=strat-desc]") and pg.locator(".modal.strategies .cond-row").count() == 3
        if screens: pg.screenshot(path=f"{screens}/strategy-desc-{loc}.png")
        # multi-timeframe template: indicator rows with timeframe, right-side indicator, rising operator
        pg.click(".modal.strategies .strat-item.tpl >> nth=4"); pg.wait_for_timeout(50)
        sg_ok = sg_ok and pg.locator(".modal.strategies .cond-tf").count() >= 4 and pg.locator(".modal.strategies .rhs-box").count() == 1 and pg.input_value(".modal.strategies .cond-op >> nth=1") == "rising"
        if screens: pg.screenshot(path=f"{screens}/strategy-mtf-{loc}.png")
        # switch a condition to compare with another indicator
        pg.select_option(".modal.strategies .cond-rhs >> nth=1", "ind"); pg.wait_for_timeout(30)
        sg_ok = sg_ok and pg.locator(".modal.strategies .rhs-box").count() == 2
        pg.click(".modal.strategies .strat-item.tpl >> nth=0"); pg.wait_for_timeout(50)
        pg.click(".modal.strategies .add-cond >> nth=0"); sg_ok = sg_ok and pg.locator(".modal.strategies .cond-row").count() == 3
        pg.click(".modal.strategies button.primary:has-text('" + ("Сохранить" if loc == "ru-RU" else "Save" if loc == "en-US" else "Guardar") + "')"); pg.wait_for_timeout(150)
        sg_ok = sg_ok and pg.locator(".modal.strategies .strat-item:not(.tpl)").count() == 1
        pg.click(".modal.strategies .run-test"); pg.wait_for_selector(".bt-tiles", timeout=2000)
        sg_ok = sg_ok and pg.locator(".bt-trades tbody tr").count() == 12 and pg.locator(".modal.strategies svg.equity path").count() == 1 and pg.locator(".modal.strategies .warn-text").count() >= 1
        if screens: pg.screenshot(path=f"{screens}/strategies-{loc}.png")
        # enable the saved strategy, turn on algorithms, Start → running; Stop
        # results come with the simulation chart (candles + ▲▼ markers)
        sg_ok = sg_ok and pg.locator(".bt-result .sim-chart").count() == 1 and len(pg.evaluate("window.__markers || []")) == 24
        # entry order: cloud with a 5-minute minimum life
        pg.select_option(".modal.strategies select[name=order-type]", "cloud"); pg.wait_for_timeout(30)
        pg.fill(".modal.strategies input[name=order-ttl]", "2"); pg.locator(".modal.strategies input[name=order-ttl]").blur(); pg.wait_for_timeout(30)
        sg_ok = sg_ok and pg.input_value(".modal.strategies input[name=order-ttl]") == "5" and pg.locator(".modal.strategies .strat-summary li").filter(has_text="5").count() >= 1
        pg.click(".modal.strategies button.primary:has-text('" + ("Сохранить" if loc == "ru-RU" else "Save" if loc == "en-US" else "Guardar") + "')"); pg.wait_for_timeout(150)
        sg_ok = sg_ok and any((x.get("order") or {}).get("type") == "cloud" for x in pg.evaluate("window.__strats"))
        # role «trades», algorithms on, Start → running; the picked strategy shows its simulation
        pg.select_option(".modal.strategies .strat-role >> nth=0", "trade"); pg.check(".modal.strategies input[name=sw-algo]"); pg.wait_for_timeout(80)
        pg.click(".modal.strategies .strat-switches .algo-btn"); pg.wait_for_timeout(2300)
        sg_ok = sg_ok and pg.locator(".modal.strategies .rt-running").count() == 1 and pg.locator(".tradebar .algo-btn.on").count() == 1
        sg_ok = sg_ok and pg.locator(".modal.strategies .sim-box .sim-chart").count() == 1
        if screens: pg.screenshot(path=f"{screens}/strategies-run-{loc}.png")
        # the running strategy on the main chart: indicator line + conditions met / missing
        pg.keyboard.press("Escape"); pg.wait_for_timeout(80)
        opt = pg.locator(".chart-head select.strat-on-chart option").nth(1).get_attribute("value")
        pg.select_option(".chart-head select.strat-on-chart", opt); pg.wait_for_timeout(400)
        sg_ok = sg_ok and pg.locator(".strat-view .sv-conds li").count() >= 2 and pg.locator(".strat-view li.miss").count() >= 1 and pg.locator(".strat-view .sv-legend span").count() == 1
        if screens: pg.screenshot(path=f"{screens}/chart-strategy-{loc}.png")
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
        # strategy search: run, 3 picks + 2 near misses; save all → ★ strategies in the list
        pg.click(".modal.strategies .search-open"); pg.wait_for_selector(".search-pane", timeout=1000)
        pg.click(".search-pane .search-run"); pg.wait_for_selector(".search-tbl", timeout=2000)
        sg_ok = sg_ok and pg.locator(".search-tbl:not(.near) tbody tr").count() == 3 and pg.locator(".search-tbl.near tbody tr").count() == 2
        if screens: pg.screenshot(path=f"{screens}/strategy-search-{loc}.png")
        n_saved = pg.locator(".modal.strategies .strat-row").count()
        pg.click(".search-pane .search-save-all"); pg.wait_for_timeout(250)
        sg_ok = sg_ok and pg.locator(".modal.strategies .strat-row").count() == n_saved + 3 and pg.locator(".search-pane").count() == 0
        sg_ok = sg_ok and pg.locator(".modal.strategies .strat-row .strat-item").filter(has_text="★").count() == 3
        pg.keyboard.press("Escape"); pg.wait_for_timeout(60)
        # cloud grid: hold G, click a bid in the book → 5 cloud orders wait in the app (Active orders tab)
        pg.keyboard.down("KeyG"); pg.locator(".bids .book-row.bid").first.click(); pg.keyboard.up("KeyG"); pg.wait_for_timeout(400)
        tab("orders"); pg.wait_for_timeout(80)
        cloud_rows = pg.locator(".tbl.clouds tbody tr").count()
        if screens: pg.screenshot(path=f"{screens}/cloud-orders-{loc}.png")
        if cloud_rows != 5: print("cloud debug", loc, cloud_rows, pg.evaluate("JSON.stringify(window.__invokes.slice(-4))"), flush=True)
        sg_ok = sg_ok and cloud_rows == 5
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
