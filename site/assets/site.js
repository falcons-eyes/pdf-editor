// Small enhancements for the home page. Nothing here talks to the network.
// Without this file every mode panel shows, stacked, and every video keeps its native controls.

// Four modes: an ARIA tab set with a roving tabindex. Arrow keys, Home and End move between tabs.
(function () {
  document.querySelectorAll(".modeset[data-tabs]").forEach(function (set) {
    var tabs = Array.prototype.slice.call(set.querySelectorAll('[role="tab"]'));
    if (!tabs.length) return;
    var panels = tabs.map(function (t) { return document.getElementById(t.getAttribute("aria-controls")); });
    if (panels.some(function (p) { return !p; })) return;

    panels.forEach(function (p, i) {
      p.setAttribute("role", "tabpanel");
      p.setAttribute("aria-labelledby", tabs[i].id);
      p.tabIndex = 0;
    });

    function select(i, focus) {
      tabs.forEach(function (t, j) {
        var on = i === j;
        t.setAttribute("aria-selected", on ? "true" : "false");
        t.tabIndex = on ? 0 : -1;
        panels[j].hidden = !on;
      });
      if (focus) tabs[i].focus();
    }

    var start = 0;
    tabs.forEach(function (t, i) { if (t.getAttribute("aria-selected") === "true") start = i; });
    set.classList.add("is-tabs");
    select(start, false);

    tabs.forEach(function (t, i) {
      t.addEventListener("click", function () { select(i, false); });
      t.addEventListener("keydown", function (e) {
        var n = tabs.length, next = null;
        if (e.key === "ArrowRight" || e.key === "ArrowDown") next = (i + 1) % n;
        else if (e.key === "ArrowLeft" || e.key === "ArrowUp") next = (i - 1 + n) % n;
        else if (e.key === "Home") next = 0;
        else if (e.key === "End") next = n - 1;
        if (next === null) return;
        e.preventDefault();
        select(next, true);
      });
    });
  });
})();

// Muted demo loops play while they are on screen, unless the visitor prefers reduced motion.
// A video that comes with a .vtoggle button swaps its native controls for that one play/pause button;
// every other video keeps its controls, so each can always be paused.
(function () {
  var videos = document.querySelectorAll("video[data-autoplay]");
  if (!videos.length) return;
  var reduce = window.matchMedia && window.matchMedia("(prefers-reduced-motion: reduce)").matches;
  var paused = new WeakSet(); // paused by the visitor: scrolling back doesn't restart these

  function play(v) { var p = v.play(); if (p && p.catch) p.catch(function () {}); }

  videos.forEach(function (v) {
    v.addEventListener("pause", function () { if (!v.dataset.auto) paused.add(v); v.dataset.auto = ""; });
    v.addEventListener("play", function () { paused.delete(v); });

    var btn = v.id && document.querySelector('.vtoggle[aria-controls="' + v.id + '"]');
    if (!btn) return;
    function sync() {
      var on = !v.paused && !v.ended;
      btn.dataset.state = on ? "playing" : "paused";
      btn.setAttribute("aria-label", on ? btn.dataset.pause : btn.dataset.play);
    }
    v.removeAttribute("controls");
    v.controls = false;
    btn.hidden = false;
    sync();
    v.addEventListener("play", sync);
    v.addEventListener("pause", sync);
    v.addEventListener("ended", sync);
    btn.addEventListener("click", function () {
      if (v.paused) play(v);
      else v.pause();
    });
  });

  if (reduce || !("IntersectionObserver" in window)) return;
  var io = new IntersectionObserver(function (entries) {
    entries.forEach(function (e) {
      var v = e.target;
      if (e.isIntersecting && e.intersectionRatio >= 0.5) {
        if (!paused.has(v) && v.paused) play(v);
      } else if (!v.paused) {
        v.dataset.auto = "1"; // paused by scrolling away, not by the visitor
        v.pause();
      }
    });
  }, { threshold: [0, 0.5] });
  videos.forEach(function (v) { io.observe(v); });
})();
