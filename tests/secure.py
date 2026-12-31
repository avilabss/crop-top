"""What browsers only allow over HTTPS: working offline, and reading HEIC with the system's decoder.

OUT=out/journey WEBDRIVER_URL=http://localhost:9515 uv run --with selenium --with pillow python tests/secure.py <address> out/pictures/photo.heic...

The pictures, OUT and WEBDRIVER_URL are those of journey.py; the logo.png of fixtures.py has to lie
beside the photos. The address is that of serve.mjs, in one browser at a time: over HTTPS with a
certificate the browser trusts, its own or a proxy's, or in Chrome over plain HTTP, since Chrome
can be asked to trust such an address. When the server goes away, a proxy answers with an error
page, as a host with a fault does; without one the connection fails, as without a network.
"""
import base64
import io
import os
import sys
import time
import urllib.request

from PIL import Image
from selenium import webdriver
from selenium.webdriver.support.ui import WebDriverWait

site = sys.argv[1].rstrip("/")
options = webdriver.ChromeOptions()
if site.startswith("http:"):
    options.add_argument(f"--unsafely-treat-insecure-origin-as-secure={site}")
driver = webdriver.Remote(os.environ["WEBDRIVER_URL"], options=options)
driver.set_script_timeout(60)
failed = 0
# How this browser opens a HEIC. Chrome uses our part and the system's HEVC decoder, which Linux doesn't
# have, nor Windows without Microsoft's extension: with that installed, expect it there too. Firefox has
# no HEVC for WebCodecs, and iOS 16 has neither way. Safari does it by itself, and so does every browser
# on iOS 17 and later.
agent = driver.execute_script("return navigator.userAgent")
ios = driver.capabilities.get("platformVersion", "") if "iPhone" in agent else ""  # some browsers there hide it in the agent
if "Chrome/" in agent and ("Android" in agent or "Macintosh" in agent):
    HEIC = "with our part"
elif "Chrome/" in agent or "Firefox/" in agent or ios.startswith("16"):
    HEIC = "not at all"
else:
    HEIC = "by itself"


def check(what, ok, detail=""):
    global failed
    failed += not ok
    print("ok  " if ok else "FAIL", what, detail, flush=True)


def answers():
    try:
        return urllib.request.urlopen(site, timeout=3).status == 200
    except OSError:
        return False


PICK = """
const [bytes, name, done] = arguments;
const make = URL.createObjectURL.bind(URL);
let saved;
URL.createObjectURL = (blob) => { saved = blob; return make(blob); };
const file = new File([Uint8Array.from(atob(bytes), (c) => c.charCodeAt(0))], name);
const input = document.querySelector('.workbench input[type=file]');
const files = new DataTransfer();
files.items.add(file);
input.files = files.files;
const began = performance.now();
input.dispatchEvent(new Event('change', { bubbles: true }));
const look = () => {
  const li = document.querySelector('.results li');
  if (!li) return setTimeout(look, 30);
  const ms = Math.round(performance.now() - began);
  if (!saved) return done([li.innerText, null, ms]);
  const reader = new FileReader();
  reader.onload = () => done([li.innerText, reader.result.split(',')[1], ms]);
  reader.readAsDataURL(saved);
};
look();
"""


def pick(path):
    data = base64.b64encode(open(path, "rb").read()).decode()
    text, saved, ms = driver.execute_async_script(PICK, data, os.path.basename(path))
    return text, saved and Image.open(io.BytesIO(base64.b64decode(saved))), ms


def controlled():
    """Waits until the service worker is ready and looks after this page. On iOS it sometimes doesn't take
    over the page that started it (3 of 18 runs), only the next one. All files are saved by then. Where
    it does, that takes a few milliseconds, so a second is plenty."""
    driver.execute_async_script("navigator.serviceWorker.ready.then(() => setTimeout(arguments[0], 1000));")
    if driver.execute_script("return navigator.serviceWorker.controller === null"):
        print("note the first page stays without the service worker")
        driver.get(driver.current_url)  # not refresh(), with which Firefox goes past the service worker
    WebDriverWait(driver, 30).until(lambda d: d.execute_script("return navigator.serviceWorker.controller !== null"))


def update(kind):
    """The state of the site's new version, after the time it would need to take over."""
    urllib.request.urlopen(f"{site}/test/update/{kind}").read()
    return driver.execute_async_script("""
        const done = arguments[0];
        navigator.serviceWorker.ready.then(async (all) => {
          await all.update();
          const fresh = all.installing ?? all.waiting;
          const look = () => (fresh?.state === 'installing' ? setTimeout(look, 50) : setTimeout(() => done(fresh?.state ?? 'none'), 500));
          look();
        });""")


def saved(part="heic"):
    """The names of the stores, and what the one for this part holds."""
    return driver.execute_async_script("""
        const [part, done] = arguments;
        (async () => {
          const names = await caches.keys(), store = 'crop-top-part-' + part;
          done([names, names.includes(store) ? (await (await caches.open(store)).keys()).map((r) => new URL(r.url).pathname) : []]);
        })();""", part)


