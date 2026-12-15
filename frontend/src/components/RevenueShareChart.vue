<template>
  <!-- D'où vient l'argent : part de chaque produit dans le CA (les 6 premiers,
       le reste regroupé). Complète la liste de droite, triée par quantité. -->
  <div class="share">
    <div class="donut">
      <Doughnut :data="chartData" :options="options" />
      <div class="center">
        <strong>{{ euro(total) }}</strong>
        <span>CA total</span>
      </div>
    </div>
    <ul class="legend">
      <li v-for="(s, i) in slices" :key="s.name">
        <span class="dot" :style="{ background: COLORS[i] }"></span>
        <span class="name">{{ s.name }}</span>
        <span class="pct">{{ pct(s.value) }}</span>
        <span class="val">{{ euro(s.value) }}</span>
      </li>
    </ul>
  </div>
</template>

<script setup>
import { Chart as ChartJS, ArcElement, DoughnutController, Tooltip } from "chart.js";
import { computed } from "vue";
import { Doughnut } from "vue-chartjs";

ChartJS.register(ArcElement, DoughnutController, Tooltip);

const props = defineProps({
  // [{ product_name, revenue }]
  products: { type: Array, default: () => [] },
});

const COLORS = ["#2f9e44", "#1c7ed6", "#f08c00", "#7048e8", "#e64980", "#0ca678", "#adb5bd"];
const TOP = 6;
const euro = (v) => Number(v).toLocaleString("fr-FR", { style: "currency", currency: "EUR" });

const slices = computed(() => {
  const list = props.products
    .map((p) => ({ name: p.product_name, value: Number(p.revenue) }))
    .filter((p) => p.value > 0)
    .sort((a, b) => b.value - a.value);
  if (list.length <= TOP + 1) return list;
  const rest = list.slice(TOP).reduce((s, p) => s + p.value, 0);
  return [...list.slice(0, TOP), { name: `Autres (${list.length - TOP})`, value: rest }];
});

const total = computed(() => slices.value.reduce((s, p) => s + p.value, 0));
const pct = (v) => (total.value ? Math.round((v / total.value) * 100) + " %" : "");

const chartData = computed(() => ({
  labels: slices.value.map((s) => s.name),
  datasets: [
    {
      data: slices.value.map((s) => s.value),
      backgroundColor: COLORS.slice(0, slices.value.length),
      borderColor: "#fff",
      borderWidth: 2,
      hoverOffset: 6,
    },
  ],
}));

const options = {
  responsive: true,
  maintainAspectRatio: false,
  cutout: "68%",
  animation: { duration: 300 },
  plugins: {
    legend: { display: false },
    tooltip: { callbacks: { label: (ctx) => ` ${ctx.label} : ${euro(ctx.parsed)} (${pct(ctx.parsed)})` } },
  },
};
</script>

<style scoped>
.share {
  display: grid;
  grid-template-columns: 220px 1fr;
  gap: 1.25rem;
  align-items: center;
}
.donut {
  position: relative;
  height: 220px;
}
.center {
  position: absolute;
  inset: 0;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  pointer-events: none;
}
.center strong { font-size: 1.15rem; }
.center span { font-size: 0.78rem; color: #777; }
.legend {
  list-style: none;
  margin: 0;
  padding: 0;
  display: flex;
  flex-direction: column;
  gap: 0.45rem;
}
.legend li {
  display: grid;
  grid-template-columns: 12px 1fr auto auto;
  align-items: center;
  gap: 0.55rem;
  font-size: 0.92rem;
}
.dot { width: 12px; height: 12px; border-radius: 3px; }
.name { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.pct { font-weight: 700; color: #333; min-width: 3.2em; text-align: right; }
.val { color: #666; min-width: 5.5em; text-align: right; }
@media (max-width: 640px) {
  .share { grid-template-columns: 1fr; }
}
</style>
