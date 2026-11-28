import { screen } from "@testing-library/dom";
import userEvent from "@testing-library/user-event";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { beforeEach, describe, expect, it, vi } from "vitest";
import {
  applyTimerSnapshot,
  bootstrap,
  chipLabel,
  fitWindowToContent,
  mainActionFor,
  presetLabel,
  shouldRefreshStatsAfterTick,
  showsStop,
  showView,
  type TimerSnapshot
} from "./main";

const invoke = vi.fn();
const listen = vi.fn();

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invoke(...args)
}));

vi.mock("@tauri-apps/api/event", () => ({
  listen: (...args: unknown[]) => listen(...args)
}));

vi.mock("@tauri-apps/api/app", () => ({
  getVersion: () => Promise.resolve("0.1.5")
}));

/** The real dashboard markup, so tests and index.html cannot drift apart. */
const APP_HTML = (() => {
  const html = readFileSync(resolve(__dirname, "../index.html"), "utf8");
  const start = html.indexOf('<main id="app">');
  const end = html.indexOf("</main>") + "</main>".length;
  return html.slice(start, end);
})();

/** Presets live at the bottom of Settings: open the view, then the collapsed section. */
function openPresets(): void {
  showView("settings");
  document.querySelector<HTMLDetailsElement>("[data-testid='presets-section']")!.open = true;
}

beforeEach(() => {
  document.body.innerHTML = APP_HTML;
  invoke.mockReset();
  listen.mockReset();
  listen.mockResolvedValue(() => {});
});

describe("shouldRefreshStatsAfterTick", () => {
  const focusSnap = (): TimerSnapshot => ({
    phase: "Focus",
    running: true,
    remaining_seconds: 60,
    focus_minutes: 25,
    break_minutes: 5,
    cycles_remaining: 0,
    auto_start_next: false,
    overtime_seconds: 0
  });

  const breakSnap = (): TimerSnapshot => ({
    phase: "Break",
    running: true,
    remaining_seconds: 300,
    focus_minutes: 25,
    break_minutes: 5,
    cycles_remaining: 0,
    auto_start_next: false,
    overtime_seconds: 0
  });

  it("returns true when previous Focus or Overtime and payload Break", () => {
    expect(shouldRefreshStatsAfterTick("Focus", breakSnap())).toBe(true);
    expect(shouldRefreshStatsAfterTick("Overtime", breakSnap())).toBe(true);
    expect(shouldRefreshStatsAfterTick(undefined, breakSnap())).toBe(false);
    expect(shouldRefreshStatsAfterTick("Focus", focusSnap())).toBe(false);
    expect(shouldRefreshStatsAfterTick("Break", focusSnap())).toBe(false);
    expect(shouldRefreshStatsAfterTick("Idle", focusSnap())).toBe(false);
  });
});

describe("overtime UI", () => {
  it("shows +MM:SS and Overtime label during overtime", () => {
    applyTimerSnapshot({
      phase: "Overtime",
      running: true,
      remaining_seconds: 0,
      focus_minutes: 25,
      break_minutes: 5,
      cycles_remaining: 0,
      auto_start_next: false,
      overtime_seconds: 125
    });

    expect(screen.getByTestId("timer-phase").textContent).toBe("Overtime");
    expect(screen.getByTestId("timer-display").textContent).toBe("+02:05");
    expect(document.getElementById("app")?.getAttribute("data-phase")).toBe("Overtime");

    expect(screen.getByTestId("btn-main").textContent?.trim()).toBe("Finish focus");
    expect((screen.getByTestId("btn-stop") as HTMLButtonElement).hidden).toBe(true);
  });

  it("refreshes stats when overtime ends into break", () => {
    expect(shouldRefreshStatsAfterTick("Overtime", {
      phase: "Break",
      running: true,
      remaining_seconds: 300,
      focus_minutes: 25,
      break_minutes: 5,
      cycles_remaining: 0,
      auto_start_next: false,
      overtime_seconds: 0
    })).toBe(true);
  });
});

