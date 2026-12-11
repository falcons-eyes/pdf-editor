import Foundation

extension Shell {
    /// What the Mac's own mirrors (Home.swift) and its dialogs need beyond the shared panel.js, added to its
    /// `__shellKit` without changing the shared script:
    /// - `svgSrc(svg)` and `thumb(img)`: an inline icon or a picture as an image the frame can draw
    /// - the default PDF app guide (`#dflt-body`): numbered steps whose words carry the system's menu names in bold, some
    ///   with a button of their own, read as a `steps` node; its other lines keep their bold (`text` with key `md`)
    static let kitScript = #"""
    (() => {
      const start = () => {
        const K = window.__shellKit; if (!K) return setTimeout(start, 50);
        if (K.mac) return; K.mac = true;
        const { R, T, vis, btn } = K;
        // outside the page there is no currentColor and no CSS variables (some of which are system colour keywords
        // here): write in each shape's computed fill and stroke
        K.svgSrc = (svg) => { try { const c = svg.cloneNode(true); c.setAttribute("xmlns", "http://www.w3.org/2000/svg"); c.setAttribute("color", getComputedStyle(svg).color);
          const src = [...svg.querySelectorAll("*")], dst = [...c.querySelectorAll("*")];
          src.forEach((e, i) => { const k = getComputedStyle(e); for (const a of ["fill", "stroke"]) if (dst[i].hasAttribute(a) && /var\(|currentColor/.test(dst[i].getAttribute(a))) dst[i].setAttribute(a, k[a]); });
          const x = new XMLSerializer().serializeToString(c).replaceAll("currentColor", getComputedStyle(svg).color);
          return "data:image/svg+xml;base64," + btoa(unescape(encodeURIComponent(x))); } catch { return null; } };
        const thumbs = new Map();
        K.thumb = (img) => {
          if (!img || !img.src) return null;
          if (thumbs.has(img.src)) return thumbs.get(img.src);
          if (!img.complete || !img.naturalWidth) return null; // the Library's poll asks again
          try {
            const k = Math.min(1, 160 / Math.max(img.naturalWidth, img.naturalHeight));
            const c = document.createElement("canvas");
            c.width = Math.max(1, Math.round(img.naturalWidth * k)); c.height = Math.max(1, Math.round(img.naturalHeight * k));
            c.getContext("2d").drawImage(img, 0, 0, c.width, c.height);
            const u = c.toDataURL("image/png"); thumbs.set(img.src, u); return u;
          } catch { return null; }
        };
        // an element's words with its bold marked the way the page's own strings mark it ("**bold**", see richNodes):
        // <br> as a space, buttons left out (they are nodes of their own)
        const md = (root) => { let s = ""; for (const n of root.childNodes) {
          if (n.nodeType === 3) s += n.textContent;
          else if (n.tagName === "B" || n.tagName === "STRONG") { const b = T(n); if (b) s += "**" + b + "**"; }
          else if (n.tagName === "BR") s += " ";
          else if (n.nodeType === 1 && n.tagName !== "BUTTON" && !n.classList.contains("sr-only")) s += md(n);
        } return s.replace(/\s+/g, " ").trim(); };
        const walk0 = K.walk;
        const guide = (root) => {
          const out = [];
          for (const el of root.children) {
            if (!vis(el)) continue;
            if (el.tagName === "OL" && el.querySelector("button, b")) out.push({ t: "steps", items: [...el.children].filter(vis).map((li) => ({ t: "step",
              text: md(li), items: [...li.querySelectorAll("button")].filter(vis).map(btn) })) });
            else if (el.querySelector("b") && !el.querySelector("button, input, select, textarea, ol, ul")) {
              out.push({ t: "text", text: md(el), key: "md", hint: el.classList.contains("dflt-note") || el.classList.contains("hint") ? "1" : null });
            } else if (el.querySelector("ol b, ol button")) out.push(...guide(el));
            else out.push(...walk0({ children: [el] }));
          }
          return out;
        };
        K.walk = (root) => root && root.id === "dflt-body" ? guide(root) : walk0(root);
      };
      start();
    })();
    """#
}
