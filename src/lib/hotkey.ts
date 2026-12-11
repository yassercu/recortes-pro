/** Hotkey helpers: build a `Ctrl+Alt+R` string from a keydown event. */

const BARE_MODIFIERS = new Set(["Control", "Alt", "Shift", "Meta", "AltGraph", "CapsLock", "Dead", "Unidentified"]);

/** Map of `KeyboardEvent.code` -> key name accepted by tauri-plugin-global-shortcut. */
const CODE_TO_KEY: Record<string, string> = {
  ArrowUp: "Up",
  ArrowDown: "Down",
  ArrowLeft: "Left",
  ArrowRight: "Right",
  Minus: "Minus",
  Equal: "Equal",
  BracketLeft: "BracketLeft",
  BracketRight: "BracketRight",
  Backslash: "Backslash",
  Semicolon: "Semicolon",
  Quote: "Quote",
  Comma: "Comma",
  Period: "Period",
  Slash: "Slash",
  Backquote: "Backquote",
  Space: "Space",
  Enter: "Enter",
  Tab: "Tab",
  Backspace: "Backspace",
  Delete: "Delete",
  Insert: "Insert",
  Home: "Home",
  End: "End",
  PageUp: "PageUp",
  PageDown: "PageDown",
  Escape: "Escape",
};

export const MIN_MODIFIERS_MESSAGE = "Usa al menos Ctrl, Alt, Shift o Win";

/** Returns the shortcut string for the event, or `null` while only modifiers are held. */
export function hotkeyFromEvent(event: KeyboardEvent): string | null {
  if (BARE_MODIFIERS.has(event.key) || BARE_MODIFIERS.has(event.code)) {
    return null;
  }

  const key = keyFromCode(event.code);
  if (key === null) {
    return null;
  }

  const parts: string[] = [];
  if (event.ctrlKey) parts.push("Ctrl");
  if (event.altKey) parts.push("Alt");
  if (event.shiftKey) parts.push("Shift");
  if (event.metaKey) parts.push("Super");

  if (parts.length === 0) {
    return null;
  }
  parts.push(key);
  return parts.join("+");
}

function keyFromCode(code: string): string | null {
  if (/^Key[A-Z]$/.test(code)) {
    return code.slice(3);
  }
  if (/^Digit[0-9]$/.test(code)) {
    return code.slice(5);
  }
  if (/^Numpad[0-9]$/.test(code)) {
    return `Num${code.slice(6)}`;
  }
  if (/^F([1-9]|1[0-9]|2[0-4])$/.test(code)) {
    return code;
  }
  return CODE_TO_KEY[code] ?? null;
}

/** True when the string looks like something the backend can parse. */
export function isPlausibleHotkey(value: string): boolean {
  const parts = value.split("+").map((part) => part.trim()).filter((part) => part.length > 0);
  if (parts.length < 2) {
    return false;
  }
  const modifiers = new Set(["CTRL", "CONTROL", "ALT", "SHIFT", "SUPER", "CMD", "COMMAND"]);
  return parts.slice(0, -1).every((part) => modifiers.has(part.toUpperCase()));
}