def heic_through_an_update(heic):
    """The first HEIC is opened while a new version waits. Then the connection goes, and only after that
    does the new version take over, whose files all have other names."""
    driver.get(site + "/")
    controlled()
    state = update("renamed")
    check("the part for HEIC isn't saved at first", state == "installed" and saved()[1] == [], f"{state} {saved()}")
    text, image, ms = pick(heic)
    check(f"it opens a HEIC {HEIC}", (image is None) == (HEIC == "not at all"), text[:80])
    if HEIC != "with our part":
        time.sleep(3)  # long enough to save it by mistake
        check("nor in a browser that has no use for it", saved()[1] == [], text[:80])
        return
    # The deadlines here only keep a failure from hanging; each step takes well under a second.
    WebDriverWait(driver, 20).until(lambda d: len(saved()[1]) == 4, "it isn't saved for both versions")
    urllib.request.urlopen(site + "/test/away").read()
    driver.get("about:blank")  # closes the last page of the old version
    driver.get(site + "/")
    WebDriverWait(driver, 20).until(lambda d: sorted(saved()[0]) == ["crop-top-newer", "crop-top-part-heic"], "the new version doesn't take over")
    driver.get(site + "/")
    text, image, ms = pick(heic)
    left = saved()[1]
    check("a HEIC opens offline in the new version", not answers() and image is not None and len(left) == 2 and all("/newer-" in f for f in left), f"{text[:60]} {left}")
    WebDriverWait(None, 60).until(lambda _: answers())


def start_afresh():
    urllib.request.urlopen(site + "/test/update/undone").read()
    driver.get(site + "/about/")
    driver.execute_async_script("""
        const done = arguments[0];
        (async () => {
          for (const all of await navigator.serviceWorker.getRegistrations()) await all.unregister();
          for (const name of await caches.keys()) await caches.delete(name);
          done();
        })();""")
    driver.get("about:blank")


try:
    print("browser", driver.capabilities["browserName"], driver.capabilities["browserVersion"], ios)
    WebDriverWait(None, 60).until(lambda _: answers(), "the server is still away from the last browser's test")
    start_afresh()  # another test may have used this address in this browser
    driver.get(site + "/")
    check("the address counts as secure", driver.execute_script("return isSecureContext"))
    heic_through_an_update(sys.argv[2])
    start_afresh()
    for heic in sys.argv[2:]:
        driver.get(site + "/")
        text, image, ms = pick(heic)
        if image is None:
            print("note", os.path.basename(heic), "not opened:", text[:80])
        else:
            check(os.path.basename(heic), image.convert("RGB").getpixel((30, 30))[0] > 150, f"{image.size} in {ms} ms, corner {image.convert('RGB').getpixel((30, 30))}")
            image.save(os.path.join(os.environ.get("OUT", "."), os.path.basename(heic) + ".jpg"))

    driver.get(site + "/")
    controlled()
    driver.execute_async_script("""
        const done = arguments[0];
        (async () => {
          const store = await caches.open((await caches.keys()).find((name) => !name.startsWith('crop-top-part-')));
          const page = await store.match('/about/');
          const text = (await page.text()).replace('</title>', ' (saved)</title>');
          await store.put('/about/', new Response(text, { headers: page.headers }));
          done();
        })();""")
    driver.get(site + "/about/")
    check("a page comes from the saved copy while the server is there", driver.title.endswith("(saved)") and answers(), driver.title)

    logo = os.path.join(os.path.dirname(sys.argv[2]), "logo.png")
    driver.get(site + "/about/")
    driver.get(site + "/#format=avif")
    text, image, ms = pick(logo)
    WebDriverWait(driver, 20).until(lambda d: len(saved("avif")[1]) == 2, "what writes AVIF isn't saved once it was used")

    # A page that was opened before an update, and only used after it.
    driver.get(site + "/about/")
    driver.get(site + "/")
    state = update("gone")
    check("an update waits", state == "installed", state)
    # The server is shared, hence one browser at a time.
    urllib.request.urlopen(site + "/test/away").read()
    time.sleep(1)
    check("the server is gone", not answers())
    text, image, ms = pick(logo)
    check("a page from before the update still works", image is not None, text[:80])
    driver.get(site + "/about/")
    check("opens a page offline", driver.title.endswith("(saved)"), driver.title)
    driver.get(site + "/#width=320")
    text, image, ms = pick(logo)
    check("works offline, from a link with settings too", image is not None and image.size == (320, 240), text[:80])
    for name, used in (("avif", True), ("jxl", False)):
        driver.get(site + "/about/")
        driver.get(site + "/#format=" + name)
        text, image, ms = pick(logo)
        check(f"offline, {name} {'works, as it was used before' if used else 'was never used, and the page says what to do'}",
              image is not None if used else image is None and "Check your connection" in text, text[:80])
finally:
    driver.quit()
sys.exit(1 if failed else 0)
