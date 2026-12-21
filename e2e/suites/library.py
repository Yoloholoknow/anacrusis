"""The shell and library, used the way a person would: click, type, drag, keys."""

import re

VIEWS = ["home", "search", "liked", "playlist", "album", "artist", "devices", "settings"]
P0 = "spotify:playlist:p0"
SIZES = [(1280, 800), (900, 600), (1920, 1080)]
# On a row's title; its middle is the artist link.
TITLE = {"x": 160, "y": 26}


def no_sideways_scroll(app):
    wide = app.page.evaluate(
        "() => [document.documentElement, document.querySelector('[data-scroller]')]"
        ".filter(e => e && e.scrollWidth > e.clientWidth + 1).length"
    )
    assert wide == 0, f"horizontal overflow at {app.page.viewport_size} {app.page.url}"


def every_view(app):
    pages = [{"view": v} for v in VIEWS]
    pages += [{"view": "playlist", "uri": P0}, {"view": "album", "uri": "spotify:album:b0"}, {"view": "artist", "uri": "spotify:artist:a0"}]
    for width, height in SIZES:
        for params in pages:
            page = app.open(width=width, height=height, t=30000, **params)
            app.expect(page.get_by_test_id(f"view-{params['view']}")).to_be_visible()
            panel = page.get_by_test_id("right-panel")
            app.expect(panel.locator("li").first).to_be_attached()
            app.expect(page.get_by_test_id("loading")).to_have_count(0)
            app.expect(page.get_by_test_id("error")).to_have_count(0)
            no_sideways_scroll(app)
            app.shot(f"{params['view']}{'-page' if 'uri' in params else ''}-{width}")


def rows(page, label=None):
    scope = page.get_by_role("listbox", name=label, exact=True) if label else page
    return scope.get_by_test_id("track-row")


def menu(page, label):
    return page.get_by_role("menuitem", name=label, exact=True)


def navigation(app):
    expect, page = app.expect, app.open(view="home")
    side = page.get_by_test_id("sidebar")
    for label, view in [("Liked Songs", "liked"), ("Albums", "album"), ("Artists", "artist"), ("All playlists", "playlist"), ("Settings", "settings"), ("Home", "home")]:
        side.get_by_role("button", name=label, exact=True).click()
        expect(page.get_by_test_id(f"view-{view}")).to_be_visible()
    page.get_by_role("button", name="Back").click()
    expect(page.get_by_test_id("view-settings")).to_be_visible()
    page.get_by_role("button", name="Forward").click()
    expect(page.get_by_test_id("view-home")).to_be_visible()

    # A card opens, and back returns to where the list was scrolled.
    side.get_by_role("button", name="Liked Songs").click()
    expect(rows(page).first).to_be_visible()
    page.locator("[data-scroller]").evaluate("e => e.scrollTop = 1200")
    page.wait_for_timeout(100)
    side.get_by_role("button", name="Home", exact=True).click()
    page.get_by_role("button", name="Back").click()
    expect(page.get_by_test_id("view-liked")).to_be_visible()
    page.wait_for_function("document.querySelector('[data-scroller]').scrollTop === 1200")


