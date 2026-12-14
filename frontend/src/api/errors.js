// Erreurs de saisie renvoyées par le serveur (liste technique en anglais) :
// traduites en une phrase en français, pour tous les écrans.
const FIELDS = {
  username: "Pseudo",
  password: "Mot de passe",
  current_password: "Mot de passe actuel",
  new_password: "Nouveau mot de passe",
  name: "Nom",
  price: "Prix",
  stock_quantity: "Stock",
  quantity: "Quantité",
  items: "Panier",
  product_id: "Produit",
  event_id: "Événement",
  sale_id: "Commande",
  printer_name: "Imprimante",
  ticket_header_text: "Texte du ticket",
  logo_url: "Logo",
  image_url: "Image",
  start_date: "Date de début",
  end_date: "Date de fin",
};

function fieldLabel(loc) {
  const parts = (Array.isArray(loc) ? loc : []).filter((p) => !["body", "query", "path"].includes(p));
  const key = [...parts].reverse().find((p) => typeof p === "string");
  if (!key) return "";
  return FIELDS[key] || key.replace(/_/g, " ").replace(/^./, (c) => c.toUpperCase());
}

export function frenchValidation(errors) {
  const messages = errors.map((e) => {
    const field = fieldLabel(e.loc);
    const ctx = e.ctx || {};
    const type = String(e.type || "");
    let msg;
    if (type === "missing") msg = "à remplir";
    else if (type === "string_too_short")
      msg = Number(ctx.min_length) <= 1 ? "à remplir" : `au moins ${ctx.min_length} caractères`;
    else if (type === "string_too_long") msg = `${ctx.max_length} caractères au maximum`;
    else if (type === "greater_than_equal") msg = `doit être au moins ${ctx.ge}`;
    else if (type === "greater_than") msg = `doit être supérieur à ${ctx.gt}`;
    else if (type === "less_than_equal") msg = `doit être au plus ${ctx.le}`;
    else if (type === "less_than") msg = `doit être inférieur à ${ctx.lt}`;
    else if (/int|float|decimal|number/.test(type)) msg = "doit être un nombre";
    else if (type.startsWith("json")) return "Les données envoyées sont invalides.";
    else msg = "valeur invalide";
    return field ? `${field} : ${msg}.` : `Valeur ${msg}.`;
  });
  return [...new Set(messages)].join(" ");
}
