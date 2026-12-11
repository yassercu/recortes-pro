## Continuidad del proyecto (leer primero)
La fuente única de verdad es `.ai/` (no el historial de sesión).
Al empezar: `node .ai/bin/ai-state.mjs status` + leer `.ai/STATE.md` y `.ai/LESSONS.md`.
Si el veredicto es STALE o hay trabajo sin registrar, reconstruir con git antes de tocar código.
Al cerrar: `checkpoint -m "..."` / `handoff --next "..."`.
No dupliques estado en el chat; confía en `.ai/`.
Usa `lock`/`unlock` para trabajo paralelo.

