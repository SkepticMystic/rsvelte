---
'@rsvelte/cli': patch
---

`rsvelte lsp` shows the type errors of the open files about 0.3 s after an edit, also in a project of 1,300 components. It checks the whole project once a person pauses, and at the latest after five seconds. A new edit stops a check of the whole project that still runs.
