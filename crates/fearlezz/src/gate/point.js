// What a person points with on the gate's page: a bar with the question, a click or a drag that
// marks a spot, words for it, and a yes. It lives in a shadow root, apart from the page's styles.
// What it points at is a picture, or the running app in a frame, whose pages it can read and draw
// because the gate serves both.
(() => {
  let shown = document.getElementById("shown"); // The picture, or the frame with the app.
  // What each answer carries, given once behind the link. The app may clear the storage it shares.
  let key = location.hash.slice(1);
  try {
    key ||= localStorage.getItem("fearlezz-key") ?? "";
    localStorage.setItem("fearlezz-key", key);
  } catch {} // Full or forbidden: the key then lasts as long as this page.
  history.replaceState(null, "", location.pathname);
  const host = document.createElement("div");
  host.style.cssText = "position:fixed;inset:0;z-index:2147483647;pointer-events:none";
  const root = host.attachShadow({ mode: "open" });
  root.innerHTML = `<style>${document.getElementById("drawing").textContent}
    p { margin: 0; }
    /* The bar and what replaces it while pointing lie in one place, the one not in use unseen, so
       the band is as tall as the taller one and the app keeps its size. */
    #band { position: fixed; inset: auto 0 0; display: grid; pointer-events: auto;
      background: var(--band); box-shadow: inset 0 1px var(--band-soft); }
    #bar, #how { grid-area: 1 / 1; display: grid; align-content: start; gap: 4px 24px; padding: 12px 16px; }
    .unseen { visibility: hidden; }
    .title { font-size: 14px; font-weight: 800; }
    #question, #hint { font-weight: 700; overflow-wrap: anywhere; }
    #hint { display: grid; }
    #hint p { grid-area: 1 / 1; }
    #question { max-height: 30vh; overflow: auto; outline: none; }
    #question:focus-visible { box-shadow: 0 0 0 2px var(--focus); }
    /* The words stay in ink, which reads on the band in both themes; a square says how it went. */
    #said.good, #said.bad { font-weight: 700; }
    #said.good::before, #said.bad::before { content: ""; display: inline-block; width: 10px; height: 10px; margin-right: 8px;
      background: var(--ok); }
    #said.bad::before { background: var(--pen); }
    #failed { color: var(--pen); font-weight: 700; }
    .buttons { display: flex; flex-wrap: wrap; gap: 4px; margin: 0 -7px; }
    @media (min-width: 760px) {
      #bar, #how { grid-template-columns: 1fr auto; place-content: center stretch; align-items: center; }
      .buttons { flex-wrap: nowrap; }
    }
    /* No tint over what is judged: only a line along its edge, then the mark and the note. */
    #shade { position: fixed; inset: 0; pointer-events: auto; cursor: crosshair; touch-action: none; }
    #edge { position: fixed; inset: 0 0 var(--bar, 0px); border: 3px dashed var(--pen);
      outline: 2px solid var(--sheet); outline-offset: -5px; }
    /* The halo keeps the pencil line readable on any picture. */
    #mark { position: fixed; border: 1px solid transparent; border-image: var(--box-mark) 14 / 14px / 7px; }
    #box { position: fixed; pointer-events: auto; width: min(340px, 100vw - 16px); padding: 12px; background: var(--sheet);
      border: 1px solid var(--soft); }
    label { display: block; margin-bottom: 6px; font-weight: 800; }
    textarea { display: block; width: 100%; height: 92px; padding: 8px; font: inherit; color: var(--ink); background: var(--page);
      border: 1px solid var(--soft); border-radius: 0; outline: none; resize: vertical; }
    textarea:focus-visible { box-shadow: 0 0 0 2px var(--focus); }
    #box .buttons { margin-top: 4px; }
    #failed { margin-top: 4px; }
    @media (forced-colors: active) {
      #band { outline: 2px solid; outline-offset: -2px; }
      /* Two lines, since a picture keeps its own colours. */
      #mark { border: 2px solid CanvasText; border-image: none; }
      #mark { outline: 2px solid Canvas; outline-offset: -4px; }
      #edge { outline-color: Canvas; }
      #question:focus-visible, textarea:focus-visible { outline: 3px solid Highlight; }
    }
  </style>
  <div id="shade" hidden><div id="edge"></div></div><div id="mark" hidden></div>
  <section id="band" aria-label="Fearlezz asks">
    <div id="bar">
      <div>
        <p class="title">Fearlezz asks</p>
        <p id="question"></p>
        <p id="said" role="status"></p>
      </div>
      <div class="buttons"><button id="point" class="filled" disabled>Point at something</button><button id="yes" disabled>Yes, go on</button></div>
    </div>
    <div id="how" class="unseen">
      <div id="hint"><p id="ask">Click on what is wrong, or drag around it.</p><p id="tell" class="unseen">Say what is wrong at the marked spot.</p></div>
      <div id="ways" class="buttons"><button id="whole" aria-describedby="ask">The whole picture</button><button id="stop">Cancel<kbd aria-hidden="true">Esc</kbd></button></div>
    </div>
  </section>
  <form id="box" aria-label="Your note" hidden>
    <label for="words">What is wrong here?</label>
    <textarea id="words" maxlength="4000"></textarea>
    <div class="buttons"><button id="send" class="filled">Send<kbd aria-hidden="true">${/Mac|iP/.test(navigator.platform) ? "\u2318" : "Ctrl"} Enter</kbd></button><button id="drop" type="button">Cancel<kbd aria-hidden="true">Esc</kbd></button></div>
    <p id="failed" role="alert" hidden></p>
  </form>`;
  document.body.before(host); // So the keyboard meets the question before the app.
  const $ = (id) => root.getElementById(id);
  const words = $("words");
  // What happened, below the question: `good`, `bad` or neither. While the person points it waits,
  // since a taller bar would move the app under their hands.
  let told = {};
  const say = (text, how = "") => {
    told = { textContent: text, className: how };
    if ($("shade").hidden) Object.assign($("said"), told);
  };
  let question; // The question the page shows now.
  // Said while the gate does not answer, and the only message its next answer takes back.
  const SILENT = "The agent's machine does not answer. The question may be over.";
  let sent; // What `told` was when it last spoke of a note, so only that is taken back or corrected.
  let failed = 0; // How often in a row it did not; after five minutes the page asks only when looked at.
  let sending = false; // Whether a note is on its way.
  let from; // Where the drag began, in fractions of the picture, as every place here is.
  let spot; // The marked spot.
  let seen; // What the person saw when they began to point: a promise of its drawing, and the app's page.

  const send = async (method, path, body, type = "application/json") => {
    const reply = await fetch(`/__fearlezz/${path}`, { method, body, headers: { "content-type": type, "x-fearlezz-key": key } });
    if (!reply.ok) throw new Error(String(reply.status));
    return reply.status === 201 ? reply.json() : undefined;
  };

  const why = (error) => (error.message === "403" ? "This browser needs a new link. Ask the agent for one." : undefined);

  // Shows `next` once its picture is there, so nobody points at one picture for another question.
  const show = async (next) => {
    const loading = document.createElement(next.app ? "iframe" : "img");
    loading.src = next.app ? location.origin + next.app : `/__fearlezz/picture?${next.id}`;
    if (!next.app) await loading.decode();
    // Meanwhile the person may have begun to point at the picture that is there.
    if (!$("shade").hidden) return;
    loading[next.app ? "title" : "alt"] = "What the agent asks about";
    shown.replaceWith(loading);
    shown = loading;
    $("question").textContent = next.text;
    say(question ? "The agent asked again." : "");
    $("whole").textContent = next.app ? "The whole screen" : "The whole picture";
    question = next;
  };

  // The agent may ask again while the page is open: it then shows the new question, but never
  // under the hands of a person who is pointing at this one.
  const follow = async () => {
    try {
      const reply = await fetch("/__fearlezz/question");
      if (!reply.ok) throw new Error(String(reply.status));
      const next = await reply.json();
      if (next.id !== question?.id && $("shade").hidden) await show(next);
      if (told.textContent === SILENT) say("");
      failed = 0;
      if (next.id !== question?.id) return;
      $("point").disabled = $("yes").disabled = next.yes;
      if (next.yes) say("You said yes. The agent goes on.", "good");
    } catch {
      failed += 1;
      // The gate ends a minute after a yes, which is no failure to tell the person of.
      if (question && $("yes").disabled) return;
      say(SILENT, "bad");
    }
  };
  const again = () => follow().finally(() => failed < 100 && setTimeout(again, 3000));
  again();
  addEventListener("focus", () => {
    if (failed < 100) return;
    failed = 0;
    again();
  });

  new ResizeObserver(() => {
    const tall = Math.ceil($("band").getBoundingClientRect().height);
    document.documentElement.style.setProperty("--bar", `${tall}px`);
    place();
    // A question too long for the bar scrolls, by the keyboard too.
    $("question").toggleAttribute("tabindex", false);
    if ($("question").scrollHeight > $("question").clientHeight) $("question").tabIndex = 0;
  }).observe($("band"));

  const place = () => {
    if (!spot) return;
    const on = shown.getBoundingClientRect();
    const at = { x: on.left + spot.x * on.width, y: on.top + spot.y * on.height, w: spot.w * on.width, h: spot.h * on.height };
    // Its line lies around the spot, but never off the picture, where nobody would see it.
    const [left, top] = [Math.max(at.x, on.left + 7), Math.max(at.y, on.top + 7)];
    const wide = Math.max(0, Math.min(at.x + at.w, on.right - 7) - left);
    const tall = Math.max(0, Math.min(at.y + at.h, on.bottom - 7) - top);
    Object.assign($("mark").style, { left: `${left}px`, top: `${top}px`, width: `${wide}px`, height: `${tall}px` });
    const box = $("box");
    box.style.left = `${Math.max(8, Math.min(at.x, innerWidth - box.offsetWidth - 8))}px`;
    box.style.top = `${Math.max(8, Math.min(at.y + at.h + 10, innerHeight - box.offsetHeight - 8))}px`;
  };
  addEventListener("scroll", place, { passive: true });
  addEventListener("resize", place);

  // Whether the person still picks a spot, or writes about the one they picked.
  const choosing = (on) => {
    for (const id of ["ask", "ways", "edge"]) $(id).classList.toggle("unseen", !on);
    $("tell").classList.toggle("unseen", on);
  };
  const pointing = (on) => {
    $("shade").hidden = !on;
    $("how").classList.toggle("unseen", !on);
    $("bar").classList.toggle("unseen", on);
    if (!on) Object.assign($("said"), told);
    shown.inert = on; // Covered, so the keyboard cannot reach into the app either.
    $("mark").hidden = $("box").hidden = $("failed").hidden = true;
    from = spot = undefined;
    if (!on) words.value = "";
    seen = on ? { still: still(), page: page() } : undefined;
    choosing(true);
    // The button that was pressed is gone, so the keyboard goes on from the one in its place.
    $(on ? "whole" : "point").focus({ preventScroll: true });
  };
  const write = (at) => {
    spot = at;
    $("mark").hidden = $("box").hidden = false;
    choosing(false);
    place();
    words.focus({ preventScroll: true });
  };

  const fraction = (event) => {
    const on = shown.getBoundingClientRect();
    const within = (v) => Math.min(Math.max(v, 0), 1);
    return { x: within((event.clientX - on.left) / on.width), y: within((event.clientY - on.top) / on.height) };
  };
  // The area between two points, each side at least `least` pixels on the screen, so a line
  // drawn under some text keeps its length and a click marks a spot around it.
  const area = (a, b, least) => {
    const on = shown.getBoundingClientRect();
    const side = (one, two, size) => {
      const wide = Math.min(1, Math.max(Math.abs(one - two), least / size));
      const start = Math.min(Math.max((one + two - wide) / 2, 0), 1 - wide);
      return [start, wide];
    };
    const [x, w] = side(a.x, b.x, on.width);
    const [y, h] = side(a.y, b.y, on.height);
    return { x, y, w, h };
  };

  $("point").onclick = () => pointing(true);
  $("stop").onclick = $("drop").onclick = () => pointing(false);
  $("whole").onclick = () => write({ x: 0, y: 0, w: 1, h: 1 });
  $("shade").onpointerdown = (event) => {
    if (!$("box").hidden) return;
    from = fraction(event);
    $("shade").setPointerCapture(event.pointerId);
    spot = area(from, from, 1);
    $("mark").hidden = false;
    place();
  };
  $("shade").onpointermove = (event) => {
    if (!from) return;
    spot = area(from, fraction(event), 1);
    place();
  };
  $("shade").onpointerup = (event) => {
    if (!from) return;
    const to = fraction(event);
    const on = shown.getBoundingClientRect();
    const click = Math.abs(from.x - to.x) * on.width < 8 && Math.abs(from.y - to.y) * on.height < 8;
    const at = area(from, to, click ? 48 : 16);
    from = undefined;
    write(at);
  };
  $("shade").onpointercancel = () => {
    from = spot = undefined;
    $("mark").hidden = true;
  };

  // The app's page the person is on; none once they left the app.
  const page = () => {
    try {
      const { pathname, search, hash } = shown.contentWindow.location;
      return (pathname + search + hash).slice(0, 2000);
    } catch {
      return undefined;
    }
  };

  // Writes on each fixed or sticky part of `doc` where it is now, since a drawing of the page has
  // no scrolling that would hold it there. Gives what takes the marks off again.
  const pin = (doc) => {
    const view = doc.defaultView;
    const pinned = [];
    for (const part of doc.body.querySelectorAll("*")) {
      const { position, top, left, width, height } = view.getComputedStyle(part);
      if (position === "fixed" && !part.offsetParent) {
        const at = [parseFloat(top) + view.scrollY, parseFloat(left) + view.scrollX];
        pinned.push([part, ["fixed", ...at, width, height]]);
      } else if (position === "sticky") {
        const now = part.getBoundingClientRect();
        const style = part.getAttribute("style");
        part.style.setProperty("position", "static", "important");
        const flow = part.getBoundingClientRect();
        style === null ? part.removeAttribute("style") : part.setAttribute("style", style);
        pinned.push([part, ["relative", now.top - flow.top, now.left - flow.left, width, height]]);
      }
    }
    for (const [part, at] of pinned) part.setAttribute("data-fearlezz-at", at.join());
    return () => pinned.forEach(([part]) => part.removeAttribute("data-fearlezz-at"));
  };
  // Finishes the copy of one part of the page that the drawing is made of.
  const finish = (copy) => {
    if (copy.nodeType !== 1) return;
    const at = copy.getAttribute("data-fearlezz-at");
    if (at) {
      const [position, top, left, width, height] = at.split(",");
      Object.assign(copy.style, { position, inset: "auto", top: `${top}px`, left: `${left}px`, width, height });
      // A sticky part lies over what scrolls under it.
      if (position === "relative" && ["", "auto"].includes(copy.style.zIndex)) copy.style.zIndex = 1;
    }
    // The drawing is made from markup, which does not hold what the person chose or typed; the
    // library only notes it as the attribute `value`.
    const value = copy.getAttribute("value");
    if (copy.tagName === "INPUT") copy.toggleAttribute("checked", copy.checked);
    if (copy.tagName === "TEXTAREA") copy.textContent = value;
    if (copy.tagName === "SELECT") for (const option of copy.options) option.toggleAttribute("selected", option.value === value);
  };

  // What the person sees now, as something a canvas can draw: the picture, or a drawing of the
  // part of the app's page that is in view.
  const still = () => {
    if (shown.tagName === "IMG") return Promise.resolve(shown);
    const drawing = (async () => {
      const doc = shown.contentDocument;
      const unpin = pin(doc);
      try {
        return await modernScreenshot.domToCanvas(doc.documentElement, {
          width: doc.defaultView.innerWidth,
          height: doc.defaultView.innerHeight,
          scale: Math.min(devicePixelRatio, 2),
          backgroundColor: "#fff",
          // It waits for every image, also a lazy one far below that never loads.
          timeout: 2000,
          features: { restoreScrollPosition: true },
          onCloneEachNode: finish,
        });
      } finally {
        unpin();
      }
    })();
    const late = new Promise((_, no) => setTimeout(() => no(new Error("no drawing in time")), 20000));
    const first = Promise.race([drawing, late]);
    first.catch(() => {}); // Said when the note is sent.
    return first;
  };

  // What the person saw, with the spot drawn, so the agent sees where they pointed.
  const drawn = async ({ x, y, w, h }, still) => {
    const saw = await still;
    return new Promise((ok, no) => {
      const canvas = document.createElement("canvas");
      canvas.width = saw.naturalWidth ?? saw.width;
      canvas.height = saw.naturalHeight ?? saw.height;
      const pen = canvas.getContext("2d");
      pen.drawImage(saw, 0, 0);
      // The page's mark, in its light colours in both themes: the halo and its rim keep it readable on any picture.
      const line = Math.max(3, canvas.width / 300);
      for (const [colour, wide] of [["#12357a", line * 3.4], ["#ffffff", line * 2.2], ["#d11f68", line]]) {
        pen.strokeStyle = colour;
        pen.lineWidth = wide;
        pen.strokeRect(x * canvas.width, y * canvas.height, w * canvas.width, h * canvas.height);
      }
      canvas.toBlob((blob) => (blob ? ok(blob) : no(new Error("no picture"))), "image/png");
    });
  };

  $("box").onsubmit = async (event) => {
    event.preventDefault();
    if (sending) return;
    if (!words.value.trim()) return words.focus();
    const [at, on, saw] = [spot, question.id, seen];
    sending = words.readOnly = $("send").disabled = $("drop").disabled = true;
    // The words never wait for the picture, which a slow page takes a while to draw.
    const drawing = drawn(at, saw.still).catch(() => undefined);
    let note, image;
    try {
      note = await send("POST", "notes", JSON.stringify({ question: on, words: words.value, region: at, page: saw.page }));
      // Until it is drawn the app stays covered, so it still shows what was pointed at.
      image = await drawing;
    } catch (error) {
      $("failed").textContent = why(error) ?? "Not sent: the agent's machine does not answer. Your words are kept here.";
      $("failed").hidden = false;
      // What it says of an earlier note would pass for this one once the person cancels.
      if (told === sent) say("");
      return;
    } finally {
      sending = words.readOnly = $("send").disabled = $("drop").disabled = false;
    }
    pointing(false);
    say("Sent to the agent. Point at more, or keep looking.", "good");
    const mine = told;
    sent = mine;
    try {
      if (!image) throw new Error("no picture");
      await send("PUT", `notes/${note.id}/picture`, image, "image/png");
    } catch {
      // By now it may speak of a later note, or of the agent.
      if (told !== mine) return;
      say("Sent to the agent, but without a picture of the spot.");
      sent = told;
    }
  };
  $("yes").onclick = async () => {
    try {
      await send("POST", "yes", JSON.stringify({ question: question.id }));
    } catch (error) {
      if (error.message !== "409") {
        say(why(error) ?? "Not sent, try again.", "bad");
        return;
      }
    }
    await follow();
  };
  addEventListener("keydown", (event) => {
    if (event.key === "Escape" && !$("shade").hidden && !sending) pointing(false);
    if (event.key === "Enter" && (event.metaKey || event.ctrlKey) && root.activeElement === words) $("box").requestSubmit();
  });
})();
