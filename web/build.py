"""Build the browser checker as one HTML file.

    python3 web/build.py [--out FILE]

The file holds the page, its script and the checks as WebAssembly, and loads nothing
else. Builds of the same source on the same kind of computer give the same bytes, in any
folder.
"""

import argparse
import base64
import hashlib
import os
import subprocess
from pathlib import Path

WEB = Path(__file__).resolve().parent
ROOT = WEB.parent
TARGET = ROOT / "target"
# The checks get at most this much memory. A file that needs more is refused.
MEMORY = 1 << 30


def build_wasm():
    """Compile the checks with the compiler that rust-toolchain.toml names."""
    # A build run through `cargo` or `rustup run` would pass its own compiler on.
    env = {k: v for k, v in os.environ.items() if k not in ("RUSTUP_TOOLCHAIN", "RUSTFLAGS", "CARGO_BUILD_RUSTFLAGS")}
    sysroot = subprocess.run(
        ["rustc", "--print", "sysroot"], cwd=WEB, env=env, check=True, capture_output=True, text=True
    ).stdout.strip()
    cargo = Path(env.get("CARGO_HOME") or Path.home() / ".cargo")
    flags = [f"-Clink-arg=--max-memory={MEMORY}"]
    for path, name in [(cargo, "cargo"), (ROOT, "knowledgeops"), (sysroot, "rust")]:
        flags.append(f"--remap-path-prefix={path}=/{name}")
    env["CARGO_ENCODED_RUSTFLAGS"] = "\x1f".join(flags)
    subprocess.run(
        ["cargo", "build", "--locked", "--profile", "web", "--target", "wasm32-unknown-unknown",
         "--package", "knowledgeops-checker", "--target-dir", str(TARGET)],
        cwd=WEB, env=env, check=True,
    )  # fmt: skip
    return (TARGET / "wasm32-unknown-unknown/web/knowledgeops_checker.wasm").read_bytes()


def source(text):
    """The policy source that allows one inline script or style."""
    digest = hashlib.sha256(text.encode()).digest()
    return f"'sha256-{base64.b64encode(digest).decode()}'"


def build_page(wasm):
    read = lambda name: (WEB / name).read_text(encoding="utf-8")
    style, script = read("page.css"), read("page.js")
    parts = {
        "policy": "; ".join([
            "default-src 'none'",
            f"script-src {source(script)} 'wasm-unsafe-eval'",
            f"style-src {source(style)}",
            "worker-src blob:",
            "base-uri 'none'",
            "form-action 'none'",
        ]),
        "style": style,
        "worker": read("worker.js"),
        "wasm": base64.b64encode(wasm).decode(),
        "script": script,
    }  # fmt: skip
    page = read("page.html")
    for name, text in parts.items():
        assert page.count(f"{{{{{name}}}}}") == 1 and "</script" not in text and "</style" not in text
        page = page.replace(f"{{{{{name}}}}}", text)
    return page.encode()


def main():
    parser = argparse.ArgumentParser(description="Build the browser checker as one HTML file.")
    parser.add_argument("--out", type=Path, default=TARGET / "checker.html")
    out = parser.parse_args().out
    wasm = build_wasm()
    page = build_page(wasm)
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_bytes(page)
    print(f"{out}: {len(page):,} bytes, of which WebAssembly {len(wasm):,} before encoding")
    print(f"sha256: {hashlib.sha256(page).hexdigest()}")


if __name__ == "__main__":
    main()
