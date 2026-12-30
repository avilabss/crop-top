import type { Sizes } from './background';
import type { Cutting } from './cutting';
import { type FormatName, format } from './formats';
import { Frame } from './frame';
import { fillFrom, linkFor } from './link';
import { count, lift, settle, slide } from './motion';
import type { Answer, Crop, Opened, Order, Problem, Request, Used } from './protocol';

export interface Setup {
  words: Record<string, string>;
  /** What has to be downloaded to take a background away. */
  sizes: Sizes;
}

type Unsent<T> = T extends unknown ? Omit<T, 'id'> : never;

/** A photo the worker holds, and what it said about it. */
type Source = Opened & { id: number };

let worker: Worker | undefined;
const waiting = new Map<number, (answer: Answer) => void>();
let requests = 0;

/** The worker and the core load when someone goes to pick a file, not with the page. */
function wake(): Worker {
  if (!worker) {
    worker = new Worker(new URL('./worker.ts', import.meta.url), { type: 'module' });
    worker.onmessage = ({ data }: MessageEvent<Answer | Used>) => {
      if ('used' in data) return keep(data);
      waiting.get(data.id)?.(data);
      waiting.delete(data.id);
    };
    // It didn't load: no connection, or the site has changed since this page was opened. The next
    // attempt starts a new one.
    worker.onerror = () => {
      worker = undefined;
      for (const [id, answer] of waiting) answer({ id, problem: 'load' });
      waiting.clear();
    };
  }
  return worker;
}

/** For use without a connection: has a part saved that isn't saved for everyone, by this version of the
 *  site and by one that waits to take over, whose files may have other names. */
function keep(part: Used) {
  navigator.serviceWorker?.ready.then((all) => {
    for (const version of [all.active, all.waiting, all.installing]) version?.postMessage(part);
  });
}

function ask(request: Unsent<Request>, id = ++requests): Promise<Answer> {
  return new Promise((resolve) => {
    waiting.set(id, resolve);
    wake().postMessage({ ...request, id }, 'drawn' in request && request.drawn ? [request.drawn] : []);
  });
}

/** `wanted` says whether the file is still the one to open, once it's drawn. */
async function openFile(file: File, id: number, wanted: () => boolean): Promise<Answer> {
  let drawn: ImageBitmap | undefined;
  if (file.type === 'image/svg+xml' || /\.svg$/i.test(file.name)) {
    try {
      const { drawSvg } = await import('./svg');
      drawn = await drawSvg(file);
    } catch (error) {
      console.error(error);
      return { id, problem: 'unreadable' };
    }
    if (!wanted()) {
      // The worker was already told to close it, and would keep it for good.
      drawn.close();
      return { id, problem: 'unreadable' };
    }
  }
  return ask({ do: 'open', file, drawn }, id);
}

// Browsers keep the pages behind the Back button alive. With a photo in each, an iPhone 8 runs out of
// memory after about ten pages, so the worker ends with the visit; `start` picks up again on a return.
addEventListener('pagehide', () => {
  worker?.terminate();
  worker = undefined;
  waiting.clear();
});

/** Gives back the memory of a photo opened by the request with this id, also when that isn't done yet. */
const close = (source: number) => worker?.postMessage({ id: ++requests, do: 'close', source } satisfies Request);

const fill = (words: string, values: Record<string, string | number>) =>
  words.replace(/\{(\w+)\}/g, (_, name) => String(values[name]));

/** In thousands of bytes, the stricter reading of KB and the one phones show. */
const size = (bytes: number) => (bytes < 1e6 ? `${(bytes / 1000).toFixed(1)} KB` : `${(bytes / 1e6).toFixed(2)} MB`);

/** The most to enlarge a picture to. The oldest phone tested, an iPhone 8, opens 48 megapixels and not
 *  108. A photo that has more by itself is tried all the same, since newer phones manage. */
const MOST_PIXELS = 50e6;

/** Pixels. Catches slips of the finger; the largest prints anyone makes at home need less. */
const LONGEST_SIDE = 20_000;

