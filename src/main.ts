import { invoke } from "@tauri-apps/api/core";
import { getVersion } from "@tauri-apps/api/app";
import { listen } from "@tauri-apps/api/event";
import { parsePresetForm } from "./presets";
import { statFocusTodayValue, statPeriodMinutesValue, statStreakValue } from "./stats";

export type PresetRow = {
  id: string;
  name: string;
  focusMinutes: number;
  breakMinutes: number;
  cycles: number;
};

type StatsResponse = {
  sessionsToday: number;
  focusMinutesToday: number;
  focusMinutesThisWeek: number;
  focusMinutesThisMonth: number;
  focusMinutesThisYear: number;
  currentStreakDays: number;
};

type AppSettingsDto = {
  autoStartNextFocusAfterBreak: boolean;
  notificationsEnabled: boolean;
  overtimeTrackingEnabled: boolean;
};

export type TimerSnapshot = {
  phase: "Idle" | "Focus" | "Overtime" | "Break";
  running: boolean;
  remaining_seconds: number;
  focus_minutes: number;
  break_minutes: number;
  cycles_remaining: number;
  total_cycles?: number;
  auto_start_next: boolean;
  overtime_seconds: number;
};

/** Stats change when history changes; focus completion is Focus/Overtime → Break in the timer model. */
export function shouldRefreshStatsAfterTick(
  previousPhase: TimerSnapshot["phase"] | undefined,
  payload: TimerSnapshot
): boolean {
  const endedFocus =
    previousPhase === "Focus" || previousPhase === "Overtime";
  return endedFocus && payload.phase === "Break";
}

const PHASE_LABEL: Record<TimerSnapshot["phase"], string> = {
  Idle: "",
  Focus: "Focus",
  Overtime: "Overtime",
  Break: "Break"
};

const ICON_PAUSE =
  '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" aria-hidden="true"><path fill="currentColor" d="M7 5h3.5v14H7zm6.5 0H17v14h-3.5z"/></svg>';
const ICON_SKIP =
  '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" aria-hidden="true"><path fill="currentColor" d="M5 5v14l9-7zm10 0h3v14h-3z"/></svg>';
const ICON_CHECK =
  '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" aria-hidden="true"><path fill="currentColor" d="M9 16.2 4.8 12l-1.4 1.4L9 19 21 7l-1.4-1.4z"/></svg>';
const ICON_PLAY =
  '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" aria-hidden="true"><path fill="currentColor" d="M8 5v14l11-7z"/></svg>';
const ICON_EDIT =
  '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" aria-hidden="true"><path fill="currentColor" d="M3 17.25V21h3.75L17.81 9.94l-3.75-3.75L3 17.25zM20.71 7.04a1 1 0 0 0 0-1.41l-2.34-2.34a1 1 0 0 0-1.41 0l-1.83 1.83 3.75 3.75 1.83-1.83z"/></svg>';
const ICON_DELETE =
  '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" aria-hidden="true"><path fill="currentColor" d="M6 19c0 1.1.9 2 2 2h8c1.1 0 2-.9 2-2V7H6v12zm2.46-9h1.64l.41 6h-2.46l.41-6zm4.54 0h1.64l.41 6h-2.46l.41-6zM15.5 4l-1-1h-5l-1 1H5v2h14V4h-3.5z"/></svg>';

const CONFIRM_WINDOW_MS = 3000;

/**
 * Guards a destructive click: the first click arms the button (red, new label) and only a
 * second click within a few seconds runs `action`.
 */
export function bindConfirmClick(
  btn: HTMLButtonElement,
  armed: { title: string; text?: string },
  action: () => Promise<void> | void
): void {
  const original = {
    title: btn.title,
    ariaLabel: btn.getAttribute("aria-label"),
    text: btn.textContent
  };
  let disarmTimer: ReturnType<typeof setTimeout> | undefined;

  const disarm = (): void => {
    clearTimeout(disarmTimer);
    disarmTimer = undefined;
    btn.classList.remove("is-armed");
    btn.title = original.title;
    if (original.ariaLabel !== null) btn.setAttribute("aria-label", original.ariaLabel);
    if (armed.text !== undefined) btn.textContent = original.text;
  };

  btn.addEventListener("click", async () => {
    if (disarmTimer !== undefined) {
      disarm();
      await action();
      return;
    }
    btn.classList.add("is-armed");
    btn.title = armed.title;
    if (original.ariaLabel !== null) btn.setAttribute("aria-label", armed.title);
    if (armed.text !== undefined) btn.textContent = armed.text;
    disarmTimer = setTimeout(disarm, CONFIRM_WINDOW_MS);
  });
}

