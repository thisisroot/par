import assert from "node:assert/strict";
import { evaluateArithmetic } from "./calcParser.ts";
import { buildMonthGrid, eventDayKeys, localDateKey } from "./dateUtils.ts";

// ---- 1. Arithmetic parser tests (zero eval/Function, works under strict CSP) ----
assert.equal(evaluateArithmetic("2 + 3 * 4"), "14");
assert.equal(evaluateArithmetic("(42 * 1.15) + 8"), "56.3");
assert.equal(evaluateArithmetic("-5 + 12 / 4"), "-2");
assert.equal(evaluateArithmetic("10 % 3"), "1");
assert.equal(evaluateArithmetic("1 / 0"), "");
assert.equal(evaluateArithmetic("alert(1)"), "");
assert.equal(evaluateArithmetic("((2+3)"), "");
console.log("PASS calcParser tests");

// ---- 2. Local date key tests (ahead of UTC, e.g. Asia/Tehran +03:30) ----
const localMidnightPlus30 = new Date(2026, 11, 31, 0, 30, 0);
assert.equal(localDateKey(localMidnightPlus30), "2026-12-31");

// ---- 3. Multi-day all-day event (Dec 29 to Jan 1 exclusive => Dec 29, 30, 31) ----
const multiKeys = eventDayKeys({
  id: "m1",
  uid: "m1",
  calendarId: "local",
  calendarName: "My calendar",
  calendarColor: "#7dd3fc",
  title: "Retreat",
  allDay: true,
  startDate: "2026-12-29",
  endDate: "2027-01-01",
  startMs: new Date(2026, 11, 29, 0, 0, 0).getTime(),
  endMs: new Date(2027, 0, 1, 0, 0, 0).getTime(),
  location: "",
  description: "",
  declined: false,
  local: true
});
assert.deepEqual(multiKeys, ["2026-12-29", "2026-12-30", "2026-12-31"]);

// ---- 4. True Persian (Jalali) month grid ----
const persianGrid = buildMonthGrid(
  "persian",
  0,
  6,
  new Set(["2026-12-31"]),
  "gregory",
  new Date(2026, 11, 31, 12, 0, 0)
);
const persianDays = persianGrid.cells.filter((c) => c.gregDate !== null);
assert.equal(persianDays[0].displayDay, "1", "Persian month must start on day 1");
assert.ok(persianDays.length >= 29 && persianDays.length <= 31, `Persian month length=${persianDays.length}`);
assert.ok(persianDays.some((c) => c.isToday && c.key === "2026-12-31"), "Today must be marked on 2026-12-31");

// ---- 5. True Hijri (Islamic) month grid ----
const hijriGrid = buildMonthGrid(
  "islamic",
  0,
  6,
  new Set(),
  "none",
  new Date(2026, 11, 31, 12, 0, 0)
);
const hijriDays = hijriGrid.cells.filter((c) => c.gregDate !== null);
assert.equal(hijriDays[0].displayDay, "1", "Hijri month must start on day 1");
assert.ok(hijriDays.length >= 29 && hijriDays.length <= 30, `Hijri month length=${hijriDays.length}`);

console.log("PASS dateUtils tests (Tehran localDateKey, multi-day events, Persian & Hijri month grids)");
