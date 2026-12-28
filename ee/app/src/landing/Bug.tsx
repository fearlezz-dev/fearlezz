// The bug, as the page draws it: a beetle that walks to the right, and the glass it is caught
// under. It is only ever a drawing beside words that say the same, so it is hidden from a reader.

import { Sketch, type Stroke } from "../draw/Sketch";
import { ln } from "../draw/pencil";

const LEGS = [
  [12, 8, 7, 0],
  [18, 7, 18, -1],
  [24, 8, 29, 0],
  [12, 20, 7, 28],
  [18, 21, 18, 29],
  [24, 20, 29, 28],
] as const;

/** `caught` stands a glass over it, which comes down where motion is wanted (landing.css). */
export function Bug(props: { caught?: boolean }) {
  return (
    <span class="l-bug" classList={{ "is-caught": !!props.caught }} aria-hidden="true">
      <Sketch
        seed="bug"
        draw={(_, r) => {
          const leg = ([x1, y1, x2, y2]: (typeof LEGS)[number]): Stroke => ({ d: ln(r, x1, y1, x2, y2, 0.8), width: 2.2, color: "var(--ink)" });
          return [
            // The two sets of legs it walks on, one after the other.
            { cls: "l-legs", strokes: LEGS.filter((_, k) => k % 2 === 0).map(leg) },
            { cls: "l-legs is-other", strokes: LEGS.filter((_, k) => k % 2 === 1).map(leg) },
            {
              strokes: [
                { d: "M28 9 Q36 9 36 14 Q36 19 28 19 Z", fill: "var(--ink)" },
                { d: "M5 14 Q6 4 18 4 Q30 4 31 14 Q30 24 18 24 Q6 24 5 14 Z", fill: "var(--pen)" },
                { d: ln(r, 6, 14, 30, 14, 0.5), width: 1.8, color: "var(--on-pen)" },
                { d: "M34 11 Q38 5 43 6 M34 17 Q39 22 43 20", width: 1.9, color: "var(--ink)" },
                ...[
                  [13, 9],
                  [22, 9],
                  [13, 19],
                  [22, 19],
                ].map(([x, y]): Stroke => ({ d: `M${x! - 1.7} ${y} a1.7 1.7 0 1 0 3.4 0 a1.7 1.7 0 1 0 -3.4 0 Z`, fill: "var(--on-pen)" })),
              ],
            },
          ];
        }}
      />
      <span class="l-glass">
        <Sketch
          seed="glass"
          draw={({ w, h }, r) => [
            { opacity: 0.16, strokes: [{ d: `M4 ${h} L10 4 L${w - 10} 4 L${w - 4} ${h} Z`, fill: "var(--ok)" }] },
            {
              strokes: [
                { d: `${ln(r, 4, h, 10, 3, 1)} ${ln(r, 8, 4, w - 8, 4, 1)} ${ln(r, w - 10, 3, w - 4, h, 1)}`, width: 2.4, color: "var(--ok)" },
                { d: ln(r, -5, h, w + 5, h, 1), width: 2.4, color: "var(--ok)" },
                { d: ln(r, 16, 13, 13, h * 0.5, 0.6), width: 2, color: "var(--ok)" },
              ],
            },
          ]}
        />
      </span>
    </span>
  );
}

/** The way it walked, dashes behind it, with the bug where it came to. */
export function Walk(props: { caught?: boolean; seed: string }) {
  return (
    <span class="l-walk" classList={{ "is-stopped": !!props.caught }} aria-hidden="true">
      <span class="l-trail">
        <Sketch
          seed={props.seed}
          draw={({ w, h }, r) => {
            const step = 46;
            let d = `M0 ${h / 2}`;
            for (let x = 0; x < w - 14; x += step) d += ` Q${(x + step / 2).toFixed(1)} ${(h / 2 + r(-9, 9)).toFixed(1)} ${Math.min(x + step, w - 10).toFixed(1)} ${(h / 2).toFixed(1)}`;
            const dash = 7 / Math.max(w, 1);
            return [{ strokes: [{ d, width: 2.2, color: "var(--soft)", dash: `${dash.toFixed(5)} ${(dash * 1.5).toFixed(5)}` }] }];
          }}
        />
      </span>
      <span class="l-walker">
        <Bug caught={!!props.caught} />
      </span>
    </span>
  );
}
