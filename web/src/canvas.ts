/** Executes the drawing commands of the kernel on a 2D canvas. See `draw.rs`. */

const COLORS = new Map<number, string>();
function css(c: number): string {
  let s = COLORS.get(c);
  if (!s) COLORS.set(c, (s = "#" + c.toString(16).padStart(6, "0")));
  return s;
}

export const FONT = "system-ui, -apple-system, 'Segoe UI', Roboto, 'Helvetica Neue', sans-serif";

type Ctx = CanvasRenderingContext2D;

function dash(ctx: Ctx, kind: number, width: number): void {
  const w = Math.max(width, 1);
  ctx.setLineDash(kind === 1 ? [3 + 2 * w, 2.5 + 1.5 * w] : kind === 2 ? [0.1, 2 * w + 1] : []);
}

/** Draws `A_{1}` with a subscript. `anchor` is 0 left, 1 middle, 2 right. */
function text(ctx: Ctx, s: string, x: number, y: number, size: number, anchor: number, halo: string | null): void {
  const lines = s.split("\n");
  for (let i = 0; i < lines.length; i++) {
    const parts = lines[i]!.split(/_\{([^}]*)\}/);
    const big = `${size}px ${FONT}`;
    const small = `${size * 0.7}px ${FONT}`;
    let width = 0;
    const w = parts.map((p, k) => {
      ctx.font = k % 2 ? small : big;
      const m = p ? ctx.measureText(p).width : 0;
      width += m;
      return m;
    });
    const left = x - (width * anchor) / 2;
    const base = y + size * 0.35 + i * size * 1.3;
    for (const pass of halo ? [0, 1] : [1]) {
      let at = left;
      parts.forEach((p, k) => {
        if (!p) return;
        ctx.font = k % 2 ? small : big;
        const dy = k % 2 ? size * 0.25 : 0;
        if (pass) ctx.fillText(p, at, base + dy);
        else {
          ctx.strokeStyle = halo!;
          ctx.lineWidth = 3;
          ctx.strokeText(p, at, base + dy);
        }
        at += w[k]!;
      });
    }
  }
}

export function paint(ctx: Ctx, o: Float32Array, texts: string[], paper: number): void {
  ctx.lineCap = "round";
  ctx.lineJoin = "round";
  ctx.textAlign = "left";
  ctx.textBaseline = "alphabetic";
  let i = 0;
  const n = o.length;
  while (i < n) {
    switch (o[i]) {
      case 0:
        ctx.beginPath();
        i += 1;
        break;
      case 1:
        ctx.moveTo(o[i + 1]!, o[i + 2]!);
        i += 3;
        break;
      case 2:
        ctx.lineTo(o[i + 1]!, o[i + 2]!);
        i += 3;
        break;
      case 3: {
        const a = o[i + 6]!;
        const b = o[i + 7]!;
        ctx.ellipse(o[i + 1]!, o[i + 2]!, o[i + 3]!, o[i + 4]!, o[i + 5]!, a, b, b < a);
        i += 8;
        break;
      }
      case 4:
        ctx.closePath();
        i += 1;
        break;
      case 5:
        ctx.globalAlpha = o[i + 2]!;
        ctx.fillStyle = css(o[i + 1]!);
        ctx.fill();
        i += 3;
        break;
      case 6:
        ctx.globalAlpha = o[i + 2]!;
        ctx.strokeStyle = css(o[i + 1]!);
        ctx.lineWidth = o[i + 3]!;
        dash(ctx, o[i + 4]!, o[i + 3]!);
        ctx.stroke();
        i += 5;
        break;
      case 7:
        ctx.globalAlpha = o[i + 5]!;
        ctx.fillStyle = css(o[i + 4]!);
        ctx.setLineDash([]);
        text(ctx, texts[o[i + 8]!] ?? "", o[i + 1]!, o[i + 2]!, o[i + 3]!, o[i + 6]!, o[i + 7]! ? css(paper) : null);
        i += 9;
        break;
      case 8: {
        const [c, a, x, y, r] = [o[i + 1]!, o[i + 2]!, o[i + 3]!, o[i + 4]!, o[i + 5]!];
        const g = ctx.createRadialGradient(x - r * 0.35, y - r * 0.35, 0, x, y, r);
        const hex = (v: number) => Math.round(Math.min(1, v) * 255).toString(16).padStart(2, "0");
        g.addColorStop(0, css(c) + hex(a * 0.35));
        g.addColorStop(1, css(c) + hex(a * 1.6));
        ctx.globalAlpha = 1;
        ctx.fillStyle = g;
        ctx.fill();
        i += 6;
        break;
      }
      default:
        return;
    }
  }
}
