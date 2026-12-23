"use strict";
const $ = (s) => document.querySelector(s);
const el = (tag, cls, text) => {
  const n = document.createElement(tag);
  if (cls) n.className = cls;
  if (text != null) n.textContent = text;
  return n;
};
const icon = (name) => {
  const svg = document.createElementNS("http://www.w3.org/2000/svg", "svg"), use = document.createElementNS(svg.namespaceURI, "use");
  svg.setAttribute("class", "i"); svg.setAttribute("aria-hidden", "true"); use.setAttribute("href", "#i-" + name);
  svg.append(use); return svg;
};
const eyes = (mood) => {
  const svg = $("#eyes").content.firstElementChild.cloneNode(true);
  if (mood) svg.dataset.mood = mood;
  return svg;
};
const input = $("#input"), form = $("#form"), send = $("#send"), thread = $("#thread"), live = $("#live"), stage = $("#stage");
const calm = matchMedia("(prefers-reduced-motion: reduce)"), narrow = matchMedia("(max-width: 48rem)");

const MODES = {
  check: {
    lead: "Heard something that sounds off? Paste it and see what the sources say.",
    placeholder: "Paste a claim, quote or statistic",
    action: "Check",
    examples: ["Humans only use 10% of their brains.", "The Great Wall of China is visible from space.", "Lightning never strikes the same place twice."],
  },
  research: {
    lead: "Ask a question and get an answer you can trace back to its sources.",
    placeholder: "Ask a research question",
    action: "Ask",
    examples: ["How strong is the evidence that creatine helps memory?", "Why did the Bronze Age collapse happen?", "How do mRNA vaccines differ from older vaccines?"],
  },
};

/* Chats. Each is stored under its own key, so two open tabs can't overwrite each other.
   A chat is {id, updated, turns}; a turn is {mode, ask, text, sources, queries, meta, error}. */
// The app was first called Blue Pencil; the old key keeps existing chats.
const KEY = "blue-pencil:";
const chats = new Map(), running = new Map(), drafts = new Map(), views = new WeakMap();
let current = null; // null is a new chat that hasn't been sent yet
const newId = () => Date.now().toString(36) + Math.random().toString(36).slice(2, 6);

function load(id) {
  if (running.has(id)) return;
  try {
    const chat = JSON.parse(localStorage.getItem(KEY + id));
    if (!chat?.turns?.length) return void chats.delete(id);
    for (const t of chat.turns) if (!t.text && !t.error) t.error = "This was interrupted before an answer arrived.";
    chats.set(id, chat);
  } catch { chats.delete(id); }
}
function save(chat) {
  if (!chats.has(chat.id)) return;
  try { localStorage.setItem(KEY + chat.id, JSON.stringify(chat)); }
  catch { toast("Browser storage is full. Delete some chats to keep saving."); }
}
function loadAll() {
  try {
    // The first version kept a single conversation.
    const old = JSON.parse(localStorage.getItem("blue-pencil"));
    if (old?.length) { const id = newId(); localStorage.setItem(KEY + id, JSON.stringify({ id, updated: Date.now(), turns: old })); }
    localStorage.removeItem("blue-pencil");
  } catch {}
  for (const k of Object.keys(localStorage)) if (k.startsWith(KEY)) load(k.slice(KEY.length));
}
const mode = () => form.elements.mode.value;