def player(app):
    expect, page = app.expect, app.open(view="home", t=5000)
    bar = page.get_by_test_id("player-bar")
    title = page.get_by_test_id("now-title")
    position = page.get_by_test_id("position")
    play = page.get_by_test_id("play-pause")
    expect(position).to_have_text("0:05")
    expect(position).to_have_text("0:07")
    play.click()
    expect(play).to_have_attribute("aria-label", "Play")

    # Click and drag the seek bar; the bubble previews the time.
    seek = bar.get_by_role("slider", name="Seek")
    box = seek.bounding_box()
    y = box["y"] + box["height"] / 2
    page.mouse.click(box["x"] + box["width"] / 2, y)
    total = seek.get_attribute("aria-valuemax")
    expect(position).to_have_text(f"{int(int(total) / 2000) // 60}:{int(int(total) / 2000) % 60:02d}")
    page.mouse.move(box["x"] + box["width"] / 2, y)
    page.mouse.down()
    page.mouse.move(box["x"] + box["width"] * 0.25, y, steps=4)
    expect(seek.locator("output")).to_be_visible()
    app.shot("seek-preview")
    page.mouse.up()
    expect(position).to_have_text(f"{int(int(total) / 4000) // 60}:{int(int(total) / 4000) % 60:02d}")

    volume = bar.get_by_role("slider", name="Volume")
    expect(volume).to_have_attribute("aria-valuenow", "70")
    bar.get_by_role("button", name="Mute").click()
    expect(volume).to_have_attribute("aria-valuenow", "0")
    bar.get_by_role("button", name="Unmute").click()
    expect(volume).to_have_attribute("aria-valuenow", "70")
    box = volume.bounding_box()
    page.mouse.click(box["x"] + box["width"] * 0.25, box["y"] + box["height"] / 2)
    expect(volume).to_have_attribute("aria-valuenow", "25")

    shuffle = page.get_by_test_id("shuffle")
    for mode in ["on", "smart", "off"]:
        shuffle.click()
        expect(shuffle).to_have_attribute("data-mode", mode)
    repeat = page.get_by_test_id("repeat")
    for mode in ["context", "track", "off"]:
        repeat.click()
        expect(repeat).to_have_attribute("data-mode", mode)

    before = title.inner_text()
    bar.get_by_role("button", name="Next").click()
    expect(title).not_to_have_text(before)
    bar.get_by_role("button", name="Previous").click()
    expect(title).to_have_text(before)

    like = bar.get_by_role("button", name="Unlike")
    like.click()
    expect(page.get_by_test_id("toast").last).to_have_text("Removed from Liked Songs")
    expect(bar.get_by_role("button", name="Like", exact=True)).to_be_visible()

    bar.get_by_role("button", name="Devices").click()
    picker = page.get_by_test_id("device-picker")
    app.expect(picker.get_by_role("button", name="Kitchen speaker")).to_be_visible()
    app.shot("device-picker")
    picker.get_by_role("button", name="Kitchen speaker").click()
    expect(picker).to_have_count(0)
    expect(bar.get_by_text("Kitchen speaker")).to_be_visible()

    panel = page.get_by_test_id("right-panel")
    panel.get_by_role("button", name="Close panel").click()
    expect(panel).to_have_count(0)
    page.reload()
    expect(page.get_by_test_id("shell")).to_be_visible()
    expect(panel).to_have_count(0)
    page.get_by_role("button", name="Now playing panel").click()
    expect(panel).to_be_visible()


