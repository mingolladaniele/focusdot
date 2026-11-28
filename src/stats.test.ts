import { describe, expect, it } from "vitest";
import {
  statFocusTodayValue,
  statPeriodMinutesValue,
  statStreakValue,
  statWeekValue
} from "./stats";

describe("stats tile values", () => {
  it("formats focus minutes today", () => {
    expect(statFocusTodayValue(0)).toBe("0m");
    expect(statFocusTodayValue(45)).toBe("45m");
    expect(statFocusTodayValue(125)).toBe("2h 5m");
  });

  it("formats streak days", () => {
    expect(statStreakValue(0)).toBe("0d");
    expect(statStreakValue(1)).toBe("1d");
    expect(statStreakValue(7)).toBe("7d");
  });

  it("formats week minutes", () => {
    expect(statWeekValue(0)).toBe("0h 0m");
    expect(statWeekValue(80)).toBe("1h 20m");
  });
});

describe("statPeriodMinutesValue", () => {
  it("formats period minutes as hours and minutes", () => {
    expect(statPeriodMinutesValue(0)).toBe("0h 0m");
    expect(statPeriodMinutesValue(80)).toBe("1h 20m");
    expect(statPeriodMinutesValue(599)).toBe("9h 59m");
  });

  it("drops minutes from 10 hours up", () => {
    expect(statPeriodMinutesValue(600)).toBe("10h");
    expect(statPeriodMinutesValue(3688)).toBe("61h");
  });
});

describe("statWeekValue", () => {
  it("delegates to statPeriodMinutesValue", () => {
    expect(statWeekValue(80)).toBe(statPeriodMinutesValue(80));
  });
});
