const REPO = "bunthondev/RunDock";

const SHOTS = {
  overview: {
    src: "./screenshots/overview.png",
    alt: "RunDock Overview Dashboard",
  },
  postgres: {
    src: "./screenshots/postgres.png",
    alt: "RunDock PostgreSQL Started & Stopped Services",
  },
  tips: {
    src: "./screenshots/tips.png",
    alt: "RunDock Python Tips & Tricks Cheatsheet",
  },
  ports: {
    src: "./screenshots/ports.png",
    alt: "RunDock Ports & Processes Monitor",
  },
};

function formatBytes(bytes) {
  if (!bytes) return "";
  const units = ["B", "KB", "MB", "GB"];
  let idx = 0;
  let val = bytes;
  while (val >= 1024 && idx < units.length - 1) {
    val /= 1024;
    idx += 1;
  }
  return `${val.toFixed(1)} ${units[idx]}`;
}

// Screenshot tab switcher
const tabs = document.querySelectorAll(".shot-tab");
const img = document.getElementById("showcase-img");
tabs.forEach((btn) => {
  btn.addEventListener("click", () => {
    const key = btn.dataset.shot;
    const shot = SHOTS[key];
    if (!shot || !img) return;
    tabs.forEach((t) => t.classList.remove("active"));
    btn.classList.add("active");
    img.src = shot.src;
    img.alt = shot.alt;
  });
});

// Copy CLI quickstart
const copyBtn = document.getElementById("btn-copy-cli");
const cliSnippet = document.getElementById("cli-snippet");
if (copyBtn && cliSnippet) {
  copyBtn.addEventListener("click", async () => {
    try {
      await navigator.clipboard.writeText(cliSnippet.textContent || "");
      copyBtn.textContent = "Copied!";
      setTimeout(() => {
        copyBtn.textContent = "Copy";
      }, 1800);
    } catch {
      copyBtn.textContent = "Failed";
    }
  });
}

// Hydrate latest GitHub Release dynamically
async function loadLatestRelease() {
  const pillText = document.getElementById("release-pill-text");
  const titleEl = document.getElementById("release-title");
  const dateEl = document.getElementById("release-date");
  const assetsEl = document.getElementById("release-assets");
  const notesEl = document.getElementById("release-notes");
  const dmgBtn = document.getElementById("btn-download-dmg");
  const cliBtn = document.getElementById("btn-download-cli");

  try {
    const res = await fetch(`https://api.github.com/repos/${REPO}/releases/latest`);
    if (!res.ok) throw new Error(`HTTP ${res.status}`);
    const rel = await res.json();

    const tag = rel.tag_name || "v0.1.0";
    const pubDate = rel.published_at ? rel.published_at.slice(0, 10) : "Latest";
    if (pillText) pillText.textContent = `Latest Release ${tag} · Released ${pubDate}`;
    if (titleEl) titleEl.textContent = rel.name || `RunDock ${tag}`;
    if (dateEl) dateEl.textContent = pubDate;

    const assets = Array.isArray(rel.assets) ? rel.assets : [];
    const dmgAsset = assets.find((a) => a.name.endsWith(".dmg"));
    const cliAsset = assets.find(
      (a) => a.name.startsWith("rundock-") && a.name.endsWith(".tar.gz")
    );

    if (dmgAsset && dmgBtn) {
      dmgBtn.href = dmgAsset.browser_download_url;
      dmgBtn.textContent = `Download ${tag} (.dmg)`;
    }
    if (cliAsset && cliBtn) {
      cliBtn.href = cliAsset.browser_download_url;
      cliBtn.textContent = `Download CLI (${formatBytes(cliAsset.size)})`;
    }

    if (assetsEl && assets.length > 0) {
      assetsEl.innerHTML = "";
      for (const asset of assets) {
        const a = document.createElement("a");
        a.className = "asset-row";
        a.href = asset.browser_download_url;
        a.innerHTML = `<span>${asset.name}</span><span class="asset-size">${formatBytes(asset.size)}</span>`;
        assetsEl.appendChild(a);
      }
    }

    if (notesEl && rel.body) {
      const cleanLines = rel.body
        .split("\n")
        .filter((l) => !l.startsWith("#"))
        .slice(0, 10)
        .join("\n")
        .trim();
      notesEl.textContent = cleanLines;
    }
  } catch {
    if (pillText) pillText.textContent = "Open Source · Built with Rust + Tauri v2";
  }
}

void loadLatestRelease();