describe("dashboard layout", () => {
  it("places statistics immediately after the timer", () => {
    const sections = Array.from(
      document.querySelectorAll<HTMLElement>("[data-testid='dashboard-view'] > section")
    );
    const timerIdx = sections.findIndex((s) => s.classList.contains("timer-card"));
    const statsIdx = sections.findIndex((s) => s.classList.contains("stats-card"));
    expect(timerIdx).toBeGreaterThanOrEqual(0);
    expect(statsIdx).toBe(timerIdx + 1);
  });

  it("opens on the dashboard with settings hidden, and presets live in settings", () => {
    expect(screen.getByTestId("dashboard-view").hidden).toBe(false);
    expect(screen.getByTestId("settings-view").hidden).toBe(true);
    expect((screen.getByTestId("presets-section") as HTMLDetailsElement).open).toBe(false);
    expect(screen.getByTestId("settings-view").contains(screen.getByTestId("presets-section"))).toBe(true);
    expect(screen.getByTestId("dashboard-view").contains(screen.getByTestId("presets-section"))).toBe(false);
  });

  it("shows the four statistics columns and no year or session count", () => {
    const labels = Array.from(
      document.querySelectorAll<HTMLElement>(".stats-card .stats-period-label")
    ).map((el) => el.textContent);
    expect(labels).toEqual(["Today", "Week", "Month", "Streak"]);
    expect(document.querySelector("[data-testid='focus-this-year']")).toBeNull();
    expect(document.querySelector("[data-testid='sessions-today']")).toBeNull();
  });

  it("keeps hints only where the label alone is not enough", () => {
    const hints = Array.from(
      document.querySelectorAll<HTMLElement>("[data-testid='settings-view'] .toggle-hint")
    ).map((el) => el.textContent);
    expect(hints).toEqual([
      "Keep counting after 0:00 until you press Finish focus.",
      "Deletes every logged session."
    ]);
  });
});

