import { describe, expect, it } from "vitest";

import { formatVersionLine } from "./about-info";

describe("formatVersionLine", () => {
  it("prefixes the runtime version with the label", () => {
    expect(formatVersionLine("0.1.9")).toBe("Versión 0.1.9");
  });

  it("trims surrounding whitespace", () => {
    expect(formatVersionLine("  0.1.9 \n")).toBe("Versión 0.1.9");
  });

  it("rejects an empty version instead of rendering a dangling label", () => {
    expect(() => formatVersionLine("   ")).toThrow("llegó vacía");
  });
});
