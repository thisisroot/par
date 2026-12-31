import type { CalendarEvent } from "../../../../protocol";

/** Returns local YYYY-MM-DD (never UTC toISOString, which is wrong ahead of UTC). */
export function localDateKey(d: Date): string {
  const y = d.getFullYear();
  const m = String(d.getMonth() + 1).padStart(2, "0");
  const day = String(d.getDate()).padStart(2, "0");
  return `${y}-${m}-${day}`;
}

export function todayLocalDateKey(): string {
  return localDateKey(new Date());
}

/** Parse a plain YYYY-MM-DD date string into a local Date at noon (DST-safe). */
export function parseLocalDateKey(key: string): Date | null {
  const m = /^(\d{4})-(\d{2})-(\d{2})$/.exec(key.trim());
  if (!m) return null;
  const y = Number(m[1]);
  const mo = Number(m[2]) - 1;
  const day = Number(m[3]);
  const d = new Date(y, mo, day, 12, 0, 0, 0);
  return isNaN(d.getTime()) ? null : d;
}

/** Returns all local YYYY-MM-DD date keys covered by an event (including multi-day events). */
export function eventDayKeys(ev: CalendarEvent): string[] {
  const keys: string[] = [];
  if (ev.allDay && ev.startDate) {
    const start = parseLocalDateKey(ev.startDate);
    if (start) {
      const end = ev.endDate ? parseLocalDateKey(ev.endDate) : null;
      // ICS DTEND for VALUE=DATE is exclusive
      const cur = new Date(start.getTime());
      const limitMs = end && end.getTime() > start.getTime() ? end.getTime() - 1 : start.getTime();
      for (let guard = 0; guard < 120 && cur.getTime() <= limitMs; guard++) {
        keys.push(localDateKey(cur));
        cur.setDate(cur.getDate() + 1);
      }
      if (keys.length > 0) return keys;
    }
  }

  const startDate = new Date(ev.startMs);
  const endTs = Math.max(ev.startMs, ev.endMs - 1);
  const endDate = new Date(endTs);
  const cur = new Date(startDate.getFullYear(), startDate.getMonth(), startDate.getDate(), 12, 0, 0, 0);
  const endNoon = new Date(endDate.getFullYear(), endDate.getMonth(), endDate.getDate(), 12, 0, 0, 0);
  for (let guard = 0; guard < 120 && cur.getTime() <= endNoon.getTime(); guard++) {
    keys.push(localDateKey(cur));
    cur.setDate(cur.getDate() + 1);
  }
  return keys;
}

export interface CalendarMonthCell {
  gregDate: Date | null;
  key: string;
  displayDay: string;
  secondaryDay: string;
  isToday: boolean;
  hasEvent: boolean;
}

export interface CalendarMonthGrid {
  headerLabel: string;
  cells: CalendarMonthCell[];
}

function getCalParts(
  d: Date,
  calSys: "gregory" | "persian" | "islamic"
): { year: number; month: number; day: number } {
  if (calSys === "gregory") {
    return { year: d.getFullYear(), month: d.getMonth() + 1, day: d.getDate() };
  }
  const fmt = new Intl.DateTimeFormat(`en-US-u-ca-${calSys}`, {
    year: "numeric",
    month: "numeric",
    day: "numeric"
  });
  const parts = fmt.formatToParts(d);
  const year = Number(parts.find((p) => p.type === "year")?.value ?? "0");
  const month = Number(parts.find((p) => p.type === "month")?.value ?? "1");
  const day = Number(parts.find((p) => p.type === "day")?.value ?? "1");
  return { year, month, day };
}

/**
 * Builds a true month grid for Gregorian, Persian (Jalali), or Hijri (Islamic) calendars.
 * Every cell corresponds to a real day of that calendar system's month (29, 30, or 31 days).
 */
export function buildMonthGrid(
  calSys: "gregory" | "persian" | "islamic",
  offsetMonths: number,
  firstDayOfWeek: number,
  eventDays: Set<string>,
  secondCal: "none" | "gregory" | "persian" | "islamic" = "none",
  anchorDate: Date = new Date()
): CalendarMonthGrid {
  const todayKey = localDateKey(anchorDate);
  const baseNoon = new Date(
    anchorDate.getFullYear(),
    anchorDate.getMonth(),
    anchorDate.getDate(),
    12,
    0,
    0,
    0
  );

  // Step 1: find day 1 of the current month in `calSys`
  let cursor = new Date(baseNoon.getTime());
  if (calSys === "gregory") {
    cursor = new Date(baseNoon.getFullYear(), baseNoon.getMonth() + offsetMonths, 1, 12, 0, 0, 0);
  } else {
    const startParts = getCalParts(cursor, calSys);
    for (let i = 0; i < 35; i++) {
      const p = getCalParts(cursor, calSys);
      if (p.day === 1 && p.month === startParts.month) break;
      cursor.setDate(cursor.getDate() - 1);
    }
    // Step 2: move by offsetMonths
    if (offsetMonths > 0) {
      for (let m = 0; m < offsetMonths; m++) {
        const curMonth = getCalParts(cursor, calSys).month;
        for (let guard = 0; guard < 35; guard++) {
          cursor.setDate(cursor.getDate() + 1);
          if (getCalParts(cursor, calSys).month !== curMonth) break;
        }
      }
    } else if (offsetMonths < 0) {
      for (let m = 0; m < -offsetMonths; m++) {
        cursor.setDate(cursor.getDate() - 1);
        const prevMonth = getCalParts(cursor, calSys).month;
        for (let guard = 0; guard < 35; guard++) {
          const prev = new Date(cursor.getTime());
          prev.setDate(prev.getDate() - 1);
          if (getCalParts(prev, calSys).month !== prevMonth) break;
          cursor = prev;
        }
      }
    }
  }

  const targetParts = getCalParts(cursor, calSys);
  const locale = calSys === "gregory" ? undefined : `en-US-u-ca-${calSys}`;
  let headerLabel = "";
  try {
    headerLabel = new Intl.DateTimeFormat(locale, { month: "long", year: "numeric" }).format(cursor);
  } catch {
    headerLabel = cursor.toLocaleDateString(undefined, { month: "long", year: "numeric" });
  }

  const secFmt =
    secondCal !== "none" && secondCal !== calSys
      ? new Intl.DateTimeFormat(`en-US-u-ca-${secondCal}`, { day: "numeric" })
      : null;

  const startOffset = (cursor.getDay() - firstDayOfWeek + 7) % 7;
  const cells: CalendarMonthCell[] = [];
  for (let i = 0; i < startOffset; i++) {
    cells.push({
      gregDate: null,
      key: `pad-${i}`,
      displayDay: "",
      secondaryDay: "",
      isToday: false,
      hasEvent: false
    });
  }

  const iter = new Date(cursor.getTime());
  for (let guard = 0; guard < 35; guard++) {
    const p = getCalParts(iter, calSys);
    if (p.month !== targetParts.month) break;
    const key = localDateKey(iter);
    cells.push({
      gregDate: new Date(iter.getTime()),
      key,
      displayDay: String(p.day),
      secondaryDay: secFmt ? secFmt.format(iter) : "",
      isToday: key === todayKey,
      hasEvent: eventDays.has(key)
    });
    iter.setDate(iter.getDate() + 1);
  }

  return { headerLabel, cells };
}
