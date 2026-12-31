const asksForLess = matchMedia('(prefers-reduced-motion: reduce)');

/** Whether things should simply be where they belong. Asked each time: it can change while the page is open. */
export const calm = () => asksForLess.matches;

/** How quickly things get there, per second. They've done 95 % of the way after 0.28 s. */
const RATE = 17;

/** Numbers on their way to where they belong. What's kept is only how far off each still is, and that shrinks as
 *  on a spring that just doesn't swing. So a new aim, or a hand that moves things along, can come at any moment
 *  without a jump: whoever sets the aim adds the difference here. */
export class Glide {
  readonly off: number[];
  private speed: number[];
  private last?: number;
  private running = false;
  private frame = 0;
  /** So many, from the first, stand still. */
  private frozen = 0;

  constructor(count: number, private draw: () => void) {
    this.off = Array(count).fill(0);
    this.speed = Array(count).fill(0);
  }

  add(by: number[]) {
    by.forEach((far, i) => { this.off[i] += far; });
    this.start();
  }

  /** For something new, which starts off by this much and at rest. */
  place(i: number, far: number) {
    this.off[i] = far;
    this.speed[i] = 0;
    this.start();
  }

  /** Stops the first of them where they are, while a hand holds on to them. With 0 all go on. */
  freeze(first: number) {
    this.frozen = first;
    this.speed.fill(0, 0, first);
    this.start();
  }

  /** Sends everything out by as much as this and lets it come back. */
  push(by: number[]) {
    // Such a spring, pushed at a speed v, gets as far as v / (rate × e).
    by.forEach((far, i) => { this.speed[i] += far * RATE * Math.E; });
    this.start();
  }

  private start() {
    if (calm()) this.stop();
    if (this.running || !this.moves()) return;
    this.running = true;
    this.last = undefined;
    this.frame = requestAnimationFrame(this.step);
  }

  /** In pixels and degrees, and those per second: less than this nobody sees. */
  private moves() {
    return this.off.some((far, i) => i >= this.frozen && (Math.abs(far) > 0.1 || Math.abs(this.speed[i]) > 5));
  }

  /** Everything is where it belongs, at once. */
  stop() {
    cancelAnimationFrame(this.frame);
    this.off.fill(0, this.frozen);
    this.speed.fill(0, this.frozen);
    this.running = false;
  }

  private step = (now: number) => {
    // At most two frames at once: after a pause it goes on from where it was seen last.
    const time = Math.min(34, this.last === undefined ? 16 : now - this.last) / 1000;
    this.last = now;
    const left = Math.exp(-RATE * time);
    for (let i = this.frozen; i < this.off.length; i++) {
      const pull = this.speed[i] + RATE * this.off[i];
      this.off[i] = (this.off[i] + pull * time) * left;
      this.speed[i] = (this.speed[i] - RATE * pull * time) * left;
    }
    if (calm() || !this.moves()) this.stop();
    this.draw();
    if (this.running) this.frame = requestAnimationFrame(this.step);
  };
}

/** As long as a glide takes, and as fast at first. */
const QUICK = { duration: 280, easing: 'cubic-bezier(.2, .8, .2, 1)' };

/** Ends what `slide` and `lift` began, so that an element can be measured where it belongs. */
export function settle(element: Element) {
  for (const animation of element.getAnimations()) if (!('animationName' in animation || 'transitionProperty' in animation)) animation.cancel();
}

/** Lets an element that has just got a new place glide there from where it was seen before. */
export function slide(element: Element, before: DOMRect) {
  settle(element);
  const after = element.getBoundingClientRect();
  if (calm() || !before.width || !after.width) return;
  const from = `translate(${before.left - after.left}px, ${before.top - after.top}px) scale(${before.width / after.width}, ${before.height / after.height})`;
  element.animate([{ transformOrigin: '0 0', transform: from }, { transformOrigin: '0 0', transform: 'none' }], QUICK);
}

/** The same for one that keeps its size and only moved up or down, or that's new and also fades in. */
export function lift(element: Element, by: number, opacity = 1) {
  if (by && !calm()) element.animate([{ transform: `translateY(${by}px)`, opacity }, { transform: 'none', opacity: 1 }], QUICK);
}

/** Calls `write` with a share that goes from 0 to 1. Longer than a movement, so that the numbers can be read. The last call comes at once for those who want less movement. */
export function count(element: Element, write: (share: number) => void) {
  const began = performance.now();
  const step = (now: number) => {
    const share = calm() ? 1 : Math.min(1, Math.max(0, now - began) / 450);
    write(1 - (1 - share) ** 3); // fast at first, then slower
    if (share < 1 && element.isConnected) requestAnimationFrame(step);
  };
  step(began);
}
