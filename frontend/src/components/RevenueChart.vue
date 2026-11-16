<template>
  <section class="panel">
    <h2>Evolution du chiffre d'affaires</h2>
    <div class="chart-box" v-if="chartData.labels.length > 0">
      <Line :data="chartData" :options="chartOptions" />
    </div>
    <p v-else>Aucune vente pour le moment.</p>
  </section>
</template>

<script setup>
import {
  Chart as ChartJS,
  CategoryScale,
  LinearScale,
  PointElement,
  LineElement,
  Tooltip,
  Legend
} from "chart.js";
import { computed } from "vue";
import { Line } from "vue-chartjs";

ChartJS.register(CategoryScale, LinearScale, PointElement, LineElement, Tooltip, Legend);

const props = defineProps({
  points: {
    type: Array,
    default: () => []
  }
});

const chartData = computed(() => ({
  labels: props.points.map((p) => p.day),
  datasets: [
    {
      label: "Revenu journalier",
      data: props.points.map((p) => Number(p.revenue)),
      borderColor: "#008f8c",
      backgroundColor: "rgba(0, 143, 140, 0.2)",
      tension: 0.25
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
  height: 320px;
  max-height: 320px;
}
</style>
