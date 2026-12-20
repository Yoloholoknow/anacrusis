"""Every view and scenario renders, sample playback moves, and nothing errors."""

VIEWS = ["home", "search", "liked", "playlist", "album", "artist", "devices", "settings"]
SCENARIOS = [
    "default", "signedOut", "noClientId", "offline", "empty", "loading", "error",
    "large", "noLyrics", "plainLyrics", "lineLyrics", "instrumental", "cjk", "longText",
]


def run(app):
    expect = app.expect
    for view in VIEWS:
        page = app.open(view=view)
        expect(page.get_by_test_id(f"view-{view}")).to_be_visible()
        expect(page.get_by_test_id("loading")).to_have_count(0)
        expect(page.get_by_test_id("error")).to_have_count(0)
        app.shot(view)

    for scenario in SCENARIOS:
        # Without an account the gate replaces every view.
        gated = scenario in ("signedOut", "noClientId")
        page = app.open(view="home", scenario=scenario)
        expect(page.get_by_test_id("gate" if gated else "shell")).to_be_visible()
        page = app.open(view="lyrics", scenario=scenario)
        expect(page.get_by_test_id("gate" if gated else "view-lyrics")).to_be_visible()

    page = app.open(width=900, height=600, view="home", t=5000)
    expect(page.get_by_test_id("position")).to_have_text("0:05")
    expect(page.get_by_test_id("right-panel")).to_be_hidden()
    expect(page.get_by_test_id("position")).to_have_text("0:07")
    title = page.get_by_test_id("now-title").inner_text()
    page.get_by_test_id("play-pause").click()
    expect(page.get_by_test_id("play-pause")).to_have_attribute("aria-label", "Play")
    page.get_by_role("button", name="Next").click()
    expect(page.get_by_test_id("now-title")).not_to_have_text(title)
    app.shot("minimum-size")

    # A failed action is shown, not swallowed.
    page = app.open(view="home", scenario="offline")
    page.get_by_role("button", name="Next").click()
    expect(page.get_by_test_id("action-error")).to_contain_text("No internet connection")
    app.shot("action-failed")
    page.get_by_role("button", name="Dismiss").click()
    expect(page.get_by_test_id("action-error")).to_have_count(0)

    # Inside Tauri the sample data must never appear, whatever the URL says.
    page.add_init_script(
        "window.__TAURI_INTERNALS__ = {"
        " invoke: () => Promise.reject({ code: 'notImplemented', message: 'stub engine' }),"
        " transformCallback: () => 0 };"
    )
    page = app.open(view="home", scenario="default")
    expect(page.get_by_test_id("boot")).to_have_text("stub engine")
    expect(page.get_by_test_id("shell")).to_have_count(0)
