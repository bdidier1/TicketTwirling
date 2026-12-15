<template>
  <!-- Statistiques d'un produit : dans une fenêtre au-dessus du tableau de
       bord (modal) ou en page seule (/products/:id/stats). -->
  <div class="pstats" :class="{ 'pstats--modal': modal }">
    <!-- ── En-tête : produit et période ──────────────────────────────────── -->
    <section class="panel head">
      <div class="head-bar">
        <RouterLink v-if="!modal" :to="{ path: '/dashboard', query }" class="back">
          <v-icon size="18">mdi-arrow-left</v-icon> Tableau de bord
        </RouterLink>
        <span v-else class="crumb"><v-icon size="16">mdi-chart-box-outline</v-icon> Statistiques du produit</span>
        <div class="head-tools">
          <template v-if="modal && siblings.length > 1">
            <button class="nav-btn" title="Produit précédent" :disabled="siblingIndex <= 0" @click="emit('navigate', siblings[siblingIndex - 1])">
              <v-icon size="20">mdi-chevron-left</v-icon>
            </button>
            <span class="nav-pos">{{ siblingIndex + 1 }} / {{ siblings.length }}</span>
            <button class="nav-btn" title="Produit suivant" :disabled="siblingIndex >= siblings.length - 1" @click="emit('navigate', siblings[siblingIndex + 1])">
              <v-icon size="20">mdi-chevron-right</v-icon>
            </button>
          </template>
          <button v-if="modal" class="close-btn" title="Fermer (Échap)" @click="emit('close')">
            <v-icon size="22">mdi-close</v-icon>
          </button>
        </div>
      </div>

      <div class="product">
        <img v-if="stats.image_url" :src="resolveImageUrl(stats.image_url)" alt="" class="photo" />
        <span v-else class="photo photo--empty">{{ (stats.product_name || '?').charAt(0).toUpperCase() }}</span>
        <div class="product-text">
          <h2>{{ stats.product_name || 'Produit' }}</h2>
          <div class="chips">
            <span class="chip">{{ toCurrency(stats.price) }} l'unité</span>
            <span class="chip" :class="'chip--' + stockLevel">
              <v-icon size="14">{{ stockLevel === 'out' ? 'mdi-close-octagon' : stockLevel === 'low' ? 'mdi-alert' : 'mdi-package-variant' }}</v-icon>
              {{ stockLevel === 'out' ? 'Épuisé' : stats.stock_quantity + ' en stock' }}
            </span>
            <span v-if="!stats.is_active" class="chip chip--gone">Produit supprimé</span>
          </div>
        </div>
        <span class="live" title="Mis à jour tout seul, même pour les ventes faites sur un autre PC">
          <span class="live-dot"></span> En direct
        </span>
      </div>

      <div class="period-controls">
        <div class="presets">
          <button
            v-for="p in PRESETS"
            :key="p.id"
            :class="['preset', { active: preset === p.id }]"
            @click="setPreset(p.id)"
          >{{ p.label }}</button>
        </div>
        <span class="period-text">{{ periodTitle }}<template v-if="detail"> · {{ detail }}</template></span>
      </div>
    </section>

    <!-- ── Chiffres clés ─────────────────────────────────────────────────── -->
    <div class="kpis">
      <div class="kpi kpi--violet">
        <v-icon size="22">mdi-ticket-confirmation</v-icon>
        <span class="kpi-label">Vendus</span>
        <strong>{{ s.total_units_sold }}</strong>
        <small v-if="s.offered">dont {{ s.offered }} offert{{ s.offered > 1 ? 's' : '' }}</small>
      </div>
      <div class="kpi kpi--green">
        <v-icon size="22">mdi-cash-multiple</v-icon>
        <span class="kpi-label">Chiffre d'affaires</span>
        <strong>{{ toCurrency(s.total_revenue) }}</strong>
        <small>{{ formatPct(s.share_revenue) }} du CA total</small>
      </div>
      <div class="kpi kpi--blue">
        <v-icon size="22">mdi-receipt-text</v-icon>
        <span class="kpi-label">Commandes</span>
        <strong>{{ s.total_orders }}</strong>
        <small>{{ formatPct(s.share_orders) }} des commandes</small>
      </div>
      <div class="kpi kpi--orange">
        <v-icon size="22">mdi-basket</v-icon>
        <span class="kpi-label">Par commande</span>
        <strong>{{ String(s.units_per_order).replace('.', ',') }}</strong>
        <small>en moyenne</small>
      </div>
    </div>

    <p v-if="!s.total_units_sold" class="panel empty">Aucune vente de ce produit sur cette période.</p>

    <template v-else>
      <div class="grid-2 duo">
        <section class="panel">
          <h3 class="card-title">
            <v-icon size="20">mdi-chart-bar</v-icon>
            Chiffre d'affaires {{ stats.timeline.granularity === 'hour' ? 'heure par heure' : 'par jour' }}
          </h3>
          <SalesTimelineChart :points="stats.timeline.points" :granularity="stats.timeline.granularity" />
        </section>
        <section class="panel">
          <h3 class="card-title">
            <v-icon size="20">mdi-chart-areaspline</v-icon>
            Chiffre d'affaires cumulé
          </h3>
          <SalesTimelineChart :points="stats.timeline.points" :granularity="stats.timeline.granularity" mode="cumul" />
        </section>
      </div>

      <div class="grid-2 duo">
        <section class="panel">
          <h3 class="card-title">
            <v-icon size="20">mdi-clock-outline</v-icon>
            Heures où il part le plus
          </h3>
          <AffluenceChart :points="stats.by_hour" unit="vendu" />
        </section>

        <section class="panel">
          <h3 class="card-title">
            <v-icon size="20">mdi-link-variant</v-icon>
            Souvent acheté avec
          </h3>
          <p v-if="!stats.bought_with.length" class="empty">Toujours acheté seul sur cette période.</p>
          <ul v-else class="with">
            <li v-for="w in stats.bought_with" :key="w.product_name">
              <div class="with-line">
                <span>{{ w.product_name }}</span>
                <strong>{{ w.orders }} fois</strong>
              </div>
              <div class="bar"><span :style="{ width: withWidth(w) }"></span></div>
            </li>
          </ul>
        </section>
      </div>

      <section class="panel">
        <h3 class="card-title">
          <v-icon size="20">mdi-history</v-icon>
          Dernières commandes avec ce produit
        </h3>
        <div class="table-scroll">
          <table class="table-card">
            <thead>
              <tr><th>Ticket</th><th>Date</th><th>Quantité</th><th>Montant</th><th>Vendeur</th><th>Caisse</th></tr>
            </thead>
            <tbody>
              <tr v-for="r in stats.recent" :key="r.id">
                <td data-label="Ticket" style="font-weight:700">#{{ r.id }}</td>
                <td data-label="Date">{{ formatDate(r.created_at) }}</td>
                <td data-label="Quantité">{{ r.quantity }}</td>
                <td data-label="Montant" style="font-weight:600">{{ Number(r.line_total) === 0 ? 'Offert' : toCurrency(r.line_total) }}</td>
                <td data-label="Vendeur">{{ r.username || '?' }}</td>
                <td data-label="Caisse">{{ r.poste || '?' }}</td>
              </tr>
            </tbody>
          </table>
        </div>
      </section>
    </template>
  </div>
