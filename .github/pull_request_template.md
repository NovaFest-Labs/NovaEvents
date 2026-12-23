## Linked issue

Closes #

## Summary

<!-- What does this PR change, and why? -->

## Test plan

<!-- How did you verify this? List tests added/run or manual steps. -->

## Checklist

- [ ] I linked the related issue above
- [ ] `cargo fmt --all -- --check` passes
- [ ] `cargo clippy --all-targets -- -D warnings` passes
- [ ] `cargo test` passes
- [ ] `cargo build --target wasm32v1-none --release` passes
- [ ] If SDK files changed, `npx tsc --noEmit` passes in `sdk/`
- [ ] If SDK files changed, `npm run build` passes in `sdk/`
- [ ] If SDK files changed, `npm test` passes in `sdk/`
