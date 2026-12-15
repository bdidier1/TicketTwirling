const SETTINGS_KEY = "pos_printer_settings";

/* ─── Persistance des paramètres (localStorage) ─────────────────────────── */

export function getPrinterSettings() {
  try {
    return JSON.parse(localStorage.getItem(SETTINGS_KEY) || "{}");
  } catch {
    return {};
  }
}

export function savePrinterSettings(s) {
  localStorage.setItem(SETTINGS_KEY, JSON.stringify(s));
}

/* ─── Chargement dynamique du SDK ePOS-Print ─────────────────────────────── */

let sdkLoadPromise = null;

function loadEposSdk(ip, port) {
  if (window.epson?.ePOSDevice) return Promise.resolve();

  if (!sdkLoadPromise) {
    sdkLoadPromise = new Promise((resolve, reject) => {
      const script = document.createElement("script");
      script.id = "epos-sdk";
      script.src = `http://${ip}:${port}/epson/epos-sdk.js`;
      script.onload = () => { resolve(); sdkLoadPromise = null; };
      script.onerror = () => {
        sdkLoadPromise = null;
        reject(new Error(`Impossible de charger le SDK depuis http://${ip}:${port}/epson/epos-sdk.js`));
      };
      document.head.appendChild(script);
    });
  }

  return sdkLoadPromise;
}

/* ─── Test de connexion ──────────────────────────────────────────────────── */

export async function testEposConnection(settings) {
  const { printerIp, printerPort = "8008" } = settings;
  if (!printerIp) throw new Error("Adresse IP non configurée");

  await loadEposSdk(printerIp, printerPort);

  return new Promise((resolve, reject) => {
    const device = new window.epson.ePOSDevice();
    const timeout = setTimeout(() => reject(new Error("Délai d'attente dépassé (10 s)")), 10000);

    device.connect(printerIp, printerPort, (status) => {
      clearTimeout(timeout);
      if (status === "OK" || status === "SSL_CONNECT_OK") {
        device.disconnect();
        resolve(true);
      } else {
        reject(new Error(`Statut : ${status}`));
      }
    });
  });
}

/* ─── Impression via ePOS-Print SDK ─────────────────────────────────────── */

function buildEposJob(printer, ticketData) {
  const lines = String(ticketData.raw_text || "").split("\n");
  const dateLine = lines.find((l) => l.startsWith("Date:"))?.replace("Date:", "").trim() || "";
  const ticketIdLine = lines.find((l) => l.startsWith("Ticket:"))?.replace("Ticket:", "").trim() || `#${ticketData.sale_id}`;
  const totalLine = lines.find((l) => l.startsWith("TOTAL:")) || "";

  const itemLines = lines.filter(
    (l) =>
      l.trim() &&
      !l.includes("---") &&
      !l.startsWith("Date:") &&
      !l.startsWith("Ticket:") &&
      !l.startsWith("TOTAL") &&
      !l.startsWith("Imprime") &&
      l.trim() !== "Merci et a bientot." &&
      l.trim() !== "Twirling Club Belfortain"
  );

  printer.addTextAlign(printer.ALIGN_CENTER);
  printer.addTextSize(1, 1);
  printer.addText("Twirling Club Belfortain\n");
  printer.addText("Point de Vente\n");
  printer.addText("----------------------------\n");

  for (let i = 0; i < itemLines.length; i += 2) {
    const name = (itemLines[i] || "").trim();
    const detail = (itemLines[i + 1] || "").trim();
    printer.addTextSize(1, 2);
    printer.addText(name + "\n");
    printer.addTextSize(1, 1);
    if (detail) printer.addText(detail + "\n");
  }

  if (totalLine) {
    printer.addText("----------------------------\n");
    printer.addTextSize(2, 1);
    printer.addText(totalLine + "\n");
    printer.addTextSize(1, 1);
  }

  printer.addText("----------------------------\n");
  printer.addTextAlign(printer.ALIGN_LEFT);
  const num = String(ticketData.sale_id || "").padStart(5, "0");
  printer.addText(`N\xB0 ${num} du ${dateLine}\n`);
  printer.addText(`1     Merci pour votre soutien\n`);
  printer.addText("ATTENTION - validite ticket/date en titre\n");
  printer.addCut(printer.CUT_FEED);
}

