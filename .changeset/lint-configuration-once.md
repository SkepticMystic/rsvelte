---
'@rsvelte/cli': patch
---

`rsvelte lint` reads a project's `svelte.config.*` and `vite.config.*` once, not once for each component, and builds the Svelte linter's configuration once for all files it applies to. Lint is about twice as fast, and about four times as fast with `env` in the configuration.
