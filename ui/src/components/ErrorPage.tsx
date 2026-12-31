import { Show, createEffect, createMemo, createSignal, onCleanup, onMount } from "solid-js";
import { AlertTriangle, ArrowLeft, Copy, RefreshCw, Search, ShieldAlert, Sparkles, WifiOff } from "lucide-solid";
import type { TabErrorInfo } from "../../../protocol";

interface ErrorPageProps {
  error: TabErrorInfo;
  active: boolean;
  gameEnabled: boolean;
  reducedMotion: boolean;
  theme: "dark" | "light";
  onRetry: (manual?: boolean) => void;
  onGoBack: () => void;
  onSearch: (query: string) => void;
  onNetworkSettings: () => void;
  onClearSiteCookies: () => void;
  onProbeSite: (url: string) => Promise<boolean>;
  onCopyDetails: (text: string) => void;
  onAskAi: (prompt: string) => void;
}

const BEST_SCORE_KEY = "par.featherFlight.best.v1";

// Tracks auto-retry attempt counts per tabId::url so retries follow 5s/15s/30s/60s and stop
const retryAttemptsByKey = new Map<string, number>();

export function resetRetryAttempts(tabId: string) {
  for (const key of Array.from(retryAttemptsByKey.keys())) {
    if (key.startsWith(`${tabId}::`)) {
      retryAttemptsByKey.delete(key);
    }
  }
}

function siteHost(rawUrl: string): string {
  try {
    const u = new URL(rawUrl);
    return u.hostname || rawUrl;
  } catch {
    return rawUrl || "this site";
  }
}

interface ErrorCopy {
  title: string;
  body: string;
  allowGame: boolean;
  primaryLabel: string;
  primaryAction: "retry" | "back";
  secondary?: { label: string; action: "retry" | "search" | "network" | "cookies" };
}

function describeError(err: TabErrorInfo): ErrorCopy {
  const site = siteHost(err.url);
  if (err.isCrash || err.status === "PROCESS_FAILED") {
    return {
      title: "This page crashed",
      body: "The page stopped unexpectedly. Reloading usually brings it back.",
      allowGame: false,
      primaryLabel: "Reload",
      primaryAction: "retry"
    };
  }
  if (err.isCertError || err.status.startsWith("CERTIFICATE_") || err.status === "CLIENT_CERTIFICATE_CONTAINS_ERRORS") {
    const detail =
      err.status === "CERTIFICATE_EXPIRED"
        ? "The website's security certificate is out of date."
        : err.status === "CERTIFICATE_COMMON_NAME_IS_INCORRECT"
          ? "The website's security certificate doesn't match this address."
          : err.status === "CERTIFICATE_REVOKED"
            ? "The website's security certificate has been revoked."
            : "The website's security certificate isn't trusted.";
    return {
      title: "This connection isn't private",
      body: `${detail} Someone could be able to read or change what you send.`,
      allowGame: false,
      primaryLabel: "Go back",
      primaryAction: "back",
      secondary: { label: "Try again", action: "retry" }
    };
  }
  if (err.httpStatusCode >= 400) {
    return {
      title: `${site} returned an error (${err.httpStatusCode})`,
      body: "The server responded with an error and sent no page to display.",
      allowGame: true,
      primaryLabel: "Try again",
      primaryAction: "retry"
    };
  }
  switch (err.status) {
    case "HOST_NAME_NOT_RESOLVED":
      return {
        title: `Can't find ${site}`,
        body: "No website answers at this address. Check the spelling, or it may no longer exist.",
        allowGame: true,
        primaryLabel: "Try again",
        primaryAction: "retry",
        secondary: { label: `Search for ${site}`, action: "search" }
      };
    case "DISCONNECTED":
      return {
        title: "You're offline",
        body: "Par will open this page as soon as your internet is back.",
        allowGame: true,
        primaryLabel: "Try again",
        primaryAction: "retry",
        secondary: { label: "Network settings", action: "network" }
      };
    case "TIMEOUT":
      return {
        title: `${site} is taking too long`,
        body: "The website is there, but it didn't answer in time.",
        allowGame: true,
        primaryLabel: "Try again",
        primaryAction: "retry"
      };
    case "CANNOT_CONNECT":
    case "SERVER_UNREACHABLE":
    case "CONNECTION_ABORTED":
    case "CONNECTION_RESET":
      return {
        title: `${site} isn't answering`,
        body: "Par couldn't connect to this server. It may be down or refusing connections.",
        allowGame: true,
        primaryLabel: "Try again",
        primaryAction: "retry"
      };
    case "REDIRECT_FAILED":
      return {
        title: `${site} keeps sending us in circles`,
        body: "This page redirected too many times. Clearing cookies for this site often fixes it.",
        allowGame: true,
        primaryLabel: "Try again",
        primaryAction: "retry",
        secondary: { label: "Clear this site's cookies", action: "cookies" }
      };
    case "VALID_AUTHENTICATION_CREDENTIALS_REQUIRED":
    case "VALID_PROXY_AUTHENTICATION_REQUIRED":
      return {
        title: "Sign-in required",
        body: "This network or site requires authentication before loading the page.",
        allowGame: false,
        primaryLabel: "Try again",
        primaryAction: "retry"
      };
    default:
      return {
        title: `Something went wrong opening ${site}`,
        body: "Par couldn't finish loading this page.",
        allowGame: true,
        primaryLabel: "Try again",
        primaryAction: "retry"
      };
  }
}