async function printViaEpos(ticketData, settings) {
  const { printerIp, printerPort = "8008", deviceId = "local_printer" } = settings;
  if (!printerIp) throw new Error("IP imprimante non configurée");

  await loadEposSdk(printerIp, printerPort);

  return new Promise((resolve, reject) => {
    const device = new window.epson.ePOSDevice();
    const timeout = setTimeout(() => reject(new Error("Délai d'impression dépassé (15 s)")), 15000);

    device.connect(printerIp, printerPort, (connectStatus) => {
      if (connectStatus !== "OK" && connectStatus !== "SSL_CONNECT_OK") {
        clearTimeout(timeout);
        reject(new Error(`Connexion refusée : ${connectStatus}`));
        return;
      }

      device.createDevice(
        deviceId,
        device.DEVICE_TYPE_PRINTER,
        { crypto: false, buffer: false },
        (printerObj, code) => {
          if (!printerObj) {
            clearTimeout(timeout);
            device.disconnect();
            reject(new Error(`Imprimante introuvable (code: ${code})`));
            return;
          }

          printerObj.onreceive = (res) => {
            clearTimeout(timeout);
            device.deleteDevice(printerObj, () => device.disconnect());
            if (res.success) resolve(true);
            else reject(new Error("Impression refusée par l'imprimante"));
          };

          printerObj.onerror = (err) => {
            clearTimeout(timeout);
            device.deleteDevice(printerObj, () => device.disconnect());
            reject(new Error(`Erreur imprimante : ${err.status}`));
          };

          buildEposJob(printerObj, ticketData);
          printerObj.send();
        }
      );
    });
  });
}

/* ─── Format HTML ticket ─────────────────────────────────────────────────── */

function escapeHtml(value) {
  return String(value)
    .replaceAll("&", "&amp;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;")
    .replaceAll('"', "&quot;")
    .replaceAll("'", "&#39;");
}

export const TICKET_CSS = `
  @page { size: 80mm auto; margin: 2mm 3mm; }
  * { box-sizing: border-box; }
  body { font-family: Arial, sans-serif; font-size: 11px; margin: 0; background: #fff; color: #000; }
  .ticket { width: 74mm; margin: 0 auto; padding: 3mm 0 4mm; }
  .ticket + .ticket { page-break-before: always; }
  .t-header { text-align: center; margin-bottom: 2mm; }
  .t-logo { width: 32px; height: 32px; object-fit: contain; }
  .t-org { font-size: 12px; font-weight: 700; margin-top: 1.5mm; }
  .t-subtitle { font-size: 9px; color: #555; margin-top: 0.5mm; }
  .t-sep { border: none; border-top: 1px dashed #444; margin: 2.5mm 0; }
  .t-product { font-size: 18px; font-weight: 700; text-align: center; margin: 3mm 0 1.5mm; }
  .t-detail { font-size: 10px; text-align: center; color: #333; margin-bottom: 2mm; }
  .t-all-items { margin: 1.5mm 0; }
  .t-item { text-align: center; }
  .t-item-name { font-size: 14px; font-weight: 700; margin: 2mm 0 0.5mm; }
  .t-item-detail { font-size: 10px; color: #333; }
  .t-total { font-size: 13px; font-weight: 700; text-align: center; margin: 1.5mm 0; }
  .t-meta { font-size: 10px; text-align: center; margin: 2mm 0 1mm; }
  .t-footer { font-size: 10px; text-align: center; margin: 0.5mm 0; }
  .t-attention { font-size: 10px; font-weight: 700; text-align: center; margin-top: 0.5mm; }
  .t-partners { display: flex; flex-wrap: wrap; justify-content: center; align-items: center; gap: 2mm 4mm; margin-top: 3mm; }
  .t-partners img { width: 20mm; max-height: 12mm; object-fit: contain; filter: grayscale(1); }
  /* Bouton fermer — masqué à l'impression */
  .close-btn {
    position: fixed; top: 8px; right: 8px;
    width: 30px; height: 30px;
    background: #222; color: #fff;
    border: none; border-radius: 50%;
    font-size: 18px; line-height: 1;
    cursor: pointer; display: flex;
    align-items: center; justify-content: center;
    z-index: 999; font-family: Arial, sans-serif;
  }
  .close-btn:hover { background: #000; }
  @media print { .close-btn { display: none !important; } }
`;

