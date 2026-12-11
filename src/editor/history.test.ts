import { describe, expect, it } from "vitest";
import { History } from "./history";

describe("History", () => {
  it("walks back and forward through snapshots", () => {
    const history = new History<string>();
    history.push("a");
    history.push("b");

    expect(history.canUndo).toBe(true);
    expect(history.undo("c")).toBe("b");
    expect(history.undo("b")).toBe("a");
    expect(history.canUndo).toBe(false);
    expect(history.undo("a")).toBeNull();

    expect(history.redo("a")).toBe("b");
    expect(history.redo("b")).toBe("c");
    expect(history.redo("c")).toBeNull();
  });

  it("drops the redo branch after a new change", () => {
    const history = new History<string>();
    history.push("a");
    expect(history.undo("b")).toBe("a");
    history.push("a");
    expect(history.canRedo).toBe(false);
    expect(history.redo("b")).toBeNull();
  });

  it("keeps only the newest snapshots", () => {
    const history = new History<number>(2);
    history.push(1);
    history.push(2);
    history.push(3);
    expect(history.undo(4)).toBe(3);
    expect(history.undo(3)).toBe(2);
    expect(history.undo(2)).toBeNull();
  });

  it("resets both stacks", () => {
    const history = new History<string>();
    history.push("a");
    expect(history.undo("b")).toBe("a");
    history.reset();
    expect(history.canUndo).toBe(false);
    expect(history.canRedo).toBe(false);
  });
});
