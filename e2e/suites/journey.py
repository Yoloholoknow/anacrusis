"""One long evening with the app, start to finish, without reloading in between.

Sign in, look around, search, play, seek, watch the words, build a playlist,
queue, switch device, sign out. Each step asserts what the user would see.
"""

# On a row's title; its middle is the artist link.
TITLE = {"x": 160, "y": 26}

# Samples the lyrics screen every frame: scroll offset, current row, and the
# sweep of each unit in it.
SAMPLE = """(ms) => new Promise(done => {
  const list = document.querySelector('[data-testid=lyric-scroller] ol');
  const frames = [], start = performance.now();
  (function frame(now) {
    const row = list.querySelector('li.current');
    frames.push({
      y: new DOMMatrix(getComputedStyle(list).transform).m42,
      row: [...list.children].indexOf(row),
      fill: [...row.querySelectorAll('[data-unit]')].map(e => Number(e.dataset.p || 0)),
    });
    if (now - start < ms) requestAnimationFrame(frame); else done(frames);
  })(start);
})"""


def check_motion(frames):
    """The words glide: no jumps, no scrolling back, no highlight going backwards."""
    steps = [b["y"] - a["y"] for a, b in zip(frames, frames[1:])]
    assert max(steps) < 0.5, f"the lyrics scrolled backwards by {max(steps)}px"
    # A snap would move a whole line (60px and more) in one frame.
    assert min(steps) > -24, f"the lyrics jumped {-min(steps)}px in one frame"
    assert any(s < -0.5 for s in steps), "no line change was sampled"
    for a, b in zip(frames, frames[1:]):
        if a["row"] == b["row"]:
            assert all(q >= p for p, q in zip(a["fill"], b["fill"])), "a highlight went backwards"
    partial = [p for f in frames for p in f["fill"] if 0.05 < p < 0.95]
    assert partial, "words light up in blocks instead of sweeping"


