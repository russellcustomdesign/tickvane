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
        pg.click(".picker-btn"); pg.wait_for_timeout(100)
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
        for m in ["ticks", "n_trades:100", "candles"]:
            pg.select_option(".chart-head select", m); pg.wait_for_timeout(120)
            if pg.locator(".crash").count(): modes_ok = False
            if screens and m == "n_trades:100": pg.screenshot(path=f"{screens}/ntrades-{loc}.png")
            if m == "ticks":
                pg.select_option(".theme-select", "dark"); pg.wait_for_timeout(80)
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
                pg.select_option(".theme-select", "light"); pg.wait_for_timeout(120)
                if pg.evaluate("document.documentElement.dataset.theme") != "light": modes_ok = False
                if screens: pg.screenshot(path=f"{screens}/ticks-light-{loc}.png")
                pg.select_option(".theme-select", "dark"); pg.wait_for_timeout(60)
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
        # demo trading: market buy → fill; limit buy from a clicked book price → open order → cancel; too big → error
        pg.evaluate("window.__demoReset && window.__demoReset()")
        pg.fill(".ticket input[name=size]", "0.01")
        pg.click(".ticket .seg.small button >> nth=1"); pg.click(".ticket .submit"); pg.wait_for_timeout(120)
        demo_ok = pg.locator(".ticket [role=status].ok").count() == 1
        pg.click(".tabbar button >> nth=2"); pg.wait_for_timeout(60); demo_ok = demo_ok and pg.locator(".tbl tbody tr").count() >= 1
        pg.click(".bids .book-row >> nth=3"); pg.wait_for_timeout(60)
        demo_ok = demo_ok and pg.input_value(".ticket input[name=price]") != ""
        pg.click(".ticket .submit"); pg.wait_for_timeout(120)
        pg.click(".tabbar button >> nth=1"); pg.wait_for_timeout(60)
        demo_ok = demo_ok and pg.locator(".tabbody .tbl tbody tr").count() == 1
        if screens: pg.screenshot(path=f"{screens}/demo-orders-{loc}.png")
        pg.click(".tabbody .tbl button"); pg.wait_for_timeout(120)
        demo_ok = demo_ok and pg.locator(".tabbody .tbl").count() == 0
        pg.fill(".ticket input[name=size]", "100"); pg.click(".ticket .submit"); pg.wait_for_timeout(120)
        demo_ok = demo_ok and pg.locator(".ticket [role=status].bad").count() == 1
        pg.click(".tabbar button >> nth=3"); pg.wait_for_timeout(60)
        if screens: pg.screenshot(path=f"{screens}/demo-balance-{loc}.png")
        pg.click(".bal-foot button"); pg.click(".bal-foot button.bad"); pg.wait_for_timeout(120)
        pg.click(".tabbar button >> nth=0")
        clipped += pg.evaluate(CLIP_JS)
        invokes = pg.evaluate("window.__invokes")
        if screens: pg.screenshot(path=f"{screens}/workspace-{loc}.png")
        crash = pg.locator(".crash").count()
        r = {"page_errors": errs, "crash_boxes": crash, "clipped": sorted(set(clipped)), "eth_results": found, "dom_rows_of_804": dom_rows, "last_pair_reachable": last_visible == 1, "meta": meta, "sort_ok": sort_ok, "sorted_first": [by_change, by_change_asc, by_volume, by_price],
             "step_call": ["set_book_step", {"step": "10"}] in invokes, "chart_modes": modes_ok, "resize_ok": resize_ok, "book_ok": book_ok, "demo_ok": demo_ok,
             "mode_calls": [a["mode"] for c, a in pg.evaluate("window.__invokes") if c == "set_chart_mode"]}
        results[loc] = r
        if errs or crash or r["clipped"] or found != 1 or not sort_ok or dom_rows > 60 or last_visible != 1 or "804" not in meta.replace("\u00a0", "").replace(",", "").replace(" ", "") or not r["step_call"] or not modes_ok or not resize_ok or not book_ok or not demo_ok or "ticks" not in r["mode_calls"]:
            problems.append(loc)
        pg.close()
    b.close()
srv.shutdown()
print(json.dumps(results, ensure_ascii=False, indent=1))
print("FAIL ui smoke:" if problems else "PASS ui smoke: 3 locales", ", ".join(problems))
sys.exit(1 if problems else 0)