/** The bytes in one of the unit, as a minimum and as a maximum. Hardly any site says which of the two it
 *  counts by, so a file has to pass under both. */
const BYTES: Record<string, [number, number]> = { kb: [1024, 1000], mb: [1024 ** 2, 1000 ** 2] };

/** How many inches one of the unit is. Pixels have none. */
const INCHES: Record<string, number> = { mm: 1 / 25.4, cm: 1 / 2.54, in: 1 };

/** Files go in, a list of results comes out. One picture gets a frame to place it in, several are cut
 *  evenly. Every change makes the results before it unusable at once, and the work for them is
 *  dropped when it arrives. */
export function start(element: HTMLElement) {
  const setup: Setup = JSON.parse(element.querySelector('script[type="application/json"]')!.textContent!);
  const { words, sizes } = setup;
  const form = element.querySelector('form')!;
  const input = element.querySelector<HTMLInputElement>('input[type=file]')!;
  const stage = element.querySelector<HTMLElement>('.stage')!;
  const status = element.querySelector<HTMLElement>('.status')!;
  const results = element.querySelector<HTMLElement>('.results')!;
  const field = (name: string) => form.elements.namedItem(name) as HTMLInputElement;
  const number = (name: string) => field(name).valueAsNumber || undefined;

  let files: File[] = [];
  const single = () => files.length === 1;
  /** The photo in the frame. */
  let framed: Source | undefined;
  /** The one photo the worker holds or opens for this tool. */
  let held: number | undefined;
  /** The answer for a photo that had to be opened again after coming back to this page. */
  let reopened: Promise<Answer> | undefined;
  /** Both go up, one with every choice of files and one with every change at all, so that work for
   *  an older one is recognised. A change while a photo opens must not lose the photo. */
  let choice = 0;
  let turn = 0;
  /** Of several files: those still to do, by their place in `files`. The first is being worked on. */
  let todo: number[] = [];
  /** The files that couldn't be opened, and the message on the page for each. */
  const unopened = new Map<number, Element>();
  let timer = 0;

  /** The colour behind, "transparent", or nothing to keep the background. */
  const behind = () => field('background').value;
  /** What takes it away, once someone has asked for that. */
  let cutting: Cutting | undefined;
  let coming: Promise<Cutting> | undefined;
  const needCutting = () => coming ??= import('./cutting').then(({ Cutting }) => {
    cutting = new Cutting({ element, words, sizes, frame, behind, ask, keep, changed, soon });
    sync();
    return cutting;
  }).catch((error) => {
    coming = undefined; // the next change tries again
    throw error;
  });

  const frame = new Frame(
    stage, stage.querySelector('.frame')!, field('zoom'), (crop, x, y) => fill(words.framePlace, { w: crop.width, h: crop.height, x, y }), () => soon(),
  );
  field('turn').addEventListener('click', () => frame.turn());
  field('other').addEventListener('click', () => input.click());

  const parts = [...element.querySelectorAll('.left, .settings')];
  const tops = () => parts.map((part) => part.getBoundingClientRect().top);

  /** What the page shows: `empty`, `one` picture in its frame, or the results of `many`. */
  const state = (now: 'empty' | 'one' | 'many') => {
    // Several results take the place of the picture, and so does the word on why one couldn't be opened.
    element.querySelector(now === 'one' ? '.right' : '.left')!.append(results);
    // Whatever comes now is at the top.
    if (element.dataset.state === now) return scrollTo(0, 0);
    const before = tops();
    element.dataset.state = now;
    // The words about the site make room for it.
    document.documentElement.classList.toggle('busy', now !== 'empty');
    scrollTo(0, 0);
    if (now !== 'one') frame.empty();
    parts.forEach(settle);
    tops().forEach((top, i) => lift(parts[i], before[i] - top));
  };

  /** To be called before the next photo is asked for, so that two are never in memory together. */
  function release() {
    if (held) close(held);
    held = reopened = undefined;
  }

  /** What's on the page no longer belongs to what's asked for. */
  function outdate(): number {
    clearTimeout(timer);
    results.inert = true;
    return ++turn;
  }

  /** For changes that come in a row, from a moving finger or from typing: works once they pause. */
  function soon() {
    guide();
    if (!files.length || (single() && !framed)) return; // opening a photo ends with a run of its own
    outdate();
    status.textContent = words.working;
    // 200 ms is a choice, not a measurement: long enough to skip most steps of a movement.
    timer = window.setTimeout(run, 200);
  }

  /** Width divided by height, or nothing for the picture's own. From the numbers as typed, so that
   *  another unit or resolution doesn't move the picture in its frame. */
  const shape = () => {
    const [w, h] = [number('width'), number('height')];
    const [a, b] = field('shape').value.split('x');
    return w && h ? w / h : +a / +b || undefined;
  };
  let shaped: number | undefined;

  /** The sides that weren't given say in their empty fields what they'll be, or are once it's `made`. */
  function guide(made?: { width: number; height: number }) {
    const inches = INCHES[field('unit').value];
    const asked = framed && order(framed, frame.crop(), frame.turns);
    // With only a file size, how many pixels fit shows when it's done.
    const sides = made ?? (asked?.shrink && (asked.min || asked.max) ? undefined : asked);
    // About a pixel at 300 dpi.
    const digits = field('unit').value === 'mm' ? 1 : 2;
    for (const side of ['width', 'height'] as const) {
      const length = sides && (inches ? +(sides[side] / inches / (number('dpi') ?? +field('dpi').defaultValue)).toFixed(digits) : sides[side]);
      field(side).placeholder = String(length ?? words.auto);
    }
  }

  /** The file size asked for, in bytes. */
  function limits(): { min?: number; max?: number } {
    const [least, most] = BYTES[field('fileUnit').value];
    const [min, max] = [number('min'), number('max')];
    return { min: min && Math.ceil(min * least), max: max && Math.floor(max * most) };
  }

  /** A side in pixels, whatever unit it's given in. */
  function pixels(side: 'width' | 'height'): number | undefined {
    const [length, inches] = [number(side), INCHES[field('unit').value]];
    return length && Math.max(1, Math.round(inches ? length * inches * number('dpi')! : length));
  }

  const chips = form.querySelectorAll<HTMLElement>('.chips[data-for] button');
  /** Around the pressed button of a field. */
  const rings: Record<string, HTMLElement> = {};
  const colour = form.querySelector<HTMLInputElement>('[type=color]')!;
  const instead = form.querySelector<HTMLElement>('.instead')!;

  /** Not every format can be transparent. What was chosen last stays, and the page says what gave way to it. */
  function reconcile(last: 'format' | 'background') {
    const { label, transparent } = format(field('format').value as FormatName);
    instead.textContent = '';
    if (transparent || behind() !== 'transparent') return;
    if (last === 'format') field('background').value = 'ffffff';
    else field('format').value = 'png';
    instead.textContent = fill(last === 'format' ? words.nowWhite : words.nowPng, { format: label });
  }

  /** Shows what there is to choose for a background. */
  function offer() {
    if (behind()) needCutting().then((it) => it.offer(), () => {}); // `run` says that it didn't load
  }
  // The browser asks for the colour itself. Until then it's the one it shows.
  for (const kind of ['click', 'input']) {
    colour.addEventListener(kind, (e) => {
      e.stopPropagation();
      field('background').value = colour.value.slice(1);
      announce('');
      changed();
      offer();
    });
  }

  /** What depends on other fields. Also at the start, because browsers fill a form in again on a reload. */
  function sync() {
    const inches = INCHES[field('unit').value];
    for (const side of ['width', 'height']) {
      field(side).step = inches ? 'any' : '1';
      field(side).min = inches ? '0.01' : '1';
      // Two decimals, because browsers show the number when someone goes over it. Rounded down, or
      // the largest could come to a pixel too many.
      field(side).max = String(inches ? Math.floor((LONGEST_SIDE / (number('dpi') ?? 1) / inches) * 100) / 100 : LONGEST_SIDE);
    }
    field('dpi').required = Boolean(inches);
    // Both sides already say the shape.
    field('shape').disabled = Boolean(number('width') && number('height'));
    const mb = field('fileUnit').value === 'mb';
    for (const end of ['min', 'max']) {
      field(end).step = mb ? 'any' : '1';
      field(end).min = mb ? '0.01' : '1'; // two decimals, as everywhere; for less there are KB
      // Only catches slips of the finger.
      field(end).max = mb ? '50' : '50000';
    }
    const { min = 0, max = Infinity } = limits();
    field('min').setCustomValidity(min > max ? words.tooClose : '');

    for (const chip of chips) {
      const { value, disabled } = field(chip.parentElement!.dataset.for!);
      const pressed = !disabled && chip.dataset.value === value;
      chip.setAttribute('aria-pressed', String(pressed));
      if (!pressed) continue;
      chip.closest('details')?.setAttribute('open', '');
      const ring = rings[chip.parentElement!.dataset.for!] ??= Object.assign(document.createElement('span'), { className: 'ring' });
      if (ring.parentElement === chip) continue;
      const before = ring.getBoundingClientRect();
      chip.append(ring);
      slide(ring, before);
    }
    if (field('shape').disabled) rings.shape?.remove();
    const own = Boolean(behind()) && !form.querySelector('[data-for=background] [aria-pressed=true]');
    colour.parentElement!.classList.toggle('pressed', own);
    if (own) {
      colour.value = `#${behind()}`;
      rings.background?.remove();
    }
    cutting?.sync();
  }
  sync();
  frame.setShape(shaped = shape());

  for (const chip of chips) {
    chip.addEventListener('click', () => {
      const name = chip.parentElement!.dataset.for!;
      const { value } = chip.dataset;
      // Width and height together already are a shape. The width is the one that stays.
      if (name === 'shape' && field(name).disabled) field('height').value = '';
      // Pressed again, it undoes what a hand did to the crop.
      else if (name === 'shape' && field(name).value === value) shaped = NaN;
      field(name).value = value!;
      if (name === 'format' || name === 'background') reconcile(name);
      announce('');
      changed();
      if (name === 'background') offer();
    });
  }
  // A field that's folded away can't say what's wrong with it.
  form.addEventListener('invalid', (e) => (e.target as HTMLElement).closest('details')?.setAttribute('open', ''), true);

  window.addEventListener('pageshow', (e) => {
    if (!e.persisted) return;
    held = undefined; // it went with the worker
    // Safari stops reading a file when the page is left, which then looks like a broken file. So
    // whatever couldn't be opened gets another try. Finished results are still good.

    // A photo for the frame was still opening, or couldn't be opened: from the start.
    if (single() && !framed) return take(files);
    // A photo is in the frame, or a setting was changed just before leaving. The status line still
    // says "working" if that was cut short, and a photo that couldn't be opened again is in
    // `unopened`. Without either, the results are finished or the settings invalid.
    if (framed || results.inert) return status.textContent || unopened.size ? run() : undefined;
    // Several files: those that couldn't be opened, and those not done yet.
    todo = [...new Set([...unopened.keys(), ...todo])];
    if (todo.length) work(++turn);
  });

  addEventListener('pagehide', () => {
    turn++; // what gets stopped here isn't a failure to report
    cutting?.stop();
  });

  form.addEventListener('submit', (e) => e.preventDefault());
  form.addEventListener('input', (e) => {
    if (e.target === input || (e.target as HTMLElement).getAttribute('name') === 'zoom') return;
    announce('');
    changed();
  });
  function changed() {
    sync();
    frame.rest();
    cutting?.dress();
    if (!behind()) cutting?.stop();
    // Only then, because it also puts the picture back to the middle.
    if (shape() !== shaped) frame.setShape(shaped = shape());
    soon();
  }

  const partly = element.querySelector<HTMLElement>('.partly')!;
  const linked = element.querySelector<HTMLElement>('.link span')!;
  /** Goes up when the settings change, so that a copy still being made for older ones is recognised. */
  let copy = 0;
  function announce(about: string) {
    copy++;
    partly.textContent = about;
    linked.textContent = '';
  }
  function openLink() {
    const all = fillFrom(location.hash, field, sync);
    if (all === undefined) return;
    announce(all ? '' : words.linkPartly);
    reconcile('background');
    changed();
    // On a phone the shapes are a row to push along, and the one asked for may be outside.
    const shapes = form.querySelector<HTMLElement>('.shape .chips')!;
    const pressed = shapes.querySelector<HTMLElement>('[aria-pressed=true]');
    if (pressed) shapes.scrollLeft = pressed.offsetLeft - (shapes.clientWidth - pressed.offsetWidth) / 2;
  }
  openLink();
  window.addEventListener('hashchange', openLink); // a second link opened in the same tab
  field('link').addEventListener('click', async () => {
    if (!form.reportValidity()) return;
    const [link, mine] = [linkFor(field), ++copy];
    let copied = true;
    try {
      await navigator.clipboard.writeText(link);
    } catch {
      copied = false; // not allowed, or no HTTPS
    }
    if (mine !== copy) return;
    if (!copied) history.replaceState(null, '', link);
    linked.textContent = copied ? words.linkCopied : words.linkInAddress;
  });

  // Windows doesn't count these as pictures, so its file window needs the names. An iPhone must not get
  // them: only without HEIC does iOS hand over a JPEG where the browser can't read it.
  if (matchMedia('(pointer: fine)').matches) input.accept += ',.heic,.heif,.jxl,.avif,.tif,.tiff';
  input.addEventListener('click', wake);
  // A mouse over the empty page, like a picture held there, makes the corners close in.
  const pick = element.querySelector('.pick')!;
  pick.addEventListener('pointerenter', (e) => { frame.over = (e as PointerEvent).pointerType === 'mouse'; });
  pick.addEventListener('pointerleave', () => { frame.over = false; });
  input.addEventListener('change', () => {
    take([...input.files!]);
    input.value = ''; // so that choosing the same file again counts as a change
  });
  // Anywhere on the page: next to the stage, the browser would open the picture instead of the site.
  const brings = (e: DragEvent) => e.dataTransfer!.types.includes('Files'); // and not a word, which belongs in a field
  document.addEventListener('dragover', (e) => {
    if (!brings(e)) return;
    e.preventDefault();
    frame.over = true;
  });
  document.addEventListener('dragleave', (e) => { if (!e.relatedTarget) frame.over = false; });
  document.addEventListener('drop', (e) => {
    if (!brings(e)) return;
    e.preventDefault();
    frame.over = false;
    take([...e.dataTransfer!.files]);
  });
  document.addEventListener('paste', (e) => take([...e.clipboardData!.files]));

  const large = element.querySelector('dialog')!;
  // The button in it closes it too, and so does a click beside the picture.
  large.addEventListener('click', () => large.close());
  large.addEventListener('close', () => large.querySelector('img')!.removeAttribute('src'));

  async function take(chosen: File[]) {
    if (!chosen.length) return;
    files = chosen;
    const mine = ++choice;
    outdate();
    clear();
    release();
    framed = last = undefined;
    frame.leave();
    field('zoom').disabled = field('turn').disabled = true;
    cutting?.forget();
    if (!single()) {
      state('many');
      guide();
      return run();
    }
    // Until this one is open, the picture before it stays where it is.
    if (element.dataset.state === 'many') state('empty');
    status.textContent = words.working;
    const source = await open(files[0]);
    if (mine !== choice) return typeof source === 'string' ? undefined : source.preview.close();
    if (typeof source === 'string') {
      state('empty');
      return complain(files[0], source).scrollIntoView({ block: 'nearest' });
    }
    framed = source;
    field('zoom').disabled = field('turn').disabled = false;
    state('one');
    frame.show(source.preview, source.width, source.height, shaped = shape());
    cutting?.dress();
    run();
  }

  async function open(file: File): Promise<Source | Problem> {
    const id = held = ++requests;
    const answer = await openFile(file, id, () => held === id);
    return 'opened' in answer ? { ...answer.opened, id } : 'problem' in answer ? answer.problem : 'failed';
  }

  async function run() {
    if (!files.length || (single() && !framed)) return;
    const mine = outdate();
    if (!framed) release();
    if (!form.reportValidity()) return clear();
    status.textContent = words.working;
    if (behind()) {
      const obstacle = await needCutting().then((it) => it.obstacle(), (error) => {
        console.error(error);
        return 'cantLoad' as const;
      });
      if (mine !== turn) return;
      cutting?.sync();
      if (obstacle) {
        clear();
        return void warn(words[obstacle]);
      }
    }
    if (framed) {
      if (!held) {
        const id = held = framed.id = ++requests;
        reopened = openFile(files[0], id, () => held === id);
        reopened.then((answer) => 'opened' in answer && answer.opened.preview.close());
      }
      const again = await reopened;
      if (mine !== turn) return;
      if (again && 'problem' in again) {
        release(); // the next change tries once more
        clear();
        unopened.set(0, complain(files[0], again.problem));
        return;
      }
      if (behind()) {
        const problem = await cutting!.framed(framed);
        if (mine !== turn || problem === 'stopped') return;
        if (problem) {
          clear();
          return void (problem === 'device' ? warn(words.cantCut) : complain(files[0], problem));
        }
      }
      const crop = frame.crop();
      const answer = await make(framed, order(framed, crop, frame.turns));
      if (mine !== turn) return;
      clear();
      show(files[0], framed, crop, answer);
      return;
    }
    clear();
    todo = [...files.keys()];
    work(mine);
  }

  async function work(mine: number) {
    for (; todo.length; todo.shift()) {
      const file = files[todo[0]];
      status.textContent = words.working;
      const source = await open(file);
      if (typeof source === 'string') {
        if (mine !== turn) return;
        unopened.set(todo[0], complain(file, source));
        continue;
      }
      const mask = behind() && mine === turn ? await cutting!.mask(source.preview, todo[0]) : undefined;
      source.preview.close();
      if (mine !== turn || mask === 'stopped') return;
      if (typeof mask === 'string') {
        release();
        // It would be the same for the others. All get another try after coming back to this page.
        return void unopened.set(todo[0], mask === 'device' ? warn(words.cantCut) : complain(file, mask));
      }
      if (mask) {
        const answer = await ask({ do: 'cut', source: source.id, mask });
        if ('cut' in answer) answer.cut.close();
        if (mine !== turn) return;
        if (!('cut' in answer)) {
          release();
          complain(file, 'problem' in answer ? answer.problem : 'failed');
          continue;
        }
      }
      const crop = cut(source);
      const answer = await make(source, order(source, crop, 0));
      if (mine !== turn) return;
      release();
      show(file, source, crop, answer);
    }
    cutting?.stop(); // which gives its memory back
  }

  async function make(source: Source, order: Order): Promise<Answer | { tooLarge: Order } | { tooLong: Order }> {
    const { crop, width, height } = order;
    if (Math.max(width, height) > format(order.format).longest) return { tooLong: order };
    if (width * height > Math.max(MOST_PIXELS, crop.width * crop.height)) return { tooLarge: order };
    const answer = await ask({ do: 'make', source: source.id, order });
    return 'problem' in answer && answer.problem === 'tooLarge' ? { tooLarge: order } : answer;
  }

  /** The whole picture, or the middle of it when another shape is asked for. */
  function cut({ width: w, height: h }: Opened): Crop {
    const to = shape() ?? w / h;
    const width = Math.max(1, Math.round(Math.min(w, h * to)));
    const height = Math.max(1, Math.round(Math.min(h, w / to)));
    return { x: (w - width) >> 1, y: (h - height) >> 1, width, height };
  }

  function order(from: Opened, crop: Crop, turns: number): Order {
    const [w, h] = [pixels('width'), pixels('height')];
    // Not from the crop, whose sides are rounded and so only near the shape.
    const to = shape() ?? (framed && frame.drawn) ?? (turns % 2 ? from.height / from.width : from.width / from.height);
    const name = field('format').value as FormatName;
    // Without a size asked for, as large as the format can be.
    const fits = Math.min(1, format(name).longest / Math.max(crop.width, crop.height));
    const width = w ?? Math.max(1, Math.round(h ? h * to : crop.width * fits));
    const height = h ?? Math.max(1, Math.round(w ? w / to : crop.height * fits));
    return {
      crop, turns, width, height,
      format: name,
      cut: behind() ? { behind: behind() === 'transparent' ? undefined : behind(), strokes: cutting?.strokes ?? [] } : undefined,
      ...limits(),
      // With the field emptied as well, which pixels allow: a link without a resolution means the same.
      dpi: number('dpi') ?? +field('dpi').defaultValue,
      shrink: !w && !h,
    };
  }

  /** What the result of the picture in the frame said, for the numbers to go on from there. */
  let last: { w: number; h: number; bytes: number } | undefined;

  function clear() {
    large.close(); // it shows one of these
    for (const { src } of results.querySelectorAll('img')) URL.revokeObjectURL(src);
    for (const { href } of results.querySelectorAll<HTMLAnchorElement>('.save')) URL.revokeObjectURL(href);
    results.replaceChildren();
    unopened.clear();
    todo = [];
    results.inert = false;
    status.textContent = '';
  }

  /** The reason goes into the results, which screen readers announce like the results themselves. */
  function complain(file: File, problem: Problem): Element {
    // `tooLarge` comes only from saving, where `show` has more to say about it.
    const reasons = { unreadable: 'cantRead', heic: 'cantReadHeic', load: 'cantLoad', tooLarge: 'failed', failed: 'failed' };
    return warn(fill(words[reasons[problem]], { name: file.name }));
  }

  function warn(reason: string): Element {
    status.textContent = '';
    const li = entry();
    line(bar(li), reason, 'warn');
    return li;
  }

  /** The place for a file's result: at the end, or where it said that the file couldn't be opened. */
  function entry(): HTMLLIElement {
    const li = document.createElement('li');
    const old = unopened.get(todo[0]);
    unopened.delete(todo[0]);
    if (old) old.replaceWith(li);
    else results.append(li);
    return li;
  }

  function show(file: File, from: Source, crop: Crop, answer: Answer | { tooLarge: Order } | { tooLong: Order }) {
    const name = field('format').value as FormatName;
    const { label, longest, mime, ending, resolution } = format(name);
    if ('tooLong' in answer) return warn(fill(words.tooLong, { format: label, longest }));
    if ('tooLarge' in answer) return warn(fill(words.tooLarge, { w: answer.tooLarge.width, h: answer.tooLarge.height, format: label }));
    if (!('made' in answer)) return complain(file, 'problem' in answer ? answer.problem : 'failed');
    const { made } = answer;
    if (made.smallest) return warn(fill(name === 'jpeg' ? words.tooSmall : words.tooSmallOther, { smallest: size(made.smallest), format: label }));
    const { min: least = 0, max: most = Infinity } = limits();
    // As typed, for the words about them.
    const [min, max, unit] = [number('min'), number('max'), field('fileUnit').value.toUpperCase()];
    // The last look at the file itself, whatever was asked of the encoder.
    if (made.blob.size < least || made.blob.size > most) return complain(file, 'failed');
    status.textContent = '';
    const li = entry();

    const saved = `${file.name.replace(/\.[^.]*$/, '')}.${ending}`;
    const url = URL.createObjectURL(made.blob);
    const picture = made.shown ? URL.createObjectURL(made.shown) : url;
    const image = document.createElement('img');
    image.src = picture;
    image.alt = saved;
    const main = bar(li);
    const look = main.appendChild(document.createElement('button'));
    look.type = 'button';
    look.className = 'look';
    look.title = words.look;
    look.append(image);
    look.addEventListener('click', () => {
      const shown = large.querySelector('img')!;
      shown.src = picture;
      shown.alt = saved;
      large.showModal();
    });
    if (single()) guide(made);
    else line(main, saved, 'file');
    tell(line(main, '', 'facts'), last, { w: made.width, h: made.height, bytes: made.blob.size }, label);
    const met = min && max ? `${min}–${max} ${unit}` : max ? fill(words.atMost, { max, unit }) : min && fill(words.atLeast, { min, unit });
    if (met) line(main, fill(words.meets, { limits: met }), 'meets');
    const save = main.appendChild(document.createElement('a'));
    save.className = 'save';
    save.href = url;
    save.download = saved;
    save.textContent = words.save;
    save.setAttribute('aria-label', fill(words.saveAs, { name: saved }));
    // It stays as long as this very file does.
    save.addEventListener('click', () => {
      if (single()) frame.snap();
      if (!save.firstElementChild) save.append(icon('check'));
    });
    const shared = { files: [new File([made.blob], saved, { type: mime })] };
    if (navigator.canShare?.(shared)) {
      const share = main.appendChild(document.createElement('button'));
      share.type = 'button';
      share.className = 'share';
      share.title = words.share;
      share.append(icon('share'));
      // Closing the share sheet rejects the promise, which isn't an error.
      share.addEventListener('click', () => navigator.share(shared).catch(() => {}));
    }

    // A little stretching can't be seen, and rounding a crop causes some.
    if (made.width > crop.width * 1.1) line(main, words.enlarged, 'warn');
    if (made.noisy) line(main, words.noisy, 'warn');
    if (behind()) line(li, words.cutCheck, 'soft');
    if (made.padding) line(li, fill(words.padded, { min: min!, unit, added: size(made.padding) }), 'soft');
    if (made.colours) line(li, fill(words.fewerColours, { format: label, colours: made.colours }), 'soft');
    if (name === 'ico' && !number('width') && !number('height')) line(li, words.iconSizes, 'soft');
    if (!resolution && INCHES[field('unit').value]) line(li, fill(words.noResolution, { format: label }), 'soft');

    const { place, taken, camera } = from.hidden;
    const told = [
      place && fill(words.hiddenPlace, { place }),
      taken && fill(words.hiddenTaken, { when: taken }),
      camera && fill(words.hiddenCamera, { camera }),
    ].filter(Boolean);
    line(li, told.length ? `${told.join(' ')} ${words.hiddenGone}` : words.clean, 'soft');
    if (!last) lift(single() ? main : li, 24, 0); // pixels: enough to be seen coming, and still in its place
    if (single()) last = { w: made.width, h: made.height, bytes: made.blob.size };
  }

  /** The size of a picture and of its file. If there was a result before, the numbers run from that one's. */
  function tell(p: HTMLElement, from: typeof last, to: NonNullable<typeof last>, format: string) {
    const say = (v: typeof to) => fill(words.result, { w: Math.round(v.w), h: Math.round(v.h), size: size(v.bytes), format });
    const real = p.appendChild(document.createElement('span'));
    real.textContent = say(to);
    if (!from || say(from) === say(to)) return;
    // A screen reader gets the result once, and none of the numbers on the way.
    real.className = 'unseen';
    const running = p.appendChild(document.createElement('span'));
    running.setAttribute('aria-hidden', 'true');
    count(running, (share) => {
      const at = (name: keyof typeof to) => from[name] + (to[name] - from[name]) * share;
      running.textContent = say({ w: at('w'), h: at('h'), bytes: at('bytes') });
      if (share < 1) return;
      running.remove();
      real.className = '';
    });
  }

  const icon = (name: 'share' | 'check') =>
    element.querySelector('template')!.content.children[name === 'share' ? 0 : 1].cloneNode(true);

  /** What has to be seen at once, in one piece, so that a phone can keep it in reach. */
  function bar(li: HTMLElement) {
    const div = li.appendChild(document.createElement('div'));
    div.className = 'bar';
    return div;
  }

  function line(li: HTMLElement, words: string, kind = '') {
    const p = li.appendChild(document.createElement('p'));
    p.textContent = words;
    p.className = kind;
    return p;
  }
}
