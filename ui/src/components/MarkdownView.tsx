import { For, Index, Match, Show, Switch, createMemo, createSignal } from "solid-js";
import { Check, Copy } from "lucide-solid";
import { parseMarkdown, type InlineToken, type MdBlock } from "../lib/markdown";

interface MarkdownViewProps {
  text: string;
  streaming?: boolean;
  onOpenLink: (url: string) => void;
}

function InlineTokens(props: { tokens: InlineToken[]; onOpenLink: (url: string) => void }) {
  return (
    <For each={props.tokens}>
      {(tok) => (
        <Switch>
          <Match when={tok.type === "text" && tok}>{(t) => <>{t().text}</>}</Match>
          <Match when={tok.type === "strong" && tok}>
            {(t) => (
              <strong class="md-strong">
                <InlineTokens tokens={t().children} onOpenLink={props.onOpenLink} />
              </strong>
            )}
          </Match>
          <Match when={tok.type === "em" && tok}>
            {(t) => (
              <em class="md-em">
                <InlineTokens tokens={t().children} onOpenLink={props.onOpenLink} />
              </em>
            )}
          </Match>
          <Match when={tok.type === "del" && tok}>
            {(t) => (
              <del class="md-del">
                <InlineTokens tokens={t().children} onOpenLink={props.onOpenLink} />
              </del>
            )}
          </Match>
          <Match when={tok.type === "code" && tok}>
            {(t) => (
              <code class="md-inline-code" dir="ltr">
                {t().text}
              </code>
            )}
          </Match>
          <Match when={tok.type === "link" && tok}>
            {(t) => (
              <a
                class="md-link"
                href={t().href}
                title={t().href}
                onClick={(e) => {
                  e.preventDefault();
                  props.onOpenLink(t().href);
                }}
              >
                {t().label}
              </a>
            )}
          </Match>
        </Switch>
      )}
    </For>
  );
}

function CodeBlock(props: { lang: string; code: string }) {
  const [copied, setCopied] = createSignal(false);

  const copyCode = async () => {
    try {
      await navigator.clipboard.writeText(props.code);
      setCopied(true);
      setTimeout(() => setCopied(false), 1400);
    } catch {
      // keep copy icon on failure
    }
  };

  return (
    <div class="md-code-wrap" dir="ltr">
      <div class="md-code-bar">
        <span class="md-code-lang">{props.lang || "code"}</span>
        <button
          type="button"
          class="icon-btn sm hov press"
          onClick={() => void copyCode()}
          title="Copy code"
          aria-label={copied() ? "Copied code" : "Copy code"}
        >
          <span class="morph" data-on={copied() ? "" : undefined}>
            <Copy size={12} />
            <Check size={13} class="text-par-ok" stroke-width={2.4} />
          </span>
        </button>
      </div>
      <pre class="md-pre par-scroll">
        <code>{props.code}</code>
      </pre>
    </div>
  );
}

function BlockNode(props: { block: MdBlock; onOpenLink: (url: string) => void }) {
  return (
    <Switch>
      <Match when={props.block.type === "paragraph" && props.block}>
        {(b) => (
          <p class="md-p" dir="auto">
            <InlineTokens tokens={b().inline} onOpenLink={props.onOpenLink} />
          </p>
        )}
      </Match>
      <Match when={props.block.type === "heading" && props.block}>
        {(b) => (
          <div class="md-h" role="heading" aria-level={Math.min(6, b().level)} dir="auto">
            <InlineTokens tokens={b().inline} onOpenLink={props.onOpenLink} />
          </div>
        )}
      </Match>
      <Match when={props.block.type === "code" && props.block}>
        {(b) => <CodeBlock lang={b().lang} code={b().code} />}
      </Match>
      <Match when={props.block.type === "blockquote" && props.block}>
        {(b) => (
          <blockquote class="md-quote" dir="auto">
            <Index each={b().blocks}>
              {(child) => <BlockNode block={child()} onOpenLink={props.onOpenLink} />}
            </Index>
          </blockquote>
        )}
      </Match>
      <Match when={props.block.type === "list" && props.block}>
        {(b) => (
          <Show
            when={b().ordered}
            fallback={
              <ul class="md-list md-ul" dir="auto">
                <For each={b().items}>
                  {(item) => (
                    <li class="md-li" data-task={item.checked !== undefined ? "" : undefined}>
                      <Show when={item.checked !== undefined}>
                        <span class="md-check" data-checked={item.checked ? "" : undefined} aria-hidden="true">
                          {item.checked ? "✓" : ""}
                        </span>
                      </Show>
                      <span class="md-li-body">
                        <InlineTokens tokens={item.inline} onOpenLink={props.onOpenLink} />
                        <Show when={item.children.length > 0}>
                          <div class="md-nested">
                            <Index each={item.children}>
                              {(child) => <BlockNode block={child()} onOpenLink={props.onOpenLink} />}
                            </Index>
                          </div>
                        </Show>
                      </span>
                    </li>
                  )}
                </For>
              </ul>
            }
          >
            <ol class="md-list md-ol" start={b().start} dir="auto">
              <For each={b().items}>
                {(item) => (
                  <li class="md-li">
                    <span class="md-li-body">
                      <InlineTokens tokens={item.inline} onOpenLink={props.onOpenLink} />
                      <Show when={item.children.length > 0}>
                        <div class="md-nested">
                          <Index each={item.children}>
                            {(child) => <BlockNode block={child()} onOpenLink={props.onOpenLink} />}
                          </Index>
                        </div>
                      </Show>
                    </span>
                  </li>
                )}
              </For>
            </ol>
          </Show>
        )}
      </Match>
      <Match when={props.block.type === "table" && props.block}>
        {(b) => (
          <div class="md-table-wrap par-scroll" dir="auto">
            <table class="md-table">
              <thead>
                <tr>
                  <For each={b().headers}>
                    {(cell) => (
                      <th>
                        <InlineTokens tokens={cell} onOpenLink={props.onOpenLink} />
                      </th>
                    )}
                  </For>
                </tr>
              </thead>
              <tbody>
                <For each={b().rows}>
                  {(row) => (
                    <tr>
                      <For each={row}>
                        {(cell) => (
                          <td>
                            <InlineTokens tokens={cell} onOpenLink={props.onOpenLink} />
                          </td>
                        )}
                      </For>
                    </tr>
                  )}
                </For>
              </tbody>
            </table>
          </div>
        )}
      </Match>
      <Match when={props.block.type === "hr"}>
        <hr class="md-hr" />
      </Match>
    </Switch>
  );
}

/**
 * Renders assistant Markdown as safe Solid elements (no innerHTML).
 * Uses <Index> so completed blocks keep their DOM nodes and text selection while streaming.
 */
export function MarkdownView(props: MarkdownViewProps) {
  const blocks = createMemo(() => parseMarkdown(props.text, Boolean(props.streaming)));

  return (
    <div class="md-root">
      <Index each={blocks()}>
        {(block) => <BlockNode block={block()} onOpenLink={props.onOpenLink} />}
      </Index>
    </div>
  );
}