def playlist(app):
    expect, page = app.expect, app.open(view="playlist", uri=P0, paused=1)
    title = page.get_by_test_id("now-title")
    songs = rows(page, "Late Drive")
    names = lambda: songs.locator(".name").all_inner_texts()
    app.expect(songs.first).to_be_visible()
    start = names()

    # Click selects without playing; double-click and Enter play.
    was = title.inner_text()
    songs.nth(2).click(position=TITLE)
    expect(songs.nth(2)).to_have_attribute("aria-selected", "true")
    expect(title).to_have_text(was)
    songs.nth(2).dblclick(position=TITLE)
    expect(title).to_have_text(start[2])
    page.mouse.move(0, 0)  # hovering a row swaps the indicator for a play button
    expect(songs.nth(2).get_by_test_id("playing-indicator")).to_be_visible()
    page.keyboard.press("ArrowDown")
    page.keyboard.press("Enter")
    expect(title).to_have_text(start[3])
    app.shot("playlist-selected")

    # Row hover actions.
    songs.nth(5).hover()
    songs.nth(5).get_by_role("button", name="Add to queue").click()
    expect(page.get_by_test_id("toast").last).to_contain_text("to queue")
    songs.nth(5).get_by_role("button", name=f"Play {start[5]}").click()
    expect(title).to_have_text(start[5])
    heart = songs.nth(1).get_by_role("button", name="Like", exact=True)
    songs.nth(1).hover()
    heart.click()
    expect(songs.nth(1).get_by_role("button", name="Unlike")).to_be_visible()

    # Context menu: add to another playlist, go to album and artist.
    songs.nth(0).click(button="right")
    expect(page.get_by_test_id("menu")).to_be_visible()
    app.shot("context-menu")
    page.keyboard.press("Escape")
    expect(page.get_by_test_id("menu")).to_have_count(0)
    songs.nth(0).click(button="right")
    menu(page, "Add to playlist").click()
    menu(page, "Focus Water").click()
    expect(page.get_by_test_id("toast").last).to_have_text("Added to Focus Water")
    songs.nth(0).click(button="right")
    menu(page, "Go to album").click()
    expect(page.get_by_test_id("view-album")).to_be_visible()
    page.get_by_role("button", name="Back").click()
    songs.nth(0).get_by_role("button", name="More actions").click(force=True)
    menu(page, "Go to artist").click()
    expect(page.get_by_test_id("view-artist")).to_be_visible()
    page.get_by_role("button", name="Back").click()

    # Remove asks first.
    first = names()[0]
    songs.nth(0).click(button="right")
    menu(page, "Remove from this playlist").click()
    dialog = page.get_by_test_id("dialog")
    expect(dialog).to_contain_text("Remove from playlist?")
    app.shot("confirm-remove")
    dialog.get_by_role("button", name="Cancel").click()
    expect(songs.nth(0).locator(".name")).to_have_text(first)
    songs.nth(0).click(position=TITLE)
    page.keyboard.press("Delete")
    dialog.get_by_role("button", name="Remove").click()
    expect(songs.nth(0).locator(".name")).not_to_have_text(first)

    # Drag row 1 down to third place, then move it back with the keyboard.
    a = names()[:3]
    from_box, to_box = songs.nth(0).bounding_box(), songs.nth(2).bounding_box()
    page.mouse.move(from_box["x"] + 200, from_box["y"] + 26)
    page.mouse.down()
    page.mouse.move(from_box["x"] + 200, to_box["y"] + 32, steps=8)
    app.shot("dragging")
    page.mouse.up()
    expect(songs.nth(2).locator(".name")).to_have_text(a[0])
    expect(songs.nth(0).locator(".name")).to_have_text(a[1])
    page.keyboard.press("Alt+ArrowUp")
    expect(songs.nth(1).locator(".name")).to_have_text(a[0])

    # Filter.
    page.get_by_label("Filter songs").fill("zzzz")
    expect(page.get_by_text("No matches")).to_be_visible()
    wanted = "Quiet Window"
    page.get_by_label("Filter songs").fill(wanted.lower())
    expect(songs.first.locator(".name")).to_have_text(wanted)
    page.get_by_label("Filter songs").fill("")

    # Shuffle play.
    page.get_by_test_id("view-playlist").get_by_role("button", name="Shuffle", exact=True).click()
    expect(page.get_by_test_id("shuffle")).to_have_attribute("data-mode", "on")

    # Create, rename, delete.
    page.get_by_role("button", name="New playlist").first.click()
    dialog.get_by_label("Name").fill("Road Test")
    dialog.get_by_role("button", name="Create").click()
    expect(page.get_by_role("heading", name="Road Test")).to_be_visible()
    expect(page.get_by_text("This playlist is empty")).to_be_visible()
    app.shot("playlist-empty")
    page.get_by_role("button", name="Playlist options").click()
    menu(page, "Rename…").click()
    dialog.get_by_label("Name").fill("Road Trip")
    dialog.get_by_label("Name").press("Enter")
    expect(page.get_by_role("heading", name="Road Trip")).to_be_visible()
    side = page.get_by_test_id("sidebar-playlists")
    expect(side.get_by_role("button", name="Road Trip")).to_be_visible()
    side.get_by_role("button", name="Road Trip").click(button="right")
    menu(page, "Pin to sidebar").click()
    expect(side.get_by_role("button", name="Road Trip")).to_contain_text("Pinned")
    side.get_by_role("button", name="Road Trip").click(button="right")
    menu(page, "Delete…").click()
    dialog.get_by_role("button", name="Delete").click()
    expect(side.get_by_role("button", name="Road Trip")).to_have_count(0)
    expect(page.get_by_test_id("view-home")).to_be_visible()
    page.wait_for_timeout(200)
    expect(page.get_by_test_id("action-error")).to_have_count(0)


def library(app):
    expect, page = app.expect, app.open(view="album")
    card = page.get_by_test_id("card").first
    card.locator("button.open").click()
    expect(page.get_by_role("heading", name="Night Ferry")).to_be_visible()
    page.get_by_role("button", name="Saved").click()
    expect(page.get_by_role("button", name="Save", exact=True)).to_be_visible()
    page.get_by_role("button", name="Play Night Ferry").click()
    page.mouse.move(0, 0)
    expect(rows(page).first.get_by_test_id("playing-indicator")).to_be_visible()

    page = app.open(view="artist", uri="spotify:artist:a1")
    page.get_by_role("button", name="Following").click()
    expect(page.get_by_role("button", name="Follow", exact=True)).to_be_visible()
    page.get_by_role("button", name="Play Mira Holt", exact=True).click()
    expect(page.get_by_test_id("player-bar")).to_contain_text("Mira Holt")

    page = app.open(view="home")
    page.get_by_role("button", name="Play Focus Water").first.click()
    expect(page.get_by_test_id("sidebar-playlists").get_by_role("button", name="Focus Water").locator(".eq")).to_be_visible()


