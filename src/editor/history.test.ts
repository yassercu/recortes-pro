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

  it("keeps at least one snapshot when the limit is zero", () => {
    const history = new History<number>(0);
    history.push(1);
    history.push(2);
    expect(history.undo(3)).toBe(2);
    expect(history.canUndo).toBe(false);
  });

  it("keeps exactly one snapshot with a limit of one", () => {
    const history = new History<number>(1);
    history.push(1);
    history.push(2);
    expect(history.undo(3)).toBe(2);
    expect(history.canUndo).toBe(false);
  });

  it("keeps only the newest snapshots after many pushes", () => {
    const history = new History<number>(3);
    for (let i = 1; i <= 10; i += 1) {
      history.push(i);
    }
    const undone: number[] = [];
    let state: number | null = 11;
    while (state !== null) {
      const previous = history.undo(state);
      if (previous === null) {
        break;
      }
      undone.push(previous);
      state = previous;
    }
    expect(undone).toEqual([10, 9, 8]);
  });

  it("does not grow past the limit across undo/redo cycles", () => {
    const history = new History<number>(2);
    history.push(1);
    history.push(2);
    expect(history.undo(3)).toBe(2);
    expect(history.canRedo).toBe(true);
    expect(history.redo(2)).toBe(3);
    expect(history.canRedo).toBe(false);
    history.push(3);
    expect(history.undo(4)).toBe(3);
    expect(history.undo(3)).toBe(2);
    expect(history.canUndo).toBe(false);
  });
});
