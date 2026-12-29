---
'@rsvelte/cli': patch
---

`rsvelte lint` evaluates a project's `svelte.config.*` and `vite.config.*` once, not once for each component, and builds the Svelte linter's configuration once for all files it applies to. On `shadcn-svelte` and `flowbite-svelte`, lint uses 32% to 57% less CPU time, and 70% to 78% less with `env` in the configuration.
