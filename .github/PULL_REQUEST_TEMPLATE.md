## Summary

<!-- Briefly describe what this PR changes and why. -->

## Checklist

- [ ] `cargo test --locked` passes (if Rust core changed)
- [ ] `cd decky && pnpm test && pnpm run build && npx tsc --noEmit` passes (if panel changed)
- [ ] `python3 tools/avatar/check.py --all` passes (if avatar packs changed)
- [ ] If adding/updating an avatar pack, attach the `check.py --preview` strip below