describe("settings window", () => {
  it("renders mm:ss countdown and phase from snapshot", () => {
    applyTimerSnapshot({
      phase: "Focus",
      running: true,
      remaining_seconds: 125,
      focus_minutes: 25,
      break_minutes: 5,
      cycles_remaining: 0,
      auto_start_next: false,
      overtime_seconds: 0
    });

    expect(screen.getByTestId("timer-phase").textContent).toBe("Focus");
    expect(screen.getByTestId("timer-display").textContent).toBe("02:05");
    expect(document.getElementById("app")?.getAttribute("data-phase")).toBe("Focus");
    expect(screen.getByTestId("btn-main").textContent?.trim()).toBe("Pause");
  });

  it("offers Start focus now during a break with cycles left", () => {
    applyTimerSnapshot({
      phase: "Break",
      running: true,
      remaining_seconds: 300,
      focus_minutes: 25,
      break_minutes: 5,
      cycles_remaining: 1,
      auto_start_next: true,
      overtime_seconds: 0
    });

    expect(screen.getByTestId("btn-main").textContent?.trim()).toBe("Start focus now");
    expect((screen.getByTestId("btn-stop") as HTMLButtonElement).hidden).toBe(false);
  });

  it("updates progress rail and paused state from snapshot", () => {
    const snap = {
      phase: "Focus" as const,
      running: true,
      remaining_seconds: 750,
      focus_minutes: 25,
      break_minutes: 5,
      cycles_remaining: 0,
      auto_start_next: false,
      overtime_seconds: 0
    };
    applyTimerSnapshot(snap);
    const rail = document.querySelector<HTMLElement>(".timer-card .rail-fill");
    expect(rail?.style.width).toBe("50%");
    expect(document.getElementById("app")?.getAttribute("data-running")).toBe("true");

    applyTimerSnapshot({ ...snap, running: false });
    expect(document.getElementById("app")?.getAttribute("data-running")).toBe("false");
    expect(screen.getByTestId("timer-phase").textContent).toBe("Focus (paused)");
  });

  it("invokes pause_timer when Pause is clicked", async () => {
    invoke.mockImplementation((cmd: string) => {
      if (cmd === "get_stats") {
        return Promise.resolve({
          sessionsToday: 0,
          focusMinutesToday: 0,
          focusMinutesThisWeek: 0,
          focusMinutesThisMonth: 0,
          focusMinutesThisYear: 0,
          currentStreakDays: 0
        });
      }
      if (cmd === "list_presets") return Promise.resolve([]);
      if (cmd === "get_app_settings") {
        return Promise.resolve({
          autoStartNextFocusAfterBreak: false,
          notificationsEnabled: true,
          overtimeTrackingEnabled: false
        });
      }
      if (cmd === "is_autostart_enabled") return Promise.resolve(false);
      if (cmd === "get_timer") {
        return Promise.resolve({
          phase: "Focus",
          running: true,
          remaining_seconds: 60,
          focus_minutes: 25,
          break_minutes: 5,
          cycles_remaining: 0,
          auto_start_next: false,
          overtime_seconds: 0
        });
      }
      return Promise.resolve(undefined);
    });

    await bootstrap();
    await userEvent.click(screen.getByTestId("btn-main"));

    expect(invoke).toHaveBeenCalledWith("pause_timer");
  });

  it("invokes skip_break when End break is clicked", async () => {
    invoke.mockImplementation((cmd: string) => {
      if (cmd === "get_stats") {
        return Promise.resolve({
          sessionsToday: 0,
          focusMinutesToday: 0,
          focusMinutesThisWeek: 0,
          focusMinutesThisMonth: 0,
          focusMinutesThisYear: 0,
          currentStreakDays: 0
        });
      }
      if (cmd === "list_presets") return Promise.resolve([]);
      if (cmd === "get_app_settings") {
        return Promise.resolve({
          autoStartNextFocusAfterBreak: false,
          notificationsEnabled: true,
          overtimeTrackingEnabled: false
        });
      }
      if (cmd === "is_autostart_enabled") return Promise.resolve(false);
      if (cmd === "get_timer") {
        return Promise.resolve({
          phase: "Break",
          running: true,
          remaining_seconds: 300,
          focus_minutes: 25,
          break_minutes: 5,
          cycles_remaining: 0,
          auto_start_next: false,
          overtime_seconds: 0
        });
      }
      return Promise.resolve(undefined);
    });

    await bootstrap();
    expect(screen.getByTestId("btn-main").textContent?.trim()).toBe("End break");
    await userEvent.click(screen.getByTestId("btn-main"));

    expect(invoke).toHaveBeenCalledWith("skip_break");
  });

  it("loads stats on bootstrap", async () => {
    invoke.mockImplementation((cmd: string) => {
      if (cmd === "get_stats") {
        return Promise.resolve({
          sessionsToday: 2,
          focusMinutesToday: 50,
          focusMinutesThisWeek: 80,
          focusMinutesThisMonth: 320,
          focusMinutesThisYear: 1500,
          currentStreakDays: 3
        });
      }
      if (cmd === "list_presets") return Promise.resolve([]);
      if (cmd === "get_app_settings") {
        return Promise.resolve({
          autoStartNextFocusAfterBreak: false,
          notificationsEnabled: true,
          overtimeTrackingEnabled: false
        });
      }
      if (cmd === "is_autostart_enabled") return Promise.resolve(false);
      if (cmd === "get_timer") {
        return Promise.resolve({
          phase: "Idle",
          running: false,
          remaining_seconds: 0,
          focus_minutes: 0,
          break_minutes: 0,
          cycles_remaining: 0,
          auto_start_next: false,
          overtime_seconds: 0
        });
      }
      return Promise.resolve(undefined);
    });

    await bootstrap();

    expect(screen.getByTestId("focus-today").textContent).toBe("50m");
    expect(screen.getByTestId("streak-days").textContent).toBe("3d");
    expect(screen.getByTestId("focus-this-week").textContent).toBe("1h 20m");
    expect(screen.getByTestId("focus-this-month").textContent).toBe("5h 20m");
    expect(invoke).toHaveBeenCalledWith("get_stats");
  });

  it("does not refresh stats on arbitrary timer-tick (same phase)", async () => {
    let tickCb: ((e: { payload: unknown }) => void | Promise<void>) | undefined;
    listen.mockImplementation((event: string, cb: typeof tickCb) => {
      if (event === "timer-tick") tickCb = cb;
      return Promise.resolve(() => {});
    });

    let statsCalls = 0;
    invoke.mockImplementation((cmd: string) => {
      if (cmd === "get_stats") {
        statsCalls += 1;
        return Promise.resolve({
          sessionsToday: 1,
          focusMinutesToday: 25,
          focusMinutesThisWeek: 25,
          focusMinutesThisMonth: 0,
          focusMinutesThisYear: 0,
          currentStreakDays: 1
        });
      }
      if (cmd === "list_presets") return Promise.resolve([]);
      if (cmd === "get_app_settings") {
        return Promise.resolve({
          autoStartNextFocusAfterBreak: false,
          notificationsEnabled: true,
          overtimeTrackingEnabled: false
        });
      }
      if (cmd === "is_autostart_enabled") return Promise.resolve(false);
      if (cmd === "get_timer") {
        return Promise.resolve({
          phase: "Break",
          running: true,
          remaining_seconds: 300,
          focus_minutes: 25,
          break_minutes: 5,
          cycles_remaining: 0,
          auto_start_next: false,
          overtime_seconds: 0
        });
      }
      return Promise.resolve(undefined);
    });

    await bootstrap();
    const afterBootstrap = statsCalls;

    await tickCb?.({
      payload: {
        phase: "Break",
        running: true,
        remaining_seconds: 299,
        focus_minutes: 25,
        break_minutes: 5,
        cycles_remaining: 0,
        auto_start_next: false,
        overtime_seconds: 0
      }
    });

    expect(statsCalls).toBe(afterBootstrap);
  });

  it("refreshes stats when timer-tick shows focus completed (Focus → Break)", async () => {
    let tickCb: ((e: { payload: unknown }) => void | Promise<void>) | undefined;
    listen.mockImplementation((event: string, cb: typeof tickCb) => {
      if (event === "timer-tick") tickCb = cb;
      return Promise.resolve(() => {});
    });

    let statsCalls = 0;
    invoke.mockImplementation((cmd: string) => {
      if (cmd === "get_stats") {
        statsCalls += 1;
        return Promise.resolve({
          sessionsToday: 2,
          focusMinutesToday: 50,
          focusMinutesThisWeek: 50,
          focusMinutesThisMonth: 0,
          focusMinutesThisYear: 0,
          currentStreakDays: 2
        });
      }
      if (cmd === "list_presets") return Promise.resolve([]);
      if (cmd === "get_app_settings") {
        return Promise.resolve({
          autoStartNextFocusAfterBreak: false,
          notificationsEnabled: true,
          overtimeTrackingEnabled: false
        });
      }
      if (cmd === "is_autostart_enabled") return Promise.resolve(false);
      if (cmd === "get_timer") {
        return Promise.resolve({
          phase: "Focus",
          running: true,
          remaining_seconds: 1,
          focus_minutes: 25,
          break_minutes: 5,
          cycles_remaining: 0,
          auto_start_next: false,
          overtime_seconds: 0
        });
      }
      return Promise.resolve(undefined);
    });

    await bootstrap();
    const afterBootstrap = statsCalls;

    await tickCb?.({
      payload: {
        phase: "Break",
        running: true,
        remaining_seconds: 300,
        focus_minutes: 25,
        break_minutes: 5,
        cycles_remaining: 0,
        auto_start_next: false,
        overtime_seconds: 0
      }
    });

    expect(statsCalls).toBeGreaterThan(afterBootstrap);
    expect(screen.getByTestId("focus-today").textContent).toBe("50m");
  });

  it("saves valid preset through Tauri command", async () => {
    invoke.mockImplementation((cmd: string) => {
      if (cmd === "get_stats") {
        return Promise.resolve({
          sessionsToday: 0,
          focusMinutesToday: 0,
          focusMinutesThisWeek: 0,
          focusMinutesThisMonth: 0,
          focusMinutesThisYear: 0,
          currentStreakDays: 0
        });
      }
      if (cmd === "list_presets") return Promise.resolve([]);
      if (cmd === "get_app_settings") {
        return Promise.resolve({
          autoStartNextFocusAfterBreak: false,
          notificationsEnabled: true,
          overtimeTrackingEnabled: false
        });
      }
      if (cmd === "is_autostart_enabled") return Promise.resolve(false);
      if (cmd === "get_timer") {
        return Promise.resolve({
          phase: "Idle",
          running: false,
          remaining_seconds: 0,
          focus_minutes: 0,
          break_minutes: 0,
          cycles_remaining: 0,
          auto_start_next: false,
          overtime_seconds: 0
        });
      }
      return Promise.resolve(undefined);
    });
    await bootstrap();
    openPresets();

    await userEvent.type(screen.getByLabelText("Name"), "Focus");
    expect((screen.getByLabelText("Focus (min)") as HTMLInputElement).value).toBe("25");
    expect((screen.getByLabelText("Break (min)") as HTMLInputElement).value).toBe("5");
    await userEvent.click(screen.getByRole("button", { name: "Save preset" }));

    expect(invoke).toHaveBeenCalledWith("save_preset", {
      input: {
        name: "Focus",
        focusMinutes: 25,
        breakMinutes: 5,
        cycles: 1
      }
    });
  });

  it("invokes set_notifications_enabled when session notifications toggle changes", async () => {
    invoke.mockImplementation((cmd: string) => {
      if (cmd === "get_stats") {
        return Promise.resolve({
          sessionsToday: 0,
          focusMinutesToday: 0,
          focusMinutesThisWeek: 0,
          focusMinutesThisMonth: 0,
          focusMinutesThisYear: 0,
          currentStreakDays: 0
        });
      }
      if (cmd === "list_presets") return Promise.resolve([]);
      if (cmd === "get_app_settings") {
        return Promise.resolve({
          autoStartNextFocusAfterBreak: false,
          notificationsEnabled: true,
          overtimeTrackingEnabled: false
        });
      }
      if (cmd === "is_autostart_enabled") return Promise.resolve(false);
      if (cmd === "get_timer") {
        return Promise.resolve({
          phase: "Idle",
          running: false,
          remaining_seconds: 0,
          focus_minutes: 0,
          break_minutes: 0,
          cycles_remaining: 0,
          auto_start_next: false,
          overtime_seconds: 0
        });
      }
      return Promise.resolve(undefined);
    });

    await bootstrap();

    const cb = document.querySelector<HTMLInputElement>("#notifications-enabled")!;
    cb.checked = false;
    cb.dispatchEvent(new Event("change", { bubbles: true }));

    expect(invoke).toHaveBeenCalledWith("set_notifications_enabled", { enabled: false });
  });
});