</template>

<script setup>
import { computed, onMounted, ref, watch } from "vue";
import { RouterLink } from "vue-router";

import SalesTimelineChart from "../components/SalesTimelineChart.vue";
import AffluenceChart from "../components/AffluenceChart.vue";
import { productsApi } from "../api/products";
import { toCurrency } from "../utils/currency";
import { resolveImageUrl } from "../utils/resolveUrl";
import { onLiveChange } from "../utils/liveSync";

const props = defineProps({
  productId: { type: [String, Number], required: true },
  // Période partagée avec la page qui affiche la fiche (voir utils/period.js).
  period: { type: Object, required: true },
  // Affichée en fenêtre : bouton fermer et produits précédent / suivant.
  modal: { type: Boolean, default: false },
  // Identifiants des produits de la liste, dans l'ordre affiché.
  siblings: { type: Array, default: () => [] },
});
const emit = defineEmits(["close", "navigate"]);

const { PRESETS, preset, startDate, endDate, setPreset, range, query, title: periodTitle, detail } = props.period;
const siblingIndex = computed(() => props.siblings.indexOf(Number(props.productId)));

const stats = ref({
  product_name: "",
  image_url: null,
  price: 0,
  stock_quantity: 0,
  low_stock_threshold: 5,
  is_active: true,
  summary: { total_units_sold: 0, total_revenue: 0, total_orders: 0, offered: 0, share_revenue: 0, share_orders: 0, units_per_order: 0 },
  timeline: { granularity: "hour", points: [] },
  by_hour: [],
  bought_with: [],
  recent: [],
});
const s = computed(() => stats.value.summary);

