"""Takes backgrounds away as people do, and looks at what is saved.

OUT=out/background WEBDRIVER_URL=http://localhost:9515 uv run --with selenium --with pillow python tests/background.py https://<address> [fine|quick] [a picture under /test/] [offline]

With "offline" the server goes away for a while, so only one device at a time can be tested then.
OUT, WEBDRIVER_URL and the address are those of journey.py. The address needs HTTPS: without it browsers allow one thread.
"""
import base64
import io
import os
import sys
import time
from pathlib import Path

from PIL import Image
from selenium import webdriver

site = sys.argv[1].rstrip("/")
quality = sys.argv[2] if len(sys.argv) > 2 else "fine"
# In front of its plain wall, both models find the drawn person.
picture = sys.argv[3] if len(sys.argv) > 3 else "photo.jpg"
out = Path(os.environ.get("OUT", "."))
out.mkdir(parents=True, exist_ok=True)
driver = webdriver.Remote(os.environ["WEBDRIVER_URL"], options=webdriver.ChromeOptions())
driver.set_script_timeout(60)
failed = 0

READY = """
const [names, done] = arguments;
window.saved = [];
const make = URL.createObjectURL.bind(URL);
URL.createObjectURL = (blob) => { window.saved.push(blob); return make(blob); };
(async () => {
  const files = new DataTransfer();
  for (const name of names) files.items.add(new File([await (await fetch('/test/' + name)).blob()], name));
  const input = document.querySelector('.workbench input[type=file]');
  input.files = files.files;
  input.dispatchEvent(new Event('change', { bubbles: true }));
  done(true);
})().catch((e) => done(String(e)));
"""
STATE = """
const bench = document.querySelector('.workbench');
return {
  busy: bench.querySelector('.status').textContent !== '' || bench.querySelector('.results').inert,
  loading: bench.querySelector('.loading').hidden ? '' : bench.querySelector('.loading p').textContent,
  names: [...bench.querySelectorAll('.save')].map((a) => a.download),
  warn: [...bench.querySelectorAll('.results .warn')].map((p) => p.textContent),
  format: bench.querySelector('[name=format]').value, instead: bench.querySelector('.instead').textContent,
};
"""


def check(what, ok, detail=""):
    global failed
    failed += not ok
    print("ok  " if ok else "FAIL", what, detail, flush=True)
    if not ok:
        driver.save_screenshot(str(out / f"failed-{failed}.png"))


def state():
    return driver.execute_script(STATE)


def done(patience=240):  # seconds: a slow download, then up to 90 for the model and 90 for the picture
    """Waits until the page has finished, and collects what it said meanwhile."""
    said, began = [], time.time()
    time.sleep(0.4)  # longer than the page waits for a change to pause
    while (now := state())["busy"] and time.time() - began < patience:
        if now["loading"] and now["loading"] not in said:
            said.append(now["loading"])
        time.sleep(0.05)
    return now | {"said": said, "seconds": round(time.time() - began, 1)}


def click(selector):
    driver.execute_script("window.saved && (window.saved.length = 0); document.querySelector(arguments[0]).click()", selector)


def last():
    data = driver.execute_async_script("""const [done] = arguments; const reader = new FileReader();
        reader.onload = () => done(reader.result.split(',')[1]); reader.readAsDataURL(window.saved.at(-1));""")
    data = base64.b64decode(data)
    image = Image.open(io.BytesIO(data))
    image.load()
    return data, image


def at(image, x, y):
    return image.convert("RGBA").getpixel((int(x * image.width), int(y * image.height)))


# Where the crop is on the screen: its first line lies along the top, the third along the left.
CROP = """const frame = document.querySelector('.frame'), [top, , side] = [...frame.querySelectorAll('.line')].map((line) => line.getBoundingClientRect());
        const at = { left: top.left, width: top.width, top: side.top, height: side.height };"""


def draw(points):
    """One finger on the stage, by shares of the crop's sides."""
    driver.execute_script("window.saved.length = 0;" + CROP + """
        arguments[0].forEach(([x, y], i, all) => {
          const about = { pointerId: 5, bubbles: true, clientX: at.left + x * at.width, clientY: at.top + y * at.height };
          // Only a real finger can be captured.
          frame.setPointerCapture = () => {};
          if (!i) frame.dispatchEvent(new PointerEvent('pointerdown', about));
          frame.dispatchEvent(new PointerEvent('pointermove', about));
          if (i === all.length - 1) frame.dispatchEvent(new PointerEvent('pointerup', about));
        });""", points)