/* Markdown. Everything is escaped before any tag is added. */
const esc = (s) => s.replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]);
function inline(src) {
  const code = [];
  return esc(src)
    .replace(/`([^`]+)`/g, (_, c) => `\u0000${code.push(c) - 1}\u0000`)
    .replace(/\[([^\]]+)\]\((https?:\/\/[^\s)]+)\)/g, '<a href="$2" target="_blank" rel="noopener noreferrer">$1</a>')
    .replace(/\[(\d+(?:\s*,\s*\d+)*)\]/g, (_, ns) => ns.split(",").map((n) => `<button type="button" class="cite" data-n="${n.trim()}">${n.trim()}</button>`).join(""))
    .replace(/\*\*(.+?)\*\*/g, "<strong>$1</strong>")
    .replace(/(^|[^\w*])\*([^\s*](?:[^*]*[^\s*])?)\*(?!\w)/g, "$1<em>$2</em>")
    .replace(/\u0000(\d+)\u0000/g, (_, i) => `<code>${code[i]}</code>`);
}
const ITEM = /^(\s*)([-*+]|\d+[.)])\s+(.*)$/;
function list(lines) {
  // Nest by indentation.
  const base = lines[0].match(ITEM)[1].length;
  const start = parseInt(lines[0].match(ITEM)[2], 10);
  const tag = Number.isNaN(start) ? "ul" : "ol";
  let html = tag === "ol" && start !== 1 ? `<ol start="${start}">` : `<${tag}>`;
  for (let i = 0; i < lines.length;) {
    const m = lines[i++].match(ITEM);
    let text = m ? m[3] : lines[i - 1].trim();
    const inner = [];
    while (i < lines.length) {
      const k = lines[i].match(ITEM);
      if (k && k[1].length <= base) break;
      if (k || inner.length) inner.push(lines[i]); else text += " " + lines[i].trim();
      i++;
    }
    html += `<li>${inline(text)}${inner.length ? list(inner) : ""}</li>`;
  }
  return html + `</${tag}>`;
}
function markdown(src) {
  const lines = src.replace(/\r/g, "").split("\n"), out = [];
  const cells = (r) => r.trim().replace(/^\||\|$/g, "").split("|").map((c) => inline(c.trim()));
  const special = (l) => /^\s*(```|#{1,6}\s|>|([-*_])(\s*\2){2,}\s*$)/.test(l) || ITEM.test(l);
  for (let i = 0; i < lines.length;) {
    const l = lines[i];
    let m;
    if (!l.trim()) i++;
    else if (/^\s*```/.test(l)) {
      const body = [];
      for (i++; i < lines.length && !/^\s*```/.test(lines[i]); i++) body.push(lines[i]);
      i++;
      out.push(`<pre><code>${esc(body.join("\n"))}</code></pre>`);
    } else if ((m = l.match(/^\s*(#{1,6})\s+(.*)/))) {
      const h = m[1].length < 3 ? "h2" : "h3";
      out.push(`<${h}>${inline(m[2])}</${h}>`); i++;
    } else if (/^\s*([-*_])(\s*\1){2,}\s*$/.test(l)) i++;
    else if (/^\s*>/.test(l)) {
      const body = [];
      while (i < lines.length && /^\s*>/.test(lines[i])) body.push(lines[i++].replace(/^\s*>\s?/, ""));
      out.push(`<blockquote>${inline(body.join(" "))}</blockquote>`);
    } else if (ITEM.test(l)) {
      const body = [];
      while (i < lines.length) {
        if (lines[i].trim() && (ITEM.test(lines[i]) || /^\s+\S/.test(lines[i]))) body.push(lines[i++]);
        else if (!lines[i].trim() && ITEM.test(lines[i + 1] || "")) i++;
        else break;
      }
      out.push(list(body));
    } else if (l.includes("|") && /^\s*\|?\s*:?-+:?\s*(\|\s*:?-+:?\s*)*\|?\s*$/.test(lines[i + 1] || "")) {
      const head = cells(l).map((c) => `<th>${c}</th>`).join("");
      let rows = "";
      for (i += 2; i < lines.length && lines[i].includes("|"); i++) rows += `<tr>${cells(lines[i]).map((c) => `<td>${c}</td>`).join("")}</tr>`;
      out.push(`<div class="table"><table><thead><tr>${head}</tr></thead><tbody>${rows}</tbody></table></div>`);
    } else {
      const body = [lines[i++]];
      while (i < lines.length && lines[i].trim() && !special(lines[i])) body.push(lines[i++]);
      out.push(`<p>${inline(body.join(" "))}</p>`);
    }
  }
  return out;
}

const SCALE = ["false", "mostly false", "mixed", "mostly true", "true"];
const TONES = ["bad", "bad", "fair", "good", "good"];
const REACTIONS = { "true": "Haan ji!", "mostly true": "Lagbhag sach", mixed: "Aadha sach", "mostly false": "Lagbhag jhooth", "false": "Na ji!", unproven: "Pata nahi ji" };
const sentence = (v) => v[0].toUpperCase() + v.slice(1);
function splitVerdict(text) {
  const m = text.match(/^\s*\**VERDICT:\s*\**\s*(mostly true|mostly false|true|false|mixed|unproven)\b[.*]*[^\S\n]*(?:\n|$)/i);
  if (m) return { verdict: m[1].toLowerCase(), body: text.slice(m[0].length) };
  // Hide the line while it is still arriving.
  const partial = /^\s*\**V(?:$|E(?:$|R(?:$|D(?:$|I(?:$|C(?:$|T(?:$|:[^\n]*$)))))))/i.test(text);
  return { verdict: null, body: partial ? "" : text };
}
function verdictView(v) {
  const at = SCALE.indexOf(v), box = el("div", "verdict");
  if (at >= 0) box.dataset.tone = TONES[at];
  const word = el("span", "word", REACTIONS[v]);
  word.lang = "hi-Latn";
  box.append(word, el("strong", "", sentence(v) + (at < 0 ? ": the sources don't settle it" : "")), eyes(TONES[at]));
  const scale = el("div", "scale");
  scale.setAttribute("aria-hidden", "true");
  SCALE.forEach(() => scale.append(el("i")));
  if (at >= 0) { const needle = el("b"); needle.style.setProperty("--at", at); scale.append(needle); }
  const ends = el("div", "ends");
  ends.setAttribute("aria-hidden", "true");
  ends.append(el("span", "", "False"), el("span", "", "True"));
  if (at >= 0) box.append(scale, ends);
  return box;
}

/* Wrap the sentence before each run of citations so it can be highlighted. */
function markClaims(root) {
  for (const first of [...root.querySelectorAll(".cite")]) {
    if (first.previousSibling?.classList?.contains("cite")) continue;
    const refs = [];
    for (let n = first; n?.classList?.contains("cite"); n = n.nextSibling) refs.push(n.dataset.n);
    const range = document.createRange();
    range.setEndBefore(first);
    let node = first.previousSibling, found = false;
    while (node && !node.classList?.contains("cite")) {
      if (node.nodeType === 3) {
        const text = node.data;
        const ends = [...text.matchAll(/[.!?।]["”’)]?\s+(?=\S)/g)];
        const last = ends.at(-1);
        const from = last ? last.index + last[0].length : text.length - text.trimStart().length;
        range.setStart(node, from); found = true;
        if (last) break;
      } else { range.setStartBefore(node); found = true; }
      node = node.previousSibling;
    }
    if (!found) continue;
    const span = el("span", "claim");
    span.dataset.refs = refs.join(" ");
    span.append(range.extractContents());
    first.before(span);
  }
}

/* The passage of a source that shares the most telling words with the sentences citing it. */
function passage(text, claims) {
  if (!text) return "";
  const words = (s) => new Set(s.toLowerCase().match(/[\p{L}\p{N}]{4,}/gu) || []);
  const parts = text.split(/(?<=[.!?]["”)]?)\s+(?=[\p{Lu}\p{N}"“(])|\n+/u).filter((p) => p.length > 40);
  const sets = parts.map(words), want = words(claims.join(" "));
  let best = -1, top = 0;
  sets.forEach((set, i) => {
    let score = 0, hits = 0;
    for (const w of want) if (set.has(w)) { hits++; score += Math.log(1 + parts.length / sets.filter((x) => x.has(w)).length); }
    if (hits > 1 && score > top) { top = score; best = i; }
  });
  const found = parts[best]?.trim() ?? "";
  // Shorten long passages, and mark ones the excerpt cut off mid-sentence.
  const cut = found.length > 280 || (found && !/[.!?]["”’)\]]*$/.test(found));
  return cut ? found.slice(0, 280).replace(/\s+\S*$/, "") + "…" : found;
}
const KINDS = { encyclopedia: "book-open-text", journal: "flask", preprint: "flask", health: "heartbeat", education: "graduation-cap", statistics: "chart-bar" };
function sourceCard(s, n, claims) {
  const li = el("li", "source"), body = el("div"), a = el("a", "", s.title || s.url), kind = el("p", "kind");
  li.dataset.n = n; li.dataset.hue = (n - 1) % 6; li.tabIndex = -1; li.style.setProperty("--i", n);
  if (/^https?:/.test(s.url)) a.href = s.url;
  a.target = "_blank"; a.rel = "noopener noreferrer"; a.append(icon("arrow-square-out"));
  kind.append(icon(KINDS[s.kind] ?? (s.site === "Wikipedia" ? "book-open-text" : s.site === "Web" ? "globe-hemisphere-west" : "flask")), el("span", "", s.site));
  if (s.note) kind.append(el("span", s.kind === "preprint" ? "tag warn" : "tag", s.note));
  body.append(a, kind); li.append(el("span", "num", n), body);
  const quote = passage(s.text, claims);
  if (quote) li.append(el("blockquote", "", "“" + quote + "”"));
  return li;
}
function evidence(turn, order, prose) {
  const box = el("aside", "evidence");
  box.setAttribute("aria-label", "Evidence");
  if (order.length) {
    const ol = el("ol");
    order.forEach((old, i) => {
      const claims = [...prose.querySelectorAll(".claim")].filter((c) => c.dataset.refs.split(" ").includes(String(i + 1)));
      ol.append(sourceCard(turn.sources[old - 1], i + 1, claims.map((c) => c.textContent)));
    });
    box.append(el("h2", "", order.length === 1 ? "1 source" : `${order.length} sources`));
    if (ol.querySelector("blockquote")) box.append(el("p", "hint", "Quotes show the closest matching passage."));
    box.append(ol);
  } else {
    const p = el("p", "unsourced"); p.append(icon("warning-circle"), "No sources cited. Verify this before relying on it."); box.append(p);
  }
  if (turn.queries?.length) {
    const q = el("div", "queries", "Searched Google for");
    for (const text of turn.queries) {
      const a = el("a", "", text);
      a.href = "https://www.google.com/search?q=" + encodeURIComponent(text);
      a.target = "_blank"; a.rel = "noopener noreferrer"; q.append(a);
    }
    box.append(q);
  }
  return box;
}

function light(reply, n, on) {
  for (const c of reply.querySelectorAll(".claim")) {
    const hit = on && c.dataset.refs.split(" ").includes(n);
    if (hit) c.style.setProperty("--lit", getComputedStyle(reply.querySelector(`.source[data-n="${n}"]`)).getPropertyValue("--hue"));
    c.classList.toggle("lit", hit);
  }
  for (const c of reply.querySelectorAll(".source, .cite")) c.classList.toggle("lit", on && c.dataset.n === n);
}
const point = (on) => (e) => {
  const hit = e.target.closest?.(".source, .cite"), reply = hit?.closest(".reply");
  if (reply?.querySelector(".foot")) light(reply, hit.dataset.n, on);
};
thread.addEventListener("pointerover", point(true));
thread.addEventListener("pointerout", point(false));
thread.addEventListener("focusin", point(true));
thread.addEventListener("focusout", point(false));
thread.addEventListener("click", (e) => {
  const card = e.target.closest(".cite")?.closest(".reply").querySelector(`.source[data-n="${e.target.closest(".cite").dataset.n}"]`);
  if (!card) return;
  card.focus({ preventScroll: true });
  light(card.closest(".reply"), card.dataset.n, true);
  card.scrollIntoView({ block: "center", behavior: calm.matches ? "auto" : "smooth" });
});

/* Numbers sources in the order they're cited, drops numbers that don't exist, and
   puts citations after the full stop: "fact [1]." becomes "fact.[1]". */
function cited(turn, text) {
  const order = [];
  const out = text
    .replace(/[^\S\n]*\[(\d+(?:\s*,\s*\d+)*)\](?!\()/g, (_, ns) => ns.split(",").map((n) => {
      if (!turn.sources[n - 1]) return "";
      if (!order.includes(+n)) order.push(+n);
      return `[${order.indexOf(+n) + 1}]`;
    }).join(""))
    .replace(/((?:\[\d+\])+)(\.(?!\d)|।)/g, "$2$1");
  return { text: out, order };
}

function turnView(turn) {
  if (views.has(turn)) return views.get(turn);
  const root = el("article", "turn");
  root.append(el("h2", turn.ask.length > 160 ? "ask long" : "ask", turn.ask));
  const reply = el("div", "reply"), sheet = el("div", "sheet");
  reply.append(sheet); root.append(reply);
  let status = "", shown = null, prose = null, blocks = [], reveal = 0, frame = 0;

  function draw(text, done) {
    const { verdict, body } = turn.mode === "check" ? splitVerdict(text) : { verdict: null, body: text };
    if (!done && !body.trim() && !verdict) {
      if (sheet.firstChild?.textContent === status) return;
      const p = el("p", "status seeking"); p.append(eyes(), el("span", "", status)); sheet.replaceChildren(p);
      return;
    }
    if (!prose || shown !== verdict) {
      prose = el("div", "prose"); shown = verdict; blocks = [];
      sheet.replaceChildren(...(verdict ? [verdictView(verdict)] : []), prose);
    }
    const { text: src, order } = cited(turn, body), next = markdown(src);
    // Touch only the blocks that changed, so finished paragraphs stay still.
    next.forEach((html, i) => {
      if (blocks[i] === html) return;
      const holder = document.createElement("template");
      holder.innerHTML = html;
      const node = holder.content.firstElementChild, old = prose.children[i];
      for (const c of node.querySelectorAll(".cite")) {
        c.dataset.hue = (c.dataset.n - 1) % 6;
        c.setAttribute("aria-label", `Source ${c.dataset.n}: ${turn.sources[order[c.dataset.n - 1] - 1].title}`);
      }
      if (old) old.replaceWith(node);
      else { if (!done) node.classList.add("in"); prose.append(node); }
    });
    while (prose.children.length > next.length) prose.lastChild.remove();
    blocks = next;
    if (done) finish(src, order);
  }

  function finish(src, order) {
    markClaims(prose);
    blocks = [];
    reply.querySelectorAll(".evidence, .foot").forEach((n) => n.remove());
    if (turn.text) reply.append(evidence(turn, order, prose));
    const foot = el("div", "foot"), copy = el("button", "quiet");
    const label = (name, text) => copy.replaceChildren(icon(name), text);
    label("copy", "Copy"); copy.type = "button";
    copy.onclick = async () => {
      const refs = order.map((o, i) => `[${i + 1}] ${turn.sources[o - 1].title} ${turn.sources[o - 1].url}`);
      const head = shown ? `Verdict: ${sentence(shown)}\n\n` : "";
      try { await navigator.clipboard.writeText(head + src.trim() + (refs.length ? "\n\n" + refs.join("\n") : "")); label("check", "Copied"); }
      catch { label("warning-circle", "Couldn't copy"); }
      setTimeout(() => label("copy", "Copy"), 1600);
    };
    foot.append(el("p", "", turn.meta || "Stopped early"), copy);
    reply.append(foot);
  }

  // Gemini sends text in lumps; let it out evenly, faster when there is more waiting.
  function step() {
    frame = 0;
    const left = turn.text.length - reveal;
    reveal = calm.matches ? turn.text.length : reveal + Math.max(3, Math.ceil(left / 14));
    let part = turn.text.slice(0, reveal);
    if (reveal < turn.text.length) {
      part = part.replace(/\[[^\]\n]*$/, "").replace(/\*+$/, "");
      const line = part.slice(part.lastIndexOf("\n") + 1);
      if ((line.match(/\*\*/g) || []).length % 2) part += "**";
    }
    draw(part, false);
    if (reveal < turn.text.length) frame = requestAnimationFrame(step);
  }

  const view = {
    root,
    status(s) { status = s; live.textContent = s; if (!turn.text) draw("", false); },
    reading() {
      reply.querySelector(".evidence")?.remove();
      if (!turn.sources.length) return;
      const box = el("aside", "evidence reading"), ol = el("ol");
      turn.sources.forEach((s, i) => ol.append(sourceCard({ ...s, text: "" }, i + 1, [])));
      box.append(el("h2", "", "Reading"), ol); reply.append(box);
    },
    restart() {
      cancelAnimationFrame(frame); frame = 0; reveal = 0;
      prose = null; shown = null; blocks = [];
    },
    more() { frame ||= requestAnimationFrame(step); },
    async settle() {
      const start = performance.now();
      while (frame && !document.hidden && performance.now() - start < 1500) await new Promise((r) => setTimeout(r, 30));
      cancelAnimationFrame(frame); frame = 0;
      root.classList.add("fresh"); draw(turn.text, true);
      setTimeout(() => root.classList.remove("fresh"), 2000);
    },
    start() { root.classList.add("fresh"); },
    show() { if (turn.error) view.fail(); else draw(turn.text, true); },
    fail() {
      cancelAnimationFrame(frame); frame = 0;
      const again = el("button", "solid"), note = el("p", "problem");
      again.append(icon("arrow-counter-clockwise"), "Try again"); note.append(icon("warning-circle"), turn.error);
      reply.querySelectorAll(".evidence, .foot").forEach((n) => n.remove());
      again.type = "button";
      again.onclick = () => {
        const chat = [...chats.values()].find((c) => c.turns.includes(turn));
        if (!chat || running.has(chat.id)) return;
        chat.turns = chat.turns.filter((t) => t !== turn);
        root.remove(); ask(turn.ask, turn.mode, chat);
      };
      sheet.replaceChildren(note, again);
    },
  };
  views.set(turn, view);
  return view;
}

const history = (chat) => chat.turns.filter((t) => t.text && !t.error).flatMap((t) => [
  { role: "user", text: t.ask },
  { role: "model", text: t.text.replace(/\[\d+(?:\s*,\s*\d+)*\]/g, "") },
]);
const modelName = (id) => id.replace(/-/g, " ").replace(/\b[a-z]/g, (c) => c.toUpperCase()).replace("Flash Lite", "Flash-Lite");

/* Runs a change to the page as an animated transition where the browser can. */
function glide(change) {
  if (!document.startViewTransition || calm.matches || document.hidden) return void change();
  const t = document.startViewTransition(change);
  t.ready.catch(() => {}); t.finished.catch(() => {});
  return t.updateCallbackDone;
}

async function ask(text, how, chat = chats.get(current)) {
  const fresh = !chat;
  chat ??= { id: newId(), updated: 0, turns: [] };
  const messages = [...history(chat), { role: "user", text }];
  const turn = { mode: how, ask: text, text: "", sources: [], queries: [], meta: "", error: "" };
  const view = turnView(turn), abort = new AbortController();
  chat.turns.push(turn); chat.updated = Date.now();
  chats.set(chat.id, chat); running.set(chat.id, abort);
  save(chat);
  view.start(); view.status("Starting");
  if (fresh) {
    current = chat.id;
    window.history.pushState(null, "", "#" + chat.id);
    await glide(paint);
  } else {
    if (current === chat.id) thread.append(view.root);
    refresh();
    view.root.scrollIntoView({ block: "start", behavior: calm.matches ? "auto" : "smooth" });
  }

  const on = {
    status: (e) => view.status(e.v),
    sources: (e) => { turn.sources = e.v; view.reading(); },
    queries: (e) => { turn.queries = e.v; },
    text: (e) => { turn.text += e.v; view.more(); },
    restart: () => { turn.text = ""; view.restart(); },
    replace: (e) => { turn.final = e.v; },
    error: (e) => { turn.error = e.v; },
    done: (e) => { turn.meta = `${modelName(e.model)} with ${e.via}, ${(e.ms / 1000).toFixed(1)} seconds`; },
  };
  try {
    const res = await fetch("/api/chat", {
      method: "POST", headers: { "content-type": "application/json" },
      body: JSON.stringify({ mode: how, messages }), signal: abort.signal,
    });
    if (!res.ok) throw new Error(res.status === 413 ? "That message is too long. Shorten it and try again." : "The app couldn't handle that message. Try again.");
    const reader = res.body.pipeThrough(new TextDecoderStream()).getReader();
    let rest = "";
    for (;;) {
      const { value, done } = await reader.read();
      if (done) break;
      const lines = (rest + value).split("\n");
      rest = lines.pop();
      for (const line of lines) if (line) { const e = JSON.parse(line); on[e.t]?.(e); }
    }
    if (!turn.meta && !turn.error) turn.error = "The connection closed before the answer finished. Try again.";
  } catch (e) {
    if (e.name === "AbortError") { if (!turn.text) turn.error = "Stopped before an answer arrived."; }
    else turn.error = e instanceof TypeError ? "HEINJI?! isn't running. Start it again, then retry." : e.message;
  }
  if (turn.final) { turn.text = turn.final; delete turn.final; }
  // Keep the text of cited sources only, so saved chats stay small.
  const kept = cited(turn, turn.text).order;
  turn.sources.forEach((s, i) => { if (!kept.includes(i + 1)) delete s.text; });
  running.delete(chat.id);
  chat.updated = Date.now();
  save(chat); refresh();
  if (turn.error) view.fail(); else await view.settle();
  live.textContent = turn.error || "Answer ready";
}

/* History list */
function verdictOf(chat) {
  const t = chat.turns[0], v = t.mode === "check" ? splitVerdict(t.text).verdict : null;
  const tone = TONES[SCALE.indexOf(v)];
  return {
    label: v ? sentence(v) : t.mode === "check" ? "Fact-check" : "Research", tone,
    glyph: t.mode !== "check" ? "books" : { good: "check-circle", fair: "scales", bad: "x-circle" }[tone] ?? "seal-question",
  };
}
function period(time) {
  const day = new Date(); day.setHours(0, 0, 0, 0);
  const days = Math.ceil((day - time) / 864e5);
  return days <= 0 ? "Today" : days === 1 ? "Yesterday" : days < 7 ? "Past week" : "Older";
}
function drawHistory() {
  const box = $("#history"), find = $("#search").value.trim().toLowerCase();
  const list = [...chats.values()]
    .filter((c) => !find || c.turns.some((t) => (t.ask + "\n" + t.text).toLowerCase().includes(find)))
    .sort((a, b) => b.updated - a.updated);
  const out = [];
  let group = "", ul;
  for (const chat of list) {
    const name = period(chat.updated);
    if (name !== group) { group = name; ul = el("ul"); out.push(el("h2", "", name), ul); }
    const li = el("li", "chat" + (chat.id === current ? " on" : "")), a = el("a"), busy = running.has(chat.id);
    const title = chat.turns[0].ask, { label, tone, glyph } = verdictOf(chat);
    a.href = "#" + chat.id;
    if (chat.id === current) a.setAttribute("aria-current", "page");
    const mark = busy ? eyes() : icon(glyph);
    if (busy) mark.classList.add("seeking"); else if (tone) mark.dataset.tone = tone;
    a.append(mark, el("span", "", title), el("span", "sr", busy ? "Working" : label));
    a.title = `${title}\n${busy ? "Working" : label}`;
    const del = el("button");
    del.type = "button"; del.title = "Delete"; del.setAttribute("aria-label", "Delete " + title);
    del.append(icon("trash"));
    del.onclick = () => remove(chat);
    li.append(a, del); ul.append(li);
  }
  if (!out.length) out.push(el("p", "", find ? "No chats match that search." : "Your chats will appear here."));
  box.replaceChildren(...out);
}
function remove(chat) {
  running.get(chat.id)?.abort();
  chats.delete(chat.id); localStorage.removeItem(KEY + chat.id);
  if (current === chat.id) location.hash = ""; else refresh();
  toast("Chat deleted", "Undo", () => { chats.set(chat.id, chat); save(chat); location.hash = chat.id; refresh(); });
}
let toastTimer;
function toast(text, action, run) {
  const box = $("#toast");
  box.replaceChildren(el("span", "", text));
  const b = el("button", "", action || "Dismiss");
  b.type = "button"; b.onclick = () => { box.classList.remove("show"); run?.(); };
  box.append(b); box.classList.add("show");
  clearTimeout(toastTimer); toastTimer = setTimeout(() => box.classList.remove("show"), 7000);
}

function refresh() {
  const m = MODES[mode()], empty = !chats.has(current), busy = running.has(current);
  document.body.classList.toggle("empty", empty);
  document.title = empty ? "HEINJI?!" : `${chats.get(current).turns[0]?.ask.slice(0, 60) ?? "Chat"} | HEINJI?!`;
  $("#lead").textContent = m.lead;
  input.placeholder = empty ? m.placeholder : mode() === "check" ? "Check another claim" : "Ask a follow-up";
  send.replaceChildren(...(busy ? [icon("stop"), "Stop"] : [m.action, icon("arrow-right")]));
  send.classList.toggle("stop", busy);
  drawHistory();
}
function drawExamples() {
  $("#examples").replaceChildren(...MODES[mode()].examples.map((t) => {
    const li = el("li"), b = el("button", "example");
    b.type = "button"; b.append(icon(MODES[mode()] === MODES.check ? "seal-question" : "magnifying-glass"), t); b.onclick = () => ask(t, mode());
    li.append(b); return li;
  }));
}
function paint() {
  const chat = chats.get(current);
  if (chat?.turns.length) form.elements.mode.value = chat.turns.at(-1).mode;
  thread.replaceChildren(...(chat?.turns ?? []).map((t) => {
    const made = views.has(t), v = turnView(t);
    if (!made) v.show();
    return v.root;
  }));
  input.value = drafts.get(current) ?? "";
  refresh(); drawExamples(); grow();
  if (chat?.turns.length > 1) thread.lastElementChild.scrollIntoView(); else stage.scrollTop = 0;
}
function route() {
  const id = location.hash.slice(1), next = chats.has(id) ? id : null;
  if (narrow.matches) side(false);
  if (next === current) return refresh();
  drafts.set(current, input.value);
  current = next;
  glide(paint);
  if (!narrow.matches) input.focus({ preventScroll: true });
}

function side(open) {
  document.body.classList.toggle("closed", !open);
  $("#side").inert = !open;
  const t = $("#toggle"), label = open ? "Hide chats" : "Show chats";
  t.setAttribute("aria-expanded", open); t.setAttribute("aria-label", label); t.title = label;
}
const grow = () => { input.style.height = "auto"; input.style.height = input.scrollHeight + "px"; };

form.addEventListener("submit", (e) => {
  e.preventDefault();
  if (running.has(current)) return running.get(current).abort();
  const text = input.value.trim();
  if (!text) return input.focus();
  input.value = ""; drafts.delete(current); grow(); ask(text, mode());
});
input.addEventListener("input", grow);
input.addEventListener("keydown", (e) => {
  if (e.key === "Enter" && !e.shiftKey && !e.isComposing) { e.preventDefault(); if (!running.has(current)) form.requestSubmit(); }
});
form.addEventListener("change", () => { refresh(); drawExamples(); });
$("#search").addEventListener("input", drawHistory);
$("#toggle").onclick = () => {
  const open = document.body.classList.contains("closed");
  side(open);
  if (!narrow.matches) localStorage.setItem("blue-pencil-side", open ? "open" : "closed");
};
$("#scrim").onclick = () => side(false);
for (const a of document.querySelectorAll('a[href="#"]')) a.addEventListener("click", (e) => {
  if (e.ctrlKey || e.metaKey || e.shiftKey) return;
  e.preventDefault();
  if (location.hash) location.hash = ""; else { if (narrow.matches) side(false); input.focus(); }
});
addEventListener("keydown", (e) => { if (e.key === "Escape" && narrow.matches) side(false); });
addEventListener("hashchange", route);
addEventListener("popstate", route);
narrow.addEventListener("change", () => side(!narrow.matches));
// Another tab changed a chat.
addEventListener("storage", (e) => {
  if (!e.key?.startsWith(KEY)) return;
  const id = e.key.slice(KEY.length);
  if (running.has(id)) return;
  load(id);
  if (id !== current) return refresh();
  if (!chats.has(id)) current = null;
  paint();
});

// On a new chat the big eyes follow the pointer, and drop to the box while you type.
const hero = $(".hero .eyes");
const gaze = (x, y) => { hero.style.setProperty("--x", x + "px"); hero.style.setProperty("--y", y + "px"); };
addEventListener("pointermove", (e) => {
  if (calm.matches || e.pointerType === "touch" || !document.body.classList.contains("empty")) return;
  const b = hero.getBoundingClientRect(), dx = e.clientX - b.x - b.width / 2, dy = e.clientY - b.y - b.height / 2, d = Math.hypot(dx, dy) || 1;
  const reach = Math.min(1, d / 160);
  gaze((dx / d) * 9 * reach, (dy / d) * 7 * reach);
}, { passive: true });
input.addEventListener("input", () => { if (!calm.matches) gaze(input.value.length % 40 / 5 - 4, 7); });

loadAll();
current = chats.has(location.hash.slice(1)) ? location.hash.slice(1) : null;
side(!narrow.matches && localStorage.getItem("blue-pencil-side") !== "closed");
paint();
