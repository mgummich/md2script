## Summary

- 

## Changes

- 

## Verification Checklist

- [ ] `cargo fmt --all -- --check` passes
- [ ] `cargo clippy --all-targets -- -D warnings` passes with zero warnings
- [ ] `cargo test --all-targets` passes (and regression tests added where applicable)
- [ ] `web/engine.wasm` rebuilt if shared core modules changed
- [ ] `node --check` passes on modified `web/*.js` / `plugins/*.js` files
- [ ] Documentation (`docs/` / `README.md`) updated and `mkdocs build --strict` passes