def large(app):
    expect = app.expect
    page = app.open(view="liked", scenario="large")
    expect(page.get_by_text("10,000 songs")).to_be_visible()
    expect(rows(page).first).to_be_visible()
    assert rows(page).count() < 60, "long lists must be virtualised"
    scroller = page.locator("[data-scroller]")
    scroller.evaluate("e => e.scrollTop = 5000 * 52")
    expect(rows(page).filter(has_text="5000").first).to_be_visible()
    app.shot("liked-5000")
    assert rows(page).count() < 60
    scroller.evaluate("e => e.scrollTop = e.scrollHeight")
    expect(rows(page).last.locator(".n")).to_have_text("10000")
    expect(page.get_by_test_id("sidebar-playlists").get_by_role("button")).to_have_count(500)


def search(app):
    expect, page = app.expect, app.open(view="home")
    expect(page.get_by_test_id("shell")).to_be_visible()
    page.keyboard.press("Meta+k")
    box = page.get_by_role("textbox", name="Search", exact=True)
    expect(box).to_be_focused()
    expect(page.get_by_test_id("view-search")).to_be_visible()
    # A space typed in the box is text, not play/pause.
    box.press_sequentially("quiet window", delay=20)
    results = page.get_by_test_id("results")
    expect(results).to_have_attribute("data-query", "quiet window")
    expect(page.get_by_test_id("play-pause")).to_have_attribute("aria-label", "Pause")
    box.fill("paper")
    expect(results).to_have_attribute("data-query", "paper")
    expect(page.get_by_test_id("top-result")).to_contain_text("Paper Lanterns")
    app.shot("search-results")
    for tab in ["Songs", "Albums", "Artists", "Playlists", "All"]:
        page.get_by_role("tab", name=tab).click()
        expect(page.get_by_role("tab", name=tab)).to_have_attribute("aria-selected", "true")
    page.get_by_role("tab", name="Songs").click()
    first = rows(page).first.locator(".name").inner_text()
    rows(page).first.dblclick(position=TITLE)
    expect(page.get_by_test_id("now-title")).to_have_text(first)
    box.fill("qqqqq")
    expect(page.get_by_text("No results")).to_be_visible()
    app.shot("search-none")
    page.get_by_role("button", name="Clear search").click()
    expect(page.get_by_text("Your top artists")).to_be_visible()

    # A slow, older answer must not replace a newer one.
    box.fill("paper")
    page.wait_for_timeout(260)
    box.fill("mira")
    expect(results).to_have_attribute("data-query", "mira")
    page.wait_for_timeout(300)
    expect(results).to_have_attribute("data-query", "mira")


def queue_and_devices(app):
    expect, page = app.expect, app.open(view="home", paused=1)
    panel = page.get_by_test_id("right-panel")
    button = page.get_by_test_id("player-bar").get_by_role("button", name="Queue", exact=True)
    button.click()
    upcoming = panel.get_by_role("list", name="Next up").get_by_role("button")
    expect(page.get_by_test_id("view-home")).to_be_visible()  # the page stays put
    third = upcoming.nth(2).locator(".name").inner_text()
    upcoming.nth(2).click()
    expect(page.get_by_test_id("now-title")).to_have_text(third)
    expect(panel.get_by_role("list", name="Now playing").locator(".name")).to_have_text(third)
    after = upcoming.nth(0).locator(".name").inner_text()
    upcoming.nth(0).click()
    expect(page.get_by_test_id("now-title")).to_have_text(after)
    app.shot("queue-panel")
    # The button again puts the panel back as it was.
    button.click()
    expect(panel.get_by_role("list", name="Up next")).to_be_visible()

    # A closed panel opens for the queue and closes again after.
    page.get_by_role("button", name="Now playing panel").click()
    expect(panel).to_have_count(0)
    button.click()
    expect(panel.get_by_role("list", name="Next up")).to_be_visible()
    button.click()
    expect(panel).to_have_count(0)
    page.get_by_role("button", name="Now playing panel").click()

    # Too narrow for a column, the queue slides over the page.
    page = app.open(width=900, height=600, view="home")
    expect(panel).to_be_hidden()
    button.click()
    expect(panel.get_by_role("list", name="Next up")).to_be_visible()
    app.shot("queue-narrow")
    panel.get_by_role("button", name="Close panel").click()
    expect(panel).to_be_hidden()

    page = app.open(view="devices")
    main = page.get_by_test_id("view-devices")
    main.get_by_role("button", name="Phone Smartphone").click()
    expect(main.get_by_text("on Phone")).to_be_visible()