function formatDate(dateValue) {
  const d = new Date(dateValue);
  if (isNaN(d.getTime())) return String(dateValue);
  return d.toLocaleString("fr-FR", {
    day: "2-digit", month: "2-digit", year: "numeric",
    hour: "2-digit", minute: "2-digit",
    timeZone: "Europe/Paris",
  }).replace(",", "");
}

// En-tête personnalisable du ticket (logo + texte de l'événement).
// Défini par la page Caisse avant impression ; sinon en-tête par défaut.
let ticketHeader = null;

export function setTicketHeader(header) {
  ticketHeader = header || null;
}

function defaultLogoUrl() {
  return new URL("../assets/twirling-logo.png", import.meta.url).href;
}

function buildHeaderHtml(h = ticketHeader) {
  const ticketHeader = h;
  const logo = ticketHeader?.logoUrl || defaultLogoUrl();
  let textHtml;
  if (ticketHeader?.text && ticketHeader.text.trim()) {
    const lines = ticketHeader.text.split("\n").map((s) => s.trim()).filter(Boolean);
    textHtml = lines
      .map((line, i) =>
        i === 0
          ? `<div class="t-org">${escapeHtml(line)}</div>`
          : `<div class="t-subtitle">${escapeHtml(line)}</div>`
      )
      .join("");
  } else {
    textHtml =
      `<div class="t-org">Twirling Club Belfortain</div>` +
      `<div class="t-subtitle">Point de Vente</div>`;
  }
  const showLogo = ticketHeader?.showLogo !== false;
  return `
    <div class="t-header">
      ${showLogo ? `<img src="${escapeHtml(logo)}" class="t-logo" alt="" />` : ""}
      ${textHtml}
    </div>
  `;
}

// Bas du ticket : numéro, message de l'événement, mention de validité, partenaires.
function buildFooterHtml(num, dateStr, qty, h = ticketHeader) {
  const lines = String(h?.footerText || "").split("\n").map((s) => s.trim()).filter(Boolean);
  const first = lines.shift() || "Merci pour votre soutien";
  const partners = h?.partners || [];
  return `
      <div class="t-meta">N&deg;&nbsp;${escapeHtml(num)} du ${escapeHtml(dateStr)}</div>
      <div class="t-footer">${qty}&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;${escapeHtml(first)}</div>
      ${lines.map((l) => `<div class="t-footer">${escapeHtml(l)}</div>`).join("")}
      ${h?.validity === false ? "" : `<div class="t-attention">ATTENTION - validit&eacute; ticket/date en titre</div>`}
      ${partners.length ? `<div class="t-partners">${partners.map((p) => `<img src="${escapeHtml(p)}" alt="" />`).join("")}</div>` : ""}
  `;
}

/** Ticket d'exemple pour l'aperçu des réglages d'un événement. */
export function buildSampleTicket(layout) {
  const date = new Date().toLocaleString("fr-FR", { day: "2-digit", month: "2-digit", year: "numeric", hour: "2-digit", minute: "2-digit" }).replace(",", "");
  return `
    <div class="ticket">
      ${buildHeaderHtml(layout)}
      <hr class="t-sep" />
      <div class="t-all-items">
        <div class="t-item"><div class="t-item-name">2 Crêpe au sucre</div><div class="t-item-detail">2 x 2,50 € = 5,00 €</div></div>
        <div class="t-item"><div class="t-item-name">1 Café</div><div class="t-item-detail">1 x 1,20 € = 1,20 €</div></div>
      </div>
      <hr class="t-sep" /><div class="t-total">TOTAL : 6,20 €</div>
      <hr class="t-sep" />
      ${buildFooterHtml("00042", date, 3, layout)}
    </div>
  `;
}

