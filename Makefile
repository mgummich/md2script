# Standardized developer interface for md2script
RUSTUP_BIN := $(shell if [ -x /opt/homebrew/opt/rustup/bin/cargo ]; then echo /opt/homebrew/opt/rustup/bin/; elif [ -x "$(HOME)/.cargo/bin/cargo" ]; then echo "$(HOME)/.cargo/bin/"; fi)
CARGO ?= cargo
RUSTC_WASM ?= $(RUSTUP_BIN)rustc
CARGO_WASM ?= $(RUSTUP_BIN)cargo
CARGO_FLAGS ?=
WEB_DIR ?= src/web

.PHONY: setup dev fmt lint test test-web test-browser check build wasm docs-serve docs-build docs-check clean

setup:
	rustup component add rustfmt clippy
	rustup target add wasm32-unknown-unknown

dev:
	$(CARGO) run $(CARGO_FLAGS) -- serve --host 127.0.0.1 --port 3000

fmt:
	$(CARGO) fmt --all

lint:
	$(CARGO) fmt --all -- --check
	$(CARGO) clippy $(CARGO_FLAGS) --all-targets -- -D warnings
	@for f in $(WEB_DIR)/*.js; do node --check "$$f" || exit 1; done

test-web:
	node --test tests/web/room_sync.test.mjs

# Drives a real Chrome against a throwaway server and workspace.
test-browser:
	$(CARGO) build $(CARGO_FLAGS)
	node --test tests/web/browser_smoke.mjs

test: test-web
	$(CARGO) test $(CARGO_FLAGS) --all-targets
	$(CARGO) test $(CARGO_FLAGS) --doc

check: lint test

wasm:
	RUSTFLAGS="-C opt-level=z" RUSTC=$(RUSTC_WASM) $(CARGO_WASM) build $(CARGO_FLAGS) --target wasm32-unknown-unknown --release --lib
	cp target/wasm32-unknown-unknown/release/md2script.wasm $(WEB_DIR)/engine.wasm

build:
	$(CARGO) build $(CARGO_FLAGS) --release --locked --bin md2script

docs-serve:
	@if [ -x .venv/bin/mkdocs ]; then .venv/bin/mkdocs serve; \
	elif command -v mkdocs >/dev/null 2>&1; then mkdocs serve; \
	elif command -v uv >/dev/null 2>&1; then uv run --with-requirements docs/requirements.txt mkdocs serve; \
	else echo "Install MkDocs first: pip install -r docs/requirements.txt"; exit 1; fi

docs-build:
	@if [ -x .venv/bin/mkdocs ]; then .venv/bin/mkdocs build --strict; \
	elif command -v mkdocs >/dev/null 2>&1; then mkdocs build --strict; \
	elif command -v uv >/dev/null 2>&1; then uv run --with-requirements docs/requirements.txt mkdocs build --strict; \
	else echo "Install MkDocs first: pip install -r docs/requirements.txt"; exit 1; fi

docs-check:
	$(CARGO) test $(CARGO_FLAGS) --doc
	$(CARGO) run $(CARGO_FLAGS) --example compile_screenplay
	@$(CARGO) run $(CARGO_FLAGS) --quiet -- export --help > /tmp/md2script_export_help.txt
	@python3 -c '\
import pathlib, re; \
root = pathlib.Path("."); \
mk_path = root / "mkdocs.yml"; \
docs_base = root / "docs"; \
nav_files = re.findall(r":\s*([A-Za-z0-9_./-]+\.md)\b", mk_path.read_text()); \
assert nav_files, "No nav entries found in mkdocs.yml"; \
missing_nav = [nf for nf in nav_files if not (docs_base / nf).is_file()]; \
assert not missing_nav, f"Missing MkDocs nav targets: {missing_nav}"; \
all_docs = sorted(str(p.relative_to(docs_base)).replace("\\\\", "/") for p in docs_base.rglob("*.md")); \
assert sorted(nav_files) == all_docs, f"Unlisted docs files: {set(all_docs) ^ set(nav_files)}"; \
help_txt = pathlib.Path("/tmp/md2script_export_help.txt").read_text(); \
cli_doc = (docs_base / "reference/cli.md").read_text(); \
flags = sorted(set(re.findall(r"(--[a-z0-9-]+)", help_txt)) - {"--help", "--version"}); \
undocumented = [fl for fl in flags if fl not in cli_doc]; \
assert not undocumented, f"Undocumented CLI export flags in docs/reference/cli.md: {undocumented}"; \
fence_re = re.compile(r"```.*?```|`[^`\n]+`", re.S); \
link_re = re.compile(r"!?\[[^\]]*\]\(([^)#]+)(?:#[^)]+)?\)"); \
md_files = list(docs_base.rglob("*.md")) + [root / "README.md", root / "AGENTS.md", root / ".github/CONTRIBUTING.md", root / ".github/SECURITY.md"]; \
broken = []; \
[broken.append((str(p), t)) for p in md_files if p.exists() for t in link_re.findall(fence_re.sub("", p.read_text())) if not t.startswith(("http://", "https://", "mailto:")) and not (p.parent / t).resolve().exists()]; \
assert not broken, f"Broken Markdown links: {broken}"; \
print(f"Verified {len(nav_files)} Diataxis docs, {len(flags)} CLI flags, and {len(md_files)} Markdown link graphs.")'

clean:
	$(CARGO) clean
	rm -rf site .workspace
