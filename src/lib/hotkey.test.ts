import { describe, expect, it } from "vitest";
import { hotkeyFromEvent, isPlausibleHotkey } from "./hotkey";

/** Minimal KeyboardEvent shape used to build events without a DOM. */
interface KeyInit {
  key: string;
  code: string;
  ctrlKey: boolean;
  altKey: boolean;
  shiftKey: boolean;
  metaKey: boolean;
}

function keyEvent(init: Partial<KeyInit>): KeyboardEvent {
  const base: KeyInit = {
    key: "",
    code: "",
    ctrlKey: false,
    altKey: false,
    shiftKey: false,
    metaKey: false,
  };
  return { ...base, ...init } as unknown as KeyboardEvent;
}

describe("hotkeyFromEvent", () => {
  it("builds modifier+key strings for letters, digits, function and special keys", () => {
    expect(hotkeyFromEvent(keyEvent({ key: "r", code: "KeyR", ctrlKey: true, altKey: true }))).toBe(
      "Ctrl+Alt+R",
    );
    expect(hotkeyFromEvent(keyEvent({ key: "5", code: "Digit5", ctrlKey: true }))).toBe("Ctrl+5");
    expect(
      hotkeyFromEvent(keyEvent({ key: "F5", code: "F5", ctrlKey: true, shiftKey: true })),
    ).toBe("Ctrl+Shift+F5");
    expect(hotkeyFromEvent(keyEvent({ key: " ", code: "Space", ctrlKey: true }))).toBe("Ctrl+Space");
    expect(hotkeyFromEvent(keyEvent({ key: "ArrowUp", code: "ArrowUp", altKey: true }))).toBe(
      "Alt+Up",
    );
    expect(hotkeyFromEvent(keyEvent({ key: "1", code: "Numpad1", ctrlKey: true }))).toBe(
      "Ctrl+Num1",
    );
    expect(hotkeyFromEvent(keyEvent({ key: "r", code: "KeyR", metaKey: true }))).toBe("Super+R");
    expect(
      hotkeyFromEvent(
        keyEvent({ key: "PageDown", code: "PageDown", ctrlKey: true, altKey: true }),
      ),
    ).toBe("Ctrl+Alt+PageDown");
  });

  it("returns null while only modifiers are held or no modifier is pressed", () => {
    expect(hotkeyFromEvent(keyEvent({ key: "Control", code: "ControlLeft", ctrlKey: true }))).toBeNull();
    expect(hotkeyFromEvent(keyEvent({ key: "Alt", code: "AltLeft", altKey: true }))).toBeNull();
    expect(hotkeyFromEvent(keyEvent({ key: "Shift", code: "ShiftRight", shiftKey: true }))).toBeNull();
    expect(hotkeyFromEvent(keyEvent({ key: "Meta", code: "MetaLeft", metaKey: true }))).toBeNull();
    expect(hotkeyFromEvent(keyEvent({ key: "CapsLock", code: "CapsLock", ctrlKey: true }))).toBeNull();
    expect(hotkeyFromEvent(keyEvent({ key: "r", code: "KeyR" }))).toBeNull();
  });

  it("returns null for unmapped or out-of-range codes", () => {
    expect(
      hotkeyFromEvent(keyEvent({ key: "€", code: "IntlBackslash", ctrlKey: true })),
    ).toBeNull();
    expect(hotkeyFromEvent(keyEvent({ key: "F25", code: "F25", ctrlKey: true }))).toBeNull();
    expect(hotkeyFromEvent(keyEvent({ key: "", code: "", ctrlKey: true }))).toBeNull();
  });

  it("round-trips every built hotkey through isPlausibleHotkey", () => {
    const events: Partial<KeyInit>[] = [
      { key: "r", code: "KeyR", ctrlKey: true, altKey: true },
      { key: "s", code: "KeyS", ctrlKey: true, shiftKey: true },
      { key: "F12", code: "F12", ctrlKey: true, altKey: true, shiftKey: true },
      { key: "ArrowDown", code: "ArrowDown", altKey: true },
      { key: " ", code: "Space", ctrlKey: true, metaKey: true },
      { key: "1", code: "Digit1", ctrlKey: true },
      { key: "End", code: "End", ctrlKey: true, altKey: true },
    ];
    for (const init of events) {
      const built = hotkeyFromEvent(keyEvent(init));
      expect(built, JSON.stringify(init)).not.toBeNull();
      expect(isPlausibleHotkey(built as string), built ?? "").toBe(true);
    }
  });
});

describe("isPlausibleHotkey", () => {
  it("accepts modifier+key combinations, including aliases", () => {
    expect(isPlausibleHotkey("Ctrl+R")).toBe(true);
    expect(isPlausibleHotkey("Ctrl+Alt+R")).toBe(true);
    expect(isPlausibleHotkey("Alt+Shift+Space")).toBe(true);
    expect(isPlausibleHotkey("Super+Ctrl+F5")).toBe(true);
    expect(isPlausibleHotkey("Control+Alt+Delete")).toBe(true);
    expect(isPlausibleHotkey("  Ctrl + R  ")).toBe(true);
  });

  it("rejects bare keys, empty strings and unknown modifiers", () => {
    expect(isPlausibleHotkey("")).toBe(false);
    expect(isPlausibleHotkey("R")).toBe(false);
    expect(isPlausibleHotkey("Ctrl+")).toBe(false);
    expect(isPlausibleHotkey("++")).toBe(false);
    expect(isPlausibleHotkey("Foo+R")).toBe(false);
    expect(isPlausibleHotkey("Win+R")).toBe(false);
  });
});
