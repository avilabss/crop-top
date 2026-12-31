"""Uses the site as people do and checks every file it saves, in a real browser.

uv run --with pillow --with pillow-heif --with pillow-jxl-plugin --with numpy python tests/fixtures.py out/pictures
node tests/serve.mjs 8123 out/pictures
OUT=out/journey WEBDRIVER_URL=http://localhost:9515 uv run --with selenium --with pillow --with pillow-jxl-plugin python tests/journey.py http://localhost:8123

WEBDRIVER_URL is a running chromedriver, or a Selenium server with Chrome; another browser needs
its own options in main(). Pictures of the page and some of the saved files go to the folder in OUT.
The checks expect the sizes, colours and place of the pictures that fixtures.py draws.
"""
import base64
import io
import os
import re
import sys
from pathlib import Path

import pillow_jxl  # noqa: F401, teaches Pillow the format
from PIL import Image
from selenium import webdriver
from selenium.webdriver.support.ui import WebDriverWait

site = sys.argv[1].rstrip("/")
out = Path(os.environ.get("OUT", "."))
out.mkdir(parents=True, exist_ok=True)

# The file goes in through the page's own input, as a picker would put it there, because WebDriver
# can't reach a phone's files. What the page saves is caught where it makes the download link.
CHOOSE = """
const [names, done] = arguments;
window.saved = [];
if (!window.catching) {
  window.catching = true;
  const make = URL.createObjectURL.bind(URL);
  URL.createObjectURL = (blob) => { window.saved.push(blob); return make(blob); };
}
(async () => {
  const files = new DataTransfer();
  for (const name of names) {
    const answer = await fetch('/test/' + name);
    files.items.add(new File([await answer.blob()], name, { type: answer.headers.get('content-type') }));
  }
  const input = document.querySelector('.workbench input[type=file]');
  input.files = files.files;
  window.began = performance.now();
  input.dispatchEvent(new Event('change', { bubbles: true }));
  done(true);
})().catch((e) => done(String(e)));
"""
STATE = """
const bench = document.querySelector('.workbench');
const items = [...bench.querySelectorAll('.results li')];
return {
  // Results that are out of date can't be touched.
  busy: bench.querySelector('.status').textContent !== '' || bench.querySelector('.results').inert,
  items: items.map((li) => ({
    text: li.innerText, name: li.querySelector('a')?.download ?? null,
    warn: [...li.querySelectorAll('.warn')].map((p) => p.innerText),
  })),
  ms: performance.now() - window.began,
};
"""
# Where the frame's corners are seen: the middle of each corner's grip.
CORNERS = """(() => {
  const [a, b] = ['-1', '1'].map((s) => document.querySelector(`.frame i[data-x="${s}"][data-y="${s}"]`).getBoundingClientRect());
  const [left, top, right, bottom] = [a.x + a.width / 2, a.y + a.height / 2, b.x + b.width / 2, b.y + b.height / 2];
  return { left, top, right, bottom, width: right - left, height: bottom - top };
})()"""
# Does one thing after another on the page and notes in every frame that's shown where the four sides, the picture
# and the grips on the edges are.
FOLLOW = """
const [deeds, pause, done] = arguments, seen = [], began = performance.now();
let next = 0, last = began;
const field = (name, value) => {
  const f = document.querySelector(`[name=${name}]`);
  f.value = value;
  f.dispatchEvent(new Event('input', { bubbles: true }));
};
const grip = (kind, x, y) => {
  const g = document.querySelector('.frame i[data-x="1"][data-y="1"]');
  g.setPointerCapture = () => {};
  g.dispatchEvent(new PointerEvent(kind, { pointerId: 7, clientX: x, clientY: y, bubbles: true }));
};
const look = (now) => {
  const time = now - last;
  last = now;
  const c = CORNERS, p = document.querySelector('.frame canvas').getBoundingClientRect();
  seen.push({ time, deed: next, sides: [c.left, c.top, c.right, c.bottom], picture: [p.left, p.top, p.right, p.bottom],
    ring: document.querySelector('.shape .ring')?.getBoundingClientRect().left,
    grips: [...document.querySelectorAll('.frame i[data-x="0"], .frame i[data-y="0"]')].map((g) => +getComputedStyle(g).opacity) });
  if (next < deeds.length && now - began >= next * pause) {
    const [what, value] = deeds[next++];
    if (what === 'shape') document.querySelector(`.shape [data-value="${value}"]`).click();
    else if (what === 'turn') document.querySelector('[name=turn]').click();
    else if (what === 'pull') { grip('pointerdown', 500, 500); grip('pointermove', 500 - value, 500 - value); }
    else if (what === 'hold') grip('pointerdown', 500, 500);
    else if (what === 'wait') {}
    else if (what === 'let go') grip('pointerup', 500, 500);
    else field(what, value);
  }
  // The last one needs less than half a second to arrive.
  if (now - began < deeds.length * pause + 700) requestAnimationFrame(look); else done(seen);
};
requestAnimationFrame(look);""".replace("CORNERS", CORNERS)
READ = """
const done = arguments[1];
const reader = new FileReader();
reader.onload = () => done(reader.result.split(',')[1]);
reader.onerror = () => done(null);
reader.readAsDataURL(window.saved[arguments[0]]);
"""


class Afresh(Exception):
    """The browser loaded the page anew on Back. Firefox does it when a page is left again soon,
    and any browser may when memory is short, so it isn't a fault."""


# What the pages opened with go_counting have asked their workers.
ASKED = "return [workers.open, workers.make]"
IS_ASKED = "[...workers.asked.values()].includes('{}')"


def zoom(end):
    return f"""window.saved.length = 0;
        const zoom = document.querySelector('[name=zoom]');
        zoom.value = zoom.{end};
        zoom.dispatchEvent(new Event('input', {{ bubbles: true }}));"""


def interrupted(left, job):
    # Safari stops reading a file when the page is left, before the page hears of it.
    return left["asked"] == [job] or left == {"asked": [], "links": []}


