// A check box drawn in pencil, ticked in green; a real input underneath, so it takes the
// keyboard and a screen reader as any check box does. Any other attribute (a data name, a
// title) goes on that input.

import { type JSX, splitProps } from "solid-js";
import { Sketch } from "../draw/Sketch";
import { box, tick } from "../draw/pencil";
import "./conventions.css";

type Props = Omit<JSX.InputHTMLAttributes<HTMLInputElement>, "checked" | "onChange" | "children" | "type"> & {
  checked: boolean;
  onChange?: (checked: boolean) => void;
  children: JSX.Element;
  disabled?: boolean;
  seed?: string;
};

export function CheckBox(props: Props) {
  const [own, rest] = splitProps(props, ["checked", "onChange", "children", "disabled", "seed"]);
  return (
    <label class="bp-check">
      <input
        {...rest}
        type="checkbox"
        checked={own.checked}
        disabled={own.disabled ?? !own.onChange}
        onChange={(e) => own.onChange?.(e.currentTarget.checked)}
      />
      <span class="bp-check-box">
        <Sketch
          pad={6}
          seed={own.seed ?? "check"}
          draw={({ w, h }, r) => [
            { strokes: [{ d: box(r, 0, 0, w, h, 2, 0.8), width: 1.5, color: "var(--soft)" }] },
            { cls: "tick", strokes: [{ d: tick(w, h), width: 2.2, color: "var(--ok)" }] },
            { cls: "focus", strokes: [{ d: box(r, -4, -4, w + 8, h + 8, 2, 1), width: 2, color: "var(--chalk)" }] },
          ]}
        />
      </span>
      {own.children}
    </label>
  );
}
