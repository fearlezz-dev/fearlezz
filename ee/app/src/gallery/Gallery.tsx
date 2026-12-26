// Every part of the drawing style, in each state worth seeing: a board that uses them together,
// then each part on its own. States a person causes (hover, press, focus) are pinned, so a still
// shows them.

import { For, type JSX, createSignal } from "solid-js";
import { BreakLine } from "../parts/BreakLine";
import { Button, type ButtonKind, type Pinned } from "../parts/Button";
import { Card, Inner } from "../parts/Card";
import { ChangeMark } from "../parts/ChangeMark";
import { CheckBox } from "../parts/CheckBox";
import { Loader } from "../parts/Loader";
import { Mark } from "../parts/Mark";
import { Measure } from "../parts/Measure";
import { Band, MenuItem } from "../parts/Menu";
import { RevisionMark, RevisionTable } from "../parts/Revision";
import { ScaleBar } from "../parts/ScaleBar";
import { Stamp } from "../parts/Stamp";
import { TitleCells, TitleFooter } from "../parts/TitleBlock";
import { Tolerance } from "../parts/Tolerance";
import "../parts/drawing.css";
import "./gallery.css";

function Part(props: { title: string; children: JSX.Element; wide?: boolean }) {
  return (
    <section class="g-part" classList={{ wide: !!props.wide }}>
      <h2 class="g-label">{props.title}</h2>
      {props.children}
    </section>
  );
}

function Row(props: { title: string; detail: string; status: JSX.Element; when: string }) {
  return (
    <div class="g-row">
      <span class="g-row-title">
        {props.title}
        <small>{props.detail}</small>
      </span>
      {props.status}
      <span class="g-when">{props.when}</span>
    </div>
  );
}

function Menu(props: { hovered?: string }) {
  const item = (name: string, current = false) => (
    <MenuItem href="#" current={current} hovered={props.hovered === name}>
      {name}
    </MenuItem>
  );
  return <Band items={[item("Board", true), item("Proofs"), item("Repositories")]} live />;
}

function Question() {
  return (
    <Inner>
      <p class="g-ask">
        Run <code>sqlx migrate run</code> on the preview database?
      </p>
      <div class="g-keys">
        <Button kind="filled" keyHint="A">
          Allow
        </Button>
        <Button kind="outline" keyHint="D">
          Deny
        </Button>
        <Button kind="text">Details</Button>
      </div>
    </Inner>
  );
}

function Board() {
  return (
    <div class="g-board">
      <Menu />
      <div class="g-board-in">
        <div class="g-head">
          <div>
            <h1 class="g-headline">2 agents need you</h1>
            <Measure>since 4m</Measure>
          </div>
          <TitleCells
            cells={[
              { label: "Working", value: 2 },
              { label: "Quiet", value: 1 },
              { label: "Proven today", value: 4 },
            ]}
          />
        </div>
        <Card level="needs" title="Needs you" count={2}>
          <Row title="Profile save" detail="Claude Code, fearlezz, feat/profile-save" status={<Mark level="strong">Asks permission</Mark>} when="4m" />
          <Question />
          <Row title="Fast home page" detail="Codex, fearlezz, perf/home-load" status={<Mark level="normal">Your turn</Mark>} when="12m" />
        </Card>
        <Card level="normal" title="Working" count={2}>
          <Row title="Track model" detail="Claude Code, fearlezz, feat/track-model" status={<span class="g-plain">Working</span>} when="turn 3" />
          <Row title="Settings proof" detail="CI, fearlezz, pull 61" status={<Stamp>Proven, 13:42</Stamp>} when="2m" />
          <div class="g-fold">
            <BreakLine>9 more working</BreakLine>
          </div>
        </Card>
        <Card level="quiet" title="Quiet" count={1}>
          <Row title="Tab fix" detail="Claude Code, ardia, fix/tabs" status={<Mark level="quiet">Quiet</Mark>} when="1h" />
        </Card>
        <TitleFooter
          cells={[
            { label: "Space", value: "Fearlezz" },
            { label: "Updated", value: "13:42" },
            { label: "Sheet", value: "Board" },
            { label: "Live", value: "Yes", ok: true },
          ]}
        />
      </div>
    </div>
  );
}

const KINDS: { kind: ButtonKind; label: string; words: string; key?: string }[] = [
  { kind: "filled", label: "Filled", words: "Allow", key: "A" },
  { kind: "outline", label: "Outline", words: "Deny", key: "D" },
  { kind: "text", label: "Text", words: "Details" },
];
const STATES: { name: string; pinned?: Pinned; disabled?: boolean }[] = [
  { name: "Rest" },
  { name: "Hover", pinned: "hover" },
  { name: "Pressed", pinned: "press" },
  { name: "Focus", pinned: "focus" },
  { name: "Disabled", disabled: true },
];

