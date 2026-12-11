/**
 * Undo/redo over immutable snapshots.
 *
 * The editor hands in the state *before* every mutation, so undo only has to swap
 * snapshots around; nothing here needs to know what a shape is.
 */
export class History<T> {
  private readonly past: T[] = [];
  private readonly future: T[] = [];

  constructor(private readonly limit = 80) {}

  /** Records the state before a change and drops the redo branch. */
  push(previous: T): void {
    this.past.push(previous);
    while (this.past.length > Math.max(1, this.limit)) {
      this.past.shift();
    }
    this.future.length = 0;
  }

  /** Returns the previous state (and remembers `current` for redo), or `null`. */
  undo(current: T): T | null {
    const previous = this.past.pop();
    if (previous === undefined) {
      return null;
    }
    this.future.push(current);
    return previous;
  }

  /** Returns the state that was undone, or `null`. */
  redo(current: T): T | null {
    const next = this.future.pop();
    if (next === undefined) {
      return null;
    }
    this.past.push(current);
    return next;
  }

  get canUndo(): boolean {
    return this.past.length > 0;
  }

  get canRedo(): boolean {
    return this.future.length > 0;
  }

  reset(): void {
    this.past.length = 0;
    this.future.length = 0;
  }
}
