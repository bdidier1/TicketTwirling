<template>
  <!-- Heures de rush sur plusieurs jours : commandes par heure de la journée
       (utile pour savoir quand prévoir du monde à la caisse). -->
  <div class="chart-box">
    <Bar :data="chartData" :options="options" />
  </div>
</template>

<script setup>
import { Chart as ChartJS, BarController, BarElement, CategoryScale, LinearScale, Tooltip } from "chart.js";
import { computed } from "vue";
import { Bar } from "vue-chartjs";

ChartJS.register(BarController, BarElement, CategoryScale, LinearScale, Tooltip);

const props = defineProps({
  // [{ hour: 14, orders: 12, revenue: "30.00" }]
  points: { type: Array, default: () => [] },
  // Ce que comptent les barres (« commande », « vendu »…).
  unit: { type: String, default: "commande" },
});

const range = computed(() => {
  const hours = props.points.map((p) => p.hour);
  if (!hours.length) return [];
  const out = [];
  for (let h = Math.min(...hours); h <= Math.max(...hours); h++) out.push(h);
  return out;
});

const chartData = computed(() => {
  const byHour = new Map(props.points.map((p) => [p.hour, p.orders]));
  const values = range.value.map((h) => byHour.get(h) || 0);
  const max = Math.max(...values, 1);
  return {
    labels: range.value.map((h) => `${h}h`),
    datasets: [
      {
        label: props.unit,
        data: values,
        // Plus l'heure est chargée, plus la barre est foncée.
        backgroundColor: values.map((v) => `rgba(240, 140, 0, ${0.3 + 0.7 * (v / max)})`),
        borderRadius: 4,
        maxBarThickness: 40,
      },
    ],
  };
});

const options = {
  responsive: true,
  maintainAspectRatio: false,
  animation: { duration: 300 },
  plugins: {
    legend: { display: false },
    tooltip: { callbacks: { label: (ctx) => ` ${ctx.parsed.y} ${props.unit}${ctx.parsed.y > 1 ? "s" : ""}` } },
  },
  scales: {
    x: { grid: { display: false } },
    y: { beginAtZero: true, ticks: { precision: 0 }, grid: { color: "#f1f3f5" } },
  },
};
</script>

<style scoped>
.chart-box {
  position: relative;
  height: 240px;
}
</style>