function Buttons() {
  return (
    <div class="g-buttons">
      <For each={KINDS}>
        {(k) => (
          <div class="g-button-kind">
            <h3>{k.label}</h3>
            <div class="g-states">
              <For each={STATES}>
                {(s) => (
                  <div class="g-state">
                    <span>{s.name}</span>
                    <Button kind={k.kind} keyHint={k.key} pinned={s.pinned} disabled={s.disabled} seed={`${k.kind} ${s.name}`}>
                      {k.words}
                    </Button>
                  </div>
                )}
              </For>
            </div>
          </div>
        )}
      </For>
    </div>
  );
}

function Checks() {
  const [review, setReview] = createSignal(false);
  return (
    <div class="g-checks">
      <CheckBox checked seed="tests">
        Tests
      </CheckBox>
      <CheckBox checked seed="pictures">
        Pictures
      </CheckBox>
      <CheckBox checked={review()} onChange={setReview} seed="review">
        Review
      </CheckBox>
    </div>
  );
}

/** A small made up screen on a picture plate, with one change marked on it. */
function Picture() {
  return (
    <div class="g-plate">
      <div class="g-picture">
        <span class="g-picture-bar" />
        <span class="g-picture-line" style={{ width: "62%" }} />
        <span class="g-picture-line" style={{ width: "48%" }} />
        <span class="g-picture-field" />
        <span class="g-picture-button" />
        <ChangeMark region={{ x: 0.08, y: 0.62, w: 0.4, h: 0.24 }} />
      </div>
    </div>
  );
}

export function Gallery() {
  return (
    <div class="bp-drawing g-page">
      <Board />
      <main class="g-parts">
        <Part title="Cards">
          <Card level="needs" title="Needs you" count={1}>
            <p class="g-text">A pencil frame whose lines cross at the corners.</p>
            <Inner>
              <p class="g-text">A card inside a card: a plain sheet.</p>
            </Inner>
          </Card>
          <Card level="normal" title="Normal" count={3}>
            <p class="g-text">The heading on a title strip.</p>
          </Card>
          <Card level="quiet" title="Quiet" count={1}>
            <p class="g-text">A sheet inside a hatched margin.</p>
          </Card>
        </Part>
        <Part title="Marks">
          <div class="g-sheet">
            <Row title="Quiet" detail="corner ticks" status={<Mark level="quiet">Quiet for 1h</Mark>} when="1h" />
            <Row title="Normal" detail="a pen box" status={<Mark level="normal">Your turn</Mark>} when="12m" />
            <Row title="Strongest" detail="filled, corners cross far" status={<Mark level="strong">Asks permission</Mark>} when="4m" />
            <Row title="Strongest, ok" detail="good news, filled green" status={<Mark level="strong" tone="ok">Passed</Mark>} when="2m" />
          </div>
        </Part>
        <Part title="Buttons" wide>
          <div class="g-sheet">
            <Buttons />
          </div>
        </Part>
        <Part title="Menu" wide>
          <div class="g-menus">
            <Menu />
            <Menu hovered="Board" />
            <Menu hovered="Proofs" />
          </div>
        </Part>
        <Part title="Loading">
          <div class="g-sheet">
            <Loader />
          </div>
        </Part>
        <Part title="Measure line and title block">
          <div class="g-sheet g-stack">
            <Measure>since 4m</Measure>
            <TitleCells
              cells={[
                { label: "Checks", value: 12 },
                { label: "Pictures", value: 3 },
              ]}
            />
          </div>
        </Part>
        <Part title="Break line and scale bar">
          <div class="g-sheet g-stack">
            <BreakLine>9 more working</BreakLine>
            <ScaleBar
              steps={[
                { at: 0, label: "0" },
                { at: 0.25, label: "15m" },
                { at: 0.5, label: "30m" },
                { at: 1, label: "1h" },
              ]}
            />
          </div>
        </Part>
        <Part title="Revisions" wide>
          <div class="g-revisions">
            <span class="g-tris">
              <RevisionMark n={1} />
              <RevisionMark n={2} />
              <RevisionMark n={3} />
              <RevisionMark n={12} />
              <RevisionMark n={100} />
            </span>
            <RevisionTable
              revisions={[
                { n: 3, change: "Moved the save button into the footer", by: "Claude Code", time: "13:40" },
                { n: 2, change: "Fixed the failing settings test", by: "Claude Code", time: "13:12" },
                { n: 1, change: "First proof", by: "CI", time: "12:58" },
              ]}
            />
          </div>
        </Part>
        <Part title="Tolerance">
          <div class="g-sheet g-stack">
            <Tolerance label="Tests" value={58} usual={[40, 45]} />
            <Tolerance label="Build" value={42} usual={[38, 46]} />
          </div>
        </Part>
        <Part title="Stamp and check boxes">
          <div class="g-sheet g-split">
            <Stamp>Proven, 13:42</Stamp>
            <Checks />
          </div>
        </Part>
        <Part title="Change mark">
          <Picture />
        </Part>
      </main>
    </div>
  );
}
