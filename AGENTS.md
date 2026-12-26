# FenixSSA/BIMCraft fork instructions

Before doing any work, read the current [CLAUDE.md](./CLAUDE.md). Then read the nearest `CLAUDE.md` files for the areas you will touch and the relevant [area documentation](./docs/areas/). Follow their architecture, validation, testing and clean-room rules. The linked upstream instructions apply as written in the current checkout, including after upstream updates.

## Branches

- Keep `main` a clean mirror of `IPedrax/BIMCraft`. Sync upstream through `main`, then merge the updates into `dev` while preserving the fork's changes.
- Work on `dev`. Create a separate branch from `dev` only when explicitly requested for a task.
- Submit broadly applicable changes upstream from a separate branch only with Sergey's approval.

## Fork priorities

- Maintain Russian localization through the built-in i18n system.
- Prioritize RVT 2027 import, engineering and MEP model import, reliability, and macOS support.
- Keep private RVT files, exports, test artifacts, personal data, and RevitMac reverse-engineering results out of Git and out of the clean-room importer.
