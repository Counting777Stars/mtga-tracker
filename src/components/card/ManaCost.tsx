interface ManaCostProps {
  manaCost: string;
  size?: "xs" | "sm";
}

export function parseManaTokens(manaCost: string): string[] {
  const matches = manaCost.match(/\{([^}]+)\}/g);
  if (!matches) {
    return [];
  }
  return matches.map((token) =>
    token
      .slice(1, -1)
      .replace(/\//g, "")
      .toLowerCase()
  );
}

export function ManaCost({ manaCost, size = "xs" }: ManaCostProps) {
  const tokens = parseManaTokens(manaCost);
  if (tokens.length === 0) {
    return null;
  }

  const iconClass = size === "sm" ? "text-[13px]" : "text-[11px]";

  return (
    <span
      role="img"
      aria-label={manaCost}
      className="inline-flex shrink-0 items-center gap-0.5 tabular-nums leading-none"
    >
      {tokens.map((sym, idx) => (
        <i
          key={`${sym}-${idx}`}
          aria-hidden="true"
          className={`ms ms-cost ms-${sym} ${iconClass}`}
        />
      ))}
    </span>
  );
}
