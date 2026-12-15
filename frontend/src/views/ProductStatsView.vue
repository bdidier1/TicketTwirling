<template>
  <div class="stack">
    <section class="panel">
      <div class="top-actions">
        <h2>Statistiques produit: {{ stats.product_name || '-' }}</h2>
        <RouterLink to="/"><button class="secondary">Retour produits</button></RouterLink>
      </div>

      <div class="kpi-grid">
        <div class="kpi-card">
          <p>Unites vendues</p>
          <strong>{{ stats.summary.total_units_sold }}</strong>
        </div>
        <div class="kpi-card">
          <p>Nombre de personnes</p>
          <strong>{{ stats.summary.total_orders }}</strong>
        </div>
        <div class="kpi-card">
          <p>Revenu total</p>
          <strong>{{ toCurrency(stats.summary.total_revenue) }}</strong>
        </div>
      </div>
    </section>

    <RevenueChart :points="chartPoints" />

    <section class="panel">
      <h3>Détails par date</h3>
      <div class="table-scroll">
      <table class="table-card">
        <thead>
          <tr>
            <th>Date</th>
            <th>Unités vendues</th>
            <th>Revenu</th>
          </tr>
        </thead>
        <tbody>
          <tr v-for="row in stats.sales_by_day" :key="row.day">
            <td data-label="Date">{{ row.day }}</td>
            <td data-label="Unités">{{ row.units_sold }}</td>
            <td data-label="Revenu" style="font-weight:600">{{ toCurrency(row.revenue) }}</td>
          </tr>
        </tbody>
      </table>
      </div>
    </section>
  </div>
</template>

<script setup>
import { computed, onMounted, ref } from "vue";
import { onLiveChange } from "../utils/liveSync";
import { RouterLink, useRoute } from "vue-router";

import { productsApi } from "../api/products";
import RevenueChart from "../components/RevenueChart.vue";
import { toCurrency } from "../utils/currency";

const route = useRoute();

const stats = ref({
  product_name: "",
  summary: { total_units_sold: 0, total_orders: 0, total_revenue: 0 },
  sales_by_day: []
});

const chartPoints = computed(() =>
  stats.value.sales_by_day.map((point) => ({ day: point.day, revenue: point.revenue }))
);

async function loadStats() {
  const { data } = await productsApi.stats(route.params.id);
  stats.value = data;
}

onMounted(loadStats);
onLiveChange(loadStats);
</script>
