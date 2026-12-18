<template>
  <div class="dash">
    <!-- ── Période ────────────────────────────────────────────────────── -->
    <section class="panel period">
      <div class="period-title">
        <v-icon size="26" color="success">mdi-calendar-month</v-icon>
        <div>
          <h2>{{ periodTitle }}</h2>
          <p v-if="periodDetail">{{ periodDetail }}</p>
        </div>
        <span class="live" title="Les chiffres se mettent à jour tout seuls, même pour les ventes faites sur un autre PC">
          <span class="live-dot"></span> En direct
        </span>
        <ExportMenu :load="loadExport" :period-label="periodLabel" />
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
        <div class="custom">
          <label>Du <input v-model="startDate" type="datetime-local" @change="preset = 'custom'" /></label>
          <label>Au <input v-model="endDate" type="datetime-local" @change="preset = 'custom'" /></label>
        </div>
      </div>
    </section>

    <div class="dash-grid">
      <!-- ── Colonne principale : chiffres clés et graphiques ─────────── -->
      <div class="dash-main">
        <div class="kpis">
          <div class="kpi kpi--green">
            <v-icon size="22">mdi-cash-multiple</v-icon>
            <span class="kpi-label">CA total</span>
            <strong>{{ toCurrency(summary.total_revenue) }}</strong>
          </div>
          <div class="kpi kpi--blue">
            <v-icon size="22">mdi-receipt-text</v-icon>
            <span class="kpi-label">Commandes</span>
            <strong>{{ summary.total_orders }}</strong>
          </div>
          <div class="kpi kpi--orange">
            <v-icon size="22">mdi-scale-balance</v-icon>
            <span class="kpi-label">Ticket moyen</span>
            <strong>{{ toCurrency(summary.average_ticket) }}</strong>
          </div>
          <div class="kpi kpi--violet">
            <v-icon size="22">mdi-ticket-confirmation</v-icon>
            <span class="kpi-label">Tickets vendus</span>
            <strong>{{ totalUnits }}</strong>
            <small v-if="totalOffered">dont {{ totalOffered }} offert{{ totalOffered > 1 ? 's' : '' }}</small>
          </div>
        </div>

        <section v-if="byPayment.length" class="panel pay-panel">
          <h3 class="card-title">
            <v-icon size="20">mdi-wallet-outline</v-icon>
            Encaissements
            <small>à retrouver dans la caisse en fin de journée</small>
          </h3>
          <div class="pay-grid">
            <div v-for="p in byPayment" :key="p.method" class="pay-card" :class="'pay-card--' + p.method">
              <v-icon size="22">{{ paymentIcon(p.method) }}</v-icon>
              <div>
                <span class="pay-name">{{ paymentLabel(p.method) }}</span>
                <strong>{{ toCurrency(p.revenue) }}</strong>
                <small>{{ p.orders }} commande{{ p.orders > 1 ? 's' : '' }} · {{ paymentTotal ? Math.round((Number(p.revenue) / paymentTotal) * 100) : 0 }} %</small>
              </div>
            </div>
          </div>
        </section>

        <section class="panel">
          <h3 class="card-title">
            <v-icon size="20">mdi-chart-bar</v-icon>
            Chiffre d'affaires {{ timeline.granularity === 'hour' ? 'heure par heure' : 'par jour' }}
            <small>{{ timeline.granularity === 'hour' ? 'ce qui a été vendu chaque heure' : 'ce qui a été vendu chaque jour' }}</small>
          </h3>
          <SalesTimelineChart v-if="timeline.points.length" :points="timeline.points" :granularity="timeline.granularity" />
          <p v-else class="empty">Aucune vente sur cette période.</p>
        </section>

        <section class="panel">
          <h3 class="card-title">
            <v-icon size="20">mdi-chart-areaspline</v-icon>
            Chiffre d'affaires cumulé
            <small>le total qui grimpe au fil {{ timeline.granularity === 'hour' ? 'de la journée' : 'des jours' }}</small>
          </h3>
          <SalesTimelineChart v-if="timeline.points.length" :points="timeline.points" :granularity="timeline.granularity" mode="cumul" />
          <p v-else class="empty">Aucune vente sur cette période.</p>
        </section>

        <section class="panel">
          <h3 class="card-title">
            <v-icon size="20">mdi-chart-donut</v-icon>
            D'où vient le chiffre d'affaires
          </h3>
          <RevenueShareChart v-if="hasRevenue" :products="products" />
          <p v-else class="empty">Aucune vente sur cette période.</p>
        </section>

        <section v-if="timeline.granularity === 'day' && salesByHour.length" class="panel">
          <h3 class="card-title">
            <v-icon size="20">mdi-account-clock</v-icon>
            Heures d'affluence
            <small>commandes selon l'heure, tous jours confondus</small>
          </h3>
          <AffluenceChart :points="salesByHour" />
        </section>
      </div>

      <!-- ── Colonne de droite : ventes par produit (défile seule) ──────── -->
      <aside class="panel dash-side">
        <div class="side-head">
          <h3 class="card-title">
            <v-icon size="20">mdi-package-variant</v-icon>
            Ventes produits
            <span class="count">{{ products.length }}</span>
          </h3>
          <div class="sort">
            <button :class="{ active: sortBy === 'quantity' }" @click="sortBy = 'quantity'">Quantité</button>
            <button :class="{ active: sortBy === 'revenue' }" @click="sortBy = 'revenue'">CA</button>
          </div>
        </div>
        <ol v-if="sortedProducts.length" class="plist">
          <li v-for="(p, i) in sortedProducts" :key="p.product_id">
            <button type="button" class="prow" :title="'Statistiques de « ' + p.product_name + ' »'" @click="openProduct(p.product_id)">
            <span class="rank">{{ i + 1 }}</span>
            <img v-if="p.image_url" :src="resolveImageUrl(p.image_url)" alt="" class="thumb" loading="lazy" />
            <span v-else class="thumb thumb--empty">{{ p.product_name.charAt(0).toUpperCase() }}</span>
            <div class="pinfo">
              <div class="pline">
                <span class="pname" :title="p.product_name">{{ p.product_name }}</span>
                <span class="pmain">{{ sortBy === 'revenue' ? toCurrency(p.revenue) : '× ' + p.quantity }}</span>
              </div>
              <div class="bar"><span :style="{ width: barWidth(p) }"></span></div>
              <div class="psub">
                <span>{{ sortBy === 'revenue' ? p.quantity + ' vendu' + (p.quantity > 1 ? 's' : '') : toCurrency(p.revenue) }}</span>
                <span v-if="p.offered" class="offered">dont {{ p.offered }} offert{{ p.offered > 1 ? 's' : '' }}</span>
              </div>
            </div>
            <v-icon size="18" class="chev">mdi-chevron-right</v-icon>
            </button>
          </li>
        </ol>
        <p v-else class="empty">Aucun produit vendu sur cette période.</p>
      </aside>
    </div>

    <!-- Fiche produit : fenêtre au-dessus du tableau de bord grisé -->
    <v-dialog
      v-model="productOpen"
      max-width="1180"
      scrollable
      scrim="rgba(15, 23, 42, 0.55)"
      transition="dialog-bottom-transition"
      content-class="product-dialog"
    >
      <v-card class="product-dialog-card">
        <ProductStatsPanel
          v-if="openedProduct !== null"
          :product-id="openedProduct"
          :period="period"
          :siblings="productIds"
          modal
          @close="productOpen = false"
          @navigate="openProduct"
        />
      </v-card>
    </v-dialog>
  </div>
