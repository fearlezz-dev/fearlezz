// A button drawn in pencil: filled (the box filled with ink), outline (the box), or text (a word
// whose underline draws in). Hover shades it in stroke by stroke; a press turns the shading solid
// and shrinks it to 95%; focus is a chalk box; disabled is a dashed box. The words, and the key
// that presses it, sit above every drawn layer. A link that leads somewhere is drawn the same
// way (`LinkButton`).

import { type JSX, Show, splitProps } from "solid-js";
import { type Layer, Sketch, type Size } from "../draw/Sketch";
import { type Rng, blob, box, hatch, ln } from "../draw/pencil";
import "./button.css";

export type ButtonKind = "filled" | "outline" | "text";
/** A state shown as if a person were in it, for the gallery's still frames. */
export type Pinned = "hover" | "press" | "focus";

function drawn(kind: ButtonKind, disabled: boolean, { w, h }: Size, r: Rng): Layer[] {
  if (disabled) return kind === "text" ? [] : [{ strokes: [{ d: box(r, 0, 0, w, h, 3), width: 1.4, color: "var(--soft)", dash: ".035 .03" }] }];
  const layers: Layer[] = [];
  if (kind === "filled") {
    layers.push({
      strokes: [
        { d: blob(r, 0, 0, w, h, 1.1), fill: "var(--ink)" },
        { d: box(r, 0, 0, w, h, 4), width: 1.6, color: "var(--ink)" },
      ],
    });
  }
  if (kind !== "text") {
    // On a filled button the shading is dark, drawn over the fill.
    const shade = kind === "filled" ? "var(--on-ink)" : "var(--ink)";
    layers.push({ cls: "fill", strokes: hatch(r, 2, 2, w - 4, h - 4, 3).map((d, i) => ({ d, width: 1.6, color: shade, cls: "d", i })) });
    layers.push({ cls: "press", strokes: [{ d: blob(r, 1, 1, w - 2, h - 2, 1), fill: shade, opacity: kind === "filled" ? 0.2 : 0.24 }] });
  }
  if (kind === "outline") layers.push({ strokes: [{ d: box(r, 0, 0, w, h, 4), width: 1.6, color: "var(--ink)" }] });
  if (kind === "text") {
    layers.push({ cls: "u", strokes: [{ d: ln(r, 10, h - 6, w - 10, h - 7, 0.8), width: 1.8, cls: "d" }] });
    layers.push({ cls: "u2", strokes: [{ d: ln(r, 10, h - 5, w - 10, h - 6, 0.8), width: 3 }] });
  }
  layers.push({ cls: "focus", strokes: [{ d: box(r, -4, -4, w + 8, h + 8, 3, 1.2), width: 2.2, color: "var(--chalk)" }] });
  return layers;
}

type Props = JSX.ButtonHTMLAttributes<HTMLButtonElement> & {
  kind: ButtonKind;
  /** The key that presses it, shown after the words. */
  keyHint?: string | undefined;
  pinned?: Pinned | undefined;
  seed?: string | undefined;
};

export function Button(props: Props) {
  const [own, rest] = splitProps(props, ["kind", "keyHint", "pinned", "seed", "children", "class"]);
  return (
    <button
      type="button"
      {...rest}
      class={["bp-btn", `bp-btn-${own.kind}`, own.pinned ? `is-${own.pinned}` : "", own.class ?? ""].join(" ").trim()}
    >
      <Sketch seed={own.seed} draw={(size, r) => drawn(own.kind, !!rest.disabled, size, r)} />
      <span class="over">
        {own.children}
        <Show when={own.keyHint}>
          <kbd>{own.keyHint}</kbd>
        </Show>
      </span>
    </button>
  );
}

/** A link drawn as a button, for an action that leads to another page, such as signing in. */
export function LinkButton(props: JSX.AnchorHTMLAttributes<HTMLAnchorElement> & { kind: ButtonKind; keyHint?: string | undefined; seed?: string | undefined }) {
  const [own, rest] = splitProps(props, ["kind", "keyHint", "seed", "children", "class"]);
  return (
    <a {...rest} class={["bp-btn", `bp-btn-${own.kind}`, own.class ?? ""].join(" ").trim()}>
      <Sketch seed={own.seed} draw={(size, r) => drawn(own.kind, false, size, r)} />
      <span class="over">
        {own.children}
        <Show when={own.keyHint}>
          <kbd>{own.keyHint}</kbd>
        </Show>
      </span>
    </a>
  );
}
