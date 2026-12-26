// The search over all manuals, and the contents list on small screens. The pages work without it.
"use strict";
(() => {
  const up = document.currentScript.dataset.up;
  const form = document.querySelector("form");
  const input = form.querySelector("input");
  const box = document.getElementById("found");
  const book = document.querySelector(".book");
  const MOST = 60;

  const contents = document.querySelector(".book > nav details");
  if (contents && matchMedia("(max-width: 56rem)").matches) contents.open = false;
  const here = document.querySelector("nav li a[aria-current]");
  if (here && contents.scrollHeight > contents.clientHeight) {
    contents.scrollTop = here.offsetTop - contents.clientHeight / 3;
  }

  // The words of every page, fetched when a search begins.
  let words;
  const load = () => words ??= new Promise((done, failed) => {
    const s = document.createElement("script");
    s.src = up + "words.js";
    s.onload = () => done(window.MANUALS.flatMap(([page, manual, title, parts]) =>
      parts.map(([id, head, text, names]) => ({
        href: up + page + (id && "#" + id),
        head: head || title,
        where: [...new Set([manual, title])].filter(x => x !== (head || title)).join(", "),
        // The manual a reader is in comes first among equals.
        near: location.pathname.includes("/" + page.split("/")[0] + "/"),
        // Tables there that begin with a class's member are about something else, such as
        // what replaces it.
        language: /-language\//.test(page),
        text,
        names: names.split(" "),
        low: text.toLowerCase(),
        lowHead: (head || title).toLowerCase(),
      }))));
    s.onerror = () => { words = undefined; failed(); };
    document.head.append(s);
  });

  // How well a section fits: less is better, undefined if a word is missing.
  const score = (s, want, whole) => {
    let n = 0;
    for (const w of want) {
      const head = s.lowHead.includes(w);
      if (!head && !s.low.includes(w)) return undefined;
      if (!head) n += 10;
    }
    const name = s.lowHead.replace(/\(\)$/, "");
    if (name === whole) n -= 20;
    else if (s.names.includes(whole)) n -= s.language ? 9 : 15;
    else if (name.split(/[^\w$.]+/).includes(whole)) n -= 8;
    else if (s.low.includes(whole)) n -= 3;
    return n - (s.near ? 1 : 0);
  };

  const marked = (to, text, want) => {
    const low = text.toLowerCase();
    // (Only if places in both are the same.)
    const same = low.length === text.length;
    for (let i = 0; i < text.length;) {
      let at = -1, long = 0;
      for (const w of same ? want : []) {
        const k = low.indexOf(w, i);
        if (k >= 0 && (at < 0 || k < at || k === at && w.length > long)) { at = k; long = w.length; }
      }
      if (at < 0) { to.append(text.slice(i)); break; }
      to.append(text.slice(i, at));
      const m = document.createElement("mark");
      m.textContent = text.slice(at, at + long);
      to.append(m);
      i = at + long;
    }
  };

  const snippet = (s, want, whole) => {
    // Where it is explained, if it is: `name(` rather than the first mention.
    let at = s.names.includes(whole) ? s.low.indexOf(whole + "(") : -1;
    if (at < 0) at = s.low.indexOf(whole);
    if (at < 0) at = Math.min(...want.map(w => s.low.indexOf(w)).filter(k => k >= 0), s.text.length);
    if (at === s.text.length) at = 0;
    let from = Math.max(0, at - 50);
    if (from > 0) from = Math.min(at, s.text.indexOf(" ", from) + 1 || at);
    let to = Math.min(s.text.length, from + 170);
    if (to < s.text.length) to = Math.max(at + 1, s.text.lastIndexOf(" ", to));
    return (from ? "… " : "") + s.text.slice(from, to) + (to < s.text.length ? " …" : "");
  };

  const say = text => {
    const p = document.createElement("p");
    p.textContent = text;
    p.setAttribute("role", "status");
    box.replaceChildren(p);
  };

  const close = () => { box.hidden = true; book.inert = false; };

  const search = async () => {
    const whole = input.value.trim().toLowerCase().replace(/\(\)$/, "");
    if (!whole) return close();
    box.style.top = document.querySelector("header").getBoundingClientRect().bottom + "px";
    box.hidden = false;
    book.inert = true;
    let all;
    try {
      if (!words) say("Searching...");
      all = await load();
    } catch {
      return say("The search index couldn't be loaded. Check the connection and type again.");
    }
    // Something else was typed meanwhile.
    if (whole !== input.value.trim().toLowerCase().replace(/\(\)$/, "")) return;
    const want = [...new Set(whole.split(/\s+/))];
    const hits = all.map((s, i) => [score(s, want, whole), i, s])
      .filter(h => h[0] !== undefined)
      .sort((a, b) => a[0] - b[0] || a[1] - b[1]);
    if (!hits.length) return say(`Nothing in the manuals has "${input.value.trim()}". Try fewer words.`);
    say(hits.length > MOST ? `The first ${MOST} of ${hits.length} sections` : hits.length === 1 ? "1 section" : `${hits.length} sections`);
    const list = document.createElement("ol");
    for (const [, , s] of hits.slice(0, MOST)) {
      const li = document.createElement("li"), a = document.createElement("a");
      const b = document.createElement("b"), small = document.createElement("small"), span = document.createElement("span");
      a.href = s.href;
      marked(b, s.head, want);
      small.textContent = s.where;
      marked(span, snippet(s, want, whole), want);
      a.append(b, " ", small, span);
      li.append(a);
      list.append(li);
    }
    box.append(list);
    box.scrollTop = 0;
  };

  form.hidden = false;
  form.addEventListener("submit", e => {
    e.preventDefault();
    box.querySelector("a")?.click();
  });
  input.addEventListener("input", search);
  input.addEventListener("focus", () => { load().catch(() => {}); });
  // A result on this same page.
  box.addEventListener("click", e => { if (e.target.closest("a")) { input.value = ""; close(); } });
  document.addEventListener("keydown", e => {
    const typing = e.target.closest?.("input, textarea");
    if (e.key === "/" && !typing && !e.ctrlKey && !e.metaKey && !e.altKey) {
      e.preventDefault();
      input.focus();
    } else if (e.key === "Escape" && !box.hidden) {
      input.value = "";
      close();
      input.focus();
    }
  });
  // Coming back to a page the browser kept, with its search still typed in.
  if (input.value) search();
})();
