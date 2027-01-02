"""Run with a dedicated, existing New API test user. Does not register accounts."""
import os

from playwright.sync_api import expect, sync_playwright

SITE = "https://quickask.app/"
CONSOLE = "https://api.quickask.app/"


def verify_account(page, username):
    expect(page.locator("#avatarButton")).to_be_visible()
    expect(page.locator("#profileEmail")).to_have_text(
        os.environ.get("QA_DISPLAY_EMAIL") or username
    )
    expect(page.locator("#authModal")).to_be_hidden()
    assert page.url == SITE
    assert page.evaluate("!localStorage.getItem('quickask.newapi.access_token')")


def verify_dashboard(page, username):
    page.wait_for_url("**/dashboard/overview")
    menu = page.get_by_role("button", name=username[0].upper(), exact=True).last
    menu.click()
    expect(page.get_by_text(username, exact=True).last).to_be_visible()
    page.keyboard.press("Escape")


def run(browser, username, password):
    context = browser.new_context(locale="zh-CN")
    context.set_default_timeout(20000)
    expect.set_options(timeout=20000)
    home = context.new_page()
    home.goto(SITE)
    home.locator("#headerLogin").click()
    home.locator("#username").fill(username)
    home.locator("#password").fill(password)
    home.locator("#authSubmit").click()
    verify_account(home, username)
    home.reload()
    verify_account(home, username)
    print("Main login and refresh passed")

    home.locator("#relayLink").click()
    verify_dashboard(home, username)
    home.reload()
    verify_dashboard(home, username)
    print("Automatic console login and refresh passed")

    console = home
    home = context.new_page()
    home.goto(SITE)
    verify_account(home, username)
    home.locator("#avatarButton").click()
    home.locator("#logout").click()
    expect(home.locator("#headerLogin")).to_be_visible()
    console.wait_for_url("**/sign-in**")
    console.goto(CONSOLE + "dashboard")
    console.wait_for_url("**/sign-in**")
    print("Main logout cleared both sessions")

    console.locator("input[type=password]").wait_for()
    console.locator("input").first.fill(username)
    console.locator("input[type=password]").fill(password)
    console.locator("button[type=submit]").click()
    verify_dashboard(console, username)
    verify_account(home, username)
    home.reload()
    verify_account(home, username)
    print("Automatic main login and refresh passed")

    console.get_by_role("button", name=username[0].upper(), exact=True).last.click()
    console.get_by_text("登出", exact=True).last.click()
    console.get_by_role("alertdialog").get_by_role("button").last.click()
    console.wait_for_url("**/sign-in**")
    expect(home.locator("#headerLogin")).to_be_visible()
    home.reload()
    expect(home.locator("#headerLogin")).to_be_visible()
    print("Console logout cleared both sessions")
    context.close()


if __name__ == "__main__":
    with sync_playwright() as playwright:
        engine = getattr(playwright, os.environ.get("QA_BROWSER", "chromium"))
        with engine.launch() as browser:
            run(browser, os.environ["QA_USERNAME"], os.environ["QA_PASSWORD"])