const stockLevel = computed(() => {
  if (stats.value.stock_quantity <= 0) return "out";
  return stats.value.stock_quantity <= stats.value.low_stock_threshold ? "low" : "ok";
});

const formatPct = (v) => `${String(v ?? 0).replace(".", ",")} %`;
const formatDate = (v) => new Date(v).toLocaleString("fr-FR", { timeZone: "Europe/Paris", dateStyle: "short", timeStyle: "short" });
const withMax = computed(() => Math.max(1, ...stats.value.bought_with.map((w) => w.orders)));
const withWidth = (w) => `${Math.max(4, (w.orders / withMax.value) * 100)}%`;

async function loadStats() {
  const { start, end } = range();
  const { data } = await productsApi.stats(props.productId, start, end);
  stats.value = data;
}

watch([preset, startDate, endDate], () => loadStats().catch(() => {}));
watch(() => props.productId, (id) => id && loadStats().catch(() => {}));
onMounted(loadStats);
// Ventes faites sur ce PC ou un autre : à jour sans recharger la page.
onLiveChange(loadStats);
</script>

<style scoped>
.pstats { display: flex; flex-direction: column; gap: 1.25rem; }
.head { display: flex; flex-direction: column; gap: 0.9rem; }
.back {
  display: inline-flex;
  align-items: center;
  gap: 0.3rem;
  color: #2b8a3e;
  font-weight: 700;
  text-decoration: none;
  width: fit-content;
}
.back:hover { text-decoration: underline; }
.head-bar { display: flex; align-items: center; gap: 0.75rem; }
.crumb { display: inline-flex; align-items: center; gap: 0.35rem; color: #2b8a3e; font-weight: 700; font-size: 0.9rem; }
.head-tools { margin-left: auto; display: flex; align-items: center; gap: 0.4rem; }
.nav-btn, .close-btn {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 38px;
  height: 38px;
  min-height: 0;
  padding: 0;
  border-radius: 10px;
  border: 1px solid var(--border);
  background: #fff;
  color: #333;
}
.nav-btn:hover:not(:disabled), .close-btn:hover { background: #f1f3f5; }
.nav-btn:disabled { opacity: 0.35; }
.close-btn { margin-left: 0.35rem; }
.nav-pos { font-size: 0.85rem; color: #666; font-weight: 600; min-width: 3.2rem; text-align: center; }
.pstats--modal { padding: 1.25rem; background: #f4f5f7; }
.product { display: flex; align-items: center; gap: 1rem; }
.photo { width: 72px; height: 72px; border-radius: 12px; object-fit: cover; flex-shrink: 0; }
.photo--empty {
  display: flex;
  align-items: center;
  justify-content: center;
  background: #f1f3f5;
  color: #868e96;
  font-size: 1.8rem;
  font-weight: 800;
}
.product-text { min-width: 0; }
.product-text h2 { margin: 0 0 0.35rem; font-size: 1.5rem; }
.chips { display: flex; gap: 0.4rem; flex-wrap: wrap; }
.chip {
  display: inline-flex;
  align-items: center;
  gap: 0.25rem;
  background: #f1f3f5;
  color: #444;
  border-radius: 999px;
  padding: 0.15rem 0.65rem;
  font-size: 0.85rem;
  font-weight: 700;
}
.chip--ok { background: #ebfbee; color: #2b8a3e; }
.chip--low { background: #f59f00; color: #fff; }
.chip--out { background: #e03131; color: #fff; }
.chip--gone { background: #fff0f1; color: #b00020; }
.live {
  margin-left: auto;
  align-self: flex-start;
  display: inline-flex;
  align-items: center;
  gap: 0.4rem;
  font-size: 0.82rem;
  font-weight: 700;
  color: #2b8a3e;
  background: #ebfbee;
  padding: 0.3rem 0.7rem;
  border-radius: 999px;
  white-space: nowrap;
}
.live-dot { width: 8px; height: 8px; border-radius: 50%; background: #2f9e44; animation: pulse 2s infinite; }
@keyframes pulse { 50% { opacity: 0.3; } }
.period-controls { display: flex; flex-wrap: wrap; gap: 0.6rem 1rem; align-items: center; }
.presets { display: flex; gap: 0.4rem; flex-wrap: wrap; }
.preset {
  background: #fff;
  border: 1px solid #ced4da;
  color: #333;
  padding: 0.45rem 0.9rem;
  border-radius: 999px;
  font-weight: 600;
  font-size: 0.88rem;
}
.preset.active { background: #2f9e44; border-color: #2f9e44; color: #fff; }
.period-text { color: #666; font-size: 0.9rem; }

.kpis { display: grid; grid-template-columns: repeat(4, minmax(0, 1fr)); gap: 1rem; }
.kpi {
  background: #fff;
  border: 1px solid var(--border);
  border-left: 5px solid var(--c);
  border-radius: 10px;
  padding: 0.9rem 1rem;
  display: grid;
  grid-template-columns: auto 1fr;
  align-items: center;
  column-gap: 0.5rem;
  box-shadow: var(--soft-shadow);
}
.kpi .v-icon { color: var(--c); }
.kpi-label { color: #666; font-size: 0.85rem; font-weight: 600; }
.kpi strong { grid-column: 1 / -1; font-size: 1.6rem; margin-top: 0.2rem; line-height: 1.15; }
.kpi small { grid-column: 1 / -1; color: #888; font-size: 0.78rem; }
.kpi--green { --c: #2f9e44; }
.kpi--blue { --c: #1c7ed6; }
.kpi--orange { --c: #f08c00; }
.kpi--violet { --c: #7048e8; }

.card-title { display: flex; align-items: center; gap: 0.45rem; margin: 0 0 1rem; font-size: 1.05rem; }
.empty { color: #888; margin: 0; }
.duo { gap: 1.25rem; }
.with { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: 0.7rem; }
.with-line { display: flex; justify-content: space-between; gap: 0.5rem; font-size: 0.95rem; }
.with-line span { font-weight: 600; }
.bar { height: 6px; background: #f1f3f5; border-radius: 3px; margin-top: 0.3rem; overflow: hidden; }
.bar span { display: block; height: 100%; background: #1c7ed6; border-radius: 3px; }

@media (max-width: 900px) {
  .duo { grid-template-columns: 1fr; }
}
@media (max-width: 760px) {
  .kpis { grid-template-columns: repeat(2, minmax(0, 1fr)); }
  .product { flex-wrap: wrap; }
  .live { margin-left: 0; }
}
</style>
