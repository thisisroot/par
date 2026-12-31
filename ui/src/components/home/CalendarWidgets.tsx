import { For, Show, createMemo, createSignal, onCleanup, onMount } from "solid-js";
import { Portal } from "solid-js/web";
import {
  Calendar,
  ChevronLeft,
  ChevronRight,
  ExternalLink,
  Pencil,
  Plus,
  RefreshCw,
  Settings2,
  Sparkles,
  Trash2,
  Video,
  X
} from "lucide-solid";
import type {
  CalendarEvent,
  CalendarSource,
  CalendarStatePayload,
  HomeTile,
  TodoItem
} from "../../../../protocol";
import {
  addCalendarIcsFile,
  addCalendarIcsUrl,
  addLocalCalendarEvent,
  deleteLocalCalendarEvent,
  pickFile,
  refreshCalendars,
  removeCalendarSource,
  toggleCalendarSource,
  updateCalendarSource
} from "../../lib/bridge";
import {
  buildMonthGrid,
  eventDayKeys,
  localDateKey,
  parseLocalDateKey,
  todayLocalDateKey
} from "./dateUtils";
import { DatePicker } from "../ui/DatePicker";

export interface CalendarWidgetProps {
  tile: HomeTile;
  calendar: CalendarStatePayload;
  todos: TodoItem[];
  isVisible: boolean;
  onOpenUrl: (url: string) => void;
  onPrepareMeeting: (prompt: string) => void;
  onCalendarChanged: (next: CalendarStatePayload) => void;
}

const CAL_COLORS = ["#7dd3fc", "#86efac", "#c4b5fd", "#fca5a5", "#fcd34d", "#f9a8d4", "#fdba74"];

function formatTime(ms: number, hour24: boolean): string {
  return new Intl.DateTimeFormat(undefined, {
    hour: "2-digit",
    minute: "2-digit",
    hour12: !hour24
  }).format(new Date(ms));
}

function formatCountdown(targetMs: number, nowMs: number): string {
  const diff = targetMs - nowMs;
  if (diff <= 0) return "Now";
  const mins = Math.floor(diff / 60000);
  if (mins < 60) return `in ${mins}m`;
  const hrs = Math.floor(mins / 60);
  const rem = mins % 60;
  if (hrs < 24) return rem > 0 ? `in ${hrs}h ${rem}m` : `in ${hrs}h`;
  const days = Math.floor(hrs / 24);
  return `in ${days}d`;
}

function formatUpdatedAgo(ms: number | null | undefined, nowMs: number): string {
  if (!ms) return "";
  const mins = Math.max(0, Math.floor((nowMs - ms) / 60000));
  if (mins < 1) return "Updated just now";
  if (mins < 60) return `Updated ${mins} min ago`;
  const hrs = Math.floor(mins / 60);
  return `Updated ${hrs}h ago`;
}

function formatTimeInput(ms: number): string {
  const d = new Date(ms);
  return `${String(d.getHours()).padStart(2, "0")}:${String(d.getMinutes()).padStart(2, "0")}`;
}

interface CalendarModalProps {
  initialTab: "manage" | "connect" | "event";
  reconnectSource?: CalendarSource | null;
  editingEvent?: CalendarEvent | null;
  sources: CalendarSource[];
  onDone: (next: CalendarStatePayload) => void;
  onClose: () => void;
}