/** Preset behind the one-click Start (last used, else first); null when there are none. */
let quickStartPreset: PresetRow | null = null;
let presetRows: PresetRow[] = [];
/** Latest snapshot, so the main button knows what a click means right now. */
let currentSnapshot: TimerSnapshot | undefined;

export type MainAction = {
  label: string;
  title: string;
  icon: string;
  command: string;
};

/**
 * The single primary action for the current state. Breaks cannot be paused and overtime has a
 * single exit (finish and log), so the timer card never needs more than this plus Stop.
 */
export function mainActionFor(snapshot: TimerSnapshot, quick: PresetRow | null): MainAction | null {
  switch (snapshot.phase) {
    case "Idle":
      if (!quick) return null;
      return {
        label: `Start ${presetLabel(quick)}`,
        title: `${quick.focusMinutes}m focus / ${quick.breakMinutes}m break`,
        icon: ICON_PLAY,
        command: "quick_start"
      };
    case "Focus":
      return snapshot.running
        ? { label: "Pause", title: "Pause and keep the remaining time", icon: ICON_PAUSE, command: "pause_timer" }
        : { label: "Resume", title: "Continue the focus block", icon: ICON_PLAY, command: "resume_timer" };
    case "Break":
      return breakContinuesToFocus(snapshot)
        ? { label: "Start focus now", title: "Skip the rest of the break", icon: ICON_SKIP, command: "skip_break" }
        : { label: "End break", title: "End the break and the session", icon: ICON_CHECK, command: "skip_break" };
    case "Overtime":
      return {
        label: "Finish focus",
        title: "Log this focus (including overtime) and start the break",
        icon: ICON_CHECK,
        command: "stop_timer"
      };
  }
}

/** Mirrors `TimerSnapshot::break_continues_to_focus` in the backend. */
function breakContinuesToFocus(snapshot: TimerSnapshot): boolean {
  return snapshot.cycles_remaining > 0 || (snapshot.auto_start_next && snapshot.total_cycles === 1);
}

/** Stop is offered only where it differs from the main action. */
export function showsStop(snapshot: TimerSnapshot): boolean {
  return snapshot.phase === "Focus" || (snapshot.phase === "Break" && breakContinuesToFocus(snapshot));
}

/** Ignore a second click this soon after the first: the main button changes meaning under the cursor. */
const MAIN_CLICK_GUARD_MS = 400;

/** Keys that only make sense in a browser tab, not in a desktop window. */
const BLOCKED_KEYS = new Set(["f5", "f12"]);
/** Ctrl+<key> shortcuts for reload, print and view-source. */
const BLOCKED_CTRL_KEYS = new Set(["p", "r", "u"]);
/** Ctrl+Shift+<key> shortcuts that open the WebView devtools. */
const BLOCKED_CTRL_SHIFT_KEYS = new Set(["c", "i", "j"]);
/** Ctrl+C must keep working: only the Ctrl+Shift variants are intercepted. */
function isBrowserShortcut(event: KeyboardEvent): boolean {
  const key = event.key.toLowerCase();
  if (event.ctrlKey && event.shiftKey) return BLOCKED_CTRL_SHIFT_KEYS.has(key);
  if (event.ctrlKey) return BLOCKED_CTRL_KEYS.has(key);
  return BLOCKED_KEYS.has(key);
}

let browserGuardsInstalled = false;

/**
 * A desktop window is not a browser: no WebView context menu (Back, Refresh, Save as,
 * Print) and no shortcuts that reload the app or open the devtools.
 */
