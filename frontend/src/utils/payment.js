// Modes de paiement d'une commande (même liste que le serveur).
export const PAYMENTS = [
  { id: "especes", label: "Espèces", icon: "mdi-cash" },
  { id: "carte", label: "Carte", icon: "mdi-credit-card-outline" },
  { id: "cheque", label: "Chèque", icon: "mdi-checkbook" },
  { id: "autre", label: "Autre", icon: "mdi-dots-horizontal" },
];

export function paymentLabel(id) {
  return PAYMENTS.find((p) => p.id === id)?.label || "Non précisé";
}

export function paymentIcon(id) {
  return PAYMENTS.find((p) => p.id === id)?.icon || "mdi-help-circle-outline";
}
