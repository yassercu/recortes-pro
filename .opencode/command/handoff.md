---
description: Cierra la sesión y deja el estado listo para otro harness
---

Actualiza `## Ahora` y `## SIGUIENTE PASO` de `.ai/STATE.md` con lo realmente hecho (nada de deseos).
Si pisaste una trampa, añádela a `.ai/LESSONS.md`. Si tomaste una decisión estructural, añade un ADR a `.ai/DECISIONS.md`.
Ejecuta `node .ai/bin/ai-state.mjs check`; si falla, decláralo en `blockers` antes de seguir.
Después `checkpoint -m "..."` y `handoff --next "1. ...; 2. ..."`.
Cierra listando los ficheros tocados y lo que queda sin verificar.