export function installBrowserGuards(): void {
  if (browserGuardsInstalled) return;
  browserGuardsInstalled = true;
  document.addEventListener("contextmenu", (event) => event.preventDefault());
  document.addEventListener("keydown", (event) => {
    if (isBrowserShortcut(event)) event.preventDefault();
  });
}


function presetIconButton(iconSvg: string, className: string, label: string): HTMLButtonElement {
  const btn = document.createElement("button");
  btn.type = "button";
  btn.className = className;
  btn.title = label;
  btn.setAttribute("aria-label", label);
  btn.innerHTML = `<span class="preset-icon-btn__glyph">${iconSvg}</span>`;
  return btn;
}

function formatMmSs(totalSeconds: number): string {
  const m = Math.floor(totalSeconds / 60);
  const s = totalSeconds % 60;
  return `${String(m).padStart(2, "0")}:${String(s).padStart(2, "0")}`;
}

function formatOvertimeDisplay(seconds: number): string {
  const m = Math.floor(seconds / 60);
  const s = seconds % 60;
  return `+${String(m).padStart(2, "0")}:${String(s).padStart(2, "0")}`;
}

function timerProgressPercent(snapshot: TimerSnapshot): number {
  if (snapshot.phase === "Idle") return 0;
  if (snapshot.phase === "Overtime") return 100;
  const totalSeconds =
    snapshot.phase === "Focus"
      ? Math.max(0, snapshot.focus_minutes) * 60
      : Math.max(0, snapshot.break_minutes) * 60;
  if (totalSeconds <= 0) return 0;
  const elapsed = totalSeconds - snapshot.remaining_seconds;
  return Math.max(0, Math.min(100, (elapsed / totalSeconds) * 100));
}

export function applyTimerSnapshot(snapshot: TimerSnapshot): void {
  const phaseEl = document.querySelector<HTMLElement>("[data-testid='timer-phase']");
  const timeEl = document.querySelector<HTMLElement>("[data-testid='timer-display']");
  currentSnapshot = snapshot;
  const idle = snapshot.phase === "Idle";

  if (phaseEl) {
    // Idle needs no label: the button names the preset and the digits show its length.
    let label = PHASE_LABEL[snapshot.phase];
    const totalCycles = snapshot.total_cycles ?? 0;
    if (!idle && totalCycles > 1) {
      label = `${label} · ${totalCycles - snapshot.cycles_remaining} of ${totalCycles}`;
    }
    if (!idle && !snapshot.running) {
      label = `${label} (paused)`;
    }
    phaseEl.textContent = label;
  }
  if (timeEl) {
    if (idle) {
      timeEl.textContent = quickStartPreset ? formatMmSs(quickStartPreset.focusMinutes * 60) : "--:--";
    } else if (snapshot.phase === "Overtime") {
      timeEl.textContent = formatOvertimeDisplay(snapshot.overtime_seconds);
    } else {
      timeEl.textContent = formatMmSs(snapshot.remaining_seconds);
    }
  }
  // Phase color (green, blue in break) and paused dimming follow from these attributes in styles.css.
  const app = document.getElementById("app");
  app?.setAttribute("data-phase", snapshot.phase);
  app?.setAttribute("data-running", String(idle || snapshot.running));

  const settingsTimer = document.querySelector<HTMLElement>("[data-testid='settings-timer']");
  if (settingsTimer) {
    settingsTimer.hidden = idle;
    if (!idle && timeEl) {
      settingsTimer.textContent = `${timeEl.textContent}${snapshot.running ? "" : " · paused"}`;
    }
  }
  const railFill = document.querySelector<HTMLElement>(".timer-card .rail-fill");
  if (railFill) {
    const pct = timerProgressPercent(snapshot);
    railFill.style.width = `${pct}%`;
  }

  const main = document.querySelector<HTMLButtonElement>("[data-testid='btn-main']");
  if (main) {
    const action = mainActionFor(snapshot, quickStartPreset);
    main.disabled = !action;
    main.title = action?.title ?? "Create a preset first";
    const label = main.querySelector<HTMLElement>(".btn-label");
    if (label) label.textContent = action?.label ?? "Start";
    const icon = main.querySelector<HTMLElement>(".btn-icon");
    if (icon) icon.innerHTML = action?.icon ?? ICON_PLAY;
  }
  const stop = document.querySelector<HTMLButtonElement>("[data-testid='btn-stop']");
  if (stop) stop.hidden = !showsStop(snapshot);
  const chips = document.querySelector<HTMLElement>("[data-testid='preset-chips']");
  if (chips) chips.hidden = !idle;
}

