export type WidgetCategory = "Calendar" | "Productivity" | "Browser" | "Time" | "AI";

export interface ConfigFieldSchema {
  key: string;
  label: string;
  type: "text" | "textarea" | "number" | "boolean" | "select";
  defaultValue?: boolean;
  options?: { value: string; label: string }[];
  min?: number;
  max?: number;
  placeholder?: string;
}

export interface WidgetMeta {
  type: string;
  name: string;
  category: WidgetCategory;
  description: string;
  minW: number;
  minH: number;
  defaultW: number;
  defaultH: number;
  maxW: number;
  maxH: number;
  usesInternet: boolean;
  configSchema: ConfigFieldSchema[];
}

export const WIDGET_REGISTRY: WidgetMeta[] = [
  {
    type: "meetings",
    name: "Meetings",
    category: "Calendar",
    description: "Next up, live countdown, and one-click Join for Meet, Zoom, Teams & Webex.",
    minW: 3,
    minH: 2,
    defaultW: 4,
    defaultH: 3,
    maxW: 12,
    maxH: 6,
    usesInternet: true,
    configSchema: [
      { key: "hour24", label: "24-hour clock", type: "boolean" },
      { key: "hideAllDay", label: "Hide all-day events", type: "boolean" },
      { key: "hideDeclined", label: "Hide declined meetings", type: "boolean", defaultValue: true },
      { key: "daysAhead", label: "Days ahead", type: "number", min: 1, max: 14 }
    ]
  },
  {
    type: "agenda",
    name: "Agenda",
    category: "Calendar",
    description: "Day or week schedule combining your calendars and due-dated to-dos.",
    minW: 3,
    minH: 2,
    defaultW: 4,
    defaultH: 3,
    maxW: 12,
    maxH: 6,
    usesInternet: true,
    configSchema: [
      { key: "days", label: "Days to show", type: "number", min: 1, max: 14 },
      { key: "showTodos", label: "Include due to-dos", type: "boolean", defaultValue: true },
      { key: "hour24", label: "24-hour clock", type: "boolean" }
    ]
  },
  {
    type: "month",
    name: "Month",
    category: "Calendar",
    description: "Monthly calendar with Gregorian, Persian (Jalali), or Hijri dates.",
    minW: 3,
    minH: 3,
    defaultW: 4,
    defaultH: 3,
    maxW: 8,
    maxH: 6,
    usesInternet: false,
    configSchema: [
      {
        key: "calendarSystem",
        label: "Calendar system",
        type: "select",
        options: [
          { value: "gregory", label: "Gregorian" },
          { value: "persian", label: "Persian (Jalali)" },
          { value: "islamic", label: "Hijri" }
        ]
      },
      {
        key: "secondCalendar",
        label: "Second calendar",
        type: "select",
        options: [
          { value: "none", label: "None" },
          { value: "persian", label: "Persian (Jalali)" },
          { value: "islamic", label: "Hijri" },
          { value: "gregory", label: "Gregorian" }
        ]
      },
      {
        key: "firstDay",
        label: "First day of week",
        type: "select",
        options: [
          { value: "0", label: "Sunday" },
          { value: "1", label: "Monday" },
          { value: "6", label: "Saturday" }
        ]
      }
    ]
  },
  {
    type: "search",
    name: "Search",
    category: "Browser",
    description: "Search the web or jump straight to open tabs.",
    minW: 4,
    minH: 1,
    defaultW: 8,
    defaultH: 1,
    maxW: 12,
    maxH: 2,
    usesInternet: true,
    configSchema: [
      { key: "placeholder", label: "Placeholder text", type: "text", placeholder: "Search or enter address" },
      { key: "suggestOpenTabs", label: "Suggest open tabs", type: "boolean", defaultValue: true }
    ]
  },
  {
    type: "shortcuts",
    name: "Shortcuts",
    category: "Browser",
    description: "Quick links to your favourite websites.",
    minW: 3,
    minH: 1,
    defaultW: 6,
    defaultH: 2,
    maxW: 12,
    maxH: 4,
    usesInternet: false,
    configSchema: [
      {
        key: "layout",
        label: "Layout",
        type: "select",
        options: [
          { value: "grid", label: "Grid" },
          { value: "list", label: "List" }
        ]
      },
      { key: "showLabels", label: "Show names", type: "boolean", defaultValue: true }
    ]
  },
  {
    type: "clock",
    name: "Clock",
    category: "Time",
    description: "Digital or analogue clock with optional seconds and date.",
    minW: 2,
    minH: 1,
    defaultW: 4,
    defaultH: 2,
    maxW: 8,
    maxH: 4,
    usesInternet: false,
    configSchema: [
      {
        key: "style",
        label: "Clock style",
        type: "select",
        options: [
          { value: "digital", label: "Digital" },
          { value: "analog", label: "Analogue" }
        ]
      },
      { key: "hour24", label: "24-hour clock", type: "boolean" },
      { key: "showSeconds", label: "Show seconds", type: "boolean" },
      { key: "showDate", label: "Show date", type: "boolean", defaultValue: true }
    ]
  },
  {
    type: "world-clocks",
    name: "World clocks",
    category: "Time",
    description: "Track cities around the world with working-hours tinting.",
    minW: 3,
    minH: 2,
    defaultW: 4,
    defaultH: 2,
    maxW: 12,
    maxH: 4,
    usesInternet: false,
    configSchema: [
      { key: "hour24", label: "24-hour clock", type: "boolean" }
    ]
  },
  {
    type: "todo",
    name: "To-do",
    category: "Productivity",
    description: "Tasks with due dates (shown in Agenda), repeat, and multiple lists.",
    minW: 3,
    minH: 2,
    defaultW: 4,
    defaultH: 3,
    maxW: 8,
    maxH: 6,
    usesInternet: false,
    configSchema: [
      { key: "hideDone", label: "Hide completed tasks", type: "boolean" }
    ]
  },
  {
    type: "notes",
    name: "Notes",
    category: "Productivity",
    description: "Quick local notes that save as you type.",
    minW: 3,
    minH: 2,
    defaultW: 4,
    defaultH: 2,
    maxW: 8,
    maxH: 6,
    usesInternet: false,
    configSchema: []
  },
  {
    type: "focus",
    name: "Focus timer",
    category: "Productivity",
    description: "Work and break intervals with round counter.",
    minW: 3,
    minH: 2,
    defaultW: 4,
    defaultH: 2,
    maxW: 6,
    maxH: 4,
    usesInternet: false,
    configSchema: [
      { key: "workMin", label: "Focus minutes", type: "number", min: 5, max: 90 },
      { key: "breakMin", label: "Break minutes", type: "number", min: 1, max: 30 }
    ]
  },
  {
    type: "countdown",
    name: "Countdown",
    category: "Time",
    description: "Count down to an upcoming launch, trip, or deadline.",
    minW: 3,
    minH: 1,
    defaultW: 4,
    defaultH: 2,
    maxW: 8,
    maxH: 3,
    usesInternet: false,
    configSchema: [
      { key: "eventName", label: "Event name", type: "text", placeholder: "Launch day" },
      { key: "targetDate", label: "Target date (YYYY-MM-DD)", type: "text", placeholder: "YYYY-MM-DD" }
    ]
  },
  {
    type: "ask-ai",
    name: "Ask Par AI",
    category: "AI",
    description: "Start a chat or click your own saved prompt buttons.",
    minW: 3,
    minH: 1,
    defaultW: 6,
    defaultH: 2,
    maxW: 12,
    maxH: 3,
    usesInternet: true,
    configSchema: [
      { key: "prompts", label: "Quick prompts (comma separated)", type: "text", placeholder: "Summarize my day, Draft an email, Explain this" }
    ]
  },
  {
    type: "continue",
    name: "Continue",
    category: "Browser",
    description: "Jump back to open or sleeping tabs in this workspace.",
    minW: 3,
    minH: 2,
    defaultW: 4,
    defaultH: 2,
    maxW: 8,
    maxH: 5,
    usesInternet: false,
    configSchema: [
      { key: "count", label: "Max items", type: "number", min: 2, max: 12 }
    ]
  },
  {
    type: "downloads",
    name: "Downloads",
    category: "Browser",
    description: "Quick view of active and recent downloads.",
    minW: 3,
    minH: 2,
    defaultW: 4,
    defaultH: 2,
    maxW: 8,
    maxH: 4,
    usesInternet: false,
    configSchema: []
  },
  {
    type: "greeting",
    name: "Greeting",
    category: "Browser",
    description: "Par emblem and warm time-of-day greeting.",
    minW: 4,
    minH: 1,
    defaultW: 8,
    defaultH: 2,
    maxW: 12,
    maxH: 3,
    usesInternet: false,
    configSchema: [
      { key: "name", label: "Your name", type: "text", placeholder: "Optional" },
      { key: "customText", label: "Custom greeting", type: "text", placeholder: "Leave blank for automatic" }
    ]
  },
  {
    type: "calculator",
    name: "Calculator",
    category: "Productivity",
    description: "Quick local arithmetic calculator right on Home.",
    minW: 3,
    minH: 2,
    defaultW: 4,
    defaultH: 2,
    maxW: 6,
    maxH: 3,
    usesInternet: false,
    configSchema: []
  },
  {
    type: "day-progress",
    name: "Day progress",
    category: "Time",
    description: "Visual progress bars for today and the current year.",
    minW: 3,
    minH: 2,
    defaultW: 4,
    defaultH: 2,
    maxW: 8,
    maxH: 3,
    usesInternet: false,
    configSchema: []
  },
  {
    type: "quote",
    name: "Quote or text",
    category: "Productivity",
    description: "Your own daily quote or reminder rotating each day.",
    minW: 3,
    minH: 1,
    defaultW: 4,
    defaultH: 2,
    maxW: 12,
    maxH: 3,
    usesInternet: false,
    configSchema: [
      { key: "quotes", label: "Quotes (one per line)", type: "textarea", placeholder: "Add your own lines" }
    ]
  },
  {
    type: "habits",
    name: "Habits",
    category: "Productivity",
    description: "Simple daily habit tracker stored locally.",
    minW: 3,
    minH: 2,
    defaultW: 4,
    defaultH: 3,
    maxW: 8,
    maxH: 5,
    usesInternet: false,
    configSchema: []
  },
  {
    type: "par-status",
    name: "Par status",
    category: "Browser",
    description: "Live count of awake and sleeping tabs.",
    minW: 3,
    minH: 2,
    defaultW: 4,
    defaultH: 2,
    maxW: 6,
    maxH: 3,
    usesInternet: false,
    configSchema: []
  }
];

export function getWidgetMeta(type: string): WidgetMeta {
  return (
    WIDGET_REGISTRY.find((w) => w.type === type) ?? {
      type,
      name: type,
      category: "Browser",
      description: "",
      minW: 2,
      minH: 1,
      defaultW: 4,
      defaultH: 2,
      maxW: 12,
      maxH: 6,
      usesInternet: false,
      configSchema: []
    }
  );
}