export function buildGlobalTicketSection(ticketData) {
  const lines = String(ticketData.raw_text || "").split("\n");

  const rawDate = lines.find((l) => l.startsWith("Date:"))?.replace("Date:", "").trim() || "";
  const ticketIdRaw = lines.find((l) => l.startsWith("Ticket:"))?.replace("Ticket:", "").trim() || String(ticketData.sale_id);
  const totalLine = lines.find((l) => l.startsWith("TOTAL:")) || "";
  const num = String(ticketData.sale_id || "").padStart(5, "0");

  const itemLines = lines.filter(
    (l) =>
      l.trim() &&
      !l.includes("---") &&
      !l.startsWith("Date:") &&
      !l.startsWith("Ticket:") &&
      !l.startsWith("TOTAL") &&
      !l.startsWith("Imprime") &&
      l.trim() !== "Merci et a bientot." &&
      l.trim() !== "Twirling Club Belfortain"
  );

  const isSingleProduct = itemLines.length <= 2;

  // Extrait la quantité depuis une ligne de détail "  2 x 1.00 = 2.00".
  const qtyOf = (detail) => (detail.match(/^\s*(\d+)\s*x/) || [])[1] || "";

  let itemsHtml = "";
  if (isSingleProduct) {
    const name = (itemLines[0] || "").trim();
    const detail = (itemLines[1] || "").trim();
    const qty = qtyOf(detail);
    itemsHtml = `
      <div class="t-product">${qty ? qty + " " : ""}${escapeHtml(name)}</div>
      ${detail ? `<div class="t-detail">${escapeHtml(detail)}</div>` : ""}
    `;
  } else {
    const items = [];
    for (let i = 0; i < itemLines.length; i += 2) {
      const name = (itemLines[i] || "").trim();
      const detail = (itemLines[i + 1] || "").trim();
      const qty = qtyOf(detail);
      items.push(`
        <div class="t-item">
          <div class="t-item-name">${qty ? qty + " " : ""}${escapeHtml(name)}</div>
          ${detail ? `<div class="t-item-detail">${escapeHtml(detail)}</div>` : ""}
        </div>
      `);
    }
    itemsHtml = `<div class="t-all-items">${items.join("")}</div>`;
  }

  return `
    <div class="ticket">
      ${buildHeaderHtml()}
      <hr class="t-sep" />
      ${itemsHtml}
      ${totalLine && !isSingleProduct ? `<hr class="t-sep" /><div class="t-total">${escapeHtml(totalLine)}</div>` : ""}
      <hr class="t-sep" />
      ${buildFooterHtml(num, rawDate, 1)}
    </div>
  `;
}

export function buildPerProductSection(cartItem, saleId, dateStr, index) {
  const num = String(saleId || "").padStart(5, "0");
  const qty = cartItem.quantity || 1;
  const price = Number(cartItem.unitPrice || 0).toFixed(2).replace(".", ",");
  const lineTotal = Number(cartItem.lineTotal || 0).toFixed(2).replace(".", ",");

  return `
    <div class="ticket">
      ${buildHeaderHtml()}
      <hr class="t-sep" />
      <div class="t-product">${qty} ${escapeHtml(cartItem.name || "")}</div>
      <div class="t-detail">${qty} x ${price}&nbsp;&euro; = ${lineTotal}&nbsp;&euro;</div>
      <hr class="t-sep" />
      ${buildFooterHtml(num, dateStr, qty)}
    </div>
  `;
}

/* ─── Helpers d'aperçu (mêmes sections HTML que l'impression) ─────────────── */

// Renvoie le HTML complet (document) d'un ticket, utilisable dans une iframe
// d'aperçu : ce qui s'affiche à l'écran est EXACTEMENT ce qui sera imprimé.
export function buildTicketDocument(bodyHtml) {
  return (
    `<!DOCTYPE html><html><head><meta charset="UTF-8">` +
    `<style>${TICKET_CSS} body{background:#fff;margin:0;}</style></head>` +
    `<body>${bodyHtml}</body></html>`
  );
}

// Liste des sections HTML pour une commande (1 entrée = 1 ticket).
export function getGlobalSections(ticketData) {
  return [buildGlobalTicketSection(ticketData)];
}

