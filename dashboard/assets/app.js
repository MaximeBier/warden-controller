// Asks for news every few seconds while the page is looked at. Without this
// file everything still works, with a reload.
"use strict";
const EVERY = 5000;
/// Closer to the end than that, the chat follows the new messages.
const NEAR = 40;
const news = document.getElementById("news");
const parts = ["views", "servers", "logs", "rooms", "list"];
const older = /[?&](logs|chat)=/.test(location.search);
/// Where a form is open or being filled, nothing moves.
const busy = (part) => part.querySelector("details[open], input:focus, select:focus, button:disabled");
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

// Keeps the place in the list and the link in use.
function replace(now, next) {
  const link = now.contains(document.activeElement) ? document.activeElement.getAttribute("href") : null;
  const top = now.scrollTop;
  const before = now.scrollHeight;
  now.replaceChildren(...next.childNodes);
  if (top > NEAR) now.scrollTop = top + now.scrollHeight - before;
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
  try {
    const answer = await fetch(form.action, { method: "POST", body: new URLSearchParams(new FormData(form)) });
    if (answer.status === 401) return location.reload();
    const page = new DOMParser().parseFromString(await answer.text(), "text/html");
    if (!answer.ok || page.querySelector("#note.bad")) problem = page.querySelector("#note.bad p")?.textContent || "Not sent";
  } catch {
    problem = "Not sent, no answer";
  }
  button.disabled = false;
  if (!problem) {
    field.value = "";
    if (above(get("talk"))) follow(waiting);
    await refresh();
  }
  news.textContent = problem;
  field.focus();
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
