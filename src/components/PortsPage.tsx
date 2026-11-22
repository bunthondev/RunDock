import { useCallback, useEffect, useMemo, useState } from "react";
import { OctagonX, RefreshCw, Search, Square } from "lucide-react";
import { api } from "../api";
import type { ListeningPort } from "../types";

interface PortsPageProps {
  onNotify: (msg: string, type?: "success" | "error") => void;
}

export function PortsPage({ onNotify }: PortsPageProps) {
  const [ports, setPorts] = useState<ListeningPort[]>([]);
  const [loading, setLoading] = useState(true);
  const [search, setSearch] = useState("");
  const [devOnly, setDevOnly] = useState(false);
  const [busyPid, setBusyPid] = useState<number | null>(null);

  const loadPorts = useCallback(async () => {
    setLoading(true);
    try {
      const list = await api.listListeningPorts();
      setPorts(list);
    } catch (err) {
      onNotify(`Failed to inspect listening ports: ${String(err)}`, "error");
    } finally {
      setLoading(false);
    }
  }, [onNotify]);

  useEffect(() => {
    void loadPorts();
  }, [loadPorts]);

  const filtered = useMemo(() => {
    const q = search.trim().toLowerCase();
    return ports.filter((p) => {
      if (devOnly && !p.known_service) return false;
      if (!q) return true;
      return (
        String(p.port).includes(q) ||
        String(p.pid).includes(q) ||
        p.process.toLowerCase().includes(q) ||
        p.command.toLowerCase().includes(q) ||
        (p.known_service?.toLowerCase().includes(q) ?? false)
      );
    });
  }, [ports, search, devOnly]);

  const handleStop = async (item: ListeningPort, force: boolean) => {
    setBusyPid(item.pid);
    try {
      await api.killPortProcess(item.pid, force);
      onNotify(
        `Sent ${force ? "SIGKILL" : "SIGTERM"} to ${item.process} (PID ${item.pid}, :${item.port})`,
        "success"
      );
      setTimeout(() => void loadPorts(), 350);
    } catch (err) {
      onNotify(`Could not stop PID ${item.pid}: ${String(err)}`, "error");
    } finally {
      setBusyPid(null);
    }
  };

  return (
    <>
      <div className="page-header">
        <div>
          <h1 className="page-title">Ports & Processes</h1>
          <p className="page-subtitle">
            Live TCP listening ports on your Mac — spot port conflicts (3000,
            5432, 8000, 8080) and stop stuck dev servers in one click.
          </p>
        </div>
        <button className="btn" onClick={() => void loadPorts()} disabled={loading}>
          <RefreshCw size={14} className={loading ? "spin" : ""} />
          Refresh
        </button>
      </div>

      <div className="card">
        <div className="section-header" style={{ flexWrap: "wrap" }}>
          <h2 className="section-title">
            Listening TCP Ports ({filtered.length})
          </h2>
          <div className="search-bar">
            <button
              className={`btn btn-sm ${devOnly ? "btn-primary" : ""}`}
              onClick={() => setDevOnly((v) => !v)}
            >
              Dev Services Only
            </button>
            <div style={{ position: "relative" }}>
              <Search
                size={13}
                style={{
                  position: "absolute",
                  left: 10,
                  top: "50%",
                  transform: "translateY(-50%)",
                  color: "var(--text-muted)",
                }}
              />
              <input
                className="input"
                style={{ paddingLeft: 30, width: 220 }}
                placeholder="Filter port, PID, or process..."
                value={search}
                onChange={(e) => setSearch(e.target.value)}
              />
            </div>
          </div>
        </div>

        {filtered.length === 0 ? (
          <div className="empty-state">
            {loading
              ? "Scanning active TCP ports..."
              : "No matching listening ports found."}
          </div>
        ) : (
          <div className="remote-scroll" style={{ maxHeight: 540 }}>
            <div
              className="ports-row"
              style={{
                fontSize: 11.5,
                fontWeight: 600,
                color: "var(--text-muted)",
                textTransform: "uppercase",
                letterSpacing: "0.04em",
              }}
            >
              <span>Port</span>
              <span>PID</span>
              <span>Service</span>
              <span>Process & Command</span>
              <span style={{ textAlign: "right" }}>Actions</span>
            </div>
            {filtered.map((item) => (
              <div key={`${item.port}-${item.pid}`} className="ports-row">
                <span className="mono" style={{ fontWeight: 650, color: "#93c5fd" }}>
                  :{item.port}
                </span>
                <span className="mono" style={{ color: "var(--text-secondary)" }}>
                  {item.pid}
                </span>
                <div>
                  {item.known_service ? (
                    <span className="pill pill-active">{item.known_service}</span>
                  ) : (
                    <span className="pill">{item.process}</span>
                  )}
                </div>
                <div style={{ minWidth: 0 }}>
                  <div
                    className="mono"
                    style={{
                      fontSize: 12,
                      color: "var(--text-primary)",
                      overflow: "hidden",
                      textOverflow: "ellipsis",
                      whiteSpace: "nowrap",
                    }}
                    title={item.command}
                  >
                    {item.command}
                  </div>
                  <div style={{ fontSize: 11, color: "var(--text-muted)" }}>
                    {item.address} · user: {item.user || "—"}
                  </div>
                </div>
                <div
                  className="version-actions"
                  style={{ justifyContent: "flex-end" }}
                >
                  <button
                    className="btn btn-sm"
                    disabled={busyPid === item.pid}
                    onClick={() => handleStop(item, false)}
                    title="Graceful stop (SIGTERM)"
                  >
                    <Square size={11} />
                    Stop
                  </button>
                  <button
                    className="btn btn-danger btn-sm"
                    disabled={busyPid === item.pid}
                    onClick={() => handleStop(item, true)}
                    title="Force kill (SIGKILL)"
                  >
                    <OctagonX size={11} />
                    Kill
                  </button>
                </div>
              </div>
            ))}
          </div>
        )}
      </div>
    </>
  );
}
