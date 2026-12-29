"""Optional end-to-end UI test: pip install playwright; playwright install chromium.
Set CHROMIUM to a system Chromium path if preferred. Run with the server running.
"""
import os
from pathlib import Path
from playwright.sync_api import sync_playwright
base=os.environ.get("FINDOC_TEST_URL","http://127.0.0.1:8080")
with sync_playwright() as p:
    browser=p.chromium.launch(executable_path=os.environ.get("CHROMIUM") or None,headless=True)
    for width,height in [(1100,850),(390,844)]:
        page=browser.new_page(viewport={"width":width,"height":height})
        errors=[];page.on("pageerror",lambda e: errors.append(str(e)))
        page.goto(base)
        page.get_by_role("button",name="Find evidence").click()
        page.get_by_role("heading",name="USD 158 million").wait_for()
        with page.expect_popup() as popup: page.locator("#out a").click()
        popup.value.wait_for_load_state();assert "Revenue: USD 158 million." in popup.value.locator("body").inner_text()
        popup.value.close()
        if width==1100: page.screenshot(path=str(Path("docs")/"evidence-desk.png"))
        page.get_by_role("button",name="Try a conflict").click()
        page.get_by_text("Two current filings disagree.",exact=False).wait_for()
        page.get_by_role("button",name="Try a missing fact").click()
        page.get_by_text("Ask about one of:",exact=False).wait_for()
        page.locator("#catalog summary").click()
        page.locator("#filings a").last.wait_for();assert page.locator("#filings a").count()==24
        assert page.evaluate("document.documentElement.scrollWidth <= window.innerWidth")
        assert not errors,errors
        page.close()
    browser.close()
print("PASS: live Chromium desktop and mobile, grounded answer, citation tab, conflict, missing fact, catalog, no horizontal overflow.")