def letters(app):
    """The single-letter keys and ⌘,."""
    expect, page = app.expect, app.open(view="home", t=10000)
    title = page.get_by_test_id("now-title")
    volume = page.get_by_role("slider", name="Volume")
    toast = page.get_by_test_id("toast").last
    panel = page.get_by_test_id("right-panel")
    expect(page.get_by_test_id("play-pause")).to_have_attribute("aria-label", "Pause")
    first = title.inner_text()
    page.keyboard.press("n")
    expect(title).not_to_have_text(first)
    page.keyboard.press("p")
    expect(title).to_have_text(first)
    page.keyboard.press("=")
    page.keyboard.press("+")
    expect(volume).to_have_attribute("aria-valuenow", "80")
    page.keyboard.press("-")
    expect(volume).to_have_attribute("aria-valuenow", "75")
    page.keyboard.press("m")
    expect(volume).to_have_attribute("aria-valuenow", "0")
    page.keyboard.press("m")
    expect(volume).to_have_attribute("aria-valuenow", "75")
    for key, mode in (("s", "shuffle"), ("r", "repeat")):
        button = page.get_by_test_id(mode)
        before = button.get_attribute("data-mode")
        page.keyboard.press(key)
        expect(button).not_to_have_attribute("data-mode", before)
    page.keyboard.press("t")
    expect(toast).to_contain_text("Romanized lyrics on")
    page.keyboard.press("t")
    expect(toast).to_contain_text("Romanized lyrics off")
    page.keyboard.press("q")
    expect(panel).to_be_visible()
    expect(panel.get_by_role("button", name="Queue", exact=True)).to_have_attribute("aria-pressed", "true")
    page.keyboard.press("q")
    expect(panel.get_by_role("button", name="Queue", exact=True)).to_have_attribute("aria-pressed", "false")
    page.keyboard.press("\\")
    expect(panel).to_have_count(0)
    page.keyboard.press("\\")
    expect(panel).to_be_visible()
    page.keyboard.press("v")
    expect(page.get_by_test_id("view-album")).to_be_visible()
    page.keyboard.press("Shift+V")
    expect(page.get_by_test_id("view-artist")).to_be_visible()
    page.keyboard.press("?")
    expect(page.get_by_role("heading", name="Keyboard")).to_be_in_viewport()
    page.wait_for_timeout(500)  # the view fades in
    bar = page.get_by_placeholder("Search songs, albums, artists").bounding_box()
    assert page.get_by_role("heading", name="Keyboard").bounding_box()["y"] > bar["y"] + bar["height"], "heading under the top bar"
    app.shot("keys")
    page.keyboard.press("Escape")
    page.keyboard.press("/")
    box = page.get_by_role("textbox", name="Search", exact=True)
    expect(box).to_be_focused()
    # Typed, not acted on.
    current = title.inner_text()
    page.keyboard.type("nmtq/")
    expect(box).to_have_value("nmtq/")
    expect(title).to_have_text(current)
    expect(volume).to_have_attribute("aria-valuenow", "75")
    page.keyboard.press("Meta+,")
    expect(page.get_by_test_id("view-settings")).to_be_visible()
    expect(page.get_by_role("switch", name="Romanize lyrics")).not_to_be_checked()


def links(app):
    """Web links go to the browser, not the web view."""
    expect, page = app.expect, app.open(view="settings")
    root = page.locator("html")
    page.get_by_role("link", name="developer.spotify.com/dashboard").click()
    expect(root).to_have_attribute("data-opened", "https://developer.spotify.com/dashboard")
    page.get_by_role("link", name="Spicy Lyrics").press("Enter")
    expect(root).to_have_attribute("data-opened", "https://spicylyrics.org")
    page.get_by_role("button", name="Show in Finder").click()
    expect(root).to_have_attribute("data-opened", "config")
    expect(page.get_by_test_id("view-settings")).to_be_visible()
    # The lyrics credit shows beside an open side panel, and links to its source.
    page = app.open(view="lyrics", t=40000)
    expect(page.get_by_test_id("right-panel")).to_be_visible()
    credit = page.get_by_test_id("credit")
    expect(credit).to_be_visible()
    credit.get_by_role("link").click()
    expect(page.locator("html")).to_have_attribute("data-opened", re.compile("^https://"))


