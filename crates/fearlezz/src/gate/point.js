// What a person points with on the gate's page: a bar with the question, a click or a drag that
// marks a spot, words for it, and a yes. It lives in a shadow root, apart from the page's styles.
(() => {
  let picture = document.getElementById("fearlezz-picture");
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

  const send = async (method, path, body, type = "application/json") => {
    const reply = await fetch(`/__fearlezz/${path}`, { method, body, headers: { "content-type": type } });
    if (!reply.ok) throw new Error(String(reply.status));
    return reply.status === 201 ? reply.json() : undefined;
  };

  // Shows `next` once its picture is there, so nobody points at one picture for another question.
  const show = async (next) => {
    const src = `/__fearlezz/picture?${next.id}`;
    const loading = new Image();
    loading.src = src;
    await loading.decode();
    // Meanwhile the person may have begun to point at the picture that is there.
    if (!$("shade").hidden) return;
    loading.id = picture.id;
    loading.alt = picture.alt;
    picture.replaceWith(loading);
    picture = loading;
    $("question").textContent = next.text;
    $("said").textContent = question ? "The agent asked again." : "";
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

  const place = () => {
    if (!spot) return;
    const on = picture.getBoundingClientRect();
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
  };
  const write = (at) => {
    spot = at;
    $("mark").hidden = $("box").hidden = false;
    $("how").hidden = true;
    place();
    words.focus({ preventScroll: true });
  };

  const fraction = (event) => {
    const on = picture.getBoundingClientRect();
    const within = (v) => Math.min(Math.max(v, 0), 1);
    return { x: within((event.clientX - on.left) / on.width), y: within((event.clientY - on.top) / on.height) };
  };
  // The area between two points, each side at least `least` pixels on the screen, so a line
  // drawn under some text keeps its length and a click marks a spot around it.
  const area = (a, b, least) => {
    const on = picture.getBoundingClientRect();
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
    const on = picture.getBoundingClientRect();
    const click = Math.abs(from.x - to.x) * on.width < 8 && Math.abs(from.y - to.y) * on.height < 8;
    const at = area(from, to, click ? 48 : 16);
    from = undefined;
    write(at);
  };
  $("shade").onpointercancel = () => pointing(true);

  // The picture as the person saw it, with the spot drawn, so the agent sees where they pointed.
  const drawn = ({ x, y, w, h }) =>
    new Promise((ok, no) => {
      const canvas = document.createElement("canvas");
      canvas.width = picture.naturalWidth;
      canvas.height = picture.naturalHeight;
      const pen = canvas.getContext("2d");
      pen.drawImage(picture, 0, 0);
      pen.strokeStyle = "#e0582a";
      pen.lineWidth = Math.max(3, canvas.width / 300);
      pen.strokeRect(x * canvas.width, y * canvas.height, w * canvas.width, h * canvas.height);
      canvas.toBlob((blob) => (blob ? ok(blob) : no(new Error("no picture"))), "image/png");
    });

  $("box").onsubmit = async (event) => {
    event.preventDefault();
    if (sending) return;
    if (!words.value.trim()) return words.focus();
    const [at, on] = [spot, question.id];
    sending = words.readOnly = $("send").disabled = $("drop").disabled = true;
    // Drawn now: the page may show the next question's picture once this is sent.
    const image = await drawn(at).catch(() => undefined);
    let note;
    try {
      note = await send("POST", "notes", JSON.stringify({ question: on, words: words.value, region: at }));
    } catch {
      $("failed").textContent = "Not sent: the agent's machine does not answer. Your words are kept here.";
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
        $("said").textContent = "Not sent, try again.";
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
