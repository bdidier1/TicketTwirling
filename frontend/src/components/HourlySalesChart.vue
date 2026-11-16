<template>
  <section class="panel">
    <h3>Ventes par heure</h3>
    <div class="chart-box" v-if="chartData.labels.length">
      <Bar :data="chartData" :options="chartOptions" />
    </div>
    <p v-else>Aucune vente horaire.</p>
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

const chartData = computed(() => ({
  labels: props.points.map((p) => `${String(p.hour).padStart(2, "0")}h`),
  datasets: [
    {
      label: "Nombre de commandes",
      data: props.points.map((p) => Number(p.orders)),
      backgroundColor: "rgba(111, 143, 123, 0.65)",
      borderColor: "#567061",
      borderWidth: 1
    }
  ]
}));

const chartOptions = {
  responsive: true,
  maintainAspectRatio: false
};
</script>

<style scoped>
.chart-box {
  position: relative;
  height: 310px;
  max-height: 310px;
}
</style>
