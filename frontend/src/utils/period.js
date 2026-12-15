import { computed, ref, watch } from "vue";
import { useRoute, useRouter } from "vue-router";

// Période des statistiques (Aujourd'hui, 7 jours, Ce mois, Tout ou dates
// choisies). Gardée dans l'adresse de la page : elle reste la même quand on
// ouvre la fiche d'un produit puis qu'on revient au tableau de bord.

export const PRESETS = [
  { id: "today", label: "Aujourd'hui" },
  { id: "7days", label: "7 jours" },
  { id: "month", label: "Ce mois" },
  { id: "all", label: "Tout" },
];

function toLocalInput(d) {
  const pad = (n) => String(n).padStart(2, "0");
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}T${pad(d.getHours())}:${pad(d.getMinutes())}`;
}

// Début selon le bouton choisi ; la fin est « maintenant » : les nouvelles
// ventes entrent dans les chiffres au fil de la journée.
function presetStart(id) {
  const now = new Date();
  if (id === "today") return new Date(now.getFullYear(), now.getMonth(), now.getDate());
  if (id === "7days") {
    const s = new Date(now);
    s.setDate(s.getDate() - 7);
    return s;
  }
  if (id === "month") return new Date(now.getFullYear(), now.getMonth(), 1);
  return null;
}

const longDate = (d) => d.toLocaleDateString("fr-FR", { weekday: "long", day: "numeric", month: "long", year: "numeric" });
const capital = (s) => s.charAt(0).toUpperCase() + s.slice(1);

export function usePeriod() {
  const route = useRoute();
  const router = useRouter();
  const known = (p) => PRESETS.some((x) => x.id === p) || p === "custom";

  const preset = ref(known(route.query.p) ? route.query.p : "all");
  const startDate = ref(preset.value === "custom" ? String(route.query.du || "") : "");
  const endDate = ref(preset.value === "custom" ? String(route.query.au || "") : "");
  if (preset.value !== "custom") {
    const s = presetStart(preset.value);
    startDate.value = s ? toLocalInput(s) : "";
  }

  function setPreset(id) {
    preset.value = id;
    const s = presetStart(id);
    startDate.value = s ? toLocalInput(s) : "";
    endDate.value = "";
  }

  /** Bornes à envoyer au serveur (heure locale). */
  function range() {
    if (preset.value === "custom") return { start: startDate.value || null, end: endDate.value || null };
    const s = presetStart(preset.value);
    return { start: s ? toLocalInput(s) : null, end: null };
  }

  /** Paramètres d'adresse pour garder la période d'une page à l'autre. */
  const query = computed(() =>
    preset.value === "custom"
      ? { p: "custom", ...(startDate.value ? { du: startDate.value } : {}), ...(endDate.value ? { au: endDate.value } : {}) }
      : { p: preset.value }
  );
  watch(query, (q) => router.replace({ query: q }).catch(() => {}));

  const title = computed(() => {
    const now = new Date();
    switch (preset.value) {
      case "today": return capital(longDate(now));
      case "7days": return "Les 7 derniers jours";
      case "month": return capital(now.toLocaleDateString("fr-FR", { month: "long", year: "numeric" }));
      case "all": return "Toutes les ventes";
      default: return "Période choisie";
    }
  });

  const detail = computed(() => {
    const fmt = (s) => new Date(s).toLocaleString("fr-FR", { day: "numeric", month: "long", hour: "2-digit", minute: "2-digit" });
    if (preset.value === "7days") {
      const s = presetStart("7days");
      return `Du ${longDate(s)} à maintenant`;
    }
    if (preset.value === "custom") {
      return `${startDate.value ? "Du " + fmt(startDate.value) : "Depuis le début"} ${endDate.value ? "au " + fmt(endDate.value) : "à maintenant"}`;
    }
    if (preset.value === "today") return "Depuis minuit";
    return "";
  });

  /** Texte court de la période (exports). */
  const label = computed(() => (preset.value === "custom" ? detail.value : title.value));

  return { PRESETS, preset, startDate, endDate, setPreset, range, query, title, detail, label };
}
