import { onBeforeUnmount, ref, watch } from "vue";

// Mise à jour en direct entre les PC (et les téléphones).
// Le serveur garde un compteur de modifications ; on attend qu'il change
// (une seule requête en attente à la fois, réponse immédiate dès qu'une vente,
// un produit, un événement… est modifié n'importe où), puis les écrans
// ouverts rechargent ce qu'ils affichent.

/** Augmente à chaque modification faite sur n'importe quel PC. */
export const changeTick = ref(0);

const base = import.meta.env.VITE_API_BASE_URL || "/api";
let started = false;
let rev = 0;
let debounce = null;

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

function announce() {
  // Plusieurs modifications rapprochées (une vente = stock + vente) : un seul rechargement.
  clearTimeout(debounce);
  debounce = setTimeout(() => { changeTick.value++; }, 250);
}

async function loop() {
  for (;;) {
    try {
      const ctl = new AbortController();
      const timer = setTimeout(() => ctl.abort(), 30000);
      const res = await fetch(`${base}/sync?since=${rev}`, { signal: ctl.signal, cache: "no-store" });
      clearTimeout(timer);
      if (!res.ok) throw new Error(String(res.status));
      const { rev: next } = await res.json();
      if (rev && next !== rev) announce();
      rev = next;
    } catch {
      // Serveur injoignable (redémarrage, réseau) : on réessaie, puis on
      // recharge tout une fois revenu, au cas où on aurait manqué quelque chose.
      rev = 0;
      await sleep(3000);
      announce();
    }
  }
}

export function startLiveSync() {
  if (started) return;
  started = true;
  loop();
  // Écran revenu au premier plan : on rafraîchit (au cas où).
  document.addEventListener("visibilitychange", () => {
    if (document.visibilityState === "visible") announce();
  });
}

/** Appelle `reload` à chaque modification, tant que l'écran est affiché. */
export function onLiveChange(reload) {
  let busy = false;
  let again = false;
  const run = async () => {
    if (busy) { again = true; return; }
    busy = true;
    try {
      await reload();
    } catch {
      /* erreur déjà affichée ailleurs ou réseau : prochain essai au prochain changement */
    } finally {
      busy = false;
      if (again) { again = false; run(); }
    }
  };
  const stop = watch(changeTick, run);
  onBeforeUnmount(stop);
}
