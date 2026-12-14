<template>
  <section class="panel">
    <h3>Tickets par produit</h3>
    <!-- Tous les produits : le graphique s'allonge (une barre lisible par produit)
         et défile si la liste est longue. -->
    <div class="chart-scroll" v-if="chartData.labels.length">
      <div class="chart-box" :style="{ height: chartHeight + 'px' }">
        <Bar :data="chartData" :options="chartOptions" />
      </div>
    </div>
    <p v-else>Aucune statistique produit.</p>
  </section>
</template>

<script setup>
import {
  Chart as ChartJS,
  CategoryScale,
  LinearScale,
  BarElement,
  Tooltip,
  Legend
} from "chart.js";
import { computed } from "vue";
import { Bar } from "vue-chartjs";

ChartJS.register(CategoryScale, LinearScale, BarElement, Tooltip, Legend);

const props = defineProps({
  points: {
    type: Array,
    default: () => []
  }
});

// Tous les produits (avant : seulement les 10 premiers).
const topPoints = computed(() => props.points);

// 28 px par produit, au moins la hauteur d'origine (310 px).
const chartHeight = computed(() => Math.max(310, topPoints.value.length * 28 + 60));

const chartData = computed(() => ({
  labels: topPoints.value.map((p) => p.product_name),
  datasets: [
    {
      label: "Unites vendues",
      data: topPoints.value.map((p) => Number(p.quantity)),
      backgroundColor: "rgba(87, 112, 97, 0.70)",
      borderColor: "#567061",
      borderWidth: 1
    }
  ]
}));

const chartOptions = {
  responsive: true,
  maintainAspectRatio: false,
  indexAxis: "y",
  scales: {
    // Afficher le nom de chaque produit, même quand il y en a beaucoup.
    y: { ticks: { autoSkip: false } },
    x: { beginAtZero: true, ticks: { precision: 0 } }
  }
};
</script>

<style scoped>
.chart-scroll {
  max-height: 520px;
  overflow-y: auto;
}

.chart-box {
  position: relative;
  min-height: 310px;
}
</style>