def keyboard(app):
    expect, page = app.expect, app.open(view="home", t=10000)
    play = page.get_by_test_id("play-pause")
    title = page.get_by_test_id("now-title")
    volume = page.get_by_role("slider", name="Volume")
    expect(play).to_have_attribute("aria-label", "Pause")
    page.keyboard.press("Space")
    expect(play).to_have_attribute("aria-label", "Play")
    page.keyboard.press("Space")
    expect(play).to_have_attribute("aria-label", "Pause")
    # After clicking a button, Space is still play/pause, not that button again.
    before = title.inner_text()
    page.get_by_role("button", name="Next").click()
    expect(title).not_to_have_text(before)
    after = title.inner_text()
    page.keyboard.press("Space")
    expect(play).to_have_attribute("aria-label", "Play")
    expect(title).to_have_text(after)
    page.keyboard.press("Meta+ArrowRight")
    expect(title).not_to_have_text(after)
    page.keyboard.press("Meta+ArrowLeft")
    expect(title).to_have_text(after)
    page.keyboard.press("Meta+ArrowUp")
    expect(volume).to_have_attribute("aria-valuenow", "75")
    page.keyboard.press("Meta+ArrowDown")
    expect(volume).to_have_attribute("aria-valuenow", "70")
    # A button reached with Tab keeps Space for itself.
    page.get_by_role("button", name="Next").focus()
    page.keyboard.press("Tab")
    page.keyboard.press("Shift+Tab")
    current = title.inner_text()
    page.keyboard.press("Space")
    expect(title).not_to_have_text(current)
    page.keyboard.press("Meta+f")
    box = page.get_by_role("textbox", name="Search", exact=True)
    expect(box).to_be_focused()
    page.keyboard.press("Meta+ArrowUp")
    expect(volume).to_have_attribute("aria-valuenow", "70")
    page.keyboard.press("Escape")
    page.keyboard.press("Escape")
    expect(page.get_by_test_id("view-home")).to_be_visible()
    page.keyboard.press("Meta+l")
    expect(page.get_by_test_id("view-lyrics")).to_be_visible()
    page.keyboard.press("Meta+l")
    expect(page.get_by_test_id("view-home")).to_be_visible()
    # Coming back from lyrics leaves the search box alone.
    expect(box).not_to_be_focused()

    # The last view is remembered through settings.
    page.get_by_test_id("sidebar").get_by_role("button", name="Settings").click()
    switch = page.get_by_role("switch", name="Romanize lyrics")
    switch.click()
    expect(switch).to_be_checked()


def states(app):
    expect = app.expect
    page = app.open(view="home", scenario="signedOut")
    expect(page.get_by_test_id("gate")).to_be_visible()
    expect(page.get_by_test_id("shell")).to_have_count(0)
    app.shot("signed-out")
    page.get_by_role("button", name="Sign in with Spotify").click()
    expect(page.get_by_test_id("shell")).to_be_visible()
    page.get_by_test_id("sidebar").get_by_role("button", name="Settings").click()
    page.get_by_role("button", name="Sign out").click()
    expect(page.get_by_test_id("gate")).to_be_visible()

    page = app.open(view="home", scenario="noClientId")
    gate = page.get_by_test_id("gate")
    expect(gate).to_contain_text("http://127.0.0.1:8888/callback")
    app.shot("no-client-id")
    # A wrong ID says why, by the field; a good one leads to sign-in.
    field = gate.get_by_label("Client ID")
    field.fill("nope")
    gate.get_by_role("button", name="Save").click()
    expect(gate.get_by_role("alert")).to_contain_text("32 letters and numbers")
    field.fill("0123456789abcdef0123456789abcdef")
    gate.get_by_role("button", name="Save").click()
    expect(gate.get_by_role("button", name="Sign in with Spotify")).to_be_visible()

    page = app.open(view="liked", scenario="offline")
    expect(page.get_by_test_id("banner")).to_contain_text("offline")
    expect(page.get_by_test_id("error")).to_contain_text("No internet connection")
    app.shot("offline")
    page.get_by_test_id("error").get_by_role("button", name="Try again").click()
    expect(page.get_by_test_id("error")).to_contain_text("No internet connection")
    page.get_by_role("button", name="Next").click()
    expect(page.get_by_test_id("action-error")).to_contain_text("No internet connection")
    page.get_by_role("button", name="Dismiss").click()
    expect(page.get_by_test_id("action-error")).to_have_count(0)

    for view in VIEWS:
        page = app.open(view=view, scenario="error")
        expect(page.get_by_test_id(f"view-{view}")).to_be_visible()
        if view not in ("settings",):
            if view == "search":
                page.get_by_role("textbox", name="Search", exact=True).fill("a")
            expect(page.get_by_test_id("error").first).to_be_visible()
    app.shot("error")

    for view in ["home", "liked", "playlist", "album", "artist"]:
        page = app.open(view=view, scenario="loading")
        expect(page.get_by_test_id("loading").first).to_be_visible()
        app.shot(f"loading-{view}")

    for view in VIEWS:
        page = app.open(view=view, scenario="empty")
        expect(page.get_by_test_id(f"view-{view}")).to_be_visible()
        expect(page.get_by_test_id("loading")).to_have_count(0)
        app.shot(f"empty-{view}")
    for view, text in [("home", "Your library is empty"), ("liked", "No liked songs yet"), ("queue", "Nothing queued"), ("album", "No saved albums")]:
        expect(app.open(view=view, scenario="empty").get_by_text(text)).to_be_visible()

    for scenario in ["longText", "cjk"]:
        for width, height in [(900, 600), (1280, 800)]:
            for params in [{"view": "home"}, {"view": "playlist", "uri": P0}, {"view": "queue"}]:
                page = app.open(width=width, height=height, scenario=scenario, **params)
                if params["view"] == "queue":
                    ready = page.get_by_role("list", name="Next up")
                else:
                    ready = page.get_by_test_id("track-row" if "uri" in params else "tiles").first
                expect(ready).to_be_visible()
                expect(page.get_by_test_id("loading")).to_have_count(0)
                no_sideways_scroll(app)
                app.shot(f"{scenario}-{params['view']}-{width}")


