<template>
  <section class="panel">
    <h3>Tickets par produit</h3>
    <div class="chart-box" v-if="chartData.labels.length">
      <Bar :data="chartData" :options="chartOptions" />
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

const topPoints = computed(() => props.points.slice(0, 10));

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
  indexAxis: "y"
};
</script>

<style scoped>
.chart-box {
  position: relative;
  height: 310px;
  max-height: 310px;
}
</style>
