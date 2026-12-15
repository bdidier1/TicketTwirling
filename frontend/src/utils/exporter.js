// Exports des ventes : Excel (.xlsx), CSV (pour Excel français) et PDF (via
// l'impression « Enregistrer au format PDF »). Tout est fabriqué ici, sans
// bibliothèque : le fichier Excel est un petit zip écrit à la main.

import { paymentLabel, PAYMENTS } from "./payment";

/* ── Téléchargement ─────────────────────────────────────────────────────── */

export function downloadBlob(blob, filename) {
  const url = URL.createObjectURL(blob);
  const a = document.createElement("a");
  a.href = url;
  a.download = filename;
  document.body.appendChild(a);
  a.click();
  a.remove();
  setTimeout(() => URL.revokeObjectURL(url), 10000);
}

/* ── Mise en forme des données ──────────────────────────────────────────── */

const num = (v) => Math.round(Number(v || 0) * 100) / 100;
const fmtDate = (v) =>
  v ? new Date(v).toLocaleString("fr-FR", { timeZone: "Europe/Paris", dateStyle: "short", timeStyle: "short" }) : "";
const euro = (v) => num(v).toLocaleString("fr-FR", { style: "currency", currency: "EUR" });

function itemsText(sale) {
  return (sale.items || []).map((i) => `${i.quantity} × ${i.product_name}${Number(i.line_total) === 0 ? " (offert)" : ""}`).join(", ");
}

/** Tableaux prêts à écrire (en-têtes + lignes) à partir des ventes reçues. */
export function buildTables(data, periodLabel) {
  const sales = data.sales || [];
  const kept = sales.filter((s) => !s.deleted);
  const revenue = kept.reduce((t, s) => t + num(s.total_amount), 0);
  const units = kept.reduce((t, s) => t + (s.items || []).reduce((u, i) => u + i.quantity, 0), 0);

  const byPayment = new Map();
  for (const s of kept) {
    const key = s.payment_method || "inconnu";
    const p = byPayment.get(key) || { orders: 0, revenue: 0 };
    p.orders += 1;
    p.revenue += num(s.total_amount);
    byPayment.set(key, p);
  }

  const products = new Map();
  for (const s of kept) {
    for (const i of s.items || []) {
      const p = products.get(i.product_name) || { quantity: 0, offered: 0, revenue: 0 };
      p.quantity += i.quantity;
      if (Number(i.line_total) === 0) p.offered += i.quantity;
      p.revenue += num(i.line_total);
      products.set(i.product_name, p);
    }
  }

  const summary = {
    headers: ["Information", "Valeur"],
    rows: [
      ["Événement", data.event_name || "Tous"],
      ["Période", periodLabel || "Toutes les ventes"],
      ["Export fait le", fmtDate(data.generated_at)],
      ["Chiffre d'affaires", { money: revenue }],
      ["Commandes", kept.length],
      ["Ticket moyen", { money: kept.length ? revenue / kept.length : 0 }],
      ["Articles vendus", units],
      ["Commandes supprimées (non comptées)", sales.length - kept.length],
      ...[...PAYMENTS.map((p) => p.id), "inconnu"]
        .filter((id) => byPayment.has(id))
        .map((id) => [`Encaissé en ${paymentLabel(id).toLowerCase()}`, { money: byPayment.get(id).revenue }]),
    ],
  };

  const orders = {
    headers: ["Ticket", "Date", "Vendeur", "Caisse", "Paiement", "Articles", "Total", "Statut", "Supprimée par", "Supprimée le", "Détail"],
    rows: sales.map((s) => [
      s.id,
      fmtDate(s.created_at),
      s.username || "",
      s.poste || "",
      paymentLabel(s.payment_method),
      (s.items || []).reduce((u, i) => u + i.quantity, 0),
      { money: num(s.total_amount) },
      s.deleted ? "Supprimée" : "Vendue",
      s.deleted_by || "",
      fmtDate(s.deleted_at),
      itemsText(s),
    ]),
  };

  const items = {
    headers: ["Ticket", "Date", "Produit", "Quantité", "Prix unitaire", "Total", "Offert", "Vendeur", "Caisse", "Paiement", "Statut"],
    rows: sales.flatMap((s) =>
      (s.items || []).map((i) => [
        s.id,
        fmtDate(s.created_at),
        i.product_name,
        i.quantity,
        { money: num(i.unit_price) },
        { money: num(i.line_total) },
        Number(i.line_total) === 0 ? "Oui" : "",
        s.username || "",
        s.poste || "",
        paymentLabel(s.payment_method),
        s.deleted ? "Supprimée" : "Vendue",
      ])
    ),
  };

  const productRows = [...products.entries()].sort((a, b) => b[1].revenue - a[1].revenue || b[1].quantity - a[1].quantity);
  const productsTable = {
    headers: ["Produit", "Quantité vendue", "Dont offerts", "Chiffre d'affaires", "Part du CA"],
    rows: productRows.map(([name, p]) => [
      name,
      p.quantity,
      p.offered,
      { money: p.revenue },
      revenue ? `${Math.round((p.revenue / revenue) * 1000) / 10} %` : "",
    ]),
  };

  return { summary, orders, items, products: productsTable, revenue, count: kept.length };
}