// Un ticket par UNITÉ : 2x le même produit => 2 tickets (chacun quantité 1).
export function getPerProductSections(cartItems, saleId, dateStr) {
  const sections = [];
  let index = 0;
  for (const item of cartItems) {
    const qty = Number(item.quantity || 1);
    const unitItem = {
      ...item,
      quantity: 1,
      lineTotal: Number(item.unitPrice || 0),
    };
    for (let u = 0; u < qty; u++) {
      sections.push(buildPerProductSection(unitItem, saleId, dateStr, index++));
    }
  }
  return sections;
}

/* ─── Impression depuis la fenêtre principale ─────────────────────────────── */

const PRINT_AREA_ID = "__ticket_print_area";
const PRINT_STYLE_ID = "__ticket_print_style";

// Styles d'impression : ils ne s'appliquent QUE pendant l'impression (@media
// print) et sont scopés au conteneur du ticket, donc aucun impact sur l'UI.
// On masque toute l'application et on n'imprime que le(s) ticket(s).
const PRINT_SCOPED_CSS = `
  #${PRINT_AREA_ID} { display: none; }
  @media print {
    @page { size: 80mm auto; margin: 0; }
    html, body {
      margin: 0 !important;
      padding: 0 !important;
      background: #fff !important;
    }
    /* On cache toute l'app, on ne garde que le conteneur ticket */
    body > *:not(#${PRINT_AREA_ID}) { display: none !important; }
    #${PRINT_AREA_ID} {
      display: block !important;
      position: static !important;
      width: 80mm;
      color: #000;
      font-family: Arial, sans-serif;
    }
    #${PRINT_AREA_ID} .ticket {
      width: 72mm;
      margin: 0 auto;
      padding: 3mm 0 4mm;
      font-size: 11px;
      color: #000;
    }
    #${PRINT_AREA_ID} .ticket + .ticket { page-break-before: always; }
    #${PRINT_AREA_ID} .t-header { text-align: center; margin-bottom: 2mm; }
    #${PRINT_AREA_ID} .t-logo { width: 32px; height: 32px; object-fit: contain; }
    #${PRINT_AREA_ID} .t-org { font-size: 13px; font-weight: 700; margin-top: 1.5mm; }
    #${PRINT_AREA_ID} .t-subtitle { font-size: 9px; color: #000; margin-top: 0.5mm; }
    #${PRINT_AREA_ID} .t-sep { border: none; border-top: 1px dashed #000; margin: 2.5mm 0; }
    #${PRINT_AREA_ID} .t-product { font-size: 19px; font-weight: 700; text-align: center; margin: 3mm 0 1.5mm; }
    #${PRINT_AREA_ID} .t-detail { font-size: 11px; text-align: center; color: #000; margin-bottom: 2mm; }
    #${PRINT_AREA_ID} .t-all-items { margin: 1.5mm 0; }
    #${PRINT_AREA_ID} .t-item { text-align: center; }
    #${PRINT_AREA_ID} .t-item-name { font-size: 15px; font-weight: 700; margin: 2mm 0 0.5mm; }
    #${PRINT_AREA_ID} .t-item-detail { font-size: 11px; color: #000; }
    #${PRINT_AREA_ID} .t-total { font-size: 14px; font-weight: 700; text-align: center; margin: 1.5mm 0; }
    #${PRINT_AREA_ID} .t-meta { font-size: 11px; text-align: center; margin: 2mm 0 1mm; }
    #${PRINT_AREA_ID} .t-footer { font-size: 11px; text-align: center; margin: 0.5mm 0; }
    #${PRINT_AREA_ID} .t-attention { font-size: 11px; font-weight: 700; text-align: center; margin-top: 0.5mm; }
  }
`;

function ensurePrintStyle() {
  if (document.getElementById(PRINT_STYLE_ID)) return;
  const style = document.createElement("style");
  style.id = PRINT_STYLE_ID;
  style.textContent = PRINT_SCOPED_CSS;
  document.head.appendChild(style);
}

