# Decisiones (ADR)

Append-only. Formato: contexto / decisión / consecuencia. No se reescriben: si cambian, se añade
una nueva que supersede. Solo decisiones estructurales, no cada commit.

## ADR-000 — Capa de estado `.ai/`
**Contexto:** el proyecto se trabaja desde varios harness (OpenCode, Claude Code, DeepSeek,
Gemini, Antigravity, Kiro, Cursor) y el contexto se perdía al cambiar.
**Decisión:** `STATE.md` + `LESSONS.md` + `DECISIONS.md` + `sessions/` versionados en git; cada
harness solo lleva un puntero y dos comandos (`/resume`, `/handoff`).
**Consecuencia:** el estado viaja con el repo. Coste: hay que hacer checkpoint al cerrar; sin
disciplina el `STATE.md` miente.