function CalendarManagerModal(props: CalendarModalProps) {
  const [tab, setTab] = createSignal<"manage" | "connect" | "event">(props.initialTab);
  const [name, setName] = createSignal(props.reconnectSource?.name ?? "");
  const [url, setUrl] = createSignal("");
  const [color, setColor] = createSignal(props.reconnectSource?.color ?? CAL_COLORS[1]);
  const [reconnectingId, setReconnectingId] = createSignal<string | null>(props.reconnectSource?.id ?? null);

  const initEv = props.editingEvent;
  const [eventId, setEventId] = createSignal(initEv?.id ?? "");
  const [eventTitle, setEventTitle] = createSignal(initEv?.title ?? "");
  const [eventDate, setEventDate] = createSignal(
    initEv ? (initEv.startDate || localDateKey(new Date(initEv.startMs))) : todayLocalDateKey()
  );
  const [eventTime, setEventTime] = createSignal(initEv ? formatTimeInput(initEv.startMs) : "10:00");
  const [eventDurationMin, setEventDurationMin] = createSignal(
    initEv ? Math.max(15, Math.round((initEv.endMs - initEv.startMs) / 60000)) : 30
  );
  const [eventAllDay, setEventAllDay] = createSignal(Boolean(initEv?.allDay));
  const [eventLocation, setEventLocation] = createSignal(initEv?.location ?? "");
  const [busy, setBusy] = createSignal(false);
  const [err, setErr] = createSignal<string | null>(null);

  const submitUrl = async () => {
    setErr(null);
    setBusy(true);
    try {
      const reconId = reconnectingId();
      const next = reconId
        ? await updateCalendarSource({
            id: reconId,
            name: name() || undefined,
            color: color(),
            reconnectUrl: url()
          })
        : await addCalendarIcsUrl(name() || "Calendar", url(), color());
      props.onDone(next);
      props.onClose();
    } catch (e) {
      setErr(String(e));
    } finally {
      setBusy(false);
    }
  };

  const importFile = async () => {
    setErr(null);
    try {
      const path = await pickFile("Import iCal (.ics) file", ["ics"]);
      if (!path) return;
      setBusy(true);
      const next = await addCalendarIcsFile(name() || "Imported", path, color());
      props.onDone(next);
      props.onClose();
    } catch (e) {
      setErr(String(e));
    } finally {
      setBusy(false);
    }
  };

  const submitLocal = async () => {
    if (!eventTitle().trim()) {
      setErr("Enter an event title.");
      return;
    }
    setErr(null);
    setBusy(true);
    try {
      const parsedDate = parseLocalDateKey(eventDate());
      if (!parsedDate) {
        setErr("Pick a valid date.");
        setBusy(false);
        return;
      }
      let startMs: number;
      let endMs: number;
      let startDate: string | null = null;
      let endDate: string | null = null;
      if (eventAllDay()) {
        const startLocal = new Date(
          parsedDate.getFullYear(),
          parsedDate.getMonth(),
          parsedDate.getDate(),
          0,
          0,
          0,
          0
        );
        const nextDay = new Date(startLocal.getTime());
        nextDay.setDate(nextDay.getDate() + 1);
        startMs = startLocal.getTime();
        endMs = nextDay.getTime();
        startDate = eventDate();
        endDate = localDateKey(nextDay);
      } else {
        const [hh, mm] = eventTime().split(":").map(Number);
        const startLocal = new Date(
          parsedDate.getFullYear(),
          parsedDate.getMonth(),
          parsedDate.getDate(),
          isNaN(hh) ? 10 : hh,
          isNaN(mm) ? 0 : mm,
          0,
          0
        );
        startMs = startLocal.getTime();
        endMs = startMs + Math.max(15, eventDurationMin()) * 60000;
      }
      const next = await addLocalCalendarEvent({
        id: eventId(),
        uid: eventId(),
        calendarId: "local",
        calendarName: "My calendar",
        calendarColor: "#7dd3fc",
        title: eventTitle().trim(),
        startMs,
        endMs,
        startDate,
        endDate,
        allDay: eventAllDay(),
        location: eventLocation().trim(),
        description: "",
        declined: false,
        local: true
      });
      props.onDone(next);
      props.onClose();
    } catch (e) {
      setErr(String(e));
    } finally {
      setBusy(false);
    }
  };

  const handleDeleteEvent = async () => {
    if (!eventId()) return;
    setBusy(true);
    try {
      const next = await deleteLocalCalendarEvent(eventId());
      props.onDone(next);
      props.onClose();
    } catch (e) {
      setErr(String(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <Portal>
      <div
        class="fixed inset-0 z-50 flex items-center justify-center bg-black/55 p-4 backdrop-blur-sm"
        onClick={(e) => {
          if (e.target === e.currentTarget) props.onClose();
        }}
      >
        <div class="w-full max-w-[440px] rounded-2xl border border-[var(--par-border)] bg-[var(--par-glass-solid)] p-4 shadow-2xl text-xs space-y-3">
          <div class="flex items-center justify-between gap-2">
            <div class="flex gap-1">
              <button
                type="button"
                class={`rounded-lg px-2.5 py-1 ${tab() === "manage" ? "bg-[var(--par-accent)] text-[var(--par-on-accent)] font-medium" : "text-par-text-2 hover:bg-white/10"}`}
                onClick={() => {
                  setErr(null);
                  setReconnectingId(null);
                  setTab("manage");
                }}
              >
                Calendars ({props.sources.length})
              </button>
              <button
                type="button"
                class={`rounded-lg px-2.5 py-1 ${tab() === "connect" ? "bg-[var(--par-accent)] text-[var(--par-on-accent)] font-medium" : "text-par-text-2 hover:bg-white/10"}`}
                onClick={() => {
                  setErr(null);
                  setTab("connect");
                }}
              >
                {reconnectingId() ? "Reconnect link" : "Connect link"}
              </button>
              <button
                type="button"
                class={`rounded-lg px-2.5 py-1 ${tab() === "event" ? "bg-[var(--par-accent)] text-[var(--par-on-accent)] font-medium" : "text-par-text-2 hover:bg-white/10"}`}
                onClick={() => {
                  setErr(null);
                  setTab("event");
                }}
              >
                {eventId() ? "Edit event" : "Add event"}
              </button>
            </div>
            <button
              type="button"
              class="rounded-md p-1 text-par-text-3 hover:bg-white/10 hover:text-par-text-1"
              onClick={props.onClose}
              aria-label="Close"
            >
              <X size={14} />
            </button>
          </div>

          <Show when={tab() === "manage"}>
            <div class="par-scroll space-y-2 max-h-[280px] overflow-y-auto pr-0.5">
              <For each={props.sources}>
                {(src) => (
                  <div class="rounded-xl border border-white/10 bg-white/[0.03] p-2.5 space-y-1.5">
                    <div class="flex items-center justify-between gap-2">
                      <label class="flex items-center gap-2 min-w-0 flex-1 cursor-pointer">
                        <input
                          type="checkbox"
                          checked={src.enabled}
                          onChange={async (e) => {
                            try {
                              const next = await toggleCalendarSource(src.id, e.currentTarget.checked);
                              props.onDone(next);
                            } catch (er) {
                              setErr(String(er));
                            }
                          }}
                        />
                        <span class="h-2.5 w-2.5 rounded-full shrink-0" style={{ background: src.color }} />
                        <span class="truncate font-medium text-par-text-1" dir="auto">{src.name}</span>
                        <span class="text-xs text-par-text-3">({src.kind === "local" ? "Local" : src.kind === "ics_file" ? "File" : "Link"})</span>
                      </label>
                      <div class="flex items-center gap-1 shrink-0">
                        <Show when={src.kind === "ics_url"}>
                          <button
                            type="button"
                            class="rounded px-1.5 py-0.5 text-xs text-par-text-2 hover:bg-white/10"
                            onClick={() => {
                              setReconnectingId(src.id);
                              setName(src.name);
                              setColor(src.color);
                              setUrl("");
                              setTab("connect");
                            }}
                          >
                            Reconnect
                          </button>
                        </Show>
                        <Show when={src.id !== "local"}>
                          <button
                            type="button"
                            class="rounded p-1 text-par-text-3 hover:bg-rose-500/20 hover:text-rose-300"
                            title="Remove calendar"
                            onClick={async () => {
                              try {
                                const next = await removeCalendarSource(src.id);
                                props.onDone(next);
                              } catch (er) {
                                setErr(String(er));
                              }
                            }}
                          >
                            <Trash2 size={12} />
                          </button>
                        </Show>
                      </div>
                    </div>
                    <div class="flex items-center gap-1.5 pl-5">
                      <For each={CAL_COLORS}>
                        {(c) => (
                          <button
                            type="button"
                            class={`h-3.5 w-3.5 rounded-full border ${src.color === c ? "border-white scale-110" : "border-transparent opacity-70 hover:opacity-100"}`}
                            style={{ background: c }}
                            title="Calendar colour"
                            onClick={async () => {
                              try {
                                const next = await updateCalendarSource({ id: src.id, color: c });
                                props.onDone(next);
                              } catch (er) {
                                setErr(String(er));
                              }
                            }}
                          />
                        )}
                      </For>
                    </div>
                    <Show when={src.lastError}>
                      <div class="pl-5 text-xs text-amber-300" dir="auto">{src.lastError}</div>
                    </Show>
                  </div>
                )}
              </For>
            </div>
          </Show>

          <Show when={tab() === "connect"}>
            <div class="space-y-2">
              <input
                class="w-full rounded-lg border border-[var(--par-border)] bg-[var(--par-input-bg)] px-2.5 py-1.5 text-xs text-par-text-1 outline-none"
                placeholder="Calendar name (e.g. Work)"
                value={name()}
                onInput={(e) => setName(e.currentTarget.value)}
                dir="auto"
              />
              <input
                class="w-full rounded-lg border border-[var(--par-border)] bg-[var(--par-input-bg)] px-2.5 py-1.5 text-xs text-par-text-1 outline-none"
                placeholder="Private iCal (.ics) HTTPS or webcal:// address"
                type="password"
                value={url()}
                onInput={(e) => setUrl(e.currentTarget.value)}
              />
              <div class="flex items-center gap-1.5">
                <span class="text-xs text-par-text-3">Colour:</span>
                <For each={CAL_COLORS}>
                  {(c) => (
                    <button
                      type="button"
                      class={`h-4 w-4 rounded-full border ${color() === c ? "border-white scale-110" : "border-transparent opacity-70"}`}
                      style={{ background: c }}
                      onClick={() => setColor(c)}
                    />
                  )}
                </For>
              </div>
              <p class="text-xs text-par-text-3 leading-snug">
                Stored safely in Windows Credential Manager. Par checks the link before saving.
              </p>
              <div class="flex flex-wrap gap-1.5">
                <button
                  type="button"
                  disabled={busy() || !url().trim()}
                  class="rounded-lg bg-[var(--par-accent)] px-3 py-1.5 text-[var(--par-on-accent)] font-medium disabled:opacity-50"
                  onClick={submitUrl}
                >
                  {busy() ? "Checking link..." : reconnectingId() ? "Save new link" : "Connect link"}
                </button>
                <Show when={!reconnectingId()}>
                  <button
                    type="button"
                    disabled={busy()}
                    class="rounded-lg border border-[var(--par-border)] px-3 py-1.5 text-par-text-2 hover:bg-white/10"
                    onClick={importFile}
                  >
                    Import .ics file
                  </button>
                </Show>
              </div>
            </div>
          </Show>

          <Show when={tab() === "event"}>
            <div class="space-y-2">
              <input
                class="w-full rounded-lg border border-[var(--par-border)] bg-[var(--par-input-bg)] px-2.5 py-1.5 text-xs text-par-text-1 outline-none"
                placeholder="Meeting or event title"
                value={eventTitle()}
                onInput={(e) => setEventTitle(e.currentTarget.value)}
                dir="auto"
              />
              <div class="flex items-center gap-2">
                <DatePicker
                  class="flex-1"
                  value={eventDate()}
                  onChange={setEventDate}
                  placeholder="Pick date"
                />
                <Show when={!eventAllDay()}>
                  <input
                    type="time"
                    class="w-24 rounded-lg border border-[var(--par-border)] bg-[var(--par-input-bg)] px-2 py-1 text-xs text-par-text-1"
                    value={eventTime()}
                    onInput={(e) => setEventTime(e.currentTarget.value)}
                  />
                  <input
                    type="number"
                    min={15}
                    max={480}
                    step={15}
                    class="w-16 rounded-lg border border-[var(--par-border)] bg-[var(--par-input-bg)] px-2 py-1 text-xs text-par-text-1"
                    value={eventDurationMin()}
                    onInput={(e) => setEventDurationMin(Number(e.currentTarget.value))}
                    title="Duration in minutes"
                  />
                </Show>
              </div>
              <label class="flex items-center gap-2 text-par-text-2">
                <input
                  type="checkbox"
                  checked={eventAllDay()}
                  onChange={(e) => setEventAllDay(e.currentTarget.checked)}
                />
                <span>All-day event</span>
              </label>
              <input
                class="w-full rounded-lg border border-[var(--par-border)] bg-[var(--par-input-bg)] px-2.5 py-1.5 text-xs text-par-text-1 outline-none"
                placeholder="Location or meeting link (optional)"
                value={eventLocation()}
                onInput={(e) => setEventLocation(e.currentTarget.value)}
                dir="auto"
              />
              <div class="flex items-center justify-between gap-2">
                <button
                  type="button"
                  disabled={busy()}
                  class="rounded-lg bg-[var(--par-accent)] px-3 py-1.5 text-[var(--par-on-accent)] font-medium disabled:opacity-50"
                  onClick={submitLocal}
                >
                  {eventId() ? "Update event" : "Save event"}
                </button>
                <Show when={eventId()}>
                  <button
                    type="button"
                    disabled={busy()}
                    class="rounded-lg bg-rose-500/20 px-3 py-1.5 text-rose-300 hover:bg-rose-500/30"
                    onClick={handleDeleteEvent}
                  >
                    Delete event
                  </button>
                </Show>
              </div>
            </div>
          </Show>

          <Show when={err()}>
            <div class="rounded-lg bg-rose-500/15 px-2.5 py-1.5 text-xs text-rose-300" dir="auto">
              {err()}
            </div>
          </Show>
        </div>
      </div>
    </Portal>
  );
}

export function MeetingsWidget(props: CalendarWidgetProps) {
  const [nowMs, setNowMs] = createSignal(Date.now());
  const [modalState, setModalState] = createSignal<{
    tab: "manage" | "connect" | "event";
    reconnect?: CalendarSource | null;
    event?: CalendarEvent | null;
  } | null>(null);
  const [refreshing, setRefreshing] = createSignal(false);

  onMount(() => {
    const id = window.setInterval(() => {
      if (props.isVisible && !document.hidden) setNowMs(Date.now());
    }, 30000);
    onCleanup(() => window.clearInterval(id));
  });

  const hour24 = () => Boolean(props.tile.config.hour24);
  const hideAllDay = () => Boolean(props.tile.config.hideAllDay);
  const hideDeclined = () => props.tile.config.hideDeclined !== false;
  const daysAhead = () => Number(props.tile.config.daysAhead ?? 7);

  const upcoming = createMemo(() => {
    const now = nowMs();
    const limit = now + daysAhead() * 86400000;
    return props.calendar.events.filter((ev) => {
      if (ev.endMs < now) return false;
      if (ev.startMs > limit) return false;
      if (hideAllDay() && ev.allDay) return false;
      if (hideDeclined() && ev.declined) return false;
      return true;
    });
  });

  const latestUpdated = createMemo(() =>
    props.calendar.sources.reduce<number | null>((acc, s) => {
      if (!s.lastUpdatedMs) return acc;
      return acc === null ? s.lastUpdatedMs : Math.max(acc, s.lastUpdatedMs);
    }, null)
  );

  const brokenSource = createMemo(() =>
    props.calendar.sources.find((s) => s.enabled && s.lastError)
  );

  const maxVisible = () => (props.tile.h <= 2 && props.tile.w <= 4 ? 1 : props.tile.h >= 4 ? 6 : 3);

  const doRefresh = async () => {
    setRefreshing(true);
    try {
      const next = await refreshCalendars();
      props.onCalendarChanged(next);
    } finally {
      setRefreshing(false);
    }
  };

  const preparePrompt = (ev: CalendarEvent) => {
    const when = new Date(ev.startMs).toLocaleString();
    const desc = ev.description ? `\nNotes: ${ev.description.slice(0, 600)}` : "";
    props.onPrepareMeeting(
      `Help me prepare for this meeting:\nTitle: ${ev.title}\nTime: ${when}${ev.location ? `\nLocation: ${ev.location}` : ""}${desc}`
    );
  };

  return (
    <div class="flex h-full flex-col justify-between gap-2 overflow-hidden">
      <div class="flex items-center justify-between gap-2">
        <div class="widget-head-title flex items-center gap-1.5 text-xs font-medium text-par-text-2">
          <Calendar size={14} />
          <span>Meetings</span>
          <Show when={latestUpdated()}>
            <span class="text-xs text-par-text-3 font-normal">{formatUpdatedAgo(latestUpdated(), nowMs())}</span>
          </Show>
        </div>
        <div class="flex items-center gap-0.5">
          <button
            type="button"
            class="rounded-md p-1 text-par-text-3 hover:bg-white/10 hover:text-par-text-1"
            title="Manage calendars"
            onClick={() => setModalState({ tab: "manage" })}
          >
            <Settings2 size={13} />
          </button>
          <button
            type="button"
            class="rounded-md p-1 text-par-text-3 hover:bg-white/10 hover:text-par-text-1"
            title="Refresh calendars"
            onClick={doRefresh}
          >
            <RefreshCw size={13} class={refreshing() ? "animate-spin" : ""} />
          </button>
          <button
            type="button"
            class="rounded-md p-1 text-par-text-3 hover:bg-white/10 hover:text-par-text-1"
            title="Add event or calendar"
            onClick={() => setModalState({ tab: "event" })}
          >
            <Plus size={14} />
          </button>
        </div>
      </div>

      <Show when={brokenSource()}>
        {(src) => (
          <div class="rounded-lg bg-amber-500/15 px-2.5 py-1.5 text-xs text-amber-200 flex items-center justify-between gap-2">
            <span class="truncate" dir="auto">{src().name}: {src().lastError}</span>
            <button
              type="button"
              class="underline shrink-0"
              onClick={() => setModalState({ tab: "connect", reconnect: src() })}
            >
              Reconnect
            </button>
          </div>
        )}
      </Show>

      <div class="flex-1 overflow-y-auto space-y-1.5 pr-0.5">
        <Show
          when={upcoming().length > 0}
          fallback={
            <div class="flex h-full flex-col items-center justify-center gap-2 py-3 text-center">
              <p class="text-xs text-par-text-3">
                {props.calendar.sources.length <= 1 && props.calendar.events.length === 0
                  ? "No calendar connected yet"
                  : "Nothing upcoming"}
              </p>
              <button
                type="button"
                class="rounded-lg border border-[var(--par-border)] bg-white/5 px-3 py-1.5 text-xs text-par-text-1 hover:bg-white/10"
                onClick={() => setModalState({ tab: "connect" })}
              >
                Add a calendar
              </button>
            </div>
          }
        >
          <For each={upcoming().slice(0, maxVisible())}>
            {(ev, idx) => (
              <div class="group rounded-xl border border-white/10 bg-white/[0.04] px-2.5 py-2 flex items-start justify-between gap-2">
                <div class="min-w-0 flex-1">
                  <div class="flex items-center gap-1.5">
                    <span class="h-2 w-2 shrink-0 rounded-full" style={{ background: ev.calendarColor }} />
                    <span class="truncate text-xs font-medium text-par-text-1" dir="auto">{ev.title}</span>
                  </div>
                  <div class="mt-0.5 flex items-center gap-2 text-xs text-par-text-3">
                    <span>{ev.allDay ? "All day" : `${formatTime(ev.startMs, hour24())} – ${formatTime(ev.endMs, hour24())}`}</span>
                    <Show when={idx() === 0}>
                      <span class="rounded bg-white/10 px-1.5 py-0.5 text-xs text-par-text-1">
                        {formatCountdown(ev.startMs, nowMs())}
                      </span>
                    </Show>
                  </div>
                </div>
                <div class="flex items-center gap-1 shrink-0">
                  <Show when={ev.local}>
                    <button
                      type="button"
                      class="rounded-md p-1 text-par-text-3 opacity-0 group-hover:opacity-100 hover:bg-white/10 hover:text-par-text-1"
                      title="Edit or delete event"
                      onClick={() => setModalState({ tab: "event", event: ev })}
                    >
                      <Pencil size={11} />
                    </button>
                  </Show>
                  <Show when={ev.joinUrl}>
                    {(url) => (
                      <button
                        type="button"
                        class="flex items-center gap-1 rounded-lg bg-[var(--par-accent)] px-2 py-1 text-xs font-medium text-[var(--par-on-accent)] hover:opacity-90"
                        onClick={() => props.onOpenUrl(url())}
                      >
                        <Video size={11} />
                        <span>Join</span>
                      </button>
                    )}
                  </Show>
                  <Show when={!ev.joinUrl && ev.otherUrl}>
                    {(url) => (
                      <button
                        type="button"
                        class="rounded-md p-1 text-par-text-3 hover:bg-white/10 hover:text-par-text-1"
                        title={url()}
                        onClick={() => props.onOpenUrl(url())}
                      >
                        <ExternalLink size={12} />
                      </button>
                    )}
                  </Show>
                  <button
                    type="button"
                    class="rounded-md p-1 text-par-text-3 hover:bg-white/10 hover:text-par-text-1"
                    title="Prepare this meeting with Par AI"
                    onClick={() => preparePrompt(ev)}
                  >
                    <Sparkles size={12} />
                  </button>
                </div>
              </div>
            )}
          </For>
        </Show>
      </div>

      <Show when={modalState()}>
        {(st) => (
          <CalendarManagerModal
            initialTab={st().tab}
            reconnectSource={st().reconnect}
            editingEvent={st().event}
            sources={props.calendar.sources}
            onDone={props.onCalendarChanged}
            onClose={() => setModalState(null)}
          />
        )}
      </Show>
    </div>
  );
}

export function AgendaWidget(props: CalendarWidgetProps) {
  const days = () => Number(props.tile.config.days ?? 3);
  const hour24 = () => Boolean(props.tile.config.hour24);
  const showTodos = () => props.tile.config.showTodos !== false;

  const grouped = createMemo(() => {
    const startOfToday = new Date();
    startOfToday.setHours(0, 0, 0, 0);
    const allowedDays = new Set<string>();
    const dayLabels = new Map<string, string>();
    for (let i = 0; i < days(); i++) {
      const d = new Date(startOfToday.getFullYear(), startOfToday.getMonth(), startOfToday.getDate() + i, 12, 0, 0, 0);
      const k = localDateKey(d);
      allowedDays.add(k);
      dayLabels.set(k, d.toLocaleDateString(undefined, { weekday: "short", month: "short", day: "numeric" }));
    }

    type AgendaRow = { id: string; dayKey: string; dayLabel: string; timeLabel: string; title: string; color: string; isTodo?: boolean };
    const rows: AgendaRow[] = [];

    for (const ev of props.calendar.events) {
      const keys = eventDayKeys(ev);
      for (const dayKey of keys) {
        if (!allowedDays.has(dayKey)) continue;
        rows.push({
          id: `${ev.id}:${dayKey}`,
          dayKey,
          dayLabel: dayLabels.get(dayKey) ?? dayKey,
          timeLabel: ev.allDay ? "All day" : formatTime(ev.startMs, hour24()),
          title: ev.title,
          color: ev.calendarColor
        });
      }
    }

    if (showTodos()) {
      for (const td of props.todos) {
        if (td.done || !td.dueDate || !allowedDays.has(td.dueDate)) continue;
        rows.push({
          id: `todo-${td.id}`,
          dayKey: td.dueDate,
          dayLabel: dayLabels.get(td.dueDate) ?? td.dueDate,
          timeLabel: "Due",
          title: td.text,
          color: "var(--par-accent)",
          isTodo: true
        });
      }
    }

    rows.sort((a, b) => a.dayKey.localeCompare(b.dayKey) || a.timeLabel.localeCompare(b.timeLabel));
    return rows;
  });

  return (
    <div class="flex h-full flex-col gap-2 overflow-hidden">
      <div class="widget-head-title flex items-center justify-between text-xs font-medium text-par-text-2">
        <span>Agenda</span>
        <span class="text-xs text-par-text-3">Next {days()}d</span>
      </div>
      <div class="par-scroll flex-1 overflow-y-auto space-y-1.5 pr-0.5">
        <Show
          when={grouped().length > 0}
          fallback={<div class="flex h-full items-center justify-center text-xs text-par-text-3">Clear schedule ahead</div>}
        >
          <For each={grouped().slice(0, 14)}>
            {(row) => (
              <div class="flex items-center gap-2 rounded-lg bg-[var(--par-glass-1)] px-2 py-1.5 text-xs">
                <span class="h-2 w-2 shrink-0 rounded-full" style={{ background: row.color }} />
                <span class="shrink-0 whitespace-nowrap text-xs text-par-text-3">{row.dayLabel}</span>
                <span class="shrink-0 whitespace-nowrap tabular-nums text-xs text-par-text-2">{row.timeLabel}</span>
                <span class="min-w-0 flex-1 truncate text-par-text-1" dir="auto">{row.title}</span>
              </div>
            )}
          </For>
        </Show>
      </div>
    </div>
  );
}

export function MonthWidget(props: CalendarWidgetProps) {
  const [offsetMonths, setOffsetMonths] = createSignal(0);

  const calSys = () => {
    const v = String(props.tile.config.calendarSystem ?? "gregory");
    return v === "persian" || v === "islamic" ? v : "gregory";
  };
  const secondCal = () => {
    const v = String(props.tile.config.secondCalendar ?? "none");
    return v === "persian" || v === "islamic" || v === "gregory" ? v : "none";
  };
  const firstDay = () => Number(props.tile.config.firstDay ?? 1);

  const eventDays = createMemo(() => {
    const set = new Set<string>();
    for (const ev of props.calendar.events) {
      for (const k of eventDayKeys(ev)) set.add(k);
    }
    for (const td of props.todos) {
      if (!td.done && td.dueDate) set.add(td.dueDate);
    }
    return set;
  });

  const grid = createMemo(() =>
    buildMonthGrid(calSys(), offsetMonths(), firstDay(), eventDays(), secondCal())
  );

  const secondaryHeader = createMemo(() => {
    if (secondCal() === "none") return "";
    const d = new Date();
    const locale =
      secondCal() === "persian"
        ? "en-US-u-ca-persian"
        : secondCal() === "islamic"
          ? "en-US-u-ca-islamic"
          : "en-US-u-ca-gregory";
    try {
      return new Intl.DateTimeFormat(locale, { day: "numeric", month: "short", year: "numeric" }).format(d);
    } catch {
      return "";
    }
  });

  const weekdayLabels = createMemo(() => {
    const base = ["Su", "Mo", "Tu", "We", "Th", "Fr", "Sa"];
    const fd = firstDay();
    return [...base.slice(fd), ...base.slice(0, fd)];
  });

  return (
    <div class="flex h-full flex-col gap-1.5 overflow-hidden">
      <div class="flex items-center justify-between">
        <div>
          <div class="text-xs font-medium text-par-text-1">{grid().headerLabel}</div>
          <Show when={secondaryHeader()}>
            <div class="text-xs text-par-text-3">{secondaryHeader()}</div>
          </Show>
        </div>
        <div class="flex items-center gap-0.5">
          <button
            type="button"
            class="rounded p-1 text-par-text-3 hover:bg-white/10 hover:text-par-text-1"
            onClick={() => setOffsetMonths((m) => m - 1)}
            aria-label="Previous month"
          >
            <ChevronLeft size={13} />
          </button>
          <button
            type="button"
            class="rounded px-1.5 py-0.5 text-xs text-par-text-3 hover:bg-white/10 hover:text-par-text-1"
            onClick={() => setOffsetMonths(0)}
          >
            Today
          </button>
          <button
            type="button"
            class="rounded p-1 text-par-text-3 hover:bg-white/10 hover:text-par-text-1"
            onClick={() => setOffsetMonths((m) => m + 1)}
            aria-label="Next month"
          >
            <ChevronRight size={13} />
          </button>
        </div>
      </div>

      <div class="grid grid-cols-7 gap-0.5 text-center text-xs text-par-text-3">
        <For each={weekdayLabels()}>{(w) => <div>{w}</div>}</For>
      </div>
      <div class="grid flex-1 grid-cols-7 gap-0.5 text-center text-xs">
        <For each={grid().cells}>
          {(c) => (
            <div
              class={`relative flex flex-col items-center justify-center rounded-md leading-none ${
                c.isToday
                  ? "bg-[var(--par-accent)] font-semibold text-[var(--par-on-accent)]"
                  : c.gregDate
                    ? "text-par-text-2 hover:bg-white/10"
                    : ""
              }`}
            >
              <span>{c.displayDay}</span>
              <Show when={c.secondaryDay && !c.isToday}>
                <span class="text-[8px] text-par-text-3">{c.secondaryDay}</span>
              </Show>
              <Show when={c.hasEvent && !c.isToday}>
                <span class="absolute bottom-0.5 h-1 w-1 rounded-full bg-[var(--par-accent)]" />
              </Show>
            </div>
          )}
        </For>
      </div>
    </div>
  );
}