/* ── CSV (séparateur « ; », virgule décimale : s'ouvre bien dans Excel) ── */

function csvCell(v) {
  if (v && typeof v === "object" && "money" in v) v = num(v.money).toFixed(2).replace(".", ",");
  const s = String(v ?? "");
  return /[";\n\r]/.test(s) ? `"${s.replace(/"/g, '""')}"` : s;
}

export function toCsv(table) {
  const lines = [table.headers, ...table.rows].map((r) => r.map(csvCell).join(";"));
  return new Blob(["﻿" + lines.join("\r\n")], { type: "text/csv;charset=utf-8" });
}

/* ── Excel (.xlsx) ───────────────────────────────────────────────────────── */

const xmlEsc = (s) =>
  String(s).replace(/[<>&"]/g, (c) => ({ "<": "&lt;", ">": "&gt;", "&": "&amp;", '"': "&quot;" })[c]).replace(/[\u0000-\u0008\u000b\u000c\u000e-\u001f]/g, "");

function colName(i) {
  let s = "";
  for (i += 1; i > 0; i = Math.floor((i - 1) / 26)) s = String.fromCharCode(65 + ((i - 1) % 26)) + s;
  return s;
}

function sheetXml(table) {
  const all = [table.headers, ...table.rows];
  const widths = table.headers.map((_, c) =>
    Math.min(60, Math.max(8, ...all.map((r) => String(r[c] && typeof r[c] === "object" ? "000 000,00 €" : r[c] ?? "").length + 2)))
  );
  const rows = all
    .map((r, ri) => {
      const cells = r
        .map((v, ci) => {
          const ref = `${colName(ci)}${ri + 1}`;
          if (ri === 0) return `<c r="${ref}" t="inlineStr" s="1"><is><t>${xmlEsc(v)}</t></is></c>`;
          if (v && typeof v === "object" && "money" in v) return `<c r="${ref}" s="2"><v>${num(v.money)}</v></c>`;
          if (typeof v === "number" && Number.isFinite(v)) return `<c r="${ref}"><v>${v}</v></c>`;
          if (v === "" || v === null || v === undefined) return "";
          return `<c r="${ref}" t="inlineStr"><is><t xml:space="preserve">${xmlEsc(v)}</t></is></c>`;
        })
        .join("");
      return `<row r="${ri + 1}">${cells}</row>`;
    })
    .join("");
  const last = `${colName(table.headers.length - 1)}${all.length}`;
  return (
    `<?xml version="1.0" encoding="UTF-8" standalone="yes"?>` +
    `<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">` +
    `<sheetViews><sheetView workbookViewId="0"><pane ySplit="1" topLeftCell="A2" activePane="bottomLeft" state="frozen"/></sheetView></sheetViews>` +
    `<cols>${widths.map((w, i) => `<col min="${i + 1}" max="${i + 1}" width="${w}" customWidth="1"/>`).join("")}</cols>` +
    `<sheetData>${rows}</sheetData>` +
    (all.length > 1 ? `<autoFilter ref="A1:${last}"/>` : "") +
    `</worksheet>`
  );
}

const CRC_TABLE = (() => {
  const t = new Uint32Array(256);
  for (let n = 0; n < 256; n++) {
    let c = n;
    for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
    t[n] = c >>> 0;
  }
  return t;
})();

function crc32(bytes) {
  let c = 0xffffffff;
  for (let i = 0; i < bytes.length; i++) c = CRC_TABLE[(c ^ bytes[i]) & 0xff] ^ (c >>> 8);
  return (c ^ 0xffffffff) >>> 0;
}

/** Archive zip sans compression (suffisant pour un classeur Excel). */
function zip(files) {
  const enc = new TextEncoder();
  const parts = [];
  const central = [];
  let offset = 0;
  for (const f of files) {
    const name = enc.encode(f.name);
    const data = typeof f.data === "string" ? enc.encode(f.data) : f.data;
    const crc = crc32(data);
    const local = new DataView(new ArrayBuffer(30));
    local.setUint32(0, 0x04034b50, true);
    local.setUint16(4, 20, true);
    local.setUint16(6, 0x0800, true);
    local.setUint32(14, crc, true);
    local.setUint32(18, data.length, true);
    local.setUint32(22, data.length, true);
    local.setUint16(26, name.length, true);
    parts.push(new Uint8Array(local.buffer), name, data);
    const cd = new DataView(new ArrayBuffer(46));
    cd.setUint32(0, 0x02014b50, true);
    cd.setUint16(4, 20, true);
    cd.setUint16(6, 20, true);
    cd.setUint16(8, 0x0800, true);
    cd.setUint32(16, crc, true);
    cd.setUint32(20, data.length, true);
    cd.setUint32(24, data.length, true);
    cd.setUint16(28, name.length, true);
    cd.setUint32(42, offset, true);
    central.push(new Uint8Array(cd.buffer), name);
    offset += 30 + name.length + data.length;
  }
  const size = central.reduce((t, p) => t + p.length, 0);
  const end = new DataView(new ArrayBuffer(22));
  end.setUint32(0, 0x06054b50, true);
  end.setUint16(8, files.length, true);
  end.setUint16(10, files.length, true);
  end.setUint32(12, size, true);
  end.setUint32(16, offset, true);
  return new Blob([...parts, ...central, new Uint8Array(end.buffer)], {
    type: "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
  });
}

export function toXlsx(sheets) {
  const ns = "http://schemas.openxmlformats.org/";
  return zip([
    {
      name: "[Content_Types].xml",
      data:
        `<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Types xmlns="${ns}package/2006/content-types">` +
        `<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>` +
        `<Default Extension="xml" ContentType="application/xml"/>` +
        `<Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/>` +
        `<Override PartName="/xl/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml"/>` +
        sheets.map((_, i) => `<Override PartName="/xl/worksheets/sheet${i + 1}.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/>`).join("") +
        `</Types>`,
    },
    {
      name: "_rels/.rels",
      data:
        `<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="${ns}package/2006/relationships">` +
        `<Relationship Id="rId1" Type="${ns}officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/></Relationships>`,
    },
    {
      name: "xl/workbook.xml",
      data:
        `<?xml version="1.0" encoding="UTF-8" standalone="yes"?><workbook xmlns="${ns}spreadsheetml/2006/main" xmlns:r="${ns}officeDocument/2006/relationships"><sheets>` +
        sheets.map((s, i) => `<sheet name="${xmlEsc(s.name)}" sheetId="${i + 1}" r:id="rId${i + 1}"/>`).join("") +
        `</sheets></workbook>`,
    },
    {
      name: "xl/_rels/workbook.xml.rels",
      data:
        `<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="${ns}package/2006/relationships">` +
        sheets.map((_, i) => `<Relationship Id="rId${i + 1}" Type="${ns}officeDocument/2006/relationships/worksheet" Target="worksheets/sheet${i + 1}.xml"/>`).join("") +
        `<Relationship Id="rId${sheets.length + 1}" Type="${ns}officeDocument/2006/relationships/styles" Target="styles.xml"/></Relationships>`,
    },
    {
      name: "xl/styles.xml",
      data:
        `<?xml version="1.0" encoding="UTF-8" standalone="yes"?><styleSheet xmlns="${ns}spreadsheetml/2006/main">` +
        `<numFmts count="1"><numFmt numFmtId="164" formatCode="#,##0.00\\ &quot;€&quot;"/></numFmts>` +
        `<fonts count="2"><font><sz val="11"/><name val="Calibri"/></font><font><b/><sz val="11"/><color rgb="FFFFFFFF"/><name val="Calibri"/></font></fonts>` +
        `<fills count="3"><fill><patternFill patternType="none"/></fill><fill><patternFill patternType="gray125"/></fill>` +
        `<fill><patternFill patternType="solid"><fgColor rgb="FF2F9E44"/><bgColor indexed="64"/></patternFill></fill></fills>` +
        `<borders count="1"><border><left/><right/><top/><bottom/><diagonal/></border></borders>` +
        `<cellStyleXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0"/></cellStyleXfs>` +
        `<cellXfs count="3"><xf numFmtId="0" fontId="0" fillId="0" borderId="0" xfId="0"/>` +
        `<xf numFmtId="0" fontId="1" fillId="2" borderId="0" xfId="0" applyFont="1" applyFill="1"/>` +
        `<xf numFmtId="164" fontId="0" fillId="0" borderId="0" xfId="0" applyNumberFormat="1"/></cellXfs>` +
        `</styleSheet>`,
    },
    ...sheets.map((s, i) => ({ name: `xl/worksheets/sheet${i + 1}.xml`, data: sheetXml(s.table) })),
  ]);
}

/* ── PDF (rapport imprimable, « Enregistrer au format PDF ») ─────────────── */

function htmlTable(table, limitCols) {
  const cols = limitCols || table.headers.map((_, i) => i);
  const cell = (v) => (v && typeof v === "object" && "money" in v ? euro(v.money) : xmlEsc(v ?? ""));
  return (
    `<table><thead><tr>${cols.map((c) => `<th>${xmlEsc(table.headers[c])}</th>`).join("")}</tr></thead><tbody>` +
    table.rows.map((r) => `<tr class="${r.includes("Supprimée") ? "del" : ""}">${cols.map((c) => `<td>${cell(r[c])}</td>`).join("")}</tr>`).join("") +
    `</tbody></table>`
  );
}

export function printReport(tables, title) {
  const html =
    `<!doctype html><html lang="fr"><head><meta charset="utf-8"><title>${xmlEsc(title)}</title><style>` +
    `body{font-family:Segoe UI,Arial,sans-serif;color:#222;margin:24px;font-size:11px}h1{font-size:20px;margin:0 0 4px}` +
    `h2{font-size:14px;margin:22px 0 8px;color:#2f9e44}table{border-collapse:collapse;width:100%}` +
    `th{background:#2f9e44;color:#fff;text-align:left;padding:5px 6px}td{padding:4px 6px;border-bottom:1px solid #e5e5e5;vertical-align:top}` +
    `tr.del td{color:#999;text-decoration:line-through}.sum td:first-child{font-weight:600;width:45%}` +
    `@page{size:A4;margin:12mm}</style></head><body>` +
    `<h1>${xmlEsc(title)}</h1>` +
    `<h2>Résumé</h2><div class="sum">${htmlTable(tables.summary)}</div>` +
    `<h2>Ventes par produit</h2>${htmlTable(tables.products)}` +
    `<h2>Commandes</h2>${htmlTable(tables.orders, [0, 1, 2, 3, 4, 6, 7, 10])}` +
    `</body></html>`;
  const frame = document.createElement("iframe");
  frame.style.cssText = "position:fixed;right:0;bottom:0;width:0;height:0;border:0";
  frame.srcdoc = html;
  frame.onload = () => {
    frame.contentWindow.focus();
    frame.contentWindow.print();
    setTimeout(() => frame.remove(), 60000);
  };
  document.body.appendChild(frame);
}

/* ── Point d'entrée ──────────────────────────────────────────────────────── */

const slug = (s) =>
  String(s || "ventes")
    .normalize("NFD")
    .replace(/[̀-ͯ]/g, "")
    .replace(/[^a-zA-Z0-9]+/g, "-")
    .replace(/^-|-$/g, "")
    .toLowerCase() || "ventes";

/** Exporte les ventes reçues du serveur au format choisi (xlsx, csv, pdf). */
export function exportSales(data, format, periodLabel) {
  const tables = buildTables(data, periodLabel);
  const day = new Date().toISOString().slice(0, 10);
  const base = `ventes-${slug(data.event_name)}-${day}`;
  const title = `Ventes${data.event_name ? " · " + data.event_name : ""}${periodLabel ? " · " + periodLabel : ""}`;
  if (format === "csv") {
    downloadBlob(toCsv(tables.items), `${base}.csv`);
  } else if (format === "pdf") {
    printReport(tables, title);
  } else {
    downloadBlob(
      toXlsx([
        { name: "Résumé", table: tables.summary },
        { name: "Commandes", table: tables.orders },
        { name: "Articles", table: tables.items },
        { name: "Produits", table: tables.products },
      ]),
      `${base}.xlsx`
    );
  }
  return tables;
}
