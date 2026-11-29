import { describe, it, expect } from "vitest";
import { cents, money, emptyPosition } from "./domain";
describe("currency integrity", () => {
  it("parses cents without floating point rounding", () => {
    expect(cents("12.34")).toBe(1234);
    expect(cents("0.01")).toBe(1);
    expect(cents("9.1")).toBe(910);
  });
  it("rejects ambiguous or unsafe amounts", () => {
    for (const s of ["-1", "1.001", "1e3", "NaN", "", "10000001"]) {
      expect(() => cents(s)).toThrow();
    }
  });
  it("labels all displayed money and preserves unpriced", () => {
    expect(money(0, "CAD")).toBe("CAD 0.00");
    expect(money(null, "CAD")).toBe("Not priced");
    expect(money(100, "USD")).toBe("USD 1.00");
  });
  it("creates independent empty records", () => {
    const a = emptyPosition();
    a.card.player = "changed";
    expect(emptyPosition().card.player).toBe("");
  });
});
