---
'@rsvelte/cli': patch
---

`rsvelte lsp` keeps the type checker running between checks instead of starting it for each one, so an idle editor holds more memory. Every check still reads the whole project from the disk again.
