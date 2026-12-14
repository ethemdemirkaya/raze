import { api, bytes } from "../api";
import { Empty, Spinner, useAsync } from "../components";

export function ReclaimedView() {
  const stats = useAsync(api.spaceStats);
  const s = stats.data;
  const monthMax = Math.max(1, ...(s?.by_month ?? []).map(([, b]) => b));
  const appMax = Math.max(1, ...(s?.by_app ?? []).map(([, b]) => b));

  return (
    <>
      <div className="head">
        <h1>Space reclaimed</h1>
        <span className="sub">Counted from real removals only. Dry runs and undone operations don't count.</span>
      </div>
      <div className="content">
        {stats.loading ? <Spinner /> : !s || s.operations === 0 ? (
          <Empty title="Nothing reclaimed yet">Uninstall something or run the cleaner; the totals land here.</Empty>
        ) : (
          <div className="stack">
            <div className="metrics">
              <div className="card metric"><b>{bytes(s.lifetime_bytes)}</b><span>reclaimed in total</span></div>
              <div className="card metric"><b>{s.operations.toLocaleString()}</b><span>operations</span></div>
              <div className="card metric"><b>{s.items_removed.toLocaleString()}</b><span>items removed</span></div>
            </div>
            <div className="card">
              <b>By month</b>
              <svg viewBox={`0 0 ${Math.max(s.by_month.length, 1) * 56} 170`} width="100%" height="190" role="img" aria-label="Bytes reclaimed per month" style={{ marginTop: 12 }}>
                {s.by_month.map(([month, b], i) => {
                  const h = Math.max(2, (b / monthMax) * 130);
                  return (
                    <g key={month} transform={`translate(${i * 56 + 8},0)`}>
                      <title>{`${month}: ${bytes(b)}`}</title>
                      <rect x="0" y={140 - h} width="40" height={h} rx="3" fill="var(--text)" />
                      <text x="20" y="158" textAnchor="middle" fontSize="11" fill="var(--muted)">{month.slice(2)}</text>
                      <text x="20" y={134 - h} textAnchor="middle" fontSize="10" fill="var(--muted)">{bytes(b)}</text>
                    </g>
                  );
                })}
              </svg>
            </div>
            <div className="card">
              <b>By app</b>
              <div style={{ marginTop: 10 }}>
                {s.by_app.slice(0, 15).map(([name, b]) => (
                  <div key={name} className="hbar">
                    <span className="trunc">{name}</span>
                    <span className="track"><i style={{ width: `${(b / appMax) * 100}%` }} /></span>
                    <span className="num r muted" style={{ textAlign: "right" }}>{bytes(b)}</span>
                  </div>
                ))}
              </div>
            </div>
          </div>
        )}
      </div>
    </>
  );
}