export type View = "dashboard" | "settings";

/** Settings replace the dashboard in the same window, so there is never a second window to find. */
export function showView(view: View): void {
  const dashboard = document.querySelector<HTMLElement>("[data-testid='dashboard-view']");
  const settings = document.querySelector<HTMLElement>("[data-testid='settings-view']");
  const gear = document.querySelector<HTMLButtonElement>("[data-testid='btn-settings']");
  if (dashboard) dashboard.hidden = view !== "dashboard";
  if (settings) settings.hidden = view !== "settings";
  gear?.setAttribute("aria-pressed", String(view === "settings"));
  document.getElementById("app")?.scrollIntoView?.({ block: "start" });
}

/**
 * The window is as tall as its content: every change of view, phase or open section resizes it
 * (the backend caps the height and keeps the bottom edge above the taskbar).
 */
export function fitWindowToContent(): void {
  const app = document.getElementById("app");
  if (!app || typeof ResizeObserver === "undefined") return;
  let lastHeight = 0;
  const observer = new ResizeObserver(() => {
    const height = Math.ceil(app.getBoundingClientRect().height);
    if (height === lastHeight || height === 0) return;
    lastHeight = height;
    void invoke("fit_window", { height }).catch(() => {});
  });
  observer.observe(app);
}

function currentView(): View {
  const settings = document.querySelector<HTMLElement>("[data-testid='settings-view']");
  return settings && !settings.hidden ? "settings" : "dashboard";
}

async function bindViews(): Promise<void> {
  const gear = document.querySelector<HTMLButtonElement>("[data-testid='btn-settings']");
  const back = document.querySelector<HTMLButtonElement>("[data-testid='btn-settings-back']");
  gear?.addEventListener("click", () => showView(currentView() === "settings" ? "dashboard" : "settings"));
  back?.addEventListener("click", () => showView("dashboard"));
  document.addEventListener("keydown", (e) => {
    if (e.key === "Escape" && currentView() === "settings") showView("dashboard");
  });
  // The tray picks the view: icon click and "Open focusdot" show the timer, "Settings" the settings.
  await listen<View>("show-view", (e) => {
    if (e.payload === "dashboard" || e.payload === "settings") showView(e.payload);
  });

  const versionEl = document.querySelector<HTMLElement>("[data-testid='app-version']");
  if (versionEl) {
    try {
      versionEl.textContent = `focusdot v${await getVersion()}`;
    } catch {
      versionEl.textContent = "";
    }
  }
}

/** Pass the preset being edited, or null to go back to creating a new one. */
function setPresetEditingMode(editing: PresetRow | null): void {
  const title = document.querySelector<HTMLElement>("#preset-form-title");
  const submit = document.querySelector<HTMLButtonElement>("#preset-submit");
  const cancel = document.querySelector<HTMLButtonElement>("#preset-cancel-edit");
  if (title) title.textContent = editing ? `Edit ${editing.name}` : "New preset";
  if (submit) submit.textContent = editing ? "Save" : "Save preset";
  if (cancel) cancel.hidden = !editing;
  markEditingRow(editing?.id ?? "");
}

function markEditingRow(id: string): void {
  document.querySelectorAll<HTMLLIElement>("#preset-list li").forEach((li) => {
    li.classList.toggle("is-editing", id !== "" && li.dataset.id === id);
  });
}