def run(app):
    expect = app.expect
    page = app.open(view="home", scenario="signedOut")

    def view(name):
        return page.get_by_test_id(f"view-{name}")

    def rows(label=None):
        scope = page.get_by_role("listbox", name=label, exact=True) if label else page
        return scope.get_by_test_id("track-row")

    def menu(label):
        return page.get_by_role("menuitem", name=label, exact=True)

    side = page.get_by_test_id("sidebar")
    bar = page.get_by_test_id("player-bar")
    title = page.get_by_test_id("now-title")
    play = page.get_by_test_id("play-pause")
    dialog = page.get_by_test_id("dialog")
    toast = page.get_by_test_id("toast").last

    def go(label, name):
        side.get_by_role("button", name=label, exact=True).click()
        expect(view(name)).to_be_visible()

    # Sign in; the library appears without a restart.
    expect(page.get_by_test_id("gate")).to_be_visible()
    app.shot("01-signed-out")
    page.get_by_role("button", name="Sign in with Spotify").click()
    expect(page.get_by_test_id("shell")).to_be_visible()
    expect(view("home")).to_be_visible()
    expect(page.get_by_test_id("tiles")).to_be_visible()
    expect(title).not_to_have_text("Nothing playing")
    app.shot("02-home")

    # Play a playlist from its tile; the bar, the sidebar and the panel agree.
    page.get_by_role("button", name="Play Focus Water").first.click()
    expect(side.get_by_role("button", name="Focus Water").locator(".eq")).to_be_visible()
    expect(play).to_have_attribute("aria-label", "Pause")
    song = title.inner_text()
    expect(page.get_by_test_id("right-panel").locator("h3")).to_have_text(song)

    # Pause, seek, resume, volume.
    play.click()
    expect(play).to_have_attribute("aria-label", "Play")
    seek = bar.get_by_role("slider", name="Seek")
    box = seek.bounding_box()
    page.mouse.click(box["x"] + box["width"] / 2, box["y"] + box["height"] / 2)
    half = int(seek.get_attribute("aria-valuemax")) // 2000
    expect(page.get_by_test_id("position")).to_have_text(f"{half // 60}:{half % 60:02d}")
    page.mouse.move(box["x"] + box["width"] / 2, box["y"] - 120)
    play.click()
    expect(play).to_have_attribute("aria-label", "Pause")
    volume = bar.get_by_role("slider", name="Volume")
    box = volume.bounding_box()
    page.mouse.click(box["x"] + box["width"] * 0.4, box["y"] + box["height"] / 2)
    expect(volume).to_have_attribute("aria-valuenow", "40")

    # Liked Songs: every artist that fits is shown whole, and the explicit
    # badge sits beside its title, not on a line of its own.
    go("Liked Songs", "liked")
    expect(rows().first).to_be_visible()
    pair = page.locator(".item .artist", has_text=",").first
    # Names run on as text and end in one ellipsis, only when they overflow.
    cut, wanted, given = pair.evaluate(
        "e => [[...e.children].some(c => getComputedStyle(c).display !== 'inline'), e.scrollWidth, e.clientWidth]"
    )
    assert not cut, f"each artist name truncates on its own ({wanted}px in {given}px)"
    explicit = page.locator(".item", has=page.locator("abbr")).first
    offset = explicit.evaluate(
        "e => { const m = r => r.y + r.height / 2; return Math.abs("
        "m(e.querySelector('abbr').getBoundingClientRect()) - m(e.querySelector('.name').getBoundingClientRect())) }"
    )
    assert offset < 4, f"explicit badge is {offset}px off its title"
    app.shot("03-liked")
    rows().nth(2).dblclick(position=TITLE)
    expect(title).to_have_text(rows().nth(2).locator(".name").inner_text())

    # Search from the keyboard and play a result.
    page.keyboard.press("Meta+k")
    search = page.get_by_role("textbox", name="Search", exact=True)
    expect(search).to_be_focused()
    search.fill("harbour")
    expect(page.get_by_test_id("results")).to_have_attribute("data-query", "harbour")
    app.shot("04-search")
    page.get_by_role("tab", name="Songs").click()
    found = rows().first.locator(".name").inner_text()
    rows().first.dblclick(position=TITLE)
    expect(title).to_have_text(found)

    # Lyrics: the words arrive, sweep, and glide from line to line.
    bar.get_by_role("button", name="Lyrics").click()
    expect(view("lyrics")).to_be_visible()
    expect(page.get_by_test_id("lyric-scroller")).to_be_visible()
    first_line = page.locator("[data-testid=lyric-line] button").first
    first_line.click()
    current = page.locator("[data-testid=lyric-line].current")
    expect(current).to_contain_text("Streetlights")
    page.mouse.move(0, 0)
    check_motion(page.evaluate(SAMPLE, 4500))
    app.shot("05-lyrics")
    # Full screen brings its own transport.
    page.get_by_test_id("immersive").click()
    expect(page.get_by_test_id("sidebar")).to_have_count(0)
    page.get_by_test_id("lyrics-play").click()
    expect(page.get_by_test_id("lyrics-play")).to_have_attribute("aria-label", "Play")
    frozen = page.evaluate(SAMPLE, 400)
    assert frozen[-1]["fill"] == frozen[len(frozen) // 2]["fill"], "the highlight runs on while paused"
    page.get_by_test_id("lyrics-play").click()
    # Skipping shows the next song's words, by way of loading.
    before = page.get_by_test_id("lyrics-title").inner_text()
    view("lyrics").get_by_role("button", name="Next").click()
    expect(page.get_by_test_id("lyrics-title")).not_to_have_text(before)
    expect(page.get_by_test_id("lyric-scroller")).to_be_visible()
    page.keyboard.press("Escape")  # out of full screen
    expect(side).to_be_visible()
    page.keyboard.press("Escape")  # and back
    expect(view("search")).to_be_visible()

    # Build a playlist: create, fill from a song menu, reorder, rename, pin.
    page.get_by_role("button", name="Clear search").click()
    side.get_by_role("button", name="New playlist").click()
    dialog.get_by_label("Name").fill("Night Shift")
    dialog.get_by_role("button", name="Create").click()
    expect(page.get_by_role("heading", name="Night Shift")).to_be_visible()
    expect(page.get_by_text("This playlist is empty")).to_be_visible()
    app.shot("06-new-playlist")
    go("Liked Songs", "liked")
    added = []
    for i in (1, 3, 5):
        added.append(rows().nth(i).locator(".name").inner_text())
        rows().nth(i).click(button="right", position=TITLE)
        menu("Add to playlist").click()
        menu("Night Shift").click()
        expect(toast).to_have_text("Added to Night Shift")
    playlists = page.get_by_test_id("sidebar-playlists")
    playlists.get_by_role("button", name="Night Shift").click()
    names = rows().locator(".name")
    expect(names).to_have_text(added)
    rows().nth(0).click(position=TITLE)
    page.keyboard.press("Alt+ArrowDown")
    expect(names).to_have_text([added[1], added[0], added[2]])
    page.get_by_role("button", name="Playlist options").click()
    menu("Rename…").click()
    dialog.get_by_label("Name").fill("Dawn Shift")
    dialog.get_by_label("Name").press("Enter")
    expect(page.get_by_role("heading", name="Dawn Shift")).to_be_visible()
    playlists.get_by_role("button", name="Dawn Shift").click(button="right")
    menu("Pin to sidebar").click()
    expect(playlists.get_by_role("button", name="Dawn Shift")).to_contain_text("Pinned")
    rows().nth(2).click(button="right", position=TITLE)
    menu("Remove from this playlist").click()
    dialog.get_by_role("button", name="Remove").click()
    expect(names).to_have_text([added[1], added[0]])
    app.shot("07-playlist")

    # Play it, queue another song, and jump there from the queue.
    page.get_by_role("button", name="Play Dawn Shift", exact=True).click()
    expect(title).to_have_text(added[1])
    go("Liked Songs", "liked")
    queued = rows().nth(8).locator(".name").inner_text()
    rows().nth(8).hover()
    rows().nth(8).get_by_role("button", name="Add to queue").click()
    expect(toast).to_contain_text("to queue")
    queue = bar.get_by_role("button", name="Queue", exact=True)
    queue.click()
    upcoming = page.get_by_role("list", name="Next up").get_by_role("button")
    expect(upcoming.first.locator(".name")).to_have_text(queued)
    app.shot("08-queue")
    upcoming.first.click()
    expect(title).to_have_text(queued)

    # A long queue says it is only the next twenty, as Spotify reports it.
    go("Liked Songs", "liked")
    page.get_by_role("button", name="Play Liked Songs").click()
    expect(page.get_by_test_id("queue-summary")).to_contain_text("Next 20 songs")
    queue.click()

    # Shuffle and repeat cycle through their modes.
    for control, modes in (("shuffle", ["on", "smart", "off"]), ("repeat", ["context", "track", "off"])):
        for mode in modes:
            page.get_by_test_id(control).click()
            expect(page.get_by_test_id(control)).to_have_attribute("data-mode", mode)

    # Move playback to the speaker and back.
    bar.get_by_role("button", name="Devices").click()
    picker = page.get_by_test_id("device-picker")
    picker.get_by_role("button", name="Kitchen speaker").click()
    expect(picker).to_have_count(0)
    expect(bar).to_contain_text("Kitchen speaker")
    bar.get_by_role("button", name="Devices").click()
    picker.get_by_role("button", name="Anacrusis").click()
    expect(bar).not_to_contain_text("Kitchen speaker")

    # Albums and artists.
    go("Albums", "album")
    page.get_by_test_id("card").first.locator("button.open").click()
    expect(page.get_by_role("heading", name="Night Ferry")).to_be_visible()
    page.get_by_role("button", name="Play Night Ferry").click()
    expect(rows().first.get_by_test_id("playing-indicator")).to_be_attached()
    app.shot("09-album")
    go("Artists", "artist")
    page.get_by_test_id("card").first.locator("button.open").click()
    expect(page.get_by_role("heading", name="Paper Lanterns")).to_be_visible()
    app.shot("10-artist")

    # Delete the playlist; settings; sign out.
    playlists.get_by_role("button", name="Dawn Shift").click(button="right")
    menu("Delete…").click()
    dialog.get_by_role("button", name="Delete").click()
    expect(playlists.get_by_role("button", name="Dawn Shift")).to_have_count(0)
    go("Settings", "settings")
    switch = page.get_by_role("switch", name="Romanize lyrics")
    assert switch.evaluate("e => getComputedStyle(e).appearance") == "none", "a bare system checkbox"
    switch.click()
    expect(switch).to_be_checked()
    app.shot("11-settings")
    expect(page.get_by_test_id("action-error")).to_have_count(0)
    page.get_by_role("button", name="Sign out").click()
    expect(page.get_by_test_id("gate")).to_be_visible()

    # With nothing loaded there is nothing to skip to.
    page = app.open(view="home", scenario="empty")
    expect(page.get_by_test_id("player-bar").get_by_role("button", name="Next")).to_be_disabled()
    app.shot("12-nothing-playing")
