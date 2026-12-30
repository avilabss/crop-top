import { Glide, calm } from './motion';
import type { Crop } from './protocol';

/** Pixels between the crop and the edge of the stage, so that a finger can get hold of a corner. */
const MARGIN = 24;

/** The radius of the brush, in screen pixels: about a fingertip, and finer in the picture when it's zoomed in. */
const BRUSH = 14;

/** Draws on the picture. Places are shares of the upright picture's width and height, the radius one of its
 *  longer side. */
export interface Hand {
  begin(x: number, y: number, radius: number): void;
  to(x: number, y: number): void;
  /** Not `kept` when a second finger came, which means to move the picture and not to draw. */
  end(kept: boolean): void;
}

/** Every way a finger can leave. The last also comes when the browser takes it away. */
const ENDS = ['pointerup', 'pointercancel', 'lostpointercapture'] as const;

/** Shapes the frame tries on the empty page, where the button in the middle fits into each. */
const TRIES = [undefined, 3 / 2, 1, 16 / 9];
const EVERY = 2400; // milliseconds, of which it moves for a sixth
const FOR = 60_000; // then it rests, for a page left open

/** Where things are, or belong: the crop's left, top, right and bottom, then the picture's middle, across and down,
 *  its width before any turn and its angle. In screen pixels from the stage's middle, and in degrees. */
type Place = [number, number, number, number, number, number, number, number];

/** The one frame of the page. Without a picture its corners show the shape asked for. With one it's the part that
 *  gets saved: it always fills the stage, and the rest of the picture is dimmed around it. The picture moves behind
 *  it: drag, pinch, scroll, keys or the slider. The frame's corners change the crop itself, and without a shape
 *  asked for its edges do too.
 *
 *  Everything seen in it moves by `transform` alone and in the same step: the four sides, the picture, the dimmed
 *  part. A hand moves it directly; after everything else it glides from where it is. */
export class Frame {
  /** Whether there is a picture, which is on the canvas. */
  private picture = false;
  /** With it, one finger draws. Two still move and zoom. */
  private hand?: Hand;
  /** The finger that draws. */
  private drawing?: number;
  private source = { width: 1, height: 1 };
  private shape = 1;
  /** Where the shape comes from: asked for, the picture's own, or drawn by hand. */
  private from: 'asked' | 'picture' | 'hand' = 'picture';
  private zoom = 1;
  private middle = { x: 0.5, y: 0.5 };
  private pointers = new Map<number, { x: number; y: number }>();
  /** What the stage shows: the point of the picture in its centre, and screen pixels per picture pixel. */
  private view = { x: 0, y: 0, scale: 1 };
  /** Ends the hold on a corner, if there is one. Meanwhile the picture stands still, or it would run
   *  away under the finger. */
  private letGo?: () => void;
  turns = 0;
  /** Quarter turns too, but it goes on after four, so that the picture never turns back. */
  private angle = 0;

  private aim: Place = [0, 0, 0, 0, 0, 0, 0, 0];
  private size = { width: 0, height: 0 };
  private glide = new Glide(8, () => this.draw());
  /** The picture, upright and whole, as it's seen now. */
  readonly canvas: HTMLCanvasElement;
  private parts: Record<'shade' | 'line' | 'third', HTMLElement[]>;
  private grips: HTMLElement[];
  private tries = 0;
  private trying = 0;
  /** By the clock, because browsers slow the counting down or stop it on a page that's out of sight. */
  private until = Date.now() + FOR;
  private held = false;