def regressions(app):
    expect = app.expect

    # Right Arrow opens the focused item's submenu, even below disabled ones.
    page = app.open(view="album", uri="spotify:album:b0", paused=1)
    off = rows(page).nth(3)
    expect(off).to_contain_text("Unavailable")
    off.click(button="right", position=TITLE)
    expect(menu(page, "Add to playlist")).to_be_focused()
    page.keyboard.press("ArrowRight")
    expect(menu(page, "New playlist…")).to_be_visible()

    # Double-clicking a button in a row is not a request to play the row.
    page = app.open(view="playlist", uri=P0, paused=1)
    songs = rows(page, "Late Drive")
    title = page.get_by_test_id("now-title")
    expect(songs.first).to_be_visible()
    was = title.inner_text()
    songs.nth(3).hover()
    songs.nth(3).get_by_role("button", name="Add to queue").dblclick()
    page.wait_for_timeout(150)
    expect(title).to_have_text(was)

    # Rename starts with the old name selected, so typing replaces it.
    page.get_by_role("button", name="Playlist options").click()
    menu(page, "Rename…").click()
    field = page.get_by_test_id("dialog").get_by_label("Name")
    expect(field).to_have_value("Late Drive")
    page.keyboard.type("Early Start")
    expect(field).to_have_value("Early Start")
    page.keyboard.press("Escape")

    # A held Space toggles once.
    play = page.get_by_test_id("play-pause")
    page.get_by_test_id("view-playlist").click(position={"x": 5, "y": 200})
    page.keyboard.down("Space")
    page.wait_for_timeout(100)
    page.keyboard.down("Space")
    page.keyboard.up("Space")
    page.wait_for_timeout(150)
    expect(play).to_have_attribute("aria-label", "Pause")

    # A cancelled volume drag lets go of the dragged value.
    volume = page.get_by_role("slider", name="Volume")
    box = volume.bounding_box()
    y = box["y"] + box["height"] / 2
    page.mouse.move(box["x"] + box["width"] * 0.5, y)
    page.mouse.down()
    page.mouse.move(box["x"] + box["width"] * 0.9, y)
    volume.dispatch_event("pointercancel")
    page.mouse.up()
    page.keyboard.press("Meta+ArrowDown")
    page.keyboard.press("Meta+ArrowDown")
    page.wait_for_timeout(250)
    shown = int(volume.get_attribute("aria-valuenow"))
    assert shown < 90, f"volume slider stuck at {shown}"

    # Back from an album returns to the same results and tab, at once.
    page = app.open(view="search", paused=1)
    page.get_by_role("textbox", name="Search", exact=True).fill("a")
    expect(page.get_by_test_id("results")).to_be_visible()
    page.get_by_role("tab", name="Albums").click()
    page.get_by_test_id("card").first.locator("button.open").click()
    expect(page.get_by_test_id("view-album")).to_be_visible()
    page.get_by_role("button", name="Back").click()
    expect(page.get_by_role("tab", name="Albums")).to_have_attribute("aria-selected", "true", timeout=200)
    expect(page.get_by_test_id("results")).to_be_visible(timeout=200)

    # Saving from a menu is reflected the next time the menu opens.
    page = app.open(view="artist", uri="spotify:artist:a1")
    card = page.get_by_test_id("card").first
    card.click(button="right")
    was_saved = menu(page, "Remove from your albums").count() == 1
    before, after = ("Remove from your albums", "Save album") if was_saved else ("Save album", "Remove from your albums")
    menu(page, before).click()
    expect(page.get_by_test_id("toast").last).to_be_visible()
    page.wait_for_timeout(200)
    card.click(button="right")
    expect(menu(page, after)).to_be_visible()
    page.keyboard.press("Escape")

    # Unliking a song above the loaded rows takes exactly one off the count.
    page = app.open(view="liked", scenario="large", paused=1)
    expect(page.get_by_text("10,000 songs")).to_be_visible()
    bar = page.get_by_test_id("player-bar")
    expect(bar.get_by_role("button", name="Unlike")).to_be_visible()
    page.locator("[data-scroller]").evaluate("e => e.scrollTop = 5000 * 52")
    expect(rows(page).filter(has_text="5000").first).to_be_visible()
    bar.get_by_role("button", name="Unlike").click()
    page.wait_for_timeout(400)
    expect(page.get_by_text("9,999 songs")).to_be_visible()


