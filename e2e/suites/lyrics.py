"""The lyrics screen: word sweep, line advance, seek, follow, states, keyboard."""

import re

STATES = {
    # Without an account the sign-in gate replaces every view, this one too.
    "signedOut": "gate", "noClientId": "gate", "empty": "lyrics-none",
    "loading": "lyrics-loading", "offline": "lyrics-error", "error": "lyrics-error",
    "noLyrics": "lyrics-notFound", "plainLyrics": "plain-lyrics", "instrumental": "lyrics-instrumental",
}
SYNCED = ["default", "large", "lineLyrics", "cjk", "longText"]


def run(app):
    expect = app.expect
    current = "[data-testid=lyric-line].current"

    def fill(page):
        """Total sweep progress of the current line, in units."""
        return page.locator(f"{current} [data-unit]").evaluate_all(
            "els => els.reduce((n, e) => n + Number(e.style.getPropertyValue('--p')), 0)"
        )

    def line_top(page):
        return page.locator(current).evaluate(
            "e => (e.getBoundingClientRect().top - e.closest('[data-testid=lyric-scroller]').getBoundingClientRect().top)"
            " / e.closest('[data-testid=lyric-scroller]').clientHeight"
        )

    def overflows(page):
        return page.evaluate(
            "() => [...document.querySelectorAll('[data-testid=view-lyrics] :is(h1, li button, .tools button, .controls, .plain)')]"
            ".filter(e => { const r = e.getBoundingClientRect(); return r.left < -1 || r.right > innerWidth + 1 })"
            ".map(e => e.textContent.trim().slice(0, 40))"
        )

    # The highlight sweeps forward between frames, then the next line takes over.
    page = app.open(view="lyrics", t=20000)
    expect(page.locator(current)).to_contain_text("Hold on")
    first = fill(page)
    page.wait_for_timeout(500)
    second = fill(page)
    assert second > first > 0, f"highlight did not advance: {first} -> {second}"
    assert page.locator(f"{current} .bg").first.inner_text().startswith("(hold")
    app.shot("word-sync")

    # Only the lines being sung are written to each frame.
    writes = page.evaluate(
        "() => new Promise(done => { let idle = 0, live = 0;"
        " const o = new MutationObserver(m => m.forEach(r => r.target.closest?.('li.live') ? live++ : r.target.matches('[data-unit]') && idle++));"
        " o.observe(document.querySelector('[data-testid=lyric-scroller] ol'), {subtree: true, attributes: true, attributeFilter: ['style']});"
        " setTimeout(() => { o.disconnect(); done({idle, live}) }, 600) })"
    )
    assert writes["live"] > 0 and writes["idle"] == 0, writes

    expect(page.locator(current)).to_contain_text("We were never", timeout=6000)
    page.wait_for_timeout(900)
    assert 0.24 < line_top(page) < 0.36, f"current line not at its anchor: {line_top(page)}"

    # Clicking a line seeks there.
    page.locator("[data-testid=lyric-line] button", has_text="Hold on to").first.click()
    expect(page.locator(current)).to_contain_text("Hold on to")
    expect(page.get_by_test_id("position")).to_have_text(re.compile("0:(19|20)"))

    # Scrolling by hand pauses following until asked to return.
    scroller = page.get_by_test_id("lyric-scroller")
    offset = lambda: scroller.locator("ol").evaluate("e => e.style.transform")
    scroller.hover()
    page.mouse.wheel(0, 500)
    back = page.get_by_test_id("back-to-current")
    expect(back).to_be_visible()
    held = offset()
    page.wait_for_timeout(4500)  # long enough for the line to change
    assert offset() == held, "view moved while the user was browsing"
    app.shot("browsing")
    back.click()
    expect(back).to_have_count(0)
    page.wait_for_timeout(1200)
    assert 0.24 < line_top(page) < 0.36, f"did not return to the current line: {line_top(page)}"

    # Scrolling is continuous: several in-between positions, not one jump.
    # Sample every frame until well after the scroll starts, however long the
    # page took to load and however fast the frames come.
    page = app.open(view="lyrics", t=18200)
    expect(page.locator(current)).to_be_visible()
    positions = page.evaluate(
        "() => new Promise(done => { const ol = document.querySelector('[data-testid=lyric-scroller] ol'), seen = [];"
        " const begin = performance.now(); let moved = null;"
        " const f = now => { const y = new DOMMatrix(ol.style.transform).m42; seen.push(y);"
        " if (moved === null && Math.abs(y - seen[0]) > 1) moved = now;"
        " (moved !== null && now - moved > 1200) || now - begin > 8000 ? done(seen) : requestAnimationFrame(f) };"
        " requestAnimationFrame(f) })"
    )
    steps = [abs(b - a) for a, b in zip(positions, positions[1:])]
    travelled = positions[0] - positions[-1]
    assert travelled > 20 and len({round(p) for p in positions}) > 10, positions
    assert max(steps) < travelled * 0.4, f"scroll snapped: {max(steps)} of {travelled}"

    # Play/pause and seek from this screen; keyboard works; Escape closes.
    page = app.open(view="lyrics", t=20000)
    expect(page.locator(current)).to_be_visible()
    page.keyboard.press("f")
    play = page.get_by_test_id("lyrics-play")
    expect(play).to_have_attribute("aria-label", "Pause")
    page.keyboard.press("Space")
    expect(play).to_have_attribute("aria-label", "Play")
    page.wait_for_timeout(100)
    frozen = fill(page)
    page.wait_for_timeout(300)
    assert fill(page) == frozen, "highlight moved while paused"
    at = int(page.get_by_test_id("lyrics-position").inner_text().split(":")[1])
    page.keyboard.press("ArrowRight")
    expect(page.get_by_test_id("lyrics-position")).to_have_text(f"0:{at + 5:02d}")
    page.get_by_role("slider", name="Seek").fill("60")
    expect(page.get_by_test_id("lyrics-position")).to_have_text("1:00")
    page.keyboard.press("Escape")  # out of full screen, still on the words
    expect(page.get_by_test_id("sidebar")).to_be_visible()
    expect(page.get_by_test_id("view-lyrics")).to_be_visible()
    page.keyboard.press("Escape")
    expect(page.get_by_test_id("view-home")).to_be_visible()

    # Full screen, the seek bar and buttons answer the keyboard like the rest of
    # the screen.
    page = app.open(view="lyrics", t=20000, paused=1)
    page.get_by_test_id("immersive").click()
    position = page.get_by_test_id("lyrics-position")
    seek = page.get_by_role("slider", name="Seek")
    seek.focus()
    page.keyboard.press("ArrowRight")
    expect(position).to_have_text("0:25")
    page.get_by_test_id("offset").focus()
    page.keyboard.press("ArrowLeft")
    expect(position).to_have_text("0:20")
    # A drag that ends where it began must not freeze the bar.
    seek.evaluate(
        "e => { const v = e.value; for (const x of ['60', v]) { e.value = x; e.dispatchEvent(new Event('input', {bubbles: true})) }"
        " e.dispatchEvent(new PointerEvent('pointerup', {bubbles: true})) }"
    )
    page.wait_for_timeout(50)
    page.get_by_test_id("lyrics-play").click()
    expect(position).to_have_text("0:22")
    # A drag that outlives its song does not seek the next one.
    seek.evaluate("e => { e.value = '180'; e.dispatchEvent(new Event('input', {bubbles: true})) }")
    title = page.get_by_test_id("lyrics-title").inner_text()
    page.get_by_role("button", name="Next").click()
    expect(page.get_by_test_id("lyrics-title")).not_to_have_text(title)
    seek.evaluate("e => e.dispatchEvent(new Event('change', {bubbles: true}))")
    page.wait_for_timeout(200)
    expect(position).to_have_text(re.compile("0:0"))
    # The exit button is clickable despite the window drag strip above it.
    for width, height in [(900, 600), (1280, 800)]:
        page = app.open(width=width, height=height, view="lyrics", t=20000)
        page.get_by_test_id("immersive").click()
        expect(page.get_by_test_id("player-bar")).to_have_count(0)
        page.get_by_test_id("immersive").click()
        expect(page.get_by_test_id("player-bar")).to_be_visible()

    # Lyrics are a page like any other: closing is Back, so Back afterwards does
    # not reopen them.
    page = app.open(view="home")
    expect(page.get_by_test_id("view-home")).to_be_visible()
    page.keyboard.press("Meta+l")
    page.get_by_test_id("player-bar").get_by_role("button", name="Lyrics").click()
    expect(page.get_by_test_id("view-home")).to_be_visible()
    page.keyboard.press("Meta+[")
    expect(page.get_by_test_id("view-lyrics")).to_have_count(0)

    # The words are set large, in the window and out of it.
    size = "e => parseFloat(getComputedStyle(e).fontSize)"
    for width, height in [(900, 600), (1280, 800), (1920, 1080)]:
        page = app.open(width=width, height=height, view="lyrics", t=20000)
        words = page.locator("[data-testid=lyric-scroller] ol")
        assert words.evaluate(size) >= 28, f"lyrics set at {words.evaluate(size)}px at {width}x{height}"
        page.get_by_test_id("immersive").click()
        assert words.evaluate(size) >= 28, f"full screen lyrics at {words.evaluate(size)}px"

    # In the window the sidebars stay; full screen is its own switch.
    page = app.open(view="lyrics", t=20000)
    for part in ("sidebar", "right-panel", "player-bar"):
        expect(page.get_by_test_id(part)).to_be_visible()
    full = page.get_by_test_id("fullscreen")
    expect(full).to_have_attribute("aria-label", "Full screen window")
    app.shot("in-window")
    page.get_by_test_id("immersive").click()
    for part in ("sidebar", "right-panel", "player-bar"):
        expect(page.get_by_test_id(part)).to_have_count(0)
    app.shot("full-screen")
    page.keyboard.press("f")
    expect(page.get_by_test_id("sidebar")).to_be_visible()
    # Full screen lyrics fill the app window; the window itself stays as it was.
    expect(full).to_have_attribute("aria-label", "Full screen window")
    # Shift+F is the window's own full screen, in any view.
    page.keyboard.press("Shift+F")
    expect(full).to_have_attribute("aria-label", "Exit full screen")
    expect(page.get_by_test_id("sidebar")).to_be_visible()
    page.keyboard.press("f")
    page.keyboard.press("Escape")
    expect(full).to_have_attribute("aria-label", "Exit full screen")
    page.keyboard.press("Shift+F")
    expect(full).to_have_attribute("aria-label", "Full screen window")
    # Going somewhere else leaves full screen lyrics.
    page.keyboard.press("f")
    expect(page.get_by_test_id("player-bar")).to_have_count(0)
    page.keyboard.press("Meta+k")
    expect(page.get_by_test_id("view-search")).to_be_visible()
    expect(page.get_by_test_id("sidebar")).to_be_visible()

    # In the window, Space is still one press, one change.
    page = app.open(view="lyrics", t=20000)
    play = page.get_by_test_id("play-pause")
    expect(play).to_have_attribute("aria-label", "Pause")
    page.keyboard.press("Space")
    expect(play).to_have_attribute("aria-label", "Play")

    # Keys typed elsewhere in the window are not the lyrics' to take.
    page = app.open(view="lyrics", t=20000, paused=1)
    page.get_by_role("slider", name="Volume").focus()
    page.keyboard.press("ArrowRight")
    expect(page.get_by_test_id("position")).to_have_text("0:20")

    # A clip plays behind the words, and can be turned off.
    still = app.page.screenshot(clip={"x": 0, "y": 0, "width": 360, "height": 640}, type="jpeg")
    app.page.route("**/clip.jpg", lambda route: route.fulfill(body=still, content_type="image/jpeg"))
    page = app.open(view="lyrics", t=20000, clip="/clip.jpg")
    clip = page.get_by_test_id("canvas-clip")
    expect(clip).to_be_visible()
    app.shot("clip")
    toggle = page.get_by_test_id("canvas-toggle")
    toggle.click()
    expect(clip).to_have_count(0)
    page.reload()  # the choice is remembered
    expect(toggle).to_have_attribute("aria-pressed", "false")
    toggle.click()
    expect(clip).to_be_visible()
    app.page.unroute("**/clip.jpg")

    # One that will not load gives way to the cover.
    app.page.route("**/gone.jpg", lambda route: route.fulfill(body=b"", content_type="image/jpeg"))
    page = app.open(view="lyrics", t=20000, clip="/gone.jpg")
    expect(page.get_by_test_id("canvas-clip")).to_have_count(0)
    app.page.unroute("**/gone.jpg")

    # Arrows reach unsynced words too.
    page = app.open(width=900, height=600, view="lyrics", scenario="plainLyrics")
    plain = page.get_by_test_id("plain-lyrics")
    expect(plain).to_be_visible()
    page.keyboard.press("ArrowDown")
    expect(plain).to_be_focused()
    page.wait_for_function("document.querySelector('[data-testid=plain-lyrics]').scrollTop > 0")

    # Sync offset is stored per track through the backend.
    page = app.open(view="lyrics", t=20000, paused=1)
    later = page.get_by_role("button", name="Show lyrics later")
    later.click()
    later.click()
    expect(page.get_by_test_id("offset")).to_have_text("+0.2 s")
    page.get_by_test_id("offset").click()
    expect(page.get_by_test_id("offset")).to_have_text("Sync")

    # Intro and instrumental breaks show dots that fill.
    page = app.open(view="lyrics", t=1500)
    dots = page.locator("[data-testid=interlude].current [data-unit]")
    expect(dots).to_have_count(3)
    page.wait_for_timeout(200)
    app.shot("intro")

    # Romanization swaps the words and keeps the sweep.
    page = app.open(view="lyrics", t=21000, paused=1, scenario="cjk")
    expect(page.locator(current)).to_contain_text("새벽")
    page.get_by_test_id("romanize").click()
    expect(page.locator(current)).to_contain_text("saebyeok")
    page.wait_for_timeout(100)
    assert fill(page) > 0
    app.shot("romanized")

    # Line-timed sheets light the whole line and invent no word timing.
    page = app.open(view="lyrics", t=21000, scenario="lineLyrics")
    expect(page.locator(current)).to_contain_text("Hold on")
    expect(page.locator("[data-testid=lyric-line] [data-unit]")).to_have_count(0)
    expect(page.get_by_test_id("credit")).to_have_text("Line by line · LRCLIB")
    app.shot("line-only")

    for width, height in [(900, 600), (1280, 800), (1920, 1080)]:
        for scenario in SYNCED + list(STATES):
            page = app.open(width=width, height=height, view="lyrics", t=21000, paused=1, scenario=scenario)
            expect(page.get_by_test_id(STATES.get(scenario, "lyric-scroller"))).to_be_visible()
            page.wait_for_timeout(80)
            assert not overflows(page), f"{scenario} {width}x{height} overflows: {overflows(page)}"
            app.shot(f"{scenario}-{width}")

    # Reduced motion: no blur, words light up whole.
    app.page.emulate_media(reduced_motion="reduce")
    page = app.open(view="lyrics", t=21000, paused=1)
    expect(page.locator(current)).to_be_visible()
    page.wait_for_timeout(100)
    values = page.locator(f"{current} [data-unit]").evaluate_all("els => els.map(e => Number(e.style.getPropertyValue('--p')))")
    assert set(values) <= {0, 1}, values
    assert page.locator("[data-testid=lyric-line]").first.evaluate("e => getComputedStyle(e).filter") == "none"
    app.page.emulate_media(reduced_motion="no-preference")
