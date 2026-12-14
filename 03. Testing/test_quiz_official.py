"""Browser test of the official round of the quiz (Playwright, optional).

    python -m pytest -q "03. Testing/test_quiz_official.py"

The test opens play/index.html from the file system, so it needs neither a server
nor a build. It is skipped when Playwright or its Chromium build is missing; the
CI installs no browser and therefore skips it.

Checked in an official round: the choice can be changed until «Weiter» (by click
and by key), nothing is revealed, the marking shows no colour transition, and only
the last choice counts for the result.
"""
import os

import pytest

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
URL = "file:///" + os.path.join(ROOT, "play", "index.html").replace("\\", "/")

sync_playwright = pytest.importorskip("playwright.sync_api").sync_playwright

CARDS = 50
GOLD_TINT = "rgba(201, 162, 39, 0.14)"     # .opt.chosen / .oi.chosen in play/game.css
GOLD_LINE = "rgb(201, 162, 39)"

JS_CARD = "() => parseInt(document.querySelector('#front .num').firstChild.textContent, 10)"
JS_LEVEL = "() => document.querySelector('#front .tag .lv').textContent.trim()"
JS_CORRECT = "(id) => parseInt(window.DECK[id - 1].split('|')[7], 10)"
JS_OPTIONS = """() => [...document.querySelectorAll('#front [data-i]')].map(el => {
  const cs = getComputedStyle(el);
  return {
    i: parseInt(el.getAttribute('data-i'), 10),
    chosen: el.classList.contains('chosen'),
    pressed: el.getAttribute('aria-pressed'),
    revealed: el.classList.contains('right') || el.classList.contains('wrong'),
    disabled: el.disabled,
    background: cs.backgroundColor,
    border: cs.borderTopColor
  };
})"""
JS_SAMPLER = """() => {
  window.__samples = [];
  const tick = () => {
    window.__samples.push([...document.querySelectorAll('#front [data-i]')].map(el => {
      const cs = getComputedStyle(el);
      return [el.getAttribute('data-i'), cs.backgroundColor, cs.borderTopColor,
              cs.transitionDuration];
    }));
    window.__raf = requestAnimationFrame(tick);
  };
  window.__raf = requestAnimationFrame(tick);
}"""
JS_STOP = "() => { cancelAnimationFrame(window.__raf); return window.__samples; }"


def greenish(colour):
    """A tone between navy and gold: the green channel leads both others."""
    numbers = [int(x) for x in colour.replace("rgba(", "").replace("rgb(", "")
               .replace(")", "").split(",")[:3]]
    r, g, b = numbers
    return g > r + 8 and g > b + 8


def pick(page, how, index):
    """Choose an option and record every frame of the marking."""
    page.evaluate(JS_SAMPLER)
    page.wait_for_timeout(50)
    if how == "click":
        page.click('#front [data-i="%d"]' % index)
    else:
        page.keyboard.press(str(index + 1))
    page.wait_for_timeout(200)
    frames = page.evaluate(JS_STOP)
    page.mouse.move(2, 2)                 # no hover on an option while the state is read
    page.wait_for_timeout(80)
    return {"how": how, "index": index, "frames": frames, "options": page.evaluate(JS_OPTIONS)}


@pytest.fixture(scope="module")
def page():
    with sync_playwright() as p:
        try:
            browser = p.chromium.launch()
        except Exception as exc:  # no browser build installed
            pytest.skip("Playwright has no Chromium: %s" % exc)
        # no reduced motion: the test has to see the transitions, not hide them
        context = browser.new_context(viewport={"width": 420, "height": 900})
        page = context.new_page()
        page.goto(URL)
        page.wait_for_selector("#btnStart", state="visible", timeout=30000)
        yield page
        context.close()
        browser.close()


