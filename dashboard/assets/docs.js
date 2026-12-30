// Shows one article at a time and searches in all of them. Without this file,
// everything is on the page, one article after the other.
"use strict";
{
  const get = (id) => document.getElementById(id);
  document.documentElement.classList.add("js");
  const articles = [...document.querySelectorAll("article")];
  const links = [...document.querySelectorAll("#contents a")];
  const results = get("results");
  const field = get("q");
  const contents = get("contents");
  const MOST = 60;

  /// Without accents nor capitals, letter for letter.
  const simple = (text) => [...text].map((c) => c.normalize("NFD")[0].toLowerCase()).join("");

  // What can be found: each line of a table, item, paragraph, example and title.
  const blocks = articles.flatMap((article) => {
    let part = "";
    return [...article.querySelectorAll("h2, h3, h4, p, li, pre, tbody tr")].map((element) => {
      if (/^H[34]$/.test(element.tagName)) part = element.textContent;
      const cells = element.tagName === "TR" ? [...element.cells].map((c) => c.textContent).filter(Boolean) : [element.textContent];
      const text = cells.join(" · ").replace(/\s+/g, " ");
      const title = /^H/.test(element.tagName);
      const place = title ? article.dataset.title : [article.dataset.title, part].filter(Boolean).join(", ");
      return { element, article, text, simple: simple(text), first: simple(cells[0]), title, place };
    });
  });

  let lit = null;
  function light(element) {
    lit?.classList.remove("found");
    lit = element;
    lit?.classList.add("found");
  }

  function show(article) {
    results.hidden = true;
    for (const a of articles) a.hidden = a !== article;
    for (const link of links) {
      if (link.hash === `#${article.id}`) link.setAttribute("aria-current", "page");
      else link.removeAttribute("aria-current");
    }
  }

  /// Opens what stands after `#`.
  function open() {
    let target = null;
    try {
      target = get(decodeURIComponent(location.hash.slice(1)));
    } catch {}
    const article = target?.closest("article") || articles[0];
    show(article);
    contents.classList.remove("open");
    get("menu").setAttribute("aria-expanded", "false");
    if (target && target !== article) target.scrollIntoView();
    else scrollTo(0, 0);
  }

  function search() {
    const words = simple(field.value).split(/\s+/).filter(Boolean);
    light(null);
    if (!words.length) return open();
    const score = (b) => {
      const [name, whole] = [b.first.replace(/^\//, ""), words.join(" ").replace(/^\//, "")];
      return (name === whole ? 8 : name.startsWith(whole) ? 4 : 0) + (b.title ? 2 : 0) + (b.first.includes(whole) ? 1 : 0);
    };
    const found = blocks.filter((b) => words.every((w) => b.simple.includes(w)));
    found.sort((a, b) => score(b) - score(a));
    for (const a of articles) a.hidden = true;
    results.hidden = false;
    const title = document.createElement("h2");
    title.textContent = !found.length ? "Rien trouvé" : found.length > MOST ? `Les ${MOST} premiers résultats` : found.length > 1 ? `${found.length} résultats` : "1 résultat";
    results.replaceChildren(title, ...found.slice(0, MOST).map((b) => line(b, words)));
    scrollTo(0, 0);
  }

  function line(block, words) {
    const link = document.createElement("a");
    link.href = `#${block.article.id}`;
    const from = Math.max(0, Math.min(...words.map((w) => block.simple.indexOf(w))) - 60);
    const start = from && block.text.indexOf(" ", from) + 1;
    const shown = block.text.slice(start, start + 220);
    if (start) link.append("… ");
    marked(link, shown, words);
    if (start + 220 < block.text.length) link.append(" …");
    const place = document.createElement("span");
    place.textContent = block.place;
    link.append(place);
    link.addEventListener("click", (event) => {
      event.preventDefault();
      field.value = "";
      history.pushState(null, "", link.hash);
      show(block.article);
      light(block.element);
      block.element.scrollIntoView({ block: "center" });
    });
    return link;
  }

  function marked(place, text, words) {
    const all = simple(text);
    let at = 0;
    while (at < text.length) {
      const next = words.map((w) => [all.indexOf(w, at), w.length]).filter(([i]) => i >= 0).sort((a, b) => a[0] - b[0] || b[1] - a[1])[0];
      if (!next) break;
      const mark = document.createElement("mark");
      mark.textContent = text.slice(next[0], next[0] + next[1]);
      place.append(text.slice(at, next[0]), mark);
      at = next[0] + next[1];
    }
    place.append(text.slice(at));
  }

  field.addEventListener("input", search);
  get("search").addEventListener("submit", (event) => {
    event.preventDefault();
    results.querySelector("a")?.focus();
  });
  document.addEventListener("keydown", (event) => {
    if (event.key === "/" && !/INPUT|TEXTAREA/.test(event.target.tagName)) {
      event.preventDefault();
      field.focus();
    } else if (event.key === "Escape" && field.value) {
      field.value = "";
      search();
    }
  });
  document.addEventListener("click", (event) => {
    // The same address again still leads there, also from the results.
    const link = event.target.closest('a[href^="#"]');
    if (!link || event.defaultPrevented) return;
    field.value = "";
    light(null);
    if (link.hash === location.hash) {
      event.preventDefault();
      open();
    }
  });
  get("menu").addEventListener("click", () => {
    get("menu").setAttribute("aria-expanded", contents.classList.toggle("open"));
  });
  get("copy").addEventListener("click", async () => {
    const button = get("copy");
    try {
      await navigator.clipboard.writeText(get("source").textContent.replaceAll("<\\/", "</"));
      button.textContent = "Copié";
    } catch {
      button.textContent = "La copie est refusée ici";
    }
    setTimeout(() => (button.textContent = "Copier tout le texte pour une IA"), 2500);
  });
  addEventListener("hashchange", () => {
    light(null);
    open();
  });
  open();
}
