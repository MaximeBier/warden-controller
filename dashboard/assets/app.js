// Asks for news every few seconds while the page is looked at. Without this
// file everything still works, with a reload.
"use strict";
const EVERY = 5000;
/// Closer to the end than that, the chat follows the new messages.
const NEAR = 40;
const news = document.getElementById("news");
const parts = ["prizes", "views", "servers", "logs", "rooms", "list"];
const older = /[?&](logs|chat)=/.test(location.search);
/// Where a form is open or being filled, nothing moves.
const busy = (part) => part.querySelector(`details[open], input:focus${touch ? "" : ":not(.line:placeholder-shown)"}, select:focus, button:disabled`);
/// A keyboard on the screen goes away with the field it writes in.
const touch = matchMedia("(pointer: coarse)").matches;
/// Answers kept below each server.
const KEPT = 10;
let tag = "";
let timer = 0;
/// The end of the chat, while older messages are being read.
let waiting = null;

const get = (id) => document.getElementById(id);
const above = (talk) => -talk.scrollTop > NEAR;

async function load(address, headers = {}) {
  const answer = await fetch(address, { headers, cache: "no-store", signal: AbortSignal.timeout(10000) });
  if (answer.status === 401) location.reload();
  if (answer.status === 304) return null;
  if (answer.status !== 200) throw new Error(answer.status);
  tag = answer.headers.get("ETag") || "";
  return new DOMParser().parseFromString(await answer.text(), "text/html");
}

async function refresh() {
  clearTimeout(timer);
  // Never while text is being selected, nor on older lines: they would move.
  if (!document.hidden && !older && getSelection().isCollapsed) {
    try {
      const page = await load(location.href, tag ? { "If-None-Match": tag } : {});
      if (page) {
        for (const id of parts) {
          const [now, next] = [get(id), page.getElementById(id)];
          if (now && next) keep(now, next);
          if (now && next && now.innerHTML !== next.innerHTML && !busy(now)) replace(now, next);
        }
        const [now, next] = [get("talk"), page.getElementById("talk")];
        if (now && next && now.dataset.newest !== next.dataset.newest) {
          if (above(now)) {
            waiting = next;
            get("below").hidden = false;
          } else follow(next);
        }
      }
      read();
      news.textContent = "";
    } catch {
      news.textContent = "No answer, trying again";
    }
  }
  clearTimeout(timer);
  timer = setTimeout(refresh, EVERY);
}

// The answers are only in this page.
function keep(now, next) {
  for (const old of now.querySelectorAll(".answers")) {
    const place = [...next.querySelectorAll(".answers")].find((a) => a.dataset.server === old.dataset.server);
    place?.replaceChildren(...old.cloneNode(true).childNodes);
  }
}

// Keeps the place in the list and the link or the command line in use.
function replace(now, next) {
  const line = document.activeElement?.classList.contains("line") && now.contains(document.activeElement);
  const server = line && document.activeElement.form.elements.server.value;
  const link = now.contains(document.activeElement) ? document.activeElement.getAttribute("href") : null;
  const top = now.scrollTop;
  const before = now.scrollHeight;
  now.replaceChildren(...next.childNodes);
  if (top > NEAR) now.scrollTop = top + now.scrollHeight - before;
  if (line) for (const field of now.querySelectorAll(".line")) if (field.form.elements.server.value === server) return field.focus({ preventScroll: true });
  if (link) for (const a of now.querySelectorAll("a")) if (a.getAttribute("href") === link) return a.focus({ preventScroll: true });
}

// Shows the end of the chat.
function follow(next) {
  const talk = get("talk");
  if (next) {
    talk.replaceChildren(...next.childNodes);
    talk.dataset.newest = next.dataset.newest;
  }
  talk.scrollTop = 0;
  waiting = null;
  get("below").hidden = true;
}

// Remembers what was read, for the numbers beside the names of the servers.
function read() {
  const talk = get("talk");
  const cookie = document.cookie.split("; ").find((c) => c.startsWith("seen="));
  const seen = new Map((cookie || "seen=").slice(5).split("_").filter(Boolean).map((s) => s.split(".")));
  const looked = talk && talk.offsetParent && !document.hidden && !above(talk) && "whole" in talk.dataset;
  let changed = false;
  for (const room of document.querySelectorAll("#rooms a")) {
    const { room: id, newest } = room.dataset;
    const last = looked && talk.dataset.room === id ? talk.dataset.newest : seen.get(id) ?? newest;
    if (last !== seen.get(id)) changed = true;
    seen.set(id, last);
    if (looked && talk.dataset.room === id) room.querySelector(".unread")?.remove();
  }
  if (!changed) return;
  const text = [...seen].map((s) => s.join(".")).join("_");
  document.cookie = `seen=${text}; Path=/; Max-Age=31536000; Secure; SameSite=Strict`;
}