export function ErrorPage(props: ErrorPageProps) {
  const copy = createMemo(() => describeError(props.error));
  const showGame = createMemo(() => copy().allowGame && props.gameEnabled);
  const [backBannerText, setBackBannerText] = createSignal<string | null>(null);
  const [gameState, setGameState] = createSignal<"idle" | "play" | "paused" | "over">("idle");
  const [statusText, setStatusText] = createSignal("Hold Space, or press and hold the mouse, to rise");
  const [bestScore, setBestScore] = createSignal<number>(
    Number(localStorage.getItem(BEST_SCORE_KEY) || "0") || 0
  );

  let canvasEl: HTMLCanvasElement | undefined;
  let raf = 0;

  const techSummary = createMemo(() => {
    const code = props.error.errCode || props.error.status;
    const when = new Date(props.error.timestampMs || Date.now()).toLocaleString();
    return `${code}\nAddress: ${props.error.url}\nTime: ${when}`;
  });

  // Coming-back auto-retry:
  // - Never auto-retry cert errors, crashes, or failed POST form submissions
  // - Never reload while the game is playing OR paused
  // - Keep attempt count per tab + address across failed retries and stop after 5/15/30/60s
  // - Show "{site} is back" only after a real cookie-less reachability probe succeeds
  createEffect(() => {
    const err = props.error;
    setBackBannerText(null);
    if (!props.active || err.isCertError || err.isCrash || err.isPost) return;

    const isGameBusy = () => gameState() === "play" || gameState() === "paused";

    if (err.status === "DISCONNECTED") {
      const onOnline = () => {
        if (!props.active || document.hidden) return;
        if (isGameBusy()) {
          setBackBannerText("You're back online");
        } else {
          props.onRetry(false);
        }
      };
      window.addEventListener("online", onOnline);
      onCleanup(() => window.removeEventListener("online", onOnline));
      return;
    }

    const delays = [5000, 15000, 30000, 60000];
    const key = `${err.tabId}::${err.url}`;
    const attempt = retryAttemptsByKey.get(key) ?? 0;
    if (attempt >= delays.length) return;

    let cancelled = false;
    const timer = window.setTimeout(() => {
      if (cancelled || !props.active || document.hidden) return;
      retryAttemptsByKey.set(key, attempt + 1);
      if (isGameBusy()) {
        void props.onProbeSite(err.url).then((ok) => {
          if (!cancelled && ok) {
            setBackBannerText(`${siteHost(err.url)} is back`);
          }
        });
      } else {
        props.onRetry(false);
      }
    }, delays[attempt]);

    onCleanup(() => {
      cancelled = true;
      window.clearTimeout(timer);
    });
  });

  // Feather flight game engine (0 RAF loops unless playing; fixed 1/120s step)
  // Attached in createEffect gated on showGame() so switching from cert/crash to game always binds cleanly.
  createEffect(() => {
    if (!showGame()) return;
    const c = canvasEl;
    if (!c) return;
    const ctx = c.getContext("2d");
    if (!ctx) return;

    const H = 230;
    let W = 600;
    let st: "idle" | "play" | "paused" | "over" = "idle";
    let y = H / 2;
    let v = 0;
    let up = false;
    let t = 0;
    let score = 0;
    let bonus = 0;
    let obs: Array<{ x: number; top: number; gap: number }> = [];
    let orbs: Array<{ x: number; y: number; got?: number }> = [];
    let stars: Array<{ x: number; y: number; z: number }> = [];
    let last = 0;
    let next = W * 0.75;

    const speed = () => Math.min(360, 190 + t * 4);
    const accentColor = () =>
      getComputedStyle(document.documentElement).getPropertyValue("--par-ice").trim() || "#a5d4ff";

    const stopLoop = () => {
      if (raf) {
        cancelAnimationFrame(raf);
        raf = 0;
      }
    };

    const draw = () => {
      const isLight = props.theme === "light";
      const accent = accentColor();
      ctx.clearRect(0, 0, W, H);

      // Stars
      for (const q of stars) {
        ctx.fillStyle = isLight
          ? `rgba(40, 75, 120, ${q.z * 0.35})`
          : `rgba(190, 222, 255, ${q.z * 0.8})`;
        ctx.fillRect(q.x, q.y, q.z * 4, q.z * 4);
      }

      // Glass pillars
      for (const o of obs) {
        const parts: Array<[number, number, "b" | "t"]> = [
          [0, o.top, "b"],
          [o.top + o.gap, H - o.top - o.gap, "t"]
        ];
        for (const [ry, rh, edge] of parts) {
          const g = ctx.createLinearGradient(o.x, 0, o.x + 38, 0);
          g.addColorStop(0, isLight ? "rgba(65,115,175,0.34)" : "rgba(165,212,255,0.42)");
          g.addColorStop(1, isLight ? "rgba(65,115,175,0.12)" : "rgba(165,212,255,0.12)");
          ctx.fillStyle = g;
          ctx.strokeStyle = isLight ? "rgba(50,95,155,0.48)" : "rgba(200,228,255,0.6)";
          ctx.beginPath();
          ctx.roundRect(o.x, ry, 38, rh, edge === "b" ? [0, 0, 11, 11] : [11, 11, 0, 0]);
          ctx.fill();
          ctx.stroke();
        }
      }

      // Dawn lights
      for (const o of orbs) {
        const g = ctx.createRadialGradient(o.x, o.y, 1, o.x, o.y, 15);
        g.addColorStop(0, "#fff0ea");
        g.addColorStop(0.3, "#ffb2aa");
        g.addColorStop(1, "rgba(255,178,170,0)");
        ctx.fillStyle = g;
        ctx.beginPath();
        ctx.arc(o.x, o.y, 15, 0, Math.PI * 2);
        ctx.fill();
      }

      // Par feather
      ctx.save();
      ctx.translate(86, y);
      ctx.rotate(Math.max(-0.5, Math.min(0.6, v / 420)));
      const f = ctx.createLinearGradient(-22, 0, 22, 0);
      f.addColorStop(0, accent);
      f.addColorStop(1, isLight ? "#1a3556" : "#f0f8ff");
      ctx.fillStyle = f;
      for (const a of [0.42, 0, -0.42]) {
        ctx.save();
        ctx.translate(-19, 2);
        ctx.rotate(a);
        ctx.beginPath();
        ctx.moveTo(0, 0);
        ctx.quadraticCurveTo(18, -11, a ? 30 : 42, 0);
        ctx.quadraticCurveTo(18, 8, 0, 0);
        ctx.fill();
        ctx.restore();
      }
      ctx.restore();

      // Score
      ctx.fillStyle = isLight ? "#0f172a" : "#eef3fb";
      ctx.textAlign = "right";
      ctx.font = "600 17px Segoe UI, system-ui";
      ctx.fillText(String(score), W - 16, 27);

      if (st !== "play") {
        ctx.textAlign = "center";
        ctx.font = "600 17px Segoe UI, system-ui";
        ctx.fillText(
          st === "over"
            ? `Nice flight. Score ${score}`
            : st === "paused"
              ? "Paused"
              : "Waiting? Fly a bit.",
          W / 2,
          H / 2 - 6
        );
        ctx.font = "13px Segoe UI, system-ui";
        ctx.fillStyle = isLight ? "#475569" : "#c9d3e4";
        ctx.fillText(
          st === "over"
            ? "Space or click to try again"
            : st === "paused"
              ? "Space or click to resume"
              : "Space or click to start",
          W / 2,
          H / 2 + 18
        );
      }
    };

    const reset = () => {
      st = "idle";
      setGameState("idle");
      y = H / 2;
      v = 0;
      t = 0;
      score = 0;
      bonus = 0;
      obs = [];
      orbs = [];
      next = W * 0.75;
      up = false;
      stopLoop();
      draw();
    };

    const over = () => {
      st = "over";
      setGameState("over");
      up = false;
      last = performance.now();
      stopLoop();
      const nextBest = Math.max(bestScore(), score);
      setBestScore(nextBest);
      try {
        localStorage.setItem(BEST_SCORE_KEY, String(nextBest));
      } catch {
        // ignore storage errors
      }
      setStatusText(`You scored ${score}. Press Space or click to fly again`);
      draw();
    };

    const spawn = () => {
      const gap = Math.max(92, 128 - t * 0.7);
      const top = 22 + Math.random() * (H - gap - 44);
      obs.push({ x: W + 30, top, gap });
      if (Math.random() < 0.75) {
        orbs.push({ x: W + 49, y: top + gap * (0.3 + Math.random() * 0.4) });
      }
      next = 235 + Math.random() * 70;
    };

    const step = (dt: number) => {
      t += dt;
      const s = speed() * dt;
      v += (up ? -620 : 520) * dt;
      v = Math.max(-230, Math.min(250, v));
      y += v * dt;
      if (y < 10) {
        y = 10;
        v = 0;
      }
      if (y > H - 10) {
        over();
        return;
      }
      next -= s;
      if (next <= 0) spawn();
      for (const o of obs) {
        o.x -= s;
        if (o.x < 98 && o.x + 38 > 72 && (y - 7 < o.top || y + 7 > o.top + o.gap)) {
          over();
          return;
        }
      }
      for (const o of orbs) {
        o.x -= s;
        if (!o.got && Math.hypot(o.x - 86, o.y - y) < 20) {
          o.got = 1;
          bonus += 5;
        }
      }
      obs = obs.filter((o) => o.x > -50);
      orbs = orbs.filter((o) => o.x > -20 && !o.got);
      if (!props.reducedMotion) {
        for (const q of stars) {
          q.x -= s * q.z;
          if (q.x < 0) q.x += W;
        }
      }
      score = Math.floor(t * 2) + bonus;
    };

    const loop = (n: number) => {
      if (st !== "play") {
        raf = 0;
        draw();
        return;
      }
      let dt = Math.min(0.05, (n - last) / 1000);
      last = n;
      while (dt > 0 && st === "play") {
        step(Math.min(dt, 1 / 120));
        dt -= 1 / 120;
      }
      draw();
      raf = st === "play" ? requestAnimationFrame(loop) : 0;
    };

    const press = () => {
      if (st === "over") {
        if (performance.now() - last < 350) return;
        reset();
      }
      if (st !== "play") {
        st = "play";
        setGameState("play");
        v = -90;
        last = performance.now();
        raf = requestAnimationFrame(loop);
        setStatusText("Collect the lights, avoid the pillars");
      }
      up = true;
    };

    const pause = () => {
      if (st === "play") {
        stopLoop();
        st = "paused";
        setGameState("paused");
        up = false;
        setStatusText("Paused. Press Space or click to continue");
        draw();
      }
    };

    const onPointerDown = (e: PointerEvent) => {
      c.focus({ preventScroll: true });
      c.setPointerCapture(e.pointerId);
      press();
    };
    const onPointerUp = () => {
      up = false;
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.code === "Escape") {
        e.preventDefault();
        pause();
        c.blur();
        return;
      }
      if (e.code === "Space" || e.code === "ArrowUp") {
        e.preventDefault();
        if (!e.repeat) press();
      }
    };
    const onKeyUp = (e: KeyboardEvent) => {
      if (e.code === "Space" || e.code === "ArrowUp") up = false;
    };
    const onVis = () => {
      if (document.hidden) pause();
    };

    c.addEventListener("pointerdown", onPointerDown);
    c.addEventListener("pointerup", onPointerUp);
    c.addEventListener("pointercancel", onPointerUp);
    c.addEventListener("keydown", onKeyDown);
    c.addEventListener("keyup", onKeyUp);
    c.addEventListener("blur", pause);
    document.addEventListener("visibilitychange", onVis);

    const ro = new ResizeObserver(() => {
      const w = c.clientWidth;
      if (!w) return;
      const k = window.devicePixelRatio || 1;
      W = w;
      c.width = w * k;
      c.height = H * k;
      ctx.setTransform(k, 0, 0, k, 0, 0);
      stars = Array.from({ length: 34 }, () => ({
        x: Math.random() * W,
        y: Math.random() * H,
        z: 0.15 + Math.random() * 0.4
      }));
      if (st === "idle") reset();
      else draw();
    });
    ro.observe(c);

    createEffect(() => {
      if (!props.active) pause();
    });

    onCleanup(() => {
      stopLoop();
      ro.disconnect();
      c.removeEventListener("pointerdown", onPointerDown);
      c.removeEventListener("pointerup", onPointerUp);
      c.removeEventListener("pointercancel", onPointerUp);
      c.removeEventListener("keydown", onKeyDown);
      c.removeEventListener("keyup", onKeyUp);
      c.removeEventListener("blur", pause);
      document.removeEventListener("visibilitychange", onVis);
    });
  });

  const handleAction = (action: "retry" | "back" | "search" | "network" | "cookies") => {
    if (action === "retry") {
      setBackBannerText(null);
      resetRetryAttempts(props.error.tabId);
      props.onRetry(true);
    } else if (action === "back") {
      props.onGoBack();
    } else if (action === "search") {
      props.onSearch(siteHost(props.error.url));
    } else if (action === "network") {
      props.onNetworkSettings();
    } else if (action === "cookies") {
      props.onClearSiteCookies();
    }
  };

  return (
    <div class="par-error-page" data-cert={props.error.isCertError ? "true" : undefined}>
      <div class="par-error-card glass rim">
        <Show when={backBannerText()}>
          {(banner) => (
            <div class="par-error-back-banner rim">
              <span>{banner()}</span>
              <button
                type="button"
                class="btn-primary press"
                style={{ height: "28px", padding: "0 12px", "font-size": "12px" }}
                onClick={() => handleAction("retry")}
              >
                Open
              </button>
            </div>
          )}
        </Show>

        <div class="par-error-head">
          <div class="par-error-icon" data-danger={props.error.isCertError ? "true" : undefined}>
            <Show
              when={props.error.isCertError}
              fallback={
                <Show when={props.error.status === "DISCONNECTED"} fallback={<AlertTriangle size={22} />}>
                  <WifiOff size={22} />
                </Show>
              }
            >
              <ShieldAlert size={22} />
            </Show>
          </div>
          <div>
            <h1 class="par-error-title">{copy().title}</h1>
            <p class="par-error-body">{copy().body}</p>
          </div>
        </div>

        <div class="par-error-actions">
          <button
            type="button"
            class="btn-primary press"
            onClick={() => handleAction(copy().primaryAction)}
          >
            <Show when={copy().primaryAction === "back"} fallback={<RefreshCw size={14} />}>
              <ArrowLeft size={14} />
            </Show>
            <span>{copy().primaryLabel}</span>
          </button>
          <Show when={copy().secondary}>
            {(sec) => (
              <button
                type="button"
                class="btn-quiet hov press"
                onClick={() => handleAction(sec().action)}
              >
                <Show when={sec().action === "search"}>
                  <Search size={14} />
                </Show>
                <span>{sec().label}</span>
              </button>
            )}
          </Show>
        </div>

        <Show when={showGame()}>
          <div class="par-error-game">
            <canvas
              ref={canvasEl}
              class="par-feather-canvas"
              tabIndex={0}
              role="img"
              aria-label="Feather flight game. Hold Space to rise, let go to glide."
            />
            <div class="par-error-game-hint">
              <span role="status">{statusText()}</span>
              <span>Best {bestScore()}</span>
            </div>
          </div>
        </Show>

        <details class="par-error-details">
          <summary>Technical details</summary>
          <pre class="par-error-code">{techSummary()}</pre>
          <div class="par-error-detail-acts">
            <button
              type="button"
              class="btn-quiet hov press"
              style={{ height: "28px", padding: "0 10px", "font-size": "12px" }}
              onClick={() => props.onCopyDetails(techSummary())}
            >
              <Copy size={12} />
              <span>Copy</span>
            </button>
            <button
              type="button"
              class="btn-quiet hov press"
              style={{ height: "28px", padding: "0 10px", "font-size": "12px" }}
              onClick={() =>
                props.onAskAi(
                  `I got a browser error opening ${props.error.url}: ${props.error.errCode || props.error.status}. What could cause this and how can I fix it?`
                )
              }
            >
              <Sparkles size={12} />
              <span>Ask Par AI</span>
            </button>
          </div>
        </details>
      </div>
    </div>
  );
}
