<template>
  <!-- Ventes dans le temps : CA de chaque heure (ou jour) en barres, ou CA
       cumulé en courbe (mode "cumul"), chacun dans son propre graphique. -->
  <div class="chart-box">
    <Bar :data="chartData" :options="options" />
  </div>
</template>

<script setup>
import {
  Chart as ChartJS,
  BarController,
  BarElement,
  CategoryScale,
  LinearScale,
  LineController,
  LineElement,
  PointElement,
  Filler,
  Tooltip,
  Legend,
} from "chart.js";
import { computed } from "vue";
import { Bar } from "vue-chartjs";

ChartJS.register(BarController, BarElement, CategoryScale, LinearScale, LineController, LineElement, PointElement, Filler, Tooltip, Legend);

const props = defineProps({
  // [{ t: "2026-12-15 14:00" | "2026-12-15", revenue: "12.50", orders: 3 }]
  points: { type: Array, default: () => [] },
  granularity: { type: String, default: "hour" },
  // "revenue" : CA de chaque heure ou jour (barres) ; "cumul" : CA cumulé (courbe).
  mode: { type: String, default: "revenue" },
});

const euro = (v) => Number(v).toLocaleString("fr-FR", { style: "currency", currency: "EUR" });

// Complète les heures (ou jours) sans vente, pour un axe régulier.
const series = computed(() => {
  const pts = props.points;
  if (!pts.length) return [];
  const byKey = new Map(pts.map((p) => [p.t, p]));
  const out = [];
  if (props.granularity === "hour") {
    const first = new Date(pts[0].t.replace(" ", "T"));
    const last = new Date(pts[pts.length - 1].t.replace(" ", "T"));
    for (let d = new Date(first); d <= last && out.length < 48; d.setHours(d.getHours() + 1)) {
      const pad = (n) => String(n).padStart(2, "0");
      const key = `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())} ${pad(d.getHours())}:00`;
      out.push({ label: `${d.getHours()}h`, ...(byKey.get(key) || { revenue: 0, orders: 0 }) });
    }
  } else {
    const first = new Date(pts[0].t + "T12:00");
    const last = new Date(pts[pts.length - 1].t + "T12:00");
    const span = (last - first) / 86400000;
    if (span > 92) {
      return pts.map((p) => ({ ...p, label: new Date(p.t + "T12:00").toLocaleDateString("fr-FR", { day: "2-digit", month: "2-digit" }) }));
    }
    for (let d = new Date(first); d <= last; d.setDate(d.getDate() + 1)) {
      const pad = (n) => String(n).padStart(2, "0");
      const key = `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`;
      out.push({
        label: d.toLocaleDateString("fr-FR", { weekday: "short", day: "2-digit", month: "2-digit" }),
        ...(byKey.get(key) || { revenue: 0, orders: 0 }),
      });
    }
  }
  return out;
});

const isCumul = computed(() => props.mode === "cumul");
const period = computed(() => (props.granularity === "hour" ? "de l'heure" : "du jour"));

const chartData = computed(() => {
  const labels = series.value.map((p) => p.label);
  if (isCumul.value) {
    let sum = 0;
    return {
      labels,
      datasets: [
        {
          type: "line",
          label: "CA cumulé",
          data: series.value.map((p) => (sum += Number(p.revenue))),
          borderColor: "#1c7ed6",
          backgroundColor: "rgba(28, 126, 214, 0.12)",
          fill: true,
          borderWidth: 2.5,
          pointRadius: series.value.length > 24 ? 0 : 3,
          pointBackgroundColor: "#1c7ed6",
          tension: 0.3,
        },
      ],
    };
  }
  return {
    labels,
    datasets: [
      {
        type: "bar",
        label: `CA ${period.value}`,
        data: series.value.map((p) => Number(p.revenue)),
        backgroundColor: "rgba(47, 158, 68, 0.8)",
        hoverBackgroundColor: "#2f9e44",
        borderRadius: 4,
        maxBarThickness: 46,
      },
    ],
  };
});

const options = computed(() => ({
  responsive: true,
  maintainAspectRatio: false,
  animation: { duration: 300 },
  interaction: { mode: "index", intersect: false },
  plugins: {
    legend: { display: false },
    tooltip: {
      callbacks: {
        label: (ctx) => ` ${ctx.dataset.label} : ${euro(ctx.parsed.y)}`,
        afterBody: (items) => {
          const p = series.value[items[0]?.dataIndex];
          if (!p) return "";
          const orders = `${p.orders} commande${p.orders > 1 ? "s" : ""}`;
          return isCumul.value ? `+ ${euro(p.revenue)} ${period.value} (${orders})` : orders;
        },
      },
    },
  },
  scales: {
    x: { grid: { display: false } },
    y: {
      beginAtZero: true,
      grid: { color: "#f1f3f5" },
      ticks: { callback: (v) => euro(v).replace(",00", "") },
    },
  },
}));
</script>

<style scoped>
.chart-box {
  position: relative;
  height: 280px;
}
</style>
