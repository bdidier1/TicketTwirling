import { resolveImageUrl } from "./resolveUrl";

// Fonctions qu'on peut activer ou non pour chaque événement
// (mêmes clés que le serveur ; toutes actives par défaut).
export const CAISSE_OPTIONS = [
  { key: "stats", icon: "mdi-chart-box-outline", label: "Statistiques", help: "Affiche le tableau de bord (chiffre d'affaires, ventes par produit, graphiques)." },
  { key: "low_stock", icon: "mdi-alert-outline", label: "Alerte stock bas", help: "Signale en orange un produit presque épuisé, directement dans la caisse." },
  { key: "payments", icon: "mdi-wallet-outline", label: "Mode de paiement", help: "Demande Espèces, Carte, Chèque ou Autre à chaque commande, pour faire la caisse en fin de journée." },
  { key: "cash_change", icon: "mdi-cash-refund", label: "Rendu de monnaie", help: "Champ « Montant reçu » qui calcule la monnaie à rendre." },
  { key: "offer", icon: "mdi-gift-outline", label: "Bouton « Offrir »", help: "Permet de donner un produit à 0 € (il est quand même retiré du stock)." },
  { key: "voice", icon: "mdi-microphone-outline", label: "Saisie vocale", help: "Boutons « Créer en vocal » et « Panier en vocal » (bêta, connexion Internet)." },
];

export const TICKET_OPTIONS = [
  { key: "ticket_logo", icon: "mdi-image-outline", label: "Logo en haut du ticket", help: "Sans logo, le ticket commence directement par le texte." },
  { key: "ticket_partners", icon: "mdi-handshake-outline", label: "Images partenaires en bas", help: "Les logos de vos partenaires, imprimés sous le message de fin." },
  { key: "ticket_validity", icon: "mdi-alert-circle-outline", label: "Mention de validité", help: "« ATTENTION - validité ticket/date en titre » en bas du ticket." },
];

export const ALL_OPTIONS = [...CAISSE_OPTIONS, ...TICKET_OPTIONS];

/** Une fonction est-elle active pour cet événement ? (oui par défaut) */
export function eventOption(ev, key) {
  return ev?.options?.[key] !== false;
}

/** En-tête et bas de ticket de l'événement, pour l'impression en HTML et l'aperçu. */
export function ticketLayout(ev) {
  if (!ev) return null;
  return {
    logoUrl: ev.logo_url ? resolveImageUrl(ev.logo_url) : null,
    showLogo: eventOption(ev, "ticket_logo"),
    text: ev.ticket_header_text || "",
    footerText: ev.ticket_footer_text || "",
    partners: eventOption(ev, "ticket_partners") ? (ev.partner_logos || []).map(resolveImageUrl) : [],
    validity: eventOption(ev, "ticket_validity"),
  };
}