export async function bootstrap(): Promise<void> {
  document.body.dataset.ready = "true";
  installBrowserGuards();
  await loadStats();
  await loadPresets();
  await loadQuickStart();
  renderPresetChips();
  bindPresetForm();
  bindResetHistory();
  await bindAppSettings();
  await bindAutostart();
  bindTimerControls();
  await bindViews();
  fitWindowToContent();
  // Stats are day-based; reopening the dashboard tomorrow must not show yesterday's numbers.
  window.addEventListener("focus", () => {
    void loadStats();
  });

  let lastPhase: TimerSnapshot["phase"] | undefined;
  try {
    const snap = await invoke<TimerSnapshot>("get_timer");
    applyTimerSnapshot(snap);
    lastPhase = snap.phase;
  } catch {
    lastPhase = undefined;
  }

  await listen<TimerSnapshot>("timer-tick", async (e) => {
    const payload = e.payload;
    if (!payload) return;
    const prev = lastPhase;
    lastPhase = payload.phase;
    if (prev === "Idle" && payload.phase !== "Idle") {
      // Starting from the tray or a chip changes the last used preset.
      await loadQuickStart();
      renderPresetChips();
    }
    applyTimerSnapshot(payload);
    if (shouldRefreshStatsAfterTick(prev, payload)) {
      await loadStats();
    }
  });
}

async function loadStats(): Promise<void> {
  const stats = await invoke<StatsResponse>("get_stats");
  const focusThisWeek = document.querySelector<HTMLElement>("[data-testid='focus-this-week']");
  const focusThisMonth = document.querySelector<HTMLElement>("[data-testid='focus-this-month']");
  const focusToday = document.querySelector<HTMLElement>("[data-testid='focus-today']");
  const streak = document.querySelector<HTMLElement>("[data-testid='streak-days']");
  if (focusThisWeek) focusThisWeek.textContent = statPeriodMinutesValue(stats.focusMinutesThisWeek);
  if (focusThisMonth) focusThisMonth.textContent = statPeriodMinutesValue(stats.focusMinutesThisMonth);
  if (focusToday) focusToday.textContent = statFocusTodayValue(stats.focusMinutesToday);
  if (streak) streak.textContent = statStreakValue(stats.currentStreakDays);
}

async function loadQuickStart(): Promise<void> {
  try {
    quickStartPreset = (await invoke<PresetRow | null>("get_quick_start_preset")) ?? null;
  } catch {
    quickStartPreset = null;
  }
}

/** A preset named like "25/5" already reads as a duration; showing both would print two numbers. */
const DURATION_LIKE_NAME = /^\s*\d+\s*(?:[/:x×]\s*\d+)?\s*$/i;

/** Name used in the UI: the preset's own name, or the real lengths when the name is one. */
export function presetLabel(p: PresetRow): string {
  return DURATION_LIKE_NAME.test(p.name) ? `${p.focusMinutes}/${p.breakMinutes}` : p.name;
}

/** Chip text: the label, plus the lengths when the name does not already carry them. */
export function chipLabel(p: PresetRow): { label: string; detail: string } {
  const durations = `${p.focusMinutes}/${p.breakMinutes}`;
  return DURATION_LIKE_NAME.test(p.name)
    ? { label: durations, detail: "" }
    : { label: p.name, detail: durations };
}

/** Idle chips show every preset in list order with its real lengths; the current one is marked. */
function renderPresetChips(): void {
  const chips = document.querySelector<HTMLElement>("[data-testid='preset-chips']");
  if (!chips) return;
  chips.innerHTML = "";
  for (const p of presetRows) {
    const current = p.id === quickStartPreset?.id;
    const { label, detail } = chipLabel(p);
    const chip = document.createElement("button");
    chip.type = "button";
    chip.className = current ? "chip is-active" : "chip";
    chip.title = `Start ${p.name}: ${p.focusMinutes}m focus / ${p.breakMinutes}m break`;
    chip.textContent = label;
    if (current) chip.setAttribute("aria-current", "true");
    if (detail) {
      const small = document.createElement("small");
      small.textContent = detail;
      chip.appendChild(small);
    }
    chip.addEventListener("click", async () => {
      await invoke("start_preset", { id: p.id });
    });
    chips.appendChild(chip);
  }
}


/** Re-render the Idle view after presets or the quick-start preset changed. */
async function refreshQuickStartView(): Promise<void> {
  await loadQuickStart();
  renderPresetChips();
  try {
    const snap = await invoke<TimerSnapshot>("get_timer");
    if (snap) applyTimerSnapshot(snap);
  } catch {
    // Timer view stays as is; the next timer-tick corrects it.
  }
}

