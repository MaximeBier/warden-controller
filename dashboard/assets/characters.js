// Copies a character, adds it to the text at the bottom, and finds those that
// look like a letter.
"use strict";
{
  const get = (id) => document.getElementById(id);
  document.documentElement.classList.add("js");
  const field = get("q");
  const results = get("results");
  const contents = get("contents");
  const text = get("text");
  const kinds = [...document.querySelectorAll(".kind")];
  const all = [...document.querySelectorAll(".kind button")];
  const character = (button) => button.dataset.c || button.textContent.trim();

  let quiet = 0;
  function say(words) {
    get("said").textContent = words;
    clearTimeout(quiet);
    quiet = setTimeout(() => (get("said").textContent = ""), 4000);
  }

  async function copy(words) {
    try {
      await navigator.clipboard.writeText(words);
      return true;
    } catch {}
    // Some places refuse the first way, not the old one.
    const area = document.createElement("textarea");
    area.value = words;
    area.style.position = "fixed";
    document.body.append(area);
    area.select();
    const done = document.execCommand("copy");
    area.remove();
    return done;
  }

  async function pick(button) {
    const c = character(button);
    text.setRangeText(c, text.selectionStart, text.selectionEnd, "end");
    text.scrollLeft = text.scrollWidth;
    const done = await copy(c);
    say(`${button.textContent.replace("\u00a0", "").trim()}  ${button.title}  ${done ? "copié" : "ajouté au texte, copie refusée ici"}`);
    if (!done) return;
    button.classList.add("copied");
    setTimeout(() => button.classList.remove("copied"), 500);
  }

  const simple = (words) => words.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase();

  function row(title, buttons) {
    const line = document.createElement("div");
    line.className = "letter";
    const name = document.createElement("h3");
    name.textContent = title;
    const place = document.createElement("div");
    place.className = "all";
    place.append(...buttons.map((b) => b.cloneNode(true)));
    line.append(name, place);
    return line;
  }

  function search() {
    const asked = field.value.trim();
    results.hidden = !asked;
    get("about").hidden = Boolean(asked);
    for (const kind of kinds) kind.hidden = Boolean(asked);
    if (!asked) return;
    const words = simple(asked);
    // The name of a kind shows it, below the letters.
    if (words.length > 2) for (const kind of kinds) kind.hidden = !simple(kind.dataset.title).includes(words);
    const rows = [];
    const code = /^(u\+|0x|\\u)?([0-9a-f]{2,6})$/i.exec(asked);
    const coded = code && all.find((b) => parseInt(b.title.slice(2), 16) === parseInt(code[2], 16));
    if (coded) rows.push(row("U+", [coded]));
    if (!code?.[1]) {
      for (const letter of new Set(asked.toLowerCase())) {
        const plain = simple(letter);
        const same = (b) => character(b).toLowerCase() === letter;
        const like = (b) => plain && b.dataset.like?.includes(plain);
        const found = all.filter((b) => same(b) || like(b));
        if (found.length) rows.push(row(letter, found));
      }
    }
    const title = document.createElement("h2");
    title.textContent = rows.length ? "Ce qui y ressemble" : "Rien trouvé";
    // The name of a kind is enough of an answer.
    results.hidden = !rows.length && kinds.some((kind) => !kind.hidden);
    results.replaceChildren(title, ...rows);
    scrollTo(0, 0);
  }

  document.addEventListener("click", (event) => {
    const button = event.target.closest(".all button");
    if (button) return pick(button);
    const link = event.target.closest('a[href^="#"]');
    if (!link) return;
    // Everything comes back before going there.
    field.value = "";
    search();
    close();
  });
  function close() {
    contents.classList.remove("open");
    get("menu").setAttribute("aria-expanded", "false");
  }
  get("menu").addEventListener("click", () => {
    get("menu").setAttribute("aria-expanded", contents.classList.toggle("open"));
    scrollTo(0, 0);
  });
  field.addEventListener("input", search);
  get("search").addEventListener("submit", (event) => event.preventDefault());
  get("compose")?.addEventListener("submit", async (event) => {
    event.preventDefault();
    if (!text.value) return say("Le texte est vide");
    say((await copy(text.value)) ? "Texte copié" : "La copie est refusée ici");
  });
  get("clear")?.addEventListener("click", () => {
    text.value = "";
    say("");
  });
}