describe("friction removal", () => {
  const idleSnap: TimerSnapshot = {
    phase: "Idle",
    running: false,
    remaining_seconds: 0,
    focus_minutes: 0,
    break_minutes: 0,
    cycles_remaining: 0,
    total_cycles: 0,
    auto_start_next: false,
    overtime_seconds: 0
  };
  const focusSnap: TimerSnapshot = { ...idleSnap, phase: "Focus", running: true, remaining_seconds: 60, focus_minutes: 25 };
  const pomodoro = { id: "p1", name: "Pomodoro", focusMinutes: 25, breakMinutes: 5, cycles: 1 };
  const deep = { id: "p2", name: "Deep work", focusMinutes: 50, breakMinutes: 10, cycles: 1 };

  function mockBackend(overrides: Record<string, unknown> = {}): void {
    const responses: Record<string, unknown> = {
      get_stats: {
        sessionsToday: 0,
        focusMinutesToday: 0,
        focusMinutesThisWeek: 0,
        focusMinutesThisMonth: 0,
        focusMinutesThisYear: 0,
        currentStreakDays: 0
      },
      list_presets: [pomodoro, deep],
      get_quick_start_preset: pomodoro,
      get_app_settings: {
        autoStartNextFocusAfterBreak: false,
        notificationsEnabled: true,
        overtimeTrackingEnabled: false
      },
      is_autostart_enabled: false,
      get_timer: idleSnap,
      ...overrides
    };
    invoke.mockImplementation((cmd: string) => Promise.resolve(responses[cmd]));
  }

  const mainLabel = (): string | undefined => screen.getByTestId("btn-main").textContent?.trim();
  const stopHidden = (): boolean => (screen.getByTestId("btn-stop") as HTMLButtonElement).hidden;

  it("idle: one Start for the last preset and the same preset marked in the row", async () => {
    mockBackend();
    await bootstrap();

    expect(mainLabel()).toBe("Start Pomodoro");
    expect(screen.getByTestId("timer-display").textContent).toBe("25:00");
    expect(screen.getByTestId("timer-phase").textContent).toBe("");
    expect(stopHidden()).toBe(true);

    const chips = screen.getByTestId("preset-chips");
    expect(chips.hidden).toBe(false);
    const buttons = Array.from(chips.querySelectorAll("button"));
    expect(buttons.map((b) => b.textContent)).toEqual(["Pomodoro25/5", "Deep work50/10"]);
    expect(buttons[0].getAttribute("aria-current")).toBe("true");
    expect(buttons[0].className).toContain("is-active");
    expect(buttons[1].getAttribute("aria-current")).toBeNull();
    expect(buttons[1].className).not.toContain("is-active");

    await userEvent.click(screen.getByTestId("btn-main"));
    expect(invoke).toHaveBeenCalledWith("quick_start");
  });

  it("a preset named like a duration shows its real lengths once", () => {
    const named = { id: "p3", name: "25/5", focusMinutes: 25, breakMinutes: 3, cycles: 3 };
    expect(chipLabel(named)).toEqual({ label: "25/3", detail: "" });
    expect(chipLabel(pomodoro)).toEqual({ label: "Pomodoro", detail: "25/5" });
    expect(presetLabel(named)).toBe("25/3");
    expect(mainActionFor(idleSnap, named)?.label).toBe("Start 25/3");
  });

  it("starts another preset from its chip in one click", async () => {
    mockBackend();
    await bootstrap();
    await userEvent.click(screen.getByRole("button", { name: /Deep work/ }));
    expect(invoke).toHaveBeenCalledWith("start_preset", { id: "p2" });
  });

  it("main button is the only action that changes per state", () => {
    expect(mainActionFor(focusSnap, pomodoro)?.command).toBe("pause_timer");
    expect(mainActionFor({ ...focusSnap, running: false }, pomodoro)?.command).toBe("resume_timer");
    expect(mainActionFor({ ...focusSnap, phase: "Overtime" }, pomodoro)?.command).toBe("stop_timer");
    expect(mainActionFor({ ...focusSnap, phase: "Break", cycles_remaining: 1 }, pomodoro)?.label).toBe("Start focus now");
    expect(mainActionFor({ ...focusSnap, phase: "Break", auto_start_next: true, total_cycles: 1 }, pomodoro)?.label).toBe(
      "Start focus now"
    );
    expect(mainActionFor({ ...focusSnap, phase: "Break", total_cycles: 1 }, pomodoro)?.label).toBe("End break");
    expect(mainActionFor(idleSnap, null)).toBeNull();
  });

  it("Stop shows only where it differs from the main action", () => {
    expect(showsStop(idleSnap)).toBe(false);
    expect(showsStop(focusSnap)).toBe(true);
    expect(showsStop({ ...focusSnap, running: false })).toBe(true);
    expect(showsStop({ ...focusSnap, phase: "Overtime" })).toBe(false);
    expect(showsStop({ ...focusSnap, phase: "Break", cycles_remaining: 1 })).toBe(true);
    expect(showsStop({ ...focusSnap, phase: "Break", total_cycles: 1 })).toBe(false);
  });

  it("during focus: Pause plus Stop, chips hidden", async () => {
    mockBackend();
    await bootstrap();
    applyTimerSnapshot(focusSnap);

    expect(mainLabel()).toBe("Pause");
    expect(stopHidden()).toBe(false);
    expect(screen.getByTestId("preset-chips").hidden).toBe(true);

    await userEvent.click(screen.getByTestId("btn-stop"));
    expect(invoke).toHaveBeenCalledWith("stop_timer");
  });

  it("ignores a second main click right after the first", async () => {
    mockBackend({ get_timer: focusSnap });
    await bootstrap();
    const main = screen.getByTestId("btn-main");
    main.click();
    main.click();
    await Promise.resolve();
    expect(invoke.mock.calls.filter(([cmd]) => cmd === "pause_timer")).toHaveLength(1);
  });

  it("requires a second click to reset history", async () => {
    mockBackend();
    await bootstrap();
    const reset = document.querySelector<HTMLButtonElement>("#reset-history")!;

    await userEvent.click(reset);
    expect(invoke).not.toHaveBeenCalledWith("reset_history");
    expect(reset.classList.contains("is-armed")).toBe(true);
    expect(reset.textContent).toBe("Delete all history?");

    await userEvent.click(reset);
    expect(invoke).toHaveBeenCalledWith("reset_history");
    expect(reset.textContent).toBe("Reset");
  });

  it("disarms a confirm button after a few seconds", async () => {
    vi.useFakeTimers();
    try {
      mockBackend();
      await bootstrap();
      const reset = document.querySelector<HTMLButtonElement>("#reset-history")!;
      reset.click();
      expect(reset.classList.contains("is-armed")).toBe(true);
      vi.advanceTimersByTime(3500);
      expect(reset.classList.contains("is-armed")).toBe(false);
      reset.click();
      expect(invoke).not.toHaveBeenCalledWith("reset_history");
    } finally {
      vi.useRealTimers();
    }
  });

  it("deletes a preset only after the inline confirmation, never through the form", async () => {
    mockBackend();
    const base = invoke.getMockImplementation()!;
    let presets = [pomodoro, deep];
    invoke.mockImplementation((cmd: string, args?: unknown) => {
      if (cmd === "list_presets") return Promise.resolve(presets);
      if (cmd === "delete_preset") {
        const id = (args as { id: string }).id;
        presets = presets.filter((p) => p.id !== id);
        return Promise.resolve(null);
      }
      return base(cmd, args);
    });
    await bootstrap();
    openPresets();

    const form = document.querySelector<HTMLFormElement>("#preset-form")!;
    expect(form.noValidate).toBe(true);
    let submitted = 0;
    form.addEventListener("submit", () => {
      submitted++; // only the Save button may submit; a preset row never does
    });

    const del = screen.getAllByRole("button", { name: "Delete preset" })[0] as HTMLButtonElement;
    expect(del.type).toBe("button");
    const edit = screen.getAllByRole("button", { name: "Edit preset" })[0] as HTMLButtonElement;
    expect(edit.type).toBe("button");

    await userEvent.click(del);
    expect(invoke).not.toHaveBeenCalledWith("delete_preset", expect.anything());
    expect(screen.getByTestId("preset-list").textContent).toContain('Delete "Pomodoro"?');

    await userEvent.click(screen.getByRole("button", { name: "Delete" }));
    expect(invoke).toHaveBeenCalledWith("delete_preset", { id: "p1" });
    expect(document.querySelectorAll("#preset-list li")).toHaveLength(1);
    expect(document.querySelector("#preset-list")?.textContent).not.toContain("Pomodoro");
    const chips = Array.from(document.querySelectorAll("[data-testid='preset-chips'] .chip"));
    expect(chips.map((c) => c.textContent?.trim())).toEqual(["Deep work50/10"]);
    expect(submitted).toBe(0);
    expect(invoke).not.toHaveBeenCalledWith("save_preset", expect.anything());
    // The browser bubble only shows when a form submits; nothing here may submit.
    expect(document.querySelector("#preset-error")?.textContent).toBe("");
  });

  it("cancels a preset deletion and keeps the icons", async () => {
    mockBackend();
    await bootstrap();
    openPresets();

    await userEvent.click(screen.getAllByRole("button", { name: "Delete preset" })[0]);
    const row = document.querySelector("#preset-list li")!;
    expect(row.classList.contains("is-confirming")).toBe(true);
    await userEvent.click(screen.getByRole("button", { name: "Cancel" }));
    expect(row.classList.contains("is-confirming")).toBe(false);

    expect(invoke).not.toHaveBeenCalledWith("delete_preset", expect.anything());
    expect(screen.getAllByRole("button", { name: "Delete preset" })).toHaveLength(2);
    expect(screen.queryByRole("button", { name: "Delete" })).toBeNull();
  });

  it("suppresses the WebView context menu and browser shortcuts, keeping copy", async () => {
    mockBackend();
    await bootstrap();

    const menu = new MouseEvent("contextmenu", { bubbles: true, cancelable: true });
    document.body.dispatchEvent(menu);
    expect(menu.defaultPrevented).toBe(true);

    const fire = (key: string, extra: KeyboardEventInit = {}): KeyboardEvent => {
      const event = new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true, ...extra });
      document.body.dispatchEvent(event);
      return event;
    };
    expect(fire("F12").defaultPrevented).toBe(true);
    expect(fire("F5").defaultPrevented).toBe(true);
    expect(fire("I", { ctrlKey: true, shiftKey: true }).defaultPrevented).toBe(true);
    expect(fire("r", { ctrlKey: true }).defaultPrevented).toBe(true);
    expect(fire("c", { ctrlKey: true }).defaultPrevented).toBe(false);
    expect(fire("v", { ctrlKey: true }).defaultPrevented).toBe(false);
  });

  it("names the preset being edited and marks its row", async () => {
    mockBackend();
    await bootstrap();
    openPresets();

    expect(document.querySelector("#preset-form-title")?.textContent).toBe("New preset");
    await userEvent.click(screen.getAllByRole("button", { name: "Edit preset" })[0]);

    expect(document.querySelector("#preset-form-title")?.textContent).toBe("Edit Pomodoro");
    expect(screen.getByRole("button", { name: "Save" })).toBeTruthy();
    const editing = document.querySelector<HTMLLIElement>("#preset-list li.is-editing");
    expect(editing?.dataset.id).toBe("p1");

    await userEvent.click(screen.getByRole("button", { name: "Cancel" }));
    expect(document.querySelector("#preset-form-title")?.textContent).toBe("New preset");
    expect(document.querySelector("#preset-list li.is-editing")).toBeNull();
  });

  it("shows the current cycle for multi-cycle presets", () => {
    applyTimerSnapshot({ ...focusSnap, total_cycles: 4, cycles_remaining: 2 });
    expect(screen.getByTestId("timer-phase").textContent).toBe("Focus · 2 of 4");
  });
});

