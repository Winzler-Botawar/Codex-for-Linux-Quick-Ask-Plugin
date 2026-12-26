"""Optional browser regressions. Run with Playwright and Chromium installed."""
from pathlib import Path
import unittest

try:
    from playwright.sync_api import sync_playwright
except ImportError:
    sync_playwright = None

RENDERER = (Path(__file__).resolve().parents[1] / "src" / "renderer.js").read_text()
BRIDGE = "window.__codexSelectionExplainerBridge"


@unittest.skipUnless(sync_playwright, "Playwright is not installed")
class RendererTest(unittest.TestCase):
    def setUp(self):
        runner = sync_playwright().start()
        self.addCleanup(runner.stop)
        browser = runner.chromium.launch()
        self.addCleanup(browser.close)
        self.page = browser.new_page()
        self.page.set_default_timeout(3000)

    def select(self, selector, start, end):
        target = self.page.locator(selector)
        target.scroll_into_view_if_needed()
        target.evaluate("""(el, offsets) => {
            const range = document.createRange();
            range.setStart(el.firstChild, offsets[0]);
            range.setEnd(el.firstChild, offsets[1]);
            const s = getSelection();
            s.removeAllRanges();
            s.addRange(range);
            document.dispatchEvent(new MouseEvent('mouseup'));
        }""", [start, end])
        self.page.locator("#codex-selection-explainer-action").click()

    def test_legacy_anchor_and_sibling_isolation(self):
        self.page.set_content(
            '<main>UNRELATED' + 'x' * 18000 + '</main>'
            '<main><div class="message">解释轨道力学的场</div>'
            '<div class="message">' + '早' * 6000 + '引力<span>场</span>中卫星绕地球运行' +
            '晚' * 6000 + '</div></main>')
        self.page.add_script_tag(content=RENDERER)
        self.select("main span", 0, 1)
        ctx = self.page.evaluate(BRIDGE + ".pending.shift().request.context")
        self.assertIn("引力场中卫星", ctx["nearby"])
        self.assertEqual(ctx["conversation"], "解释轨道力学的场")

    def test_native_context_history_and_nested_panel(self):
        page = self.page
        page.set_content('<html lang="zh"><body></body></html>')
        page.evaluate("""() => {
            window.sent = [];
            window.webkit = {messageHandlers: {quickAsk: {
                postMessage: data => sent.push(JSON.parse(data))
            }}};
        }""")
        page.add_script_tag(content=RENDERER)
        page.evaluate("openQuickAsk('极点', '', {nearby: '传递函数的极点', conversation: '如何判断稳定性？'})")
        req = page.evaluate("sent.shift().request")
        self.assertIn("传递函数", req["context"]["nearby"])
        self.assertTrue(req["quickExplain"])
        self.assertEqual(page.locator(".source-status").inner_text(), "已附上下文")
        page.evaluate(BRIDGE + ".resolve(1, {ok:true, text:'极点是分母为零的位置。'})")
        page.locator("input").fill("为什么？")
        page.locator("input").press("Enter")
        follow = page.evaluate("sent.shift().request")
        self.assertEqual(req["context"], follow["context"])
        self.assertEqual(len(follow["history"]), 1)
        self.assertFalse(follow["quickExplain"])
        page.evaluate(BRIDGE + ".resolve(2, {ok:true, text:'见上文。'})")
        self.select(".output >> nth=0", 3, 5)
        nested = page.evaluate("sent.shift()")
        self.assertEqual(nested["selection"], "分母")
        self.assertIn("极点是分母为零", nested["context"]["nearby"])
        self.assertIn("传递函数", nested["context"]["conversation"])
