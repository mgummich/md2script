## Summary

- 

## Changes

- 

## Verification Checklist

- [ ] `make check` passes (`rustfmt --check` + `clippy -D warnings` + JS syntax + unit/integration tests)
- [ ] `make wasm` executed if shared core modules (`parser`, `rendering`, `craft`, `collab`) changed
- [ ] `make docs-check` passes (doctests, `examples/`, CLI flag parity, and Markdown links)
- [ ] `mkdocs build --strict` (`make docs-build`) passes if `docs/` or `mkdocs.yml` changed
