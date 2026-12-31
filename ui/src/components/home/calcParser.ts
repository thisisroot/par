/**
 * Safe recursive-descent arithmetic expression parser (zero eval / Function, works under strict CSP).
 * Supports +, -, *, /, %, unary +/-, parentheses, and decimals.
 */
export function evaluateArithmetic(input: string): string {
  const src = input.trim();
  if (!src) return "";
  if (src.length > 256) return "";

  let pos = 0;

  const skipWs = () => {
    while (pos < src.length && /\s/.test(src[pos])) pos++;
  };

  const peek = () => {
    skipWs();
    return src[pos] ?? "";
  };

  const parseExpr = (): number => {
    let left = parseTerm();
    while (true) {
      const ch = peek();
      if (ch === "+") {
        pos++;
        left += parseTerm();
      } else if (ch === "-") {
        pos++;
        left -= parseTerm();
      } else {
        break;
      }
    }
    return left;
  };

  const parseTerm = (): number => {
    let left = parseUnary();
    while (true) {
      const ch = peek();
      if (ch === "*") {
        pos++;
        left *= parseUnary();
      } else if (ch === "/") {
        pos++;
        const right = parseUnary();
        if (right === 0) return NaN;
        left /= right;
      } else if (ch === "%") {
        pos++;
        const right = parseUnary();
        if (right === 0) return NaN;
        left %= right;
      } else {
        break;
      }
    }
    return left;
  };

  const parseUnary = (): number => {
    const ch = peek();
    if (ch === "+") {
      pos++;
      return parseUnary();
    }
    if (ch === "-") {
      pos++;
      return -parseUnary();
    }
    return parsePrimary();
  };

  const parsePrimary = (): number => {
    const ch = peek();
    if (ch === "(") {
      pos++;
      const val = parseExpr();
      if (peek() !== ")") return NaN;
      pos++;
      return val;
    }
    const start = pos;
    let hasDot = false;
    while (pos < src.length) {
      const c = src[pos];
      if (c >= "0" && c <= "9") {
        pos++;
      } else if (c === "." && !hasDot) {
        hasDot = true;
        pos++;
      } else {
        break;
      }
    }
    if (pos === start) return NaN;
    const numStr = src.slice(start, pos);
    if (numStr === ".") return NaN;
    return Number(numStr);
  };

  const value = parseExpr();
  skipWs();
  if (pos !== src.length || !Number.isFinite(value)) return "";
  const rounded = Math.round(value * 1e8) / 1e8;
  return String(rounded);
}
