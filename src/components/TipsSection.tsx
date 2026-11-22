import { useMemo, useState } from "react";
import { Check, Copy, Lightbulb, Search } from "lucide-react";
import type { ToolTip } from "../types";

interface TipsSectionProps {
  toolName: string;
  tips: ToolTip[];
  onNotify: (msg: string, type?: "success" | "error") => void;
}

export function TipsSection({ toolName, tips, onNotify }: TipsSectionProps) {
  const [selectedCategory, setSelectedCategory] = useState<string>("All");
  const [search, setSearch] = useState("");
  const [copiedId, setCopiedId] = useState<string | null>(null);

  const categories = useMemo(() => {
    const uniq = Array.from(new Set(tips.map((t) => t.category)));
    return ["All", ...uniq];
  }, [tips]);

  const filtered = useMemo(() => {
    const q = search.trim().toLowerCase();
    return tips.filter((tip) => {
      if (selectedCategory !== "All" && tip.category !== selectedCategory) {
        return false;
      }
      if (!q) return true;
      return (
        tip.title.toLowerCase().includes(q) ||
        tip.summary.toLowerCase().includes(q) ||
        tip.category.toLowerCase().includes(q) ||
        (tip.command?.toLowerCase().includes(q) ?? false) ||
        (tip.note?.toLowerCase().includes(q) ?? false)
      );
    });
  }, [tips, selectedCategory, search]);

  const handleCopy = (tip: ToolTip) => {
    if (!tip.command) return;
    void navigator.clipboard.writeText(tip.command);
    setCopiedId(tip.id);
    onNotify(`Copied command: ${tip.title}`, "success");
    setTimeout(() => {
      setCopiedId((prev) => (prev === tip.id ? null : prev));
    }, 1800);
  };

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 14 }}>
      <div
        className="card"
        style={{
          display: "flex",
          alignItems: "center",
          justifyContent: "space-between",
          gap: 12,
          flexWrap: "wrap",
          padding: "12px 16px",
        }}
      >
        <div className="filter-pills">
          {categories.map((cat) => (
            <button
              key={cat}
              className={`btn btn-sm ${selectedCategory === cat ? "btn-primary" : ""}`}
              onClick={() => setSelectedCategory(cat)}
            >
              {cat}
            </button>
          ))}
        </div>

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
            placeholder={`Search ${toolName} tips...`}
            value={search}
            onChange={(e) => setSearch(e.target.value)}
          />
        </div>
      </div>

      {filtered.length === 0 ? (
        <div className="card empty-state">
          No matching tips for &ldquo;{search}&rdquo;.
        </div>
      ) : (
        <div className="tips-grid">
          {filtered.map((tip) => (
            <div key={tip.id} className="tip-card">
              <div className="tip-card-header">
                <div style={{ display: "flex", alignItems: "center", gap: 7 }}>
                  <Lightbulb size={15} color="#fbbf24" style={{ flexShrink: 0 }} />
                  <span className="tip-title">{tip.title}</span>
                </div>
                <span className="pill">{tip.category}</span>
              </div>

              <p className="tip-summary">{tip.summary}</p>

              {tip.command && (
                <div className="tip-cmd-wrap">
                  <pre className="code-block">{tip.command}</pre>
                  <button
                    className="btn btn-sm tip-copy-btn"
                    onClick={() => handleCopy(tip)}
                    title="Copy command"
                  >
                    {copiedId === tip.id ? (
                      <Check size={12} color="#4ade80" />
                    ) : (
                      <Copy size={12} />
                    )}
                  </button>
                </div>
              )}

              {tip.note && <div className="tip-note">{tip.note}</div>}
            </div>
          ))}
        </div>
      )}
    </div>
  );
}
