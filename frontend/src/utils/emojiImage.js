// Image de produit faite à partir d'un emoji (saisie vocale) : l'emoji, en
// grand, sur un fond pastel arrondi. Rendu sur place, sans Internet.

const FONT = '"Segoe UI Emoji", "Apple Color Emoji", "Noto Color Emoji", sans-serif';
const BACKGROUNDS = ["#fff4e6", "#e7f5ff", "#ebfbee", "#fff0f6", "#f3f0ff", "#fff9db", "#e6fcf5", "#f1f3f5"];
const cache = new Map();

function draw(emoji, size) {
  const canvas = document.createElement("canvas");
  canvas.width = canvas.height = size;
  const ctx = canvas.getContext("2d");
  // Couleur de fond stable pour un même emoji.
  let h = 0;
  for (const ch of emoji) h = (h * 31 + ch.codePointAt(0)) >>> 0;
  ctx.fillStyle = BACKGROUNDS[h % BACKGROUNDS.length];
  const r = size * 0.18;
  ctx.beginPath();
  ctx.moveTo(r, 0);
  ctx.arcTo(size, 0, size, size, r);
  ctx.arcTo(size, size, 0, size, r);
  ctx.arcTo(0, size, 0, 0, r);
  ctx.arcTo(0, 0, size, 0, r);
  ctx.fill();
  ctx.font = `${Math.round(size * 0.62)}px ${FONT}`;
  ctx.textAlign = "center";
  ctx.textBaseline = "middle";
  ctx.fillText(emoji, size / 2, size * 0.55);
  return canvas;
}

/** Petite image (data URL) pour l'aperçu. */
export function emojiPreview(emoji) {
  if (!emoji) return "";
  if (!cache.has(emoji)) cache.set(emoji, draw(emoji, 96).toDataURL("image/png"));
  return cache.get(emoji);
}

/** Fichier PNG 256×256 à envoyer comme image du produit. */
export function emojiFile(emoji, name = "produit") {
  return new Promise((resolve, reject) => {
    draw(emoji, 256).toBlob((blob) => {
      if (!blob) return reject(new Error("Image impossible à créer."));
      const safe = name.normalize("NFD").replace(/[^\w-]+/g, "-").slice(0, 40) || "produit";
      resolve(new File([blob], `${safe}.png`, { type: "image/png" }));
    }, "image/png");
  });
}