describe("settings view", () => {
  function mockBackend(timer: TimerSnapshot): void {
    const responses: Record<string, unknown> = {
      get_stats: {
        sessionsToday: 0,
        focusMinutesToday: 0,
        focusMinutesThisWeek: 0,
        focusMinutesThisMonth: 0,
        focusMinutesThisYear: 0,
        currentStreakDays: 0
      },
      list_presets: [],
      get_quick_start_preset: null,
      get_app_settings: {
        autoStartNextFocusAfterBreak: false,
        notificationsEnabled: true,
        overtimeTrackingEnabled: false
      },
      is_autostart_enabled: false,
      get_timer: timer
    };
    invoke.mockImplementation((cmd: string) => Promise.resolve(responses[cmd]));
  }
  const idle: TimerSnapshot = {
    phase: "Idle",
    running: false,
    remaining_seconds: 0,
    focus_minutes: 0,
    break_minutes: 0,
    cycles_remaining: 0,
    total_cycles: 0,
    auto_start_next: false,
    overtime_seconds: 0
  };
  const settingsShown = (): boolean => !screen.getByTestId("settings-view").hidden;

  it("gear swaps the dashboard for settings in the same window, and back again", async () => {
    mockBackend(idle);
    await bootstrap();
    const gear = screen.getByRole("button", { name: "Settings" });

    await userEvent.click(gear);
    expect(settingsShown()).toBe(true);
    expect(screen.getByTestId("dashboard-view").hidden).toBe(true);
    expect(gear.getAttribute("aria-pressed")).toBe("true");

    await userEvent.click(gear);
    expect(settingsShown()).toBe(false);
  });

  it("back button and Esc return to the dashboard", async () => {
    mockBackend(idle);
    await bootstrap();

    showView("settings");
    await userEvent.click(screen.getByRole("button", { name: "Back to timer" }));
    expect(settingsShown()).toBe(false);

    showView("settings");
    await userEvent.keyboard("{Escape}");
    expect(settingsShown()).toBe(false);
  });

  it("follows the view requested by the tray", async () => {
    const handlers: Record<string, (e: { payload: unknown }) => void> = {};
    listen.mockImplementation((event: string, cb: (e: { payload: unknown }) => void) => {
      handlers[event] = cb;
      return Promise.resolve(() => {});
    });
    mockBackend(idle);
    await bootstrap();

    handlers["show-view"]({ payload: "settings" });
    expect(settingsShown()).toBe(true);
    handlers["show-view"]({ payload: "dashboard" });
    expect(settingsShown()).toBe(false);
  });

  it("keeps the countdown visible while in settings", async () => {
    mockBackend(idle);
    await bootstrap();
    const timer = screen.getByTestId("settings-timer");
    expect(timer.hidden).toBe(true);

    applyTimerSnapshot({ ...idle, phase: "Focus", running: true, remaining_seconds: 754, focus_minutes: 25 });
    expect(timer.hidden).toBe(false);
    expect(timer.textContent).toBe("12:34");

    applyTimerSnapshot({ ...idle, phase: "Focus", running: false, remaining_seconds: 754, focus_minutes: 25 });
    expect(timer.textContent).toBe("12:34 · paused");
  });

  it("shows the app version and keeps Reset in settings", async () => {
    mockBackend(idle);
    await bootstrap();
    expect(screen.getByTestId("app-version").textContent).toBe("focusdot v0.1.5");
    expect(screen.getByTestId("settings-view").contains(document.querySelector("#reset-history"))).toBe(true);
  });
});

describe("window height", () => {
  it("asks the backend to fit the window whenever the content height changes", () => {
    let notify: () => void = () => {};
    vi.stubGlobal(
      "ResizeObserver",
      class {
        constructor(cb: () => void) {
          notify = cb;
        }
        observe(): void {}
      }
    );
    invoke.mockResolvedValue(undefined);
    const app = document.getElementById("app")!;
    let height = 317.4;
    app.getBoundingClientRect = () => ({ height }) as DOMRect;

    fitWindowToContent();
    notify();
    notify();
    height = 441;
    notify();

    expect(invoke.mock.calls).toEqual([
      ["fit_window", { height: 318 }],
      ["fit_window", { height: 441 }]
    ]);
    vi.unstubAllGlobals();
  });
});