class Journey:
    def __init__(self, driver):
        self.driver = driver
        self.passed, self.failed = [], []

    def check(self, what, ok, detail=""):
        (self.passed if ok else self.failed).append(what)
        print(f"{'ok  ' if ok else 'FAIL'} {what} {detail}", flush=True)

    def go(self, path):
        self.driver.get(site + path)
        WebDriverWait(self.driver, 20).until(lambda d: d.execute_script("return document.readyState === 'complete'"))

    def choose(self, *names):
        answer = self.driver.execute_async_script(CHOOSE, list(names))
        assert answer is True, answer
        return self.wait(len(names))

    def wait(self, count=1):
        def ready(d):
            state = d.execute_script(STATE)
            return state if len(state["items"]) == count and not state["busy"] else None

        # Safari 27 doesn't compile code on pages without HTTPS, where the largest step takes minutes.
        return WebDriverWait(self.driver, 300, poll_frequency=0.1).until(ready)

    def fresh(self, **fields):
        """The page as someone finds it who comes for the first time, with these fields filled in."""
        self.go("/")
        for name, value in fields.items():
            self.set(name, value)

    def set(self, name, value):
        """Changes a field as a person would."""
        self.driver.execute_script(
            """(window.saved ??= []).length = 0;
            const field = document.querySelector(`[name="${arguments[0]}"]`);
            field.value = arguments[1];
            field.dispatchEvent(new Event('input', { bubbles: true }));
            field.dispatchEvent(new Event('change', { bubbles: true }));""", name, value)

    def still(self):
        """Waits until the frame has arrived: at the same place for a tenth of a second."""
        self.driver.execute_async_script("""const done = arguments[0]; let before, same = 0;
            const look = () => {
                const now = JSON.stringify(CORNERS);
                same = now === before ? same + 1 : 0;
                before = now;
                if (same > 5) done(); else requestAnimationFrame(look);
            };
            look();""".replace("CORNERS", CORNERS))

    def saved(self, index=-1):
        count = self.driver.execute_script("return window.saved.length")
        data = base64.b64decode(self.driver.execute_async_script(READ, index % count))
        image = Image.open(io.BytesIO(data))
        image.load()
        return data, image

    def shot(self, name):
        self.driver.save_screenshot(str(out / f"{name}.png"))

    def exact(self):
        """Everything someone may have been given, in one go."""
        for size, kb, dpi, fields in (
            ((200, 230), (20, 50), 200, dict(width=200, height=230, dpi=200, min=20, max=50)),
            ((630, 810), (0, 250), 300, dict(width=630, height=810, max=250)),
            ((1200, 1600), (250, 5000), 300, dict(width=1200, height=1600, min=250, max=5000)),
            ((413, 531), (0, 500), 300, dict(width=35, height=45, unit="mm", max=500)),
            ((354, 472), (40, 120), 300, dict(width=3, height=4, unit="cm", min=40, max=120)),
            ((400, 400), (0, 100), 200, dict(width=2, height=2, unit="in", dpi=200, max=100)),
        ):
            self.fresh(**fields)
            self.choose("photo.jpg")
            self.driver.execute_script(zoom("max"))
            state = self.wait()
            data, image = self.saved()
            text = state["items"][0]["text"]
            good = (
                image.format == "JPEG" and image.size == size
                and kb[0] * 1024 <= len(data) <= kb[1] * 1000
                and not image.getexif() and "progressive" not in image.info
                and image.info.get("dpi") == (dpi, dpi)
                and state["items"][0]["name"] == "photo.jpg" and f"{kb[1]} KB" in text.split("✓")[-1]
            )
            self.check(f"{fields}", good, f"{image.size} {len(data)} bytes, {state['ms']:.0f} ms, warnings {state['items'][0]['warn']}")
        self.fresh(width=2400, height=3200, fileUnit="mb", min=1.5, max=1.6)
        text = self.choose("photo.jpg")["items"][0]["text"]
        data, image = self.saved()
        self.check("megabytes", 1.5 * 1024 ** 2 <= len(data) <= 1_600_000 and "1.5–1.6 MB" in text, f"{image.size} {len(data)} bytes")
        self.shot("exact")

    def other_formats(self):
        """PNG and WebP within a file size too, or a word on why not."""
        self.fresh(width=300, height=300, max=40, format="png")
        item = self.choose("photo.jpg")["items"][0]
        data, image = self.saved()
        self.check("a PNG that's too large gets fewer colours and says so", image.mode == "P" and image.size == (300, 300) and len(data) <= 40_000 and "colours" in item["text"], f"{len(data)} bytes, {item['text']}")
        self.set("max", 5)
        item = self.wait()["items"][0]
        self.check("one that can't get small enough isn't offered", item["name"] is None and "save as JPEG" in item["text"], item["text"])
        self.set("min", 39)
        self.set("max", "")
        self.set("width", 20)
        self.set("height", 20)
        item = self.wait()["items"][0]
        data, image = self.saved()
        self.check("one that's too small gets filled up", image.size == (20, 20) and len(data) >= 39 * 1024 and "empty data" in item["text"], f"{len(data)} bytes, {item['text']}")
        self.fresh(max=100, format="png")
        self.choose("photo.jpg")
        data, image = self.saved()
        # Using less than half of what's allowed would waste quality.
        self.check("with only a file size, a PNG gets fewer pixels", image.format == "PNG" and 50_000 < len(data) <= 100_000, f"{image.size} {len(data)} bytes")
        self.set("min", 96)
        self.wait()
        data, image = self.saved()
        self.check("and as many as a minimum needs", 96 * 1024 <= len(data) <= 100_000, f"{image.size} {len(data)} bytes")
        self.fresh(max=1, format="bmp")
        self.choose("logo.png")
        data, image = self.saved()
        self.check("very little room keeps the picture's shape", len(data) <= 1000 and abs(image.width / image.height - 4 / 3) < 0.05, f"{image.size} {len(data)} bytes")
        self.fresh(width=600, height=800, min=20, max=40, format="webp")
        self.choose("photo.jpg")
        data, image = self.saved()
        self.check("WebP between two sizes", image.format == "WEBP" and image.size == (600, 800) and 20 * 1024 <= len(data) <= 40_000, f"{len(data)} bytes")
        (out / "within-40-kb.webp").write_bytes(data)
        self.fresh(max=60, format="webp")
        ms = self.choose("photo.jpg")["ms"]
        data, image = self.saved()
        self.check("with only a file size, WebP too", image.format == "WEBP" and 30_000 < len(data) <= 60_000, f"{image.size} {len(data)} bytes, {ms:.0f} ms")
        (out / "to-fit-60-kb.webp").write_bytes(data)

    def every_format(self):
        """Each as asked for, shown on the page, and opened by another program."""
        for kind, label, clear, sizes in (
            ("jpeg", "JPEG", False, True), ("png", "PNG", True, True), ("webp", "WEBP", True, True), ("avif", "AVIF", True, True),
            ("gif", "GIF", True, True), ("tiff", "TIFF", True, False), ("bmp", "BMP", False, False), ("ico", "ICO", True, False), ("jxl", "JXL", True, True),
        ):
            self.fresh(format=kind)
            ms = self.choose("logo.png")["ms"]
            data, image = self.saved(0)
            corner = image.convert("RGBA").getpixel((2, 2))
            shown = WebDriverWait(self.driver, 20).until(lambda d: d.execute_script("const i = document.querySelector('.look img'); return i.complete && [i.naturalWidth, i.naturalHeight]"))
            whole = (256, 192) if kind == "ico" else (640, 480)
            self.check(f"{label} from a logo", image.format == label and image.size == whole and (corner[3] == 0 if clear else min(corner) > 250)
                       and shown[1] and shown[0] / shown[1] == 4 / 3, f"{image.format} {image.size} {corner} shown {shown}, {len(data)} bytes, {ms:.0f} ms")
            self.fresh(format=kind, width=192, height=256, min=15, max=30 if sizes else 400)
            item = self.choose("photo.jpg")["items"][0]
            data, image = self.saved(0)
            red, green, _ = image.convert("RGB").getpixel((4, 4))
            self.check(f"{label} between two sizes", image.size == (192, 256) and 15 * 1024 <= len(data) <= (30_000 if sizes else 400_000) and red > 150 > green, f"{len(data)} bytes, corner {red},{green}, {item['text']}")
            (out / f"small.{kind}").write_bytes(data)
        self.shot("every-format")
        opened = "return document.querySelector('details [data-for=format]').parentElement.open"
        self.go("/about/")
        self.go("/#format=webp")
        closed = not self.driver.execute_script(opened)
        self.go("/about/")
        self.go("/#format=avif")
        self.check("a link to a format that's out of sight brings it in sight", closed and self.driver.execute_script(opened))
        self.fresh(format="ico", width=300)
        item = self.choose("logo.png")["items"][0]
        self.check("says how large an icon can be", item["name"] is None and "256" in item["text"], item["text"])

    def upright(self):
        """The corner is red when the photo is shown and saved the right way up."""
        self.fresh()
        state = self.choose("photo.jpg")
        _, image = self.saved()
        red, green, blue = image.convert("RGB").getpixel((60, 60))
        self.check("camera rotation", image.size == (3000, 4000) and red > 150 > green, f"{image.size} corner {red},{green},{blue}")
        text = state["items"][0]["text"]
        self.check("hidden place is shown", "28.6140, 77.2090" in text and "Camera One" in text and "2026-12-26" in text)

    def convert(self):
        self.fresh()
        for name in ("logo.png", "photo.webp", "photo.avif", "photo.tif", "photo.jxl", "photo.bmp", "photo.gif", "logo.ico", "drawing.svg", "wide.svg", "one-side.svg"):
            state = self.choose(name)
            ok = state["items"][0]["name"] is not None
            _, image = self.saved() if ok else (None, None)
            self.check(f"{name} to JPEG", ok and image.format == "JPEG", state["items"][0]["text"] if not ok else f"{state['ms']:.0f} ms")
            if name.startswith("logo") and ok:
                self.check("transparent becomes white", min(image.getpixel((1, 1))) > 250)
            elif ok:
                red, green, _ = image.getpixel((5, 5))
                self.check("with its colours", red > 150 > green, f"{red},{green}")
            if name in ("photo.tif", "photo.jxl"):
                self.check("and what it hides", "28.6140, 77.2090" in state["items"][0]["text"])
            if name == "wide.svg" and ok:
                self.check("a drawing with only a width keeps its shape", image.size == (4096, 4096), str(image.size))
            if name == "one-side.svg" and ok:
                red, green, _ = image.getpixel((10, image.height - 10))
                self.check("and one without a shape isn't cut off", image.height == 4096 and green > 90 > red, f"{image.size} {red},{green}")
            if name == "drawing.svg" and ok:
                self.check("a drawing is sharp at any size", image.size == (4096, 3072) and min(image.getpixel((4090, 5))) > 250, str(image.size))
        state = self.choose("photo.heic")
        print("note HEIC:", "opened" if state["items"][0]["name"] else state["items"][0]["text"])
        if state["items"][0]["name"]:
            _, image = self.saved()
            self.check("HEIC to JPEG", image.size == (1500, 2000) and image.convert("RGB").getpixel((30, 30))[0] > 150)

    def several(self):
        """Without a frame, cut evenly."""
        for most in (50, 15, 200):
            self.fresh(max=most)
            self.choose("photo.jpg", "signature.jpg")
            for i, name in enumerate(("photo", "signature")):
                data, image = self.saved(i)
                self.check(f"{name} under {most} KB", len(data) <= most * 1000, f"{image.size} {len(data)} bytes")
        self.shot("several")
        for fields, expected in (
            (dict(width=640), [(640, 853), (640, 480)]),
            (dict(shape="1x1"), [(3000, 3000), (480, 480)]),
            (dict(width=300, height=100), [(300, 100), (300, 100)]),
        ):
            self.fresh(**fields)
            self.choose("photo.jpg", "logo.png")
            sizes = [self.saved(i)[1].size for i in (0, 1)]
            self.check(f"several with {fields}", sizes == expected, str(sizes))

    def shapes(self):
        self.fresh()
        self.choose("photo.jpg")
        self.set("shape", "1x1")
        self.wait()
        self.check("crop to a square", self.saved()[1].size == (3000, 3000))
        self.set("shape", "")
        self.wait()
        self.driver.execute_script("window.saved.length = 0; document.querySelector('[name=turn]').click()")
        self.wait()
        _, image = self.saved()
        red, green, blue = image.convert("RGB").getpixel((image.width - 60, 60))
        self.check("a quarter turn keeps the whole picture", image.size == (4000, 3000) and red > 150 > green, f"{image.size} corner {red},{green},{blue}")
        # Placed first, then the limits typed in: the picture has to stay where it was put.
        self.driver.execute_script(zoom("max"))
        self.wait()
        self.set("max", 900)
        self.wait()
        self.check("a file size doesn't move the picture", self.saved()[1].size == (500, 375), str(self.saved()[1].size))
        self.shot("crop")
        # Zoomed in, a crop is a few hundred pixels, too few to be 9 × 16 exactly.
        self.fresh(width=1080, shape="9x16")
        self.choose("photo.jpg")
        self.driver.execute_script(zoom("max"))
        self.wait()
        self.check("the other side follows the shape", self.saved()[1].size == (1080, 1920), str(self.saved()[1].size))
        # The same without a shape, where the picture's own counts.
        self.fresh(width=640)
        self.choose("logo.png")
        self.set("zoom", 3)  # a crop of 213 × 160, which isn't quite 4 × 3
        self.wait()
        self.check("or the picture's own", self.saved()[1].size == (640, 480), str(self.saved()[1].size))

    def by_hand(self):
        """Crops with a hand on the frame, as a finger, a mouse or the keyboard does it."""
        # The photo is 3000 × 4000 with a red upper left corner. Where a pull starts and which number its
        # pointer has makes no difference.
        def pull(x, y, right, down, before_end=""):
            """The grip on that side, by these parts of the crop's own width and height."""
            self.still()
            self.driver.execute_script("""
                const [x, y, right, down] = arguments;
                window.saved.length = 0;
                const frame = document.querySelector('.frame'), grip = frame.querySelector(`[data-x="${x}"][data-y="${y}"]`);
                grip.setPointerCapture = () => {};  // refuses a pointer that only a script knows
                const { width, height } = CORNERS;
                const at = (kind, clientX, clientY) => grip.dispatchEvent(new PointerEvent(kind, { pointerId: 7, clientX, clientY, bubbles: true }));
                at('pointerdown', 500, 500);
                at('pointermove', 500 + width * right, 500 + height * down);
                BEFORE_END
                at('pointerup', 500, 500);""".replace("CORNERS", CORNERS).replace("BEFORE_END", before_end), x, y, right, down)

        def press(key, times):
            self.driver.execute_script("""window.saved.length = 0;
                for (let i = 0; i < arguments[1]; i++) document.querySelector('.frame').dispatchEvent(new KeyboardEvent('keydown', { key: arguments[0], shiftKey: true, bubbles: true }));""", key, times)
            self.wait()
            return self.saved()[1].size

        def near(size, wanted):
            # A pixel of the screen is several of the photo.
            return all(abs(a - b) <= b * 0.02 for a, b in zip(size, wanted))

        def place():
            return [int(n) for n in re.findall(r"(\d+)%", self.driver.execute_script("return document.querySelector('.frame').getAttribute('aria-valuetext')"))]

        def frame():
            self.still()
            return self.driver.execute_script(f"const f = {CORNERS}, s = document.querySelector('.stage').getBoundingClientRect();" """
                return { inside: f.left >= s.left && f.right <= s.right && f.top >= s.top && f.bottom <= s.bottom,
                  fills: Math.max(f.width / s.width, f.height / s.height) };""")

        self.fresh()
        self.choose("photo.jpg")
        pull(1, 1, -0.5, -0.25)
        self.wait()
        _, image = self.saved()
        red, green, _ = image.convert("RGB").getpixel((60, 60))
        self.check("a corner crops from its side only", near(image.size, (1500, 3000)) and red > 150 > green, f"{image.size} corner {red},{green}")
        # All but the 24 pixels on each side, which are the most of the lowest stage there is, 272 pixels.
        WebDriverWait(self.driver, 5).until(lambda _: frame()["fills"] > 0.8)
        self.check("and what's left fills the stage", frame()["inside"], str(frame()))
        pull(-1, 0, 0.5, 0.5)
        self.wait()
        narrow = self.saved()[1].size
        self.check("an edge moves one side", near(narrow, (750, 3000)), str(narrow))
        self.set("width", 300)
        self.wait()
        self.check("the other side follows the crop", near(self.saved()[1].size, (300, 1200)), str(self.saved()[1].size))
        self.set("width", "")
        self.wait()
        self.driver.execute_script("window.saved.length = 0; document.querySelector('[name=turn]').click()")
        self.wait()
        self.check("turning takes the crop along", self.saved()[1].size == narrow[::-1], str(self.saved()[1].size))
        pull(-1, -1, 3, 3)
        self.wait()
        w, h = self.saved()[1].size
        # An eighth of 4000 × 3000 is the smallest.
        self.check("it can't become nothing", w >= 500 and h >= 375, f"{w} × {h}")
        pull(1, 1, 30, 30)
        self.wait()
        self.check("nor larger than the picture", all(a <= b for a, b in zip(self.saved()[1].size, (4000, 3000))), str(self.saved()[1].size))

        self.driver.execute_script("window.saved.length = 0; document.querySelector('.shape [data-value=\"\"]').click()")
        self.wait()
        self.check("Freeform again gives the whole picture back", self.saved()[1].size == (4000, 3000), str(self.saved()[1].size))
        self.driver.execute_script("window.saved.length = 0; document.querySelector('.shape [data-value=\"1x1\"]').click()")
        self.wait()
        pressed = self.driver.execute_script("return [...document.querySelectorAll('.shape [aria-pressed=true]')].map((b) => b.dataset.value)")
        self.check("a shape's button", self.saved()[1].size == (3000, 3000) and pressed == ["1x1"], f"{self.saved()[1].size} {pressed}")
        pull(-1, 1, 0.5, -0.1)
        self.wait()
        w, h = self.saved()[1].size
        # Half of it, to within a pixel of the screen or two.
        self.check("a corner keeps the shape asked for", w == h and 1470 <= w < 3000, f"{w} × {h}")
        smaller = press("ArrowUp", 3)
        self.check("and so does the keyboard, both ways", smaller[0] == smaller[1] < w and press("ArrowRight", 2)[0] > smaller[0], f"{w} to {smaller}")
        self.driver.execute_script(zoom("max"))
        self.wait()
        pull(1, 1, -0.3, -0.3)
        self.wait()
        self.check("the smallest crop stays as it is", self.saved()[1].size == (375, 375), str(self.saved()[1].size))

        def catch(press, by):
            """Presses a button, catches the lower right corner about 80 ms later, when things are halfway there, and
            pulls it by so many pixels both ways. Says what was seen then, and the pull, in pixels of the photo."""
            self.still()
            return self.driver.execute_async_script("""const [press, by, done] = arguments; let frames = 0;
                window.saved.length = 0;
                document.querySelector(press).click();
                const grip = document.querySelector('.frame i[data-x="1"][data-y="1"]');
                grip.setPointerCapture = () => {};
                const at = (kind, to) => grip.dispatchEvent(new PointerEvent(kind, { pointerId: 7, clientX: 500 + to, clientY: 500 + to, bubbles: true }));
                const wait = () => {
                    if (++frames < 5) return requestAnimationFrame(wait);
                    const c = CORNERS, p = document.querySelector('.frame canvas').getBoundingClientRect(), scale = 3000 / p.width;
                    at('pointerdown', 0);
                    at('pointermove', 0);  // as from a finger that only presses harder
                    if (by) at('pointermove', by);
                    at('pointerup', by);
                    done({ width: c.width * scale, height: c.height * scale, by: by * scale, x: (c.left - p.left) / p.width * 100, y: (c.top - p.top) / p.height * 100 });
                };
                requestAnimationFrame(wait);""".replace("CORNERS", CORNERS), press, by)

        for begin, to in (("9x16", ""), ("", "9x16")):
            name = to or "Freeform"
            self.fresh(shape=begin)
            self.choose("photo.jpg")
            seen = catch(f'.shape [data-value="{to}"]', -30)
            self.wait()
            size = self.saved()[1].size
            # The largest of the shape inside of what was seen, less the pull.
            width = min(seen["width"], seen["height"] * 9 / 16) + seen["by"] if to else seen["width"] + seen["by"]
            wanted = (width, width * 16 / 9) if to else (width, seen["height"] + seen["by"])
            x, y = place()
            self.check(f"a frame caught on its way to {name} crops what was seen", near(size, wanted) and abs(x - seen["x"]) <= 1 and abs(y - seen["y"]) <= 1,
                       f"{size} at {x}%, {y}%, wanted {[round(v) for v in wanted]} at {seen['x']:.1f}%, {seen['y']:.1f}%")
            self.fresh(shape=begin)
            self.choose("photo.jpg")
            catch(f'.shape [data-value="{to}"]', 0)
            self.wait()
            size = self.saved()[1].size
            self.check(f"and one that's only touched goes on to {name}", size == ((2250, 4000) if to else (3000, 4000)), str(size))
        # A picture that turns, far zoomed in and at its edge, is the hardest to catch.
        self.fresh()
        self.choose("photo.jpg")
        self.driver.execute_script(zoom("max"))
        self.wait()
        # 2000 pixels of the screen, more than half the picture is wide now.
        self.driver.execute_script("for (let i = 0; i < 200; i++) document.querySelector('.frame').dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowLeft', bubbles: true }));")
        self.wait()
        catch("[name=turn]", 30)
        self.wait()
        w, h = self.saved()[1].size
        # An eighth of 4000 × 3000 before, and 30 pixels of the screen more, which are fewer than 100 of the photo. The
        # limits only tell it from a crop that went wrong: nothing, or a large part of the picture.
        self.check("a turning picture can be caught too", 500 < w < 1000 and 375 < h < 1000, f"{w} × {h}")

        # A small picture far zoomed in, dragged by one pixel of the screen at a time.
        self.fresh()
        self.choose("logo.png")
        self.driver.execute_script(zoom("max"))
        self.wait()
        x, y = place()
        self.driver.execute_script("""const frame = document.querySelector('.frame');
            frame.setPointerCapture = () => {};
            const at = (kind, x) => frame.dispatchEvent(new PointerEvent(kind, { pointerId: 7, clientX: x, clientY: 300, bubbles: true }));
            at('pointerdown', 100);
            for (let x = 101; x <= 250; x++) at('pointermove', x);
            at('pointerup', 250);""")
        after = place()
        self.check("a slow hand moves a small picture too", after[0] <= x - 2 and after[1] == y, f"{x}% to {after}")
        self.fresh()
        self.choose("photo.jpg")
        self.driver.execute_script("""window.saved.length = 0;
            const { left, top } = CORNERS;
            document.querySelector('.stage').dispatchEvent(new WheelEvent('wheel', { deltaY: -300, clientX: left, clientY: top, bubbles: true, cancelable: true }));""".replace("CORNERS", CORNERS))
        self.wait()
        _, image = self.saved()
        self.check("the wheel zooms where the mouse is", image.width < 2000 and place() == [0, 0], f"{image.size} {place()}")

        self.fresh()
        self.choose("photo.jpg")
        w, h = press("ArrowLeft", 5)
        self.check("the keyboard crops too", 1000 < w < 3000 and h == 4000, f"{w} × {h}")
        said = self.driver.execute_script("return document.querySelector('.frame').ariaValueText ?? document.querySelector('.frame').getAttribute('aria-valuetext')")
        self.check("and a screen reader hears the size", f"{w} × {h}" in said, said)
        self.shot("by-hand")
        # The picture turns while a finger is still on the corner and goes on moving. Half of each side
        # was cropped before, 1500 × 2000, which the turn lays on its side.
        self.choose("photo.jpg")
        pull(1, 1, -0.5, -0.5, "document.querySelector('[name=turn]').click(); at('pointermove', 100, 100);")
        self.wait()
        self.check("a turn ends what the hand was doing", near(self.saved()[1].size, (2000, 1500)), str(self.saved()[1].size))
        self.choose("photo.jpg", "logo.png")
        self.check("a crop by hand stays with its picture", [self.saved(i)[1].size for i in (0, 1)] == [(3000, 4000), (640, 480)])

    def movement(self):
        """The frame's four sides glide to every new place, and the picture with them, also when the next change
        comes before they've arrived."""
        if self.driver.execute_script("return matchMedia('(prefers-reduced-motion: reduce)').matches"):
            print("note this device asks for less movement")
            return

        def follow(what, deeds, pause):
            self.still()
            first = self.driver.execute_script("return document.querySelector('[name=shape]').value")
            seen = self.driver.execute_async_script(FOLLOW, deeds, pause)
            # A virtual machine that's busy shows hardly any frames now and then, which tells nothing about the page.
            # The second time counts however it goes.
            if len(seen) < (len(deeds) * pause + 700) / 16.7 / 2:
                print(f"note {what}: once more, only {len(seen)} frames")
                for name in ("width", "height"):
                    self.set(name, "")
                self.driver.execute_script("document.querySelector(`.shape [data-value='${arguments[0]}']`).click()", first)
                self.still()
                seen = self.driver.execute_async_script(FOLLOW, deeds, pause)
            worst, uncovered, blinks, places, pulled, ringed = 0, 0, 0, 1, 0, 0
            held = False
            rings = [now["ring"] for now in seen if now.get("ring") is not None]
            for before, now in zip(seen, seen[1:]):
                steps = [abs(a - b) for a, b in zip(before["sides"], now["sides"])]
                done = deeds[before["deed"]][0] if now["deed"] > before["deed"] else None
                held = done in ("hold", "pull", "wait") or held and done is None
                if held:
                    # Where the finger puts them, at once, and nowhere else.
                    # A picture that's turning goes on under it, for the 0.3 s that three or four actions take here.
                    turned = pause < 300 and any(deed[0] == "turn" for deed in deeds[max(0, now["deed"] - 4):now["deed"]])
                    if done != "pull" and not turned:
                        pulled = max(pulled, max(steps))
                elif max(steps) > 1:
                    worst = max(worst, max(steps))
                    places += 1
                # These run by the clock, so a frame that takes longer rightly shows more of it.
                if now["time"] < 40:
                    blinks = max([blinks] + [abs(a - b) for a, b in zip(before["grips"], now["grips"])])
                    if None not in (before.get("ring"), now.get("ring")):
                        ringed = max(ringed, abs(before["ring"] - now["ring"]))
            for now in seen if "shapes" in what else []:  # a picture that turns leaves the corners free for a moment
                (left, top, right, bottom), p = now["sides"], now["picture"]
                uncovered = max(uncovered, p[0] - left, p[1] - top, right - p[2], bottom - p[3])
            # The spring's fastest is 17 / e of the way per second, which makes 21 % in two frames of 60 a second. The
            # way is at most half the stage, from the middle, and a change on the way can add a second one.
            wide, high = self.driver.execute_script("const s = document.querySelector('.stage'); return [s.clientWidth, s.clientHeight]")
            most = 0.21 * max(wide, high) / 2 * (2 if pause < 300 else 1) + 2
            self.check(f"{what}: nothing jumps", worst < most and places > 5, f"at most {worst:.0f} px in a frame, of {most:.0f}, {places} steps in {len(seen)} frames")
            # The sides are drawn on whole pixels of the screen, so rounding can move one by one.
            self.check(f"{what}: nothing moves under a hand that rests", pulled < 1.5, f"{pulled:.1f} px")
            # A jump would be the whole way at once. Its curve does half of it in the first 40 ms, the longest frame
            # counted here. With only one or two shapes pressed, a slow frame can hide its way.
            self.check(f"{what}: the ring slides", (sum(deed[0] == "shape" for deed in deeds) < 3 or len(set(rings)) > 5) and ringed <= (max(rings) - min(rings)) * 0.75, f"at most {ringed:.0f} px in a frame, {len(set(rings))} places")
            # They fade for 200 ms, of which 40 make up a third at most.
            self.check(f"{what}: no grip blinks", blinks < 0.5, f"{blinks:.2f}")
            if "shapes" in what:
                self.check(f"{what}: the picture fills the frame all the way", uncovered < 3, f"{uncovered:.1f} px")

        shapes = [("shape", "1x1"), ("shape", "16x9"), ("shape", "9x16"), ("shape", "")]
        others = [("width", 300), ("height", 900), ("height", ""), ("turn", ""), ("shape", "4x5"), ("turn", ""), ("shape", ""), ("pull", 60), ("let go", "")]
        self.fresh()
        self.driver.execute_script("document.querySelector('.shape [data-value=\"3x2\"]').click()")
        follow("the empty page", shapes, 700)
        self.fresh()
        self.choose("photo.jpg")
        follow("shapes", shapes, 700)
        follow("shapes in a hurry", shapes * 2, 110)
        follow("a corner caught on its way", [("shape", "16x9"), ("hold", ""), ("wait", ""), ("wait", ""), ("let go", "")], 60)
        follow("sizes, turns and a hand", others, 700)
        self.wait()
        follow("all of it in a hurry", others + shapes, 110)
        # To several pictures, whose list takes the stage's place, and back before anything has arrived.
        self.fresh()
        self.choose("photo.jpg")
        out = self.driver.execute_async_script("""const done = arguments[0], input = document.querySelector('input[type=file]');
            fetch('/test/logo.png').then((r) => r.arrayBuffer()).then((bytes) => {
                const choose = (count) => {
                    const all = new DataTransfer();
                    for (let i = 0; i < count; i++) all.items.add(new File([bytes], `logo${i}.png`, { type: 'image/png' }));
                    input.files = all.files;
                    input.dispatchEvent(new Event('change', { bubbles: true }));
                };
                // The shape is on its way for about 18 frames. Then a second and more to see where the frame goes.
                let frames = 0, out = 0;
                const look = () => {
                    if (++frames === 4) choose(2);
                    if (frames === 6) choose(1);
                    const s = document.querySelector('.stage').getBoundingClientRect(), c = CORNERS;
                    if (frames > 6 && s.width) out = Math.max(out, s.left - c.left, s.top - c.top, c.right - s.right, c.bottom - s.bottom);
                    if (frames < 90) requestAnimationFrame(look); else done(out);
                };
                document.querySelector('.shape [data-value="9x16"]').click();
                requestAnimationFrame(look);
            });""".replace("CORNERS", CORNERS))
        self.wait()
        self.check("the frame stays on the stage from one picture to several and back", out <= 0, f"{out:.0f} px outside")
        self.shot("movement")

    def changes(self):
        """Nothing of an older photo or an older setting may be left to save."""
        self.fresh(max=50)
        self.choose("photo.jpg")
        shown = self.driver.execute_script("return [...document.querySelectorAll('[name=width], [name=height]')].map((f) => +f.placeholder)")
        self.check("the empty fields say what a file size made of it", tuple(shown) == self.saved()[1].size, str(shown))
        self.driver.execute_script("document.querySelector('.look').click()")
        opened = self.driver.execute_script("return document.querySelector('dialog').open")
        self.choose("logo.png")
        self.check("the large view closes with its picture", opened and not self.driver.execute_script("return document.querySelector('dialog').open"))
        self.fresh()
        def is_logo(image, size):
            w, h = image.size
            rgba = image.convert("RGBA")
            return image.format == "PNG" and image.size == size and rgba.getpixel((2, 2))[3] == 0 and rgba.getpixel((w // 2, h // 2)) == (11, 107, 87, 255)

        # Both chosen in the same moment, with a setting changed in between. The photo takes many
        # times longer to open than the logo, so without care it would arrive last and win.
        self.choose("logo.png")
        self.driver.execute_async_script("""
            const done = arguments[0];
            Promise.all(['photo.jpg', 'logo.png'].map((name) => fetch('/test/' + name).then((r) => r.blob()).then((b) => new File([b], name)))).then((files) => {
              const input = document.querySelector('.workbench input[type=file]');
              window.saved.length = 0;
              for (const file of files) {
                const one = new DataTransfer();
                one.items.add(file);
                input.files = one.files;
                input.dispatchEvent(new Event('change', { bubbles: true }));
                const format = document.querySelector('[name=format]');
                format.value = 'png';
                format.dispatchEvent(new Event('input', { bubbles: true }));
              }
              done();
            });""")
        self.wait()
        _, image = self.saved()
        self.check("the second photo wins", is_logo(image, (640, 480)), f"{image.format} {image.size}")
        self.go_counting()
        self.driver.execute_async_script("""
            const done = arguments[0];
            Promise.all(['drawing.svg', 'logo.png'].map((name) => fetch('/test/' + name).then((r) => r.blob()).then((b) => new File([b], name)))).then((files) => {
              const input = document.querySelector('.workbench input[type=file]');
              for (const file of files) {
                const one = new DataTransfer();
                one.items.add(file);
                input.files = one.files;
                input.dispatchEvent(new Event('change', { bubbles: true }));
              }
              setTimeout(done, 3000);  // the drawing would be done long before
            });""")
        self.wait()
        asked = self.driver.execute_script(ASKED)
        self.check("a drawing that's no longer wanted isn't kept", asked[0] == 1, str(asked))
        self.fresh(format="png")
        self.choose("logo.png")
        old = self.driver.execute_script("""
            const field = document.querySelector('[name=shape]');
            field.value = '1x1';
            field.dispatchEvent(new Event('input', { bubbles: true }));
            return document.querySelector('.results').inert;""")
        self.wait()
        now = self.driver.execute_script("return document.querySelector('.results').inert")
        self.check("an old result can't be saved", old and not now)
        _, image = self.saved()
        self.check("and it's still the second photo", is_logo(image, (480, 480)), f"{image.format} {image.size}")
        self.set("width", 100)
        self.set("height", 50)
        self.wait()
        self.check("width and height go before the shape", self.saved()[1].size == (100, 50) and self.driver.execute_script("return document.querySelector('[name=shape]').disabled"))
        self.set("dpi", "")
        self.wait()
        self.set("unit", "mm")
        self.check("millimetres need a resolution", self.driver.execute_script("return !document.querySelector('form').checkValidity()"))

        self.set("width", 0)
        self.check("nothing can be 0 wide", self.driver.execute_script("return !document.querySelector('[name=width]').validity.valid"))

        self.fresh(min=49, max=50)
        self.check("limits no file can meet are refused", self.driver.execute_script("return !document.querySelector('form').checkValidity()"))

    def away(self, when="true", first=""):
        """Does `first`, leaves as soon as `when` holds and comes back. Says which results were
        there at that moment and what the worker was doing. Raises Afresh if the browser didn't keep the page."""
        address = self.driver.current_url
        # Put together here and not in the page, whose policy forbids turning text into code.
        self.driver.execute_script("""window.left = undefined;
            const since = performance.now();
            const ready = (passed) => WHEN;
            { FIRST }
            addEventListener('pagehide', () => {
              window.left = {
                links: [...document.querySelectorAll('.results .save')].map((a) => a.href),
                asked: window.workers ? [...workers.asked.values()] : [],  // and not answered yet
              };
            }, { once: true });
            // Not at once: Safari's WebDriver reports an error when a script leaves its own page.
            setTimeout(function leave() {
              if (ready(performance.now() - since)) location.href = '/about/';
              else setTimeout(leave, 1);
            });""".replace("WHEN", when).replace("FIRST", first))
        WebDriverWait(self.driver, 30).until(lambda d: d.current_url.endswith("/about/"))
        # Not with the Back button, on which Safari skips pages that nobody has touched.
        self.driver.execute_script("setTimeout(() => history.back())")
        WebDriverWait(self.driver, 30).until(lambda d: d.current_url == address)
        left = self.driver.execute_script("return window.left")
        if not left:
            raise Afresh
        return left

    def back(self):
        """Leaving ends the worker and what it holds. Coming back goes on from what's on the page."""
        for part in (self.back_finished, self.back_gone, self.back_opening, self.back_encoding, self.back_unopened, self.back_cleared, self.back_rest):
            try:
                part()
            except Afresh:
                print(f"note {part.__name__}: not tested further, the browser started the page afresh")

    def go_counting(self, **fields):
        """Opens a page and notes what it asks of its workers."""
        self.fresh(**fields)
        self.driver.execute_script("""window.workers = { started: 0, ended: 0, open: 0, make: 0, asked: new Map() };
            window.Worker = class extends Worker {
              constructor(...all) {
                super(...all);
                workers.started++;
                workers.asked.clear();
                this.addEventListener('message', ({ data }) => workers.asked.delete(data.id));
              }
              terminate() { super.terminate(); workers.ended++; }
              postMessage(message) {
                workers[message.do]++;
                if (message.do !== 'close') workers.asked.set(message.id, message.do);
                if (message.do !== 'open' || !window.spoil) return super.postMessage(message);
                window.spoil--;
                // Late enough that the second change comes while the photo is still opening.
                setTimeout(() => super.postMessage({ ...message, file: new File(['x'], 'x.jpg') }), 1500);
              }
            };""")

    def links(self):
        return self.driver.execute_script("return [...document.querySelectorAll('.results .save')].map((a) => a.href)")

    def back_finished(self):
        workers = "return [workers.started, workers.ended]"
        self.go_counting(width=200, height=230, min=20, max=50)
        self.choose("photo.jpg")
        left = self.away()
        self.check("finished results stay", len(left["links"]) == 1 and self.links() == left["links"] and self.driver.execute_script(workers) == [1, 1])
        self.driver.execute_script(zoom("max"))
        self.wait()
        _, image = self.saved()
        self.check("a change after coming back, with one new worker", image.size == (200, 230) and self.driver.execute_script(workers) == [2, 1])

    def back_gone(self):
        self.go_counting(width=200, height=230, min=20, max=50)
        self.choose("photo.jpg")
        self.away()
        self.driver.execute_script("window.spoil = 1; workers.open = workers.make = 0")
        # The page waits 200 ms for more changes before it starts.
        self.driver.execute_script(f"{{ {zoom('min')} }} setTimeout(() => {{ {zoom('max')} }}, 400)")
        item = self.wait()["items"][0]
        asked = self.driver.execute_script(ASKED)
        self.check("a photo that's gone is opened once and named", asked == [1, 0] and item["name"] is None and "can't open photo.jpg" in item["text"], f"{asked} {item['text']}")
        self.driver.execute_script(zoom("min"))
        self.check("and the next change tries again", self.wait()["items"][0]["name"] == "photo.jpg")

    def back_opening(self):
        self.go_counting(width=630, height=810, max=250)
        self.choose("photo.jpg")
        whole, _ = self.saved()
        self.driver.execute_async_script("""const done = arguments[0];
            fetch('/test/photo.jpg').then((r) => r.blob()).then((b) => {
              window.again = new DataTransfer();
              again.items.add(new File([b], 'photo.jpg'));
              done();
            });""")
        left = self.away(IS_ASKED.format("open"), """window.saved.length = 0;
            const input = document.querySelector('input[type=file]');
            input.files = again.files;
            input.dispatchEvent(new Event('change', { bubbles: true }));""")
        self.wait()
        self.check("goes on when left while opening", interrupted(left, "open") and self.saved()[0] == whole, f"{left['asked']}")

    def back_encoding(self):
        self.go_counting(width=630, height=810, max=250)
        self.choose("photo.jpg")
        whole, _ = self.saved()
        left = self.away(IS_ASKED.format("make"), zoom("max"))
        self.wait()
        data, image = self.saved()
        self.check("goes on when left while encoding", interrupted(left, "make") and image.size == (630, 810) and data != whole, f"{left['asked']}")

        # Left again while the photo is being opened for a change made after coming back. The zoom
        # is as far in as before, so the crop has to be the same.
        self.away()
        left = self.away(IS_ASKED.format("open"), zoom("max"))
        self.wait()
        self.check("goes on when left while opening again", interrupted(left, "open") and self.saved()[0] == data, f"{left['asked']}")

    def back_unopened(self):
        self.go_counting()
        self.driver.execute_script("window.spoil = 1")
        first = self.choose("logo.png", "tiny.png")["items"][0]["text"]
        left = self.away()
        names = [item["name"] for item in self.wait(2)["items"]]
        self.check("a file that couldn't be opened is tried again, in its place", "can't open logo.png" in first
                   and len(left["links"]) == 1 and self.links()[1:] == left["links"] and names == ["logo.jpg", "tiny.jpg"], f"{first} {names}")

    def back_cleared(self):
        """An invalid number clears the results, and with them what was still to do."""
        self.go_counting(max=50)
        assert self.driver.execute_async_script(CHOOSE, ["photo.jpg", "logo.png"]) is True
        WebDriverWait(self.driver, 30, poll_frequency=0.02).until(lambda d: d.execute_script("return workers.asked.size"))
        self.set("min", "49")
        unfinished = self.driver.execute_script("return document.querySelectorAll('.results li').length") < 2
        self.wait(0)
        before = self.driver.execute_script(ASKED)
        self.away()
        # Coming back asks the worker at once if it does at all.
        after = self.driver.execute_script(ASKED)
        self.check("nothing goes on with invalid limits", unfinished and after == before and self.wait(0)["items"] == [], f"{before} {after}")

    def back_rest(self):
        self.go_counting()
        names = ["logo.png", "photo.jpg", "photo.webp"]
        assert self.driver.execute_async_script(CHOOSE, names) is True
        done = self.away("document.querySelector('.results .save')")["links"]
        texts = [i["text"].split("\n")[0] for i in self.wait(len(names))["items"]]
        after = self.links()
        self.check("the rest of several files follows", 0 < len(done) < len(names) == len(after) and after[:len(done)] == done, f"{len(done)} done when left; {texts}")

    def settings_link(self):
        """A link brings the settings along, whoever made it and however good it is. Copying and
        reloading take well under a second; the deadlines only keep a failure from hanging."""
        names = ["unit", "dpi", "width", "height", "max", "min", "shape", "format", "fileUnit"]
        fields = "return arguments[0].map((name) => document.querySelector(`[name=${name}]`).value)"
        start = ["px", "300", "", "", "", "", "", "jpeg", "kb"]

        def there():
            return self.driver.execute_script(fields, names)

        def partly():
            return bool(self.driver.execute_script("return document.querySelector('.partly').textContent"))

        def copy(allowed):
            """The link, from the button or from the address bar, and what the page says."""
            self.driver.execute_script("""
                window.copied = undefined;
                Object.defineProperty(navigator, 'clipboard', { configurable: true, value: { writeText: async (text) => {
                  if (!arguments[0]) throw new DOMException('no', 'NotAllowedError');
                  window.copied = text;
                } } });
                document.querySelector('[name=link]').click();""", allowed)
            said = WebDriverWait(self.driver, 5).until(lambda d: d.execute_script("return document.querySelector('.link span').textContent"))
            return self.driver.execute_script("return window.copied ?? location.href"), said

        self.fresh(unit="mm", dpi=200, width=35, height=45, max=250, min=20, format="png")
        filled = there()
        link, _ = copy(True)
        self.check("the link names the settings", link == site + "/#unit=mm&dpi=200&width=35&height=45&maxkb=250&minkb=20&format=png", link)
        # The answer about copying comes after the settings have changed.
        said = self.driver.execute_async_script("""
            const done = arguments[0];
            Object.defineProperty(navigator, 'clipboard', { configurable: true, value: { writeText: () => new Promise((_, no) => setTimeout(no, 300)) } });
            document.querySelector('[name=link]').click();
            const field = document.querySelector('[name=width]');
            field.dispatchEvent(new Event('input', { bubbles: true }));
            setTimeout(() => done(document.querySelector('.link span').textContent + location.hash), 600);""")
        self.check("a late answer for older settings changes nothing", said == "", said)
        address = self.driver.current_url
        in_bar, said = copy(False)
        self.check("without the clipboard it's in the address bar", "#" not in address and in_bar == link and "address bar" in said, said)
        # The clipboard itself, which wants a real click.
        self.fresh(width=200)
        self.driver.find_element("name", "link").click()
        said = WebDriverWait(self.driver, 5).until(lambda d: d.execute_script("return document.querySelector('.link span').textContent"))
        print("note the clipboard:", said)

        self.go("/about/")
        self.go(link.removeprefix(site))
        self.check("opening it fills everything in", there() == filled and not partly(), str(there()))
        self.choose("photo.jpg")
        # 35 × 45 mm at 200 dpi.
        self.check("and the result follows it", self.saved()[1].size == (276, 354) and self.saved()[1].format == "PNG", str(self.saved()[1].size))
        self.driver.execute_script("window.saved.length = 0; location.hash = 'width=300&shape=3x4'")
        self.wait()
        self.check("a second one in the same tab replaces it all", there() == ["px", "300", "300", "", "", "", "3x4", "jpeg", "kb"] and self.saved()[1].size == (300, 400), f"{there()} {self.saved()[1].size}")
        for hash, whole in (("unit=px", True), ("widht=200", False)):
            self.driver.execute_script("location.hash = 'width=300'")
            WebDriverWait(self.driver, 5).until(lambda _: there()[2] == "300")
            self.driver.execute_script("location.hash = arguments[0]", hash)
            WebDriverWait(self.driver, 5).until(lambda _: there()[2] == "")
            self.check(f"#{hash} leaves nothing of the one before", there() == start and partly() != whole, str(there()))
        self.fresh()
        self.check("a link without settings names the unit", copy(True)[0] == site + "/#unit=px")
        self.set("dpi", "")
        self.choose("logo.png")
        self.check("an emptied resolution means the same here and in a link", self.saved()[1].info["dpi"] == (300, 300) and copy(True)[0] == site + "/#unit=px")
        self.go("/#width=300&shape=3x4")
        self.set("width", 500)
        self.driver.execute_script("window.before = true")
        self.driver.refresh()  # on an iPhone this returns while the old page is still there
        WebDriverWait(self.driver, 20).until(lambda d: d.execute_script("return !window.before && document.readyState === 'complete'"))
        self.check("reloading brings back the link's own", there()[2] == "300", str(there()))

        for hash, wanted, whole in (
            ("width=200&height=230&minkb=20&maxkb=50", dict(width="200", height="230", min="20", max="50"), True),
            ("UNIT=MM&Width=35.5&maxKB=50", dict(unit="mm", width="35.5", max="50"), True),
            ("height=230&width=abc&format=heic&maxkb=50", dict(height="230", max="50"), False),
            ("width=0&height=-5&maxkb=99999999&dpi=300.5", {}, False),
            ("width=2.5&height=30000&shape=35x45", dict(shape="35x45"), False),
            # 50 cm at 2400 dpi are more pixels than the page makes.
            ("unit=cm&dpi=2400&width=50&height=5", dict(unit="cm", dpi="2400", height="5"), False),
            ("format=webp&width=200", dict(format="webp", width="200"), True),
            ("format=JXL", dict(format="jxl"), True),
            ("width=&height=230&dpi=", dict(height="230"), False),
            ("background=white", {}, False),
            # At 300 dpi, 66.67 inches would be 20,001 pixels.
            ("unit=in&width=66.67&height=66.66", dict(unit="in", height="66.66"), False),
            ("unit=mm&dpi=&width=35", dict(unit="mm", width="35"), False),
            ("minkb=49&maxkb=50", dict(max="50"), False),
            ("shape=35x46&unit=yd&format=", {}, False),
            ("width=200&background=white", dict(width="200"), False),
            # Broken encoding, no name, and the same name twice, of which the first counts.
            ("width=200&%E0%A4%A&&=&width=300", dict(width="200"), False),
            ("minmb=0.5&maxmb=1.5", dict(min="0.5", max="1.5", fileUnit="mb"), True),
            # Only one unit fits on the page, and KB was there first.
            ("maxkb=500&maxmb=1.5", dict(max="500"), False),
            ("maxmb=51&minkb=", {}, False),
            ("how", {}, True),
        ):
            self.go("/about/")
            self.go("/#" + hash)
            expected = [wanted.get(name, value) for name, value in zip(names, start)]
            self.check(f"#{hash}", there() == expected and partly() != whole, f"{there()} {partly()}")
            if hash.startswith("width=0"):
                self.shot("partly")

    def problems(self):
        self.fresh()
        state = self.choose("broken.jpg", "tiny.png")
        texts = state["items"]
        self.check("a broken file is named, the next one still works", "broken.jpg" in texts[0]["text"] and texts[1]["name"] == "tiny.jpg")
        self.fresh()
        self.choose("broken.jpg")
        above, top, bottom, high = self.driver.execute_script("""const at = document.querySelector('.results .warn').getBoundingClientRect();
            return [document.querySelector('.stage').getBoundingClientRect().bottom, at.top, at.bottom, innerHeight];""")
        self.check("why a picture can't be opened is in sight", top >= 0 and bottom <= high, f"{top:.0f} to {bottom:.0f} of {high}")
        # The space between any two parts of the page is 16 px, and nothing with a word in it fits into 32.
        self.check("right below where it would be", 0 <= top - above < 32, f"{top - above:.0f} px")
        self.fresh(width=200, height=230)
        state = self.choose("tiny.png")
        self.check("says when a picture is too small", len(state["items"][0]["warn"]) == 1)


def main():
    driver = webdriver.Remote(os.environ["WEBDRIVER_URL"], options=webdriver.ChromeOptions())
    driver.set_page_load_timeout(60)
    driver.set_script_timeout(60)
    journey = Journey(driver)
    try:
        print("browser", driver.capabilities.get("browserName"), driver.capabilities.get("browserVersion"))
        for part in (journey.exact, journey.other_formats, journey.every_format, journey.upright, journey.convert, journey.several, journey.shapes, journey.by_hand, journey.movement, journey.changes, journey.back, journey.settings_link, journey.problems):
            try:
                part()
            except Exception as error:  # the other parts still tell something
                journey.check(part.__name__, False, repr(error)[:400])
                journey.shot(f"failed-{part.__name__}")
    finally:
        driver.quit()
    print(f"{len(journey.passed)} passed, {len(journey.failed)} failed")
    sys.exit(1 if journey.failed else 0)


main()
