# FenixSSA/BIMCraft fork instructions

Before doing any work, read the current [CLAUDE.md](./CLAUDE.md). Then read the nearest `CLAUDE.md` files for the areas you will touch and the relevant [area documentation](./docs/areas/). Follow their architecture, validation, testing and clean-room rules. The linked upstream instructions apply as written in the current checkout, including after upstream updates.

## Fork development

- Keep `main` a clean mirror of `IPedrax/BIMCraft`. Sync upstream through `main`, then merge the updates into `dev` while preserving the fork's changes.
- Use `dev` as FenixSSA's working integration branch. Create a work branch from `dev` only when explicitly requested for a task. Sergey sets the scope and process for internal PRs into `dev`. The upstream architecture and code quality rules apply to all fork work.

## Fork checks

- For small changes, run formatting and the relevant tests for the affected module. Reuse valid incremental build artifacts and avoid duplicating the same validation locally and on GitHub.
- Run the full suite only when Sergey explicitly asks for it, at an agreed release, or as required for an upstream PR. A dev integration normally gets targeted checks and a Mac smoke run. Use `[dev-ci]` in the head commit message on a push to `dev` only for an explicitly approved full run. Upstream PRs follow the upstream checks.

## Pull requests to IPedrax/BIMCraft

- Read the current [Contributing guide](https://github.com/IPedrax/BIMCraft/wiki/Contributing) before preparing an upstream PR, including its commit, PR, test, model and effort requirements. Check open upstream issues and PRs for duplicates. Agree on the specific goal and scope with Sergey. For substantial changes, agree on a proposal with Sergey before discussing it upstream.
- Start a clean `fix/...` or `feat/...` branch from current `upstream/main`. Use that branch as the PR head and `IPedrax/BIMCraft:main` as the base. Cherry-pick only relevant, verified commits or reimplement the change on the clean branch. Keep personal customizations, private data and the fork's `AGENTS.md` out of the PR.
- Keep each PR to one fix or feature. Use an English title and English commit messages that describe the result. Run the required tests and visually verify the change as directed by the current upstream guide. Report actual check results, including any failures.
- Open or submit an upstream PR only with Sergey's explicit authorization.