</template>

<script setup>
import { computed, onMounted, ref, watch } from "vue";

import SalesTimelineChart from "../components/SalesTimelineChart.vue";
import RevenueShareChart from "../components/RevenueShareChart.vue";
import AffluenceChart from "../components/AffluenceChart.vue";
import { dashboardApi } from "../api/dashboard";
import { toCurrency } from "../utils/currency";
import { resolveImageUrl } from "../utils/resolveUrl";
import { onLiveChange } from "../utils/liveSync";
import { useEventStore } from "../stores/eventStore";
import { usePeriod } from "../utils/period";
import { salesApi } from "../api/sales";
import { paymentLabel, paymentIcon } from "../utils/payment";
import ExportMenu from "../components/ExportMenu.vue";
import ProductStatsPanel from "../components/ProductStatsPanel.vue";

const eventStore = useEventStore();

const period = usePeriod();
const { PRESETS, preset, startDate, endDate, setPreset, range, title: periodTitle, detail, label: periodLabel } = period;
const periodDetail = computed(() => detail.value || (eventStore.currentEvent ? `Événement : ${eventStore.currentEvent.name}` : ""));

const summary = ref({ total_revenue: 0, total_orders: 0, average_ticket: 0 });
const salesByHour = ref([]);
const products = ref([]);
const byPayment = ref([]);
const timeline = ref({ granularity: "hour", points: [] });
const sortBy = ref("quantity");

const totalUnits = computed(() => products.value.reduce((s, p) => s + Number(p.quantity || 0), 0));
const totalOffered = computed(() => products.value.reduce((s, p) => s + Number(p.offered || 0), 0));
const hasRevenue = computed(() => products.value.some((p) => Number(p.revenue) > 0));
const paymentTotal = computed(() => byPayment.value.reduce((s, p) => s + Number(p.revenue), 0));