// Imprime une liste de sections de ticket depuis le document principal.
// Le contenu est réellement affiché (donc « peint ») au moment de l'impression,
// ce qui corrige le ticket blanc des imprimantes thermiques (pilote raster).
function printSectionsViaMainWindow(sections) {
  return new Promise((resolve) => {
    ensurePrintStyle();

    const old = document.getElementById(PRINT_AREA_ID);
    if (old) old.remove();

    const host = document.createElement("div");
    host.id = PRINT_AREA_ID;
    host.innerHTML = sections.join("\n");
    document.body.appendChild(host);

    let done = false;
    const cleanup = () => {
      if (done) return;
      done = true;
      window.removeEventListener("afterprint", cleanup);
      if (host.parentNode) host.parentNode.removeChild(host);
      resolve(true);
    };
    window.addEventListener("afterprint", cleanup);

    // Attendre le chargement du logo (s'il y en a un) avant d'imprimer, sinon
    // l'image peut manquer sur le ticket.
    const imgs = Array.from(host.querySelectorAll("img"));
    const waitImages = Promise.all(
      imgs.map(
        (img) =>
          img.complete
            ? Promise.resolve()
            : new Promise((res) => {
                img.onload = res;
                img.onerror = res;
              })
      )
    );

    waitImages.then(() => {
      setTimeout(() => {
        window.focus();
        window.print();
        // Filet de sécurité si afterprint ne se déclenche pas.
        setTimeout(cleanup, 10000);
      }, 100);
    });
  });
}

// Impression navigateur de sections HTML déjà construites (utilisé en repli
// quand aucune imprimante n'est configurée, ex. réimpression).
export function printHtmlSections(sections) {
  if (!sections || sections.length === 0) return Promise.resolve(false);
  return printSectionsViaMainWindow(sections);
}

function printWithPopup(ticketData) {
  return printSectionsViaMainWindow(getGlobalSections(ticketData));
}

function printPerProductWithPopup(cartItems, saleId, dateStr) {
  return printSectionsViaMainWindow(getPerProductSections(cartItems, saleId, dateStr));
}

/* ─── Impression test ────────────────────────────────────────────────────── */

export async function printTestTicket(settings) {
  const fakeData = {
    sale_id: "TEST",
    raw_text: [
      "Twirling Club Belfortain",
      "Date: " + new Date().toLocaleString("fr-FR", { timeZone: "Europe/Paris" }),
      "Ticket: #TEST",
      "---",
      "Café",
      "  1 x 1,50 = 1,50",
      "---",
      "TOTAL: 1,50",
      "Imprime le: ...",
      "Merci et a bientot.",
    ].join("\n"),
  };

  if (settings.connectionMode === "network" && settings.printerIp) {
    return printViaEpos(fakeData, settings);
  }
  return printWithPopup(fakeData);
}

/* ─── Points d'entrée ────────────────────────────────────────────────────── */

export async function printThermalTicket(ticketData) {
  const settings = getPrinterSettings();

  // Mode réseau ePOS uniquement : tentative d'impression directe IP.
  // En mode USB (ou par défaut), on passe par le navigateur / pilote Windows.
  if (settings.connectionMode === "network" && settings.printerIp) {
    try {
      return await printViaEpos(ticketData, settings);
    } catch (err) {
      console.warn("[ePOS] Bascule sur impression navigateur :", err.message);
    }
  }

  return printWithPopup(ticketData);
}

export async function printPerProductTickets(cartItems, saleId, dateStr) {
  const settings = getPrinterSettings();

  if (settings.connectionMode === "network" && settings.printerIp) {
    try {
      for (const item of cartItems) {
        const itemTicketData = {
          sale_id: saleId,
          raw_text: [
            "Twirling Club Belfortain",
            `Date: ${dateStr}`,
            `Ticket: #${saleId}`,
            "---",
            item.name,
            `  ${item.quantity} x ${Number(item.unitPrice).toFixed(2)} = ${Number(item.lineTotal).toFixed(2)}`,
            "---",
            `TOTAL: ${Number(item.lineTotal).toFixed(2)}`,
            "Imprime le: ...",
            "Merci et a bientot.",
          ].join("\n"),
        };
        await printViaEpos(itemTicketData, settings);
      }
      return;
    } catch (err) {
      console.warn("[ePOS] Bascule sur impression navigateur :", err.message);
    }
  }

  printPerProductWithPopup(cartItems, saleId, dateStr);
}
