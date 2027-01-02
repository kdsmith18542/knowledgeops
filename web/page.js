"use strict";

// A larger file belongs on the command line, which has no limit.
const LARGEST_FILE = 100_000_000;

const FILES = {
  pack: "the pack",
  certificate: "the certificate",
  claim: "the search result",
  query: "the query",
  key: "the publisher's public key",
  signature: "the signature",
};
const NEEDS = {
  pack: ["pack"],
  certificate: ["certificate", "query", "k"],
  result: ["pack", "claim", "query", "k"],
  root: ["root"],
  signature: ["key", "signature"],
};
const SUBJECTS = { pack: "pack", certificate: "certificate", result: "search result" };

const byId = (id) => document.getElementById(id);
const form = byId("form");
const result = byId("result");
const body = byId("result-body");
const statusLine = byId("status");

const workerUrl = URL.createObjectURL(new Blob([byId("worker").textContent], { type: "text/javascript" }));
const wasm = Uint8Array.from(atob(byId("wasm").textContent), (c) => c.charCodeAt(0));
let running = null;

function chosen() {
  const { check, trust } = form.elements;
  return { check: check.value, trust: trust.value };
}

/** Add an element. Text is always added as text, so a file cannot add markup. */
function add(parent, tag, text, className) {
  const element = document.createElement(tag);
  if (text !== undefined) element.textContent = text;
  if (className) element.className = className;
  parent.append(element);
  return element;
}

/** Text from a file, with control and direction characters made visible. */
function addData(parent, tag, text) {
  const visible = text.replace(
    /[\u0000-\u0008\u000b-\u001f\u007f-\u009f\u061c\u200e\u200f\u2028-\u202e\u2066-\u2069]/g,
    (c) => `\\u{${c.charCodeAt(0).toString(16)}}`,
  );
  const element = add(parent, tag, visible, "data");
  element.dir = "auto";
  return element;
}

function addList(title, items) {
  add(body, "h3", title);
  const list = add(body, "ul");
  for (const item of items) add(list, "li", item);
}

function show(title, good) {
  byId("result-title").textContent = title;
  result.className = good ? "good" : "";
  result.hidden = false;
  result.focus();
}

/** An answer belongs to the inputs it was given, so any change removes it. */
function clear() {
  running?.terminate();
  running = null;
  result.hidden = true;
  body.replaceChildren();
  statusLine.textContent = "";
  byId("start").disabled = false;
  byId("stop").hidden = true;
}

function showFields() {
  const { check, trust } = chosen();
  for (const field of document.querySelectorAll("[data-for]")) {
    const uses = field.dataset.for.split(" ");
    field.hidden = !uses.includes(check) && !uses.includes(trust);
  }
}

function setError(id, message) {
  const input = byId(id);
  byId(`${id}-error`)?.remove();
  const described = (input.getAttribute("aria-describedby") ?? "").split(" ");
  const ids = described.filter((name) => name && name !== `${id}-error`);
  if (message) {
    add(input.parentElement, "p", message, "error").id = `${id}-error`;
    ids.push(`${id}-error`);
  }
  input.toggleAttribute("aria-invalid", false);
  if (message) input.setAttribute("aria-invalid", "true");
  if (ids.length > 0) input.setAttribute("aria-describedby", ids.join(" "));
  else input.removeAttribute("aria-describedby");
}

/** The inputs of the chosen check, or null if one is missing. */
function collect({ check, trust }) {
  const inputs = {};
  let first = null;
  for (const id of [...NEEDS[check], ...NEEDS[trust]]) {
    const input = byId(id);
    let message = null;
    if (id in FILES) {
      const file = input.files[0];
      if (!file) message = `Choose ${FILES[id]}.`;
      else if (file.size > LARGEST_FILE) {
        message = "This file is larger than 100 MB. Check it with the command line.";
      }
      inputs[id] = file;
    } else {
      inputs[id] = input.value.trim();
      if (id === "k" && !/^[0-9]+$/.test(inputs.k)) message = "Enter a whole number.";
      if (id === "root" && !/^[0-9a-f]{64}$/i.test(inputs.root)) {
        message = inputs.root ? "A pack root has exactly 64 characters, 0 to 9 and a to f." : "Enter the pack root.";
      }
    }
    setError(id, message);
    if (message) first ??= input;
  }
  first?.focus();
  return first ? null : inputs;
}