@pytest.fixture(scope="module")
def round(page):
    """Play one official round: answer, change the choice, go on."""
    page.click("#counts .count.official")
    page.click("#btnStart")
    page.wait_for_selector("#front [data-i]", timeout=15000)
    cards = []
    for number in range(1, CARDS + 1):
        # a picture question keeps its options disabled until the four images are there
        page.wait_for_function(
            "() => [...document.querySelectorAll('#front [data-i]')].every(b => !b.disabled)",
            timeout=20000)
        card_id = page.evaluate(JS_CARD)
        correct = page.evaluate(JS_CORRECT, card_id)
        wrong = (correct + 1) % 4
        entry = {"card": card_id, "level": page.evaluate(JS_LEVEL),
                 "correct": correct, "base": page.evaluate(JS_OPTIONS), "steps": []}
        entry["steps"].append(pick(page, "click", correct))
        if number % 3 == 1:        # change to a wrong answer and keep it
            entry["steps"].append(pick(page, "click", wrong))
            entry["final"] = wrong
        elif number % 3 == 2:      # change to a wrong answer and back, with the keyboard
            entry["steps"].append(pick(page, "key", wrong))
            entry["steps"].append(pick(page, "key", correct))
            entry["final"] = correct
        else:
            entry["final"] = correct
        entry["next_visible"] = page.evaluate("() => !document.getElementById('btnNext').hidden")
        entry["badge"] = page.evaluate("() => document.querySelectorAll('#card .badge').length")
        entry["back_text"] = page.evaluate("() => document.getElementById('back').innerText.trim()")
        entry["live"] = page.evaluate("() => document.getElementById('live').textContent")
        cards.append(entry)
        page.click("#btnNext")
        if number == CARDS:
            page.wait_for_selector("#screen-result:not([hidden])", timeout=15000)
        else:
            page.wait_for_function(
                "() => document.querySelector('#counter').textContent.trim() === '%d / %d'"
                % (number + 1, CARDS), timeout=15000)
    result = {
        "pct": page.evaluate("() => document.querySelector('#pctLine').textContent"),
        "note": page.evaluate("() => document.querySelector('#verdictNote').textContent"),
        "verdict": page.evaluate("() => document.querySelector('#verdictLabel').textContent"),
    }
    return {"cards": cards, "result": result}


def test_round_has_fifty_different_cards(round):
    ids = [entry["card"] for entry in round["cards"]]
    assert len(ids) == CARDS
    assert len(set(ids)) == CARDS


def test_official_mix(round):
    levels = {}
    for entry in round["cards"]:
        levels[entry["level"]] = levels.get(entry["level"], 0) + 1
    assert levels == {"BUND": 35, "KANTON": 10, "GEMEINDE": 5}


def test_choice_can_be_changed_until_weiter(round):
    for entry in round["cards"]:
        for step in entry["steps"]:
            chosen = [o["i"] for o in step["options"] if o["chosen"]]
            pressed = [o["i"] for o in step["options"] if o["pressed"] == "true"]
            assert chosen == [step["index"]], (entry["card"], step["how"], chosen)
            assert pressed == [step["index"]], (entry["card"], step["how"], pressed)
            assert not any(o["disabled"] for o in step["options"]), entry["card"]
        assert entry["next_visible"], entry["card"]
        assert "«Weiter»" in entry["live"], entry["live"]


def test_nothing_is_revealed(round):
    for entry in round["cards"]:
        for step in entry["steps"]:
            assert not any(o["revealed"] for o in step["options"]), entry["card"]
        assert entry["badge"] == 0, entry["card"]
        assert entry["back_text"] == "", entry["card"]


def test_marking_has_no_colour_transition(round):
    """No option animates, no frame is greenish, the marking is gold at once."""
    for entry in round["cards"]:
        base = {o["i"]: (o["background"], o["border"]) for o in entry["base"]}
        for step in entry["steps"]:
            assert step["frames"], (entry["card"], step["how"])
            for frame in step["frames"]:
                for index, background, border, duration in frame:
                    assert duration == "0s", (entry["card"], step["how"], index, duration)
                    assert not greenish(background), (entry["card"], index, background)
                    assert not greenish(border), (entry["card"], index, border)
            marked = [int(index) for index, background, border, _ in step["frames"][-1]
                      if (background, border) == (GOLD_TINT, GOLD_LINE)]
            assert marked == [step["index"]], (entry["card"], step["how"], marked)
            for option in step["options"]:
                want = (GOLD_TINT, GOLD_LINE) if option["i"] == step["index"] else base[option["i"]]
                assert (option["background"], option["border"]) == want, \
                    (entry["card"], step["how"], option)


def test_only_the_last_choice_counts(round):
    right = sum(1 for entry in round["cards"] if entry["final"] == entry["correct"])
    assert right == 33, right
    assert "%d %%" % (right * 100 // CARDS) in round["result"]["pct"], round["result"]
    assert "%d von %d Fragen richtig" % (right, CARDS) in round["result"]["note"], round["result"]
    assert round["result"]["verdict"] == "Bestanden", round["result"]
