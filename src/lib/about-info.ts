/**
 * Pure helpers for the "Acerca de" dialog.
 */

/** Builds the visible version line; fails fast so an empty version is never shown as "Versión ". */
export function formatVersionLine(version: string): string {
  const trimmed = version.trim();
  if (trimmed.length === 0) {
    throw new Error("La versión de la aplicación llegó vacía.");
  }
  return `Versión ${trimmed}`;
}
