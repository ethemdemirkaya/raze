/* Step illustrations for the removal wizard. Drawn with design tokens so they follow
   light/dark mode; motion is a gentle loop that honours prefers-reduced-motion. */

const ink = "var(--text)";
const paper = "var(--surface)";
const line = "var(--line-strong)";
const red = "var(--signal)";
const ok = "var(--ok)";

function AppTile({ x, y, src, s = 64 }: { x: number; y: number; src?: string; s?: number }) {
  return (
    <g>
      <rect x={x} y={y} width={s} height={s} rx={s * 0.22} fill={paper} stroke={line} strokeWidth="2" />
      {src ? (
        <image href={src} x={x + s * 0.2} y={y + s * 0.2} width={s * 0.6} height={s * 0.6} />
      ) : (
        <path d={`M${x + s * 0.25} ${y + s * 0.25}h${s * 0.42}l-${s * 0.42} ${s * 0.42}z`} fill={ink} />
      )}
    </g>
  );
}

/** Step 1: the app, an arrow, and where it is going. */
export function ArtPrepare({ icon }: { icon?: string }) {
  return (
    <svg viewBox="0 0 320 120" className="art" aria-hidden="true">
      <AppTile x={40} y={28} src={icon} />
      <g className="art-arrow">
        <path d="M128 60h56" stroke={line} strokeWidth="3" strokeLinecap="round" strokeDasharray="2 9" />
        <path d="M180 50l12 10-12 10" fill="none" stroke={ink} strokeWidth="3" strokeLinecap="round" strokeLinejoin="round" />
      </g>
      {/* bin */}
      <g transform="translate(214 26)">
        <rect x="6" y="14" width="52" height="58" rx="8" fill={paper} stroke={line} strokeWidth="2" />
        <rect x="0" y="6" width="64" height="10" rx="4" fill={red} />
        <rect x="24" y="0" width="16" height="8" rx="3" fill={red} />
        <path d="M22 30v30M32 30v30M42 30v30" stroke={line} strokeWidth="3" strokeLinecap="round" />
      </g>
    </svg>
  );
}

/** Step 2: the app breaking apart while the vendor uninstaller runs. */
export function ArtUninstalling({ icon }: { icon?: string }) {
  return (
    <svg viewBox="0 0 320 120" className="art" aria-hidden="true">
      <g className="art-fade"><AppTile x={92} y={28} src={icon} /></g>
      {[0, 1, 2, 3, 4, 5].map((i) => (
        <rect key={i} className="art-bit" style={{ animationDelay: `${i * 0.18}s` }}
          x={172 + (i % 3) * 16} y={36 + Math.floor(i / 3) * 22} width="10" height="10" rx="2" fill={i % 2 ? red : ink} />
      ))}
    </svg>
  );
}

/** Step 2b: searching folders and the registry. */
export function ArtScanning() {
  return (
    <svg viewBox="0 0 320 120" className="art" aria-hidden="true">
      {/* folder */}
      <path d="M70 40h26l8 8h36a6 6 0 0 1 6 6v38a6 6 0 0 1-6 6H70a6 6 0 0 1-6-6V46a6 6 0 0 1 6-6z" fill={paper} stroke={line} strokeWidth="2" />
      {/* registry cube */}
      <g transform="translate(176 38)" stroke={line} strokeWidth="2" fill={paper}>
        <rect x="0" y="0" width="26" height="26" rx="4" />
        <rect x="30" y="0" width="26" height="26" rx="4" />
        <rect x="0" y="30" width="26" height="26" rx="4" />
        <rect x="30" y="30" width="26" height="26" rx="4" fill={red} stroke={red} />
      </g>
      {/* magnifier sweeping */}
      <g className="art-sweep">
        <circle cx="120" cy="56" r="20" fill="none" stroke={ink} strokeWidth="4" />
        <path d="M134 71l16 16" stroke={ink} strokeWidth="6" strokeLinecap="round" />
      </g>
    </svg>
  );
}

/** Step 3: a checklist. */
export function ArtReview() {
  return (
    <svg viewBox="0 0 320 120" className="art" aria-hidden="true">
      <rect x="104" y="14" width="112" height="92" rx="10" fill={paper} stroke={line} strokeWidth="2" />
      {[0, 1, 2].map((i) => (
        <g key={i} transform={`translate(120 ${30 + i * 24})`}>
          <rect width="14" height="14" rx="3" fill={i < 2 ? ink : "none"} stroke={i < 2 ? ink : line} strokeWidth="2" />
          {i < 2 && <path d="M3 7l3 3 6-6" fill="none" stroke={paper} strokeWidth="2.4" strokeLinecap="round" strokeLinejoin="round" />}
          <rect x="24" y="4" width={i === 1 ? 44 : 64} height="6" rx="3" fill={line} />
        </g>
      ))}
    </svg>
  );
}

/** Step 4: done. */
export function ArtDone({ failed }: { failed?: boolean }) {
  return (
    <svg viewBox="0 0 320 120" className="art" aria-hidden="true">
      <circle cx="160" cy="60" r="40" fill={failed ? "var(--warn-soft)" : "var(--ok-soft)"} />
      <path className="art-check" d="M140 61l14 14 27-29" fill="none" stroke={failed ? "var(--warn)" : ok} strokeWidth="7" strokeLinecap="round" strokeLinejoin="round" />
    </svg>
  );
}

/** Depth choices: how far the search reaches, as concentric rings. */
export function ArtDepth({ level }: { level: 0 | 1 | 2 }) {
  return (
    <svg viewBox="0 0 64 64" width="44" height="44" aria-hidden="true">
      {[28, 19, 10].map((r, i) => (
        <circle key={r} cx="32" cy="32" r={r} fill={2 - i <= level ? (i === 2 ? red : "var(--surface-2)") : "none"}
          stroke={2 - i <= level ? ink : line} strokeWidth="2" strokeDasharray={2 - i <= level ? undefined : "3 4"} />
      ))}
    </svg>
  );
}
