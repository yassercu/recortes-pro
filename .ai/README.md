# Capa de continuidad entre harnesses (`.ai/`)

Este directorio es la **fuente única de verdad del estado del proyecto**. No depende del
harness: OpenCode, Claude Code, DeepSeek, Antigravity, Gemini CLI, Kiro y Cursor leen los
mismos ficheros.

## Contrato

| Fichero | Naturaleza | Quién escribe |
|---|---|---|
| `STATE.md` | Único fichero reescribible. ≤ 60 líneas. | Cualquier agente, en cada checkpoint |
| `LESSONS.md` | Append-only. Síntoma → causa raíz → fix | Cualquier agente al descubrir una trampa |
| `DECISIONS.md` | Append-only. ADR corto | Cualquier agente al tomar una decisión estructural |
| `ENV.md` | Estable. Cómo correr/verificar. Sin secretos | Manual |
| `sessions/` | Append-only. Una entrada por sesión | `ai-state checkpoint` |
| `state.json` | Máquina-legible, lo escribe el CLI | `ai-state` |
| `bin/ai-state.mjs` | CLI sin dependencias (Node ≥ 20) | Manual |

## Protocolo

**1. Bootstrap** (al abrir el proyecto)

```bash
node .ai/bin/ai-state.mjs status
```

Lee `STATE.md`, compara `lastCommit` con `git HEAD` y ejecuta la comprobación de divergencia.
Si el resultado es `STALE` o `DIRTY_UNRECORDED`, **no asumas el estado**: reconstrúyelo con
`git log` / `git diff` y decláralo antes de tocar nada.

**2. Checkpoint** (al cerrar cada tarea, no cada mensaje)

```bash
node .ai/bin/ai-state.mjs checkpoint -m "qué se hizo"
```

Sella commit, rama, harness y hora; añade la entrada a `sessions/`; actualiza la cabecera de
`STATE.md`. Un checkpoint con `Verify` en rojo no es válido: declara el fallo en `blockers`.

**3. Handoff** (al terminar la sesión)

```bash
node .ai/bin/ai-state.mjs handoff --next "1. ...; 2. ..."
```

Reescribe `## SIGUIENTE PASO` en forma ejecutable. Se escribe para que **otro harness**
continúe sin preguntar contexto.

## Reglas

- `STATE.md` describe el **presente**, no la historia. La historia va a `sessions/` y `git`.
- Nunca guardar secretos: solo nombres de variables (`ver .env`) y referencias.
- Si `STATE.md` supera 60 líneas, podar a `DECISIONS.md` / `LESSONS.md`.
- Antes de trabajar en paralelo desde dos harnesses, usar `ai-state lock`.