const sortedProducts = computed(() =>
  [...products.value].sort((a, b) =>
    sortBy.value === "revenue" ? Number(b.revenue) - Number(a.revenue) : b.quantity - a.quantity
  )
);
const maxValue = computed(() =>
  Math.max(1, ...products.value.map((p) => (sortBy.value === "revenue" ? Number(p.revenue) : p.quantity)))
);
const barWidth = (p) => `${Math.max(2, ((sortBy.value === "revenue" ? Number(p.revenue) : p.quantity) / maxValue.value) * 100)}%`;

// Fiche détaillée d'un produit, dans une fenêtre au-dessus du tableau de bord
// (même période ; flèches pour passer au produit précédent ou suivant).
const openedProduct = ref(null);
const productOpen = computed({
  get: () => openedProduct.value !== null,
  set: (v) => { if (!v) openedProduct.value = null; },
});
const productIds = computed(() => sortedProducts.value.map((p) => p.product_id));
function openProduct(id) {
  openedProduct.value = id;
}

async function loadDashboard() {
  const { start, end } = range();
  const { data } = await dashboardApi.overview(eventStore.currentEventId, start, end);
  summary.value = data.summary;
  salesByHour.value = data.sales_by_hour;
  products.value = data.products_by_quantity;
  byPayment.value = data.by_payment || [];
  timeline.value = data.timeline || { granularity: "day", points: [] };
}

async function loadExport() {
  const { start, end } = range();
  const { data } = await salesApi.exportData(eventStore.currentEventId, start, end);
  return data;
}

watch(() => eventStore.currentEventId, loadDashboard);
watch([startDate, endDate, preset], () => loadDashboard().catch(() => {}));
// Ventes faites sur ce PC ou un autre : chiffres et graphiques à jour tout seuls.
onLiveChange(loadDashboard);

onMounted(async () => {
  if (!eventStore.loaded) {
    try {
      await eventStore.load();
    } catch {
      /* géré par l'intercepteur 401 */
    }
  }
  await loadDashboard();
});
</script>

<style scoped>
.dash { display: flex; flex-direction: column; gap: 1.25rem; }