// Writes in the chat and stays there, ready for the next message.
async function say(form, button) {
  const field = form.elements.text;
  if (!field.value.trim() || button.disabled) return;
  button.disabled = true;
  let problem = "";
  let told = "";
  try {
    const answer = await fetch(form.action, { method: "POST", body: new URLSearchParams(new FormData(form)) });
    if (answer.status === 401) return location.reload();
    const page = new DOMParser().parseFromString(await answer.text(), "text/html");
    if (!answer.ok || page.querySelector("#note.bad")) problem = page.querySelector("#note.bad p")?.textContent || "Not sent";
    else told = page.querySelector("#note p")?.textContent || "";
  } catch {
    problem = "Not sent, no answer";
  }
  button.disabled = false;
  if (!problem) {
    field.value = "";
    if (above(get("talk"))) follow(waiting);
    await refresh();
  }
  news.textContent = problem || told;
  field.focus();
}

// Asks something for one server, and shows the answer below it.
async function ask(form, button) {
  if (button.disabled) return;
  const typed = form.elements.text;
  const answers = form.closest("article").querySelector(".answers");
  const opened = form.closest("details")?.querySelector("summary").textContent;
  const asked = form.classList.contains("do-run") ? typed.value : [opened ?? (button.ariaLabel || button.textContent), typed?.value].filter(Boolean).join(" ");
  button.disabled = true;
  let note = null;
  let problem = "";
  try {
    const answer = await fetch(form.action, { method: "POST", body: new URLSearchParams(new FormData(form)) });
    if (answer.status === 401) return location.reload();
    note = new DOMParser().parseFromString(await answer.text(), "text/html").getElementById("note");
    if (!answer.ok) problem = "Not sent";
  } catch {
    problem = "No answer. Look at the logs to know if it was done.";
  }
  button.disabled = false;
  const item = document.createElement("li");
  const title = document.createElement("b");
  // The answer to a question stands for the question.
  const question = form.closest(".answers li");
  title.textContent = question ? question.firstChild.textContent : asked;
  item.append(title);
  if (note && !problem) {
    if (note.classList.contains("bad")) item.className = "bad";
    note.querySelector(".close")?.remove();
    item.append(...note.childNodes);
  } else {
    const text = document.createElement("p");
    text.textContent = problem || "Done.";
    if (problem) item.className = "bad";
    item.append(text);
  }
  // Older questions are over.
  for (const old of answers.querySelectorAll("form")) old.remove();
  question?.remove();
  answers.prepend(item);
  while (answers.children.length > KEPT) answers.lastChild.remove();
  form.closest("details")?.removeAttribute("open");
  if (typed && !problem && !item.matches(".bad")) typed.value = "";
  if (typed?.classList.contains("line")) touch ? typed.blur() : typed.focus();
  // Warden needs a moment to write what changed.
  clearTimeout(timer);
  timer = setTimeout(refresh, 1200);
}

// The history comes by itself at the top of the chat.
let loading = false;
async function past() {
  const more = document.querySelector("#talk .older");
  if (!more || loading) return;
  loading = true;
  try {
    const kept = tag;
    const page = await load(more.href);
    tag = kept;
    const lines = page.querySelector("#talk > div");
    for (const back of lines.querySelectorAll(".more a:not(.older)")) back.parentElement.remove();
    // The day goes on: its title is already above.
    const day = more.parentElement.nextElementSibling;
    if ([...lines.querySelectorAll("h3")].at(-1)?.textContent === day?.textContent) day.remove();
    more.parentElement.replaceWith(...lines.childNodes);
  } catch {
    news.textContent = "No answer, trying again";
  }
  loading = false;
}

if (news) {
  const talk = get("talk");
  if (talk) {
    talk.addEventListener("scroll", () => {
      if (!older && talk.scrollHeight - talk.clientHeight + talk.scrollTop < 200) past();
      if (waiting && !above(talk)) follow(waiting);
      if (!above(talk)) read();
    }, { passive: true });
    get("below").addEventListener("click", () => {
      follow(waiting);
      read();
    });
  }
  // The answer of Warden shows once: a reload or a bookmark leaves it out.
  if (/[?&]note=/.test(location.search)) {
    const query = location.search.slice(1).split("&").filter((p) => !p.startsWith("note=")).join("&");
    window.history.replaceState(null, "", query ? `/?${query}` : "/");
  }
  document.addEventListener("submit", (event) => {
    const button = event.target.querySelector("button");
    if (event.target.classList.contains("do-say")) {
      event.preventDefault();
      say(event.target, button);
    } else if (event.target.method === "post" && event.target.closest("#servers article")?.querySelector(".answers")) {
      event.preventDefault();
      ask(event.target, button);
    } else if (event.target.method === "post") {
      // Once is enough. Not before the form has left.
      setTimeout(() => {
        button.disabled = true;
        if (event.target.classList.contains("do-add")) button.textContent = "Adding…";
      });
    }
  });
  document.addEventListener("visibilitychange", () => document.hidden || refresh());
  read();
  timer = setTimeout(refresh, EVERY);
}