function showFacts({ check, trust }, facts) {
  const { search } = facts;
  const which = trust === "root" ? "the pack root you entered" : "the public key you chose";
  let title = trust === "root" ? "Verified: the pack matches the root" : "Verified: the pack is signed with this key";
  const shows = [];
  const open = [];
  if (search) {
    const count = search.hits.length + search.hits_left_out;
    title = count === 1 ? "Verified: this is the exact best match" : `Verified: these are the exact best ${count} matches`;
    shows.push("No entry left out is closer to the query vector, and the order is right.");
  }
  if (check === "certificate") {
    shows.push(`The certificate is for the pack that ${which} ${trust === "root" ? "names" : "signed"}.`);
  } else {
    shows.push("Every text, source and vector in the file is as it was when the pack root was made.");
  }
  if (trust === "signature") {
    shows.push("Both halves of the signature are valid: Ed25519 and the post-quantum ML-DSA-65.");
    open.push("Who owns the public key. Rely on it only if you got it from the publisher directly.");
    open.push("When the pack was signed, or whether a newer one exists.");
  } else {
    open.push("Who made the pack. Rely on the root only if you got it from the publisher directly.");
    open.push("Whether a newer pack exists.");
  }
  open.push("That the vectors came from the named model. Only a recomputed audit on the command line can show that.");
  if (search) open.push("That the query vector stands for your question.");
  if (check === "certificate") {
    open.push("That the publisher built the pack's search index correctly. Checking the whole pack shows that.");
  }
  open.push("That the texts are true.");

  addList("What this shows", shows);
  addList("What this does not show", open);
  if (search) showHits(search);

  add(body, "h3", "Details");
  const details = add(body, "dl");
  const row = (name, value) => {
    add(details, "dt", name);
    addData(details, "dd", value);
  };
  row("Pack root", facts.pack_root);
  if (facts.key_id) row("Key id", facts.key_id);
  row("Entries in the pack", String(facts.entries));
  row("Model named in the pack", facts.model);
  row("SHA-256 of the model's weights", facts.model_weights_sha256);
  show(title, true);
}

function showHits({ hits, hits_left_out: more, ties_beyond_k: ties }) {
  add(body, "h3", "Matches, best first");
  add(body, "p", "These words come from the pack, not from this page.");
  const list = add(body, "ol");
  for (const hit of hits) {
    const item = add(list, "li");
    addData(item, "div", hit.id);
    if (hit.source) addData(item, "small", hit.source);
    if (hit.text) addData(item, "div", hit.text).classList.add("hit");
  }
  if (more > 0) add(body, "p", `${more} more matches were checked and are not listed.`);
  if (ties > 0) add(body, "p", `Entries left out that are exactly as close as the last match: ${ties}.`);
}

function showErrors({ check }, { errors, errors_left_out: more }) {
  add(body, "p", `Do not rely on this ${SUBJECTS[check]}. The check refused it or one of the other inputs:`);
  const list = add(body, "ul");
  for (const error of errors) addData(add(list, "li"), "span", error);
  if (more > 0) add(body, "p", `${more} more problems are not listed.`);
  show("Not verified", false);
}

function finish(choice, { report, unreadable }) {
  clear();
  if (unreadable) {
    setError(unreadable, "This file could not be read. Choose it again.");
    byId(unreadable).focus();
  } else if (report?.ok === true && report.facts) {
    showFacts(choice, report.facts);
  } else if (report) {
    showErrors(choice, report);
  } else {
    add(
      body,
      "p",
      "The check could not finish, so nothing was verified. A file is damaged, or needs more memory than this page can use. The command line has no such limit.",
    );
    show("Not verified", false);
  }
}

/** The bytes of every input. Throws the id of a file that cannot be read. */
async function read(inputs) {
  const bytes = {};
  for (const [id, value] of Object.entries(inputs)) {
    if (typeof value === "string") bytes[id] = new TextEncoder().encode(value);
    else {
      bytes[id] = new Uint8Array(
        await value.arrayBuffer().catch(() => {
          throw id;
        }),
      );
    }
  }
  return bytes;
}

form.addEventListener("submit", (event) => {
  event.preventDefault();
  clear();
  const choice = chosen();
  const inputs = collect(choice);
  if (!inputs) return;
  const worker = new Worker(workerUrl);
  running = worker;
  worker.onmessage = ({ data }) => running === worker && finish(choice, data);
  worker.onerror = () => running === worker && finish(choice, {});
  read(inputs).then(
    (bytes) => {
      if (running !== worker) return;
      const buffers = Object.values(bytes).map((one) => one.buffer);
      worker.postMessage({ wasm, check: choice.check, inputs: bytes }, buffers);
    },
    (unreadable) => running === worker && finish(choice, { unreadable }),
  );
  statusLine.textContent = "Checking…";
  byId("start").disabled = true;
  byId("stop").hidden = false;
});

byId("stop").addEventListener("click", () => {
  clear();
  statusLine.textContent = "Stopped. Nothing was verified.";
  byId("start").focus();
});

form.addEventListener("input", (event) => {
  clear();
  if (event.target.type === "radio") showFields();
  else setError(event.target.id, null);
});

window.addEventListener("pageshow", () => {
  clear();
  showFields();
});

// Another page that shows this one inside itself could cover or relabel parts of it, so the
// form works only in its own tab. Nothing outside the page can change what `top` is.
if (window.top !== window) {
  form.hidden = true;
  add(form.parentElement, "p", "This page is inside another page, which could cover parts of it. Open it in its own tab to check files.", "notice");
}