/** Edit and delete icons of one preset row. Every button is type="button": a preset row
 * lives next to the new-preset form and must never submit it (which would trigger the
 * browser validation bubble on the empty required Name field). */
function fillPresetActions(actions: HTMLDivElement, p: PresetRow): void {
  actions.replaceChildren();
  delete actions.dataset.confirming;
  actions.closest("li")?.classList.remove("is-confirming");

  const edit = presetIconButton(ICON_EDIT, "preset-icon-btn preset-icon-btn--edit", "Edit preset");
  edit.addEventListener("click", (event) => {
    event.preventDefault();
    event.stopPropagation();
    const hid = document.querySelector<HTMLInputElement>("#preset-id");
    const nameIn = document.querySelector<HTMLInputElement>("#preset-name");
    const fm = document.querySelector<HTMLInputElement>("#focus-minutes");
    const bm = document.querySelector<HTMLInputElement>("#break-minutes");
    const cy = document.querySelector<HTMLInputElement>("#cycles");
    if (hid) hid.value = p.id;
    if (nameIn) nameIn.value = p.name;
    if (fm) fm.value = String(p.focusMinutes);
    if (bm) bm.value = String(p.breakMinutes);
    if (cy) cy.value = String(p.cycles);
    setPresetEditingMode(p);
    nameIn?.focus();
  });
  actions.appendChild(edit);

  const del = presetIconButton(ICON_DELETE, "preset-icon-btn preset-icon-btn--delete", "Delete preset");
  del.addEventListener("click", (event) => {
    event.preventDefault();
    event.stopPropagation();
    fillDeleteConfirm(actions, p);
  });
  actions.appendChild(del);
}

/** Ask before deleting, inline in the row: a confirm dialog the user can see and undo. */
function fillDeleteConfirm(actions: HTMLDivElement, p: PresetRow): void {
  actions.replaceChildren();
  actions.dataset.confirming = "true";
  actions.closest("li")?.classList.add("is-confirming");

  const question = document.createElement("span");
  question.className = "preset-confirm";
  question.textContent = `Delete "${p.name}"?`;

  const confirm = document.createElement("button");
  confirm.type = "button";
  confirm.className = "btn-link-danger";
  confirm.textContent = "Delete";
  confirm.addEventListener("click", async (event) => {
    event.preventDefault();
    event.stopPropagation();
    confirm.disabled = true;
    try {
      await invoke("delete_preset", { id: p.id });
    } catch (error) {
      confirm.disabled = false;
      const errorEl = document.querySelector<HTMLElement>("#preset-error");
      if (errorEl) errorEl.textContent = String(error);
      return;
    }
    await loadPresets();
    await refreshQuickStartView();
  });

  const cancel = document.createElement("button");
  cancel.type = "button";
  cancel.className = "btn-link";
  cancel.textContent = "Cancel";
  cancel.addEventListener("click", (event) => {
    event.preventDefault();
    event.stopPropagation();
    fillPresetActions(actions, p);
  });

  actions.append(question, confirm, cancel);
}

async function loadPresets(): Promise<void> {
  const list = document.querySelector<HTMLUListElement>("#preset-list");
  if (!list) return;
  const presets = (await invoke<PresetRow[]>("list_presets")) ?? [];
  presetRows = presets;
  list.innerHTML = "";
  for (const p of presets) {
    const li = document.createElement("li");
    li.dataset.id = p.id;

    const meta = document.createElement("div");
    meta.className = "preset-meta";
    const name = document.createElement("strong");
    name.textContent = p.name;
    const detail = document.createElement("small");
    const cyclesPart = p.cycles > 1 ? ` · ${p.cycles} cycles` : "";
    detail.textContent = `${p.focusMinutes}m focus · ${p.breakMinutes}m break${cyclesPart}`;
    meta.appendChild(name);
    meta.appendChild(detail);
    li.appendChild(meta);

    const actions = document.createElement("div");
    actions.className = "preset-actions";
    fillPresetActions(actions, p);
    li.appendChild(actions);

    list.appendChild(li);
  }
  markEditingRow(document.querySelector<HTMLInputElement>("#preset-id")?.value ?? "");
}

