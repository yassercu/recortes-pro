@./AGENTS.md
@./.ai/STATE.md

La fuente única es `.ai/`. Al empezar ejecuta `node .ai/bin/ai-state.mjs status` y lee `.ai/STATE.md` + `.ai/LESSONS.md`; si STALE o hay trabajo sin registrar, reconstruye con git. Al cerrar usa `checkpoint -m` / `handoff --next`.