/* Période */
.period { display: flex; flex-direction: column; gap: 0.9rem; }
.period-title { display: flex; align-items: center; gap: 0.75rem; flex-wrap: wrap; }
.period-title > div { min-width: 0; flex: 1 1 12rem; }
/* Téléphone : titre sur toute la largeur, « En direct » et « Exporter » dessous. */
@media (max-width: 640px) {
  .period-title { gap: 0.5rem 0.6rem; }
  .period-title h2 { font-size: 1.2rem; }
  .period-title > div { flex-basis: calc(100% - 3rem); }
  .live { margin-left: 0; }
}
.period-title h2 { margin: 0; font-size: 1.45rem; }
.period-title p { margin: 0.1rem 0 0; color: #666; font-size: 0.9rem; }
.live {
  margin-left: auto;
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
.period-controls { display: flex; flex-wrap: wrap; gap: 0.75rem 1.5rem; align-items: center; }
.presets { display: flex; gap: 0.4rem; flex-wrap: wrap; }
.preset {
  background: #fff;
  border: 1px solid #ced4da;
  color: #333;
  padding: 0.5rem 0.95rem;
  border-radius: 999px;
  font-weight: 600;
  font-size: 0.9rem;
}
.preset.active { background: #2f9e44; border-color: #2f9e44; color: #fff; }
.custom { display: flex; gap: 0.75rem; flex-wrap: wrap; }
.custom label { display: flex; align-items: center; gap: 0.4rem; font-size: 0.85rem; font-weight: 700; color: #555; margin: 0; }
.custom input { min-width: 0; width: 200px; padding: 0.4rem 0.5rem; }

/* Grille : contenu à gauche, ventes produits à droite */
.dash-grid {
  display: grid;
  grid-template-columns: minmax(0, 1fr) 360px;
  gap: 1.25rem;
  align-items: start;
}
.dash-main { display: flex; flex-direction: column; gap: 1.25rem; min-width: 0; }

/* Chiffres clés */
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
.kpi strong { grid-column: 1 / -1; font-size: 1.65rem; margin-top: 0.2rem; line-height: 1.15; }
.kpi small { grid-column: 1 / -1; color: #888; font-size: 0.78rem; }
.kpi--green { --c: #2f9e44; }
.kpi--blue { --c: #1c7ed6; }
.kpi--orange { --c: #f08c00; }
.kpi--violet { --c: #7048e8; }

.card-title { display: flex; align-items: center; gap: 0.45rem; margin: 0 0 1rem; font-size: 1.05rem; }
.card-title small { font-weight: 400; color: #888; font-size: 0.8rem; }
.empty { color: #888; margin: 0.5rem 0; }

/* Colonne de droite : reste visible, seule la liste défile */
.dash-side {
  position: sticky;
  top: 90px;
  max-height: calc(100vh - 110px);
  display: flex;
  flex-direction: column;
  padding-bottom: 0.5rem;
}
.side-head { display: flex; align-items: center; justify-content: space-between; gap: 0.5rem; }
.side-head .card-title { margin-bottom: 0.75rem; white-space: nowrap; }
.count { background: #f1f3f5; color: #555; font-size: 0.78rem; padding: 0.1rem 0.5rem; border-radius: 999px; }
.sort { display: flex; background: #f1f3f5; border-radius: 8px; padding: 2px; margin-bottom: 0.75rem; }
.sort button { background: none; border: none; padding: 0.3rem 0.65rem; font-size: 0.8rem; font-weight: 700; color: #666; border-radius: 6px; }
.sort button.active { background: #fff; color: #222; box-shadow: 0 1px 2px rgba(0, 0, 0, 0.1); }
.plist {
  list-style: none;
  margin: 0 -0.5rem;
  padding: 0 0.5rem;
  overflow-y: auto;
  flex: 1;
  min-height: 0;
}
.plist li { border-bottom: 1px solid #f1f3f5; }
.prow {
  width: 100%;
  background: none;
  border: none;
  font: inherit;
  text-align: left;
  cursor: pointer;
  min-height: 0;
  display: grid;
  grid-template-columns: 1.4rem 40px 1fr 18px;
  gap: 0.6rem;
  align-items: center;
  padding: 0.55rem 0.35rem;
  margin: 0 -0.35rem;
  border-radius: 8px;
  color: inherit;
  text-decoration: none;
  transition: background 0.15s;
}
.prow:hover { background: #f8f9fa; }
.prow:hover .chev { color: #2f9e44; }
.chev { color: #ced4da; }

/* Encaissements par mode de paiement */
.pay-grid { display: grid; grid-template-columns: repeat(auto-fit, minmax(170px, 1fr)); gap: 0.75rem; }
.pay-card {
  display: flex;
  gap: 0.65rem;
  align-items: center;
  border: 1px solid var(--border);
  border-radius: 10px;
  padding: 0.7rem 0.85rem;
  --c: #868e96;
}
.pay-card .v-icon { color: var(--c); }
.pay-card > div { display: flex; flex-direction: column; }
.pay-name { font-size: 0.82rem; color: #666; font-weight: 600; }
.pay-card strong { font-size: 1.2rem; }
.pay-card small { color: #888; font-size: 0.78rem; }
.pay-card--especes { --c: #2f9e44; }
.pay-card--carte { --c: #1c7ed6; }
.pay-card--cheque { --c: #f08c00; }
.rank { color: #999; font-weight: 700; font-size: 0.85rem; text-align: right; }
.thumb { width: 40px; height: 40px; border-radius: 8px; object-fit: cover; }
.thumb--empty { display: flex; align-items: center; justify-content: center; background: #f1f3f5; color: #868e96; font-weight: 800; }
.pinfo { min-width: 0; }
.pline { display: flex; justify-content: space-between; gap: 0.5rem; }
.pname { font-weight: 700; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.pmain { font-weight: 800; white-space: nowrap; }
.bar { height: 6px; background: #f1f3f5; border-radius: 3px; margin: 0.3rem 0; overflow: hidden; }
.bar span { display: block; height: 100%; background: #2f9e44; border-radius: 3px; transition: width 0.3s; }
.psub { display: flex; justify-content: space-between; font-size: 0.8rem; color: #777; }
.offered { color: #1c7ed6; }

@media (max-width: 1100px) {
  .dash-grid { grid-template-columns: minmax(0, 1fr); }
  .dash-side { position: static; max-height: none; }
  .plist { max-height: 460px; }
}
@media (max-width: 760px) {
  .kpis { grid-template-columns: repeat(2, minmax(0, 1fr)); }
  .kpi strong { font-size: 1.35rem; }
  .custom input { width: 100%; }
}
</style>

<style>
/* Fenêtre « fiche produit » (hors scoped : Vuetify la place à la racine). */
.product-dialog-card {
  border-radius: 16px !important;
  overflow-y: auto !important;
  box-shadow: 0 24px 60px rgba(0, 0, 0, 0.3) !important;
}
</style>
