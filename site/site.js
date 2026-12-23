// magnup.com — shared behaviour: language (TR/EN), copy buttons, header, reveal on scroll,
// download list. Each page calls SITE.extend({...english strings...}) once.
"use strict";
(function () {
  const TR = {};
  const EN = { copy: "Copy", copied: "Copied", back: "Home" };
  const TITLES = {
    tr: document.title,
    en: document.documentElement.dataset.titleEn || "Magnup — Your community's conversations, on your own server",
  };
  let lang = "tr";
  let started = false;

  document.querySelectorAll("[data-t]").forEach(el => { TR[el.dataset.t] = el.textContent; });
  document.querySelectorAll("[data-th]").forEach(el => { TR[el.dataset.th] = el.innerHTML; });
  TR.copy = TR.copy || "Kopyala";
  TR.copied = "Kopyalandı";

  function apply(l) {
    lang = l;
    try { localStorage.setItem("magnup.lang", l); } catch (_) {}
    const d = l === "en" ? EN : TR;
    document.documentElement.lang = l;
    document.querySelectorAll("[data-t]").forEach(el => { const v = d[el.dataset.t]; if (v != null) el.textContent = v; });
    document.querySelectorAll("[data-th]").forEach(el => { const v = d[el.dataset.th]; if (v != null) el.innerHTML = v; });
    document.querySelectorAll("[data-lang]").forEach(b => { b.classList.toggle("on", b.dataset.lang === l); b.setAttribute("aria-pressed", String(b.dataset.lang === l)); });
    document.querySelectorAll("[data-aria-en]").forEach(e => { if (!e.dataset.ariaTr) e.dataset.ariaTr = e.getAttribute("aria-label") || ""; e.setAttribute("aria-label", l === "en" ? e.dataset.ariaEn : e.dataset.ariaTr); });
    document.querySelectorAll("img[data-alt-en]").forEach(i => { if (!i.dataset.altTr) i.dataset.altTr = i.alt; i.alt = l === "en" ? i.dataset.altEn : i.dataset.altTr; });
    document.querySelectorAll("a[data-href-en]").forEach(a => { if (!a.dataset.hrefTr) a.dataset.hrefTr = a.getAttribute("href"); a.setAttribute("href", l === "en" ? a.dataset.hrefEn : a.dataset.hrefTr); });
    document.querySelectorAll(".tr-only").forEach(e => e.classList.toggle("hidden", l !== "tr"));
    document.querySelectorAll(".en-only").forEach(e => e.classList.toggle("hidden", l !== "en"));
    document.title = TITLES[l];
    renderDownloads();
  }

  function initialLang() {
    // A page written in one language (/en/privacy, a blog post) opens in that language.
    const fixed = document.documentElement.dataset.pageLang;
    if (fixed === "tr" || fixed === "en") return fixed;
    let saved = null;
    try { saved = localStorage.getItem("magnup.lang"); } catch (_) {}
    if (saved === "tr" || saved === "en") return saved;
    return (navigator.language || "tr").toLowerCase().startsWith("tr") ? "tr" : "en";
  }

  // The TR/EN switch on a page that has a version in the other language goes to that version
  // (data-alt-en / data-alt-tr on <html>, written by build_doc.py).
  function switchTo(l) {
    const alt = document.documentElement.dataset["alt" + (l === "en" ? "En" : "Tr")];
    if (alt && l !== lang) {
      try { localStorage.setItem("magnup.lang", l); } catch (_) {}
      location.href = alt;
      return;
    }
    apply(l);
  }

  // ---- downloads (/download/versions.json is written when the site package is built)
  let dist = null;

  // "magnup-1.2.0-arm64.apk", "magnup_1.10.0_amd64.deb" → [1, 2, 0]; compared as numbers,
  // so 1.10 comes after 1.9 and old packages left on the server are never offered.
  const verOf = n => (n.match(/(\d+)\.(\d+)\.(\d+)/) || []).slice(1).map(Number);
  const cmpVer = (a, b) => { for (let i = 0; i < 3; i++) { const d = (a[i] || 0) - (b[i] || 0); if (d) return d; } return 0; };
  function newest(files) {
    if (!files.length) return [];
    const top = files.map(f => verOf(f.name)).reduce((m, v) => cmpVer(v, m) > 0 ? v : m);
    return files.filter(f => cmpVer(verOf(f.name), top) === 0);
  }
  function renderDownloads() {
    const box = document.getElementById("dl-linux");
    const ver = document.getElementById("ver");
    if (!dist) return;
    if (ver) ver.textContent = "magnupd " + dist.version;
    renderAndroid();
    if (!box) return;
    const debs = newest(dist.files.filter(f => f.name.endsWith(".deb")));
    if (!debs.length) { box.innerHTML = `<span class="meta">${lang === "en" ? "No package yet." : "Henüz paket yok."}</span>`; return; }
    const f = debs[0];
    const mb = (f.size / 1048576).toFixed(1).replace(".", lang === "en" ? "." : ",");
    box.innerHTML = `<a class="btn primary" href="/download/${encodeURIComponent(f.name)}" style="margin-top:6px"><svg class="ic"><use href="#i-download"/></svg>${lang === "en" ? "Download .deb" : ".deb indir"}</a>
      <div class="meta" style="margin-top:10px">${f.name} · ${mb} MB · ${lang === "en" ? "version" : "sürüm"} ${verOf(f.name).join(".") || dist.version}</div>`;
  }

  // Android: most phones are arm64; the other builds are offered as smaller links.
  function renderAndroid() {
    const box = document.getElementById("dl-android");
    if (!box || !dist) return;
    const apks = newest(dist.files.filter(f => f.name.endsWith(".apk")));
    if (!apks.length) { box.innerHTML = `<span class="meta">${lang === "en" ? "Coming soon." : "Yakında."}</span>`; return; }
    const main = apks.find(f => f.name.includes("-arm64")) || apks[0];
    const mb = f => (f.size / 1048576).toFixed(0);
    const label = n => n.includes("arm64") ? "arm64" : n.includes("armv7") ? (lang === "en" ? "older phones (armv7)" : "eski telefonlar (armv7)") : n.includes("x86_64") ? "x86_64" : n;
    const others = apks.filter(f => f !== main).map(f => `<a href="/download/${encodeURIComponent(f.name)}">${label(f.name)}</a> (${mb(f)} MB)`).join(" · ");
    box.innerHTML = `<a class="btn primary" href="/download/${encodeURIComponent(main.name)}" style="margin-top:6px"><svg class="ic"><use href="#i-download"/></svg>${lang === "en" ? "Download APK" : "APK indir"}</a>
      <div class="meta" style="margin-top:10px">${mb(main)} MB · ${lang === "en" ? "version" : "sürüm"} ${verOf(main.name).join(".") || dist.version}${others ? `<br>${lang === "en" ? "Other builds" : "Diğer sürümler"}: ${others}` : ""}</div>`;
  }

  // On a phone, show the Android card first.
  function preferAndroid() {
    if (!/Android/i.test(navigator.userAgent)) return;
    const card = document.getElementById("os-android");
    if (card && card.parentElement) {
      card.parentElement.querySelectorAll(".os.main").forEach(c => c.classList.remove("main"));
      card.parentElement.prepend(card); card.classList.add("main");
    }
  }
  function loadDownloads() {
    // If the list can't be read, the cards keep their link to /download/ (all files).
    fetch("/download/versions.json", { cache: "no-store" }).then(r => r.ok ? r.json() : null).then(d => { if (d) { dist = d; renderDownloads(); } }).catch(() => {});
  }

  function start() {
    if (started) return;
    started = true;
    preferAndroid();
    document.querySelectorAll("[data-lang]").forEach(b => b.addEventListener("click", () => switchTo(b.dataset.lang)));
    document.addEventListener("click", e => {
      const c = e.target.closest("[data-copy]");
      if (!c) return;
      const done = () => {
        const label = c.querySelector("[data-t]");
        if (!label) return;
        label.textContent = (lang === "en" ? EN : TR).copied;
        setTimeout(() => { label.textContent = (lang === "en" ? EN : TR)[label.dataset.t] || label.textContent; }, 1600);
      };
      if (navigator.clipboard) navigator.clipboard.writeText(c.dataset.copy).then(done, done); else done();
    });
    // Phones: the navigation opens from the menu button and closes after a choice.
    const menu = document.getElementById("menu-btn"), nav = document.getElementById("nav");
    if (menu && nav) {
      const close = () => { nav.classList.remove("open"); menu.setAttribute("aria-expanded", "false"); };
      menu.addEventListener("click", () => { const o = nav.classList.toggle("open"); menu.setAttribute("aria-expanded", String(o)); });
      nav.addEventListener("click", e => { if (e.target.closest("a")) close(); });
      document.addEventListener("keydown", e => { if (e.key === "Escape") close(); });
    }
    const top = document.getElementById("top");
    const onScroll = () => top && top.classList.toggle("scrolled", window.scrollY > 6);
    window.addEventListener("scroll", onScroll, { passive: true });
    onScroll();
    if ("IntersectionObserver" in window) {
      const io = new IntersectionObserver(es => es.forEach(e => {
        if (e.isIntersecting) { e.target.classList.add("in"); io.unobserve(e.target); }
      }), { threshold: 0.12, rootMargin: "0px 0px -40px 0px" });
      document.querySelectorAll(".reveal").forEach(el => io.observe(el));
    } else {
      document.querySelectorAll(".reveal").forEach(el => el.classList.add("in"));
    }
    // Tour gallery: a click shows the picture large; Escape, the close button or a click
    // outside it closes it.
    const lb = document.getElementById("lightbox");
    if (lb) {
      const img = lb.querySelector("img"), cap = lb.querySelector("p"), closeBtn = lb.querySelector(".lb-close");
      let opener = null;
      const close = () => { lb.classList.add("hidden"); img.removeAttribute("src"); if (opener) opener.focus(); };
      document.querySelectorAll("[data-full]").forEach(b => b.addEventListener("click", () => {
        opener = b;
        const thumb = b.querySelector("img"), label = b.querySelector("span");
        img.src = b.dataset.full; img.alt = thumb ? thumb.alt : "";
        cap.textContent = label ? label.textContent : "";
        closeBtn.setAttribute("aria-label", lang === "en" ? "Close" : "Kapat");
        lb.classList.remove("hidden"); closeBtn.focus();
      }));
      closeBtn.addEventListener("click", close);
      lb.addEventListener("click", e => { if (e.target === lb) close(); });
      document.addEventListener("keydown", e => { if (e.key === "Escape" && !lb.classList.contains("hidden")) close(); });
    }
    loadDownloads();
    apply(initialLang());
  }

  window.SITE = {
    extend(dict) { Object.assign(EN, dict); start(); },
    lang: () => lang,
  };
})();
