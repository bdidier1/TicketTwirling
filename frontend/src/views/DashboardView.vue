<template>
  <div class="stack">
    <section class="panel">
      <h2 style="margin-top:0">Tableau de bord des ventes</h2>

      <!-- Plage de dates -->
      <div class="date-range">
        <div class="date-field">
          <label>Du</label>
          <input v-model="startDate" type="datetime-local" />
        </div>
        <div class="date-field">
          <label>Au</label>
          <input v-model="endDate" type="datetime-local" />
        </div>
        <div class="date-presets">
          <button class="secondary" @click="setPreset('today')">Aujourd'hui</button>
          <button class="secondary" @click="setPreset('7days')">7 jours</button>
          <button class="secondary" @click="setPreset('month')">Ce mois</button>
          <button class="secondary" @click="setPreset('all')">Tout</button>
        </div>
      </div>
      <p v-if="rangeLabel" class="range-label">{{ rangeLabel }}</p>

      <div class="kpi-grid">
        <div class="kpi-card">
          <p>CA total</p>
          <strong>{{ toCurrency(summary.total_revenue) }}</strong>
        </div>
        <div class="kpi-card">
          <p>Nombre de commandes</p>
          <strong>{{ summary.total_orders }}</strong>
        </div>
        <div class="kpi-card">
          <p>Ticket moyen</p>
          <strong>{{ toCurrency(summary.average_ticket) }}</strong>
        </div>
        <div class="kpi-card">
          <p>Tickets vendus (articles)</p>
          <strong>{{ totalUnits }}</strong>
        </div>
      </div>
    </section>

    <div class="grid-2">
      <RevenueChart :points="revenueByDay" />
      <HourlySalesChart :points="salesByHour" />
    </div>

    <div class="grid-2">
      <ProductSalesChart :points="productsByQuantity" />

      <section class="panel">
        <h3>Ventes par produit</h3>
        <div class="table-scroll">
        <table class="table-card">
          <thead>
            <tr>
              <th>Produit</th>
              <th>Quantité</th>
              <th>Revenu</th>
            </tr>
          </thead>
          <tbody>
            <tr v-for="row in productsByQuantity" :key="row.product_name">
              <td data-label="Produit" style="font-weight:600">{{ row.product_name }}</td>
              <td data-label="Quantité">{{ row.quantity }}</td>
              <td data-label="Revenu" style="font-weight:600">{{ toCurrency(row.revenue) }}</td>
            </tr>
          </tbody>
        </table>
        </div>
      </section>
    </div>
  </div>
</template>

<script setup>
import { computed, onMounted, ref } from "vue";

import RevenueChart from "../components/RevenueChart.vue";
import HourlySalesChart from "../components/HourlySalesChart.vue";
import ProductSalesChart from "../components/ProductSalesChart.vue";
import { dashboardApi } from "../api/dashboard";
import { toCurrency } from "../utils/currency";
import { useEventStore } from "../stores/eventStore";
import { watch } from "vue";

const eventStore = useEventStore();

const summary = ref({ total_revenue: 0, total_orders: 0, average_ticket: 0 });
const revenueByDay = ref([]);
const salesByHour = ref([]);
const productsByQuantity = ref([]);

const startDate = ref(""); // format datetime-local "2026-06-17T10:00"
const endDate = ref("");

const totalUnits = computed(() =>
  productsByQuantity.value.reduce((sum, row) => sum + Number(row.quantity || 0), 0)
);

const rangeLabel = computed(() => {
  if (!startDate.value && !endDate.value) return "Période : depuis le début";
  const fmt = (s) => (s ? new Date(s).toLocaleString("fr-FR", { day: "2-digit", month: "2-digit", year: "numeric", hour: "2-digit", minute: "2-digit" }) : "…");
  return `Période : du ${fmt(startDate.value)} au ${fmt(endDate.value)}`;
});

// Formate un objet Date en valeur datetime-local (heure locale).
function toLocalInput(d) {
  const pad = (n) => String(n).padStart(2, "0");
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}T${pad(d.getHours())}:${pad(d.getMinutes())}`;
}

function setPreset(preset) {
  const now = new Date();
  if (preset === "all") {
    startDate.value = "";
    endDate.value = "";
  } else if (preset === "today") {
    const start = new Date(now);
    start.setHours(0, 0, 0, 0);
    startDate.value = toLocalInput(start);
    endDate.value = toLocalInput(now);
  } else if (preset === "7days") {
    const start = new Date(now);
    start.setDate(start.getDate() - 7);
    startDate.value = toLocalInput(start);
    endDate.value = toLocalInput(now);
  } else if (preset === "month") {
    const start = new Date(now.getFullYear(), now.getMonth(), 1, 0, 0, 0);
    startDate.value = toLocalInput(start);
    endDate.value = toLocalInput(now);
  }
}

async function loadDashboard() {
  const { data } = await dashboardApi.overview(
    eventStore.currentEventId,
    startDate.value || null,
    endDate.value || null
  );
  summary.value = data.summary;
  revenueByDay.value = data.revenue_by_day;
  salesByHour.value = data.sales_by_hour;
  productsByQuantity.value = data.products_by_quantity;
}

watch(() => eventStore.currentEventId, loadDashboard);
// Recharge automatiquement quand on change la plage de dates.
watch([startDate, endDate], loadDashboard);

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
.date-range {
  display: flex;
  gap: 1rem;
  flex-wrap: wrap;
  align-items: flex-end;
  margin: 0.5rem 0 0.25rem;
}

.date-field {
  display: flex;
  flex-direction: column;
  gap: 0.25rem;
}

.date-field label {
  font-size: 0.82rem;
  font-weight: 700;
  color: #555;
  margin: 0;
}

.date-field input {
  min-width: 200px;
}

.date-presets {
  display: flex;
  gap: 0.4rem;
  flex-wrap: wrap;
}

.date-presets button {
  padding: 0.5rem 0.7rem;
  font-size: 0.85rem;
}

.range-label {
  margin: 0.35rem 0 0;
  font-size: 0.85rem;
  color: #777;
  font-style: italic;
}

@media (max-width: 640px) {
  .date-field input {
    min-width: 0;
    width: 100%;
  }
  .date-field {
    flex: 1;
    min-width: 140px;
  }
  .date-presets {
    width: 100%;
  }
  .date-presets button {
    flex: 1;
  }
}
</style>
