/** Everything the page does about backgrounds. It loads when someone first asks for it, because the start page is for
 *  everyone. */

import { Background, POSSIBLE, type CutProblem, type Sizes } from './background';
import { Brush } from './brush';
import type { Quality } from './cut-out';
import type { Frame } from './frame';
import { calm } from './motion';
import type { Answer, Mask, Problem, Request, Used } from './protocol';

/** What it uses of the page. */
export interface Page {
  element: HTMLElement;
  words: Record<string, string>;
  sizes: Sizes;
  frame: Frame;
  /** The colour behind, "transparent", or nothing to keep the background. */
  behind(): string;
  ask(request: Omit<Extract<Request, { do: 'cut' }>, 'id'>): Promise<Answer>;
  keep(part: Used): void;
  /** Another model was chosen. */
  changed(): void;
  /** A hand has drawn something. */
  soon(): void;
}

/** What has been found out about backgrounds, for the files chosen and with one of the models. */
interface Found {
  /** What stays of each file, by its place. It takes seconds to find out and doesn't depend on the settings. */
  masks: Map<number, Promise<Mask | CutProblem>>;
  /** The worker puts the mask and the photo in the frame together, under this id. Once for everyone who waits. */
  joined?: { mask: Mask; id: number; done: Promise<Problem | undefined> };
  /** Shows that photo on the stage, and has what a hand drew on it. */
  brush?: Brush;
}

export class Cutting {
  /** Another one takes its place with other files or another model. What arrives late for this one is dropped. */
  private found: Found = { masks: new Map() };
  private background: Background;
  private tool = 'move';
  private choices: HTMLElement;
  private loading: HTMLElement;
  private touch: HTMLElement;
  private qualities: NodeListOf<HTMLElement>;
  private tools: NodeListOf<HTMLElement>;
  private undo: HTMLButtonElement;

  constructor(private page: Page) {
    const { element, sizes, words } = page;
    this.choices = element.querySelector('.cutting')!;
    this.loading = element.querySelector('.loading')!;
    this.touch = element.querySelector('.touch')!;
    this.qualities = element.querySelectorAll('[data-quality]');
    this.tools = element.querySelectorAll('[data-tool]');
    this.undo = element.querySelector('[name=undo]')!;

    this.background = new Background(sizes, (got) => {
      this.loading.hidden = false;
      const bar = this.loading.querySelector('progress')!;
      const all = this.background.size(this.background.quality!);
      if (got === undefined) bar.removeAttribute('value');
      else bar.value = got / all;
      const mb = (bytes: number) => String(Math.round(bytes / 1e6));
      this.loading.querySelector('p')!.textContent = got === undefined ? words.cutLooking
        : words.cutLoading.replace('{got}', mb(got)).replace('{all}', mb(all));
    }, page.keep);

    for (const button of this.tools) button.addEventListener('click', () => this.use(button.dataset.tool!));
    this.undo.addEventListener('click', () => this.found.brush!.undo());
    for (const button of this.qualities) {
      button.addEventListener('click', () => {
        const quality = button.dataset.quality as Quality;
        if (quality === this.background.quality && this.found.masks.size) return;
        this.background.quality = quality;
        if (this.found.brush) page.frame.paint(this.found.brush.whole);
        this.forget();
        page.changed();
      });
    }
  }

  /** What a hand drew on the photo in the frame. */
  get strokes() { return this.found.brush?.strokes ?? []; }

  /** What keeps it from starting: the word for that. */
  async obstacle(): Promise<'cantCut' | 'cutFirst' | undefined> {
    if (!POSSIBLE) return 'cantCut';
    if (!this.background.quality) await this.background.recall();
    return this.background.quality ? undefined : 'cutFirst';
  }

  /** Shows what there is to choose, and what is chosen. */
  sync() {
    this.choices.hidden = !POSSIBLE || !this.page.behind();
    for (const button of this.qualities) button.setAttribute('aria-pressed', String(button.dataset.quality === this.background.quality));
  }

  /** The first time there's something to choose, which the bar with Save would cover on most screens. */
  offer() {
    if (!this.choices.hidden && !this.background.quality) this.choices.scrollIntoView({ block: 'nearest', behavior: calm() ? 'auto' : 'smooth' });
  }

  /** The stage shows what will be saved: the colour behind is only a style, so a new one is there at once. */
  dress() {
    const [{ frame, behind }, { brush }] = [this.page, this.found];
    const cut = Boolean(behind() && brush);
    if (brush) frame.paint(cut ? brush.canvas : brush.whole);
    frame.canvas.parentElement!.classList.toggle('cut', cut);
    frame.canvas.style.background = cut && behind() !== 'transparent' ? `#${behind()}` : '';
    this.touch.hidden = !cut;
    this.use(cut ? this.tool : 'move');
  }

  private use(tool: string) {
    this.tool = tool;
    const { brush } = this.found;
    if (brush && tool !== 'move') {
      brush.keep = tool === 'keep';
      this.page.frame.handOver(brush);
    } else this.page.frame.handOver();
    for (const button of this.tools) button.setAttribute('aria-pressed', String(button.dataset.tool === tool));
    this.undo.disabled = !brush?.strokes.length;
  }

  /** Ends the work and gives its memory back. */
  stop() { this.background.stop(); }

  /** To be called for other files. */
  forget() {
    this.stop();
    const { brush } = this.found;
    this.found = { masks: new Map() };
    this.loading.hidden = this.touch.hidden = true;
    this.use('move');
    brush?.close();
  }

  /** What stays of one of the files. Whoever asks for the same one gets the same answer. */
  mask(picture: ImageBitmap | HTMLCanvasElement, place: number): Promise<Mask | CutProblem> {
    const mine = this.found;
    const known = mine.masks.get(place);
    if (known) return known;
    const mask = this.background.mask(picture);
    mine.masks.set(place, mask);
    mask.then((found) => {
      if (mine === this.found) this.loading.hidden = true;
      if (typeof found === 'string') mine.masks.delete(place); // so the next change tries again
    });
    return mask;
  }

  /** Has the worker know what stays of the photo in the frame, and the stage show it. Or says why not. */
  async framed(photo: { id: number }): Promise<CutProblem | Problem | undefined> {
    const mine = this.found;
    const mask = await this.mask(this.page.frame.canvas, 0); // which has the whole picture, as long as there's no mask
    if (mine !== this.found) return 'stopped';
    if (typeof mask === 'string') return mask;
    this.stop();
    const { id } = photo;
    if (mine.joined?.mask !== mask || mine.joined.id !== id) {
      const joined = mine.joined = { mask, id, done: this.join(mine, id, mask) };
      joined.done.then((problem) => { if (problem && mine.joined === joined) mine.joined = undefined; }); // to try again
    }
    const problem = await mine.joined.done;
    return mine === this.found && id === photo.id ? problem : 'stopped';
  }

  private async join(mine: Found, id: number, mask: Mask): Promise<Problem | undefined> {
    const { ask, frame, soon } = this.page;
    const answer = await ask({ do: 'cut', source: id, mask });
    if (!('cut' in answer)) return 'problem' in answer ? answer.problem : 'failed';
    // After coming back to this page the brush is still there, with what was drawn.
    if (mine !== this.found || mine.brush) return void answer.cut.close();
    const brush = mine.brush = new Brush(frame.canvas, answer.cut, () => frame.paint(brush.canvas), () => {
      this.undo.disabled = !brush.strokes.length;
      soon();
    });
    this.dress();
    return undefined;
  }
}
