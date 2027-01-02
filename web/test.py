"""Compare the browser checker with the command line, in a real browser.

    cargo build && python3 web/build.py
    python3 web/test.py [--driver chromedriver] [--browser FILE]

Good, damaged and forged files go through the page as a person would use it and through
`kops-pack`. The page must verify exactly the files that the command line accepts and give
the same reasons. Needs a browser and its WebDriver, and no packages.
"""

import argparse
import base64
import functools
import http.server
import json
import os
import random
import re
import socket
import subprocess
import tempfile
import threading
import time
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
EXAMPLES = ROOT / "examples"
FIXTURES = ROOT / "tests/fixtures"
EXAMPLE_ROOT = "e832253460673c880d4105faf96a86a4bd1d4f0eb99480a9584fa47ac17760da"
PREVIOUS_ROOT = "08918b652c9f1d5f7b858264c51d7f5900a663a4c388bf72c9e366210f4f577d"
ELEMENT = "element-6066-11e4-a52e-4f735466cecf"
COMMANDS = {"pack": "verify", "certificate": "verify-certificate", "result": "verify-retrieval"}
OPTIONS = {"claim": "claimed", "key": "trust"}
MARKUP = "<img src=x onerror=document.title='changed'><b>bold</b> \u202egnp.exe"


class Browser:
    """The few WebDriver commands that the test needs."""

    def __init__(self, driver, binary):
        with socket.socket() as probe:
            probe.bind(("127.0.0.1", 0))
            port = probe.getsockname()[1]
        command = [driver, f"--port={port}"]
        if "chromedriver" in driver and binary:
            command.append("--disable-build-check")
        self.process = subprocess.Popen(command, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        self.base = f"http://127.0.0.1:{port}"
        name = {"geckodriver": "moz:firefoxOptions", "WebKitWebDriver": "webkitgtk:browserOptions"}
        name = name.get(Path(driver).stem, "goog:chromeOptions")
        options = {"args": ["--headless"]}
        if name == "goog:chromeOptions":
            options["args"] += ["--no-sandbox", "--disable-dev-shm-usage"]
        if name == "webkitgtk:browserOptions":
            options["args"] = ["--automation"]
        if binary:
            options["binary"] = binary
        for attempt in range(50):
            try:
                self.call("GET", "/status")
                break
            except OSError:
                time.sleep(0.1)
        session = self.call("POST", "/session", {"capabilities": {"alwaysMatch": {name: options}}})
        self.base += f"/session/{session['sessionId']}"
        self.name = "{browserName} {browserVersion}".format(**session["capabilities"])
        self.call("POST", "/timeouts", {"script": 60_000, "pageLoad": 60_000})

    def call(self, method, path, body=None):
        data = None if method == "GET" else json.dumps(body or {}).encode()
        request = urllib.request.Request(self.base + path, data, {"Content-Type": "application/json"}, method=method)
        opener = urllib.request.build_opener(urllib.request.ProxyHandler({}))
        try:
            with opener.open(request, timeout=90) as answer:
                return json.load(answer)["value"]
        except urllib.error.HTTPError as error:
            raise RuntimeError(f"{path}: {error.read().decode()[:500]}") from None

    def open(self, url):
        self.call("POST", "/url", {"url": url})

    def run(self, script, *args):
        return self.call("POST", "/execute/sync", {"script": script, "args": args})

    def wait(self, script, *args):
        return self.call("POST", "/execute/async", {"script": script, "args": args})

    def find(self, css):
        return self.call("POST", "/element", {"using": "css selector", "value": css})[ELEMENT]

    def click(self, css):
        self.call("POST", f"/element/{self.find(css)}/click")

    def type(self, css, text):
        self.call("POST", f"/element/{self.find(css)}/value", {"text": text})

    def close(self):
        try:
            self.call("DELETE", "")
        finally:
            self.process.terminate()


class Files:
    """The inputs of every case, written to one folder."""

    def __init__(self, folder, kops):
        self.folder, self.kops = folder, kops

    def write(self, name, content):
        if not isinstance(content, (bytes, str)):
            content = json.dumps(content, ensure_ascii=False)
        path = self.folder / name
        path.write_bytes(content if isinstance(content, bytes) else content.encode())
        return path

    def output(self, *args):
        return subprocess.run([self.kops, *map(str, args)], check=True, capture_output=True).stdout

    def build(self, name, entries):
        """Build a pack as anyone could, and return it with its root."""
        lines = self.write(f"{name}.jsonl", "".join(json.dumps(e, ensure_ascii=False) + "\n" for e in entries))
        pack = self.folder / f"{name}.json"
        self.output("build", "--entries", lines, "--out", pack, "--model-name", MARKUP)
        return pack, self.output("root", "--pack", pack).decode().strip()


def edited(document, *path, value):
    """A copy of `document` with one value replaced. `value` may be a function of the old one."""
    copy = json.loads(json.dumps(document))
    *parents, last = path
    place = functools.reduce(lambda part, key: part[key], parents, copy)
    place[last] = value(place[last]) if callable(value) else value
    return copy


def flipped(text):
    """The same base64 text with one bit of its content changed."""
    data = bytearray(base64.b64decode(text))
    data[len(data) // 2] ^= 1
    return base64.b64encode(data).decode()


def cases(files):
    """(name, check, inputs, whether it must pass) for every case."""
    example = EXAMPLES / "quiltmesh-pack.json"
    query, claimed = EXAMPLES / "quiltmesh-query.json", EXAMPLES / "quiltmesh-claimed.json"
    root = {"root": EXAMPLE_ROOT}
    signed = {"signature": FIXTURES / "test-only-signature.json", "key": FIXTURES / "test-only-public-key.json"}
    entries = [json.loads(line) for line in files.output("entries", "--pack", example, "--root", EXAMPLE_ROOT).splitlines()]
    certificate = files.write(
        "certificate.json", files.output("certify", "--pack", example, "--root", EXAMPLE_ROOT, "--query", query, "--k", 2)
    )
    pack = json.loads(example.read_bytes())
    previous = FIXTURES / "quiltmesh-pack-indented.json"
    # The same pack in the earlier file layout. Only the format and index root are new.
    indented = {**json.loads(previous.read_bytes()), **{name: pack["header"][name] for name in ("format", "roots")}}
    signature, key = (json.loads(signed[name].read_bytes()) for name in ("signature", "key"))
    cert, claim = json.loads(certificate.read_bytes()), json.loads(claimed.read_bytes())
    copy, hit = (next(i for i, node in enumerate(cert["proof"]) if kind in node) for kind in ("rounded", "hit"))

    # The pack alone.
    yield "example, root", "pack", {"pack": example, **root}, True
    yield "example, root in capitals", "pack", {"pack": example, "root": EXAMPLE_ROOT.upper()}, True
    yield "example, signature", "pack", {"pack": example, **signed}, True
    yield "earlier file layout", "pack", {"pack": files.write("indented.json", indented), **root}, True
    yield "previous pack format", "pack", {"pack": previous, **root}, False
    yield "previous pack format, its own root", "pack", {"pack": previous, "root": PREVIOUS_ROOT}, False
    yield "signature for the previous format", "pack", {
        "pack": example, **signed, "signature": FIXTURES / "test-only-signature-format-0.4.json"}, False  # fmt: skip
    yield "another root", "pack", {"pack": example, "root": "0" * 64}, False
    forged, _ = files.build("rebuilt", [dict(e, text=e["text"] + "!") if i == 1 else e for i, e in enumerate(entries)])
    yield "changed and rebuilt, root", "pack", {"pack": forged, **root}, False
    yield "changed and rebuilt, signature", "pack", {"pack": forged, **signed}, False
    first = pack["entries"][0]
    changes = {
        "changed text": edited(pack, "entries", 0, "text", value="Other words."),
        "changed source": edited(pack, "entries", 0, "source", value="elsewhere"),
        "changed vector": edited(pack, "entries", 0, "vector", value=flipped),
        "swapped vectors": edited(edited(pack, "entries", 0, "vector", value=pack["entries"][1]["vector"]),
                                  "entries", 1, "vector", value=first["vector"]),
        "swapped entries": edited(pack, "entries", value=lambda old: [old[1], old[0], *old[2:]]),
        "missing entry": edited(pack, "entries", value=lambda old: old[:-1]),
        "repeated entry": edited(pack, "entries", value=lambda old: [old[0], *old]),
        "no entries": edited(pack, "entries", value=[]),
        "other model name": edited(pack, "header", "model", "name", value="Another model"),
        "other entry count": edited(pack, "header", "roots", "entry_count", value=5),
        "unknown field": {**pack, "verified": True},
        "false dimension": edited(pack, "header", "model", "dimension", value=4_000_000_000),
        "older pack format": edited(pack, "header", "format", value="knowledgeops-exact-pack/0.3"),
        "newer file layout": edited(pack, "format", value="knowledgeops-pack-file/2"),
        "vectors of different lengths": edited(indented, "entries", 2, "vector", value=lambda old: [*old, 5]),
        "sixty wrong entries": edited(indented, "entries", value=lambda old: old[:1] * 60),
    }  # fmt: skip
    for name, content in changes.items():
        yield name, "pack", {"pack": files.write(f"{name}.json", content), **root}, False
    for name, content in {
        "empty file": b"",
        "half a file": example.read_bytes()[:8_000],
        "not text": bytes(range(256)) * 40,
        "deep nesting": b"[" * 300_000,
        "deep nesting in a field": b'{"format":' + b'{"a":' * 300_000,
    }.items():
        yield name, "pack", {"pack": files.write(f"{name}.json", content), **root}, False
        yield f"{name} as certificate", "certificate", {
            "certificate": files.folder / f"{name}.json", "query": query, "k": "2", **root}, False  # fmt: skip

    # Signatures. Both halves count.
    _, other_root = files.build("other", entries[:2])
    files.output("keygen", "--unencrypted", "--out", files.folder / "stranger")
    stranger = files.folder / "stranger"
    files.output("sign", "--pack", example, "--key", stranger / "signing-key.json", "--out", stranger / "signature.json")
    yield "signed by someone else", "pack", {"pack": example, **signed, "signature": stranger / "signature.json"}, False
    yield "key of someone else", "pack", {"pack": example, **signed, "key": stranger / "public-key.json"}, False
    yield "signature and key of someone else", "pack", {
        "pack": example, "signature": stranger / "signature.json", "key": stranger / "public-key.json"}, True  # fmt: skip
    other = json.loads((stranger / "signature.json").read_bytes())
    for name, content in {
        "Ed25519 half changed": edited(signature, "ed25519", value=flipped),
        "ML-DSA-65 half changed": edited(signature, "ml_dsa_65", value=flipped),
        "Ed25519 half of another key": edited(signature, "ed25519", value=other["ed25519"]),
        "ML-DSA-65 half of another key": edited(signature, "ml_dsa_65", value=other["ml_dsa_65"]),
        "signed root changed": edited(signature, "pack_root", value=other_root),
        "ML-DSA-65 half missing": {k: v for k, v in signature.items() if k != "ml_dsa_65"},
    }.items():
        yield name, "pack", {"pack": example, **signed, "signature": files.write(f"{name}.json", content)}, False
    for name, content in {
        "public key changed": edited(key, "ml_dsa_65", value=flipped),
        "key id changed": edited(key, "key_id", value="0" * 64),
        "signature as public key": signature,
    }.items():
        yield name, "pack", {"pack": example, **signed, "key": files.write(f"{name}.json", content)}, False

    # Certificates.
    search = {"certificate": certificate, "query": query, "k": "2"}
    yield "certificate, root", "certificate", {**search, **root}, True
    yield "certificate, signature", "certificate", {**search, **signed}, True
    yield "certificate, another root", "certificate", {**search, "root": "0" * 64}, False
    yield "certificate for another k", "certificate", {**search, "k": "3", **root}, False
    yield "certificate, k is zero", "certificate", {**search, "k": "0", **root}, False
    vector = json.loads(query.read_bytes())
    other_query = files.write("other query.json", {"vector": [vector[0] + 1, *vector[1:]]})
    yield "certificate for another query", "certificate", {**search, "query": other_query, **root}, False
    for name, content in {
        "short query": vector[:-1],
        "query of fractions": [0.5] * 1024,
        "query without a vector": {"text": "words"},
    }.items():
        yield name, "certificate", {**search, "query": files.write(f"{name}.json", content), **root}, False
    for name, content in {
        "hits swapped": edited(cert, "claim", "hits", value=lambda old: old[::-1]),
        "hit renamed": edited(cert, "claim", "hits", 0, "id", value="qm-other"),
        "score changed": edited(cert, "claim", "hits", 0, "score", "dot", value="1"),
        "tie added": edited(cert, "claim", "ties_beyond_k", value=1),
        "entries swapped": edited(cert, "proof", value=lambda old: old[::-1]),
        "entry left out": edited(cert, "proof", value=lambda old: old[:-1]),
        "certificate format 2": edited(cert, "format", value="knowledgeops-top-k-certificate/2"),
        "copy with another code": edited(cert, "proof", copy, "rounded", 3, value=flipped),
        "copy with another dot product": edited(cert, "proof", copy, "rounded", 2, value="1"),
        "copy with a longer vector": edited(cert, "proof", copy, "rounded", 1, value=lambda old: old + "0"),
        "copy with a malformed number": edited(cert, "proof", copy, "rounded", 1, value="1e9"),
        "copy of half a code": edited(cert, "proof", copy, "rounded", 3, value=lambda old: old[:340]),
        "hit replaced by a copy": edited(cert, "proof", hit, value=cert["proof"][copy]),
        "a pack as certificate": pack,
    }.items():
        yield name, "certificate", {**search, "certificate": files.write(f"{name}.json", content), **root}, False

    # Search results with the pack.
    search = {"pack": example, "claim": claimed, "query": query, "k": "3"}
    yield "result, root", "result", {**search, **root}, True
    yield "result, signature", "result", {**search, **signed}, True
    yield "result for another k", "result", {**search, "k": "2", **root}, False
    yield "result for another query", "result", {**search, "query": other_query, **root}, False
    yield "result with a changed pack", "result", {**search, "pack": files.folder / "changed text.json", **root}, False
    for name, content in {
        "result out of order": edited(claim, "hits", value=lambda old: old[::-1]),
        "result with another source": edited(claim, "hits", 0, "source", value="elsewhere"),
        "result for another pack": edited(claim, "pack_root", value=other_root),
        "result with an unknown field": {**claim, "verified": True},
    }.items():
        yield name, "result", {**search, "claim": files.write(f"{name}.json", content), **root}, False

    # Text that tries to be part of the page.
    hostile, hostile_root = files.build(
        "markup", [{"id": f"{MARKUP} {i}", "source": MARKUP, "text": MARKUP, "vector": [i, 1]} for i in range(3)]
    )
    hostile_query = files.write("markup query.json", [1, 1])
    hostile_claim = files.write("markup result.json", files.output(
        "query", "--pack", hostile, "--root", hostile_root, "--query", hostile_query, "--k", 3))  # fmt: skip
    yield "markup in a pack", "result", {
        "pack": hostile, "claim": hostile_claim, "query": hostile_query, "k": "3", "root": hostile_root}, True  # fmt: skip
    wrong = edited(json.loads(hostile_claim.read_bytes()), "hits", 0, "id", value=MARKUP)
    yield "markup in an error", "result", {
        "pack": hostile, "claim": files.write("markup error.json", wrong), "query": hostile_query, "k": "3",
        "root": hostile_root}, False  # fmt: skip


def command_line(kops, check, inputs):
    """Whether `kops-pack` accepts the inputs, and what it says."""
    options = [part for name, value in inputs.items() for part in (f"--{OPTIONS.get(name, name)}", str(value))]
    done = subprocess.run([kops, COMMANDS[check], *options], capture_output=True)
    return done.returncode == 0, done.stderr.decode()


def fill(browser, check, inputs):
    browser.click(f"input[name=check][value={check}]")
    browser.click(f"input[name=trust][value={'root' if 'root' in inputs else 'signature'}]")
    for name, value in inputs.items():
        browser.type(f"#{name}", str(value))


ANSWER = """
const done = arguments[arguments.length - 1];
(function look() {
  const result = document.getElementById("result");
  if (result.hidden) return setTimeout(look, 5);
  done({
    title: document.getElementById("result-title").textContent,
    good: result.className === "good",
    focused: document.activeElement === result,
    text: result.textContent,
    errors: [...result.querySelectorAll("li > span.data")].map((e) => e.textContent),
    added: result.querySelectorAll("img, b, script").length,
    page: document.title,
  });
})();
"""


def visible(text):
    return text.replace("\u202e", "\\u{202e}")


def same_reasons(errors, stderr):
    """Every reason on the page is also in the command line's answer."""
    for error in errors:
        error = re.sub(r"^(public key|signature): ", "", error)
        error = re.sub(r"… \[\d+ more characters\]$", "", error)
        if error not in visible(stderr):
            return False
    return bool(errors)


def check_cases(browser, url, files):
    count = 0
    for name, check, inputs, expected in cases(files):
        accepted, stderr = command_line(files.kops, check, inputs)
        assert "panicked" not in stderr, f"{name}: the command line crashed: {stderr}"
        browser.open(url)
        fill(browser, check, inputs)
        browser.click("#start")
        answer = browser.wait(ANSWER)
        context = f"{name}: page {answer}, command line {stderr!r}"
        assert accepted == expected == answer["good"] == answer["title"].startswith("Verified"), context
        assert answer["good"] or answer["title"] == "Not verified" and same_reasons(answer["errors"], stderr), context
        assert answer["focused"] and answer["added"] == 0 and answer["page"] == "KnowledgeOps checker", context
        if name.startswith("markup"):
            assert visible(MARKUP) in answer["text"] and "\u202e" not in answer["text"], context
        count += 1
    return count


# Firefox keeps the page's own variables from the test, so this starts the worker itself.
RUN_MANY = """
const [jobs, done] = arguments;
const data = (id) => document.getElementById(id).textContent;
const workerUrl = URL.createObjectURL(new Blob([data("worker")], { type: "text/javascript" }));
const wasm = Uint8Array.from(atob(data("wasm")), (c) => c.charCodeAt(0));
const bytes = (text) => Uint8Array.from(atob(text), (c) => c.charCodeAt(0));
const one = ([check, inputs]) => new Promise((resolve) => {
  const worker = new Worker(workerUrl);
  worker.onmessage = ({ data }) => { worker.terminate(); resolve(data); };
  const given = Object.entries(inputs).map(([k, v]) => [k, k === "k" || k === "root" ? new TextEncoder().encode(v) : bytes(v)]);
  worker.postMessage({ wasm, check, inputs: Object.fromEntries(given) });
});
(async () => {
  const answers = [];
  for (const job of jobs) answers.push(await one(job));
  done(answers);
})().catch((error) => done(jobs.map(() => ({ error: String(error) }))));
"""


def check_random_edits(browser, url, files, count):
    """Small random edits of valid files: both must refuse them, for the same reasons."""
    example, query = EXAMPLES / "quiltmesh-pack.json", EXAMPLES / "quiltmesh-query.json"
    fixed = {"root": EXAMPLE_ROOT}
    signed = {"signature": FIXTURES / "test-only-signature.json", "key": FIXTURES / "test-only-public-key.json"}
    kinds = [
        ("pack", "pack", {"pack": example, **fixed}),
        ("pack", "signature", {"pack": example, **signed}),
        ("pack", "key", {"pack": example, **signed}),
        ("certificate", "certificate", {"certificate": files.folder / "certificate.json", "query": query, "k": "2", **fixed}),
    ]
    encode = lambda value: value if isinstance(value, str) else base64.b64encode(value.read_bytes()).decode()
    numbers, accepted_edits = random.Random(7), 0
    jobs, expected = [], []
    for number in range(count):
        check, target, inputs = kinds[number % len(kinds)]
        data = bytearray(inputs[target].read_bytes())
        at, length = numbers.randrange(len(data) - 1), numbers.randrange(1, 40)
        edit = numbers.randrange(3)
        if edit == 0:
            data[at] ^= 1 << numbers.randrange(8)
        elif edit == 1:
            del data[at : at + length]
        else:
            data[at:at] = data[at : at + length]
        inputs = {**inputs, target: files.write("edited.json", bytes(data))}
        expected.append(command_line(files.kops, check, inputs))
        jobs.append([check, {name: encode(value) for name, value in inputs.items()}])
    browser.open(url)
    for start in range(0, count, 20):
        answers = browser.wait(RUN_MANY, jobs[start : start + 20])
        for (accepted, stderr), answer in zip(expected[start : start + 20], answers):
            report = answer.get("report")
            assert report and report["ok"] == accepted, f"random edit: page {answer}, command line {stderr!r}"
            assert accepted or same_reasons(map(visible, report["errors"]), stderr), f"{report} {stderr!r}"
            accepted_edits += accepted
    return count, accepted_edits


def check_page(browser, url, files):
    """What the page does around a check."""
    example = EXAMPLES / "quiltmesh-pack.json"
    hidden = lambda: browser.run("return document.getElementById('result').hidden")

    # Nothing is checked without something from the publisher.
    for trust in ("root", "signature"):
        browser.open(url)
        browser.type("#pack", str(example))
        browser.click(f"input[name=trust][value={trust}]")
        browser.click("#start")
        assert hidden() and browser.run("return !document.getElementById('start').disabled")
        missing = browser.run("return [...document.querySelectorAll('[aria-invalid=true]')].map((e) => e.id)")
        assert missing == (["root"] if trust == "root" else ["key", "signature"]), missing
        assert browser.run("return document.activeElement.id") == missing[0]

    # Any change of an input removes the answer.
    for change in ("#root", "#pack", "input[name=check][value=certificate]"):
        browser.open(url)
        fill(browser, "pack", {"pack": example, "root": EXAMPLE_ROOT})
        browser.click("#start")
        assert browser.wait(ANSWER)["good"]
        if change == "#root":
            browser.type(change, "\ue003")
        elif change == "#pack":
            browser.type(change, str(FIXTURES / "quiltmesh-pack-indented.json"))
        else:
            browser.click(change)
        assert hidden(), change

    # A stopped check gives no answer, and a checker that fails gives no pass.
    browser.open(url)
    fill(browser, "pack", {"pack": example, "root": EXAMPLE_ROOT})
    browser.run("document.getElementById('start').click(); document.getElementById('stop').click()")
    time.sleep(0.5)
    assert hidden() and "Nothing was verified" in browser.run("return document.getElementById('status').textContent")
    browser.open(url + "?broken")
    fill(browser, "pack", {"pack": example, "root": EXAMPLE_ROOT})
    browser.click("#start")
    answer = browser.wait(ANSWER)
    assert not answer["good"] and "could not finish" in answer["text"], answer

    # The code that sees the files cannot connect, even to the page's own server, which answers.
    browser.open(url + "?connecting")
    fill(browser, "pack", {"pack": example, "root": EXAMPLE_ROOT})
    browser.click("#start")
    assert browser.wait(ANSWER)["errors"] == ["rejected", "rejected"]


def check_served(browser, url, requests):
    """What matters once the page has a public address."""
    # A whole check asks the server for the page and nothing else.
    browser.open("about:blank")
    requests.clear()
    browser.open(url)
    fill(browser, "pack", {"pack": EXAMPLES / "quiltmesh-pack.json", "root": EXAMPLE_ROOT})
    browser.click("#start")
    assert browser.wait(ANSWER)["good"]
    time.sleep(0.5)
    assert requests == ["/knowledgeops/"], requests

    # Inside another site's page it checks nothing and says why.
    for frame in ("framed", "sandboxed"):
        browser.open(url.replace("127.0.0.1", "localhost") + f"?{frame}")
        browser.call("POST", "/frame", {"id": {ELEMENT: browser.find("iframe")}})
        shown = browser.run("""return {
          page: document.title, text: document.querySelector("main").innerText,
          inputs: [...document.querySelectorAll("input, button")].filter((e) => e.checkVisibility()).length }""")
        assert shown["page"] == "KnowledgeOps checker" and "in its own tab" in shown["text"] and shown["inputs"] == 0, shown


def altered_pages(page, url):
    """The page with other data in place of its WebAssembly or its worker. Its policy stays."""
    text = page.read_text(encoding="utf-8")
    broken = re.sub(r'(id="wasm">.{5000}).{2000}', r"\1" + "A" * 2000, text)
    worker = """onmessage = async () => {
      const all = await Promise.allSettled([fetch("%s"), fetch("https://example.com/")]);
      postMessage({ report: { ok: false, errors: all.map((one) => one.status), errors_left_out: 0 } });
    };"""
    connecting = re.sub(r'(id="worker">).*?(</script>)', lambda m: m[1] + worker % url + m[2], text, flags=re.DOTALL)
    assert text not in (broken, connecting)
    return {"broken": broken, "connecting": connecting}


def main():
    parser = argparse.ArgumentParser(description="Compare the browser checker with the command line.")
    parser.add_argument("--driver", default="chromedriver", help="chromedriver, geckodriver or WebKitWebDriver")
    parser.add_argument("--browser", help="the browser's program, if the driver does not find it")
    parser.add_argument("--page", type=Path, default=ROOT / "target/checker.html")
    parser.add_argument("--kops", type=Path, default=ROOT / "target/debug" / ("kops-pack.exe" if os.name == "nt" else "kops-pack"))
    parser.add_argument("--edits", type=int, default=400, help="how many random edits to try")
    args = parser.parse_args()
    page = args.page.resolve()

    pages, requests = {}, []

    class Pages(http.server.BaseHTTPRequestHandler):
        def do_GET(self):
            requests.append(self.path)
            found = pages.get(self.path)
            self.send_response(200 if found else 404)
            self.send_header("Content-Type", "text/html; charset=utf-8")
            self.end_headers()
            self.wfile.write(found or b"")

        def log_message(self, *_):
            pass

    server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Pages)
    url = f"http://127.0.0.1:{server.server_port}/knowledgeops/"
    others = altered_pages(page, url)
    others["framed"] = f'<!doctype html><iframe src="{url}"></iframe>'
    others["sandboxed"] = f'<!doctype html><iframe sandbox="allow-scripts" src="{url}"></iframe>'
    pages["/knowledgeops/"] = page.read_bytes()
    pages |= {f"/knowledgeops/?{name}": text.encode() for name, text in others.items()}
    threading.Thread(target=server.serve_forever, daemon=True).start()
    browser = Browser(args.driver, args.browser)
    try:
        with tempfile.TemporaryDirectory() as folder:
            files = Files(Path(folder), args.kops.resolve())
            count = check_cases(browser, url, files)
            print(f"{browser.name}: {count} cases agree with the command line")
            count, accepted = check_random_edits(browser, url, files, args.edits)
            print(f"{browser.name}: {count} random edits agree, {accepted} accepted by both")
            check_page(browser, url, files)
            check_served(browser, url, requests)
            browser.open(page.as_uri())
            fill(browser, "pack", {"pack": EXAMPLES / "quiltmesh-pack.json", "root": EXAMPLE_ROOT})
            browser.click("#start")
            assert browser.wait(ANSWER)["good"], "the page does not work from a local folder"
            print(f"{browser.name}: page behavior is right")
    finally:
        browser.close()
        server.shutdown()


if __name__ == "__main__":
    main()
