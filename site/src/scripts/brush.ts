import type { Hand } from './frame';
import type { Stroke } from './protocol';

/** The picture without its background, on the stage, and what a hand draws on it to bring something back or take
 *  it away. The core draws the same strokes into the saved picture. */
export class Brush implements Hand {
  /** Whether it brings back or takes away. */
  keep = true;
  strokes: Stroke[] = [];
  readonly canvas = document.createElement('canvas');
  /** The picture with its background. */
  readonly whole = document.createElement('canvas');
  private context: CanvasRenderingContext2D;
  private pattern: CanvasPattern;

  /** `redrawn` comes with every movement, `changed` once there is a stroke more or less. */
  constructor(whole: HTMLCanvasElement, private cut: ImageBitmap, private redrawn: () => void, private changed: () => void) {
    this.canvas.width = this.whole.width = cut.width;
    this.canvas.height = this.whole.height = cut.height;
    this.whole.getContext('2d')!.drawImage(whole, 0, 0);
    this.context = this.canvas.getContext('2d')!;
    this.pattern = this.context.createPattern(this.whole, 'no-repeat')!;
    this.redraw();
  }

  begin(x: number, y: number, radius: number) {
    this.strokes.push({ keep: this.keep, radius, points: [x, y] });
    this.to(x, y);
  }

  to(x: number, y: number) {
    const stroke = this.strokes.at(-1)!;
    this.draw({ ...stroke, points: [...stroke.points.slice(-2), x, y] });
    stroke.points.push(x, y);
    this.redrawn();
  }

  end(kept: boolean) {
    if (kept) this.changed();
    else this.undo();
  }

  undo() {
    this.strokes.pop();
    this.redraw();
    this.redrawn();
    this.changed();
  }

  /** To be called when another picture takes its place. */
  close() {
    this.cut.close();
    for (const canvas of [this.canvas, this.whole]) canvas.width = canvas.height = 0;
  }

  private redraw() {
    this.context.globalCompositeOperation = 'copy';
    this.context.drawImage(this.cut, 0, 0);
    for (const stroke of this.strokes) this.draw(stroke);
  }

  private draw({ keep, radius, points }: Stroke) {
    const { context, canvas: { width, height } } = this;
    context.globalCompositeOperation = keep ? 'source-over' : 'destination-out';
    context.strokeStyle = keep ? this.pattern : '#000';
    context.lineCap = context.lineJoin = 'round';
    context.lineWidth = 2 * radius * Math.max(width, height);
    context.beginPath();
    for (let i = 0; i < points.length; i += 2) context.lineTo(points[i] * width, points[i + 1] * height);
    context.stroke();
  }
}