def loaded():
    return driver.execute_script("return performance.getEntriesByType('resource').map((r) => r.name.split('/').pop())")


def main():
    agent = driver.capabilities
    print("browser", driver.capabilities.get("browserName"), driver.capabilities.get("browserVersion"))
    driver.get(site)
    # Some browsers keep what an earlier test had saved.
    driver.execute_async_script("""const [done] = arguments;
        (async () => {
          for (const name of await caches.keys()) await caches.delete(name);
          for (const one of await navigator.serviceWorker.getRegistrations()) await one.unregister();
        })().then(done, done);""")
    driver.get(f"{site}/?afresh")
    assert driver.execute_async_script(READY, [picture]) is True
    done()
    check("without asking for it, nothing of it is loaded", not [n for n in loaded() if n.startswith(("cutting", "cut-out", "ort-", "fine", "quick"))])

    click("[data-value=transparent]")
    now = done()
    check("transparent as JPEG becomes PNG, and the page says so", now["format"] == "png" and "PNG" in now["instead"], now["instead"])
    if agent.get("platformVersion", "").startswith("16."):  # iOS
        offered = driver.execute_script("return !document.querySelector('.cutting').hidden")
        check("it says at once that this device can't, and offers and downloads no model", "can't take a background away" in str(now["warn"]) and not offered and not [n for n in loaded() if n.startswith(("cut-out", "ort-", "fine", "quick"))], [now["seconds"], now["warn"]])
        return
    check("it asks what to download first", now["warn"] and not now["names"], now["warn"])

    time.sleep(1)  # it glides there
    covered = driver.execute_script("""return [...document.querySelectorAll('[data-quality]')].filter((button) => {
        const { left, top, width, height } = button.getBoundingClientRect();
        return !button.contains(document.elementFromPoint(left + width / 2, top + height / 2)); }).length""")
    check("what there is to choose can be seen", covered == 0, covered)
    driver.save_screenshot(str(out / "choose.png"))
    click(f"[data-quality={quality}]")
    now = done()
    print("     ", now["seconds"], "s for the first one;", now["said"][:3], "…", now["said"][-3:])
    if now["warn"]:
        check("this device can do it", False, now["warn"])
        return
    driver.execute_script("scrollTo(0, 0)")
    data, image = last()
    (out / f"cut-{quality}.png").write_bytes(data)
    driver.save_screenshot(str(out / f"page-{quality}.png"))
    plain = picture == "photo.jpg"
    if plain:
        check("the wall is gone and the person stays", at(image, .95, .3)[3] < 10 and at(image, .5, .4)[3] > 245, [at(image, .95, .3), at(image, .5, .4)])

    click("[data-value=ffffff]")
    now = done()
    check("white behind it", at(last()[1], .97, .3)[:3] == (255, 255, 255) if plain else True, f"in {now['seconds']} s")
    click('.chips [data-value=jpeg]')
    done()
    check("a JPEG can be white", last()[1].format == "JPEG")
    click("[data-value=transparent]")
    done()
    click('.chips [data-value=jpeg]')
    now = done()
    check("back to JPEG makes it white, and the page says so", now["instead"] != "" and at(last()[1], .97, .3)[:3] == (255, 255, 255) if plain else True, now["instead"])

    if plain:
        # Upper right is wall, and the middle is the face.
        for turned in (False, True):
            if turned:
                click("[name=turn]")
                done()
            # In the turned picture, a quarter clockwise, the right edge has become the lower one.
            wall, middle = ((.9, .3), (.5, .4)) if not turned else ((.7, .9), (.6, .5))
            click("[data-tool=keep]")
            draw([[wall[0], wall[1]], [wall[0] + .01, wall[1] + .01]])
            done()
            back = at(last()[1], *wall)
            click("[data-tool=away]")
            draw([[middle[0], middle[1]], [middle[0] + .01, middle[1]]])
            done()
            away = at(last()[1], *middle)
            check(f"a hand brings the wall back and takes the face away{', turned' if turned else ''}",
                  180 < back[0] < 245 and away[:3] == (255, 255, 255), [back, away])
            driver.save_screenshot(str(out / f"drawn-{turned}.png"))
            for _ in range(2):
                click("[name=undo]")
            done()
            if turned:
                # A tap on the face while the picture is still on its way through the next turn: after 80 ms it has begun
                # and isn't there yet, see the angle that's printed.
                angle = driver.execute_async_script("""const [done] = arguments; window.saved.length = 0;
                    document.querySelector('[name=turn]').click();
                    setTimeout(() => {
                      const canvas = document.querySelector('.frame canvas'), stage = document.querySelector('.stage').getBoundingClientRect();
                      const seen = new DOMMatrix(getComputedStyle(canvas).transform), { width, height } = canvas;
                      const { x, y } = seen.transformPoint({ x: 0, y: -.1 * height });
                      const about = { pointerId: 5, bubbles: true, clientX: stage.left + width / 2 + x, clientY: stage.top + height / 2 + y };
                      const frame = document.querySelector('.frame');
                      frame.setPointerCapture = () => {};
                      for (const kind of ['pointerdown', 'pointerup']) frame.dispatchEvent(new PointerEvent(kind, about));
                      done(Math.atan2(seen.b, seen.a) * 180 / Math.PI);
                    }, 80);""")
                done()
                # Upside down now, so what was at 0.4 from the top is at 0.6.
                check("a tap during a turn lands where it was seen", at(last()[1], .5, .6)[:3] == (255, 255, 255), round(angle))
                click("[name=undo]")
                for _ in range(3):  # and on to where it was before
                    click("[name=turn]")
                done()
            check("undone", at(last()[1], *wall)[:3] == (255, 255, 255) and at(last()[1], *middle)[0] < 200)

    click("[data-tool=keep]")
    moved = driver.execute_script(CROP + """
        const finger = (pointerId, kind, x, y) => frame.dispatchEvent(new PointerEvent(kind, { pointerId, bubbles: true, clientX: at.left + x * at.width, clientY: at.top + y * at.height }));
        frame.setPointerCapture = () => {};
        finger(5, 'pointerdown', .4, .4); finger(5, 'pointermove', .41, .4); finger(6, 'pointerdown', .6, .6);
        finger(5, 'pointermove', .2, .2); finger(6, 'pointermove', .8, .8);
        finger(5, 'pointerup', .2, .2); finger(6, 'pointermove', .9, .8); finger(6, 'pointerup', .9, .8);
        return [document.querySelector('[name=undo]').disabled, document.querySelector('[name=zoom]').value];""")
    check("two fingers zoom while the brush is on, and leave no mark", moved[0] and float(moved[1]) > 1.5, moved)
    driver.execute_script("""const zoom = document.querySelector('[name=zoom]'); zoom.value = 1; zoom.dispatchEvent(new Event('input', { bubbles: true }));""")
    done()

    click('[data-for=background] [data-value=""]')
    now = done()
    check("the background is back", at(last()[1], .97, .3)[0] < 245 if plain else True, f"in {now['seconds']} s")

    # Safari keeps what an ended engine had reserved for some seconds, and may run out of room.
    # Last comes the one that this test was asked for.
    for name in (["quick", "fine"] if quality == "fine" else ["fine", "quick"]) * 4:
        click(f"[data-quality={name}]")
        click("[data-value=ffffff]")
        time.sleep(1)
    now = done()
    check("back and forth between the two, it still finishes", len(now["names"]) == 1 and not now["warn"], [now["seconds"], now["warn"]])

    # Left while it's still at work, and once it's finished: the picture is opened again, and the hand's work is still there.
    driver.get(f"{site}/?back#background=ffffff")
    assert driver.execute_async_script(READY, [picture]) is True
    time.sleep(1)
    driver.get(f"{site}/about/")
    driver.back()
    if driver.execute_script("return document.querySelector('.workbench').dataset.state") == "one":
        now = done()
        shown = driver.execute_script("return document.querySelector('.frame').classList.contains('cut')")
        check("left at work and come back, it finishes, and the stage shows it", len(now["names"]) == 1 and not now["warn"] and shown, [now["warn"], shown])
        if plain:
            click("[data-tool=away]")
            draw([[.5, .4], [.51, .4]])
            done()
        driver.get(f"{site}/about/")
        driver.back()
        if driver.execute_script("return document.querySelector('.workbench').dataset.state") == "one":
            driver.execute_script("""window.saved.length = 0; const width = document.querySelector('[name=width]');
                width.value = 300; width.dispatchEvent(new Event('input', { bubbles: true }));""")
            now = done()
            places = [at(last()[1], .5, .4)[:3], at(last()[1], .97, .3)[:3]]
            check("left when finished and come back, what was drawn is still there", min(places[0] + places[1]) > 245 or not plain, [places, now["warn"]])

    # From one that was drawn on to several, whose stage has nothing to draw on.
    if driver.execute_script("return document.querySelector('.workbench').dataset.state") == "one":
        click("[data-tool=away]")
        draw([[.5, .4], [.51, .4]])
        assert driver.execute_async_script(READY, [picture, "signature.jpg"]) is True
        now = done()
        left = driver.execute_script("return [document.querySelector('.touch').hidden, document.querySelector('[name=undo]').disabled]")
        check("several after one that was drawn on", len(now["names"]) == 2 and not now["warn"] and left == [True, True], [now["warn"], left])

    driver.get(f"{site}/?link#background=transparent")
    check("a link with transparent alone means PNG", state()["format"] == "png")
    driver.get(f"{site}/?wrong#background=blue&format=webp")
    said = driver.execute_script("return [document.querySelector('.partly').textContent, document.querySelector('[name=background]').value]")
    check("a colour in words is refused, and the page says so", said[0] != "" and said[1] == "", said)

    # Several at once, and what a link with a colour does on a device that has the model already.
    driver.get(f"{site}/?again#background=3366ff&width=300&height=400")
    assert driver.execute_async_script(READY, [picture, "signature.jpg"]) is True
    now = done()
    check("a link with a colour works for several", len(now["names"]) == 2 and not now["warn"], [now["names"], now["seconds"], now["warn"]])
    if now["names"] and plain:
        blue = driver.execute_script("return window.saved.length")
        check("both were saved", blue >= 2, blue)

    # Everything it needs was saved while it was used.
    driver.execute_async_script("navigator.serviceWorker.ready.then(arguments[0])")
    needed = 7  # files: the engine's two, the script that runs it, the page's part, the two of ours, and the model
    for _ in range(60):
        have = driver.execute_async_script("""const [quality, done] = arguments; (async () => { let all = 0;
            for (const part of ['cut', `cut-${quality}`]) all += (await (await caches.open(`crop-top-part-${part}`)).keys()).length;
            done(all); })();""", quality)
        if have == needed:
            break
        time.sleep(1)
    check("all its files are saved", have == needed, have)
    if "offline" not in sys.argv:
        return
    driver.execute_async_script("fetch('/test/away').then(() => arguments[0](true), () => arguments[0](true))")
    time.sleep(1)
    driver.get(f"{site}/?offline#background=ffffff")
    drawn = driver.execute_async_script("""const [done] = arguments; (async () => {
          if ((await fetch('/test/tiny.png').catch(() => ({}))).ok) return done('the site is still there');
          const canvas = new OffscreenCanvas(600, 800), context = canvas.getContext('2d');
          context.fillStyle = '#d8d4c8'; context.fillRect(0, 0, 600, 800);
          context.fillStyle = '#8a2030'; context.beginPath(); context.arc(300, 400, 180, 0, 7); context.fill();
          const files = new DataTransfer(); files.items.add(new File([await canvas.convertToBlob()], 'ball.png', { type: 'image/png' }));
          const input = document.querySelector('.workbench input[type=file]');
          input.files = files.files; input.dispatchEvent(new Event('change', { bubbles: true })); done('');
        })().catch((e) => done(String(e)));""")
    now = done()
    check("without a connection it still works", drawn == "" and now["names"] == ["ball.jpg"], [drawn, now["warn"]])


try:
    main()
finally:
    if failed and hasattr(driver, "get_log"):
        print(*[entry["message"][:300] for entry in driver.get_log("browser")], sep="\n")
    driver.quit()
sys.exit(1 if failed else 0)