function bindPresetForm(): void {
  const form = document.querySelector<HTMLFormElement>("#preset-form");
  const error = document.querySelector<HTMLElement>("#preset-error");
  const cancel = document.querySelector<HTMLButtonElement>("#preset-cancel-edit");
  if (!form) return;

  cancel?.addEventListener("click", () => {
    form.reset();
    const hid = document.querySelector<HTMLInputElement>("#preset-id");
    if (hid) hid.value = "";
    setPresetEditingMode(null);
    if (error) error.textContent = "";
  });

  form.addEventListener("submit", async (event) => {
    event.preventDefault();
    const parsed = parsePresetForm(new FormData(form));
    if (!parsed.ok) {
      if (error) error.textContent = parsed.error;
      return;
    }
    const input: Record<string, unknown> = {
      name: parsed.value.name,
      focusMinutes: parsed.value.focusMinutes,
      breakMinutes: parsed.value.breakMinutes,
      cycles: parsed.value.cycles
    };
    if (parsed.value.id) input.id = parsed.value.id;

    await invoke("save_preset", { input });
    form.reset();
    const hid = document.querySelector<HTMLInputElement>("#preset-id");
    if (hid) hid.value = "";
    setPresetEditingMode(null);
    if (error) error.textContent = "";
    await loadPresets();
    await refreshQuickStartView();
  });
}

function bindResetHistory(): void {
  const btn = document.querySelector<HTMLButtonElement>("#reset-history");
  if (!btn) return;
  bindConfirmClick(
    btn,
    { title: "Click again to delete all focus history", text: "Delete all history?" },
    async () => {
      await invoke("reset_history");
      await loadStats();
    }
  );
}

async function bindAppSettings(): Promise<void> {
  const auto = document.querySelector<HTMLInputElement>("#auto-start-next-focus");
  const notif = document.querySelector<HTMLInputElement>("#notifications-enabled");
  const overtime = document.querySelector<HTMLInputElement>("#overtime-tracking");
  if (!auto && !notif && !overtime) return;

  try {
    const s = await invoke<AppSettingsDto>("get_app_settings");
    if (auto) auto.checked = s.autoStartNextFocusAfterBreak;
    if (notif) notif.checked = s.notificationsEnabled;
    if (overtime) overtime.checked = s.overtimeTrackingEnabled;
  } catch {
    if (auto) auto.checked = false;
    if (notif) notif.checked = true;
    if (overtime) overtime.checked = false;
  }

  auto?.addEventListener("change", async () => {
    await invoke("set_auto_start_next_focus_after_break", { enabled: auto.checked });
  });
  notif?.addEventListener("change", async () => {
    await invoke("set_notifications_enabled", { enabled: notif.checked });
  });
  overtime?.addEventListener("change", async () => {
    await invoke("set_overtime_tracking_enabled", { enabled: overtime.checked });
  });
}

async function bindAutostart(): Promise<void> {
  const cb = document.querySelector<HTMLInputElement>("#launch-startup");
  if (!cb) return;
  try {
    cb.checked = await invoke<boolean>("is_autostart_enabled");
  } catch {
    cb.checked = false;
  }
  cb.addEventListener("change", async () => {
    await invoke("set_autostart_enabled", { enabled: cb.checked });
  });
}

function bindTimerControls(): void {
  const main = document.querySelector<HTMLButtonElement>("[data-testid='btn-main']");
  const stop = document.querySelector<HTMLButtonElement>("[data-testid='btn-stop']");
  let lastMainClick = -Infinity;
  main?.addEventListener("click", async () => {
    const now = Date.now();
    if (now - lastMainClick < MAIN_CLICK_GUARD_MS) return;
    lastMainClick = now;
    const action = currentSnapshot && mainActionFor(currentSnapshot, quickStartPreset);
    if (action) await invoke(action.command);
  });
  stop?.addEventListener("click", async () => {
    await invoke("stop_timer");
  });
}
