# Contributing to Dixie

Contributions are welcome — from bug fixes and UI translations to community avatar packs.

## Community avatar packs

Avatar packs live in `ui/public/avatars/<id>/` and don't require touching any Rust or TypeScript code.
Read [docs/avatars.md](docs/avatars.md) for the exact format, Midjourney/inpaint workflow, and size limits, then validate before opening a PR:

```bash
python3 tools/avatar/check.py ui/public/avatars/<id> --preview preview.png
```

Attach `preview.png` to your pull request description.

## UI translations

Panel strings live in `decky/src/i18n.ts` and automatically follow Steam's UI language.
Keep labels short (≤ 18 chars) and descriptions to one line (~38 chars) so they fit cleanly in the 268 px Steam Deck Quick Access panel.

## Local development

```bash
# Rust core tests
cargo test --locked

# Web UI build
cd ui && npm ci && npm run build

# Decky panel tests, build, and typecheck
cd decky && pnpm install --frozen-lockfile && pnpm test && pnpm run build && npx tsc --noEmit

# Full Steam Deck plugin zip (requires Docker)
./deploy/deck/build.sh
```

## Pull requests

- Keep PRs focused on a single change.
- Run the checks above before submitting (CI runs them on every PR).
- Never commit API keys, `.env` files, or build artifacts.
