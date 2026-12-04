/*
 * Grouped DAG view for jgraphs, shared by the jgraph page (compact) and /jgraph/{id}/dag (full).
 *
 * Jobs at the same depth whose labels differ only in their numbers are drawn as one box with one
 * cell per job, and dagre lays out only the boxes. A graph of thousands of jobs typically becomes
 * a handful of boxes, so layout takes milliseconds instead of hanging the tab. Graphs whose labels
 * don't repeat degrade to one box per job, like a conventional DAG drawing.
 *
 * While the jgraph is live, job states are polled from `statesUrl` and recoloured in place. If the
 * number of jobs changes (a split added jobs), the whole graph is fetched and laid out again. Once
 * the jgraph reaches a terminal state, polling stops for good.
 *
 * Usage: JgraphDag.mount(element, {
 *   url: "/jgraph/<id>/dag.json", statesUrl: "/jgraph/<id>/dag/states.json", compact: true,
 *   legendTarget: (state) => "jobs-" + state.toLowerCase(), // optional: legend links to these ids
 *   fullUrl: "/jgraph/<id>/dag" }) // optional: adds a full-screen button to the graph toolbar
 * Requires the d3 (v7) and dagre (0.8) globals.
 */
(function () {
  "use strict";

  const STATES = ["Blocked", "Ready", "Running", "Succeeded", "Failed"];
  const HEADER_ORDER = [4, 2, 1, 3, 0]; // failed, running, ready, succeeded, blocked
  const PROGRESS_ORDER = [3, 4, 2, 1, 0]; // done (succeeded, failed) on the left, then running, ready, blocked
  const CELL = 10, GAP = 2, PITCH = CELL + GAP, PAD = 12, HEAD = 54;
  const MAX_GROUPS = 400; // above this many boxes, group by depth alone
  const MIN_SHAPE_GROUP = 4; // structurally identical, differently named jobs share a box from this many
  const MAX_LINES = 160; // draw at most this many direct-dependency arrows on hover
  const POLL_ACTIVE_MS = 5000; // Running, Pausing, Failing
  const POLL_PAUSED_MS = 30000; // Paused: nothing should change until someone resumes it
  const TERMINAL = new Set(["Succeeded", "Failed"]); // matches JgraphState::terminal()
  const NS = "http://www.w3.org/2000/svg";
  const fmt = d3.format(",");
  const collator = new Intl.Collator(undefined, { numeric: true });
  const esc = (s) => String(s).replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]);
  const swatch = (s) => `<i class="jd-sw s${s}"></i>`;
  // Toolbar icons: drawn on one 20-unit grid with one stroke weight, centred in the viewBox, so
  // they line up exactly (text glyphs like "+" sit wherever the font puts them).
  const icon = (shapes) => `<svg viewBox="0 0 20 20" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${shapes}</svg>`;
  let mounts = 0;

  // Title for a box of differently named jobs: their shared start and end, e.g. "export_89c25_…".
  function affixTitle(labels) {
    const first = labels[0];
    let pre = first.length, suf = first.length;
    for (const l of labels) {
      let p = 0;
      while (p < pre && p < l.length && l[p] === first[p]) p++;
      pre = p;
      let s = 0;
      while (s < suf && s < l.length && l[l.length - 1 - s] === first[first.length - 1 - s]) s++;
      suf = s;
    }
    suf = Math.min(suf, first.length - pre); // don't let the two overlap
    const title = first.slice(0, pre) + "…" + first.slice(first.length - suf);
    return pre + suf >= 3 ? title : `${fmt(labels.length)} parallel jobs`;
  }

  // ---------- model: depths + grouping ----------
  function build(data) {
    const n = data.nodes.length;
    const id = data.nodes.map((d) => d.id);
    const label = data.nodes.map((d) => d.label);
    const st = data.nodes.map((d) => Math.max(0, STATES.indexOf(d.state)));
    const split = data.nodes.map((d) => !!d.split);
    const pred = Array.from({ length: n }, () => []);
    const succ = Array.from({ length: n }, () => []);
    for (const [a, b] of data.edges) { pred[b].push(a); succ[a].push(b); }

    // Depth = longest path from a root.
    const rank = new Int32Array(n), indeg = pred.map((p) => p.length), topo = [];
    for (let i = 0; i < n; i++) if (!indeg[i]) topo.push(i);
    for (let h = 0; h < topo.length; h++) {
      for (const s of succ[topo[h]]) {
        rank[s] = Math.max(rank[s], rank[topo[h]] + 1);
        if (!--indeg[s]) topo.push(s);
      }
    }

    // Pass 1: jobs at the same depth whose labels differ only in their numbers.
    const tmpl = label.map((l) => l.replace(/\d+/g, "#"));
    const keys = label.map((_, i) => rank[i] + "|" + tmpl[i]);
    // Pass 2: jobs left alone by their label but structurally identical to siblings, i.e. same
    // depth, same dependencies and same dependents, share a box. This catches fan-outs like a split
    // into differently named jobs (a -> {c, d, ..., z} -> b). Small sets keep their named boxes.
    const count = (ks) => ks.reduce((m, k) => m.set(k, (m.get(k) || 0) + 1), new Map());
    const byLabel = count(keys);
    const shape = keys.map((k, i) => byLabel.get(k) > 1 ? null
      : `${rank[i]}|~|${[...pred[i]].sort((a, b) => a - b)}|${[...succ[i]].sort((a, b) => a - b)}`);
    const byShape = count(shape.filter(Boolean));
    shape.forEach((k, i) => { if (k && byShape.get(k) >= MIN_SHAPE_GROUP) keys[i] = k; });
    if (new Set(keys).size > MAX_GROUPS) keys.forEach((_, i) => { keys[i] = rank[i] + "|*"; });

    const byKey = new Map();
    for (let i = 0; i < n; i++) {
      const k = keys[i];
      if (!byKey.has(k)) byKey.set(k, { rank: rank[i], members: [], mixed: k.endsWith("|*"), shaped: k.includes("|~|") });
      byKey.get(k).members.push(i);
    }
    const groups = [...byKey.values()], gid = new Int32Array(n);
    groups.forEach((G, gi) => {
      G.id = "g" + gi;
      G.members.sort((a, b) => collator.compare(label[a], label[b]));
      G.members.forEach((m) => { gid[m] = gi; });
      G.ranges = [];
      if (G.members.length === 1) { G.title = label[G.members[0]]; return; }
      if (G.mixed) { G.title = `Depth ${G.rank} (mixed labels)`; return; }
      if (G.shaped) { G.title = affixTitle(G.members.map((m) => label[m])); return; }
      // Title is the shared template, keeping numbers that are the same for every member.
      const nums = G.members.map((m) => label[m].match(/\d+/g) || []);
      let slot = 0;
      G.title = tmpl[G.members[0]].replace(/#/g, () => {
        const v = nums.map((a) => a[slot]), lo = d3.min(v, Number), hi = d3.max(v, Number);
        slot++;
        if (lo === hi) return v[0];
        G.ranges.push(`${fmt(lo)}–${fmt(hi)}`);
        return "#";
      });
    });

    const ge = new Map();
    for (const [a, b] of data.edges) {
      const k = gid[a] + ">" + gid[b];
      ge.set(k, (ge.get(k) || 0) + 1);
    }
    const gedges = [...ge].map(([k, c]) => { const [a, b] = k.split(">").map(Number); return { a, b, c }; });
    return { n, id, label, st, split, pred, succ, rank, groups, gid, gedges };
  }

  function layout(M, tb) {
    const t0 = performance.now(), g = new dagre.graphlib.Graph();
    g.setGraph({ rankdir: tb ? "TB" : "LR", ranksep: tb ? 70 : 110, nodesep: 32, edgesep: 14, marginx: 24, marginy: 24 });
    g.setDefaultEdgeLabel(() => ({}));
    M.groups.forEach((G) => {
      const n = G.members.length;
      if (n === 1) { G.w = 168; G.h = 46; }
      else {
        // Wide enough for a header with five four-digit counts; otherwise roughly square.
        const d = fmt(n).length, headerW = 2 * PAD + (d + 5) * 6.6 + 5 * (18 + d * 7);
        G.w = Math.max(250, headerW, Math.ceil(Math.sqrt(n * (tb ? 2.4 : 0.8))) * PITCH + 2 * PAD - GAP);
        G.cols = Math.floor((G.w - 2 * PAD + GAP) / PITCH);
        G.h = HEAD + Math.ceil(n / G.cols) * PITCH + PAD - GAP;
      }
      g.setNode(G.id, { width: G.w, height: G.h });
    });
    M.gedges.forEach((e) => g.setEdge(M.groups[e.a].id, M.groups[e.b].id));
    dagre.layout(g);
    M.layoutMs = performance.now() - t0;
    M.gw = g.graph().width; M.gh = g.graph().height;
    M.groups.forEach((G) => { const p = g.node(G.id); G.x = p.x - G.w / 2; G.y = p.y - G.h / 2; });
    M.gedges.forEach((e) => { e.pts = g.edge(M.groups[e.a].id, M.groups[e.b].id).points; });
  }

  // Text is measured after drawing, not estimated, so it can never overflow its box.
  function fitText(el) {
    const full = el.dataset.full, max = +el.dataset.max;
    el.textContent = full;
    if (el.getComputedTextLength() <= max) return;
    let lo = 0, hi = full.length;
    while (lo < hi) {
      const m = (lo + hi + 1) >> 1;
      el.textContent = full.slice(0, m) + "…";
      if (el.getComputedTextLength() <= max) lo = m; else hi = m - 1;
    }
    el.textContent = full.slice(0, lo) + "…";
  }

  function mount(container, opts) {
    const compact = !!opts.compact;
    const jobUrl = opts.jobUrl || ((id) => `/job/${id}`);
    const uid = "jd" + mounts++;
    container.classList.add("jd", compact ? "jd-compact" : "jd-full");
    // The legend starts with placeholder counts so its row has its final height before the data
    // arrives; otherwise the graph frame jumps down when the legend fills in.
    container.innerHTML = `
      <div class="jd-top">
        <div class="jd-legend">${STATES.map((s, k) => `<span>${swatch(k)}${s} <b>–</b></span>`).join("")}</div>
        <div class="jd-progress-text"></div>
      </div>
      <div class="jd-progress">${PROGRESS_ORDER.map((s) => `<i class="s${s}" hidden></i>`).join("")}</div>
      <div class="jd-canvas">
        <svg></svg>
        <div class="jd-zoom">
          <button type="button" class="jd-live" hidden>
            <svg viewBox="0 0 20 20" aria-hidden="true">
              <circle class="jd-live-track" cx="10" cy="10" r="8"/>
              <circle class="jd-live-ring" cx="10" cy="10" r="8"/>
              <circle class="jd-live-dot" cx="10" cy="10" r="3.5"/>
            </svg>
            <span class="jd-live-label"></span><span class="jd-live-sub"></span>
          </button>
          ${opts.fullUrl ? `<a class="jd-tool" href="${esc(opts.fullUrl)}" title="Full screen" aria-label="Full screen">${icon('<path d="M3.5 7.5v-4h4M16.5 7.5v-4h-4M3.5 12.5v4h4M16.5 12.5v4h-4"/>')}</a>` : ""}
          <button type="button" class="jd-tool" data-z="in" title="Zoom in" aria-label="Zoom in">${icon('<path d="M10 4.5v11M4.5 10h11"/>')}</button>
          <button type="button" class="jd-tool" data-z="out" title="Zoom out" aria-label="Zoom out">${icon('<path d="M4.5 10h11"/>')}</button>
          <button type="button" class="jd-tool" data-z="fit" title="Fit to view" aria-label="Fit to view">${icon('<rect x="4.5" y="4.5" width="11" height="11" rx="2"/><circle cx="10" cy="10" r="1.3" fill="currentColor" stroke="none"/>')}</button>
        </div>
        ${compact ? "" : '<div class="jd-info"></div>'}
      </div>
      ${compact ? '<div class="jd-info"></div>' : ""}`;
    const canvas = container.querySelector(".jd-canvas");
    const info = container.querySelector(".jd-info");
    const legend = container.querySelector(".jd-legend");
    const progText = container.querySelector(".jd-progress-text");
    const progBar = [...container.querySelectorAll(".jd-progress > i")];
    const live = container.querySelector(".jd-live");
    const liveRing = live.querySelector(".jd-live-ring");
    const liveLabel = live.querySelector(".jd-live-label");
    const liveSub = live.querySelector(".jd-live-sub");
    const svg = d3.select(canvas.querySelector("svg"));
    const root = svg.append("g");
    const defs = svg.append("defs");
    [["arr", "jd-arrow"], ["arrHi", "jd-arrow-hi"]].forEach(([name, cls]) =>
      defs.append("marker").attr("id", uid + name).attr("viewBox", "0 0 10 10")
        .attr("refX", 9).attr("refY", 5).attr("markerUnits", "userSpaceOnUse")
        .attr("markerWidth", 11).attr("markerHeight", 11).attr("orient", "auto")
        .append("path").attr("class", cls).attr("d", "M1 1L9 5L1 9z"));
    const gE = root.append("g"), gN = root.append("g"), gO = root.append("g");

    // userMoved: the viewer has panned or zoomed, so a re-layout after a split keeps their view.
    let userMoved = false;
    const zoom = d3.zoom().scaleExtent([0.02, 8]).on("zoom", (e) => {
      root.attr("transform", e.transform);
      if (e.sourceEvent) userMoved = true;
    });
    // In the compact view the wheel scrolls the page; zoom with ctrl/⌘ + wheel, pinch, or the buttons.
    if (compact) zoom.filter((e) => !e.button && (e.type === "wheel" ? e.ctrlKey || e.metaKey : !e.ctrlKey));
    svg.call(zoom).on("dblclick.zoom", null);

    let M = null, els = [], focusI = -1, focusG = -1, lit = [], tb = null;

    function message(text) {
      let p = canvas.querySelector(".jd-msg");
      if (!text) { if (p) p.remove(); return; }
      if (!p) { p = document.createElement("p"); p.className = "jd-msg"; canvas.appendChild(p); }
      p.textContent = text;
    }

    function render() {
      gE.selectAll("*").remove(); gN.selectAll("*").remove(); gO.selectAll("*").remove();
      const line = d3.line().curve(d3.curveBasis);
      M.gedges.forEach((e) => {
        e.el = gE.append("path").attr("class", "jd-gedge").attr("d", line(e.pts.map((p) => [p.x, p.y])))
          .attr("stroke-width", 1.2 + Math.log2(e.c) * 0.28).attr("marker-end", `url(#${uid}arr)`).node();
        if (e.c > 1) {
          const p = e.pts[Math.floor(e.pts.length / 2)], txt = fmt(e.c), w = txt.length * 6.4 + 12;
          const pill = gE.append("g").attr("class", "jd-pill").attr("transform", `translate(${p.x - w / 2},${p.y - 9})`);
          pill.append("title").text(`${txt} dependencies`);
          pill.append("rect").attr("width", w).attr("height", 18);
          pill.append("text").attr("x", w / 2).attr("y", 12.5).attr("text-anchor", "middle").text(txt);
        }
      });
      els = new Array(M.n); M.cx = new Float64Array(M.n); M.cy = new Float64Array(M.n);
      M.groups.forEach((G, gi) => {
        const grp = gN.append("g").attr("transform", `translate(${G.x},${G.y})`);
        if (G.members.length === 1) {
          // A single job is drawn as a box of one, laid out like a box header: its label as the
          // title, then its state as a square and a word. The state class sits on the group, so
          // the square (and the highlight) follow state changes.
          const i = G.members[0];
          grp.attr("class", `jd-single s${M.st[i]}`);
          els[i] = grp.node();
          grp.append("rect").attr("class", "jd-box").attr("width", G.w).attr("height", G.h).attr("data-i", i);
          grp.append("text").attr("class", "jd-gtitle").attr("x", PAD).attr("y", 20)
            .attr("data-full", M.label[i]).attr("data-max", G.w - 2 * PAD);
          grp.append("rect").attr("class", "jd-bsq").attr("x", PAD).attr("y", 26.5).attr("width", 8).attr("height", 8);
          G.stateText = grp.append("text").attr("class", "jd-gsub").attr("x", PAD + 12).attr("y", 35).text(STATES[M.st[i]]).node();
          M.cx[i] = G.x + G.w / 2; M.cy[i] = G.y + G.h / 2;
          return;
        }
        grp.append("rect").attr("class", "jd-gbox").attr("width", G.w).attr("height", G.h).attr("data-g", gi);
        grp.append("text").attr("class", "jd-gtitle").attr("x", PAD).attr("y", 20).attr("data-full", G.title).attr("data-max", G.w - 2 * PAD);
        G.chips = grp.append("g").node();
        G.bar = STATES.map((_, s) => grp.append("rect").attr("class", `jd-bar s${s}`).attr("y", 41).attr("height", 4).node());
        G.members.forEach((i, k) => {
          const x = PAD + (k % G.cols) * PITCH, y = HEAD + Math.floor(k / G.cols) * PITCH;
          els[i] = grp.append("rect").attr("class", `jd-cell s${M.st[i]}`).attr("x", x).attr("y", y)
            .attr("width", CELL).attr("height", CELL).attr("data-i", i).node();
          M.cx[i] = G.x + x + CELL / 2; M.cy[i] = G.y + y + CELL / 2;
        });
      });
      drawHeaders();
    }

    // Box titles, single-job labels and the per-state counts and bar in each box header.
    function drawHeaders() {
      gN.node().querySelectorAll("text[data-full]").forEach(fitText);
      M.groups.forEach((G) => { if (G.chips) updateGroup(G); });
    }
    function updateGroup(G) {
      G.counts = [0, 0, 0, 0, 0];
      G.members.forEach((i) => G.counts[M.st[i]]++);
      let bx = PAD;
      const bw = G.w - 2 * PAD;
      HEADER_ORDER.forEach((s) => {
        const w = (G.counts[s] / G.members.length) * bw;
        G.bar[s].setAttribute("x", bx);
        G.bar[s].setAttribute("width", Math.max(0, w - (w > 2 ? 1 : 0)));
        bx += w;
      });
      const row = G.chips, avail = G.w - 2 * PAD;
      row.replaceChildren();
      const add = (tag, attrs, txt) => {
        const e = document.createElementNS(NS, tag);
        for (const k in attrs) e.setAttribute(k, attrs[k]);
        if (txt != null) e.textContent = txt;
        row.appendChild(e);
        return e;
      };
      let x = add("text", { class: "jd-gsub", x: 0, y: 0 }, `${fmt(G.members.length)} jobs`).getComputedTextLength() + 12;
      HEADER_ORDER.filter((s) => G.counts[s]).forEach((s) => {
        add("rect", { class: `jd-sq s${s}`, x, y: -8.5, width: 8, height: 8 });
        const t = add("text", { class: "jd-chip", x: x + 11, y: 0 }, fmt(G.counts[s]));
        const title = document.createElementNS(NS, "title");
        title.textContent = `${fmt(G.counts[s])} ${STATES[s].toLowerCase()}`;
        t.appendChild(title);
        x += 11 + t.getComputedTextLength() + 10;
      });
      const w = x - 10, k = w > avail ? avail / w : 1;
      row.setAttribute("transform", `translate(${PAD},35) scale(${k})`);
    }

    // Briefly highlight a job that just changed state or just appeared, so updates are noticeable.
    function flash(i) {
      const el = els[i];
      el.classList.remove("jd-flash");
      void el.getBoundingClientRect(); // restart the animation if it's already running
      el.classList.add("jd-flash");
      setTimeout(() => el.classList.remove("jd-flash"), 1600);
    }

    // Recolour jobs whose state changed, then refresh the headers, legend and info they feed.
    function applyStates(names) {
      const touched = new Set();
      names.forEach((name, i) => {
        const s = Math.max(0, STATES.indexOf(name));
        if (s === M.st[i]) return;
        els[i].classList.replace("s" + M.st[i], "s" + s);
        M.st[i] = s;
        touched.add(M.gid[i]);
        flash(i);
      });
      if (!touched.size) return;
      touched.forEach((gi) => {
        const G = M.groups[gi];
        if (G.chips) updateGroup(G);
        else G.stateText.textContent = STATES[M.st[G.members[0]]];
      });
      drawLegend();
      if (focusI >= 0) focusJob(focusI);
      else if (focusG >= 0) showGroup(focusG);
    }

    function drawLegend() {
      const total = [0, 0, 0, 0, 0];
      M.st.forEach((s) => total[s]++);
      // With legendTarget, a state links to the element with that id (e.g. its section of the page's
      // jobs table), but only when that element exists.
      legend.innerHTML = STATES.map((s, k) => {
        const body = `${swatch(k)}${s} <b>${fmt(total[k])}</b>`;
        const target = opts.legendTarget && opts.legendTarget(s);
        return target && document.getElementById(target) ? `<a href="#${esc(target)}">${body}</a>` : `<span>${body}</span>`;
      }).join("");
    }

    // ---------- overall progress and ETA ----------
    const dur = (s) => {
      if (s < 60) return `${Math.max(1, Math.round(s))} s`;
      const m = Math.round(s / 60);
      return m < 60 ? `${m} min` : `${Math.floor(m / 60)} h ${m % 60} min`;
    };
    function drawProgress() {
      const c = [0, 0, 0, 0, 0];
      M.st.forEach((s) => c[s]++);
      const total = M.n, done = c[3] + c[4];
      progBar.forEach((el, k) => {
        const n = c[PROGRESS_ORDER[k]];
        el.hidden = !n;
        el.style.flexGrow = n;
      });

      // Same percentage as the jgraph list's progress bar (JgraphProgress::progress).
      const failingState = jgraphState === "Failing" || jgraphState === "Failed";
      const pct = jgraphState === "Succeeded" ? 100 : Math.floor(((failingState ? done : c[3]) / total) * 100);

      // The ETA projects recent throughput (jobs finished in the last few minutes) over the jobs
      // left. It's only shown while Running: a failing jgraph's blocked jobs never run. Until every
      // split job has finished the total can still grow, so it's a lower bound.
      let detail, tip = "";
      const t = timing;
      if (jgraphState === "Succeeded") detail = t ? `done in ${dur(t.elapsed_s)}` : "done";
      else if (jgraphState === "Failed") detail = t ? `failed after ${dur(t.elapsed_s)}` : "failed";
      else if (jgraphState !== "Running") detail = String(jgraphState || "").toLowerCase();
      else if (!t) detail = "not started";
      else if (t.recent_done >= 3 && total > done) {
        const perSec = t.recent_done / t.window_s, eta = (total - done) / perSec;
        const splitsPending = M.split.some((sp, i) => sp && M.st[i] !== 3 && M.st[i] !== 4);
        detail = `${splitsPending ? "at least " : ""}~${dur(Math.max(eta, 60))} left`;
        tip = `Estimated from ${fmt(t.recent_done)} jobs finished in the last ${dur(t.window_s)} ` +
          `(${(perSec * 60).toFixed(1)} per minute).` +
          (splitsPending ? " Split jobs still to finish may add more jobs, so this is a lower bound." : "");
      } else detail = `${dur(t.elapsed_s)} elapsed`;
      progText.innerHTML = `<b>${pct}%</b>${detail ? ` · ${esc(detail)}` : ""}`;
      progText.title = tip;
    }

    // ---------- focus ----------
    function walk(start, next) {
      const seen = new Set([start]), q = [start];
      for (let h = 0; h < q.length; h++) for (const x of next[q[h]]) if (!seen.has(x)) { seen.add(x); q.push(x); }
      seen.delete(start);
      return seen;
    }
    // Where a dependency arrow meets a job: just off a cell's centre, or on a single-job box's edge.
    function anchor(i, tx, ty) {
      const G = M.groups[M.gid[i]], dx = tx - M.cx[i], dy = ty - M.cy[i], d = Math.hypot(dx, dy) || 1;
      if (G.members.length > 1) return [M.cx[i] + (dx / d) * 5, M.cy[i] + (dy / d) * 5];
      const k = Math.min(G.w / 2 / Math.abs(dx || 1e-9), G.h / 2 / Math.abs(dy || 1e-9), 1);
      return [M.cx[i] + dx * k, M.cy[i] + dy * k];
    }
    function clearFocus() {
      if (!M) return;
      lit.forEach((i) => els[i].classList.remove("on", "me"));
      lit = [];
      root.classed("jd-focusing", false);
      gO.selectAll("*").remove();
      M.gedges.forEach((e) => e.el.classList.remove("hot"));
      focusI = focusG = -1;
    }
    function focusJob(i) {
      clearFocus();
      focusI = i;
      const up = walk(i, M.pred), down = walk(i, M.succ);
      lit = [i, ...up, ...down];
      lit.forEach((j) => els[j].classList.add("on"));
      els[i].classList.add("me");
      root.classed("jd-focusing", true);
      const links = [...M.pred[i].map((p) => [p, i, "in"]), ...M.succ[i].map((s) => [i, s, "out"])];
      if (links.length <= MAX_LINES) {
        links.forEach(([a, b, cls]) => {
          const [x1, y1] = anchor(a, M.cx[b], M.cy[b]), [x2, y2] = anchor(b, M.cx[a], M.cy[a]);
          const mx = (x1 + x2) / 2 - (y2 - y1) * 0.12, my = (y1 + y2) / 2 + (x2 - x1) * 0.12;
          gO.append("path").attr("class", "jd-dep " + cls).attr("d", `M${x1},${y1}Q${mx},${my} ${x2},${y2}`)
            .attr("marker-end", `url(#${uid}arrHi)`);
        });
      }
      showJob(i, up.size, down.size, links.length > MAX_LINES);
    }
    function focusGroup(gi) {
      clearFocus();
      focusG = gi;
      M.gedges.forEach((e) => e.el.classList.toggle("hot", e.a === gi || e.b === gi));
      showGroup(gi);
    }
    function unfocus() {
      if (focusI >= 0 || focusG >= 0) { clearFocus(); showDefault(); }
    }

    // ---------- info panel (full) / info line (compact) ----------
    function list(ids) {
      const items = ids.slice(0, 6).map((j) => `<li>${swatch(M.st[j])} ${esc(M.label[j])}</li>`).join("");
      return `<ul>${items}${ids.length > 6 ? `<li>…and ${fmt(ids.length - 6)} more</li>` : ""}</ul>`;
    }
    function showJob(i, up, down, capped) {
      const s = M.st[i];
      if (compact) {
        info.innerHTML = `${swatch(s)} <b>${esc(M.label[i])}</b> · ${STATES[s]} · depends on ${fmt(M.pred[i].length)}, needed by ${fmt(M.succ[i].length)} · ${fmt(up)} upstream, ${fmt(down)} downstream`;
        return;
      }
      info.innerHTML = `<h2>${esc(M.label[i])}</h2>
        <p>${swatch(s)} <b>${STATES[s]}</b> · depth ${M.rank[i]} · ${fmt(up)} upstream, ${fmt(down)} downstream</p>
        ${capped ? "<p>Too many direct dependencies to draw; affected jobs are highlighted instead.</p>" : ""}
        <p><b>Depends on (${fmt(M.pred[i].length)})</b></p>${M.pred[i].length ? list(M.pred[i]) : "<p>Nothing, this is a root job.</p>"}
        <p><b>Needed by (${fmt(M.succ[i].length)})</b></p>${M.succ[i].length ? list(M.succ[i]) : "<p>Nothing, this is a final job.</p>"}
        <p>Click to open the job.</p>`;
    }
    function showGroup(gi) {
      const G = M.groups[gi];
      const counts = HEADER_ORDER.filter((s) => G.counts[s]).map((s) => `${swatch(s)} ${fmt(G.counts[s])} ${STATES[s].toLowerCase()}`).join(" &nbsp;");
      const span = G.ranges.length ? ` · # spans ${G.ranges.join(", ")}` : "";
      const why = G.shaped ? " with the same dependencies and dependents" : "";
      if (compact) {
        info.innerHTML = `<b>${esc(G.title)}</b> · ${fmt(G.members.length)} jobs${why} at depth ${G.rank}${span} · ${counts}`;
        return;
      }
      const ins = M.gedges.filter((e) => e.b === gi), outs = M.gedges.filter((e) => e.a === gi);
      const deps = (es, side) => es.map((e) => `<li>${esc(M.groups[e[side]].title)}: ${fmt(e.c)} dependencies</li>`).join("") || "<li>nothing</li>";
      info.innerHTML = `<h2>${esc(G.title)}</h2>
        <p>${fmt(G.members.length)} jobs${why} at depth ${G.rank}${span}</p>
        <p>${counts}</p>
        <p><b>Fed by</b></p><ul>${deps(ins, "a")}</ul>
        <p><b>Feeds</b></p><ul>${deps(outs, "b")}</ul>`;
    }
    function showDefault() {
      const hint = "Hover a job to trace its dependencies; click to open it.";
      info.innerHTML = compact ? hint
        : `<h2>${fmt(M.n)} jobs in ${fmt(M.groups.length)} boxes</h2>
           <p>Jobs at the same depth share a box, one cell per job, when their labels differ only by numbers or when they have exactly the same dependencies and dependents. ${hint}</p>`;
    }

    // Resolve the pointer to a job or a box. Anywhere in a box's cell grid (gaps and padding
    // included) snaps to the nearest cell, so moving across the grid never drops focus.
    function hit(e) {
      const t = e.target;
      if (!t.dataset) return null;
      if (t.dataset.i !== undefined) return { i: +t.dataset.i };
      if (t.dataset.g === undefined) return null;
      const gi = +t.dataset.g, G = M.groups[gi];
      const [px, py] = d3.pointer(e, root.node()), lx = px - G.x, ly = py - G.y;
      if (ly < HEAD - 6) return { g: gi };
      const n = G.members.length, rows = Math.ceil(n / G.cols);
      const col = Math.max(0, Math.min(G.cols - 1, Math.floor((lx - PAD + GAP / 2) / PITCH)));
      let row = Math.max(0, Math.min(rows - 1, Math.floor((ly - HEAD + GAP / 2) / PITCH)));
      if (row * G.cols + col >= n) row--;
      return { i: G.members[row * G.cols + col] };
    }
    svg.on("mousemove", (e) => {
      if (!M) return;
      const h = hit(e);
      if (!h) unfocus();
      else if (h.i !== undefined) { if (h.i !== focusI) focusJob(h.i); }
      else if (h.g !== focusG) focusGroup(h.g);
    }).on("mouseleave", () => { if (M) unfocus(); })
      .on("click", (e) => {
        if (!M) return;
        const h = hit(e);
        if (!h || h.i === undefined) return;
        const url = jobUrl(M.id[h.i]);
        if (e.metaKey || e.ctrlKey) window.open(url, "_blank");
        else window.location.href = url;
      });

    // ---------- view ----------
    function fit(animate) {
      const W = canvas.clientWidth, H = canvas.clientHeight;
      if (!W || !H) return;
      const s = Math.min(W / M.gw, H / M.gh, 1.6) * 0.94;
      const t = d3.zoomIdentity.translate((W - M.gw * s) / 2, (H - M.gh * s) / 2).scale(s);
      (animate ? svg.transition().duration(250) : svg).call(zoom.transform, t);
      userMoved = false;
    }
    function relayout(keepView) {
      // The full view flows top-to-bottom when its area is portrait (phones); compact is always left-to-right.
      tb = !compact && canvas.clientWidth / canvas.clientHeight < 0.9;
      layout(M, tb);
      render();
      if (!keepView) fit(false);
    }
    container.querySelector(".jd-zoom").addEventListener("click", (e) => {
      const z = e.target.closest("[data-z]")?.dataset.z;
      if (!M || !z) return;
      if (z === "fit") fit(true);
      else { svg.transition().duration(200).call(zoom.scaleBy, z === "in" ? 1.5 : 1 / 1.5); userMoved = true; }
    });
    new ResizeObserver(() => {
      if (!M) return;
      const nowTb = !compact && canvas.clientWidth / canvas.clientHeight < 0.9;
      if (nowTb !== tb) { clearFocus(); relayout(false); showDefault(); } else fit(false);
    }).observe(canvas);

    // ---------- loading and live updates ----------
    let jgraphState = null, timer = 0, inflight = false, gone = false, failing = false, timing = null;
    let lastUpdated = null, nextAt = 0, ticker = 0;

    // The status pill: what the view is doing, and a ring that fills up until the next update.
    const LIVE_TEXT = {
      live: ["Live", "Updates every 5s while the jgraph is running."],
      paused: ["Paused", "The jgraph is paused; checking for changes every 30s."],
      error: ["Reconnecting", "Couldn't reach the server; retrying."],
      finished: ["Finished", "This jgraph has finished, so the graph no longer changes."],
      gone: ["Deleted", "This jgraph no longer exists."],
    };
    function setLive(mode, ms) {
      if (!opts.statesUrl) return;
      live.hidden = false;
      live.dataset.mode = mode;
      delete live.dataset.busy;
      liveLabel.textContent = LIVE_TEXT[mode][0];
      const at = lastUpdated ? ` Last updated ${lastUpdated.toLocaleTimeString()}.` : "";
      live.title = LIVE_TEXT[mode][1] + at + (mode === "gone" ? "" : " Click to update now.");
      clearInterval(ticker);
      ticker = 0;
      liveSub.textContent = "";
      liveRing.style.animation = "none";
      if (ms) {
        void liveRing.getBoundingClientRect(); // restart the countdown animation
        liveRing.style.animation = `jd-countdown ${ms}ms linear forwards`;
        nextAt = Date.now() + ms;
        const tick = () => { liveSub.textContent = `next in ${Math.max(1, Math.ceil((nextAt - Date.now()) / 1000))}s`; };
        tick();
        ticker = setInterval(tick, 1000);
      }
    }
    function setBusy() {
      clearInterval(ticker);
      ticker = 0;
      live.dataset.busy = "";
      liveRing.style.animation = "none";
      liveSub.textContent = "updating…";
    }

    async function fetchJson(url) {
      const r = await fetch(url, { cache: "no-store" });
      if (r.status === 404) { gone = true; throw new Error("this jgraph no longer exists"); }
      if (!r.ok) throw new Error(`HTTP ${r.status}`);
      return r.json();
    }
    // Fetch the whole graph and lay it out. On a refresh (after a split), keep the viewer's pan and zoom.
    async function load(refresh) {
      const data = await fetchJson(opts.url);
      jgraphState = data.jgraph_state;
      timing = data.timing;
      clearFocus();
      lastUpdated = new Date();
      if (!data.nodes.length) { message("This jgraph has no jobs yet."); return; }
      message(null);
      const before = refresh && M ? new Set(M.id) : null;
      M = build(data);
      drawLegend();
      drawProgress();
      relayout(refresh && userMoved);
      showDefault();
      // After a split, highlight the jobs it added.
      if (before) M.id.forEach((id, i) => { if (!before.has(id)) flash(i); });
    }
    function schedule() {
      clearTimeout(timer);
      timer = 0;
      if (!opts.statesUrl) return;
      if (gone) return setLive("gone");
      if (TERMINAL.has(jgraphState)) return setLive("finished");
      if (document.hidden) return;
      const ms = jgraphState === "Paused" ? POLL_PAUSED_MS : POLL_ACTIVE_MS;
      timer = setTimeout(poll, ms);
      setLive(failing ? "error" : jgraphState === "Paused" ? "paused" : "live", ms);
    }
    async function poll() {
      timer = 0;
      if (inflight) return;
      inflight = true;
      setBusy();
      try {
        const d = await fetchJson(opts.statesUrl);
        jgraphState = d.jgraph_state;
        timing = d.timing;
        // Splits only ever add jobs, so a different count means the structure changed.
        if (d.states.length !== (M ? M.n : 0)) await load(true);
        else if (M) applyStates(d.states);
        if (M) drawProgress();
        lastUpdated = new Date();
        failing = false;
      } catch (err) {
        if (gone) message("This jgraph no longer exists.");
        else failing = true; // transient; retry on the next tick
      } finally {
        inflight = false;
        schedule();
      }
    }
    // Clicking the pill updates right away (also once more after the jgraph has finished).
    live.addEventListener("click", () => {
      if (gone || inflight) return;
      clearTimeout(timer);
      timer = 0;
      poll();
    });

    // Don't poll from a hidden tab; catch up as soon as it's visible again.
    document.addEventListener("visibilitychange", () => {
      if (document.hidden) { clearTimeout(timer); timer = 0; }
      else if (!timer && !inflight && !gone && opts.statesUrl && !TERMINAL.has(jgraphState)) poll();
    });

    // Legend links depend on elements further down the page; redraw once they've all been parsed.
    if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", () => { if (M) drawLegend(); });

    load(false)
      .then(() => {
        if (document.fonts) document.fonts.ready.then(() => { if (M) drawHeaders(); });
        schedule();
      })
      .catch((err) => {
        message(`Could not load the graph (${err.message}).`);
        if (gone) setLive("gone");
      });
  }

  window.JgraphDag = { mount };
})();
