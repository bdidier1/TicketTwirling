<template>
  <!-- Fiche produit en page seule (lien direct) ; depuis le tableau de bord,
       elle s'ouvre dans une fenêtre (voir DashboardView). -->
  <ProductStatsPanel :product-id="route.params.id" :period="period" />
</template>

<script setup>
import { useRoute } from "vue-router";
import ProductStatsPanel from "../components/ProductStatsPanel.vue";
import { usePeriod } from "../utils/period";

const route = useRoute();
const period = usePeriod();
</script>