  /** `place` puts the crop into words: its size, and how far from the left and the top it starts, in percent. */
  constructor(
    private stage: HTMLElement,
    private element: HTMLElement,
    private slider: HTMLInputElement,
    private place: (crop: Crop, x: number, y: number) => string,
    private changed: () => void,
  ) {
    this.canvas = element.querySelector('canvas')!;
    const all = (kind: string) => [...element.querySelectorAll<HTMLElement>(kind)];
    this.parts = { shade: all('.shade'), line: all('.line'), third: all('.third') };
    this.grips = all('i');
    slider.addEventListener('input', () => this.move(0, 0, slider.valueAsNumber / this.zoom));
    element.addEventListener('pointerdown', (e) => {
      if (this.letGo) return; // a second finger, beside the one on a corner
      const grip = (e.target as HTMLElement).dataset;
      if (grip.x && !this.pointers.size && !this.hand) return this.hold(e, +grip.x, +grip.y!);
      element.setPointerCapture(e.pointerId);
      this.pointers.set(e.pointerId, { x: e.clientX, y: e.clientY });
      if (this.hand && this.pointers.size === 1) {
        this.drawing = e.pointerId;
        return this.hand.begin(...this.at(e));
      }
      this.finish(false);
      element.classList.add('moving');
    });
    for (const end of ENDS) {
      element.addEventListener(end, (e) => {
        this.pointers.delete(e.pointerId);
        if (e.pointerId === this.drawing) this.finish();
        if (!this.pointers.size && !this.letGo) element.classList.remove('moving');
      });
    }
    element.addEventListener('pointermove', (e) => this.drag(e));
    stage.addEventListener('wheel', (e) => {
      if (!this.picture || this.element.inert) return;
      e.preventDefault();
      // A mouse wheel sends about 100 per notch, which makes 22 percent.
      this.move(0, 0, Math.exp(-e.deltaY / 500), this.fromCentre(e.clientX, e.clientY));
    }, { passive: false });
    element.addEventListener('keydown', (e) => {
      const step = 10; // screen pixels; the keys repeat when held
      const arrow = ({ ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] } as Record<string, number[]>)[e.key];
      // 10 percent per press.
      const times = ({ '+': 1.1, '=': 1.1, '-': 1 / 1.1 } as Record<string, number>)[e.key];
      if (!arrow && !times) return;
      e.preventDefault();
      if (!arrow) this.move(0, 0, times);
      // With Shift the right and the bottom edge move, as a hand on that corner would.
      else if (e.shiftKey) this.resize(this.crop(), 1, 1, (arrow[0] * step) / this.view.scale, (arrow[1] * step) / this.view.scale);
      else this.move(-arrow[0] * step, -arrow[1] * step, 1);
    });
    new ResizeObserver(() => this.update(false)).observe(stage);
    this.update(false);
    // Opens up from two thirds of its size, which is enough to be noticed.
    this.glide.add(this.aim.map((far) => far * -0.35));
    this.draw();
    if (!calm()) this.tries = window.setInterval(() => this.try(), EVERY);
  }

  /** Tries the next shape, if someone can see it. */
  private try() {
    if (Date.now() > this.until || calm()) return this.rest();
    if (document.hidden || this.stage.getBoundingClientRect().bottom < 0) return;
    this.trying++;
    this.update();
  }

  /** The only movement that nobody asked for ends when someone starts to use the page. */
  rest() {
    if (!this.tries) return;
    clearInterval(this.tries);
    this.tries = this.trying = 0;
    this.update();
  }

  /** While a picture is held over the page, the corners close in on it. */
  set over(yes: boolean) {
    if (this.held === yes) return;
    this.held = yes;
    this.update();
  }

  /** Another picture is opening. This one can still be seen, but what a hand did to it now would be lost. */
  leave() {
    this.drop();
    this.rest();
    this.element.inert = true;
  }

  show(picture: ImageBitmap, width: number, height: number, shape?: number) {
    this.drop();
    this.rest();
    this.picture = true;
    this.source = { width, height };
    this.turns = this.angle = 0;
    this.element.inert = false;
    this.canvas.width = picture.width;
    this.canvas.height = picture.height;
    this.canvas.style.setProperty('--check', `${Math.max(picture.width, picture.height) / 20}px`); // two squares each way
    this.paint(picture);
    picture.close(); // up to 16 MB
    this.setShape(shape);
    // It comes down into the frame, while the corners go to it from where they are. An eighth larger is enough to
    // be seen, and it's clear before it has arrived.
    [0, 0, this.aim[6] / 8, 0].forEach((far, i) => this.glide.place(4 + i, far));
    if (!calm()) this.canvas.animate([{ opacity: 0 }, { opacity: 1 }], 250);
    this.draw();
  }

  /** The corners close on the picture for a moment, as if to cut it out. */
  snap() {
    const by = 10; // screen pixels, less than half of MARGIN
    this.glide.push([by, by, -by, -by, 0, 0, 0, 0]);
  }

  /** Back to the corners alone. */
  empty() {
    this.drop();
    this.picture = false;
    this.element.inert = true;
    this.update();
  }

  /** Shows this in place of the picture. It has to have the same sides. */
  paint(picture: CanvasImageSource) {
    const context = this.canvas.getContext('2d')!;
    context.globalCompositeOperation = 'copy'; // or what was there would show through
    context.drawImage(picture, 0, 0);
  }

  /** Lets one finger draw with this, or move the picture again. */
  handOver(hand?: Hand) {
    this.drop();
    this.hand = hand;
    this.element.classList.toggle('drawing', Boolean(hand));
  }

  /** Width divided by height, or nothing for the picture's own. */
  setShape(shape?: number) {
    if (shape) this.rest();
    this.from = shape ? 'asked' : 'picture';
    this.shape = shape ?? this.width / this.height;
    this.drop();
    this.element.classList.toggle('free', !shape);
    this.zoom = 1;
    this.middle = { x: 0.5, y: 0.5 };
    this.put(this.width / 2, this.height / 2);
  }

  /** The shape drawn by hand, if it was. */
  get drawn() { return this.from === 'hand' ? this.shape : undefined; }

  turn() {
    this.drop();
    this.turns = (this.turns + 1) % 4;
    this.angle++;
    if (this.from !== 'asked') this.shape = 1 / this.shape;
    // What was in the frame stays there. One that was asked for keeps its shape and shows less or more of it.
    this.middle = { x: 1 - this.middle.y, y: this.middle.x };
    this.move(0, 0, 1);
  }

  crop(): Crop {
    const { width: w, height: h } = this;
    const exact = Math.min(w, h * this.shape) / this.zoom;
    const width = Math.max(1, Math.round(exact));
    // Not from the rounded width, or a side that nobody moved would lose a pixel now and then.
    const height = Math.max(1, Math.min(h, Math.round(exact / this.shape)));
    const place = (middle: number, size: number, all: number) => Math.round(Math.min(all - size, Math.max(0, middle * all - size / 2)));
    return { x: place(this.middle.x, width, w), y: place(this.middle.y, height, h), width, height };
  }

  private get width() { return this.turns % 2 ? this.source.height : this.source.width; }
  private get height() { return this.turns % 2 ? this.source.width : this.source.height; }

  private drag(e: PointerEvent) {
    const before = this.pointers.get(e.pointerId);
    if (!before) return;
    if (e.pointerId === this.drawing) {
      const [x, y] = this.at(e);
      return this.hand!.to(x, y);
    }
    // One of two fingers that moved the picture is left.
    if (this.hand && this.pointers.size === 1) return;
    const now = { x: e.clientX, y: e.clientY };
    const other = [...this.pointers].find(([id]) => id !== e.pointerId)?.[1];
    const distance = (p: { x: number; y: number }) => Math.hypot(p.x - other!.x, p.y - other!.y);
    this.pointers.set(e.pointerId, now);
    // Two fingers share the movement, so each counts half.
    const share = other ? 0.5 : 1;
    const [dx, dy] = [(now.x - before.x) * share, (now.y - before.y) * share];
    if (!other) return this.move(dx, dy, 1, undefined, false);
    this.move(dx, dy, distance(now) / Math.max(1, distance(before)), this.fromCentre((now.x + other.x) / 2, (now.y + other.y) / 2), false);
  }

  /** Where a finger is on the upright picture, in shares of its sides, and the brush's radius in shares of the
   *  longer one. By where the picture is seen, also while it glides or turns. */
  private at(e: PointerEvent): [number, number, number] {
    const [middleX, middleY, wide, angle] = [4, 5, 6, 7].map((i) => this.aim[i] + this.glide.off[i]);
    const { width, height } = this.source;
    const [scale, turned, from] = [wide / width, (angle * Math.PI) / 180, this.fromCentre(e.clientX, e.clientY)];
    const [x, y] = [(from.x - middleX) / scale, (from.y - middleY) / scale];
    return [
      0.5 + (x * Math.cos(turned) + y * Math.sin(turned)) / width, 0.5 + (y * Math.cos(turned) - x * Math.sin(turned)) / height,
      BRUSH / scale / Math.max(width, height),
    ];
  }

  private finish(kept = true) {
    if (this.drawing === undefined) return;
    this.drawing = undefined;
    this.hand!.end(kept);
  }

  private fromCentre(x: number, y: number) {
    const stage = this.stage.getBoundingClientRect();
    return { x: x - stage.left - stage.width / 2, y: y - stage.top - stage.height / 2 };
  }

  /** By screen pixels, and times the zoom. What's under `at`, in screen pixels from the middle, stays under it. */
  private move(dx: number, dy: number, times: number, at = { x: 0, y: 0 }, glide = true) {
    // From where the picture is and not from where the finger wanted it, or it would stick at an edge. Not from the
    // crop's place either, which is in whole pixels: a slow hand on a small picture moves less than one at a time.
    const before = this.crop();
    const held = (middle: number, size: number, all: number) => Math.min(all - size / 2, Math.max(size / 2, middle * all));
    const [x, y] = [held(this.middle.x, before.width, this.width), held(this.middle.y, before.height, this.height)];
    this.zoom = Math.min(+this.slider.max, Math.max(1, this.zoom * times));
    const [was, is] = [this.fitting(before), this.fitting(this.crop())];
    this.put(x + (at.x - dx) / was - at.x / is, y + (at.y - dy) / was - at.y / is, glide);
  }

  private put(x: number, y: number, glide = true) {
    this.middle = { x: x / this.width, y: y / this.height };
    this.slider.value = String(this.zoom);
    this.update(glide);
    this.changed();
  }

  /** A hand on a corner or an edge: `x` and `y` say which side it moves, -1, 1 or 0 for neither. */
  private hold(e: PointerEvent, x: number, y: number) {
    const grip = e.target as HTMLElement;
    const listening = new AbortController();
    const { signal } = listening;
    // While things glide, they're seen elsewhere than where they belong. The hand takes hold of what it sees, and
    // until it lets go nothing moves away under it, the stage included. Only a picture that's turning goes on to
    // its end: half turned, there's no crop to take hold of but the one it will have.
    const turning = Math.abs(this.glide.off[7]) > 1; // degree; what's left then moves the picture's corners by a few pixels
    const seen = this.aim.map((to, i) => to + this.glide.off[i]);
    if (!turning) {
      const scale = seen[6] / this.source.width;
      this.view = { x: this.width / 2 - seen[4] / scale, y: this.height / 2 - seen[5] / scale, scale };
    }
    const { scale } = this.view;
    const begin = turning ? this.crop() : this.seenCrop(seen, x, y);
    const around = this.stage.parentElement!.getAnimations();
    for (const movement of around) movement.pause();
    let pulled = false;
    this.letGo = () => {
      listening.abort();
      this.letGo = undefined;
      this.glide.freeze(0);
      for (const movement of around) movement.play();
      this.element.classList.remove('moving');
    };
    this.update();
    if (!turning) this.glide.freeze(7); // all but the angle
    this.element.classList.add('moving');
    grip.setPointerCapture(e.pointerId);
    grip.addEventListener('pointermove', (now) => {
      if (now.pointerId !== e.pointerId) return;
      // A finger that only presses harder moves nothing.
      if (!pulled && now.clientX === e.clientX && now.clientY === e.clientY) return;
      // From here on the crop is what was seen and no longer what it was gliding to. Only a side that the shape
      // forbids stays off until the hand lets go.
      if (!pulled && !turning) this.sides(begin).forEach((to, i) => this.glide.place(i, seen[i] - to));
      pulled = true;
      this.resize(begin, x, y, (now.clientX - e.clientX) / scale, (now.clientY - e.clientY) / scale, false);
    }, { signal });
    for (const kind of ENDS) {
      grip.addEventListener(kind, (now) => {
        if (now.pointerId !== e.pointerId) return;
        this.letGo?.();
        this.update();
      }, { signal });
    }
  }

  /** The crop between four sides as they're seen. If a shape was asked for, the largest of that shape in there, from
   *  the corner across from the one at `x` and `y`. */
  private seenCrop(seen: number[], x: number, y: number): Crop {
    const { view } = this;
    const within = (at: number, all: number) => Math.min(all, Math.max(0, at));
    const [left, right] = [seen[0], seen[2]].map((at) => within(view.x + at / view.scale, this.width));
    const [top, bottom] = [seen[1], seen[3]].map((at) => within(view.y + at / view.scale, this.height));
    let [width, height] = [Math.max(1, right - left), Math.max(1, bottom - top)];
    if (this.from === 'asked') [width, height] = [Math.min(width, height * this.shape), Math.min(height, width / this.shape)];
    return { x: x < 0 ? right - width : left, y: y < 0 ? bottom - height : top, width, height };
  }

  /** What a hand on the glass still holds belongs to the crop from before a turn or another picture. */
  private drop() {
    this.letGo?.();
    this.finish();
    this.pointers.clear();
    this.element.classList.remove('moving');
  }

  /** The crop `begin` with some of its sides moved, by pixels of the picture. The others stay. */
  private resize(begin: Crop, x: number, y: number, dx: number, dy: number, glide = true) {
    const most = +this.slider.max;
    const within = (size: number, least: number, room: number) => Math.min(room, Math.max(least, size));
    const across = x < 0 ? begin.x + begin.width : this.width - begin.x;
    const down = y < 0 ? begin.y + begin.height : this.height - begin.y;
    let [width, height] = [begin.width + x * dx, begin.height + y * dy];
    if (this.from === 'asked') {
      // Follows whichever way the hand went further.
      const [wider, higher] = [width / begin.width, height / begin.height];
      const times = Math.abs(wider - 1) > Math.abs(higher - 1) ? wider : higher;
      width = within(begin.width * times, Math.min(this.width, this.height * this.shape) / most, Math.min(across, down * this.shape));
      height = width / this.shape;
    } else {
      // A side that's shorter already, from zooming in, stays as it is.
      width = within(width, Math.min(begin.width, this.width / most), across);
      height = within(height, Math.min(begin.height, this.height / most), down);
      this.from = 'hand';
      this.shape = width / height;
    }
    this.zoom = Math.min(most, Math.max(1, Math.min(this.width, this.height * this.shape) / width));
    this.put((x < 0 ? begin.x + begin.width - width : begin.x) + width / 2, (y < 0 ? begin.y + begin.height - height : begin.y) + height / 2, glide);
  }

  /** Screen pixels per picture pixel at which a crop fills the stage. */
  private fitting(crop: Crop) {
    const { width, height } = this.room();
    return Math.min(width / crop.width, height / crop.height);
  }

  /** Above nothing, since a stage that isn't shown has no size. */
  private room() {
    const { clientWidth, clientHeight } = this.stage;
    return { width: Math.max(1, clientWidth - 2 * MARGIN), height: Math.max(1, clientHeight - 2 * MARGIN) };
  }

  /** Where a crop's left, top, right and bottom belong on the stage. */
  private sides({ x, y, width, height }: Crop): [number, number, number, number] {
    const { view } = this;
    return [(x - view.x) * view.scale, (y - view.y) * view.scale, (x + width - view.x) * view.scale, (y + height - view.y) * view.scale];
  }

  private wanted(): Place {
    if (!this.picture) {
      let { width, height } = this.room();
      const shape = this.from === 'asked' ? this.shape : TRIES[this.trying % TRIES.length];
      if (shape) [width, height] = [Math.min(width, height * shape), Math.min(height, width / shape)];
      const half = this.held ? 0.44 : 0.5; // an eighth smaller, and still around the button
      return [-width * half, -height * half, width * half, height * half, 0, 0, 0, 0];
    }
    const crop = this.crop();
    if (!this.letGo) this.view = { x: crop.x + crop.width / 2, y: crop.y + crop.height / 2, scale: this.fitting(crop) };
    const { x, y, scale } = this.view;
    return [
      ...this.sides(crop),
      (this.width / 2 - x) * scale, (this.height / 2 - y) * scale, this.source.width * scale, this.angle * 90,
    ];
  }

  /** Brings everything to where it now belongs, at once or by gliding there from where it's seen. */
  private update(glide = true) {
    const [aim, before] = [this.wanted(), this.size];
    this.size = { width: this.stage.clientWidth, height: this.stage.clientHeight };
    // The list of several pictures takes the stage's place. Then there's nowhere to go, and nowhere to come from after.
    if (!before.width || !this.size.width) this.glide.stop();
    else if (glide) {
      // The stage's middle may have moved too, when it got another size. The first six are places from there.
      const middle = [(before.width - this.size.width) / 2, (before.height - this.size.height) / 2];
      this.glide.add(aim.map((to, i) => this.aim[i] - to + (i < 6 ? middle[i % 2] : 0)));
    }
    this.aim = aim;
    this.draw();
    // To the hand, an edge is as long as its side, less half of the two corners' grips (`site.css`).
    const [width, height] = [aim[2] - aim[0], aim[3] - aim[1]];
    for (const { dataset: { x, y }, style } of this.grips) {
      if (x === '0') style.width = `calc(${width}px - 2.75rem)`;
      if (y === '0') style.height = `calc(${height}px - 2.75rem)`;
    }
    if (!this.picture) return;
    const crop = this.crop();
    const [x, y] = [crop.x / this.width, crop.y / this.height].map((part) => Math.round(part * 100));
    this.element.setAttribute('aria-valuenow', String(x));
    this.element.setAttribute('aria-valuetext', this.place(crop, x, y));
  }

  private draw() {
    const { width: w, height: h } = this.size;
    const now = this.aim.map((to, i) => to + this.glide.off[i] + (i < 6 ? (i % 2 ? h : w) / 2 : 0));
    // On whole pixels of the screen, or light would show between the dimmed parts.
    const [left, top, right, bottom] = now.map((v) => Math.round(v * devicePixelRatio) / devicePixelRatio);
    const [, , , , x, y, width, angle] = now;
    const [wide, high] = [right - left, bottom - top];
    // The style sheet gives each part 100 pixels, and a line one of them across.
    const lay = (part: HTMLElement, x: number, y: number, w: number, h: number) => {
      part.style.transform = `translate(${x}px, ${y}px) scale(${w / 100}, ${h / 100})`;
    };
    const { shade, line, third } = this.parts;
    // One pixel over the stage's edge, whose size in `size` is rounded.
    lay(shade[0], 0, 0, w + 1, Math.max(0, top));
    lay(shade[1], 0, bottom, w + 1, Math.max(0, h + 1 - bottom));
    lay(shade[2], 0, top, Math.max(0, left), high);
    lay(shade[3], right, top, Math.max(0, w + 1 - right), high);
    // Just outside of what gets saved.
    [[left, top - 1], [left, bottom]].forEach(([x, y], i) => lay(line[i], x, y, wide, 100));
    [[left - 1, top], [right, top]].forEach(([x, y], i) => lay(line[2 + i], x, y, 100, high));
    [1, 2].forEach((n, i) => {
      lay(third[i], left, top + (high * n) / 3, wide, 100);
      lay(third[2 + i], left + (wide * n) / 3, top, 100, high);
    });
    for (const { dataset, style } of this.grips) {
      style.transform = `translate(${left + (wide * (+dataset.x! + 1)) / 2}px, ${top + (high * (+dataset.y! + 1)) / 2}px) translate(-50%, -50%)`;
    }
    const { canvas } = this;
    canvas.style.transform = `translate(${x - canvas.width / 2}px, ${y - canvas.height / 2}px) rotate(${angle}deg) scale(${width / canvas.width})`;
  }
}