def song_keys(app):
    """Keys that act on songs and playlists, and the button beside the heart."""
    expect, page = app.expect, app.open(view="home", t=10000)
    menu = page.get_by_test_id("menu")
    toast = page.get_by_test_id("toast").last
    # The player bar has a way into playlists, not only into Liked Songs.
    page.get_by_test_id("add-to-playlist").click()
    expect(menu.get_by_role("menuitem", name="New playlist…")).to_be_visible()
    expect(menu.get_by_role("menuitem").nth(1)).to_be_visible()
    page.keyboard.press("Escape")
    expect(menu).to_have_count(0)
    page.keyboard.press("a")
    expect(menu.get_by_role("menuitem", name="New playlist…")).to_be_visible()
    page.wait_for_timeout(300)
    app.shot("add-to-playlist")
    menu.get_by_role("menuitem").nth(1).click()
    expect(toast).to_contain_text("Added to")
    page.keyboard.press("Shift+L")
    expect(toast).to_contain_text("Liked Songs")
    # Seek and volume with nothing focused.
    seek = page.get_by_role("slider", name="Seek")
    before = int(seek.get_attribute("aria-valuenow"))
    page.keyboard.press("ArrowRight")
    page.wait_for_timeout(300)
    assert int(seek.get_attribute("aria-valuenow")) >= before + 4000, "→ seeks forward"
    volume = page.get_by_role("slider", name="Volume")
    level = int(volume.get_attribute("aria-valuenow"))
    page.keyboard.press("ArrowDown")
    expect(volume).to_have_attribute("aria-valuenow", str(level - 5))
    # Quick jump.
    page.keyboard.press("Meta+p")
    box = page.get_by_test_id("quick-jump")
    expect(box).to_be_visible()
    page.wait_for_timeout(300)
    app.shot("quick-jump")
    box.get_by_role("combobox").fill("sett")
    page.keyboard.press("Enter")
    expect(page.get_by_test_id("view-settings")).to_be_visible()
    expect(box).to_have_count(0)
    page.keyboard.press("Meta+p")
    expect(box).to_be_visible()
    page.keyboard.press("Meta+p")
    expect(box).to_have_count(0)
    page.keyboard.press("l")
    expect(page.get_by_test_id("view-liked")).to_be_visible()
    # On the selected song: A adds it to a playlist.
    page.get_by_test_id("tracks").get_by_role("listbox").focus()
    page.keyboard.press("ArrowDown")
    page.keyboard.press("a")
    expect(menu.get_by_role("menuitem", name="New playlist…")).to_be_visible()
    page.keyboard.press("Escape")


def run(app):
    every_view(app)
    navigation(app)
    player(app)
    playlist(app)
    library(app)
    large(app)
    search(app)
    queue_and_devices(app)
    keyboard(app)
    letters(app)
    song_keys(app)
    links(app)
    states(app)
    regressions(app)
