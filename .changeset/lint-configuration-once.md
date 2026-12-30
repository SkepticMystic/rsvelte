---
'@rsvelte/cli': patch
---

Make `rsvelte lint` faster: files with the same rules, settings and globals now share one configuration of the Svelte linter. The gain is largest with `env` in the configuration.
