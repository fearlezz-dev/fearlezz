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
  root.innerHTML = `<style>
    * { box-sizing: border-box; font: 16px/1.45 system-ui; }
    [hidden] { display: none !important; }
    .panel { position: fixed; pointer-events: auto; background: #17324d; color: #fff;
      border-radius: 12px; padding: 12px 14px; box-shadow: 0 6px 24px #0006; text-align: left; }
    #bar, #how { left: 50%; bottom: 16px; transform: translateX(-50%); width: min(560px, 100vw - 24px); }
    p { margin: 0 0 10px; }
    #question { font-weight: 600; max-height: 30vh; overflow: auto; overflow-wrap: anywhere; }
    #said { margin: 8px 0 0; color: #cfe3f5; }
    button { border: 0; border-radius: 8px; padding: 9px 14px; margin: 0 8px 4px 0; cursor: pointer;
      background: #fff; color: #17324d; }
    button.quiet { background: #345877; color: #fff; }
    button:disabled { opacity: .5; cursor: default; }
    :focus-visible { outline: 3px solid #ffb454; outline-offset: 2px; }
    #shade { position: fixed; inset: 0; pointer-events: auto; cursor: crosshair;
      background: #17324d1f; touch-action: none; }
    #mark { position: fixed; border: 3px solid #e0582a; border-radius: 4px; }
    #box { width: min(320px, 100vw - 16px); }
    textarea { width: 100%; height: 84px; border: 0; border-radius: 8px; padding: 8px;
      margin-bottom: 8px; background: #fff; color: #111; }
  </style>
  <div id="shade" hidden></div><div id="mark" hidden></div>
  <form id="box" class="panel" hidden>
    <textarea aria-label="What is wrong here?" placeholder="What is wrong here?" maxlength="4000"></textarea>
    <button id="send">Send</button><button id="drop" type="button" class="quiet">Cancel</button>
    <p id="failed" role="alert" hidden></p>
  </form>
  <div id="how" class="panel" hidden>
    <p>Click on what is wrong, or drag around it.</p>
    <button id="whole">The whole picture</button><button id="stop" class="quiet">Cancel</button>
  </div>
  <div id="bar" class="panel">
    <p id="question"></p>
    <button id="point" disabled>Point at something</button><button id="yes" class="quiet" disabled>Yes, go on</button>
    <p id="said" role="status"></p>
  </div>`;
  document.documentElement.append(host);
  const $ = (id) => root.getElementById(id);
  const words = root.querySelector("textarea");
  let question; // The question the page shows now.
  let away = false; // Whether the gate did not answer last time.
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
    $("said").textContent = question ? "The agent asked again." : "";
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
      if (away) $("said").textContent = "";
      away = false;
      failed = 0;
      if (next.id !== question?.id) return;
      $("point").disabled = $("yes").disabled = next.yes;
      if (next.yes) $("said").textContent = "You said yes. The agent goes on.";
    } catch {
      failed += 1;
      // The gate ends a minute after a yes, which is no failure to tell the person of.
      if (question && $("yes").disabled) return;
      away = true;
      $("said").textContent = "The agent's machine does not answer. The question may be over.";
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
    const { offsetHeight: tall } = $("bar");
    if (tall) document.documentElement.style.setProperty("--bar", `${tall + 32}px`);
  }).observe($("bar"));

  const place = () => {
    if (!spot) return;
    const on = shown.getBoundingClientRect();
    const at = { x: on.left + spot.x * on.width, y: on.top + spot.y * on.height, w: spot.w * on.width, h: spot.h * on.height };
    Object.assign($("mark").style, { left: `${at.x}px`, top: `${at.y}px`, width: `${at.w}px`, height: `${at.h}px` });
    const box = $("box");
    box.style.left = `${Math.max(8, Math.min(at.x, innerWidth - box.offsetWidth - 8))}px`;
    box.style.top = `${Math.max(8, Math.min(at.y + at.h + 10, innerHeight - box.offsetHeight - 8))}px`;
  };
  addEventListener("scroll", place, { passive: true });
  addEventListener("resize", place);

  const pointing = (on) => {
    $("shade").hidden = $("how").hidden = !on;
    $("bar").hidden = on;
    $("mark").hidden = $("box").hidden = $("failed").hidden = true;
    from = spot = undefined;
    if (!on) words.value = "";
    seen = on ? { still: still(), page: page() } : undefined;
  };
  const write = (at) => {
    spot = at;
    $("mark").hidden = $("box").hidden = false;
    $("how").hidden = true;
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
      pen.strokeStyle = "#e0582a";
      pen.lineWidth = Math.max(3, canvas.width / 300);
      pen.strokeRect(x * canvas.width, y * canvas.height, w * canvas.width, h * canvas.height);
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
      return;
    } finally {
      sending = words.readOnly = $("send").disabled = $("drop").disabled = false;
    }
    pointing(false);
    $("said").textContent = "Sent to the agent. Point at more, or keep looking.";
    try {
      if (!image) throw new Error("no picture");
      await send("PUT", `notes/${note.id}/picture`, image, "image/png");
    } catch {
      $("said").textContent = "Sent to the agent, but without a picture of the spot.";
    }
  };
  $("yes").onclick = async () => {
    try {
      await send("POST", "yes", JSON.stringify({ question: question.id }));
    } catch (error) {
      if (error.message !== "409") {
        $("said").textContent = why(error) ?? "Not sent, try again.";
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
